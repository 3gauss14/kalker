use crate::{
    errors::KalkError,
    float,
    kalk_value::{KalkFloat, KalkValue},
};

fn real_vector(value: KalkValue) -> Result<Vec<KalkFloat>, KalkError> {
    let KalkValue::Vector(entries) = value else {
        return Err(KalkError::Expected("a nonempty real vector".into()));
    };
    if entries.is_empty() {
        return Err(KalkError::Expected("a nonempty real vector".into()));
    }
    entries
        .into_iter()
        .map(|entry| match entry {
            KalkValue::Number(_, _, Some(_)) => Err(KalkError::InvalidUnit),
            KalkValue::Number(real, imaginary, None) if real.is_finite() && imaginary == 0.0 => {
                Ok(real)
            }
            _ => Err(KalkError::Expected("finite real vector components".into())),
        })
        .collect()
}

fn paired_vectors(
    left: KalkValue,
    right: KalkValue,
) -> Result<(Vec<KalkFloat>, Vec<KalkFloat>), KalkError> {
    let left = real_vector(left)?;
    let right = real_vector(right)?;
    if left.len() != right.len() {
        return Err(KalkError::Expected("vectors of the same dimension".into()));
    }
    Ok((left, right))
}

fn checked_number(value: KalkFloat) -> Result<KalkValue, KalkError> {
    if value.is_finite() {
        Ok(KalkValue::Number(value, float!(0), None))
    } else {
        Err(KalkError::EvaluationError(
            "vector result is not finite".into(),
        ))
    }
}

fn checked_vector(values: Vec<KalkFloat>) -> Result<KalkValue, KalkError> {
    Ok(KalkValue::Vector(
        values
            .into_iter()
            .map(checked_number)
            .collect::<Result<_, _>>()?,
    ))
}

fn max_magnitude(values: &[KalkFloat]) -> KalkFloat {
    values.iter().fold(float!(0), |scale, value| {
        let magnitude = value.clone().abs();
        if magnitude > scale {
            magnitude
        } else {
            scale
        }
    })
}

fn scaled(values: &[KalkFloat], scale: &KalkFloat) -> Vec<KalkFloat> {
    values
        .iter()
        .map(|value| value.clone() / scale.clone())
        .collect()
}

fn compensated_sum(terms: impl Iterator<Item = KalkFloat>) -> Option<KalkFloat> {
    // Neumaier compensation retains small terms even if the magnitudes vary.
    let mut total = float!(0);
    let mut correction = float!(0);
    for term in terms {
        let next = total.clone() + term.clone();
        if !next.is_finite() {
            return None;
        }
        correction += if total.clone().abs() >= term.clone().abs() {
            (total - next.clone()) + term
        } else {
            (term - next.clone()) + total
        };
        total = next;
    }
    let result = total + correction;
    result.is_finite().then_some(result)
}

fn direct_dot(left: &[KalkFloat], right: &[KalkFloat]) -> Option<KalkFloat> {
    compensated_sum(left.iter().zip(right).map(|(a, b)| a.clone() * b.clone()))
}

fn scaled_dot(left: &[KalkFloat], right: &[KalkFloat]) -> KalkFloat {
    let a = max_magnitude(left);
    let b = max_magnitude(right);
    if a == 0.0 || b == 0.0 {
        return float!(0);
    }
    let normalized = direct_dot(&scaled(left, &a), &scaled(right, &b))
        .expect("normalized components and their sum are finite");
    // Multiply by the smaller scale first; multiplying the scales alone
    // can overflow even where the final dot product is representable.
    if a < b {
        (normalized * a) * b
    } else {
        (normalized * b) * a
    }
}

fn scaled_norm(values: &[KalkFloat]) -> KalkFloat {
    let scale = max_magnitude(values);
    if scale == 0.0 {
        return scale;
    }
    if !scale.is_finite() {
        return scale;
    }
    let unit_scale = scaled(values, &scale);
    scale
        * direct_dot(&unit_scale, &unit_scale)
            .expect("normalized components and their squared sum are finite")
            .sqrt()
}

