use crate::ast::{Expr, Identifier, Stmt};
use crate::errors::KalkError;
use crate::interpreter;
use crate::kalk_value::{KalkFloat, KalkValue};
use crate::lexer::TokenKind;

fn scale(value: KalkValue, factor: f64) -> Result<KalkValue, KalkError> {
    // Scale each component without introducing cross terms or reducing the
    // precision of the abscissa in a Rug build.
    match value {
        KalkValue::Number(re, im, unit) => Ok(KalkValue::Number(re * factor, im * factor, unit)),
        KalkValue::Matrix(rows) => rows
            .into_iter()
            .map(|row| row.into_iter().map(|value| scale(value, factor)).collect())
            .collect::<Result<_, _>>()
            .map(KalkValue::Matrix),
        KalkValue::Vector(values) => values
            .into_iter()
            .map(|value| scale(value, factor))
            .collect::<Result<_, _>>()
            .map(KalkValue::Vector),
        _ => Err(KalkError::EvaluationError("Expected numeric data".into())),
    }
}

fn max(a: KalkFloat, b: KalkFloat) -> KalkFloat {
    if a >= b {
        a
    } else {
        b
    }
}

fn norm(value: &KalkValue) -> KalkFloat {
    let zero = || KalkValue::from(0).to_float();
    match value {
        KalkValue::Matrix(rows) => rows.iter().flatten().map(norm).fold(zero(), max),
        KalkValue::Vector(values) => values.iter().map(norm).fold(zero(), max),
        _ => max(value.to_float().abs(), value.imaginary_to_float().abs()),
    }
}

fn finite_sample(value: &KalkValue) -> bool {
    match value {
        KalkValue::Matrix(rows) => rows.iter().flatten().all(finite_sample),
        KalkValue::Vector(values) => values.iter().all(finite_sample),
        _ => value.is_finite(),
    }
}

fn same_point(a: &KalkValue, b: &KalkValue) -> bool {
    a.to_float() == b.to_float() && a.imaginary_to_float() == b.imaginary_to_float()
}

fn bind(context: &mut interpreter::Context, name: &str, value: KalkValue) {
    context.symbol_table.set(Stmt::VarDecl(
        Identifier::from_full_name(name),
        Box::new(Expr::Preevaluated(value)),
    ));
}

fn scoped<T>(
    context: &mut interpreter::Context,
    names: &[&str],
    action: impl FnOnce(&mut interpreter::Context) -> Result<T, KalkError>,
) -> Result<T, KalkError> {
    let saved: Vec<_> = names
        .iter()
        .map(|name| context.symbol_table.get_var(name).cloned())
        .collect();
    let result = action(context);
    for (name, previous) in names.iter().zip(saved) {
        context.symbol_table.get_and_remove_var(name);
        if let Some(previous) = previous {
            context.symbol_table.set(previous);
        }
    }
    result
}

pub fn derive_func(
    context: &mut interpreter::Context,
    name: &Identifier,
    argument: KalkValue,
) -> Result<KalkValue, KalkError> {
    let unit = argument.get_unit().cloned();
    let name_without_primes = Identifier::from_name_and_primes(&name.pure_name, 0);
    let at = |ctx: &mut interpreter::Context, x: KalkValue| {
        interpreter::eval_fn_call_expr(
            ctx,
            &name_without_primes,
            &[Expr::Preevaluated(x)],
            unit.as_ref(),
        )
    };

    let order = name.prime_count;
    if order == 0 {
        return at(context, argument);
    }
    let failure = || {
        KalkError::EvaluationError(
            "Could not resolve a finite derivative; the derivative may not exist at this point"
                .into(),
        )
    };
    if !argument.is_finite() || order > 8 {
        return Err(failure());
    }

    // Central differences with Richardson extrapolation. For first
    // derivatives, extrapolate the left/right estimates independently as
    // well, so averaging over a cusp cannot give a false derivative.
    let center = at(context, argument.clone())?;
    if !finite_sample(&center) {
        return Err(failure());
    }
    let mut h = norm(&argument) * if order > 1 { 0.02 } else { 0.001 };
    if h < 0.001 {
        h = center_step(&argument, if order > 1 { 0.02 } else { 0.001 });
    }
    let mut last_raw: Option<(KalkValue, KalkValue)> = None;
    let mut last_extrapolated: Option<KalkValue> = None;
    let mut last_pair: Option<(KalkValue, KalkValue)> = None;
    let mut best: Option<(KalkFloat, KalkValue)> = None;

    for _ in 0..28 {
        let delta = KalkValue::Number(h.clone(), h.clone() * 0.0, None);
        let plus = argument.clone().add_without_unit(&delta)?;
        let minus = argument.clone().sub_without_unit(&delta)?;
        if same_point(&plus, &argument) || same_point(&minus, &argument) {
            break;
        }
        let raw = if order == 1 {
            let fp = at(context, plus.clone())?;
            let fm = at(context, minus.clone())?;
            if !finite_sample(&fp) || !finite_sample(&fm) {
                h *= 0.5;
                last_raw = None;
                continue;
            }
            (
                fp.sub_without_unit(&center)?
                    .div_without_unit(&plus.sub_without_unit(&argument)?)?,
                center
                    .clone()
                    .sub_without_unit(&fm)?
                    .div_without_unit(&argument.clone().sub_without_unit(&minus)?)?,
            )
        } else {
            let mut coefficient = 1u32;
            let mut numerator = KalkValue::from(0);
            for k in 0..=order {
                let weight = if (order - k) % 2 == 0 {
                    coefficient as f64
                } else {
                    -(coefficient as f64)
                };
                let point = argument
                    .clone()
                    .add_without_unit(&scale(delta.clone(), k as f64 - order as f64 / 2.0)?)?;
                let sample = at(context, point)?;
                if !finite_sample(&sample) {
                    return Err(failure());
                }
                numerator = scale(sample, weight)?.add_without_unit(&numerator)?;
                coefficient = coefficient * (order - k) / (k + 1);
            }
            let mut estimate = numerator;
            for _ in 0..order {
                estimate = estimate.div_without_unit(&delta)?;
            }
            (estimate.clone(), estimate)
        };

        if let Some((old_l, old_r)) = last_raw.replace(raw.clone()) {
            let extrapolate = |now: KalkValue, old: &KalkValue| {
                let factor = if order == 1 { 2.0 } else { 4.0 };
                scale(
                    scale(now, factor)?.sub_without_unit(old)?,
                    1.0 / (factor - 1.0),
                )
            };
            let left = extrapolate(raw.0.clone(), &old_l)?;
            let right = extrapolate(raw.1.clone(), &old_r)?;
            let mean = scale(left.clone().add_without_unit(&right)?, 0.5)?;
            if let Some((old_l, old_r)) = last_pair.replace((left.clone(), right.clone())) {
                // Both one-sided estimates individually have second-order
                // errors after one extrapolation.
                let refined_left = scale(scale(left, 4.0)?.sub_without_unit(&old_l)?, 1.0 / 3.0)?;
                let refined_right = scale(scale(right, 4.0)?.sub_without_unit(&old_r)?, 1.0 / 3.0)?;
                let refined_mean =
                    scale(refined_left.clone().add_without_unit(&refined_right)?, 0.5)?;
                let disagreement = norm(&refined_left.sub_without_unit(&refined_right)?);
                if let Some(previous) = last_extrapolated.replace(refined_mean.clone()) {
                    let change = norm(&refined_mean.clone().sub_without_unit(&previous)?);
                    let error = max(change, disagreement);
                    let size = norm(&refined_mean);
                    let scale = max(size, max(norm(&raw.0), norm(&raw.1)));
                    if error <= scale.clone() * (if order == 1 { 1e-10 } else { 1e-5 }) {
                        return Ok(refined_mean);
                    }
                    if best.as_ref().map_or(true, |(minimum, _)| &error < minimum)
                        && error <= scale * (if order == 1 { 1e-6 } else { 1e-3 })
                    {
                        best = Some((error, refined_mean));
                    }
                }
            } else if order > 1 {
                last_extrapolated = Some(mean);
            }
        }
        h *= 0.5;
    }
    best.map(|(_, answer)| answer).ok_or_else(failure)
}

fn center_step(value: &KalkValue, step: f64) -> KalkFloat {
    #[cfg(feature = "rug")]
    {
        rug::Float::with_val(value.to_float().prec(), step)
    }
    #[cfg(not(feature = "rug"))]
    {
        let _ = value;
        step
    }
}

pub fn integrate_with_unknown_variable(
    context: &mut interpreter::Context,
    a: &Expr,
    b: &Expr,
    expr: &Expr,
) -> Result<KalkValue, KalkError> {
    // In the three-argument syntax, multiplication by the differential is
    // syntactic, not an actual global variable assignment.
    if let Expr::Binary(integrand, TokenKind::Star, differential) = expr {
        if let Expr::Var(identifier) = &**differential {
            if let Some(variable) = identifier
                .full_name
                .strip_prefix('d')
                .filter(|s| !s.is_empty())
            {
                return integrate(context, a, b, integrand, variable);
            }
        }
    }
    Err(KalkError::ExpectedDx)
}

pub fn integrate(
    context: &mut interpreter::Context,
    a: &Expr,
    b: &Expr,
    expr: &Expr,
    variable: &str,
) -> Result<KalkValue, KalkError> {
    let report = integral_estimate(context, a, b, expr, variable, IntegralOptions::default())?;
    let error = crate::primitive!(report.error.clone());
    let evaluations = report.evaluations;
    let (conditioning_en, conditioning_ru) = if report.poorly_conditioned {
        (
            " Cancellation or poor conditioning detected.",
            " Обнаружена потеря точности или плохая обусловленность.",
        )
    } else {
        ("", "")
    };
    context.trace=Some((
        format!("Adaptive quadrature: {evaluations} evaluations; estimated absolute error {error:.6e}. Stopped at the numerical tolerance.{conditioning_en}"),
        format!("Адаптивная квадратура: число вычислений {evaluations}; оценка абсолютной погрешности {error:.6e}. Остановка по численному допуску.{conditioning_ru}"),
    ));
    Ok(report.value)
}

#[path = "numerical_diagnostics.rs"]
mod diagnostics;
pub(crate) use diagnostics::{integrate_check, root_check, roots};
#[path = "numerical_extensions.rs"]
pub(crate) mod extensions;

#[derive(Clone, Copy)]
struct IntegralOptions {
    relative_tolerance: f64,
    max_evaluations: usize,
}

impl Default for IntegralOptions {
    fn default() -> Self {
        Self {
            relative_tolerance: 1.25e-7,
            max_evaluations: 100_000,
        }
    }
}

struct IntegralEstimate {
    value: KalkValue,
    error: KalkFloat,
    evaluations: usize,
    poorly_conditioned: bool,
}

struct PanelEstimate {
    value: KalkValue,
    error: KalkFloat,
    magnitude: KalkFloat,
}

impl PanelEstimate {
    fn merge(self, other: Self) -> Result<Self, KalkError> {
        Ok(Self {
            value: self.value.add_without_unit(&other.value)?,
            error: self.error + other.error,
            magnitude: self.magnitude + other.magnitude,
        })
    }
}

fn integral_estimate(
    context: &mut interpreter::Context,
    a: &Expr,
    b: &Expr,
    expr: &Expr,
    variable: &str,
    options: IntegralOptions,
) -> Result<IntegralEstimate, KalkError> {
    let a = interpreter::eval_expr(context, a, None)?;
    let b = interpreter::eval_expr(context, b, None)?;
    if !a.is_finite() || !b.is_finite() || a.get_unit().is_some() || b.get_unit().is_some() {
        return Err(KalkError::EvaluationError(
            "Integration requires finite, unitless scalar endpoints".into(),
        ));
    }
    if same_point(&a, &b) {
        return Ok(IntegralEstimate {
            value: KalkValue::from(0),
            error: center_step(&a, 0.0),
            evaluations: 0,
            poorly_conditioned: false,
        });
    }
    // A complex interval means the straight segment from a to b (the
    // convention already supported by the calculator). The signed or
    // complex width multiplies the quadrature over its parameter.
    let width = b.clone().sub_without_unit(&a)?;
    let failure = || {
        KalkError::EvaluationError(
            "Integral did not converge; it may be divergent or too difficult to resolve".into(),
        )
    };
    if !width.is_finite() {
        return Err(failure());
    }
    scoped(context, &[variable], |ctx| {
        let mut sample = |point: KalkValue| {
            bind(ctx, variable, point);
            interpreter::eval_expr(ctx, expr, None)
        };
        let mut sum: Option<PanelEstimate> = None;
        let mut budget = options.max_evaluations;
        // Independent panels help resolve narrow interior features and
        // prevent convergence due merely to opposite endpoint signs.
        const PANELS: u32 = 8;
        let mut endpoints = vec![a.clone()];
        for j in 1..PANELS {
            let point = a
                .clone()
                .add_without_unit(&scale(width.clone(), j as f64 / PANELS as f64)?)?;
            if !same_point(&point, endpoints.last().unwrap()) && !same_point(&point, &b) {
                endpoints.push(point);
            }
        }
        endpoints.push(b.clone());
        // A negligible panel's local relative error should not force
        // subdivision of the entire integral (e.g. tiny smooth tails).
        let mut reference = center_step(&a, 0.0);
        for pair in endpoints.windows(2) {
            let midpoint = pair[0]
                .clone()
                .add_without_unit(&scale(pair[1].clone().sub_without_unit(&pair[0])?, 0.5)?)?;
            budget = budget.checked_sub(1).ok_or_else(failure)?;
            let value = sample(midpoint)?;
            if value.is_finite() {
                reference = max(reference, norm(&value));
            }
        }
        reference *= 1e-4;
        for pair in endpoints.windows(2) {
            let answer = integrate_panel(
                &mut sample,
                &pair[0],
                &pair[1],
                Some(reference.clone()),
                0,
                &mut budget,
                options.relative_tolerance,
            )?
            .ok_or_else(|| {
                if budget < 16 {
                    KalkError::EvaluationError(
                        "Integral did not converge within its evaluation budget".into(),
                    )
                } else {
                    failure()
                }
            })?;
            sum = Some(if let Some(prev) = sum {
                answer.merge(prev)?
            } else {
                answer
            });
        }
        let estimate = sum
            .filter(|sum| sum.value.is_finite() && sum.error.is_finite())
            .ok_or_else(failure)?;
        // Fixed binary64 node/weight rounding, cancellation, and repeated
        // samples can make consecutive refinements agree too closely.
        let evaluations = options.max_evaluations - budget;
        let rounding_floor = estimate.magnitude.clone() * (f64::EPSILON * 8.0 * evaluations as f64);
        let error = max(estimate.error, rounding_floor);
        let magnitude = norm(&estimate.value);
        let poorly_conditioned = error > magnitude.clone() * options.relative_tolerance
            || magnitude < estimate.magnitude * 1e-6;
        Ok(IntegralEstimate {
            value: estimate.value,
            error,
            evaluations,
            poorly_conditioned,
        })
    })
}

fn integrate_panel(
    sample: &mut impl FnMut(KalkValue) -> Result<KalkValue, KalkError>,
    a: &KalkValue,
    b: &KalkValue,
    scale_hint: Option<KalkFloat>,
    depth: u8,
    budget: &mut usize,
    relative_tolerance: f64,
) -> Result<Option<PanelEstimate>, KalkError> {
    let width = b.clone().sub_without_unit(a)?;
    let middle = a.clone().add_without_unit(&scale(width.clone(), 0.5)?)?;
    if same_point(&middle, a) || same_point(&middle, b) || *budget < 16 {
        return Ok(None);
    }
    let center = sample(middle.clone())?;
    *budget -= 1;
    let scale_hint = if center.is_finite() {
        max(
            norm(&center),
            scale_hint.unwrap_or_else(|| center_step(&center, 0.0)),
        )
    } else {
        scale_hint.unwrap_or_else(|| center_step(&width, 0.0))
    };
    if center.is_finite() {
        if let Some(estimate) = tanh_sinh_panel(
            sample,
            a,
            b,
            &width,
            &center,
            &scale_hint,
            budget,
            relative_tolerance,
        )? {
            return Ok(Some(estimate));
        }
    }
    if depth >= 12 {
        return Ok(None);
    }
    // A subinterval that contains a cusp or a discontinuity can make a
    // negligible absolute contribution even if its relative error is high.
    let inherited = scale_hint * 1.4142135623730951_f64;
    let left = integrate_panel(
        sample,
        a,
        &middle,
        Some(inherited.clone()),
        depth + 1,
        budget,
        relative_tolerance,
    )?;
    if let Some(left) = left {
        if let Some(right) = integrate_panel(
            sample,
            &middle,
            b,
            Some(inherited),
            depth + 1,
            budget,
            relative_tolerance,
        )? {
            return Ok(Some(left.merge(right)?));
        }
    }
    Ok(None)
}

