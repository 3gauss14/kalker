use std::f64::consts::PI;

use super::{eval_expr, quadrature_binding_name, Context};
use crate::{
    ast::{Expr, Identifier, Stmt},
    errors::KalkError,
    float,
    kalk_value::{KalkFloat, KalkValue},
    lexer::TokenKind,
    primitive,
};

const MAX_ORDER: usize = 128;
const DEFAULT_CONTOUR_ORDER: usize = 64;

struct RealInterval {
    center: KalkFloat,
    half_width: KalkFloat,
    // If binary64 cannot safely halve the interval, accumulate at a larger
    // scale and round just once when returning the integral.
    narrow: Option<(KalkFloat, KalkFloat)>,
}

impl RealInterval {
    fn new(context: &mut Context, a: &Expr, b: &Expr) -> Result<Self, KalkError> {
        let a = real_scalar(eval_expr(context, a, None)?)?;
        let b = real_scalar(eval_expr(context, b, None)?)?;
        #[cfg(not(feature = "rug"))]
        {
            let width = b - a;
            if width != 0.0 && width.abs() < f64::MIN_POSITIVE * 2.0 {
                return Ok(Self {
                    center: a,
                    half_width: (width * Self::NARROW_SCALE) * 0.5,
                    narrow: Some((a, width)),
                });
            }
        }
        let a = a * 0.5f64;
        let b = b * 0.5f64;
        Ok(Self {
            center: a.clone() + b.clone(),
            half_width: b - a,
            narrow: None,
        })
    }

    const NARROW_SCALE: f64 = 4_294_967_296.0; // 2^32

    fn at(&self, x: f64) -> KalkValue {
        let real = if let Some((a, width)) = &self.narrow {
            a.clone() + width.clone() * (0.5 * (1.0 + x))
        } else {
            self.center.clone() + self.half_width.clone() * x
        };
        KalkValue::Number(real, float!(0), None)
    }

    fn result(&self, value: KalkValue) -> Result<KalkValue, KalkError> {
        if self.narrow.is_some() {
            value.mul_without_unit(&KalkValue::from(1.0 / Self::NARROW_SCALE))
        } else {
            Ok(value)
        }
    }

    fn derivative_scale(&self) -> f64 {
        if self.narrow.is_some() {
            Self::NARROW_SCALE
        } else {
            1.0
        }
    }
}

fn finite_scalar(value: KalkValue) -> Result<KalkValue, KalkError> {
    match &value {
        KalkValue::Number(_, _, Some(_)) => Err(KalkError::InvalidUnit),
        KalkValue::Number(real, imaginary, None) if real.is_finite() && imaginary.is_finite() => {
            Ok(value)
        }
        _ => Err(KalkError::Expected("a finite scalar number".into())),
    }
}

fn real_scalar(value: KalkValue) -> Result<KalkFloat, KalkError> {
    match finite_scalar(value)? {
        KalkValue::Number(real, imaginary, None) if imaginary == 0.0 => Ok(real),
        _ => Err(KalkError::ExpectedReal),
    }
}

fn integration_order(context: &mut Context, expression: &Expr) -> Result<usize, KalkError> {
    let n = real_scalar(eval_expr(context, expression, None)?)?;
    if n < 1.0 || n > MAX_ORDER as f64 || n.clone().fract() != 0.0 {
        return Err(KalkError::Expected(format!(
            "a quadrature order from 1 to {}",
            MAX_ORDER
        )));
    }
    Ok(primitive!(n) as usize)
}

fn sample(
    context: &mut Context,
    expression: &Expr,
    variable: &str,
    value: KalkValue,
) -> Result<KalkValue, KalkError> {
    sample_with_mode(context, expression, variable, value, true)
}

