//! Bounded numerical methods. The parser supplies local variables only for
//! the expression argument; all bound and option arguments evaluate normally.
use super::{bind, integral_estimate, norm, same_point, scale, scoped, IntegralOptions};
use crate::ast::{Expr, Identifier};
use crate::errors::KalkError;
use crate::interpreter::{self, Context};
use crate::kalk_value::{KalkFloat, KalkValue};
use crate::lexer::TokenKind;

#[path = "numerical_extensions_approximation.rs"]
mod approximation;
#[path = "numerical_extensions_signal.rs"]
mod signal;
#[path = "numerical_extensions_special.rs"]
mod special;

pub(crate) fn supports(name: &str) -> bool {
    matches!(
        name,
        "ode"
            | "ode_info"
            | "quad_split"
            | "quad_improper"
            | "laplace_num"
            | "fourier_num"
            | "integrate_info"
            | "differentiate_at"
            | "taylor_at"
            | "jet_derivative"
            | "recurrence"
            | "subs_num"
            | "eval_compare"
            | "limit_num"
            | "infinity"
    ) || signal::supports(name)
        || approximation::supports(name)
        || special::supports(name)
}

pub(crate) fn bindings(name: &str) -> &'static [(usize, usize)] {
    match name {
        "ode" | "ode_info" | "recurrence" => &[(0, 1), (0, 2)],
        "quad_split" | "quad_improper" | "laplace_num" | "fourier_num" | "integrate_info"
        | "differentiate_at" | "taylor_at" | "jet_derivative" | "expand_poly" | "diff_poly"
        | "antideriv_poly" | "subs_num" | "eval_compare" | "limit_num" => &[(0, 1)],
        _ => &[],
    }
}

pub(crate) fn call(ctx: &mut Context, name: &str, a: &[Expr]) -> Result<KalkValue, KalkError> {
    match name {
        "ode" | "ode_info" => ode(ctx, a, name == "ode_info"),
        "quad_split" => quad_split(ctx, a),
        "quad_improper" => quad_improper(ctx, a),
        "laplace_num" | "fourier_num" => transform(ctx, a, name),
        "integrate_info" => integrate_info(ctx, a),
        "differentiate_at" => differentiate_at(ctx, a),
        "taylor_at" => approximation::taylor(ctx, a, false),
        "jet_derivative" => approximation::taylor(ctx, a, true),
        "expand_poly" | "diff_poly" | "antideriv_poly" => approximation::symbolic(ctx, name, a),
        "recurrence" => recurrence(ctx, a),
        "subs_num" => subs_num(ctx, a),
        "eval_compare" => eval_compare(ctx, a),
        "limit_num" => limit_num(ctx, a),
        "infinity" => {
            let [sign] = a else {
                return Err(count("infinity", 1, a.len()));
            };
            match binary_real(&eval(ctx, sign)?)? {
                1.0 => Ok(KalkValue::from(f64::INFINITY)),
                -1.0 => Ok(KalkValue::from(f64::NEG_INFINITY)),
                _ => Err(err("Infinity sign must be 1 or -1")),
            }
        }
        _ => {
            let args = a
                .iter()
                .map(|expr| eval(ctx, expr))
                .collect::<Result<Vec<_>, _>>()?;
            if signal::supports(name) {
                signal::call(name, &args)
            } else if special::supports(name) {
                special::call(name, &args)
            } else {
                approximation::call(name, &args)
            }
        }
    }
}