// For log-slow endpoint singularities the transformed tail can be
// approximately exponential instead of double-exponential. Estimate the
// omitted tail only when its rate and complex direction are stable across
// multiple separated probes. A growing or flat tail (such as 1/x) fails
// this test and must go through the ordinary convergence checks.
fn trailing_correction(
    samples: &[Option<(f64, KalkValue)>; 3],
    h: f64,
) -> Result<Option<(KalkValue, KalkFloat)>, KalkError> {
    let [Some((ta, a)), Some((tb, b)), Some((tc, c))] = samples else {
        return Ok(None);
    };
    if *tc < 5.7 {
        return Ok(None);
    }
    let magnitude = |x: &KalkValue| x.to_f64().abs().max(x.imaginary_to_f64().abs());
    let (a_size, b_size, c_size) = (magnitude(a), magnitude(b), magnitude(c));
    if !(a_size > b_size && b_size > c_size && c_size > 0.0) {
        return Ok(None);
    }
    let recent_rate = -(c_size / b_size).ln() / (tc - tb);
    let earlier_rate = -(b_size / a_size).ln() / (tb - ta);
    if !recent_rate.is_finite()
        || recent_rate < 0.8
        || (earlier_rate - recent_rate).abs() > 0.02 * recent_rate
        || norm(&scale(b.clone(), c_size / b_size)?.sub_without_unit(c)?) > norm(c) * 0.01
    {
        return Ok(None);
    }
    // The t=6 lattice point occurs in every refinement and already has
    // full weight, so subtract half of that sample's trapezoid weight.
    let factor = (-recent_rate * (6.0 - tc)).exp() * (1.0 / recent_rate - h / 2.0);
    let correction = scale(c.clone(), factor)?;
    let uncertainty = norm(&correction) * (earlier_rate - recent_rate).abs() / recent_rate;
    Ok(Some((correction, uncertainty)))
}

fn tanh_sinh_panel(
    sample: &mut impl FnMut(KalkValue) -> Result<KalkValue, KalkError>,
    a: &KalkValue,
    b: &KalkValue,
    width: &KalkValue,
    center: &KalkValue,
    scale_hint: &KalkFloat,
    budget: &mut usize,
    relative_tolerance: f64,
) -> Result<Option<PanelEstimate>, KalkError> {
    let mut previous: Option<(KalkValue, KalkValue)> = None;
    let mut previous_extrapolated: Option<(KalkValue, KalkValue)> = None;
    let center_weight = std::f64::consts::FRAC_PI_4 * 0.5;
    let mut left = scale(center.clone(), center_weight)?;
    let mut right = left.clone();
    // Weighted L1 mass, retained separately so cancellation inside a
    // single half-panel still contributes to the condition warning.
    let mut mass = norm(&left) * 2.0_f64;
    for level in 0..=9 {
        let h = 2.0f64.powi(-level);
        let stride = if level == 0 { 1 } else { 2 };
        let mut left_tail = norm(&left);
        let mut right_tail = norm(&right);
        let mut left_closed = false;
        let mut right_closed = false;
        let mut left_edge: [Option<(f64, KalkValue)>; 3] = [None, None, None];
        let mut right_edge: [Option<(f64, KalkValue)>; 3] = [None, None, None];
        for i in (1..=(6.0 / h) as usize).step_by(stride) {
            let t = i as f64 * h;
            let u = (-std::f64::consts::PI * t.sinh()).exp();
            if u == 0.0 {
                break;
            }
            let offset = scale(width.clone(), u / (1.0 + u))?;
            let weight = std::f64::consts::PI * t.cosh() * u / (1.0 + u).powi(2);
            for (endpoint, point, sum, tail, closed, edge) in [
                (
                    a,
                    a.clone().add_without_unit(&offset)?,
                    &mut left,
                    &mut left_tail,
                    &mut left_closed,
                    &mut left_edge,
                ),
                (
                    b,
                    b.clone().sub_without_unit(&offset)?,
                    &mut right,
                    &mut right_tail,
                    &mut right_closed,
                    &mut right_edge,
                ),
            ] {
                if *closed {
                    continue;
                }
                if *budget == 0 {
                    return Ok(None);
                }
                if same_point(&point, endpoint) {
                    *closed = true;
                    continue;
                }
                *budget -= 1;
                let val = sample(point)?;
                if !val.is_finite() {
                    // Removable endpoint blow-up can become a non-finite
                    // sample because of binary cancellation (e.g.
                    // x/(exp(x)-1)). Omit only the extreme endpoint tail;
                    // still require that preceding weighted samples and
                    // the refinements agree before declaring convergence.
                    if u < 1e-7 {
                        *closed = true;
                        continue;
                    }
                    return Ok(None);
                }
                let term = scale(val, weight)?;
                *tail = norm(&term);
                mass += (*tail).clone();
                *sum = sum.clone().add_without_unit(&term)?;
                if t >= 4.5 {
                    let slot = if t < 5.1 {
                        0
                    } else if t < 5.55 {
                        1
                    } else {
                        2
                    };
                    edge[slot] = Some((t, term));
                }
                // Avoid evaluating irrelevant near-endpoint nodes once the
                // transformed tail is numerically negligible. Doing so can
                // underflow intermediate values even for integrable log(x²).
                if t >= 2.8 && *tail <= norm(sum) * 1e-12 {
                    *closed = true;
                }
            }
            if left_closed && right_closed {
                break;
            }
        }

        let mut current = (scale(left.clone(), h)?, scale(right.clone(), h)?);
        let mut left_error = left_tail * h;
        let mut right_error = right_tail * h;
        if !left_closed {
            if let Some((extra, uncertainty)) = trailing_correction(&left_edge, h)? {
                current.0 = current.0.add_without_unit(&extra)?;
                left_error = uncertainty;
            }
        }
        if !right_closed {
            if let Some((extra, uncertainty)) = trailing_correction(&right_edge, h)? {
                current.1 = current.1.add_without_unit(&extra)?;
                right_error = uncertainty;
            }
        }
        if let Some((prev_left, prev_right)) = previous.replace(current.clone()) {
            // On each half-interval, the half-weight midpoint introduces
            // an O(h²) trapezoid error; it cancels in the combined estimate
            // but not in independent comparisons. Extrapolate each half.
            let refined_left = scale(scale(current.0, 4.)?.sub_without_unit(&prev_left)?, 1. / 3.)?;
            let refined_right = scale(
                scale(current.1, 4.)?.sub_without_unit(&prev_right)?,
                1. / 3.,
            )?;
            if let Some((old_left, old_right)) =
                previous_extrapolated.replace((refined_left.clone(), refined_right.clone()))
            {
                let tolerance = max(
                    max(norm(&refined_left), norm(&refined_right)),
                    scale_hint.clone(),
                ) * relative_tolerance;
                let left_change = norm(&refined_left.clone().sub_without_unit(&old_left)?);
                let right_change = norm(&refined_right.clone().sub_without_unit(&old_right)?);
                if level >= 3
                    && left_change <= tolerance
                    && right_change <= tolerance
                    && left_error <= tolerance
                    && right_error <= tolerance
                {
                    // Products with complex widths mix the two components.
                    let width_size = width.to_float().abs() + width.imaginary_to_float().abs();
                    return Ok(Some(PanelEstimate {
                        value: refined_left
                            .add_without_unit(&refined_right)?
                            .mul_without_unit(width)?,
                        error: (max(left_change, left_error) + max(right_change, right_error))
                            * width_size.clone(),
                        magnitude: mass.clone() * h * width_size,
                    }));
                }
            }
        }
    }
    Ok(None)
}

fn record_newton(ctx: &mut interpreter::Context, iterations: usize, residual: f64, zero: bool) {
    let (reason, ru) = if zero {
        (
            "zero residual at working precision",
            "нулевая невязка при рабочей точности",
        )
    } else {
        (
            "step and residual checks passed",
            "шаг и невязка прошли численную проверку",
        )
    };
    ctx.trace=Some((
        format!("Newton method: {iterations} iterations; maximum absolute residual {residual:.6e}; {reason}."),
        format!("Метод Ньютона: число итераций {iterations}; максимальная абсолютная невязка {residual:.6e}; {ru}."),
    ));
}

pub fn find_root(
    context: &mut interpreter::Context,
    expr: &Expr,
    var_name: &str,
) -> Result<KalkValue, KalkError> {
    let failure = || {
        KalkError::UnableToSolveEquation("No convergent root found from the initial guess".into())
    };
    scoped(context, &[var_name], |ctx| {
        let mut at = |x: KalkValue| {
            bind(ctx, var_name, x);
            interpreter::eval_expr(ctx, expr, None)
        };
        let mut initial = KalkValue::from(1.0);
        let mut last_step: Option<KalkFloat> = None;
        let mut baseline: Option<KalkFloat> = None;
        for iteration in 0..100 {
            let f = at(initial.clone())?;
            if !f.is_finite() {
                return Err(failure());
            }
            let residual = norm(&f);
            if residual == 0.0 {
                record_newton(ctx, iteration, 0.0, true);
                return Ok(initial);
            }
            let initial_residual = baseline.get_or_insert(residual.clone());
            let h: KalkFloat = max(norm(&initial), center_step(&initial, 1.0)) * 1e-5;
            let delta = KalkValue::Number(h.clone(), h * 0.0, None);
            let plus = initial.clone().add_without_unit(&delta)?;
            let minus = initial.clone().sub_without_unit(&delta)?;
            let fp = at(plus.clone())?;
            let fm = at(minus.clone())?;
            if !fp.is_finite() || !fm.is_finite() {
                return Err(failure());
            }
            let slope = fp
                .sub_without_unit(&fm)?
                .div_without_unit(&plus.sub_without_unit(&minus)?)?;
            if !slope.is_finite() || norm(&slope) == 0.0 {
                return Err(failure());
            }
            let step = f.div_without_unit(&slope)?;
            if !step.is_finite() {
                return Err(failure());
            }
            let next = initial.clone().sub_without_unit(&step)?;
            let step_size = norm(&step);
            let threshold: KalkFloat = max(norm(&initial), center_step(&initial, 1.0)) * 1e-10;
            // Small residual alone isn't evidence of a root: e.g. exp(x)
            // tends to zero without ever having one.
            if step_size <= threshold
                && last_step.as_ref().is_some_and(|last| last <= &threshold)
                && residual <= initial_residual.clone() * 1e-10
            {
                let confirmed = at(next.clone())?;
                if confirmed.is_finite() && norm(&confirmed) <= initial_residual.clone() * 1e-10 {
                    record_newton(
                        ctx,
                        iteration + 1,
                        crate::primitive!(norm(&confirmed)),
                        false,
                    );
                    return Ok(next);
                }
            }
            last_step = Some(step_size);
            initial = next;
        }
        Err(failure())
    })
}

pub fn solve_equation_system(
    context: &mut interpreter::Context,
    equations: Vec<(Box<Expr>, Box<Expr>)>,
    variables: Vec<Identifier>,
) -> Result<KalkValue, KalkError> {
    let failure = |why: &str| KalkError::UnableToSolveEquation(why.into());
    let n = variables.len();
    if n == 0 || equations.len() != n {
        return Err(failure(
            "Expected the same nonzero number of equations and unknowns",
        ));
    }
    let names: Vec<_> = variables.iter().map(|id| id.full_name.as_str()).collect();
    scoped(context, &names, |ctx| {
        let mut at = |point: &[f64]| -> Result<Vec<f64>, KalkError> {
            for (&name, x) in names.iter().zip(point) {
                if !x.is_finite() {
                    return Err(failure("Iteration did not produce finite unknowns"));
                }
                bind(ctx, name, KalkValue::from(*x));
            }
            equations
                .iter()
                .map(|(left, right)| {
                    let lv = interpreter::eval_expr(ctx, left, None)?;
                    let rv = interpreter::eval_expr(ctx, right, None)?;
                    let value = lv.sub(ctx, rv)?;
                    let result = value.to_f64();
                    if !value.is_finite() || !result.is_finite() || value.has_imaginary() {
                        return Err(failure("The system must have real, finite residuals"));
                    }
                    Ok(result)
                })
                .collect()
        };

        let mut x = vec![1.0; n];
        let mut previous_step_small = false;
        let mut initial_residuals = None;
        for iteration in 0..100 {
            let residuals = at(&x)?;
            let result = |values: Vec<f64>| {
                KalkValue::Vector(values.into_iter().map(KalkValue::from).collect())
            };
            if residuals.iter().all(|&residual| residual == 0.0) {
                record_newton(ctx, iteration, 0.0, true);
                return Ok(result(x));
            }
            let baseline = initial_residuals.get_or_insert_with(|| residuals.clone());
            let mut jacobian = vec![vec![0.0; n]; n];
            for j in 0..n {
                let original = x[j];
                let h = original.abs().max(1.0) * 1e-5;
                let plus = original + h;
                let minus = original - h;
                x[j] = plus;
                let fp = at(&x)?;
                x[j] = minus;
                let fm = at(&x)?;
                x[j] = original;
                for i in 0..n {
                    jacobian[i][j] = (fp[i] - fm[i]) / (plus - minus);
                }
            }

            // Scale each equation by its own Jacobian row before
            // elimination; multiplying an equation by a nonzero constant
            // should not turn its root into a different answer.
            let mut rhs = residuals.clone();
            for (row, value) in jacobian.iter_mut().zip(&mut rhs) {
                let scale = row.iter().map(|a| a.abs()).fold(0.0, f64::max);
                if !scale.is_finite() || scale == 0.0 {
                    return Err(failure("Singular Jacobian"));
                }
                row.iter_mut().for_each(|entry| *entry /= scale);
                *value /= scale;
            }
            let step =
                solve_linear_system(&jacobian, &rhs).ok_or_else(|| failure("Singular Jacobian"))?;
            let small = step
                .iter()
                .zip(&x)
                .all(|(delta, value)| delta.abs() <= 1e-10 * value.abs().max(1.0));
            let small_residual = residuals.iter().zip(baseline.iter()).zip(&rhs).all(
                |((&residual, &start), &scaled)| {
                    residual.abs() <= start.abs() * 1e-10 || scaled.abs() <= 1e-10
                },
            );
            for (value, delta) in x.iter_mut().zip(step) {
                *value -= delta;
            }
            if small && previous_step_small && small_residual {
                let confirmed = at(&x)?;
                if confirmed.iter().zip(baseline.iter()).zip(&residuals).all(
                    |((&end, &start), &current)| {
                        end.abs() <= start.abs() * 1e-10 || end.abs() <= current.abs()
                    },
                ) {
                    record_newton(
                        ctx,
                        iteration + 1,
                        confirmed.iter().map(|x| x.abs()).fold(0., f64::max),
                        false,
                    );
                    return Ok(result(x));
                }
            }
            previous_step_small = small;
        }
        Err(failure("Iteration limit reached without convergence"))
    })
}