fn sample_with_mode(
    context: &mut Context,
    expression: &Expr,
    variable: &str,
    value: KalkValue,
    allow_named: bool,
) -> Result<KalkValue, KalkError> {
    const NO_UNIT: Option<&String> = None;
    if let Expr::Var(identifier) = expression {
        if allow_named && context.symbol_table.contains_fn(&identifier.full_name) {
            let call = Expr::FnCall(identifier.clone(), vec![Expr::Preevaluated(value)]);
            return finite_scalar(eval_expr(context, &call, NO_UNIT)?);
        }
    }

    // Private symbol names keep the quadrature coordinate separate from
    // enclosing function parameters, sum variables, and top-level bindings.
    let name = quadrature_binding_name(variable);
    let old = context.symbol_table.get_and_remove_var(&name);
    context.symbol_table.set(Stmt::VarDecl(
        Identifier::from_full_name(&name),
        Box::new(Expr::Preevaluated(value)),
    ));
    let result = eval_expr(context, expression, NO_UNIT);
    context.symbol_table.get_and_remove_var(&name);
    if let Some(old) = old {
        context.symbol_table.set(old);
    }
    finite_scalar(result?)
}

// Returns P_n(x) and P_{n-1}(x).
fn legendre_pair(n: usize, x: f64) -> (f64, f64) {
    let (mut current, mut previous) = (x, 1.0);
    for k in 2..=n {
        let k = k as f64;
        let next = ((2.0 * k - 1.0) * x * current - (k - 1.0) * previous) / k;
        previous = current;
        current = next;
    }
    (current, previous)
}

fn gauss_nodes(n: usize) -> Result<Vec<(f64, f64)>, KalkError> {
    let mut nodes = Vec::with_capacity(n);
    for index in 0..(n + 1) / 2 {
        // Cosine approximation followed by Newton iteration.
        let mut x = (PI * (index as f64 + 0.75) / (n as f64 + 0.5)).cos();
        let mut converged = false;
        for _ in 0..32 {
            let (polynomial, previous) = legendre_pair(n, x);
            let slope = n as f64 * (previous - x * polynomial) / (1.0 - x * x);
            let next = x - polynomial / slope;
            if (next - x).abs() <= 2.0 * f64::EPSILON {
                x = next;
                converged = true;
                break;
            }
            x = next;
        }
        let central_node = n % 2 == 1 && index == n / 2;
        if central_node {
            x = 0.0;
        }
        if !converged || x.abs() >= 1.0 {
            return Err(KalkError::EvaluationError(
                "could not build Gauss--Legendre nodes".into(),
            ));
        }
        let (polynomial, previous) = legendre_pair(n, x);
        let slope = n as f64 * (previous - x * polynomial) / (1.0 - x * x);
        let weight = 2.0 / ((1.0 - x * x) * slope * slope);
        nodes.push((x, weight));
        if !central_node {
            nodes.push((-x, weight));
        }
    }
    Ok(nodes)
}

fn weighted_product(
    left: KalkValue,
    right: KalkValue,
    weight: f64,
) -> Result<KalkValue, KalkError> {
    let magnitude = |x: &KalkValue| x.to_f64().abs().max(x.imaginary_to_f64().abs());
    let weight_value = KalkValue::from(weight);
    // Fold a reducing weight into the larger factor before multiplying;
    // a tiny smaller factor must not underflow before we apply the large one.
    if weight < 1.0 {
        if magnitude(&left) >= magnitude(&right) {
            left.mul_without_unit(&weight_value)?
                .mul_without_unit(&right)
        } else {
            right
                .mul_without_unit(&weight_value)?
                .mul_without_unit(&left)
        }
    } else {
        left.mul_without_unit(&right)?
            .mul_without_unit(&weight_value)
    }
}

fn weighted_sum(
    n: usize,
    mut term: impl FnMut(f64, f64) -> Result<KalkValue, KalkError>,
) -> Result<KalkValue, KalkError> {
    let mut sum = KalkValue::from(0);
    for (x, weight) in gauss_nodes(n)? {
        sum = sum.add_without_unit(&term(x, weight)?)?;
    }
    finite_scalar(sum)
}

