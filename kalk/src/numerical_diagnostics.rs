use super::{
    bind, center_step, integral_estimate, max, same_point, scale, scoped, IntegralOptions,
};
use crate::ast::Expr;
use crate::errors::KalkError;
use crate::interpreter;
use crate::kalk_value::{KalkFloat, KalkValue};

const DEFAULT_SAMPLES: usize = 256;
const MAX_ROOT_EVALUATIONS: usize = 100_000;
const MIN_TOLERANCE: f64 = 1e-12;
const MAX_TOLERANCE: f64 = 1e-2;

fn failure(message: &str) -> KalkError {
    KalkError::EvaluationError(message.into())
}

fn scalar(value: &KalkValue, message: &str) -> Result<KalkFloat, KalkError> {
    if !value.is_finite() || value.has_imaginary() || value.get_unit().is_some() {
        return Err(failure(message));
    }
    Ok(value.to_float())
}

fn number(value: KalkFloat) -> KalkValue {
    // Preserve the precision and exponent range of an existing native value.
    KalkValue::Number(value, crate::float!(0), None)
}

fn integer_option(
    context: &mut interpreter::Context,
    expr: Option<&Expr>,
    default: usize,
    min: usize,
    max: usize,
    message: &str,
) -> Result<usize, KalkError> {
    let Some(expr) = expr else { return Ok(default) };
    let value = interpreter::eval_expr(context, expr, None)?;
    let v = scalar(&value, message)?;
    if v < min as f64 || v > max as f64 || v.fract() != 0.0 {
        return Err(failure(message));
    }
    Ok(value.to_f64() as usize)
}

fn tolerance_option(
    context: &mut interpreter::Context,
    expr: Option<&Expr>,
    default: f64,
) -> Result<f64, KalkError> {
    let Some(expr) = expr else { return Ok(default) };
    let message = "Target tolerance must be a real number from 1e-12 through 1e-2";
    let value = interpreter::eval_expr(context, expr, None)?;
    let v = scalar(&value, message)?;
    if v < MIN_TOLERANCE || v > MAX_TOLERANCE {
        return Err(failure(message));
    }
    Ok(value.to_f64())
}

fn variable(expr: &Expr) -> Result<&str, KalkError> {
    match expr {
        Expr::Var(identifier) => Ok(&identifier.full_name),
        _ => Err(failure("Expected a variable name, such as x")),
    }
}

fn evaluate(
    context: &mut interpreter::Context,
    expr: &Expr,
    name: &str,
    point: KalkValue,
) -> Result<Option<KalkFloat>, KalkError> {
    bind(context, name, point);
    let value = interpreter::eval_expr(context, expr, None)?;
    if !matches!(&value, KalkValue::Number(_, _, None)) {
        return Err(failure(
            "Root diagnostics require a real, unitless scalar expression",
        ));
    }
    if !value.is_finite() {
        return Ok(None);
    }
    if value.has_imaginary() {
        return Err(failure(
            "Root diagnostics require a real, unitless scalar expression",
        ));
    }
    Ok(Some(value.to_float()))
}

pub(crate) fn integrate_check(
    context: &mut interpreter::Context,
    expressions: &[Expr],
) -> Result<KalkValue, KalkError> {
    let [a, b, expr, differential, opts @ ..] = expressions else {
        return Err(KalkError::IncorrectAmountOfArguments(
            4,
            "integratecheck".into(),
            expressions.len(),
        ));
    };
    if opts.len() > 2 {
        return Err(KalkError::IncorrectAmountOfArguments(
            6,
            "integratecheck".into(),
            expressions.len(),
        ));
    }
    let differential = variable(differential)?
        .strip_prefix('d')
        .filter(|name| !name.is_empty())
        .ok_or(KalkError::ExpectedDx)?;
    let options = IntegralOptions {
        relative_tolerance: tolerance_option(
            context,
            opts.first(),
            IntegralOptions::default().relative_tolerance,
        )?,
        max_evaluations: integer_option(
            context,
            opts.get(1),
            IntegralOptions::default().max_evaluations,
            32,
            500_000,
            "Evaluation budget must be an integer from 32 through 500000",
        )?,
    };
    let answer = integral_estimate(context, a, b, expr, differential, options)?;
    Ok(KalkValue::Vector(vec![
        answer.value,
        number(answer.error),
        KalkValue::from(answer.evaluations as i64),
        KalkValue::Boolean(answer.poorly_conditioned),
    ]))
}

