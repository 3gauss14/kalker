use super::{binary_real, count, err, eval, local, uint, vec_value};
use crate::{
    ast::Expr, errors::KalkError, interpreter::Context, kalk_value::KalkValue, lexer::TokenKind,
};

pub(super) fn supports(name: &str) -> bool {
    matches!(
        name,
        "interp"
            | "polyfit"
            | "expand_poly"
            | "diff_poly"
            | "antideriv_poly"
            | "asymptotic_coeffs"
            | "limit_rational"
            | "residue_rational"
    )
}
fn numbers(v: &KalkValue) -> Result<Vec<f64>, KalkError> {
    vec_value(v)?.iter().map(binary_real).collect()
}
fn result(values: Vec<f64>) -> Result<KalkValue, KalkError> {
    if values.iter().any(|x| !x.is_finite()) {
        return Err(err(
            "Polynomial or series exceeded the binary64 working range",
        ));
    }
    Ok(KalkValue::Vector(
        values.into_iter().map(KalkValue::from).collect(),
    ))
}

fn zeros(p: usize) -> Vec<f64> {
    vec![0.; p]
}
fn constant(x: f64, p: usize) -> Vec<f64> {
    let mut a = zeros(p);
    a[0] = x;
    a
}
fn add(a: &[f64], b: &[f64], scale: f64) -> Vec<f64> {
    a.iter().zip(b).map(|(x, y)| x + scale * y).collect()
}
fn mul(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut c = zeros(a.len());
    for i in 0..a.len() {
        for j in 0..a.len() - i {
            c[i + j] += a[i] * b[j];
        }
    }
    c
}
fn quotient(a: &[f64], b: &[f64]) -> Result<Vec<f64>, KalkError> {
    if b[0] == 0. || !b[0].is_finite() {
        return Err(err(
            "Taylor division has a zero or non-finite denominator at the expansion point",
        ));
    }
    let mut q = zeros(a.len());
    for i in 0..a.len() {
        let mut y = a[i];
        for j in 1..=i.min(b.len() - 1) {
            y -= b[j] * q[i - j];
        }
        q[i] = y / b[0];
    }
    Ok(q)
}
fn exp(a: &[f64]) -> Vec<f64> {
    let mut p = constant(a[0].exp(), a.len());
    for i in 1..a.len() {
        p[i] = (1..=i).map(|j| (j as f64) * a[j] * p[i - j]).sum::<f64>() / (i as f64);
    }
    p
}
fn ln(a: &[f64]) -> Result<Vec<f64>, KalkError> {
    if a[0] <= 0. {
        return Err(err(
            "Real Taylor series for ln requires a positive value at its center",
        ));
    }
    let mut derivative = zeros(a.len());
    for i in 1..a.len() {
        derivative[i - 1] = i as f64 * a[i];
    }
    let q = quotient(&derivative, a)?;
    let mut p = constant(a[0].ln(), a.len());
    for i in 1..a.len() {
        p[i] = q[i - 1] / i as f64;
    }
    Ok(p)
}
fn sin_cos(a: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let (sin, cos) = a[0].sin_cos();
    let mut s = constant(sin, a.len());
    let mut c = constant(cos, a.len());
    for i in 1..a.len() {
        s[i] = (1..=i).map(|j| j as f64 * a[j] * c[i - j]).sum::<f64>() / i as f64;
        c[i] = -(1..=i).map(|j| j as f64 * a[j] * s[i - j]).sum::<f64>() / i as f64;
    }
    (s, c)
}
fn power(a: &[f64], b: &[f64]) -> Result<Vec<f64>, KalkError> {
    let n = a.len();
    if b[1..].iter().all(|&x| x == 0.) && b[0].fract() == 0. && b[0].abs() <= 1024. {
        let mut e = b[0].abs() as u32;
        let mut current = a.to_vec();
        let mut p = constant(1., n);
        while e > 0 {
            if e & 1 != 0 {
                p = mul(&p, &current);
            }
            e >>= 1;
            if e > 0 {
                current = mul(&current, &current);
            }
        }
        if b[0] < 0. {
            return quotient(&constant(1., n), &p);
        }
        return Ok(p);
    }
    Ok(exp(&mul(b, &ln(a)?)))
}
fn jet(
    ctx: &mut Context,
    expr: &Expr,
    var: &str,
    x: f64,
    n: usize,
    depth: usize,
) -> Result<Vec<f64>, KalkError> {
    if depth > 64 {
        return Err(err("Series expression nesting exceeds 64"));
    }
    let mut recurse = |e: &Expr| jet(ctx, e, var, x, n, depth + 1);
    let r = match expr {
        Expr::Var(v) if v.full_name == var => {
            let mut p = constant(x, n);
            if n > 1 {
                p[1] = 1.;
            }
            p
        }
        Expr::Group(e) => recurse(e)?,
        Expr::Unary(TokenKind::Minus, e) => recurse(e)?.iter().map(|x| -x).collect(),
        Expr::Binary(l, op, r) => {
            let l = recurse(l)?;
            let r = recurse(r)?;
            match op {
                TokenKind::Plus => add(&l, &r, 1.),
                TokenKind::Minus => add(&l, &r, -1.),
                TokenKind::Star => mul(&l, &r),
                TokenKind::Slash => quotient(&l, &r)?,
                TokenKind::Power => power(&l, &r)?,
                _ => return Err(err("Unsupported operator in a Taylor series")),
            }
        }
        Expr::FnCall(id, args) if args.len() == 1 => {
            let p = recurse(&args[0])?;
            match id.full_name.as_str() {
                "exp" => exp(&p),
                "ln" => ln(&p)?,
                "sin" => sin_cos(&p).0,
                "cos" => sin_cos(&p).1,
                "tan" => {
                    let (s, c) = sin_cos(&p);
                    quotient(&s, &c)?
                }
                "sqrt" => power(&p, &constant(0.5, n))?,
                "sinh" | "cosh" => {
                    let neg = p.iter().map(|x| -x).collect::<Vec<_>>();
                    add(
                        &exp(&p),
                        &exp(&neg),
                        if id.full_name == "sinh" { -1. } else { 1. },
                    )
                    .into_iter()
                    .map(|x| x * 0.5)
                    .collect()
                }
                _ => {
                    return Err(err(
                        "Taylor supports exp, ln, sin, cos, tan, sqrt, sinh and cosh",
                    ))
                }
            }
        }
        Expr::Literal(_) | Expr::Var(_) | Expr::Preevaluated(_) => {
            constant(binary_real(&eval(ctx, expr)?)?, n)
        }
        _ => return Err(err("Unsupported expression in a Taylor series")),
    };
    if r.iter().any(|x| !x.is_finite()) {
        return Err(err("Non-finite Taylor coefficient"));
    }
    Ok(r)
}
pub(super) fn taylor(
    ctx: &mut Context,
    a: &[Expr],
    derivative: bool,
) -> Result<KalkValue, KalkError> {
    let name = if derivative {
        "jet_derivative"
    } else {
        "taylor_at"
    };
    let [expr, var, center, order] = a else {
        return Err(count(name, 4, a.len()));
    };
    let x = binary_real(&eval(ctx, center)?)?;
    let n = uint(&eval(ctx, order)?, 0, 32)?;
    let coefficients = jet(ctx, expr, local(var)?, x, n + 1, 0)?;
    if derivative {
        let value = coefficients[n] * (1..=n).map(|k| k as f64).product::<f64>();
        if !value.is_finite() {
            return Err(err("Analytically constructed derivative exceeds binary64"));
        }
        Ok(KalkValue::from(value))
    } else {
        result(coefficients)
    }
}