fn err(msg: &str) -> KalkError {
    KalkError::EvaluationError(msg.into())
}
fn count(name: &str, n: usize, actual: usize) -> KalkError {
    KalkError::IncorrectAmountOfArguments(n, name.into(), actual)
}
fn eval(ctx: &mut Context, expr: &Expr) -> Result<KalkValue, KalkError> {
    interpreter::eval_expr(ctx, expr, None)
}
fn local(expr: &Expr) -> Result<&str, KalkError> {
    match expr {
        Expr::Var(id) => Ok(id.full_name.as_str()),
        _ => Err(err("Expected a variable name")),
    }
}
fn number(x: KalkFloat) -> KalkValue {
    KalkValue::Number(x, crate::float!(0), None)
}
fn finite(value: &KalkValue) -> Result<(), KalkError> {
    if !value.is_finite() || value.has_unit() {
        return Err(err("Expected a finite unitless number"));
    }
    Ok(())
}
fn real(value: &KalkValue) -> Result<KalkFloat, KalkError> {
    finite(value)?;
    if value.has_imaginary() {
        return Err(KalkError::ExpectedReal);
    }
    Ok(value.to_float())
}
fn binary_real(value: &KalkValue) -> Result<f64, KalkError> {
    let _ = real(value)?;
    let result = value.to_f64();
    if !result.is_finite() {
        return Err(err("Value exceeds the binary64 working range"));
    }
    Ok(result)
}
fn uint(value: &KalkValue, min: usize, max: usize) -> Result<usize, KalkError> {
    let x = binary_real(value)?;
    if x < min as f64 || x > max as f64 || x.fract() != 0. {
        return Err(err(&format!(
            "Expected an integer from {} through {}",
            min, max
        )));
    }
    Ok(x as usize)
}
fn option<T>(
    ctx: &mut Context,
    expr: Option<&Expr>,
    default: T,
    f: impl FnOnce(&KalkValue) -> Result<T, KalkError>,
) -> Result<T, KalkError> {
    match expr {
        Some(expr) => f(&eval(ctx, expr)?),
        None => Ok(default),
    }
}
fn tol(x: &KalkValue) -> Result<f64, KalkError> {
    let x = binary_real(x)?;
    if !(1e-12..=1e-2).contains(&x) {
        return Err(err("Relative target must be from 1e-12 through 1e-2"));
    }
    Ok(x)
}
fn vec_value(value: &KalkValue) -> Result<&[KalkValue], KalkError> {
    match value {
        KalkValue::Vector(v) if !v.is_empty() => Ok(v),
        _ => Err(err("Expected a nonempty vector")),
    }
}
fn options(ctx: &mut Context, rest: &[Expr]) -> Result<IntegralOptions, KalkError> {
    Ok(IntegralOptions {
        relative_tolerance: option(ctx, rest.first(), 1.25e-7, tol)?,
        max_evaluations: option(ctx, rest.get(1), 100_000, |x| uint(x, 32, 500_000))?,
    })
}
fn estimate_values(
    ctx: &mut Context,
    expr: &Expr,
    var: &str,
    a: KalkValue,
    b: KalkValue,
    opts: IntegralOptions,
) -> Result<super::IntegralEstimate, KalkError> {
    integral_estimate(
        ctx,
        &Expr::Preevaluated(a),
        &Expr::Preevaluated(b),
        expr,
        var,
        opts,
    )
}
fn infinity(x: &KalkValue) -> Result<Option<bool>, KalkError> {
    if x.has_unit() || x.has_imaginary() {
        return Err(err("Expected a unitless real endpoint"));
    }
    let re = x.to_float();
    if re.is_nan() {
        return Err(err("Invalid integration endpoint"));
    }
    if re.is_infinite() {
        return Ok(Some(re > 0.));
    }
    Ok(None)
}
fn integral_info(estimate: super::IntegralEstimate) -> KalkValue {
    KalkValue::Vector(vec![
        estimate.value,
        number(estimate.error),
        KalkValue::from(estimate.evaluations as i64),
        KalkValue::Boolean(estimate.poorly_conditioned),
    ])
}

fn integrate_info(ctx: &mut Context, a: &[Expr]) -> Result<KalkValue, KalkError> {
    let [expr, variable, start, end, rest @ ..] = a else {
        return Err(count("integrate_info", 4, a.len()));
    };
    if rest.len() > 2 {
        return Err(count("integrate_info", 6, a.len()));
    }
    let opts = options(ctx, rest)?;
    Ok(integral_info(integral_estimate(
        ctx,
        start,
        end,
        expr,
        local(variable)?,
        opts,
    )?))
}