pub(crate) fn root_check(
    context: &mut interpreter::Context,
    expressions: &[Expr],
) -> Result<KalkValue, KalkError> {
    let [expr, unknown, point, opts @ ..] = expressions else {
        return Err(KalkError::IncorrectAmountOfArguments(
            3,
            "rootcheck".into(),
            expressions.len(),
        ));
    };
    if opts.len() > 1 {
        return Err(KalkError::IncorrectAmountOfArguments(
            4,
            "rootcheck".into(),
            expressions.len(),
        ));
    }

    let name = variable(unknown)?;
    let at = interpreter::eval_expr(context, point, None)?;
    let center = scalar(&at, "Root check point must be real and finite")?;
    let step = if let Some(step) = opts.first() {
        let v = interpreter::eval_expr(context, step, None)?;
        let h = scalar(&v, "Root check step must be positive, real and finite")?;
        if h <= 0.0 {
            return Err(failure("Root check step must be positive, real and finite"));
        }
        h
    } else {
        max(center.abs(), center_step(&at, 1.0)) * 1e-4
    };

    scoped(context, &[name], |ctx| {
        let unusable =
            || failure("Could not estimate a finite slope at this point; try another step");
        let value = evaluate(ctx, expr, name, at.clone())?.ok_or_else(unusable)?;
        let mut sample_slope =
            |h: KalkFloat| -> Result<(KalkFloat, KalkFloat, KalkFloat), KalkError> {
                let dt = number(h);
                let plus = at.clone().add_without_unit(&dt)?;
                let minus = at.clone().sub_without_unit(&dt)?;
                if same_point(&plus, &at) || same_point(&minus, &at) {
                    return Err(unusable());
                }
                let fp = evaluate(ctx, expr, name, plus.clone())?.ok_or_else(unusable)?;
                let fm = evaluate(ctx, expr, name, minus.clone())?.ok_or_else(unusable)?;
                let slope = (fp.clone() - fm.clone()) / (plus.to_float() - minus.to_float());
                let left_slope = (value.clone() - fm) / (at.to_float() - minus.to_float());
                let right_slope = (fp - value.clone()) / (plus.to_float() - at.to_float());
                if !slope.is_finite() || !left_slope.is_finite() || !right_slope.is_finite() {
                    return Err(unusable());
                }
                Ok((slope, left_slope, right_slope))
            };
        let (coarse, _, _) = sample_slope(step.clone())?;
        let (fine, left, right) = sample_slope(step * 0.5)?;
        let derivative: KalkFloat = (fine.clone() * 4.0_f64 - coarse.clone()) / 3.0_f64;
        let abs_derivative = derivative.clone().abs();
        let one_sided_scale = max(left.clone().abs(), right.clone().abs());
        let disagree = (left - right).abs() > one_sided_scale * 1e-2;
        let poorly_conditioned = abs_derivative == 0.0
            || disagree
            || (coarse - fine).abs() > abs_derivative.clone() * 1e-2;
        let residual = value.abs();
        let correction = if abs_derivative == 0.0 {
            center_step(&at, f64::INFINITY)
        } else {
            residual.clone() / abs_derivative
        };
        Ok(KalkValue::Vector(vec![
            number(residual),
            number(derivative),
            number(correction),
            KalkValue::Boolean(poorly_conditioned),
        ]))
    })
}

struct Sample {
    x: KalkValue,
    y: Option<KalkFloat>,
}

struct Root {
    x: KalkValue,
    residual: KalkFloat,
    width: KalkFloat,
    poorly_conditioned: bool,
}