/// Solve a linear system Ax = b using Gaussian elimination with partial pivoting
///
/// # Arguments
/// * `a` - Coefficient matrix (n x n)
/// * `b` - Right-hand side vector (n)
///
/// # Returns
/// * Some(x) - Solution vector if the system has a unique solution
/// * None - If the matrix is singular or nearly singular
fn solve_linear_system(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    // Create augmented matrix [A|b]
    let mut augmented: Vec<Vec<f64>> = a
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let mut new_row = row.clone();
            new_row.push(b[i]);
            new_row
        })
        .collect();

    // Forward elimination with partial pivoting
    for i in 0..n {
        // Find pivot row (row with largest absolute value in column i)
        let mut max_row = i;
        for k in (i + 1)..n {
            if augmented[k][i].abs() > augmented[max_row][i].abs() {
                max_row = k;
            }
        }
        // Swap current row with pivot row
        augmented.swap(i, max_row);

        // Check for singular or nearly singular matrix
        if augmented[i][i].abs() < 1e-12 {
            return None;
        }

        // Eliminate below pivot
        for k in (i + 1)..n {
            let factor = augmented[k][i] / augmented[i][i];
            for j in i..(n + 1) {
                augmented[k][j] -= factor * augmented[i][j];
            }
        }
    }

    // Back substitution
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        x[i] = augmented[i][n]; // Start with right-hand side
                                // Subtract contributions from already solved variables
        for j in (i + 1)..n {
            x[i] -= augmented[i][j] * x[j];
        }
        // Divide by diagonal coefficient
        x[i] /= augmented[i][i];
    }

    Some(x)
}

#[cfg(test)]
mod tests {
    use crate::ast;
    use crate::float;
    use crate::interpreter;
    use crate::kalk_value::KalkValue;
    use crate::lexer::TokenKind::*;
    use crate::numerical::Identifier;
    use crate::numerical::Stmt;
    use crate::symbol_table::SymbolTable;
    use crate::test_helpers::*;