fn quad_split(ctx: &mut Context, a: &[Expr]) -> Result<KalkValue, KalkError> {
    let [expr, variable, points, rest @ ..] = a else {
        return Err(count("quad_split", 3, a.len()));
    };
    if rest.len() > 2 {
        return Err(count("quad_split", 5, a.len()));
    }
    let var = local(variable)?;
    let points = eval(ctx, points)?;
    let points = vec_value(&points)?;
    if !(2..=64).contains(&points.len()) {
        return Err(err("Expected 2 through 64 split points"));
    }
    let mut loc = Vec::new();
    for x in points {
        loc.push(real(x)?);
    }
    let upward = loc[1] > loc[0];
    if loc
        .windows(2)
        .any(|w| if upward { w[1] <= w[0] } else { w[1] >= w[0] })
    {
        return Err(err("Split points must be strictly monotone"));
    }
    let mut opts = options(ctx, rest)?;
    let mut result = KalkValue::from(0);
    let mut evaluations = 0;
    let mut error = 0.0;
    for w in points.windows(2) {
        let q = estimate_values(ctx, expr, var, w[0].clone(), w[1].clone(), opts)?;
        opts.max_evaluations = opts.max_evaluations.saturating_sub(q.evaluations);
        evaluations += q.evaluations;
        error += crate::primitive!(q.error.clone());
        result = q.value.add_without_unit(&result)?;
    }
    finite(&result)?;
    let panels = loc.len() - 1;
    ctx.trace=Some((
        format!("Split adaptive quadrature: {panels} panels, {evaluations} evaluations, sum of error estimates {error:.6e}; all requested panels completed."),
        format!("Квадратура с разбиением: участков {panels}, вычислений {evaluations}, сумма оценок погрешности {error:.6e}; все участки завершены.")
    ));
    Ok(result)
}

fn quad_improper(ctx: &mut Context, a: &[Expr]) -> Result<KalkValue, KalkError> {
    let [expr, variable, start, end, rest @ ..] = a else {
        return Err(count("quad_improper", 4, a.len()));
    };
    if rest.len() > 2 {
        return Err(count("quad_improper", 6, a.len()));
    }
    let opts = options(ctx, rest)?;
    let start = eval(ctx, start)?;
    let end = eval(ctx, end)?;
    improper(ctx, expr, local(variable)?, start, end, opts)
}

fn improper(
    ctx: &mut Context,
    expr: &Expr,
    var: &str,
    start: KalkValue,
    end: KalkValue,
    mut opts: IntegralOptions,
) -> Result<KalkValue, KalkError> {
    let left = infinity(&start)?;
    let right = infinity(&end)?;
    if left.is_none() && right.is_none() {
        return Ok(estimate_values(ctx, expr, var, start, end, opts)?.value);
    }
    let mut tail = |base: KalkValue, direction: f64| -> Result<KalkValue, KalkError> {
        let mut previous = None::<KalkFloat>;
        let mut decreasing = 0;
        let mut sum = KalkValue::from(0);
        let mut magnitude = super::center_step(&base, 0.);
        let mut lo = base.clone();
        let failure = || {
            err("Improper integral tail did not stabilize; it may diverge or converge too slowly")
        };
        for k in 0..=50 {
            let hi = base
                .clone()
                .add_without_unit(&KalkValue::from(direction * 2.0_f64.powi(k)))?;
            if !hi.is_finite() || same_point(&lo, &hi) {
                return Err(failure());
            }
            let (a, b) = if direction < 0. {
                (hi.clone(), lo)
            } else {
                (lo, hi.clone())
            };
            let q = estimate_values(ctx, expr, var, a, b, opts)?;
            opts.max_evaluations = opts.max_evaluations.saturating_sub(q.evaluations);
            lo = hi;
            let shell = norm(&q.value);
            sum = q.value.add_without_unit(&sum)?;
            magnitude += shell.clone();
            if let Some(old) = previous.replace(shell.clone()) {
                // Refuse to use sign cancellation alone. Require a series of
                // decreasing *absolute* shell estimates and test its tail.
                if shell <= old * 0.875 {
                    decreasing += 1;
                } else {
                    decreasing = 0;
                }
                if decreasing >= 4
                    && (shell + q.error) * 8. <= magnitude.clone() * opts.relative_tolerance
                {
                    finite(&sum)?;
                    return Ok(sum);
                }
            }
        }
        Err(failure())
    };

    let (value, reverse) = match (left, right) {
        (None, Some(positive)) => (tail(start, if positive { 1. } else { -1. })?, !positive),
        (Some(positive), None) => (tail(end, if positive { 1. } else { -1. })?, positive),
        (Some(l), Some(r)) if l != r => {
            let neg = tail(KalkValue::from(0), -1.)?;
            let pos = tail(KalkValue::from(0), 1.)?;
            (neg.add_without_unit(&pos)?, l)
        }
        _ => {
            return Err(err(
                "Identical infinite endpoints do not define an interval",
            ))
        }
    };
    scale(value, if reverse { -1. } else { 1. })
}