impl Root {
    fn value(self) -> KalkValue {
        KalkValue::Vector(vec![
            self.x,
            number(self.residual),
            number(self.width),
            KalkValue::Boolean(self.poorly_conditioned),
        ])
    }
}

fn linear_point(a: &KalkValue, b: &KalkValue, t: f64) -> Result<KalkValue, KalkError> {
    a.clone()
        .add_without_unit(&scale(b.clone().sub_without_unit(a)?, t)?)
}

fn distance(a: &KalkValue, b: &KalkValue) -> KalkFloat {
    (a.to_float() - b.to_float()).abs()
}

fn best_root(sample: &Sample, width: KalkFloat, poorly_conditioned: bool) -> Root {
    Root {
        x: sample.x.clone(),
        residual: sample.y.clone().expect("only valid samples compete").abs(),
        width,
        poorly_conditioned,
    }
}

fn bisect(
    sample: &mut impl FnMut(KalkValue) -> Result<Sample, KalkError>,
    a: &Sample,
    b: &Sample,
    target_width: &KalkFloat,
    tolerance: f64,
) -> Result<Option<Root>, KalkError> {
    let (Some(a_y), Some(b_y)) = (&a.y, &b.y) else {
        return Ok(None);
    };
    if *a_y == 0.0 || *b_y == 0.0 || (*a_y < 0.0) == (*b_y < 0.0) {
        return Ok(None);
    }

    let reference = max(a_y.clone().abs(), b_y.clone().abs()) * tolerance;
    let initial_width = distance(&a.x, &b.x);
    let initial_variation = (a_y.clone() - b_y.clone()).abs();
    let mut lo = a.x.clone();
    let mut hi = b.x.clone();
    let mut f_lo = a_y.clone();
    let mut f_hi = b_y.clone();
    let mut exact = None;
    for _ in 0..96 {
        let mid = linear_point(&lo, &hi, 0.5)?;
        if same_point(&mid, &lo) || same_point(&mid, &hi) {
            break;
        }
        let current = sample(mid)?;
        let Some(y) = current.y else { return Ok(None) };
        if y == 0.0 {
            exact = Some(current.x);
            break;
        }
        if (y < 0.0) == (f_lo < 0.0) {
            lo = current.x;
            f_lo = y;
        } else {
            hi = current.x;
            f_hi = y;
        }
        if &distance(&lo, &hi) <= target_width
            && (f_lo.clone().abs() <= reference || f_hi.clone().abs() <= reference)
        {
            break;
        }
    }

    let final_width = distance(&lo, &hi);
    // Relative local slope reduction detects flat odd-multiplicity zeros
    // without treating every globally scaled-down function as ill-conditioned.
    let poorly_conditioned = final_width > 0.0
        && (f_hi.clone() - f_lo.clone()).abs() * initial_width
            < initial_variation * final_width.clone() * 1e-4;
    if let Some(x) = exact {
        return Ok(Some(Root {
            residual: center_step(&x, 0.0),
            width: center_step(&x, 0.0),
            x,
            poorly_conditioned,
        }));
    }
    let (x, residual) = if f_lo.clone().abs() <= f_hi.clone().abs() {
        (lo, f_lo.abs())
    } else {
        (hi, f_hi.abs())
    };
    // A sign change alone does not distinguish a zero from a pole or jump.
    // Require reduction of the sampled residual as well as a localized point.
    if residual > reference || &final_width > target_width {
        return Ok(None);
    }
    Ok(Some(Root {
        x,
        residual,
        width: final_width,
        poorly_conditioned,
    }))
}