fn degree(ctx: &mut Context, expr: &Expr, var: &str, depth: usize) -> Result<usize, KalkError> {
    if depth > 64 {
        return Err(err("Polynomial expression nesting exceeds 64"));
    }
    let mut sub = |e: &Expr| degree(ctx, e, var, depth + 1);
    let n = match expr {
        Expr::Var(id) if id.full_name == var => 1,
        Expr::Group(e) | Expr::Unary(TokenKind::Minus, e) => sub(e)?,
        Expr::Binary(a, op, b) => {
            let l = sub(a)?;
            let r = sub(b)?;
            match op {
                TokenKind::Plus | TokenKind::Minus => l.max(r),
                TokenKind::Star => l + r,
                TokenKind::Slash if r == 0 => l,
                TokenKind::Power if r == 0 => l * uint(&eval(ctx, b)?, 0, 32)?,
                _ => {
                    return Err(err(
                        "Only polynomial operations and constant divisors are supported",
                    ))
                }
            }
        }
        Expr::Literal(_) | Expr::Var(_) | Expr::Preevaluated(_) => 0,
        _ => return Err(err("Expected a real polynomial in the selected variable")),
    };
    if n > 32 {
        return Err(err("Polynomial degree exceeds 32"));
    }
    Ok(n)
}
pub(super) fn symbolic(ctx: &mut Context, name: &str, a: &[Expr]) -> Result<KalkValue, KalkError> {
    let [expr, var, opts @ ..] = a else {
        return Err(count(name, 2, a.len()));
    };
    if opts.len() > usize::from(name == "diff_poly") {
        return Err(count(name, 2 + usize::from(name == "diff_poly"), a.len()));
    }
    let variable = local(var)?;
    let n = degree(ctx, expr, variable, 0)?;
    let p = jet(ctx, expr, variable, 0., n + 1, 0)?;
    match name {
        "expand_poly" => result(p),
        "antideriv_poly" => {
            let mut out = vec![0.];
            for (k, v) in p.into_iter().enumerate() {
                let d = (k + 1) as f64;
                let c = v / d;
                if (d * c - v).abs() > 4. * f64::EPSILON * v.abs() {
                    return Err(err(
                        "Antiderivative failed its coefficient derivative check",
                    ));
                }
                out.push(c);
            }
            result(out)
        }
        "diff_poly" => {
            let order = if let Some(e) = opts.first() {
                uint(&eval(ctx, e)?, 1, 32)?
            } else {
                1
            };
            if order > n {
                return result(vec![0.]);
            }
            result(
                p.into_iter()
                    .enumerate()
                    .skip(order)
                    .map(|(k, x)| x * ((k - order + 1)..=k).fold(1., |p, i| p * i as f64))
                    .collect(),
            )
        }
        _ => Err(err("Unknown polynomial command")),
    }
}