fn transform(ctx: &mut Context, a: &[Expr], name: &str) -> Result<KalkValue, KalkError> {
    let [expr, variable, frequency, start, end, rest @ ..] = a else {
        return Err(count(name, 5, a.len()));
    };
    if rest.len() > 2 {
        return Err(count(name, 7, a.len()));
    }
    let var = local(variable)?;
    let mut frequency = eval(ctx, frequency)?;
    finite(&frequency)?;
    if name == "fourier_num" {
        let freq = real(&frequency)?;
        frequency = KalkValue::Number(crate::float!(0), freq, None);
    }
    let negative = Expr::Preevaluated(scale(frequency, -1.)?);
    let exponent = Expr::Binary(
        Box::new(negative),
        TokenKind::Star,
        Box::new(Expr::Var(Identifier::from_full_name(var))),
    );
    let multiplier = Expr::FnCall(Identifier::from_full_name("exp"), vec![exponent]);
    let integrand = Expr::Binary(
        Box::new(expr.clone()),
        TokenKind::Star,
        Box::new(multiplier),
    );
    let start = eval(ctx, start)?;
    let end = eval(ctx, end)?;
    let opts = options(ctx, rest)?;
    improper(ctx, &integrand, var, start, end, opts)
}

fn differentiate_at(ctx: &mut Context, a: &[Expr]) -> Result<KalkValue, KalkError> {
    let [expr, variable, point, more @ ..] = a else {
        return Err(count("differentiate_at", 3, a.len()));
    };
    if more.len() > 1 {
        return Err(count("differentiate_at", 4, a.len()));
    }
    let variable = local(variable)?;
    let argument = eval(ctx, point)?;
    finite(&argument)?;
    let order = option(ctx, more.first(), 1, |x| uint(x, 1, 8))?;
    const FN: &str = "$num_derivative";
    let preserved = ctx.symbol_table.get_and_remove_fn(FN);
    ctx.symbol_table.set(crate::ast::Stmt::FnDecl(
        Identifier::from_full_name(FN),
        vec![variable.into()],
        Box::new(expr.clone()),
    ));
    let result = super::derive_func(
        ctx,
        &Identifier::from_name_and_primes(FN, order as u32),
        argument,
    );
    ctx.symbol_table.get_and_remove_fn(FN);
    if let Some(previous) = preserved {
        ctx.symbol_table.set(previous);
    }
    result
}