fn minimize_abs(
    sample: &mut impl FnMut(KalkValue) -> Result<Sample, KalkError>,
    a: &Sample,
    b: &Sample,
    middle: &Sample,
    target_width: &KalkFloat,
    tolerance: f64,
) -> Result<Option<Root>, KalkError> {
    let (Some(a_y), Some(b_y), Some(m_y)) = (&a.y, &b.y, &middle.y) else {
        return Ok(None);
    };
    if *m_y == 0.0
        || *a_y == 0.0
        || *b_y == 0.0
        || (*a_y < 0.0) != (*m_y < 0.0)
        || (*b_y < 0.0) != (*m_y < 0.0)
    {
        return Ok(None);
    }
    let scale = max(a_y.clone().abs(), b_y.clone().abs());
    let residual = m_y.clone().abs();
    if residual >= a_y.clone().abs()
        || residual >= b_y.clone().abs()
        || residual > scale.clone() * 0.5
    {
        return Ok(None);
    }
    let reference = scale * tolerance;
    let mut lo = a.x.clone();
    let mut hi = b.x.clone();
    let mut best = best_root(middle, distance(&lo, &hi), true);
    for _ in 0..96 {
        let first = linear_point(&lo, &hi, 1.0 / 3.0)?;
        let second = linear_point(&lo, &hi, 2.0 / 3.0)?;
        if same_point(&first, &lo) || same_point(&first, &second) || same_point(&second, &hi) {
            break;
        }
        let p = sample(first)?;
        let q = sample(second)?;
        let (Some(p_y), Some(q_y)) = (&p.y, &q.y) else {
            return Ok(None);
        };
        let p_abs = p_y.clone().abs();
        let q_abs = q_y.clone().abs();
        if p_abs < best.residual {
            best = best_root(&p, distance(&lo, &hi), true);
        }
        if q_abs < best.residual {
            best = best_root(&q, distance(&lo, &hi), true);
        }
        if best.residual == 0.0 {
            best.width = center_step(&best.x, 0.0);
            return Ok(Some(best));
        }
        if p_abs <= q_abs {
            hi = q.x
        } else {
            lo = p.x
        }
        // Include the best point in the measured search interval even
        // when this is not a unimodal valley.
        best.width = max(
            distance(&lo, &hi),
            max(distance(&lo, &best.x), distance(&hi, &best.x)),
        );
        if &best.width <= target_width && best.residual <= reference {
            break;
        }
    }
    // A sampled shallow minimum is a candidate, not an existence proof.
    // Especially for even roots indistinguishable near misses can remain.
    Ok((best.residual <= reference && &best.width <= target_width).then_some(best))
}