pub(super) fn gaussquad(context: &mut Context, args: &[Expr]) -> Result<KalkValue, KalkError> {
    let (integrand, a, b, n) = match args {
        [integrand, a, b, n] => (integrand, a, b, n),
        _ => {
            return Err(KalkError::IncorrectAmountOfArguments(
                4,
                "gaussquad".into(),
                args.len(),
            ))
        }
    };
    let interval = RealInterval::new(context, a, b)?;
    let order = integration_order(context, n)?;
    if interval.half_width == 0.0 {
        return Ok(KalkValue::from(0));
    }
    let scale = KalkValue::Number(interval.half_width.clone(), float!(0), None);
    interval.result(weighted_sum(order, |x, weight| {
        weighted_product(
            sample(context, integrand, "x", interval.at(x))?,
            scale.clone(),
            weight,
        )
    })?)
}

pub(super) fn contourint(context: &mut Context, args: &[Expr]) -> Result<KalkValue, KalkError> {
    let (integrand, path, a, b, order) = match args {
        [integrand, path, a, b] => (integrand, path, a, b, DEFAULT_CONTOUR_ORDER),
        [integrand, path, a, b, n] => (integrand, path, a, b, integration_order(context, n)?),
        _ => {
            return Err(KalkError::EvaluationError(format!(
                "contourint expects 4 or 5 arguments, got {}",
                args.len()
            )))
        }
    };
    let interval = RealInterval::new(context, a, b)?;
    if interval.half_width == 0.0 {
        return Ok(KalkValue::from(0));
    }

    interval.result(weighted_sum(order, |x, weight| {
        let z = sample(context, path, "t", interval.at(x))?;
        let derivative = path_derivative(context, path, &interval, x, true)?;
        weighted_product(sample(context, integrand, "z", z)?, derivative, weight)
    })?)
}

fn path_derivative(
    context: &mut Context,
    path: &Expr,
    interval: &RealInterval,
    x: f64,
    allow_named: bool,
) -> Result<KalkValue, KalkError> {
    match path {
        Expr::Group(inner) => return path_derivative(context, inner, interval, x, false),
        Expr::Literal(_) | Expr::Preevaluated(_) => return Ok(KalkValue::from(0)),
        Expr::Var(identifier) if identifier.full_name == quadrature_binding_name("t") => {
            return Ok(KalkValue::Number(
                interval.half_width.clone(),
                float!(0),
                None,
            ));
        }
        // Differentiate additive terms separately: z is still sampled from
        // the original expression, but the offset cannot erase increments
        // in a smaller path term before their differences are formed.
        Expr::Binary(left, op @ (TokenKind::Plus | TokenKind::Minus), right) => {
            let left = path_derivative(context, left, interval, x, false)?;
            let right = path_derivative(context, right, interval, x, false)?;
            return if *op == TokenKind::Plus {
                left.add_without_unit(&right)
            } else {
                left.sub_without_unit(&right)
            };
        }
        _ => {}
    }
    // A fourth-order stencil over the normalized [-1,1] coordinate;
    // no sample crosses the contour's parameter endpoints.
    let h = 1e-3f64.min((1.0 - x.abs()) * 0.25);
    let mut point = |u| sample_with_mode(context, path, "t", interval.at(u), allow_named);
    let near = point(x + h)?.sub_without_unit(&point(x - h)?)?;
    let far = point(x + 2.0 * h)?.sub_without_unit(&point(x - 2.0 * h)?)?;
    let scale = interval.derivative_scale();
    let fine = near.mul_without_unit(&KalkValue::from(scale / (2.0 * h)))?;
    let coarse = far.mul_without_unit(&KalkValue::from(scale / (4.0 * h)))?;
    // Richardson correction, without multiplying a large slope by 4/3.
    let correction = fine
        .clone()
        .sub_without_unit(&coarse)?
        .mul_without_unit(&KalkValue::from(1.0 / 3.0))?;
    fine.add_without_unit(&correction)
}
#[cfg(test)]
mod tests {
    use crate::{errors::KalkError, parser};