fn unit_vector(values: &[KalkFloat]) -> Result<Vec<KalkFloat>, KalkError> {
    let scale = max_magnitude(values);
    if scale == 0.0 {
        return Err(KalkError::EvaluationError(
            "operation is undefined for a zero vector".into(),
        ));
    }
    let unit_scale = scaled(values, &scale);
    let length = direct_dot(&unit_scale, &unit_scale)
        .expect("normalized components and their squared sum are finite")
        .sqrt();
    Ok(scaled(&unit_scale, &length))
}

pub fn dot(left: KalkValue, right: KalkValue) -> Result<KalkValue, KalkError> {
    let (left, right) = paired_vectors(left, right)?;
    checked_number(direct_dot(&left, &right).unwrap_or_else(|| scaled_dot(&left, &right)))
}

pub fn cross(left: KalkValue, right: KalkValue) -> Result<KalkValue, KalkError> {
    let (left, right) = paired_vectors(left, right)?;
    if left.len() != 3 {
        return Err(KalkError::Expected("two three-dimensional vectors".into()));
    }
    let component = |j: usize, k: usize| {
        let a = [left[j].clone(), left[k].clone()];
        let b = [right[k].clone(), -right[j].clone()];
        direct_dot(&a, &b).unwrap_or_else(|| scaled_dot(&a, &b))
    };
    checked_vector(vec![component(1, 2), component(2, 0), component(0, 1)])
}

pub fn norm(value: KalkValue) -> Result<KalkValue, KalkError> {
    checked_number(scaled_norm(&real_vector(value)?))
}

pub fn normalize(value: KalkValue) -> Result<KalkValue, KalkError> {
    checked_vector(unit_vector(&real_vector(value)?)?)
}

pub fn angle(left: KalkValue, right: KalkValue) -> Result<KalkValue, KalkError> {
    let (left, right) = paired_vectors(left, right)?;
    let left = unit_vector(&left)?;
    let right = unit_vector(&right)?;
    // Half-angle formula avoids the loss of sensitivity of acos near ±1.
    let difference: Vec<_> = left
        .iter()
        .zip(&right)
        .map(|(l, r)| l.clone() - r.clone())
        .collect();
    let sum: Vec<_> = left.into_iter().zip(right).map(|(l, r)| l + r).collect();
    let half_angle = super::funcs::arg(KalkValue::Number(
        scaled_norm(&sum),
        scaled_norm(&difference),
        None,
    ))?;
    checked_number(half_angle.to_float() * 2.0f64)
}

pub fn proj(left: KalkValue, right: KalkValue) -> Result<KalkValue, KalkError> {
    let (left, right) = paired_vectors(left, right)?;
    let basis = unit_vector(&right)?;
    if let Some(coefficient) = direct_dot(&left, &basis) {
        return checked_vector(basis.into_iter().map(|b| b * coefficient.clone()).collect());
    }

    // The total coefficient can exceed the numeric range even if each
    // component of the projected vector fits. Restore scale per component.
    let scale = max_magnitude(&left);
    let coefficient = direct_dot(&scaled(&left, &scale), &basis)
        .expect("normalized components and their sum are finite");
    checked_vector(
        basis
            .into_iter()
            .map(|b| (b * coefficient.clone()) * scale.clone())
            .collect(),
    )
}

pub fn dist(left: KalkValue, right: KalkValue) -> Result<KalkValue, KalkError> {
    let (left, right) = paired_vectors(left, right)?;
    let separation: Vec<_> = left.into_iter().zip(right).map(|(l, r)| l - r).collect();
    checked_number(scaled_norm(&separation))
}

#[cfg(test)]
mod tests {
    use crate::{errors::KalkError, kalk_value::KalkValue, parser};

    fn evaluate(ctx: &mut parser::Context, expr: &str) -> Result<KalkValue, KalkError> {
        #[cfg(feature = "rug")]
        let result = parser::eval(ctx, expr, 128);
        #[cfg(not(feature = "rug"))]
        let result = parser::eval(ctx, expr);
        Ok(result?
            .expect("expression should return a result")
            .get_value())
    }

