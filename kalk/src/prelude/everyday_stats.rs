use crate::{
    as_number_or_return, as_vector_or_return,
    errors::KalkError,
    float,
    kalk_value::{KalkFloat, KalkValue},
    primitive,
};

fn real(value: KalkValue) -> Result<KalkFloat, KalkError> {
    let (re, im, unit) = as_number_or_return!(value);
    if unit.is_some() {
        return Err(KalkError::InvalidUnit);
    }
    if im != 0.0 {
        return Err(KalkError::ExpectedReal);
    }
    if !re.is_finite() {
        return Err(KalkError::Expected("a finite real number".into()));
    }
    Ok(re)
}

fn vector(value: KalkValue) -> Result<Vec<KalkFloat>, KalkError> {
    as_vector_or_return!(value).into_iter().map(real).collect()
}

fn output(re: KalkFloat) -> Result<KalkValue, KalkError> {
    if !re.is_finite() {
        return Err(KalkError::EvaluationError(
            "statistic is outside the numeric range".into(),
        ));
    }
    Ok(KalkValue::Number(re, float!(0), None))
}

fn max_magnitude(values: &[KalkFloat]) -> KalkFloat {
    let mut scale = float!(0);
    for value in values {
        let abs = value.clone().abs();
        if abs > scale {
            scale = abs;
        }
    }
    scale
}

fn compensated_sum(values: impl IntoIterator<Item = KalkFloat>) -> KalkFloat {
    let mut sum = float!(0);
    let mut correction = float!(0);
    for value in values {
        let next = sum.clone() + value.clone();
        let error = if sum.clone().abs() >= value.clone().abs() {
            (sum - next.clone()) + value
        } else {
            (value - next.clone()) + sum
        };
        correction = correction + error;
        sum = next;
    }
    sum + correction
}

fn interpolate(lo: &KalkFloat, hi: &KalkFloat, fraction: KalkFloat) -> KalkFloat {
    if fraction == 0.0 {
        return lo.clone();
    }
    if fraction == 1.0 {
        return hi.clone();
    }
    // Interpolate opposite signs without risking an overflow in hi - lo.
    if lo < &0.0 && hi > &0.0 {
        lo.clone() * (float!(1) - fraction.clone()) + hi.clone() * fraction
    } else {
        lo.clone() + (hi.clone() - lo.clone()) * fraction
    }
}

fn quantile_with_probability(
    input: KalkValue,
    probability: KalkFloat,
) -> Result<KalkValue, KalkError> {
    let mut values = vector(input)?;
    values.sort_by(|x, y| x.partial_cmp(y).unwrap()); // finite input
    let extent = values.len() - 1;
    let rank = probability * (extent as f64);
    let floor = rank.clone().floor();
    let left = primitive!(floor) as usize;
    let right = (left + 1).min(extent);
    output(interpolate(&values[left], &values[right], rank - floor))
}

pub fn median(input: KalkValue) -> Result<KalkValue, KalkError> {
    quantile_with_probability(input, float!(0.5))
}

pub fn quantile(input: KalkValue, probability: KalkValue) -> Result<KalkValue, KalkError> {
    let p = real(probability)?;
    if p < 0.0 || p > 1.0 {
        return Err(KalkError::Expected("a probability from 0 to 1".into()));
    }
    quantile_with_probability(input, p)
}

// Center and scale before squaring/multiplying. Subtract an anchor before
// calculating the mean to preserve small spreads around a large offset.
fn centered(input: Vec<KalkFloat>) -> (Vec<KalkFloat>, KalkFloat) {
    let anchor = input[0].clone();
    let mut differences: Vec<KalkFloat> =
        input.iter().map(|x| x.clone() - anchor.clone()).collect();
    let scale = if differences.iter().all(|d| d.is_finite()) {
        let scale = max_magnitude(&differences);
        if scale != 0.0 {
            for dx in &mut differences {
                *dx = dx.clone() / scale.clone();
            }
        }
        scale
    } else {
        // Subtracting opposite values close to the numeric limit can overflow.
        let scale = max_magnitude(&input);
        let anchor = anchor / scale.clone();
        for (dx, x) in differences.iter_mut().zip(input) {
            *dx = x / scale.clone() - anchor.clone();
        }
        scale
    };

    let mean = compensated_sum(differences.iter().cloned()) / differences.len() as f64;
    for dx in &mut differences {
        *dx = dx.clone() - mean.clone();
    }
    (differences, scale)
}

fn norm_squared(input: &[KalkFloat]) -> KalkFloat {
    compensated_sum(input.iter().map(|x| x.clone() * x.clone()))
}

fn stdev_inner(input: KalkValue) -> Result<KalkFloat, KalkError> {
    let (values, scale) = centered(vector(input)?);
    let scaled_variance = norm_squared(&values) / values.len() as f64;
    Ok(scaled_variance.sqrt() * scale)
}

/// Population variance: sum((x - mean)^2) / len(v).
pub fn variance(input: KalkValue) -> Result<KalkValue, KalkError> {
    let standard_deviation = stdev_inner(input)?;
    output(standard_deviation.clone() * standard_deviation)
}

/// Population standard deviation, not the sample-corrected estimator.
pub fn stdev(input: KalkValue) -> Result<KalkValue, KalkError> {
    output(stdev_inner(input)?)
}

fn matching_lengths(left: &[KalkFloat], right: &[KalkFloat]) -> Result<(), KalkError> {
    if left.len() != right.len() {
        return Err(KalkError::Expected("vectors of the same length".into()));
    }
    Ok(())
}