    fn evaluate(
        context: &mut parser::Context,
        input: &str,
    ) -> Result<crate::calculation_result::CalculationResult, KalkError> {
        #[cfg(feature = "rug")]
        let result = parser::eval(context, input, 128);
        #[cfg(not(feature = "rug"))]
        let result = parser::eval(context, input);
        result.map(|value| value.expect("input should produce a result"))
    }

    fn assert_close(input: &str, expected_re: f64, expected_im: f64) {
        let mut context = parser::Context::new();
        let value = evaluate(&mut context, input).unwrap();
        assert!(
            (value.to_f64() - expected_re).abs() < 1e-8,
            "wrong real part for {}: {}",
            input,
            value.to_f64()
        );
        assert!(
            (value.imaginary_to_f64() - expected_im).abs() < 1e-8,
            "wrong imaginary part for {}: {}",
            input,
            value.imaginary_to_f64()
        );
    }

    #[test]
    fn gauss_legendre_integrates_polynomials_and_reversed_bounds() {
        assert_close("gaussquad(x^5, -1, 2, 3)", 10.5, 0.0);
        assert_close("gaussquad(x^5, 2, -1, 3)", -10.5, 0.0);
        assert_close("f(x)=x^4\ngaussquad(f, 0, 1, 3)", 0.2, 0.0);
        assert_close("gaussquad(sin, 0, pi, 12)", 2.0, 0.0);
        assert_close("gaussquad(3*x + 2, 0, 4, 1)", 32.0, 0.0);
        assert_close("gaussquad(x^126, 0, 1, 128)", 1.0 / 127.0, 0.0);
    }

    #[test]
    fn quadrature_scales_before_accumulating_large_samples() {
        let mut context = parser::Context::new();
        for (input, expected) in &[
            ("gaussquad((10^308), 0, 0.5, 2)", 5e307),
            ("gaussquad(10^(-308), -(10^308), (10^308), 1)", 2.0),
            ("contourint((10^308), t, 0, 0.5, 2)", 5e307),
            ("contourint(10^(-308), t, -(10^308), (10^308), 1)", 2.0),
        ] {
            let actual = evaluate(&mut context, input).unwrap().to_f64();
            assert!(
                (actual / expected - 1.0).abs() < 1e-10,
                "{}: {}",
                input,
                actual
            );
        }
    }

    #[test]
    fn contour_integrates_circle_with_both_orientations() {
        assert_close(
            "f(w)=1/w\nc(t)=exp(i*t)\ncontourint(f, c(t), 0, 2*pi)",
            0.0,
            std::f64::consts::TAU,
        );
        assert_close(
            "contourint(1/z, exp(i*t), 2*pi, 0, 32)",
            0.0,
            -std::f64::consts::TAU,
        );
        assert_close(
            "z(t)=exp(i*t)\ncontourint(1/z, z, 0, 2*pi, 24)",
            0.0,
            std::f64::consts::TAU,
        );
        assert_close("contourint(z, t+i*t, 0, 1)", 0.0, 1.0);
    }

    #[test]
    fn quadrature_binding_is_lexical_and_local() {
        let mut context = parser::Context::new();
        let result = evaluate(&mut context, "x=7\ng(x)=gaussquad(x^2, 0, x, 3)\ng(2)").unwrap();
        assert!((result.to_f64() - 8.0 / 3.0).abs() < 1e-8);
        assert!(evaluate(&mut context, "gaussquad(1/0, 0, 1, 3)").is_err());
        assert_eq!(evaluate(&mut context, "x").unwrap().to_f64(), 7.0);
        assert_close("gaussquad(x+gaussquad(x,0,1,3),0,1,3)", 1.0, 0.0);
    }

    #[test]
    fn quadrature_rejects_bad_order_and_nonreal_bounds() {
        let mut context = parser::Context::new();
        for input in &[
            "gaussquad(x, 0, 1, 0)",
            "gaussquad(x, 0, 1, 2.5)",
            "gaussquad(x, 0, 1, 129)",
            "contourint(z, t, i, 1)",
        ] {
            assert!(evaluate(&mut context, input).is_err(), "accepted {}", input);
        }
    }
}