pub(crate) fn roots(
    context: &mut interpreter::Context,
    expressions: &[Expr],
) -> Result<KalkValue, KalkError> {
    let [expr, unknown, a, b, opts @ ..] = expressions else {
        return Err(KalkError::IncorrectAmountOfArguments(
            4,
            "roots".into(),
            expressions.len(),
        ));
    };
    if opts.len() > 2 {
        return Err(KalkError::IncorrectAmountOfArguments(
            6,
            "roots".into(),
            expressions.len(),
        ));
    }
    let name = variable(unknown)?;
    let a = interpreter::eval_expr(context, a, None)?;
    let b = interpreter::eval_expr(context, b, None)?;
    let message = "Root search requires finite, unitless real endpoints and a < b";
    if scalar(&a, message)? >= scalar(&b, message)? || !b.clone().sub_without_unit(&a)?.is_finite()
    {
        return Err(failure(message));
    }
    let samples = integer_option(
        context,
        opts.first(),
        DEFAULT_SAMPLES,
        8,
        4096,
        "Grid size must be an integer from 8 through 4096",
    )?;
    let tolerance = tolerance_option(context, opts.get(1), 1e-10)?;
    let target_width = distance(&a, &b) * tolerance;
    if target_width == 0.0 {
        return Err(failure(
            "Target width is below the available numeric resolution",
        ));
    }

    scoped(context, &[name], |ctx| {
        let mut remaining = MAX_ROOT_EVALUATIONS;
        let mut sample = |point: KalkValue| {
            remaining = remaining.checked_sub(1).ok_or_else(|| {
                failure("Root search stopped at the evaluation limit; search a smaller interval or use a coarser grid")
            })?;
            let y = evaluate(ctx, expr, name, point.clone())?;
            Ok::<_, KalkError>(Sample { x: point, y })
        };
        let mut grid: Vec<Sample> = Vec::with_capacity(samples + 1);
        for i in 0..=samples {
            let x = if i == samples {
                b.clone()
            } else {
                linear_point(&a, &b, i as f64 / samples as f64)?
            };
            if grid.last().is_some_and(|p| same_point(&p.x, &x)) {
                return Err(failure("Adjacent grid points round to the same value; use a coarser grid or higher precision"));
            }
            grid.push(sample(x)?);
        }
        if grid.iter().all(|sample| sample.y.is_none()) {
            return Err(failure(
                "Root search had no finite samples on this interval",
            ));
        }
        if grid
            .iter()
            .all(|sample| sample.y.as_ref().is_some_and(|y| y == &0.0))
        {
            return Err(failure(
                "All grid samples are zero; isolated roots cannot be identified",
            ));
        }
        let mut found = Vec::new();
        for (i, p) in grid.iter().enumerate() {
            if p.y.as_ref().is_some_and(|y| y == &0.0) {
                let left = i.checked_sub(1).map(|index| &grid[index]);
                let right = grid.get(i + 1);
                let poor = match (left, right) {
                    (Some(left), Some(right)) => {
                        match (&left.y, &right.y) {
                            (Some(l), Some(r))
                                if l != &0.0 && r != &0.0 && (l < &0.0) != (r < &0.0) =>
                            {
                                // Compare the coarse crossing with one at
                                // 1/8 the scale. This also catches flat odd
                                // roots that lie exactly on a grid node.
                                let near_left = sample(linear_point(&p.x, &left.x, 0.125)?)?;
                                let near_right = sample(linear_point(&p.x, &right.x, 0.125)?)?;
                                match (near_left.y, near_right.y) {
                                    (Some(nl), Some(nr)) => {
                                        (nr - nl).abs() < (r.clone() - l.clone()).abs() * 0.00625
                                    }
                                    _ => true,
                                }
                            }
                            _ => true,
                        }
                    }
                    _ => true,
                };
                found.push(best_root(p, center_step(&p.x, 0.0), poor));
            }
        }
        for pair in grid.windows(2) {
            if let Some(root) = bisect(&mut sample, &pair[0], &pair[1], &target_width, tolerance)? {
                found.push(root);
            }
        }
        for triple in grid.windows(3) {
            if let Some(root) = minimize_abs(
                &mut sample,
                &triple[0],
                &triple[2],
                &triple[1],
                &target_width,
                tolerance,
            )? {
                found.push(root);
            }
        }
        found.sort_by(|l, r| {
            l.x.to_float()
                .partial_cmp(&r.x.to_float())
                .expect("finite real root coordinates")
        });
        let mut deduped: Vec<Root> = Vec::new();
        for root in found {
            if let Some(previous) = deduped.last_mut() {
                if distance(&previous.x, &root.x) <= target_width.clone() * 2.0_f64 {
                    if root.residual < previous.residual {
                        *previous = root;
                    }
                    continue;
                }
            }
            deduped.push(root);
        }
        Ok(KalkValue::Vector(
            deduped.into_iter().map(Root::value).collect(),
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;

    fn evaluate(ctx: &mut parser::Context, input: &str) -> Result<KalkValue, KalkError> {
        #[cfg(feature = "rug")]
        let result = parser::eval(ctx, input, 128)?;
        #[cfg(not(feature = "rug"))]
        let result = parser::eval(ctx, input)?;
        Ok(result.expect("expected a calculator result").get_value())
    }

    fn vector(value: KalkValue) -> Vec<KalkValue> {
        let KalkValue::Vector(values) = value else {
            panic!("expected report vector")
        };
        values
    }

    #[test]
    fn search_reports_isolated_and_tangent_candidates_with_residuals() {
        let mut ctx = parser::Context::new();
        let values = vector(evaluate(&mut ctx, "roots((x-1)*(x+2)*(x-0.321)^2,x,-3,3)").unwrap());
        assert_eq!(values.len(), 3);
        for (row, want) in values.into_iter().zip([-2.0, 0.321, 1.0]) {
            let row = vector(row);
            assert!((row[0].to_f64() - want).abs() < 1e-8);
            assert!(row[1].to_f64() < 1e-8);
            assert!(row[2].to_f64() <= 6e-10);
            if want == 0.321 {
                assert!(matches!(row[3], KalkValue::Boolean(true)));
            }
        }
    }

    #[test]
    fn search_does_not_promote_poles_and_ordinary_minima_to_roots() {
        let mut ctx = parser::Context::new();
        for input in ["roots(1/(x-0.321),x,0,1)", "roots((x-0.321)^2+0.01,x,0,1)"] {
            assert!(
                vector(evaluate(&mut ctx, input).unwrap()).is_empty(),
                "{}",
                input
            );
        }
        let flat = vector(evaluate(&mut ctx, "roots(x^3,x,-1,1)").unwrap());
        assert_eq!(flat.len(), 1);
        assert!(matches!(
            vector(flat.into_iter().next().unwrap())[3],
            KalkValue::Boolean(true)
        ));
        assert!(evaluate(&mut ctx, "roots(0,x,0,1)").is_err());
        assert!(evaluate(&mut ctx, "roots(x,x,0,1,1e7)").is_err());
    }

    #[cfg(feature = "rug")]
    #[test]
    fn search_keeps_wide_offset_bounds_in_working_precision() {
        let mut ctx = parser::Context::new();
        let base = evaluate(&mut ctx, "1000000000000000000")
            .unwrap()
            .to_float();
        let mut values = vector(
            evaluate(
                &mut ctx,
                "roots(x-1000000000000000000.5,x,1000000000000000000,1000000000000000001)",
            )
            .unwrap(),
        );
        assert_eq!(values.len(), 1);
        let row = vector(values.pop().unwrap());
        assert_eq!(row[0].to_float() - base, 0.5);
        assert_eq!(row[1].to_f64(), 0.0);
    }

    #[test]
    fn root_diagnostics_do_not_change_outer_variable_bindings() {
        let mut ctx = parser::Context::new();
        assert_eq!(evaluate(&mut ctx, "x=7;x").unwrap().to_f64(), 7.0);
        let roots = vector(evaluate(&mut ctx, "roots(x^2-1,x,-2,2,64)").unwrap());
        assert_eq!(roots.len(), 2);
        let result = vector(evaluate(&mut ctx, "rootcheck(x^2-4,x,2.1)").unwrap());
        assert!((result[0].to_f64() - 0.41).abs() < 1e-10);
        assert!((result[1].to_f64() - 4.2).abs() < 1e-8);
        assert!((result[2].to_f64() - 0.41 / 4.2).abs() < 1e-8);
        assert!(matches!(result[3], KalkValue::Boolean(false)));
        let tangent = vector(evaluate(&mut ctx, "rootcheck((x-1)^2,x,1)").unwrap());
        assert!(matches!(tangent[3], KalkValue::Boolean(true)));
        assert_eq!(evaluate(&mut ctx, "x").unwrap().to_f64(), 7.0);
    }

    #[test]
    fn integral_diagnostics_report_error_cost_and_cancellation() {
        let mut ctx = parser::Context::new();
        let regular = vector(evaluate(&mut ctx, "integratecheck(1,0,x^2,dx,1e-8,30000)").unwrap());
        assert!((regular[0].to_f64() + 1.0 / 3.0).abs() < 1e-8);
        assert!(regular[1].to_f64() > 0.0 && regular[1].to_f64() < 1e-6);
        assert!((32.0..=30000.0).contains(&regular[2].to_f64()));
        assert!(matches!(regular[3], KalkValue::Boolean(false)));

        let cancellation = vector(evaluate(&mut ctx, "integratecheck(-1,1,x,dx)").unwrap());
        assert!(cancellation[0].to_f64().abs() < 1e-10);
        assert!(matches!(cancellation[3], KalkValue::Boolean(true)));
        assert!(evaluate(&mut ctx, "integratecheck(0,1,x^2,dx,1e-8,32)").is_err());
        assert!(evaluate(&mut ctx, "integratecheck(0,1,1/x,dx)").is_err());
    }
}