    fn assert_close(actual: f64, expected: f64, source: &str) {
        let scale = if expected == 0.0 { 1.0 } else { expected.abs() };
        assert!(
            ((actual - expected) / scale).abs() <= 1e-12,
            "{} returned {}, expected {}",
            source,
            actual,
            expected
        );
    }

    fn scalar(expression: &str, expected: f64) {
        let actual = evaluate(&mut parser::Context::new(), expression)
            .unwrap_or_else(|e| panic!("{}: {}", expression, e));
        assert_close(actual.to_f64(), expected, expression);
    }

    fn vector(expression: &str, expected: &[f64]) {
        let actual = evaluate(&mut parser::Context::new(), expression)
            .unwrap_or_else(|e| panic!("{}: {}", expression, e));
        if let KalkValue::Vector(values) = actual {
            assert_eq!(values.len(), expected.len(), "{}", expression);
            for (actual, expected) in values.iter().zip(expected) {
                assert_close(actual.to_f64(), *expected, expression);
            }
        } else {
            panic!("{} did not return a vector", expression);
        }
    }

    #[test]
    fn vector_geometry_from_calculator_syntax() {
        scalar("dot([1, 2, 3], [4, -5, 6])", 12.0);
        vector("cross([1, 0, 0], [0, 1, 0])", &[0.0, 0.0, 1.0]);
        vector("cross([2, 3, 4], [5, 6, 7])", &[-3.0, 6.0, -3.0]);
        scalar("norm([3, 4])", 5.0);
        vector("normalize([3, 0, 4])", &[0.6, 0.0, 0.8]);
        scalar("angle([1, 0], [0, 1])", std::f64::consts::FRAC_PI_2);
        scalar("angle([1, 2], [-1, -2])", std::f64::consts::PI);
        vector("proj([2, 2, 4], [2, 0, 0])", &[2.0, 0.0, 0.0]);
        vector("proj([4, -2], [3, 4])", &[0.48, 0.64]);
        vector("proj([0, 0], [2, 1])", &[0.0, 0.0]);
        scalar("dist([1, 2], [4, 6])", 5.0);
        scalar("dist([1, 2], [1, 2])", 0.0);
    }

    #[test]
    fn angle_is_in_radians_in_degree_mode_and_near_parallel() {
        let mut ctx = parser::Context::new().set_angle_unit("deg");
        let actual = evaluate(&mut ctx, "angle([1, 0], [0, 1])").unwrap();
        assert_close(actual.to_f64(), std::f64::consts::FRAC_PI_2, "degree mode");
        scalar("angle([1, 0], [1, 10^(-10)])", 1e-10);
    }

    #[test]
    fn vector_geometry_handles_very_large_and_very_small_norms() {
        let c = std::f64::consts::SQRT_2;
        scalar("norm([10^308, 10^308])", c * 1e308);
        scalar("norm([10^(-308), 10^(-308)])", c * 1e-308);
        vector("normalize([1.5*10^308, 1.5*10^308])", &[1.0 / c, 1.0 / c]);
        vector("proj([1.5*10^308, 1.5*10^308],[1,1])", &[1.5e308, 1.5e308]);
        scalar("dot([10^308, 10^(-308)], [10^(-308), 10^308])", 2.0);
        scalar("dot([10^308, 10^308], [10^308, -(10^308)])", 0.0);
        scalar("dot([10^20, 1, -(10^20)], [1, 1, 1])", 1.0);
        vector(
            "cross([10^308, 10^308, 0], [10^308, 10^308, 0])",
            &[0.0, 0.0, 0.0],
        );
    }

    #[test]
    fn vector_geometry_rejects_bad_dimensions_and_undefined_operations() {
        let mut ctx = parser::Context::new();
        for input in &[
            "dot([1,2], [1,2,3])",
            "dist([1,2], [1,2,3])",
            "cross([1,2], [1,2])",
            "normalize([0,0])",
            "angle([1,2], [0,0])",
            "proj([1,2], [0,0])",
            "norm(2)",
            "norm([1, i])",
            "norm([1, 1/0])",
            "norm([1,2; 3,4])",
        ] {
            assert!(evaluate(&mut ctx, input).is_err(), "accepted {}", input);
        }
    }
}