    fn get_context(symbol_table: &mut SymbolTable) -> interpreter::Context<'_> {
        interpreter::Context::new(
            symbol_table,
            "",
            #[cfg(feature = "rug")]
            63u32,
            None,
        )
    }

    #[test]
    fn test_derive_func() {
        let mut symbol_table = SymbolTable::new();
        let mut context = get_context(&mut symbol_table);
        context.symbol_table.insert(Stmt::FnDecl(
            Identifier::from_full_name("f"),
            vec![String::from("x")],
            binary(
                f64_to_float_literal(2.5f64),
                Star,
                binary(var("x"), Power, f64_to_float_literal(3f64)),
            ),
        ));

        let call = Stmt::Expr(fn_call("f'", vec![*f64_to_float_literal(12.3456f64)]));
        assert!(cmp(
            context.interpret(vec![call]).unwrap().unwrap().to_f64(),
            1143.10379f64
        ));
    }

    #[test]
    fn test_derive_complex_func() {
        let mut symbol_table = SymbolTable::new();
        let mut context = get_context(&mut symbol_table);
        context.symbol_table.insert(Stmt::FnDecl(
            Identifier::from_full_name("f"),
            vec![String::from("x")],
            binary(
                binary(
                    f64_to_float_literal(1.5f64),
                    Star,
                    binary(var("x"), Power, f64_to_float_literal(2f64)),
                ),
                Plus,
                binary(
                    binary(var("x"), Power, f64_to_float_literal(2f64)),
                    Star,
                    var("i"),
                ),
            ),
        ));

        let call = Stmt::Expr(fn_call("f'", vec![*var("e")]));
        let result = context.interpret(vec![call]).unwrap().unwrap();
        assert!(cmp(result.to_f64(), 8.15484f64));
        assert!(cmp(result.imaginary_to_f64(), 5.43656));
    }

    #[test]
    fn test_derive_func_with_complex_argument() {
        let mut symbol_table = SymbolTable::new();
        let mut context = get_context(&mut symbol_table);
        context.symbol_table.insert(Stmt::FnDecl(
            Identifier::from_full_name("f"),
            vec![String::from("x")],
            binary(
                binary(f64_to_float_literal(3f64), Star, var("x")),
                Plus,
                binary(
                    f64_to_float_literal(0.5f64),
                    Star,
                    binary(var("x"), Power, f64_to_float_literal(3f64)),
                ),
            ),
        ));

        let result = super::derive_func(
            &mut context,
            &Identifier::from_full_name("f'"),
            KalkValue::Number(float!(2f64), float!(3f64), None),
        )
        .unwrap();
        assert!(cmp(result.to_f64(), -4.5f64) || cmp(result.to_f64(), -4.499999f64));
        assert!(cmp(result.imaginary_to_f64(), 18f64));
    }

    #[test]
    fn test_integrate_with_unknown_variable() {
        let mut symbol_table = SymbolTable::new();
        let mut context = get_context(&mut symbol_table);
        let result = super::integrate_with_unknown_variable(
            &mut context,
            &f64_to_float_literal(2f64),
            &f64_to_float_literal(4f64),
            &binary(var("x"), Star, var("dx")),
        )
        .unwrap();

        assert!(cmp(result.to_f64(), 6f64));
    }

    // Test scripts and results to compare methods: https://www.genivia.com/files/qthsh.zip
    #[test]
    fn test_integrate_data() {
        let test_data = [
            ("integral(0,1,1/sqrt(x),dx)","2"),
            ("integral(0,2,sqrt(4-(x^2)),dx)","3.141592654"),
            ("integral(0,1,log(x,e),dx)","-1"),
            ("integral(0,1,x*log(x,e),dx)","-0.25"),
            ("integral(0,1,log(x,e)/sqrt(x),dx)","-4"),
            ("integral(0,1,4/(1+(x^2)),dx)","3.141592654"),
            ("integral(0,pi/2,(sin(x)^4)*(cos(x)^2),dx)","0.09817477"),
            ("integral(0,pi,cos(x),dx)","0"),
            ("integral(0,1,cos(log(x,e)),dx)","0.5"),
            ("integral(0,2,sqrt(4*x-(x^2)),dx)","3.141592654"),
            ("integral(0,10,5*(x^2),dx)","1666.666667"),
            ("integral(0,1,x^0.125,dx)","0.888888889"),
            ("integral(1,10,1/x,dx)","2.302585093"),
            ("integral(0.5,1,log(x,e)/(1-x),dx)","-0.582240526"),
            ("integral(0,1.047197551,exp(-1/cos(x)),dx)","0.307694395"),
            //("integral(0,128,((x*(x+88)*(x-88)*(x+47)*(x-47)*(x+117)*(x-117))^2),dx)","6.55134e+27"), // 6551344776114854000000000000
            ("integral(0,1,1/(2*log(1/x,e)+100),dx)","0.009807555"),
            ("integral(0,1,2*(x^2)/(x+1)/(x-1)-x/log(x,e),dx)","0.036489974"),
            ("integral(0,1,x*log(1+x,e),dx)","0.25"),
            ("integral(0,1,(x^2)*atan(x),dx)","0.210657251"),
            ("integral(0,pi/2,exp(x)*cos(x),dx)","1.90523869"),
            ("integral(0,1,atan(sqrt((x^2)+2))/(1+(x^2))/sqrt((x^2)+2),dx)","0.514041896"),
            ("integral(0,1,log(x,e)*sqrt(x),dx)","-0.444444444"),
            ("integral(0,1,sqrt(1-(x^2)),dx)","0.785398163"),
            ("integral(0,1,sqrt(x)/sqrt(1-(x^2)),dx)","1.198140235"),
            ("integral(0,1,(log(x,e)^2),dx)","2"),
            ("integral(0,pi/2,log(cos(x),e),dx)","-1.088793045"),
            ("integral(0,1.047197551,sqrt(tan(x)),dx)","0.787779048"),
            ("integral(0,1,log((x^2),e),dx)","-2"),
            ("integral(0,pi,x*sin(x)/(1+(cos(x)^2)),dx)","2.4674011"),
            ("integral(0,1,1/(x-2)/((1-x)^0.25)/((1+x)^0.75),dx)","-0.691183689"),
            ("integral(-1,1,cos(pi*x)/sqrt(1-x),dx)","-0.690494589"),
            ("integral(0,1,(x^2)*log(x,e)/((x^2)-1)/((x^4)+1),dx)","0.180671263"),
            ("integral(0,1,1/(1-2*x+2*(x^2)),dx)","1.570796327"),
            ("integral(0,1,exp(1-1/x)/sqrt((x^3)-(x^4)),dx)","1.772453851"),
            ("integral(0,1,exp(1-1/x)*cos(1/x-1)/(x^2),dx)","0.5"),
            ("integral(0,1,x/sqrt(1-(x^2)),dx)","1"),
            ("integral(0,1,((1-x)^4)*(x^4)/(1+(x^2)),dx)","0.001264489"),
            ("integral(0,1,(x^4)*((1-x)^4),dx)","0.001587302"),
            ("integral(0,1,atan(sqrt((x^2)+1))/(((x^2)+1)^(3.0/2.0)),dx)","0.590489271"),
            ("integral(-1,1,1/(1+(x^2)+(x^4)+(x^6)),dx)","1.408623404"),
            ("integral(0,pi/4,(pi/4-x*tan(x))*tan(x),dx)","0.141798826"),
            ("integral(0,pi/2,(x^2)/(sin(x)^2),dx)","2.17758609"),
            ("integral(0,pi/2,(log(cos(x),e)^2),dx)","2.046622024"),
            ("integral(0,1,(log(x,e)^2)/((x^2)+x+1),dx)","1.768047624"),
            ("integral(0,1,log(1+(x^2),e)/(x^2),dx)","0.877649146"),
            ("integral(0,1,atan(x)/(x*sqrt(1-(x^2))),dx)","1.384458393"),
            ("integral(0,1,(x^2)/(1+(x^4))/sqrt(1-(x^4)),dx)","0.392699082"),
            ("integral(1,10,exp(-(x^2))*(log(x,e)^2),dx)","0.014465126"),
            ("integral(-1,1,1/sqrt(1-(x^2)),dx)","3.141592654"),
            ("integral(0,1,((1+x)^2)*sin(2*pi/(1+x)),dx)","-1.257734711"),
            ("integral(0,1,x*((1-x)^0.1),dx)","0.432900433"),
            ("integral(0,1,log((sin(x)^3),e)*cos(x),dx)","-2.960136087"),
            ("integral(0,1,x/(exp(x)-1),dx)","0.777504634"),
            ("integral(0,1,1/(1+exp(x)),dx)","0.379885493"),
            ("integral(0,1,exp(x),dx)","1.718281828"),
            ("integral(0,1,1/(1+x),dx)","0.693147181"),
            ("integral(-1,1,0.92*cosh(x)-cos(x),dx)","0.479428227"),
            ("integral(0,1,1/(1+(x^4)),dx)","0.866972987"),
            ("integral(-1,1,1/((x^4)+(x^2)+0.9),dx)","1.582232964"),
            ("integral(-1,1,1/((x^2)+1.005),dx)","1.564396444"),
            ("integral(0,10,25*exp(-25*x),dx)","1"),
            ("integral(0,1,sqrt(50)*exp(-50*pi*(x^2)),dx)","0.5"),
            ("integral(0,10,50/(1+2500*(x^2))/pi,dx)","0.499363381"),
            ("integral(0,1,x*sqrt(x),dx)","0.4"),
            ("integral(0,1,(x^0.5),dx)","0.666666667"),
            ("integral(0,pi,cos(cos(x)+3*sin(x)+2*cos(2*x)+3*sin(2*x)+3*cos(3*x)),dx)","0.838676343"),
            ("integral(0,10,exp(-x/5)*(2+sin(2*x)),dx)","9.108239607"),
            ("integral(0,1,(x^(-1.0/3.0))*((1-x)^5),dx)","0.417685256"),
            ("integral(0,1,sin(pi*x),dx)","0.636619772"),
            ("integral(0,1,(x^0.25),dx)","0.8"),
            ("integral(0,6.283185307,x*sin(20*x)*cos(50*x),dx)","0.05983986"),
            ("integral(0,1,log(1/x,e)*(x^4),dx)","0.04"),
            ("integral(0,pi,cos(8*sin(x)-x),dx)","0.737131824"),
            ("integral(0,6.283185307,x*cos(x)*sin(30*x),dx)","-0.20967248"),
            ("integral(0,pi/2,1/(sqrt(1-0.81*(sin(x)^2))),dx)","2.280549138"),
            ("integral(0,1,log(x,e)*log(1-x,e),dx)","0.355065933"),
            ("integral(0,pi,(sin(2*x)^2),dx)","1.570796327"),
            ("integral(0,4,(x^(5.0/6.0))*((4-x)^(1.0/6.0))/(5-x)/(6-x)/(7-x),dx)","0.284205411"),
            ("integral(0,pi/2,1/(1+(tan(x)^3)),dx)","0.785398163"),
            ("integral(0,1,atan(sqrt((x^2)+1))/sqrt((x^2)+1)/((x^2)+1),dx)","0.590489271"),
            ("integral(0,pi,log(1-4*cos(x)+4,e),dx)","4.355172181"),
            ("integral(-pi/2,pi/2,1/(1+(cos(x)^x)),dx)","1.570796327"),
            ("integral(0,1,1/sqrt(abs(x-1)),dx)","2"),
            ("integral(0,1,1/sqrt(x)*log(1/x,e),dx)","4"),
            ("integral(0,1,1/(x^(1.0/4.0))*log(1/x,e),dx)","1.777777778"),
            ("integral(0,1,sin(x)/x,dx)","0.94608307"),
            ("integral(0,pi,(sin(x)^2)*(cos(x)^4),dx)","0.196349541"),
            ("integral(0,pi/4,log(1+tan(x),10),dx)","0.118214203"),
            ("integral(0,1,sin(sin(x)),dx)","0.430606103"),
            ("integral(0,2,x*cos((x^2)+1),dx)","-0.90019763"),
            ("integral(0,pi/2,(x^2)*((x^2)-2)*sin(x),dx)","-0.47915881"),
            ("integral(0,15,(x^3)/(exp(x)-1),dx)","6.492671131"),
            ("integral(0,1,log(x,e)/(1+x),dx)","-0.822467033"),
            ("integral(0,pi/2,sqrt(1-0.5*(sin(x)^2)),dx)","1.350643881"),
            ("integral(0,1,(log(x,e)^3),dx)","-6"),
            ("integral(-1,0.5,1/(pi*sqrt(1-(x^2))),dx)","0.666666667"),
            ("integral(-1,0.5,log((1+x)/(1-x),e)/4/log(2,e),dx)","-0.405639062"),
            ("integral(-1,1,(23.0/25.0*cosh(x)-cos(x)),dx)","0.479428227"),
            ("integral(0,1,2/(2+sin(10*pi*x)),dx)","1.154700538"),
            ("integral(0,1,sin(100*pi*x)/pi/x,dx)","0.498986809"),
            ("integral(0,pi/2,1/(1+cos(x)),dx)","1"),
            ("integral(-1,1,1/(1.005+(x^2)),dx)","1.564396444"),
            ("integral(0,1,4*pi*pi*x*sin(20*pi*x)*cos(2*pi*x),dx)","-0.634665183"),
            ("integral(0,1,1/(1+((230*x-30)^2)),dx)","0.013492486"),
            ("integral(0,1,50*((sin(50*pi*x)/(50*pi*x))^2),dx)","0.498986809"),
            ("integral(0,pi,cos(cos(x)+3*sin(x)+2*cos(2*x)+3*cos(3*x)),dx)","0.291018783"),
            ("integral(0,1,(x^63),dx)","0.015625"),
            ("integral(0,1,1/(x+0.5),dx)","1.098612289"),
            ("integral(0,1,sqrt(12.25-((5*x-3)^2)),dx)","3.121768371"),
            ("integral(0,1,10/(1+((10*x-4)^2)),dx)","2.731465313"),
            ("integral(0,1,1/sqrt(x*(1-x)),dx)","3.141592654"),
            ("integral(0,1,(x^(-3.0/4.0))*((1-x)^-0.25)/(3-2*x),dx)","1.949054259"),
            ("integral(0,pi,1/(5+4*cos(x)),dx)","1.047197551"),
            ("integral(0,1,log(x,e)*sqrt(x/(1-x)),dx)","-0.606789764"),
            //("integral(1.047197551,pi/2,log(abs((tan(x)+sqrt(7))/(tan(x)-sqrt(7))),e),dx)","0.888914928"), // 0.8924943049231653
            ("integral(0,1,1/(1+25*(x^2)),dx)","0.274680153"),
            ("integral(0,pi/2,(cos(x)^3),dx)","0.666666667"),
            ("integral(0,pi/4,1/(1+sin(x)),dx)","0.585786437"),
            ("integral(0,1,1/(1-(x^4)/2),dx)","1.143667254"),
            ("integral(0,1,1/(1+100*(x^2)),dx)","0.147112767"),
            ("integral(1,2,log(x,e)/x,dx)","0.240226507"),
            ("integral(1,2,1/(exp(x)-1),dx)","0.313261688"),
            ("integral(-4,4,1/(1+(x^2)),dx)","2.651635327"),
            ("integral(0,pi/2,1/(1+(sin(x)^2)),dx)","1.110720735"),
            //("integral(0,1,sqrt(abs((x^2)-0.25)),dx)","0.464742506"), // 0.4646409979121271 
            ("integral(0,1,log(sin(pi*x),e),dx)","-0.693147181"),
            ("integral(0,1,abs(x-0.4),dx)","0.26"),
            ("integral(0,1,exp(-2*abs(x-0.4)),dx)","0.624738412"),
            //("integral(0,1,log(abs(x-0.3),e),dx)","-1.610864302"), // -1.610864302 
            //("integral(0,1,1/((x+0.01)^5),dx)","24999999.76"), // 24999999.759742472
            ("integral(0,1,1/sqrt(x+0.0001),dx)","1.980099998"),
            ("integral(0,1,1/(x+0.0001),dx)","9.210440367"),
            ("integral(0,1,1/(((230*x-30)^2)+1),dx)","0.013492486"),
            ("integral(0,1,1/(x+0.01),dx)","4.615120517"),
            ("integral(0,6.283185307,x*sin(30*x)*cos(x),dx)","-0.20967248"),
            ("integral(0,6.283185307,exp(-x)*sin(10*x),dx)","0.098825006"),
            ("integral(0,1,x*((1-x)^2)/((1+x)^3),dx)","0.034264097"),
            ("integral(0,1,(x^12)*((1-x)^12)/16/(1+(x^2)),dx)","7.38424e-10"),
            ("integral(0,1,(x^12)*((1-x)^12)/16,dx)","9.24503e-10"),
            ("integral(0,1,atan(sqrt((x^2)+2))/sqrt((x^2)+2)/((x^2)+1),dx)","0.514041896"),
            ("integral(0,1,1/(1+(x^2)+(x^4)),dx)","0.728102913"),
            ("integral(0,1,((x+0.1)^5),dx)","0.29526"),
            ("integral(0,1,1/((x^2)+0.0001),dx)","156.079666"),
            ("integral(0,1,sqrt(x*(1-x)),dx)","0.392699082"),
            ("integral(0,1,1/(9+(x^6)),dx)","0.109445561"),
            ("integral(0,1,((x+0.01)^5),dx)","0.176920025"),
            ("integral(0,1,1/(1-0.99*(x^4)),dx)","2.067156144"),
            ("integral(0,1,x*exp(-3*(x^2)),dx)","0.158368822"),
            ("integral(0,1,(x^2)*log(exp(1)/x,e),dx)","0.444444444"),
            ("integral(0,0.707106781,(4*sqrt(2)-8*(x^3)-4*sqrt(2)*(x^4)-8*(x^5))/(1-(x^8)),dx)","3.141592654"),
            ("integral(0,1,1/(3-2*x)*1/sqrt(x*(1-x)),dx)","1.813799364"),
            ("integral(0,1,cos(2*pi*x)/sqrt(1-x),dx)","0.488253406"),
            ("integral(-1,1,2*(1-(x^2))/((tan(0.5)^2)+(x^2)),dx)","6.180232912"),
            ("integral(0,pi/2,1/sqrt(1-0.5*(sin(x)^2)),dx)","1.854074677"),
            ("integral(-1,1,2*(1-(x^2))/(cos(4*atanh(x))+cosh(2)),dx)","0.711943823"),
            ("integral(0,1,acos((cos(pi*x)^2))/3/sin(pi*x)+0.5,dx)","0.995555498"),
            ("integral(0,pi,sin(x),dx)","2"),
            ("integral(0,1,sin(x)*cos(x),dx)","0.354036709"),
            ("integral(1,9,sqrt(2*x+7),dx)","32.66666667"),
            ("integral(0,5,(x^3)*exp(-x),dx)","4.409844508"),
            ("integral(0,10,sin(10*x)*exp(-x),dx)","0.099006252"),
            ("integral(0,1,1/(1+(x^64)),dx)","0.989366989"),
            ("integral(0,1,sqrt(x)/(x-1)-1/log(x,e),dx)","0.036489974"),
            ("integral(0,1,exp((x^2)*((1-x)^2)),dx)","1.034141052"),
            ("integral(0,6.283185307,log(x,e)*sin(10*x),dx)","-0.471793074"),
            ("integral(0,pi,cos(8*sin(x)-x)/pi,dx)","0.234636347"),
            ("integral(0,6.283185307,x*sin(10*x)*cos(x),dx)","-0.634665183"),
            ("integral(-1,1,23*cosh(x)/25-cos(x),dx)","0.479428227"),
            ("integral(0,1,(x^3)*sin(10*pi*x)/sqrt(1-(x^2)),dx)","-0.15091664"),
            ("integral(0,1,cos(x)*log(x,e),dx)","-0.94608307"),
            ("integral(0,6.283185307,log(1+x,e)*sin(10*x),dx)","-0.197626808"),
            //("integral(0,2,(x^(pi/4))*sin(pi/(8-4*x)),dx)","1.011239091"), //1.013246846561779
            ("integral(0,1,(x^x),dx)","0.783430511"),
            ("integral(0,1,(x^-x),dx)","1.291285997"),
            ("integral(0,pi,(4+cos(x))*log(3+cos(x),e),dx)","13.98000201"),
            ("integral(-2,4,(x^3)-3*(x^2),dx)","-12"),
            ("integral(-1,1,2*sqrt(1-(x^2)),dx)","3.141592654"),
            ("integral(0,1,(x^3)*sin(5*pi*x),dx)","0.062113904"),
            ("integral(0.05,0.333333333,1/x*sin(1/x),dx)","-0.300410827"),
            ("integral(0,1,(x^2)/((1+(x^4))*sqrt(1-(x^4))),dx)","0.392699082"),
            ("integral(0,1,sqrt(x)/sqrt(1-x),dx)","1.570796327"),
            ("integral(1,e,log(x,e)/((1+log(x,e))^2),dx)","0.359140914"),
            ("integral(0,1,atan(x)/x/((x^2)+1),dx)","0.730181058"),
            ("integral(0,6.283185307,(cos(3*x)^2)/(5-4*cos(2*x)),dx)","1.178097245"),
            ("integral(0,pi/4,x*tan(x),dx)","0.185784536"),
            ("integral(0,pi/2,(x^2)/(1-cos(x)),dx)","3.374047367"),
            ("integral(0,1,(x^4)*((1-x)^4)/(1+(x^2)),dx)","0.001264489"),
            ("integral(-100,-10,(((x^2)-x)^2)/(((x^3)-3*x+1)^2),dx)","0.102670322596975"),
            ("integral(0,pi,cos(sin(x)-x),dx)","1.382459687"),
            ("integral(-1,1,1/pi/sqrt(1-(x^2)),dx)","1"),
            ("integral(-1,0.5,1.0/4.0/log(2,e)*log((1+x)/(1-x),e),dx)","-0.405639062"),
            ("integral(0,1,((1+x)^2)*exp(-x)/(1+(x^2))^2,dx)","0.816060279"),
            ("integral(0,1,log(1-x,e)/x,dx)","-1.644934067"),
            ("integral(0,0.5,x/(1-x),dx)","0.193147181"),
            ("integral(0,pi/2,1/(1+(tan(x)^sqrt(2))),dx)","0.785398163"),
            ("integral(-1,1,sqrt(1-(x^4)),dx)","1.74803837"),
            ("integral(0,1,1/(((x-0.3)^2)+0.01)+1/(((x-0.9)^2)+0.04)-6,dx)","29.8583254"),
            ("integral(-1,1,cos((x^2))/sqrt(1-(x^2)),dx)","2.587367762"),
            ("integral(0,0.5,(exp(2*x)),dx)","0.859140914"),
            ("integral(0,1,(x^0.1),dx)","0.909090909"),
            ("integral(0,2,(x^4)*log(x+sqrt((x^2)+1),e),dx)","8.15336412"),
            ("integral(-2,2,(x^3)*exp(x),dx)","19.92085296"),
            ("integral(1,3,100/(x^2)*sin(10/x),dx)","-1.426024756"),
            ("integral(-1,1,(x^3)/sqrt(1-(x^2))*sin(3*x),dx)","0.556151443"),
            //("integral(0,5,(x^15)*exp(x-1),dx)","4.01146e+11"), // 401146603635.87866
            ("integral(-1,1,1/(x-2),dx)","-1.098612289"),
            ("integral(0,1,sin(exp(x))/sqrt(x),dx)","1.77247908"),
            ("integral(0,4,((x^2)+2*x+4)/((x^4)-7*(x^2)+2*x+17),dx)","2.501822871"),
            ("integral(0,1.047197551,(tan(x)^(1/pi)),dx)","0.853348094"),
            //("integral(0,pi,5*sin(x)+(9*x-4)*(9*x-8)*(3*x-4)*(9*x-10)*(pi-2*x)/(1+((90*x-110)^4)),dx)","9.880869774"), // 9.87728400819037
            ("integral(-4,4,-log(cos(pi/2*tanh(pi/2*sinh(x))),e)*pi/2*cosh(x)/(cosh(pi/2*sinh(x))^2),dx)","1.386294361"),
            ("integral(0,1,1/(16*((x-pi/4)^2)+1/16),dx)","2.77878442"),
            ("integral(0,pi,cos(64*sin(x)),dx)","0.290880102"),
            ("integral(0,1,exp(20*(x-1))*sin(256*x),dx)","-0.000148594"),
            ("integral(-1,1,1/(pi*sqrt(1-(x^2))),dx)","1"),
            ("integral(0,1,1.0/4.0/log(2,e)*log((1+x)/(1-x),e),dx)","0.5"),
            ("integral(-1,1,2/pi*sqrt(1-(x^2)),dx)","1"),
            ("integral(-1,1,2/pi/(1+(x^2)),dx)","1"),
            //("integral(-10,10,(x^2)/(1+4*x+3*(x^2)-4*(x^3)-2*(x^4)+2*(x^5)+(x^6)),dx)","3.141592654"), // 3.1407849081390626
            ("integral(-10,20,2/(1+(x^2))+1/(1+((x-10)^2)),dx)","8.975896816"),
            ("integral(0,50,sin(x)/log(1+x,e),dx)","1.795962557"),
            ("integral(0,1,tan(pi*x/2)*sin(4*pi*x),dx)","-1"),
            ("integral(0,pi,cos(sin(x)),dx)","2.403939431"),
            ("integral(0,6.283185307,x*pi*sin(30*x)/sqrt(4*pi*pi-(x^2)),dx)","-1.271629809"),
            ("integral(0,1,(x^2)*log(x,e)*log(x+1,e)/(x+1),dx)","-0.030262202"),
            ("integral(0,10,(abs(sin(x)/x)^2),dx)","1.518645804"),
            ("integral(0,10,3*(x^4)*log(x,e),dx)","126155.1056"),
            ("integral(0,pi,((pi-x)^2)*log(2*(sin(x/2)^2),e),dx)","-22.26946363"),
            ("integral(0,pi/4,(x^2)/(sin(x)^2),dx)","0.843511842"),
            ("integral(0,1,(16*x-16)/((x^4)-2*(x^3)+4*x-4),dx)","3.141592654"),
            ("integral(0,1,(x^4)*(1-(x^4))/(1+(x^2)),dx)","0.057142857"),
            ("integral(0,1,(2^x)*x/((2^x)-1),dx)","1.711857371"),
            ("integral(0,1,(exp(-x)-exp(-10*x)),dx)","0.532125099"),
            ("integral(-1,1,exp(x/(1+(x^2))),dx)","2.145070539"),
            ("integral(0,6.283185307,exp(sin(x)),dx)","7.954926521"),
            ("integral(0,1,2*(exp(-9*(x^2))+exp(-1024*((x-0.25)^2)))/sqrt(pi),dx)","0.39582597"),
            ("integral(0,10,50/(pi*(2500*(x^2)+1)),dx)","0.499363381"),
            ("integral(0,1,1/sqrt(abs(x)),dx)","2"),
            ("integral(0,1,2*(exp(-9*(x^2))+exp(-1024*((x-0.25)^2)))/sqrt(pi),dx)","0.39582597"),
            ("integral(0,1,1/sqrt(1-(x^2)*(sin(x)^2)),dx)","1.122801998"),
            ("integral(0,1,log(1+x,e)/x,dx)","0.822467033"),
            ("integral(0,2,(x^4)*log(x+sqrt((x^2)+1),e),dx)","8.15336412"),
            ("integral(0,pi/2,cos(x)*((x^2)+x+1),dx)","2.038197427"),
            ("integral(0,2,6*x-(x^4)-1,dx)","3.6"),
            ("integral(-2,2,exp(x)+x-2,dx)","-0.746279184"),
            ("integral(-3,3,exp(x)-4*x-4+4*log(4,e),dx)","29.30681452"),
            ("integral(1,2,exp(x)-5*x+3,dx)","0.17077427"),
            ("integral(-5,5,exp(x)-20*x+90,dx)","1048.406421"),
            ("integral(-2,2,(x^3)-x-1,dx)","-4"),
            ("integral(-3,3,(x^3)-3*(x^2)+4,dx)","-30"),
            ("integral(-2,2,(x^9)-(x^8)+(x^7)-(x^6)+(x^5)-(x^4)-(x^3)+2*(x^2)-x+0.5,dx)","-150.4825397"),
            ("integral(-5,5,2*(x^4)-9*exp(x)-22.5,dx)","939.3422096"),
            ("integral(1,10,sqrt(x)-log(x,e)-0.7,dx)","0.089333471"),
            ("integral(-10,10,7*sin(x)-exp(-x)*cos(x)-0.7,dx)","15218.32136"),
            ("integral(-5,5,exp(x)-20,dx)","-51.59357884"),
            ("integral(1,e,1/x/(1+(log(x,e)^2)),dx)","0.785398163"),
            ("integral(0,4,sqrt(1+sqrt(x)),dx)","6.075895918"),
            ("integral(0,1,1/sqrt(sin(x)),dx)","2.034805319"),
            ("integral(0,pi,cos(100*sin(x)),dx)","0.0627874"),
            //("integral(0,pi,(0.1*cos(100*sin(x))-1)*sign(x-1),dx)","-1.137541289"), // sign function not support.
            ("integral(-1,1,1/((x^6)+0.9),dx)","1.992252408"),
            ("integral(-1,1,sqrt(abs(x+0.5)),dx)","1.460447132"),
            ("integral(0,1,(sin(50*pi*x)^2),dx)","0.5"),
            ("integral(0,1,x/(exp(x)+1),dx)","0.17055735"),
            //("integral(0,1,(1/cosh(10*(x-0.2))^2)+(1/cosh(100*(x-0.4))^4)+(1/cosh(1000*(x-0.6))^6),dx)","0.210802736"), // 0.21025937517176302
            //("integral(0,1,log(abs(x-0.7),e),dx)","-1.610864302"), // -1.6093541136756688
            ("integral(0,6.283185307,exp(cos(x)),dx)","7.954926521"),
            ("integral(0,1,1/((x^(1.0/2.0))+(x^(1.0/3.0))),dx)","0.841116917"),
            ("integral(0,pi,exp(-x)*sin(50*x),dx)","0.01912807"),
            ("integral(2,7,cos(x)+5*cos(1.6*x)-2*cos(2*x)+5*cos(4.5*x)+7*cos(9*x),dx)","-4.527569625"),
            ("integral(0,pi,exp(x)*cos(x),dx)","-12.07034632"),
            ("integral(0,1,sqrt(-log(x,e)),dx)","0.886226925"),
            //("integral(-1,1,exp(-20*x),dx)","24258259.77"), // 0.8862269254527566
            ("integral(0,1,2*(x^2)/((x-1)*(x+1))-x/log(x,e),dx)","0.036489974"),
            ("integral(0,1,(x^2)*log(1/x,e),dx)","0.111111111"),
            ("integral(-1,1,23.0/50.0*(exp(x)+exp(-x))-cos(x),dx)","0.479428227"),
            ("integral(0,pi,cos(32*sin(x)),dx)","0.433788003"),
            ("integral(0,1,(abs(x-1.0/3.0)^2),dx)","0.111111111"),
            ("integral(0,1,(abs(x-pi/4)^2),dx)","0.164785445"),
            ("integral(0,1,exp(20*(x-1))*sin((2^5)*x),dx)","-0.011001836"),
            ("integral(0,6.283185307,(1-(sin(pi/12)^2))/(1-(sin(pi/12))*cos(x)),dx)","6.06909096"),
            ("integral(0,1,sqrt(x)*log(x,e),dx)","-0.444444444"),
            //("integral(0,3,(x^3)*log(abs(((x^2)-1)*((x^2)-2)),e),dx)","52.74074838"), // 52.76590865695036
            //("integral(0,1,1/sqrt(abs((x^2)+2*x-2)),dx)","1.504622762"), 1.5055901110867347
            ("integral(0,1,(x^0.2),dx)","0.833333333"),
            ("integral(0,1,sqrt(x)*((1-x)^0.3),dx)","0.474421155"),
            ("integral(0,1,(x^(5.0/2.0)),dx)","0.285714286"),
            ("integral(0,pi/2,((x^2)+x+1)*cos(x),dx)","2.038197427"),
            ("integral(0,1,1/(1-0.998*(x^2)),dx)","3.803756515"),
            ("integral(0,1,1-((((x-pi/(2*exp(1)))^2))^(1.0/3.0)),dx)","0.61692669"),
            ("integral(0,pi/2,log(2*sin(x/2),e),dx)","-0.915965594"),
            ("integral(0,1,exp(x)/(exp(x)-0.99),dx)","5.152297938"),
            ("integral(0,1,(3+(x-1)*exp(x))/((3-exp(x))^2),dx)","3.549646778"),
            ("integral(0,1,exp(x)/((3-exp(x))^2),dx)","3.049646778"),
            ("integral(1,1.5,1+(tan(x)^2),dx)","12.54401222"),
            ("integral(0,1,(2*(1-x)*sin(x)+cos(x))/sqrt(1-x),dx)","2"),
            ("integral(0,1,(1-x^(1.0/4.0))^4,dx)","0.014285714"),
            ("integral(0,1,5/(1-exp(-5))*exp(-5*x),dx)","1"),
            ("integral(0,1,100*exp(-100*x),dx)","1"),
            ("integral(0,1,1/(1-0.98*(x^2)),dx)","2.670965315"),
            ("integral(0,2,x*(x-2)*log(x/2,e),dx)","1.111111111"),
            ("integral(0,2,((x-15)^3)*log(x/2,e),dx)","6114"),
            ("integral(0,1,((x^(1.0/2.0))-(x^(-1.0/2.0)))/(1+x),dx)","-1.141592654"),
            ("integral(0,1,(x^0.5)/((1-x)^0.5),dx)","1.570796327"),
            ("integral(0,1,((x^2)+x)/(1+(x^5)),dx)","0.6606532"),
            ("integral(0,1,(1-sqrt(x))^2,dx)","0.166666667"),
            ("integral(0,1,(x^2)*(1-(x^5))^(-3.0/5.0),dx)","0.6606532"),
            ("integral(0,1,1/(1-x)-3*(x^2)/(1-(x^3)),dx)","1.098612289"),
            ("integral(0,1,((x^(1.0/2.0))-(x^(-1.0/2.0)))*x/(1-(x^2)),dx)","-0.429203673"),
            ("integral(0,1,((x^3)+(x^(7.0/2.0))-2*(x^7))/(1-x),dx)","1.386294361"),
            ("integral(0,pi,sin(x)/sqrt(1-4*cos(x)+4),dx)","1"),
            ("integral(0,pi/2,tan(x)/((cos(x)^3)+1/(cos(x)^3)),dx)","0.261799388"),
            ("integral(0,pi/2,sin(4*sin(x))*sin(2*x),dx)","0.232221499"),
            //("integral(0,pi/2,sin(4*tan(x))*sin(2*x),dx)","0.115080553"), // 0.11521694599450413
            ("integral(0,1,1/(1-x)*log(x,e),dx)","-1.644934067"),
            ("integral(0,1,log((1-x)/x,e)/(1+(x^2)),dx)","0.272198261"),
            ("integral(0,1,(x^3)/(1-x)-3*(x^11)/(1-(x^3)),dx)","1.098612289"),
            ("integral(0,3,x*exp(-16*(x^2)),dx)","0.03125"),
            ("integral(0,1,x*exp(x)/((1+x)^2),dx)","0.359140914"),
            ("integral(0,0.693147181,x/(exp(x)+2*exp(-x)-2),dx)","0.272198261"),
            ("integral(0,1,(3*exp(1-(x^(-3)))/(1-(x^3))-exp(1-1/x)/(1-x))/x,dx)","-1.098612289"),
            ("integral(0,1,x/sqrt(cosh(6)-cosh(6*x))/sinh(3*x),dx)","0.01812547"),
            ("integral(0,pi,sin(3*x)*cos(2*x)/sin(x),dx)","3.141592654"),
            ("integral(0,pi,sin(3*x)/sin(x),dx)","3.141592654"),
            ("integral(0,pi/2,sin(5*x)/sin(x),dx)","1.570796327"),
            ("integral(0,pi,cos(3*x)/(1+cos(x)/2),dx)","-0.069787332"),
            ("integral(0,pi,sin(3*x)*sin(x)/(1-4*cos(x)+4),dx)","0.09817477"),
            ("integral(0,pi,(cos(3*x)-0.5*cos(4*x))/(1-cos(x)+0.25),dx)","0.392699082"),
            ("integral(0,1,1/(1-(x^2)/2),dx)","1.24645048"),
            ("integral(0,pi/2,(cos(x)^2)*sin(4*x)/tan(x),dx)","1.570796327"),
            ("integral(0,pi/2,(cos(x)^3)*sin(4*x)/sin(x),dx)","1.570796327"),
            ("integral(0,1,1/(1+10*(x^2)),dx)","0.399876005"),
            ("integral(0,pi,(sin(x)^3)/(4+3*cos(x)),dx)","0.384393665"),
            ("integral(0,1.047197551,sqrt(tan(x))/(sin(x)+cos(x))/sin(x),dx)","1.842060081"),
            ("integral(0,pi,x*sin(x)/(1-cos(x)),dx)","4.355172181"),
            ("integral(0,pi,(x-sin(x))/(1-cos(x)),dx)","2"),
            ("integral(-pi,pi,1/(1-6*cos(x)+9),dx)","0.785398163"),
            ("integral(0,pi/2,x/((sin(x)+3*cos(x))^2),dx)","0.361377669"),
            ("integral(0,pi,x/(9*(cos(x)^2)+16*(sin(x)^2)),dx)","0.411233517"),
            ("integral(0,pi/2,(1-x/tan(x))/(sin(x)^2),dx)","0.785398163"),
            ("integral(0,1,1/(1+5*(x^2)),dx)","0.514412801"),
            ("integral(0,pi/2,(x^3)*cos(x)/(sin(x)^3),dx)","1.328486843"),
            ("integral(0,1,x*sin(10*pi*x),dx)","-0.031830989"),
            ("integral(0,pi,exp(3*cos(x))*sin(x),dx)","6.678583285"),
            ("integral(0,pi,exp(4*cos(x))*sin(4*sin(x))/sin(x),dx)","85.73380338"),
            ("integral(0,pi/2,x*exp(-4*(tan(x)^2))*(4-(cos(x)^2))/(cos(x)^4)*tan(x),dx)","0.221556731"),
            ("integral(-1,1,1/(1+(x^2)+(x^4)),dx)","1.456205826"),
            ("integral(0,1,1/sqrt(log(1/x,e)),dx)","1.772453851"),
            ("integral(0,pi/2,log(sin(x),e),dx)","-1.088793045"),
            ("integral(0,1,1/sqrt(x)*log(log(1/x,e),e),dx)","0.231863031"),
            ("integral(0,pi,log(4+2*cos(x),e),dx)","4.137345254"),
            ("integral(0,9.424777961,log(1-8*cos(x)+16,e),dx)","26.13103308"),
            ("integral(0,pi/2,log((1+sin(1)*(cos(x)^2))/(1-sin(1)*(cos(x)^2)),e),dx)","1.640659389"),
            ("integral(0,pi/2,log(2*tan(x),e),dx)","1.088793045"),
            ("integral(0,pi/2,log(9+16*(tan(x)^2),e),dx)","6.113257029"),
            ("integral(0,1,(x^2)+3*(x^3),dx)","1.083333333"),
            ("integral(0,1,(1-x)*log(x,e)/(1+x),dx)","-0.644934067"),
            ("integral(0,1,x*log(x,e)/((1+(x^2))^2),dx)","-0.173286795"),
            ("integral(0,1,1/(1-x)+x*log(x,e)/((1-x)^2),dx)","0.644934067"),
            ("integral(0,1,x*log(x,e)/sqrt(1-(x^4)),dx)","-0.272198261"),
            ("integral(0,1,x*log(x,e)/(((1-(x^3))^2)^(1/3)),dx)","-0.298679853"),
            ("integral(0,1,(log(x,e)^2)/((x^2)-x+1),dx)","2.210059529"),
            ("integral(0,1,(1-x)/(1+x)/log(x,e),dx)","-0.451582705"),
            ("integral(0,1,(x^2)/sqrt(log(1/x,e)),dx)","1.023326708"),
            ("integral(0,1,1/log(x,e)+1/(1-x),dx)","0.577215665"),
            ("integral(0,1,1/(pi*pi+(log(x,e)^2))/(1+(x^2)),dx)","0.068309886"),
            ("integral(0,1,(x*log(x,e)+1-x)/x/(log(x,e)^2)*log(1+x,e),dx)","0.241564475"),
            ("integral(0,1,x*exp(x)*log(1-x,e),dx)","-1.718281828"),
            ("integral(0,pi/2,(sin(x)^3)*log(sin(x),e)/sqrt(1+(sin(x)^2)),dx)","-0.076713205"),
            ("integral(0,pi/2,x/(1+sin(x)),dx)","0.693147181"),
            ("integral(0,pi/4,log(1+tan(x),e),dx)","0.272198261"),
            ("integral(0,pi/4,log(1/tan(x)-1,e),dx)","0.272198261"),
            ("integral(0,1, log(log(1/x,e),e)/sqrt(log(1/x,e))  ,dx)","-3.480230907"),
            ("integral(0,1,log(x,e)/(1+(x^2)),dx)","-0.915965594"),
            ("integral(0,1,log(x,e)/sqrt(1-(x^2)),dx)","-1.088793045"),
            ("integral(0,1,sqrt(1-(x^2))*log(x,e),dx)","-0.937095604"),
            ("integral(0,1,(log(x,e)^2)*(1+(x^2))/(1+(x^4)),dx)","2.055445172"),
            ("integral(0,1,(log(x,e)^3)/(1+x),dx)","-5.682196977"),
            ("integral(0,1,(log(x,e)^4)/(1+(x^2)),dx)","23.90778787"),
            ("integral(0,1,(1-x)/(1+x)*(x^2)/(1+(x^2))/log(x,e),dx)","-0.105009115"),
            ("integral(0,1,((x^3)-(x^2))/log(x,e),dx)","0.287682072"),
            ("integral(0,1,((x^4)-(x^3))*(x^4)/log(x,e),dx)","0.117783036"),
            // ("integral(0,1,((x^5)-1)/x/(log(x,e)^2)-5/log(x,e),dx)","3.047189562"), // 3.0485963795584246
            ("integral(0,1,log((1+x)/2,e)/(1-x),dx)","-0.582240526"),
            ("integral(0,1,log(1+x,e)/((3*x+3)^2),dx)","0.017047379"),
            ("integral(0,1,log(1+x,e)*(1+(x^2))/((1+x)^4),dx)","0.088395384"),
            ("integral(0,1,log((1+x)/(1-x),e)/(1+(x^2)),dx)","0.915965594"),
            ("integral(0,1,log(log(1/x,e),e)/(1+x),dx)","-0.240226507"),
            ("integral(0,1,(1-x)*exp(-x)*log(x,e),dx)","-0.632120559"),
            ("integral(0,pi/2,log(sin(x),e)*(sin(x)^2),dx)","-0.151697441"),
            ("integral(0,pi/2,sin(x)*log(cot(x/2),e),dx)","0.693147181"),
            // ("integral(0,pi,log(1+cos(x)/2,e)/cos(x),dx)","1.644934067"), // 1.6387981416049242
            ("integral(0,pi/2,log(sin(x),e)*tan(x),dx)","-0.411233517"),
            ("integral(1,11,exp(x)*sin(2*x),dx)","23841.77876"),
            ("integral(-1,1,(x^4)*(sin(pi*x)^2),dx)","0.11407779"),
            ("integral(0,pi/4,(sec(x)^3),dx)","1.147793575"),
            ("integral(0,1,-log(1-x,e)/(1-x)*(log(x,e)^2),dx)","0.541161617"),
            ("integral(0,1,1/sqrt(x)*1/sqrt(1-x),dx)","3.141592654"),
            ("integral(-1,1,(4*(x^3)-1)/(2*(x^2)+1),dx)","-1.351021718"),
            ("integral(0,0.5,2/(2*(x^2)-1),dx)","-1.24645048"),
            ("integral(0,1,atan((x+1)/3)-atan((x-1)/3),dx)","0.624418037"),
            ("integral(-1,1,cos(20*(x^2)),dx)","0.325307509"),
            ("integral(0,1,1/(1-log(x,e))/sqrt(-log(x,e)),dx)","1.343293426"),
            ("integral(0,pi/4,x/sin(x)/cos(x),dx)","0.915965594"),
            // ("integral(-pi/2,pi/2,x*(sin(x)^-1),dx)","3.663862377"), NaN on xcas and this
            ("integral(0,pi/4,log(cot(x),e),dx)","0.915965594"),
            ("integral(0,1,log(log(1/x,e),e),dx)","-0.577215665"),
            ("integral(0,1,exp(x)*cos(10*x),dx)","-0.178899603"),
            ("integral(0,1,atan(x)/x,dx)","0.915965594"),
            ("integral(0,5,sin(3*x)*cos(5*x)/x,dx)","-0.035681237"),
            ("integral(0,pi/2,1/(4+3*cos(x)),dx)","0.273167869"),
            ("integral(0,6.283185307,1/((4+3*sin(x))^2),dx)","1.357040471"),
            ("integral(0,1,(sin(5*x)^3),dx)","0.07812254"),
            ("integral(0,1,x/(1+sin(3*x)),dx)","0.303855179"),
            ("integral(0,1,cos(3*x)/(1+cos(3*x)),dx)","-3.700473316"),
            ("integral(-0.1,0.1,tan(3*x)/(tan(3*x)-1),dx)","-0.006603753"),
            ("integral(0,1,(sec(x)^2),dx)","1.557407725"),
            ("integral(0,1,1/(sec(x)+1),dx)","0.45369751"),
            ("integral(0,1,sin(3*x)*cos(3*x),dx)","0.003319143"),
            ("integral(0,1,sec(x)*tan(x),dx)","0.850815718"),
            ("integral(-1,1,(x^2)*(cos(3*pi*x/2)^2),dx)","0.310817515"),
            ("integral(0,1,x/((x^2)+9)*log((x^2)+9,e),dx)","0.118525567"),
            ("integral(5,10,1/x/log(x,e),dx)","0.35814745"),
            ("integral(10,20,1/exp(x)*(1/x-log(x,e)),dx)","-0.000104531"),
            ("integral(-2,2,1.0/5.0*(1.0/100.0*(322+3*x*(98+x*(37+x)))-24*x/(1+(x^2))),dx)","3.76"),
            ("integral(-1,1,(x^2)*(sin(3*x)^2),dx)","0.323972609"),
            ("integral(-1,1,x*sin(3*x),dx)","0.691355"),
            ("integral(-1,1,1/(1+cos(3*x)),dx)","9.400946631"),
            ("integral(-1,1,cos(3*x)/(1+cos(3*x)),dx)","-7.400946631"),
            ("integral(-1,1,(tan(x)^2),dx)","1.114815449"),
            ("integral(0,1,(log(1/x,e)^5),dx)","120"),
            ("integral(0,1,(x^8)*((1-x)^4),dx)","0.0001554"),
            ("integral(5,10,acosh(4*x),dx)","20.37430572"),
            ("integral(1,10,(4*x+3)/(6*(x^2)+3*x+8),dx)","1.392971774"),
            ("integral(0,1,cos(pi*(x^2)/2),dx)","0.7798934"),
            ("integral(0,1,sin(pi*(x^2)/2),dx)","0.438259147"),
            ("integral(0,1,1/(3+4*exp(5*x)),dx)","0.03697167"),
            ("integral(0,1,(x^4)*exp(3*x),dx)","2.628900076"),
            ("integral(0,1,x*exp(3*x)/((1+3*x)^2),dx)","0.44682047"),
            ("integral(0,1,(sinh(x)^5),dx)","0.310001629"),
            ("integral(0,1,(cosh(x)^5),dx)","2.705569517"),
            ("integral(0,1,(sinh(x)^4)*(cosh(x)^2),dx)","0.630014711"),
            ("integral(0,1,(sinh(x)^3)*(cosh(x)^3),dx)","0.915916015"),
            ("integral(0,1,sinh(x)*(cosh(x)^4),dx)","1.549738311"),
            ("integral(1,5,1/sinh(x),dx)","0.758460735"),
            ("integral(1,5,1/cosh(x),dx)","0.691551153"),
            ("integral(0,1,sinh(x)/cosh(x),dx)","0.43378083"),
            ("integral(0,1,(sinh(x)^3)/(cosh(x)^2),dx)","0.191134908"),
            ("integral(1,5,cosh(x)/sinh(x),dx)","4.145368057"),
            ("integral(1,5,(cosh(x)^2)/sinh(x),dx)","73.42532862"),
            ("integral(1,5,1/sinh(x)/cosh(x),dx)","0.272250669"),
            ("integral(0,1,sinh(2*x)/(cosh(x)^2),dx)","0.867561661"),
            ("integral(0,1,sinh(x)/(cosh(x)+sinh(x)),dx)","0.283833821"),
            ("integral(0,1,1/(cosh(x)-sinh(x)),dx)","1.718281828"),
            ("integral(1,5,1/(1-(cosh(x)^2)),dx)","-0.312944482"),
            ("integral(0,1,x*sinh(x),dx)","0.367879441"),
            ("integral(0,1,x*cosh(x),dx)","0.632120559"),
            ("integral(1,5,x/(cosh(x)^2),dx)","0.364834478"),
            ("integral(1,5,x/(1+cosh(x)),dx)","1.084047012"),
            ("integral(0,1,(sin(x)^2)*(cos(x)^2),dx)","0.148650078"),
            ("integral(0,1,sin(x)*(cos(x)^4),dx)","0.190790965"),
            ("integral(0,1,(sin(x)^4)*(cos(x)^4),dx)","0.03031619"),
            ("integral(0,1,(sin(x)^3)/(cos(x)^2),dx)","0.391118024"),
            ("integral(0,1,sin(x)/(cos(x)^4),dx)","1.780001358"),
            ("integral(1,2,cos(x)/(sin(x)^3),dx)","0.101416245"),
            ("integral(1,1.1,1/((sin(x)^4)*(cos(x)^4)),dx)","2.934722013"),
            ("integral(0,1,cos(2*x)/(cos(x)^2),dx)","0.442592275"),
            ("integral(1,2,sin(3*x)/(sin(x)^3),dx)","-0.700749489"),
            ("integral(0,1,cos(3*x)/(cos(x)^3),dx)","-0.672223174"),
            ("integral(1,2,cos(log(x,e)),dx)","0.908200178"),
            ("integral(0,1,cos(x)/((1-0.01*(sin(x)^2))^(3.0/2.0)),dx)","0.844466016"),
            ("integral(0,1,cosh(x)*cos(x),dx)","0.966710748"),
            ("integral(0,3,(x^2)*exp(-x*log(3,e)),dx)","0.964934761"),
            ("integral(0,3,x*exp(-x*log(3,e)),dx)","0.69671126"),
            ("integral(0,2,((sin(2*pi*x)+cos(pi*x))/pi/(2*x+1))*2*(-1),dx)","-0.128291943"),
            ("integral(0,2,(sin(pi*(x-0.5))-sin(2*pi*(x-0.5)))/pi/(x-0.5),dx)","-0.174295012"),
            ("integral(0,2,1+exp(-x)*sin(8*(x^(2.0/3.0))),dx)","2.01627972"),
            ("integral(0,3,3*exp(-x)*sin((x^2))+1,dx)","3.830868396"),
            ("integral(0,2,exp(-2*x)*(14*x-11*(x^2)),dx)","1.08426041"),
            ("integral(0,2,(x^10)*exp(4*(x^3)-3*(x^4)),dx)","7.258395171"),
            ("integral(0,2,2+cos(2*sqrt(x)),dx)","3.459997672"),
            ("integral(0,2,sin(pi*x)/pi/x,dx)","0.451411667"),
            ("integral(0,1,(x^4)*log(x+sqrt((x^2)+1),e),dx)","0.150948118"),
            ("integral(0,1,x*exp(x),dx)","1"),
            ("integral(0,1,atan(x),dx)","0.438824573"),
            ("integral(0,1,exp(x)*cos(x),dx)","1.378024614"),
            ("integral(-1,1,pi/2*cosh(x)*sin(exp(pi/2*sinh(x))),dx)","1.260710779"),
            ("integral(0,1,4*(x^3)*sqrt((x^4)+7),dx)","2.738105214"),
            ("integral(0,1,x*cos(x),dx)","0.381773291"),
            ("integral(0,1,(cos(x)^2),dx)","0.727324357"),
            ("integral(0,1,(tan(x)^2)*(sec(x)^4),dx)","3.091663935"),
            ("integral(0,1,(3*x+6)/((x^2)+5*x+4),dx)","1.139434283"),
            ("integral(0,1,x/((x^2)+4),dx)","0.111571776"),
            ("integral(0,1,1/((x^2)+4),dx)","0.231823805"),
            ("integral(0,1,x/(((x^2)+4)^2),dx)","0.025"),
            ("integral(0,1,tan(x),dx)","0.61562647"),
            ("integral(0,1,sec(x),dx)","1.226191171"),
            ("integral(0,1,exp(-((x^2))),dx)","0.746824133"),
            ("integral(1,2,(((2*x+3/x))^2),dx)","25.83333333"),
            ("integral(0,1,(x^(0.1))*(1.2-x)*(1-exp(20*(x-1))),dx)","0.602298071"),
            ("integral(-1,1,1/(9+(x^2)),dx)","0.21450037"),
            ("integral(-1,1,sqrt(abs(x-0.5)),dx)","1.460447132"),
            ("integral(0,1,sin(1-30*(x^2)),dx)","0.02181621"),
            ("integral(0,2,(2+cos(1+(x^(3.0/2.0)))*exp(0.5*x)/sqrt(1+sin(x)/2))*exp(0.5*x),dx)","3.70915604"),
            ("integral(-1,1,1/(1+((x+3)^2)),dx)","0.218668946"),
            ("integral(-1,1,exp(-x)/(1+(x^2)),dx)","1.795521283"),
            ("integral(-1,1,log(1+x,e)*log(1-x,e),dx)","-1.101550828"),
            ("integral(-8,23,-(x^3)/10+23*x-3.5,dx)","-1654.625"),
            ("integral(0,1,(x^25)*((1-x)^2),dx)","0.00010175"),
            ("integral(0,2,(x^10)-10*(x^8)+33*(x^6)-40*(x^4)+16*(x^2),dx)","7.388167388"),
            ("integral(0,1,exp(-x)*sin(x)/x,dx)","0.606073628"),
            ("integral(0,1,((x^2)*log(x,e))/((x^2)-1)/((x^4)+1),dx)","0.180671263"),
            ("integral(0,pi/2,asin(sqrt(2)/2*sin(x))*sin(x)/sqrt(4-2*(sin(x)^2)),dx)","0.384946473"),
            ("integral(0,1,x/(1-exp(-6*sinh(x))),dx)","0.543061029"),
            ("integral(0,1,tanh(pi/2*sinh(x)),dx)","0.60371432"),
            ("integral(-3,3,(x^3)+(x^2)+5*x+3,dx)","36"),
            ("integral(0,1,(sin(x)^3)/((sin(x)^3)+(cos(x)^3)),dx)","0.243997012"),
            ("integral(-1,1,exp(-x)*sin(x),dx)","-0.663493667"),
            ("integral(0,1,log(x+sqrt(1+(x^2)),e),dx)","0.467160025"),
            ("integral(0,1,1/sqrt(exp(2*x)+1),dx)","0.521323942"),
            ("integral(0,1,(sec(x)^8)*tan(x),dx)","17.08637016"),
            ("integral(-1,1,exp(-x)/(1+(x^4)),dx)","1.989031507"),
            ("integral(0,1,8*exp(-8*x),dx)","0.999664537"),
            ("integral(0,1,1+cos(1.95*pi*x),dx)","0.974464289"),
            ("integral(0,1,exp(-x)/sqrt(x),dx)","1.493648266"),
            ("integral(-1,1,exp(-x)*cos(x),dx)","1.933421496"),
            ("integral(-1,1,exp(-x)*(x^2),dx)","0.878884623"),
            ("integral(-1,1,100*exp(-200*(x^2)),dx)","12.53314137"),
            ("integral(0,2,(14*x-11*(x^2))*exp(-2*x),dx)","1.08426041"),
            ("integral(8,30,2000*log(140000/(140000-2100*x),e)-9.8*x,dx)","11061.33554"),
            ("integral(-0.01,0.01,1/((x^2)+10^-6),dx)","2942.255349"),
            ("integral(0,1,1+exp(-25*x)/2,dx)","1.02"),
            ("integral(0,0.5,1/(log(1/x,e)^3)/x,dx)","1.040684491"),
            ("integral(0,pi/4,exp(3*x)*sin(2*x),dx)","2.588628633"),
            ("integral(0,1,x*exp(x)/((x+1)^2),dx)","0.359140914"),
            ("integral(0,pi/2,5/(exp(pi)-2)*exp(2*x)*cos(x),dx)","1"),
            ("integral(-10,10,-((x^3)+23*x-3.5),dx)","70"),
            ("integral(-1,1,10*exp(-100*(x^2)),dx)","1.772453851"),
            ("integral(0,1,(x^3),dx)","0.25"),
            ("integral(0,1,(x^6),dx)","0.142857143"),
            ("integral(0,1,(x^10),dx)","0.090909091"),
            ("integral(0,1,sqrt((x^7)),dx)","0.222222222"),
            ("integral(0,pi/2,1/(1+(sin(x)^2)),dx)","1.110720735"),
            ("integral(0,5,(x-1)*(x-2)*(x-3)*(x-4)*(x-5)/120,dx)","-0.329861111"),
            //("integral(0,1,(x+0.01)^-5,dx)","24999999.76"), // 24999999.759742472
            ("integral(0,10,50/(pi*(1+2500*(x^2))),dx)","0.499363381"),
            ("integral(0.1,1,(sin(100*pi*x)/(pi*x)),dx)","0.009098638"),
            ("integral(0,6.283185307,x*cos(x)*sin(3*x),dx)","-2.35619449"),
            ("integral(0,1,log(x,e)*log(1-x,e),dx)","0.355065933"),
            ("integral(0,6.283185307,x*sin(30*x)/sqrt(1-(x^2)/(4*pi*pi)),dx)","-2.543259619"),
            ("integral(0,1,1/sqrt(x)*log(log(1/x,e),e),dx)","0.231863031"),
            ("integral(0,1,1/sqrt(x)/sqrt(1-x),dx)","3.141592654"),
            ("integral(0,1,1/(1-log(x,e))/sqrt(-log(x,e)),dx)","1.343293426"),
            ("integral(0,1,(x^0.95)*exp(x),dx)","1.020457365"),
            ("integral(0,1,(log(x,e)^2)*1/(1+(x^2)),dx)","1.937892293"),
            ("integral(0,1,sqrt(x)*exp(-x)/(1+x),dx)","0.256004339"),
            ("integral(0,1,log(abs(3+x),e),dx)","1.249340578"),
            ("integral(0,1,(x^3)*((1-x)^5),dx)","0.001984127"),
            ("integral(0,1,sqrt(x)/sqrt(1-x),dx)","1.570796327"),
            ("integral(0,1,(x^(-0.5))/((1-x)^0.5),dx)","3.141592654"),
            ("integral(0,1,(x^8)/sqrt(1-x),dx)","0.59907674"),
            ("integral(0,1,(x^2)/(1+(x^4))/sqrt(1-(x^4)),dx)","0.392699082"),
            ("integral(0,4,x*exp(-3*x),dx)","0.111102236"),
            ("integral(0,1,x*exp(x)/((1+x)^2),dx)","0.359140914"),
            ("integral(0,5,exp(-4*x)/sqrt(x),dx)","0.886226925"),
            ("integral(0,0.693147181,x/(exp(x)+2*exp(-x)-2),dx)","0.272198261"),
            ("integral(0,0.693147181,x/(1-exp(-x)),dx)","0.822467033"),
            ("integral(0,1,(4*exp(1-(x^-4))/(1-(x^4))-exp(1-1/x)/(1-x))/x,dx)","-1.386294361"),
            ("integral(0,1,exp(-5/x)/(x^2),dx)","0.001347589"),
            ("integral(0,pi/2,exp(-((tan(x)^2))),dx)","0.671646711"),
            ("integral(0,1,x/sqrt(cosh(8)-cosh(8*x))/sinh(4*x),dx)","0.003902617"),
            ("integral(0,pi/2,sin(7*x)/sin(x),dx)","1.570796327"),
            ("integral(0,pi/2,sin(8*x)*cos(5*x)/sin(x),dx)","1.570796327"),
            ("integral(0,pi,sin(5*x)/sin(x),dx)","3.141592654"),
            ("integral(0,pi,cos(7*x)/cos(x),dx)","-3.141592654"),
            ("integral(0,pi,cos(2*x)/(1-6*cos(x)+9),dx)","0.043633231"),
            ("integral(0,pi,sin(4*x)*sin(x)/(1-10*cos(x)+25),dx)","0.000502655"),
            ("integral(0,pi/4,(sin(x)^6)/(cos(x)^8),dx)","0.142857143"),
            ("integral(0,pi/2,sin(10*x)*(cos(x)^9)/sin(x),dx)","1.570796327"),
            ("integral(0,pi/2,sqrt(sin(x)),dx)","1.198140235"),
            ("integral(0,pi/2,1/sqrt(sin(x)),dx)","2.622057554"),
            ("integral(0,pi/2,(cos(x)^5)*cos(5*x)/(16*(sin(x)^2)+9*(cos(x)^2)),dx)","0.007975325"),
            ("integral(0,pi,(sin(x)^2)/(5+4*cos(x)),dx)","0.392699082"),
            ("integral(0,pi/4,(sin(x)^(0.5))/((cos(x)-sin(x))^(-0.5))/(cos(x)^3),dx)","0.392699082"),
            ("integral(0,pi/2,sin(x)/sqrt(1+25*(sin(x)^2)),dx)","0.274680153"),
            ("integral(0,pi,sin(x)/sqrt(1-8*cos(x)+16),dx)","0.5"),
            ("integral(0,1,sqrt((cos(2*x)-cos(2))/(cos(2*x)+1)),dx)","0.722091449"),
            ("integral(0,pi/4,1/((tan(x)^3)+(cot(x)^3))/sin(2*x),dx)","0.130899694"),
            ("integral(0,pi/2,tan(x)/((cos(x)^4)+(sec(x)^4)),dx)","0.196349541"),
            ("integral(0,pi/2,sin(4*sin(x))*sin(2*x),dx)","0.232221499"),
            ("integral(0,pi/2,sin(4*cos(x))*sin(2*x),dx)","0.232221499"),
            ("integral(0,pi/4,x*tan(x),dx)","0.185784536"),
            ("integral(0,pi/4,x*cot(x),dx)","0.730181058"),
            ("integral(0,pi/2,x/sin(x),dx)","1.831931188"),
            ("integral(0,pi/2,x*cot(x),dx)","1.088793045"),
            ("integral(0,pi/2,(pi/2-x)*tan(x),dx)","1.088793045"),
            ("integral(0,pi/4,(x^2)/(cos(x)^2),dx)","0.245281203"),
            ("integral(0,pi/4,x*(tan(x)^3),dx)","0.099613628"),
            ("integral(0,pi/4,(x^2)*tan(x)/(cos(x)^2),dx)","0.178025702"),
            ("integral(0,pi/4,(x^2)*(tan(x)^2)/(cos(x)^2),dx)","0.139207673"),
            ("integral(0,1,1/sqrt(log(1/x,e)),dx)","1.772453851"),
            ("integral(1,e,log(x,e)/((1+log(x,e))^2),dx)","0.359140914"),
            ("integral(0,1,log(x,e)*log(1-x,e),dx)","0.355065933"),
            ("integral(0,pi/4,log(tan(x),e)^4,dx)","23.90778787"),
            ("integral(0,pi/4,log(tan(x),e),dx)","-0.915965594"),
            ("integral(0,pi/4,log(1+tan(x),e),dx)","0.272198261"),
            ("integral(0,pi/4,log(sqrt(tan(x))+sqrt(cot(x)),e),dx)","0.730181058"),
            ("integral(-1,1,-log(cos(pi/2*x),e),dx)","1.386294361"),
            ("integral(0,pi/2,sin(x)/sqrt(1+9*(sin(x)^2)),dx)","0.416348591"),
            ("integral(0,pi,sin(x)/sqrt(1-6*cos(x)+9),dx)","0.666666667"),
            ("integral(0,1,sqrt((cos(2*x)-cos(2))/(cos(2*x)+1)),dx)","0.722091449"),
            ("integral(0,pi/4,sqrt(tan(x))+sqrt(cot(x)),dx)","2.221441469"),
            ("integral(0,pi/4,(sqrt(tan(x))-sqrt(cot(x)))*tan(x),dx)","-0.221441469"),
            ("integral(0,pi/4,1/((tan(x)^3)+(cot(x)^3))/sin(2*x),dx)","0.130899694"),
            ("integral(0,pi/2,sin(5*cos(x))*sin(2*x),dx)","-0.190178816"),
            ("integral(0,1,1/sqrt(1-2*x*cos(3)+(x^2)),dx)","0.694402045"),
            ("integral(0,pi/4,(cos(x)-sin(x))/(cos(x)+sin(x))*x,dx)","0.086413725"),
            ("integral(0,pi/4,(pi/4-x*tan(x))*tan(x),dx)","0.141798826"),
            ("integral(0,pi/4,(pi/4-x)*tan(x)/cos(2*x),dx)","0.185784536"),
            ("integral(0,pi/4,(pi/4-x*tan(x))/cos(2*x),dx)","0.730181058"),
            ("integral(0,pi/4,x/sin(x)/(cos(x)+sin(x)),dx)","0.643767333"),
            ("integral(0,pi/4,sin(x)*x/(sin(x)+cos(x))/(cos(x)^2),dx)","0.166626312"),
            ("integral(0,pi/2,1/x-1/tan(x),dx)","0.451582705"),
            ("integral(0,pi/2,(4*(x^2)*cos(x)+(pi-x)*x)/sin(x),dx)","6.841088464"),
            ("integral(0,pi,x*cos(x)/(1+sin(x)),dx)","-1.486276286"),
            ("integral(0,pi/2,x*sin(x)/(1-cos(x)),dx)","2.920724234"),
            ("integral(0,pi/2,x/(sin(x)+cos(x))/sin(x),dx)","1.460362117"),
            ("integral(0,pi/2,x*sin(2*x)/(9*(cos(x)^2)+16*(sin(x)^2)),dx)","0.059928749"),
            ("integral(0,pi/2,x*sin(2*x)/(1+3*(sin(x)^2))/(1+4*(sin(x)^2)),dx)","0.112547741"),
            ("integral(0,pi/4,(x^2)*tan(x)/(cos(x)^2),dx)","0.178025702"),
            ("integral(0,pi/2,(x^3)*cos(x)/(sin(x)^3),dx)","1.328486843"),
            ("integral(0,pi,exp(3*cos(x))*sin(3*sin(x))*cot(x/2),dx)","59.95898259"),
            ("integral(0,pi/4,log(cos(x)-sin(x),e),dx)","-0.730181058"),
            //("integral(0,pi/4,log(cos(x)+sin(x),e),dx)","0.185784536"), // 0.18578453580065918
            ("integral(0,pi/4,log(tan(x),e)^2,dx)","1.937892293"),
            ("integral(0,pi/2,log(cos(x),e)^2,dx)","2.046622024"),
            ("integral(0,pi/2,log(cos(x)+sin(x),e),dx)","0.371569072"),
            ("integral(0,6.283185307,x*sin(30*x)/sqrt(1-((x/2/pi)^2)),dx)","-2.543259619"),
            ("integral(-1,1,cos(sqrt(377)*x),dx)","0.055318603"),
            ("integral(-1,1,(x^2)*exp(-((x^2)))*tan(x)*acos(x),dx)","-0.321556003"),
            ("integral(-1,1,exp(-3*x)*cos(16*sqrt(3)*pi*x),dx)","-0.176358246"),
            ("integral(-1,1,exp(cos(sqrt(47*pi)*x)),dx)","2.438081482"),
            ("integral(-1,1,cosh(tanh(sinh(x))),dx)","2.278006221"),
            ("integral(-1,1,23.0/25.0*cosh(x)-cos(x),dx)","0.479428227"),
            ("integral(-1,1,exp(-2*x)*cos(16*sqrt(2)*x),dx)","-0.218673124"),
            ("integral(-1,1,x*atan((x^3)),dx)","0.355120831"),
            ("integral(-1,1,exp(x)*atan((x^3)),dx)","0.398130065"),
            ("integral(-1,1,x*sin(30*x)/sqrt(1-(x^2)/4/pi/pi),dx)","-0.012696822"),
            ("integral(-1,1,x*sin(50*x)*cos(75*x),dx)","0.033518733"),
            ("integral(-1,1,1/((x^4)+(x^2)+exp(1)),dx)","0.631299652"),
            ("integral(-1,1,tan(x)/(1+exp(x)*sin(pi*x)),dx)","-0.719818068"),
            ("integral(0,8,exp(-3*x)*cos(5*pi*x),dx)","0.011730659"),
            ("integral(-1,1,exp(x)*sin(3*x)*tanh(5*cos(30*x)),dx)","-0.017790593"),
            ("integral(-1,2,abs(x-1/sqrt(3))+abs(x-1/sqrt(2)),dx)","4.548876219"),
            ("integral(0,1,(x^(-2.0/3.0)),dx)","3"),
            ("integral(0,1,sin(10*x)/sqrt(x*(1-x)),dx)","0.535019057"),
            ("integral(-1,1,(x^3)*sin(x)/sqrt(1-(x^2)),dx)","1.021479743"),
            ("integral(0,1,(x^5)*log(1/x,e),dx)","0.027777778"),
            // ("integral(0,1,(x^(-x^((-0.3)*(-log(x,e)^(-0.7))))),dx)","0.897286844"), // 0.5799217429172405,  xcas 5.50703517360809e-01+2.63700790350981e-01*i, pow(x,pow(-x,((-3.0/10.0)*pow(-log(x),(-7.0/10.0)))))
            ("integral(0,1,(x^2)/(100*(x^(2*x))+1),dx)","0.004899121"),
            ("integral(0,1,x*(-log(x,e))/(100*(x^(2*x))+1),dx)","0.004488718"),
            ("integral(0,1,sin(x*(-log(x,e))/(100*(x^(-2*x))+1)),dx)","0.001391906"),
            ("integral(0,1,sin(100*x*(-log(x,e)))/(100*(x^(-2*x))+1),dx)","-0.000604121"), 
            // ("integral(0,1,0.01*x^(-x-1)*sin(70*x^2),dx)","0.0008853"), // 0.009762890909856766 xcas 9.76289091029919e-03 
            // ("integral(0,1,sin(70*sin(x*(-log(x,e))))/(100*(x^(x+1))),dx)","-0.001626241"), // 0.013761353877509794 xcas 1.37613538777818e-02
            ("integral(0,1,sin(((sqrt(x)*(-log(x,e)))^(1.0/10.0)))/((x^(1.0/10.0))*((-log(x,e))^(1.0/5.0))),dx)","0.974956209"),
            // Parenthesize negative log as the base of the fractional power.
            ("integral(0,1,sin(30*(x^(1.0/20.0))*((-log(x,e))^((1.0/10.0))/(100*(x^(1.0/10.0))*((-log(x,e))^(1.0/5.0))+1))),dx)","0.325192767"),
            ("integral(0,1,(x^2)*exp(x),dx)","0.718281828"),
            ("integral(0,1,((-log(x,e))^5)*(x^4),dx)","0.00768"),
            ("integral(0,pi/2,(sin(x)^6)*(cos(x)^6),dx)","0.007669904"),
            ("integral(0,pi/2,(log(sin(x),e)^2),dx)","2.046622024"),
            ("integral(0,1,sqrt(-log(x,e)),dx)","0.886226925"),
            ("integral(0,4,cos(x*exp(x)),dx)","0.319708546"),
            ("integral(0,1,((1-sqrt(x))^9),dx)","0.018181818"),
            ("integral(0,1,sqrt(x)*((1-x)^0.3),dx)","0.474421155"),
            ("integral(0,1,3*(x^2)/((x^6)+1),dx)","0.785398163"),
            ("integral(0,1,cos(4*x)/sqrt(x),dx)","0.461461462"),
            ("integral(0,1,(cos(x)-cos(2*x))/x,dx)","0.607570275"),
            ("integral(0,pi/2,asin(sqrt(2)/2*sin(x))*sin(x)/sqrt(4-2*(sin(x)^2)),dx)","0.384946473"),
            ("integral(-2,2,pi*cosh(x)*sin(exp(pi/2*sinh(x)))/2,dx)","1.570440064"),
            ("integral(0,1,(log(x,e)^6)*atan(abs(x*sqrt(3)/(x-2)))/(x+1),dx)","4.742841655"),
            ("integral(0,1,exp(1-1/x)*cos(1/x-1)/(x^2),dx)","0.5"),
            ("integral(0,4,(x^2)+exp(x)*sin(x),dx)","19.01719148"),
            ("integral(0,1,3*(x^2)*(sin(100*x)^3)*exp(1.0/3.0*x),dx)","-0.027493966"),
            ("integral(0,6.283185307,exp(cos(x)),dx)","7.954926521"),
            ("integral(0,6.283185307,sqrt(1-0.36*(sin(x)^2)),dx)","5.672333578"),
            ("integral(-pi,pi,(1+(tan(x/2)^2))/(1+(tan(x/2)^4)),dx)","4.442882938"),
            ("integral(-pi,pi,exp(-((tan(x/2)^2))),dx)","2.686586843"),
            ("integral(1,2,(1+x)/((x^2+2*x+5)^(1/3)),dx)","1.14658111"),
            ("integral(0,1,1/sqrt(x)*log(exp(1)/x,e),dx)","6"),
            // ("integral(0,1,x*exp((x^2))*erf(x)/sqrt(1-(x^2)),dx)","1.522787622"), erf does not support
            ("integral(0,1,(x^3)*(log(1/x,e)^4),dx)","0.0234375"),
            ("integral(0,1,1-(((x-pi/2/exp(1))^2)^(1.0/3.0)),dx)","0.61692669"),
            ("integral(0,1,1/(sqrt(x)+(x^(1.0/3.0))),dx)","0.841116917"),
            ("integral(0,1,exp(x)/sqrt(x+0.01),dx)","2.724504213"),
            ("integral(0,1,1/sqrt(x)/(1+x),dx)","1.570796327"),
            ("integral(-1,1,exp(-3*(x^2))*log(1+x+(x^2),e),dx)","0.082644457"),
            ("integral(0,1,(x^2)*log(x,e)/sqrt(1-(x^2)),dx)","-0.151697441"),
            ("integral(0,pi,sqrt(4095*(cos(x)^2)+1),dx)","128.0788373"),
            ("integral(-5,5,(x^6)-105.0/4.0*(x^4)+315/2*(x^2)-315.0/4.0,dx)","1846.428571"),
            ("integral(-3,3,(x^8)-104.0/3.0*(x^6)+658*(x^4)-2940*(x^2)+1785,dx)","4459.885714"),
            ("integral(0,pi/2,((x^2)+x+1)*cos(x),dx)","2.038197427"),
            ("integral(0,1,x^(2/3)/(x^2+(1-x)^2)^(4/3),dx)","1.1202513"),
            ("integral(1,5,log(x,e)/exp((x^2)),dx)","0.03588275"),
            ("integral(0,0.64,atan(x)/(x^(3.0/2.0)),dx)","1.561298647"),
            ("integral(0,0.64,atan(x)/sqrt(x),dx)","0.323946328"),
            ("integral(0,1,1/x/exp(log(x,e)^2),dx)","0.886226925"),
            ("integral(-1,2,x*abs(x),dx)","2.333333333"),
            ("integral(0,30,x/(5+x)*exp(-2*x/30),dx)","7.4028424"),
            ("integral(0.1,1,exp(x)/(x^3),dx)","59.82508398"),
            ("integral(-1,1,exp(-((cos(x)^2)))/sqrt(1-(x^2)),dx)","1.756700076"),
            ("integral(-1.5,1.5,12*x*exp(-2*x),dx)","-121.1106664"),
            //("integral(-0.01,0.01,(x^2)*(2+sin(1/x)),dx)","1.33333e-06"), // both xcas and this one cannot handle
            ("integral(0,10,sin(2*sin(2*sin(2*sin(x)))),dx)","2.3736718"),
            ("integral(-6,6,-2/sqrt(pi)*log(cos(pi*tanh(x)/2)/(cosh(x)^2),e),dx)","131.3760176"),
            ("integral(0,1,sqrt(1+1/x),dx)","2.295587149"),
            ("integral(-1,1,-log(log(2/(x+1),e),e),dx)","1.15443133"),
            ("integral(0,pi,x*sin(x)/(1+(cos(x)^2)),dx)","2.4674011"),
            ("integral(0,1,(x^2)*log(x,e)/((x^2)-1)/((x^4)+1),dx)","0.180671263"),
            ("integral(5,6,sin((x-4)*55)/(x-4.99),dx)","-0.583124928"),
            ("integral(0,100,exp(-0.01*x)*(0.01*cos(0.3*x)+0.3*sin(0.3*x)),dx)","0.943254063"),
            ("integral(0,100,(0.2*(1+x)*cos(0.2*x)-sin(0.2*x))/((1+x)^2),dx)","0.009039062"),
            ("integral(0,10,80*sin(sqrt(1+80*x))/2/sqrt(1+80*x),dx)","1.539921187"),
            ("integral(0,1,exp(-sqrt(1+x))*(0.5*cos(0.5*x)-sin(0.5*x)/2/sqrt(1+x)),dx)","0.116556371"),
            ("integral(-1,1,exp(-2/(1+x)-2/(1-x)),dx)","0.014059717"),
            ("integral(-1,1,1/((1+(x^2))^(5.0/4.0)),dx)","1.48860616"),
            ("integral(0,2,3*x^4*(x^6+(1-x^3)^2)^(-4/3),dx)","1.797772363"),
            ("integral(0,0.1,sin(21*pi*x)+sin(31*pi*x)/2,dx)","0.01075865"),
            // ("integral(-0.1,0.1,sin(100*x)/x,dx)","3.316695188"),xcas cannot handle it
            ("integral(0,1,(cos(x)-1)/x,dx)","-0.239811742"),
            ("integral(1,2,csch(x),dx)","0.499595364"),
            ("integral(1,2,sech(x),dx)","0.435990853"),
            ("integral(1,2,coth(x),dx)","1.126928011"),
            ("integral(1,2,csc(x)*cot(x),dx)","0.088644935"),
            ("integral(1,2,tanh(x),dx)","0.891221917"),
            ("integral(0,1,(log(1/x,e)^5),dx)","120"),
            ("integral(0,1,(x^(-x)),dx)","1.291285997"),
            ("integral(0,1,(x^x),dx)","0.783430511"),
            ("integral(1,2,log((x^4),e)/x,dx)","0.960906028"),
            ("integral(-4,2,(x+3)*((x-1)^2),dx)","12"),
            ("integral(0,2,(1-cos(x))/(x^2),dx)","0.897339559"),
            ("integral(0,1,log(1/x,e)/(x^0.25),dx)","1.777777778"),
            ("integral(0,1,1/(16*((x-pi/4)^2)+1.0/16.0),dx)","2.77878442"),
            ("integral(0,pi,cos(64*sin(x)),dx)","0.290880102"),
            ("integral(0,1,exp(20*(x-1))*sin(256*x),dx)","-0.000148594"),
            ("integral(-1,1,x*sin(2*exp(2*sin(2*exp(2*x)))),dx)","0.336732835"),
            ("integral(0,1,abs(sin(x)/(2*(((x^x)-(pi/2))/pi))),dx)","0.953989448"),
            ("integral(1,3,exp(2*x)*sin(3*x),dx)","108.5552812"),
            ("integral(0,5,2*x*cos(2*x)-((x-2)^2),dx)","-15.30630799"),
            ("integral(0,1,sqrt(x/(1-x*x)),dx)","1.198140235"),
            ("integral(0,1,log(x,e)*log(1-x,e),dx)","0.355065933"),
            ("integral(-1,1,1/(1+25*x*x),dx)","0.549360307"),
            ("integral(-1,1,1/(1+0.04*x*x),dx)","1.973955598"),
            ("integral(0,1,log(x,e)*cos(10*pi*x),dx)","-0.048988817"),
            // ("integral(0,1,(sech(10*(x-0.2))^2)+(sech(100*(x-0.4))^4)+(sech(1000*(x-0.6))^6)+(sech(1000*(x-0.8))^8),dx)","0.211717021"), // 0.22955306406260673
            // ("integral(-1,1,cos(10*x)*gamma(x+2)*erf(sqrt(1+x)),dx)","-0.115420769"), // erf not support
            ("integral(0,pi,x*(cos(20*x)^2),dx)","2.4674011"),
            ("integral(-1,1,sqrt(abs(x+0.5)),dx)","1.460447132"),
            ("integral(-1,1,1/(1+1000*(x^2)),dx)","0.097346549"),
            ("integral(-1,1,((1-x)^0.6)*((1+x)^-0.5),dx)","3.243968212"),
            ("integral(-1,1,((1-x)^-0.3)*((1+x)^0.2),dx)","2.31245538"),
            ("integral(0,1,log(1/x,e)*asin(x),dx)","0.263943507"),
            ("integral(1,2,1/(((x-sqrt(3))^2)+0.0001),dx)","309.0630054"),
            ("integral(0.043213918,23.14069263,sin(log(x,e)),dx)","11.54873936"),
            ("integral(0,1,(x^2)*log(x,e)/sqrt(1-(x^2)),dx)","-0.151697441"),
            ("integral(0,1,asinh(x * (1 + x / 2) / (1 + x)),dx)","0.386294361"),
            ("integral(0,1,1/(x+0.0001),dx)","9.210440367"),
            ("integral(0,1,log(1/x,e)*asin(x),dx)","0.263943507"),
            ("integral(0,pi,x*(cos(20*x)^2),dx)","2.4674011"),
            ("integral(0.012732395,0.318309886,(sin(1/x)+1+x*cos(1/x))/x,dx)","2.913298334"),
            ("integral(0,pi,(cos(x)^20)*cos(20*x),dx)","2.99606e-06"),
            ("integral(0,pi,exp(10*cos(x))*cos(10*sin(x)),dx)","3.141592654"),
            ("integral(0,16,exp(-x)/sqrt(x),dx)","1.772453824"),
            ("integral(0,1,log(1-(x^2),e)/x/(1+x),dx)","-0.480453014"),
            ("integral(0,1,exp(-(((1/x-1)^2))/2)/(x^2),dx)","1.253314137"),
            ("integral(0,1,log(1/x,e)*(x^(-0.25)),dx)","1.777777778"),
            ("integral(0,1,2*exp(-((x^2))),dx)","1.493648266"),
            ("integral(0,1,log(1+(x^2),e)/x,dx)","0.411233517"),
            ("integral(0.00001,1,exp(-((x^2)))/x,dx)","11.11462567"),
            ("integral(0.00001,1,log(1+exp(-x),e)/(x^1.5),dx)","436.0835418"),
            ("integral(0.00001,1,exp(-((x^2)))/(sin(x)^0.7),dx)","2.919559207"),
            ("integral(0,1,log(1+x+exp(x),e)/((x^0.2)+2),dx)","0.398825195"),
            ("integral(0,pi/2,asin(sqrt(2)/2*sin(x))*sin(x)/sqrt(4-2*(sin(x)^2)),dx)","0.384946473"),
            ("integral(0,1,(x^2)*atan(x),dx)","0.210657251"),
            ("integral(0,pi/2,exp(x)*cos(x),dx)","1.90523869"),
            ("integral(0,1,atan(sqrt(2+(x^2)))/(1+(x^2))/sqrt(2+(x^2)),dx)","0.514041896"),
            ("integral(0,1,sqrt(x)*log(x,e),dx)","-0.444444444"),
            ("integral(0,1,sqrt(1-(x^2)),dx)","0.785398163"),
            ("integral(0,1,sqrt(x)/sqrt(1-(x^2)),dx)","1.198140235"),
            ("integral(0,1,(log(x,e)^2),dx)","2"),
            ("integral(0,pi/2,sqrt(tan(x)),dx)","2.221441469"),
            ("integral(-1,10,log(x+1,e)/((x^2)+1),dx)","0.482392639"),
            ("integral(0,2,sqrt(x*(4-x)),dx)","3.141592654"),
            ("integral(-1,1,sqrt((1-(x^2))*(2-x)),dx)","2.203345732"),
            // ("integral(0.0078125,2.0078125,sqrt(abs(x-1)),dx)","1.331416049"), 1.333078959319974
            ("integral(0,1,(x^(-1.0/4.0))*log(1/x,e),dx)","1.777777778"),
            ("integral(0,3,0.5*(x^(-0.5))*exp(-((x^(0.5)))),dx)","0.823078794"),
            ("integral(0,3,1.5*(x^(0.5))*exp(-((x^(1.5)))),dx)","0.994462169"),
            ("integral(-1,0.5,1/pi/sqrt(1-(x^2)),dx)","0.666666667"),
            ("integral(-1,0.5,2/pi*sqrt(1-(x^2)),dx)","0.804498891"),
            ("integral(-1,1,2/pi/(1+(x^2)),dx)","1"),
            ("integral(0,1,2/pi/(1+(x^2)),dx)","0.5"),
            ("integral(-1,1,1/(x-2),dx)","-1.098612289"),
            ("integral(0,1,1.0/4.0/log(2,e)*log((1+x)/(1-x),e),dx)","0.5"),
            ("integral(0,1,log(1/x,e)/(x^0.25),dx)","1.777777778"),
            ("integral(0,pi/2,sqrt(tan(x)),dx)","2.221441469"),
            ("integral(0.00001,1,log(1+exp(-x),e)/(x^1.5),dx)","436.0835418"),
            ("integral(0,1,log(exp(x)+x+1,e)/((x^0.2)+2),dx)","0.398825195"),
            ("integral(0,4,x/(1+(x^6)*(sin(x)^2)),dx)","0.963568863"),
            ("integral(0,1,(x^-0.12345),dx)","1.140836233"),
            ("integral(0,1,cos(x)*(x^-0.12345),dx)","0.975361987"),
            ("integral(0,1,exp(-1/x-1/(1-x)),dx)","0.007029858"),
            ("integral(-1,1,2*(1-(x^2))/(cos(4*atanh(x))+cosh(2)),dx)","0.711943823"),
            ("integral(0,2,x/(1+(x^6)*(sinh(x)^2)),dx)","0.503134546"),
        ];

        let mut parser = crate::parser::Context::new();
        // This reference table contains rounded decimal values compared
        // with a 1e-4 absolute tolerance; 192 bits is ample for its cases.
        // Endpoint cancellation at large offsets has a separate test.
        for i in test_data {
            #[cfg(feature = "rug")]
            let result = match crate::parser::eval(&mut parser, i.0, 192) {
                Ok(Some(result)) => result.get_value(),
                Ok(None) => KalkValue::nan(),
                Err(_err) => KalkValue::nan(),
            };
            #[cfg(not(feature = "rug"))]
            let result = match crate::parser::eval(&mut parser, i.0) {
                Ok(Some(result)) => result.get_value(),
                Ok(None) => KalkValue::nan(),
                Err(_err) => KalkValue::nan(),
            };

            println!(
                "testing: {} {} {}",
                i.0,
                result.to_f64(),
                i.1.parse::<f64>().unwrap()
            );
            assert!(cmp(result.to_f64(), i.1.parse::<f64>().unwrap()));
        }
    }

    #[test]
    fn test_integrate_function() {
        let mut symbol_table = SymbolTable::new();
        let mut context = get_context(&mut symbol_table);
        let result = super::integrate(
            &mut context,
            &f64_to_float_literal(2f64),
            &f64_to_float_literal(4f64),
            &var("x"),
            "x",
        )
        .unwrap();

        assert!(cmp(result.to_f64(), 6f64));
    }

    #[test]
    fn test_integrate_complex() {
        let mut symbol_table = SymbolTable::new();
        let mut context = get_context(&mut symbol_table);
        let result = super::integrate(
            &mut context,
            &f64_to_float_literal(2f64),
            &ast::build_literal_ast(&KalkValue::Number(float!(3f64), float!(4f64), None)),
            &binary(var("x"), Star, var("i")),
            "x",
        )
        .unwrap();

        assert!(cmp(result.to_f64(), -12f64));
        assert!(cmp(result.imaginary_to_f64(), -5.5f64));
    }

    #[test]
    fn test_find_root() {
        let mut symbol_table = SymbolTable::new();
        let mut context = get_context(&mut symbol_table);
        let ast = &*binary(
            binary(var("x"), Power, f64_to_float_literal(3f64)),
            Plus,
            f64_to_float_literal(3f64),
        );
        let result = super::find_root(&mut context, ast, "x").unwrap();

        assert!(cmp(result.to_f64(), -1.4422495709));
        assert!(!result.has_imaginary());
    }
}