fn compatible_state(a: &KalkValue, b: &KalkValue) -> bool {
    match (a, b) {
        (KalkValue::Number(_, _, None), KalkValue::Number(_, _, None)) => {
            a.is_finite() && b.is_finite()
        }
        (KalkValue::Vector(a), KalkValue::Vector(b))
            if !a.is_empty() && a.len() == b.len() && a.len() <= 32 =>
        {
            a.iter().zip(b).all(|(a, b)| {
                matches!(
                    (a, b),
                    (KalkValue::Number(_, _, None), KalkValue::Number(_, _, None))
                ) && compatible_state(a, b)
            })
        }
        _ => false,
    }
}
fn ode(ctx: &mut Context, a: &[Expr], report: bool) -> Result<KalkValue, KalkError> {
    let name = if report { "ode_info" } else { "ode" };
    let [rhs, time, state, t0, y0, t1, more @ ..] = a else {
        return Err(count(name, 6, a.len()));
    };
    if more.len() > 2 {
        return Err(count(name, 8, a.len()));
    }
    let time = local(time)?;
    let state = local(state)?;
    if time == state {
        return Err(err("ODE time and state names must differ"));
    }
    let start = eval(ctx, t0)?;
    let end = eval(ctx, t1)?;
    let mut y = eval(ctx, y0)?;
    let _ = real(&start)?;
    let _ = real(&end)?;
    if !compatible_state(&y, &y) {
        return Err(err(
            "ODE state must be a scalar or vector of 1 through 32 finite unitless numbers",
        ));
    }
    let target = option(ctx, more.first(), 1e-8, tol)?;
    let max_steps = option(ctx, more.get(1), 4096, |v| uint(v, 1, 32768))?;
    let span = end.clone().sub_without_unit(&start)?;
    finite(&span)?;
    let mut accepted = 0;
    let mut rejected = 0;
    let mut samples = 0;
    let mut estimated = super::center_step(&start, 0.);
    if !same_point(&start, &end) {
        y = scoped(ctx, &[time, state], |ctx| {
            let mut probe = |t: KalkValue, y: &KalkValue| -> Result<KalkValue, KalkError> {
                if !compatible_state(y, y) {
                    return Err(err("ODE step became non-finite"));
                }
                samples += 1;
                bind(ctx, time, t);
                bind(ctx, state, y.clone());
                let derivative = eval(ctx, rhs)?;
                if !compatible_state(y, &derivative) {
                    return Err(err(
                        "ODE derivative must match the state's shape and remain finite",
                    ));
                }
                Ok(derivative)
            };
            let mut s = 0.0_f64;
            let mut h = 0.0625_f64;
            let mut t = start.clone();
            for _ in 0..max_steps {
                let next_s = (s + h).min(1.0);
                let attempted = next_s - s;
                let next = if next_s == 1.0 {
                    end.clone()
                } else {
                    start
                        .clone()
                        .add_without_unit(&scale(span.clone(), next_s)?)?
                };
                if next_s == s || same_point(&t, &next) {
                    return Err(err("ODE step fell below working precision"));
                }
                let dt = next.clone().sub_without_unit(&t)?;
                let half = scale(dt.clone(), 0.5)?;
                let mid = t.clone().add_without_unit(&half)?;
                let whole = rk4(&mut probe, &t, &y, &dt)?;
                let first = rk4(&mut probe, &t, &y, &half)?;
                let second = rk4(&mut probe, &mid, &first, &half)?;
                let delta = second.clone().sub_without_unit(&whole)?;
                let error: KalkFloat = norm(&delta) / 15.0_f64;
                let scale_target = super::max(
                    super::max(norm(&y), norm(&second)),
                    super::center_step(&start, 1.),
                ) * target;
                if error <= scale_target {
                    y = second.add_without_unit(&scale(delta, 1. / 15.)?)?;
                    if !compatible_state(&y, &y) {
                        return Err(err("Accepted ODE state overflowed"));
                    }
                    estimated += error.clone();
                    accepted += 1;
                    s = next_s;
                    t = next;
                    if s == 1.0 {
                        return Ok(y);
                    }
                } else {
                    rejected += 1;
                }
                let ratio = number(error / scale_target).to_f64();
                let factor = if ratio == 0.0 {
                    4.0
                } else {
                    (0.9 * ratio.powf(-0.2)).clamp(0.1, 4.0)
                };
                h = attempted * factor;
                // Keep a useful upper bound and never step beyond the endpoint.
                h = h.min(0.25).min(1.0 - s);
            }
            Err(err("ODE exceeded its adaptive step budget"))
        })?;
    }
    let error = crate::primitive!(estimated.clone());
    ctx.trace=Some((
        format!("Adaptive RK4: RHS evaluations {samples}, accepted steps {accepted}, rejected steps {rejected}; estimated accumulated local error {error:.6e}. Target endpoint reached."),
        format!("Адаптивный метод Рунге — Кутты: вычислений правой части {samples}, принятых шагов {accepted}, отклонённых {rejected}; оценка суммарной локальной ошибки {error:.6e}. Конечная точка достигнута.")
    ));
    if report {
        Ok(KalkValue::Vector(vec![
            y,
            number(estimated),
            KalkValue::from(samples),
            KalkValue::from(accepted),
            KalkValue::from(rejected),
        ]))
    } else {
        Ok(y)
    }
}
fn rk4(
    f: &mut impl FnMut(KalkValue, &KalkValue) -> Result<KalkValue, KalkError>,
    t: &KalkValue,
    y: &KalkValue,
    h: &KalkValue,
) -> Result<KalkValue, KalkError> {
    // h is real and finite. For vector state, the value operations implement
    // elementwise scalar multiplication; use the vector as left operand.
    let half = scale(h.clone(), 0.5)?;
    let middle = t.clone().add_without_unit(&half)?;
    let k1 = f(t.clone(), y)?;
    let k2 = f(
        middle.clone(),
        &y.clone()
            .add_without_unit(&k1.clone().mul_without_unit(&half)?)?,
    )?;
    let k3 = f(
        middle,
        &y.clone()
            .add_without_unit(&k2.clone().mul_without_unit(&half)?)?,
    )?;
    let k4 = f(
        t.clone().add_without_unit(h)?,
        &y.clone()
            .add_without_unit(&k3.clone().mul_without_unit(h)?)?,
    )?;
    let sum = k1
        .add_without_unit(&scale(k2, 2.)?)?
        .add_without_unit(&scale(k3, 2.)?)?
        .add_without_unit(&k4)?;
    y.clone()
        .add_without_unit(&sum.mul_without_unit(&scale(h.clone(), 1. / 6.)?)?)
}