fn shifted(a: &[f64], x: f64) -> Vec<f64> {
    let mut p = zeros(a.len());
    for &c in a.iter().rev() {
        for j in (1..p.len()).rev() {
            p[j] = p[j] * x + p[j - 1];
        }
        p[0] = p[0] * x + c;
    }
    p
}
fn order(a: &[f64]) -> Option<usize> {
    a.iter().position(|&x| x != 0.)
}
fn polynomial(v: &KalkValue) -> Result<Vec<f64>, KalkError> {
    let mut p = numbers(v)?;
    if p.len() > 33 {
        return Err(err("Polynomial coefficient vectors have at most 33 terms"));
    }
    while p.len() > 1 && p.last() == Some(&0.) {
        p.pop();
    }
    Ok(p)
}
fn rational(name: &str, a: &[KalkValue]) -> Result<KalkValue, KalkError> {
    let [p, q, at, more @ ..] = a else {
        return Err(count(name, 3, a.len()));
    };
    if more.len() > usize::from(name == "limit_rational") {
        return Err(count(
            name,
            3 + usize::from(name == "limit_rational"),
            a.len(),
        ));
    }
    let p = polynomial(p)?;
    let q = polynomial(q)?;
    if order(&q).is_none() {
        return Err(err("Denominator polynomial cannot be zero"));
    }
    if !matches!(at, KalkValue::Number(_, _, None)) || at.has_imaginary() {
        return Err(KalkError::ExpectedReal);
    }
    let x = at.to_f64();
    let side = if let Some(side) = more.first() {
        let side = binary_real(side)?;
        if side != 0. && side != -1. && side != 1. {
            return Err(err("Limit side must be -1, 0 or 1"));
        }
        side
    } else {
        0.
    };
    if x.is_infinite() && at.to_float().is_infinite() && name == "limit_rational" {
        if order(&p).is_none() || p.len() < q.len() {
            return Ok(KalkValue::from(0));
        }
        let lead = p[p.len() - 1] / q[q.len() - 1];
        if p.len() == q.len() {
            if !lead.is_finite() {
                return Err(err("Finite rational limit exceeds binary64"));
            }
            return Ok(KalkValue::from(lead));
        }
        let sign = if x < 0. && (p.len() - q.len()) % 2 == 1 {
            -lead
        } else {
            lead
        };
        return Ok(KalkValue::from(sign.signum() * f64::INFINITY));
    }
    if !x.is_finite() {
        return Err(err("Expected a finite binary64 limit point or pole"));
    }
    let p = shifted(&p, x);
    let q = shifted(&q, x);
    if p.iter().chain(q.iter()).any(|x| !x.is_finite()) {
        return Err(err("Shifted rational coefficients overflowed"));
    }
    let ordinal = order(&q).ok_or_else(|| err("Denominator vanished at working precision"))?;
    if name == "residue_rational" {
        if ordinal == 0 {
            return Ok(KalkValue::from(0));
        }
        let numerator = (0..ordinal)
            .map(|i| p.get(i).copied().unwrap_or(0.))
            .collect::<Vec<_>>();
        let term = quotient(&numerator, &q[ordinal..])?[ordinal - 1];
        if !term.is_finite() {
            return Err(err("Residue overflowed"));
        }
        return Ok(KalkValue::from(term));
    }
    let Some(n) = order(&p) else {
        return Ok(KalkValue::from(0));
    };
    if n > ordinal {
        return Ok(KalkValue::from(0));
    }
    let lead = p[n] / q[ordinal];
    if n == ordinal {
        if !lead.is_finite() {
            return Err(err("Finite rational limit exceeds binary64"));
        }
        return Ok(KalkValue::from(lead));
    }
    let odd = (ordinal - n) % 2 == 1;
    if odd && side == 0. {
        return Err(err(
            "Two-sided limit does not exist: the one-sided limits have opposite signs",
        ));
    }
    Ok(KalkValue::from(
        (if odd && side < 0. { -lead } else { lead }).signum() * f64::INFINITY,
    ))
}
fn interp(a: &[KalkValue]) -> Result<KalkValue, KalkError> {
    let [x, y, at] = a else {
        return Err(count("interp", 3, a.len()));
    };
    let x = numbers(x)?;
    let mut c = numbers(y)?;
    let at = binary_real(at)?;
    if x.len() != c.len() || x.len() > 64 || x.windows(2).any(|w| w[0] >= w[1]) {
        return Err(err("Interpolation requires equal vectors of at most 64 entries and strictly increasing nodes"));
    }
    for k in 1..x.len() {
        for j in (k..x.len()).rev() {
            c[j] = (c[j] - c[j - 1]) / (x[j] - x[j - k]);
        }
    }
    let mut value = c[c.len() - 1];
    for j in (0..c.len() - 1).rev() {
        value = c[j] + (at - x[j]) * value;
    }
    if !value.is_finite() {
        return Err(err("Interpolation overflowed"));
    }
    Ok(KalkValue::from(value))
}
fn fit(a: &[KalkValue]) -> Result<KalkValue, KalkError> {
    let [x, y, order] = a else {
        return Err(count("polyfit", 3, a.len()));
    };
    let x = numbers(x)?;
    let y = numbers(y)?;
    let n = uint(order, 0, 12)? + 1;
    if x.len() != y.len() || x.len() < n || x.len() > 4096 {
        return Err(err("Polynomial least squares requires equal data vectors, enough rows and at most 4096 samples"));
    }
    let scale = x.iter().map(|x| x.abs()).fold(1., f64::max);
    let mut cols = (0..n)
        .map(|j| {
            x.iter()
                .map(|&x| (x / scale).powi(j as i32))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut r = vec![vec![0.; n]; n];
    let mut c = vec![0.; n];
    for i in 0..n {
        for _ in 0..2 {
            for j in 0..i {
                let p = cols[i]
                    .iter()
                    .zip(&cols[j])
                    .map(|(a, b)| a * b)
                    .sum::<f64>();
                r[j][i] += p;
                for k in 0..x.len() {
                    cols[i][k] -= p * cols[j][k];
                }
            }
        }
        let norm = cols[i].iter().map(|c| c * c).sum::<f64>().sqrt();
        if norm < 1e-12 * (x.len() as f64).sqrt() {
            return Err(err(
                "Polynomial fit is rank deficient or poorly conditioned",
            ));
        }
        r[i][i] = norm;
        for v in &mut cols[i] {
            *v /= norm;
        }
        c[i] = cols[i].iter().zip(&y).map(|(a, b)| a * b).sum();
    }
    for i in (0..n).rev() {
        for j in i + 1..n {
            c[i] -= r[i][j] * c[j];
        }
        c[i] /= r[i][i];
    }
    for (i, c) in c.iter_mut().enumerate() {
        for _ in 0..i {
            *c /= scale;
        }
    }
    result(c)
}
pub(super) fn call(name: &str, a: &[KalkValue]) -> Result<KalkValue, KalkError> {
    match name {
        "interp" => interp(a),
        "polyfit" => fit(a),
        "limit_rational" | "residue_rational" => rational(name, a),
        "asymptotic_coeffs" => {
            let [kind, n] = a else {
                return Err(count(name, 2, a.len()));
            };
            let kind = uint(kind, 1, 2)?;
            let n = uint(n, 1, 10)?;
            let p = if kind == 1 {
                let mut out = vec![1.];
                for k in 1..n {
                    out.push(-out[k - 1] * (2 * k - 1) as f64 / 2.);
                }
                out
            } else {
                vec![
                    1. / 12.,
                    -1. / 360.,
                    1. / 1260.,
                    -1. / 1680.,
                    1. / 1188.,
                    -691. / 360360.,
                    1. / 156.,
                    -3617. / 122400.,
                    43867. / 244188.,
                    -174611. / 125400.,
                ][..n]
                    .to_vec()
            };
            result(p)
        }
        _ => Err(KalkError::UndefinedFn(name.into())),
    }
}