#[cfg(test)]
mod audit_tests {
    use crate::errors::KalkError;
    use crate::{kalk_value::KalkValue, parser};

    fn eval(ctx: &mut parser::Context, expr: &str) -> Result<KalkValue, KalkError> {
        #[cfg(feature = "rug")]
        let result = parser::eval(ctx, expr, 192);
        #[cfg(not(feature = "rug"))]
        let result = parser::eval(ctx, expr);
        result.map(|value| value.expect("expected a value").get_value())
    }

    fn check(ctx: &mut parser::Context, expr: &str, want: f64, tolerance: f64) {
        let value = eval(ctx, expr).unwrap_or_else(|e| panic!("{}: {}", expr, e));
        assert!(
            (value.to_f64() - want).abs() <= tolerance,
            "{expr}: got {}, wanted {want}",
            value.to_f64()
        );
        assert!(
            !value.has_imaginary(),
            "{}: unexpected imaginary term",
            expr
        );
    }

    #[test]
    fn signed_integration_and_scope() {
        let mut ctx = parser::Context::new();
        check(&mut ctx, "integrate(1,0,x^2,dx)", -1.0 / 3.0, 1e-8);
        check(&mut ctx, "x=7;integrate(0,1,x^2,dx);x", 7.0, 0.0);
        check(&mut ctx, "dx=5;integrate(0,1,x dx);dx", 5.0, 0.0);
        check(&mut ctx, "integrate(0,1,x dx)", 0.5, 1e-8);
        let complex = eval(&mut ctx, "integrate(0,i,x,dx)").unwrap();
        assert!((complex.to_f64() + 0.5).abs() <= 1e-8);
        assert!(!complex.has_imaginary());
    }