pub fn wmean(input: KalkValue, weights: KalkValue) -> Result<KalkValue, KalkError> {
    let values = vector(input)?;
    let weights = vector(weights)?;
    matching_lengths(&values, &weights)?;
    if weights.iter().any(|w| w < &0.0) {
        return Err(KalkError::Expected("nonnegative weights".into()));
    }
    let weight_scale = max_magnitude(&weights);
    if weight_scale == 0.0 {
        return Err(KalkError::Expected("at least one positive weight".into()));
    }
    #[cfg(not(feature = "rug"))]
    return output(super::everyday_vectors::binary64_weighted_mean(
        &values, &weights,
    ));

    #[cfg(feature = "rug")]
    {
        let mut weights = weights;
        for w in &mut weights {
            *w = w.clone() / weight_scale.clone();
        }
        let total = compensated_sum(weights.iter().cloned());
        let mut scale = float!(0);
        for (x, w) in values.iter().zip(&weights) {
            if w != &0.0 {
                let abs = x.clone().abs();
                if abs > scale {
                    scale = abs;
                }
            }
        }
        if scale == 0.0 {
            return output(scale);
        }
        let sum = compensated_sum(
            values
                .into_iter()
                .zip(weights)
                .filter(|(_, w)| w != &0.0)
                .map(|(x, w)| (x / scale.clone()) * w),
        );
        let mean = sum / total;
        // The true normalized mean is in [-1,1]; a rounding error must not overflow.
        let mean = if mean < -1.0 {
            float!(-1)
        } else if mean > 1.0 {
            float!(1)
        } else {
            mean
        };
        output(mean * scale)
    }
}

/// Pearson correlation. Constant vectors have no defined correlation.
pub fn corr(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
    let x = vector(x)?;
    let y = vector(y)?;
    matching_lengths(&x, &y)?;
    let (x, _) = centered(x);
    let (y, _) = centered(y);
    let xx = norm_squared(&x);
    let yy = norm_squared(&y);
    if xx == 0.0 || yy == 0.0 {
        return Err(KalkError::EvaluationError(
            "correlation requires both vectors to have nonzero variance".into(),
        ));
    }
    let xy = compensated_sum(x.into_iter().zip(y).map(|(x, y)| x * y));
    let coefficient = (xy / xx.sqrt()) / yy.sqrt();
    output(if coefficient < -1.0 {
        float!(-1)
    } else if coefficient > 1.0 {
        float!(1)
    } else {
        coefficient
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec(items: &[f64]) -> KalkValue {
        KalkValue::Vector(items.iter().copied().map(KalkValue::from).collect())
    }

    fn assert_stat(result: Result<KalkValue, KalkError>, want: f64) {
        let got = result.unwrap().to_f64();
        assert!(
            (got - want).abs() <= 2e-14 * want.abs().max(1.0),
            "{} != {}",
            got,
            want
        );
    }

    #[test]
    fn everyday_statistics_examples() {
        let v = || vec(&[1.0, 5.0, 3.0, 2.0]);
        assert_stat(median(v()), 2.5);
        assert_stat(quantile(v(), KalkValue::from(0.75)), 3.5);
        assert_stat(quantile(v(), KalkValue::from(0.0)), 1.0);
        assert_stat(quantile(v(), KalkValue::from(1.0)), 5.0);
        assert_stat(variance(v()), 2.1875);
        assert_stat(stdev(v()), 2.1875f64.sqrt());
        assert_stat(wmean(v(), vec(&[1.0, 0.0, 2.0, 1.0])), 2.25);
        assert_stat(corr(v(), vec(&[-2.0, -10.0, -6.0, -4.0])), -1.0);
        assert_stat(corr(vec(&[1.0, 2.0, 3.0]), vec(&[1.0, 0.0, 1.0])), 0.0);
    }

    #[test]
    fn everyday_statistics_domains() {
        assert!(median(vec(&[])).is_err());
        assert!(median(vec(&[f64::INFINITY])).is_err());
        assert!(quantile(vec(&[1.0]), KalkValue::from(-0.1)).is_err());
        assert!(wmean(vec(&[1.0]), vec(&[0.0])).is_err());
        assert!(wmean(vec(&[1.0]), vec(&[-1.0])).is_err());
        assert!(wmean(vec(&[1.0]), vec(&[1.0, 2.0])).is_err());
        assert!(corr(vec(&[1.0, 1.0]), vec(&[1.0, 2.0])).is_err());
        assert!(corr(vec(&[1.0, 2.0]), vec(&[1.0])).is_err());
        assert_stat(variance(vec(&[4.0])), 0.0);
    }

    #[test]
    fn everyday_statistics_avoid_intermediate_overflow() {
        assert_stat(median(vec(&[1e308, 1e308])), 1e308);
        assert_stat(median(vec(&[-1e308, 1e308])), 0.0);
        assert_stat(stdev(vec(&[-1e308, 1e308])), 1e308);
        assert_stat(wmean(vec(&[1e308, -1e308]), vec(&[1e308, 1e308])), 0.0);
        assert_eq!(
            wmean(vec(&[1e-300, 1e308]), vec(&[1.0, 0.0]))
                .unwrap()
                .to_f64(),
            1e-300
        );
        assert_stat(
            wmean(vec(&[1e308, 1.0, -1e308]), vec(&[1.0, 1.0, 1.0])),
            1.0 / 3.0,
        );
        assert_stat(corr(vec(&[-1e308, 1e308]), vec(&[-1e308, 1e308])), 1.0);
        assert_stat(variance(vec(&[1e15, 1e15 + 2.0, 1e15 + 4.0])), 8.0 / 3.0);
    }
}