fn recurrence(ctx: &mut Context, a: &[Expr]) -> Result<KalkValue, KalkError> {
    let [expr, index, state, initial, n] = a else {
        return Err(count("recurrence", 5, a.len()));
    };
    let index = local(index)?;
    let state = local(state)?;
    if index == state {
        return Err(err("Recurrence index and state must differ"));
    }
    let initial = eval(ctx, initial)?;
    let n = uint(&eval(ctx, n)?, 0, 4096)?;
    if !compatible_state(&initial, &initial) {
        return Err(err(
            "Recurrence state must be a finite scalar or a vector of at most 32 scalars",
        ));
    }
    scoped(ctx, &[index, state], |ctx| {
        let mut result = vec![initial];
        for i in 1..=n {
            bind(ctx, index, KalkValue::from(i as i64));
            bind(ctx, state, result.last().unwrap().clone());
            let next = eval(ctx, expr)?;
            if !compatible_state(&result[0], &next) {
                return Err(err("Recurrence changed state shape or became non-finite"));
            }
            result.push(next);
        }
        Ok(KalkValue::Vector(result))
    })
}
fn subs_num(ctx: &mut Context, a: &[Expr]) -> Result<KalkValue, KalkError> {
    let [expr, var, value] = a else {
        return Err(count("subs_num", 3, a.len()));
    };
    let var = local(var)?;
    let value = eval(ctx, value)?;
    scoped(ctx, &[var], |ctx| {
        bind(ctx, var, value);
        eval(ctx, expr)
    })
}
fn eval_compare(ctx: &mut Context, a: &[Expr]) -> Result<KalkValue, KalkError> {
    let [expr, var, args] = a else {
        return Err(count("eval_compare", 3, a.len()));
    };
    let var = local(var)?;
    let args = eval(ctx, args)?;
    let args = vec_value(&args)?;
    if args.len() > 4096 {
        return Err(err("Evaluation comparison accepts at most 4096 arguments"));
    }
    scoped(ctx, &[var], |ctx| {
        let mut result = Vec::new();
        let mut previous: Option<KalkValue> = None;
        for x in args {
            bind(ctx, var, x.clone());
            let value = eval(ctx, expr)?;
            finite(&value)?;
            let delta = match &previous {
                None => KalkValue::from(0),
                Some(p) => number(norm(&value.clone().sub_without_unit(p)?)),
            };
            previous = Some(value.clone());
            result.push(KalkValue::Vector(vec![x.clone(), value, delta]));
        }
        Ok(KalkValue::Vector(result))
    })
}
fn limit_num(ctx: &mut Context, a: &[Expr]) -> Result<KalkValue, KalkError> {
    let [expr, var, target, side, more @ ..] = a else {
        return Err(count("limit_num", 4, a.len()));
    };
    if more.len() > 1 {
        return Err(count("limit_num", 5, a.len()));
    }
    let var = local(var)?;
    let point = eval(ctx, target)?;
    let x = binary_real(&point)?;
    let direction = binary_real(&eval(ctx, side)?)?;
    if direction != -1. && direction != 0. && direction != 1. {
        return Err(err("Limit direction must be -1, 0 or 1"));
    }
    let tolerance = option(ctx, more.first(), 1e-7, tol)?;
    scoped(ctx, &[var], |ctx| {
        let mut one_side = |d: f64| -> Result<(KalkValue, KalkFloat), KalkError> {
            let mut h = x.abs().max(1.) * 0.125;
            let mut last: Option<KalkValue> = None;
            let mut prior = None::<KalkValue>;
            let mut consecutive = 0;
            for _ in 0..36 {
                let near = point.clone().add_without_unit(&KalkValue::from(d * h))?;
                if same_point(&point, &near) {
                    break;
                }
                bind(ctx, var, near);
                let value = eval(ctx, expr)?;
                finite(&value)?;
                if let Some(older) = last.replace(value.clone()) {
                    let extrapolated = scale(value.clone(), 2.)?.sub_without_unit(&older)?;
                    if let Some(p) = prior.replace(extrapolated.clone()) {
                        let error = norm(&extrapolated.clone().sub_without_unit(&p)?);
                        let raw_error = norm(&value.clone().sub_without_unit(&older)?);
                        let scale = super::max(norm(&extrapolated), super::center_step(&point, 1.))
                            * tolerance;
                        if error <= scale && raw_error <= scale * 4. {
                            consecutive += 1;
                        } else {
                            consecutive = 0;
                        }
                        if consecutive >= 3 {
                            return Ok((extrapolated, error));
                        }
                    }
                }
                h *= 0.5;
            }
            Err(err(
                "Sampled finite limit did not stabilize; this is not a symbolic limit proof",
            ))
        };
        let (value, error) = if direction != 0. {
            one_side(direction)?
        } else {
            let (left, le) = one_side(-1.)?;
            let (right, re) = one_side(1.)?;
            let disagreement = norm(&left.clone().sub_without_unit(&right)?);
            if disagreement
                > super::max(
                    super::max(norm(&left), norm(&right)),
                    super::center_step(&point, 1.),
                ) * tolerance
            {
                return Err(err("The sampled two-sided limit did not agree"));
            }
            (
                scale(left.add_without_unit(&right)?, 0.5)?,
                super::max(super::max(le, re), disagreement),
            )
        };
        Ok(KalkValue::Vector(vec![value, number(error)]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;

    fn calculate(ctx: &mut parser::Context, input: &str) -> Result<KalkValue, KalkError> {
        #[cfg(feature = "rug")]
        let outcome = parser::eval(ctx, input, 128)?;
        #[cfg(not(feature = "rug"))]
        let outcome = parser::eval(ctx, input)?;
        Ok(outcome.expect("expected a calculator result").get_value())
    }
    fn value(ctx: &mut parser::Context, source: &str) -> KalkValue {
        calculate(ctx, source).unwrap_or_else(|e| panic!("{}: {}", source, e))
    }
    fn check(ctx: &mut parser::Context, source: &str, expected: f64, tolerance: f64) {
        let v = value(ctx, source);
        assert!(
            (v.to_f64() - expected).abs() <= tolerance,
            "{}: {}",
            source,
            v
        );
        assert!(v.imaginary_to_f64().abs() <= tolerance);
    }
    fn vector(v: KalkValue) -> Vec<KalkValue> {
        let KalkValue::Vector(v) = v else {
            panic!("expected a result vector")
        };
        v
    }
    fn check_vector(ctx: &mut parser::Context, source: &str, expected: &[f64], tolerance: f64) {
        let v = vector(value(ctx, source));
        assert_eq!(v.len(), expected.len());
        for (result, &expected) in v.iter().zip(expected) {
            assert!(
                (result.to_f64() - expected).abs() <= tolerance,
                "{}: {} != {}",
                source,
                result,
                expected
            );
            assert!(result.imaginary_to_f64().abs() <= tolerance);
        }
    }

    #[test]
    fn adaptive_ode_scalar_and_vector_states() {
        let mut ctx = parser::Context::new();
        check(&mut ctx, "ode(y,t,y,0,1,1)", std::f64::consts::E, 2e-7);
        check_vector(
            &mut ctx,
            "ode((y⟦2⟧,-y⟦1⟧),t,y,0,(1,0),pi/2)",
            &[0., -1.],
            2e-7,
        );
        check(&mut ctx, "ode(y,t,y,1,e,0)", 1., 2e-7);
        let info = vector(value(&mut ctx, "ode_info(y,t,y,0,1,1)"));
        assert!((info[0].to_f64() - std::f64::consts::E).abs() < 2e-7);
        assert!(info[1].to_f64() > 0. && info[2].to_f64() >= 12.);
        assert!(calculate(&mut ctx, "ode(y,t,y,0,1,1,1e-12,1)").is_err());
    }
    #[test]
    fn split_and_improper_quadrature_do_not_use_principal_values() {
        let mut ctx = parser::Context::new();
        check(&mut ctx, "quad_split(abs(x-0.2),x,(0,0.2,1))", 0.34, 1e-7);
        check(&mut ctx, "quad_improper(exp(-x),x,0,infinity(1))", 1., 2e-7);
        check(
            &mut ctx,
            "quad_improper(exp(-x^2),x,infinity(-1),infinity(1))",
            std::f64::consts::PI.sqrt(),
            2e-7,
        );
        check(
            &mut ctx,
            "quad_improper(exp(-x),x,infinity(1),0)",
            -1.,
            2e-7,
        );
        assert!(calculate(&mut ctx, "quad_improper(1/x,x,1,infinity(1))").is_err());
        assert!(calculate(&mut ctx, "quad_split(1/x,x,(-1,0,1))").is_err());
    }
    #[test]
    fn transforms_recurrences_and_scoped_evaluation() {
        let mut ctx = parser::Context::new();
        check(&mut ctx, "laplace_num(1,x,2,0,infinity(1))", 0.5, 2e-7);
        check(&mut ctx, "fourier_num(1,x,1,0,2*pi)", 0., 2e-7);
        check_vector(
            &mut ctx,
            "recurrence(k*v,k,v,1,5)",
            &[1., 1., 2., 6., 24., 120.],
            1e-12,
        );
        check(&mut ctx, "x=7;subs_num(x^2,x,3)", 9., 0.);
        check(&mut ctx, "x", 7., 0.);
        let rows = vector(value(&mut ctx, "eval_compare(x^2,x,(1,2,3))"));
        assert_eq!(vector(rows[2].clone())[2].to_f64(), 5.);
        check(&mut ctx, "differentiate_at(sin(x),x,0)", 1., 2e-7);
    }
    #[test]
    fn restricted_symbolic_forms_and_approximations() {
        let mut ctx = parser::Context::new();
        check_vector(
            &mut ctx,
            "taylor_at(exp(x)*sin(x),x,0,3)",
            &[0., 1., 1., 1. / 3.],
            1e-14,
        );
        check_vector(&mut ctx, "expand_poly((x+1)^3,x)", &[1., 3., 3., 1.], 1e-14);
        check_vector(&mut ctx, "diff_poly((x+1)^3,x,2)", &[6., 6.], 1e-14);
        check_vector(
            &mut ctx,
            "antideriv_poly(3*x^2,x)",
            &[0., 0., 0., 1.],
            1e-14,
        );
        check_vector(&mut ctx, "asymptotic_coeffs(1,3)", &[1., -0.5, 0.75], 1e-14);
        check(&mut ctx, "limit_rational((-1,0,1),(-1,1),1)", 2., 1e-14);
        check(&mut ctx, "residue_rational((0,1),(1,-2,1),1)", 1., 1e-14);
        let estimate = vector(value(&mut ctx, "limit_num(sin(x)/x,x,0,0)"));
        assert!((estimate[0].to_f64() - 1.).abs() < 1e-7);
        check(&mut ctx, "interp((0,1,2),(0,1,4),1.5)", 2.25, 1e-14);
        check_vector(&mut ctx, "polyfit((0,1,2,3),(1,3,5,7),1)", &[1., 2.], 1e-12);
        assert!(calculate(&mut ctx, "expand_poly(sin(x),x)").is_err());
        assert!(calculate(&mut ctx, "limit_rational((1,),(0,1),0)").is_err());
    }
    #[test]
    fn public_signal_and_special_functions_dispatch() {
        let mut ctx = parser::Context::new();
        check_vector(&mut ctx, "convolve((1,2),(3,4))", &[3., 10., 8.], 1e-14);
        check_vector(&mut ctx, "ifft(fft((1,2,3,4)))", &[1., 2., 3., 4.], 1e-12);
        check_vector(&mut ctx, "window(3,1)", &[0., 1., 0.], 1e-14);
        check(&mut ctx, "besselj(1,1)", 0.4400505857449335, 1e-14);
        check(&mut ctx, "airybi(3)", 14.03732896373023, 1e-12);
        check(&mut ctx, "gammainc_q(1,2)", (-2.0_f64).exp(), 1e-13);
        check(&mut ctx, "betainc(2,2,0.25)", 0.15625, 1e-13);
    }
}