    #[test]
    fn divergence_and_narrow_peak() {
        let mut ctx = parser::Context::new();
        assert!(eval(&mut ctx, "integrate(0,1,1/x,dx)").is_err());
        assert!(eval(&mut ctx, "integrate(0,1,1/(x-0.1)^2,dx)").is_err());
        assert!(eval(&mut ctx, "integrate(-1,1,1/x,dx)").is_err());
        check(
            &mut ctx,
            "integrate(0,1,exp(-1*((x-0.1234)*2000)^2),dx)",
            std::f64::consts::PI.sqrt() / 2000.0,
            1e-8,
        );
        check(&mut ctx, "integrate(0,1,1/sqrt(x),dx)", 2.0, 1e-7);
    }

    #[cfg(feature = "rug")]
    #[test]
    fn high_precision_endpoints() {
        check(
            &mut parser::Context::new(),
            "integrate(1000000000000000000,1000000000000000001,1,dx)",
            1.0,
            1e-8,
        );
    }

    #[test]
    fn derivatives_resolve_steep_slopes_but_not_cusps() {
        let mut ctx = parser::Context::new();
        check(&mut ctx, "f(x)=exp(1000000*x);f'(0)", 1000000.0, 0.01);
        check(&mut ctx, "p(x)=x^3;p''(2)", 12.0, 1e-5);
        assert!(eval(&mut ctx, "g(x)=abs(x);g'(0)").is_err());
        assert!(eval(&mut ctx, "g(x)=0.000000000001*abs(x);g'(0)").is_err());
        check(&mut ctx, "q(x)=exp(x^2);q'(0)", 0.0, 1e-10);
    }

    #[test]
    fn matrix_derivatives_are_preserved() {
        let value = eval(&mut parser::Context::new(), "f(x)=[x,x^2;x^2,x];f'(3)").unwrap();
        let KalkValue::Matrix(rows) = value else {
            panic!("expected matrix")
        };
        for (value, wanted) in rows.iter().flatten().zip([1.0, 6.0, 6.0, 1.0]) {
            assert!((value.to_f64() - wanted).abs() <= 1e-8);
        }
    }

    #[test]
    fn scalar_and_system_solver_require_real_convergence() {
        let mut ctx = parser::Context::new();
        assert!(eval(&mut ctx, "exp(x)=0").is_err());
        check(&mut ctx, "0.000000001*x^2=0", 0.0, 1e-8);
        assert!(eval(&mut ctx, "{x+i=1;y=1}").is_err());
        assert!(eval(&mut ctx, "{(0/0)=x;y=1}").is_err());
        for (expression, expected) in [
            ("{0.00000000001*(x-2)=0;y=1}", [2.0, 1.0]),
            ("{x=2*y;y=100000000}", [200_000_000.0, 100_000_000.0]),
        ] {
            let KalkValue::Vector(values) = eval(&mut ctx, expression).unwrap() else {
                panic!("expected vector")
            };
            assert_eq!(values.len(), 2);
            for (value, wanted) in values.iter().zip(expected) {
                assert!((value.to_f64() - wanted).abs() <= 1e-7);
            }
        }
    }

    #[test]
    fn inverse_of_order_sensitive_and_nested_operations() {
        for (expr, expected) in [
            ("unit foo=10/m;2foo to m", 5.0),
            ("unit foo=(m+3);5foo to m", 2.0),
            ("unit foo=-(m+3);-8foo to m", 5.0),
            ("unit foo=m^-1;2foo to m", 0.5),
            ("unit foo=(m+2)^2;25foo to m", 3.0),
            ("unit foo=2^m;16foo to m", 4.0),
        ] {
            check(&mut parser::Context::new(), expr, expected, 1e-8);
        }
    }
}
