use super::*;

fn num(e: N) -> Result<Q, KalkError> {
    if let N::Num(y) = e {
        if y.numer().bits().max(y.denom().bits()) > 64 {
            return Err(budget());
        }
        Ok(y)
    } else {
        Err(problem(
            "The center or limit point must be an exact rational number",
        ))
    }
}
fn fraction(a: i64, b: i64) -> N {
    N::Num(q(a) / q(b))
}
fn ones(k: usize, c: N) -> Vec<N> {
    let mut a = vec![n(0); k];
    a[0] = c;
    a
}
fn add_series(a: Vec<N>, b: Vec<N>) -> Vec<N> {
    a.into_iter().zip(b).map(|(x, y)| add(x, y)).collect()
}
fn mul_series(a: &[N], b: &[N], len: usize) -> Vec<N> {
    (0..len)
        .map(|k| {
            (0..=k).fold(n(0), |s, j| {
                let left = a.get(j).cloned().unwrap_or_else(|| n(0));
                let right = b.get(k - j).cloned().unwrap_or_else(|| n(0));
                add(s, dm(left, right))
            })
        })
        .collect()
}
fn div_series(a: &[N], b: &[N], len: usize) -> Result<Vec<N>, KalkError> {
    if is(&b[0], 0) {
        return Err(problem(
            "Series has a zero denominator at the expansion center",
        ));
    }
    let mut out = vec![n(0); len];
    for k in 0..len {
        let correction = (1..=k.min(b.len() - 1))
            .fold(n(0), |s, j| add(s, dm(b[j].clone(), out[k - j].clone())));
        out[k] = div(
            sub(a.get(k).cloned().unwrap_or_else(|| n(0)), correction),
            b[0].clone(),
        )?;
        check(&out[k])?;
    }
    Ok(out)
}
fn exp_series(a: &[N], len: usize, x: &str, assume: Assumption) -> Result<Vec<N>, KalkError> {
    let mut out = ones(len, simplify(call("exp", a[0].clone()), x, assume)?);
    for k in 1..len {
        out[k] = dm(
            fraction(1, k as i64),
            (1..=k).fold(n(0), |s, j| {
                add(s, dm(dm(n(j as i64), a[j].clone()), out[k - j].clone()))
            }),
        );
        check(&out[k])?;
    }
    Ok(out)
}
fn log_series(a: &[N], len: usize, x: &str, assume: Assumption) -> Result<Vec<N>, KalkError> {
    if !positive(&a[0], x, assume) {
        return Err(problem(
            "A real logarithm series requires a positive value at its center",
        ));
    }
    let mut out = ones(len, simplify(call("ln", a[0].clone()), x, assume)?);
    if len > 1 {
        let derivative = (1..len)
            .map(|k| dm(n(k as i64), a[k].clone()))
            .collect::<Vec<_>>();
        let q = div_series(&derivative, a, len - 1)?;
        for k in 1..len {
            out[k] = dm(fraction(1, k as i64), q[k - 1].clone());
        }
    }
    Ok(out)
}
fn sin_cos(
    a: &[N],
    len: usize,
    x: &str,
    assume: Assumption,
    hyperbolic: bool,
) -> Result<(Vec<N>, Vec<N>), KalkError> {
    let (fs, fc) = if hyperbolic {
        ("sinh", "cosh")
    } else {
        ("sin", "cos")
    };
    let mut s = ones(len, simplify(call(fs, a[0].clone()), x, assume)?);
    let mut c = ones(len, simplify(call(fc, a[0].clone()), x, assume)?);
    for k in 1..len {
        let integrate = |y: &[N], sign: i64| {
            dm(
                fraction(sign, k as i64),
                (1..=k).fold(n(0), |sum, j| {
                    add(sum, dm(dm(n(j as i64), a[j].clone()), y[k - j].clone()))
                }),
            )
        };
        s[k] = integrate(&c, 1);
        c[k] = integrate(&s, if hyperbolic { 1 } else { -1 });
        check(&s[k])?;
        check(&c[k])?;
    }
    Ok((s, c))
}
fn pow_series(
    a: &[N],
    b: &[N],
    len: usize,
    x: &str,
    assume: Assumption,
) -> Result<Vec<N>, KalkError> {
    if b.iter().skip(1).all(|c| is(c, 0)) {
        if let N::Num(y) = &b[0] {
            if y.is_integer() {
                if let Some(mut power) = y.to_integer().to_i32().filter(|z| z.unsigned_abs() <= 64)
                {
                    let invert = power < 0;
                    power = power.abs();
                    if power == 0 && is(&a[0], 0) {
                        return Err(problem("Power zero is not regular at this expansion point"));
                    }
                    let mut out = ones(len, n(1));
                    let mut base = a.to_vec();
                    while power > 0 {
                        if power & 1 == 1 {
                            out = mul_series(&out, &base, len);
                            bounded(&out)?;
                        }
                        power >>= 1;
                        if power > 0 {
                            base = mul_series(&base, &base, len);
                            bounded(&base)?;
                        }
                    }
                    return if invert {
                        div_series(&ones(len, n(1)), &out, len)
                    } else {
                        Ok(out)
                    };
                }
            }
        }
    }
    let logarithm = log_series(a, len, x, assume)?;
    exp_series(&mul_series(b, &logarithm, len), len, x, assume)
}
fn bounded(p: &[N]) -> Result<(), KalkError> {
    for term in p {
        check(term)?;
    }
    Ok(())
}
fn jet(
    a: &N,
    x: &str,
    center: &Q,
    len: usize,
    assume: Assumption,
    depth: usize,
    fuel: &mut usize,
) -> Result<Vec<N>, KalkError> {
    if depth > 40 {
        return Err(budget());
    }
    *fuel = fuel.checked_sub(1).ok_or_else(budget)?;
    let mut s = |a: &N| jet(a, x, center, len, assume, depth + 1, fuel);
    let p = match a {
        N::Num(_) => ones(len, a.clone()),
        N::Var(name) if name == x => {
            let mut out = ones(len, N::Num(center.clone()));
            if len > 1 {
                out[1] = n(1);
            }
            out
        }
        N::Var(_) => ones(len, a.clone()),
        N::Sum(l, r) => add_series(s(l)?, s(r)?),
        N::Product(l, r) => mul_series(&s(l)?, &s(r)?, len),
        N::Quotient(l, r) => div_series(&s(l)?, &s(r)?, len)?,
        N::Power(l, r) => pow_series(&s(l)?, &s(r)?, len, x, assume)?,
        N::Call(f, l) => {
            let p = s(l)?;
            match f.as_str() {
                "exp" => exp_series(&p, len, x, assume)?,
                "ln" => log_series(&p, len, x, assume)?,
                "sin" | "cos" | "tan" | "sinh" | "cosh" | "tanh" => {
                    let (u, v) = sin_cos(&p, len, x, assume, f.ends_with('h'))?;
                    match f.as_str() {
                        "sin" | "sinh" => u,
                        "cos" | "cosh" => v,
                        _ => div_series(&u, &v, len)?,
                    }
                }
                "sqrt" => pow_series(&p, &ones(len, fraction(1, 2)), len, x, assume)?,
                "abs" => {
                    if positive(&p[0], x, assume) {
                        p
                    } else if matches!(&p[0],N::Num(v) if v.is_negative()) {
                        p.into_iter().map(neg).collect()
                    } else {
                        return Err(problem(
                            "An absolute-value series requires a nonzero value at its center",
                        ));
                    }
                }
                _ => return Err(unsupported()),
            }
        }
    };
    bounded(&p)?;
    Ok(p)
}
fn rational_shape(a: &N, x: &str) -> bool {
    match a {
        N::Num(_) => true,
        N::Var(name) => name == x,
        N::Sum(l, r) | N::Product(l, r) | N::Quotient(l, r) => {
            rational_shape(l, x) && rational_shape(r, x)
        }
        N::Power(l, r) => {
            rational_shape(l, x)
                && matches!(r.as_ref(),N::Num(y)if y.is_integer()&&y.to_integer().to_i32().is_some_and(|e|e!=0&&e.unsigned_abs()<=32))
        }
        N::Call(_, _) => false,
    }
}
fn rational_parts(
    a: &N,
    x: &str,
) -> Result<Option<(BTreeMap<usize, Q>, BTreeMap<usize, Q>)>, KalkError> {
    if !rational_shape(a, x) {
        return Ok(None);
    }
    let (a, b) = field(a, &mut SIZE.clone())?;
    if b.is_empty() {
        return Err(problem("Zero denominator in symbolic expression"));
    }
    Ok(Some((coeffs(a, x)?, coeffs(b, x)?)))
}
fn dense(p: &BTreeMap<usize, Q>) -> Vec<N> {
    (0..=p.keys().next_back().copied().unwrap_or(0))
        .map(|k| N::Num(p.get(&k).cloned().unwrap_or_else(Q::zero)))
        .collect()
}
fn shifted(p: &BTreeMap<usize, Q>, center: &Q) -> Vec<N> {
    let d = p.keys().next_back().copied().unwrap_or(0);
    let mut c = vec![Q::zero(); d + 1];
    for v in dense(p).into_iter().rev() {
        for j in (1..=d).rev() {
            c[j] = c[j].clone() * center + c[j - 1].clone();
        }
        c[0] = c[0].clone() * center
            + match v {
                N::Num(v) => v,
                _ => unreachable!(),
            };
    }
    c.into_iter().map(N::Num).collect()
}
fn first(a: &[N]) -> Option<(usize, &N)> {
    a.iter().enumerate().find(|(_, y)| !is(y, 0))
}
fn sign(a: &N, x: &str, assume: Assumption) -> Option<bool> {
    if let N::Num(y) = a {
        // true means positive; zero has no usable sign.
        if y.is_positive() {
            Some(true)
        } else if y.is_negative() {
            Some(false)
        } else {
            None
        }
    } else if positive(a, x, assume) {
        Some(true)
    } else {
        None
    }
}
fn at_infinity(input: &str) -> Option<bool> {
    match input.trim() {
        "inf" | "+inf" | "∞" | "+∞" => Some(true),
        "-inf" | "-∞" => Some(false),
        _ => None,
    }
}
fn direction(parameter: &str) -> (&str, i32) {
    let p = parameter.trim();
    if let Some(q) = p.strip_suffix('+') {
        (q.trim_end(), 1)
    } else if let Some(q) = p.strip_suffix('-') {
        (q.trim_end(), -1)
    } else {
        (p, 0)
    }
}
fn require_approach(center: &Q, side: i32, assume: Assumption) -> Result<(), KalkError> {
    if matches!(assume, Assumption::Positive | Assumption::Nonnegative)
        && (center.is_negative() || center.is_zero() && side != 1)
    {
        return Err(problem("This approach does not stay within the stated assumption; at 0 request the right-hand limit"));
    }
    Ok(())
}
fn limit_ratio(
    a: &[N],
    b: &[N],
    side: i32,
    x: &str,
    assume: Assumption,
    numerator_known_zero: bool,
) -> Result<String, KalkError> {
    let Some((j, denom)) = first(b) else {
        return Err(problem(
            "Could not establish a nonzero leading denominator coefficient",
        ));
    };
    if !nonzero(denom, x, assume) {
        return Err(problem(
            "Could not establish that the leading denominator coefficient is nonzero",
        ));
    }
    let Some((i, lead)) = first(a) else {
        return if numerator_known_zero || a.len() > j {
            Ok("0".into())
        } else {
            Err(problem(
                "The leading numerator coefficient is beyond the supported series order",
            ))
        };
    };
    if i > j {
        return Ok("0".into());
    }
    if i == j {
        // Non-rational atoms cannot be assumed nonzero merely because they
        // were not reduced to zero by the supported simplifications.
        if !nonzero(denom, x, assume) {
            return Err(problem(
                "Could not establish that the leading denominator coefficient is nonzero",
            ));
        }
        return Ok(render(&simplify(
            div(lead.clone(), denom.clone())?,
            x,
            assume,
        )?));
    }
    let odd = (j - i) % 2 == 1;
    if odd && side == 0 {
        return Ok("does not exist (opposite one-sided infinities)".into());
    }
    let mut positive = sign(lead, x, assume)
        .zip(sign(denom, x, assume))
        .map(|(a, b)| a == b)
        .ok_or_else(|| problem("Could not determine the sign of the leading coefficient"))?;
    if odd && side < 0 {
        positive = !positive;
    }
    Ok(if positive {
        "∞".into()
    } else {
        "-∞".into()
    })
}
// Replace the large variable by 1/u in a punctured neighborhood of u=0.
// The only inverse cancellation here is the explicit coordinate 1/(1/u).
fn reciprocal_coordinate(a: &N, x: &str) -> Result<N, KalkError> {
    let c = |a: &N| reciprocal_coordinate(a, x);
    Ok(match a {
        N::Var(name) if name == x => div(n(1), a.clone())?,
        N::Var(_) | N::Num(_) => a.clone(),
        N::Sum(l, r) => add(c(l)?, c(r)?),
        N::Product(l, r) => mul(c(l)?, c(r)?),
        N::Quotient(l, r) => {
            if matches!(r.as_ref(),N::Var(name) if name==x) {
                mul(c(l)?, N::Var(x.into()))
            } else {
                div(c(l)?, c(r)?)?
            }
        }
        N::Power(l, r) => {
            if matches!(l.as_ref(),N::Var(name) if name==x)
                && matches!(r.as_ref(),N::Num(e) if e.is_integer())
            {
                power((**l).clone(), neg((**r).clone()))?
            } else {
                power(c(l)?, c(r)?)?
            }
        }
        N::Call(f, l) => call(f, c(l)?),
    })
}
fn exp_trend(a: &N, x: &str, plus: bool) -> Result<Option<bool>, KalkError> {
    if let N::Call(f, u) = a {
        if f == "exp" {
            return Ok(affine(u, x)?.map(|slope| slope.is_positive() == plus));
        }
    }
    Ok(None)
}
fn bounded_at_infinity(a: &N) -> bool {
    match a {
        N::Num(_) => true,
        N::Call(f, u) if matches!(f.as_str(), "sin" | "cos" | "tanh" | "atan") => real_total(u),
        N::Sum(l, r) | N::Product(l, r) => bounded_at_infinity(l) && bounded_at_infinity(r),
        _ => false,
    }
}
pub(super) fn limit(
    a: &N,
    x: &str,
    parameter: &str,
    assume: Assumption,
) -> Result<String, KalkError> {
    if let Some(plus) = at_infinity(parameter) {
        if !plus && matches!(assume, Assumption::Positive | Assumption::Nonnegative) {
            return Err(problem(
                "Negative infinity contradicts the stated variable assumption",
            ));
        }
        let Some((p, d)) = rational_parts(a, x)? else {
            if let Some(grows) = exp_trend(a, x, plus)? {
                return Ok(if grows { "∞".into() } else { "0".into() });
            }
            if let N::Quotient(l, r) = a {
                if bounded_at_infinity(l)
                    && polynomial(r, x)?
                        .is_some_and(|p| p.keys().next_back().is_some_and(|&k| k > 0))
                {
                    return Ok("0".into());
                }
            }
            let reciprocal = reciprocal_coordinate(a, x)?;
            check(&reciprocal)?;
            return Ok(render(
                &jet(
                    &reciprocal,
                    x,
                    &q(0),
                    1,
                    Assumption::Real,
                    0,
                    &mut SIZE.clone(),
                )?[0],
            ));
        };
        let Some((&pd, pv)) = p.iter().next_back() else {
            return Ok("0".into());
        };
        let (&dd, dv) = d.iter().next_back().unwrap();
        if pd < dd {
            return Ok("0".into());
        }
        if pd == dd {
            return Ok(render(&N::Num(pv / dv)));
        }
        let positive = (pv.is_positive() == dv.is_positive()) ^ (!plus && (pd - dd) % 2 == 1);
        return Ok(if positive {
            "∞".into()
        } else {
            "-∞".into()
        });
    }
    let (point, side) = direction(parameter);
    let c = num(expression(point, x)?)?;
    require_approach(&c, side, assume)?;
    if let Some((p, d)) = rational_parts(a, x)? {
        return limit_ratio(
            &shifted(&p, &c),
            &shifted(&d, &c),
            side,
            x,
            assume,
            p.is_empty(),
        );
    }
    if let N::Quotient(p, d) = a {
        let p = jet(p, x, &c, 17, assume, 0, &mut SIZE.clone())?;
        let d = jet(d, x, &c, 17, assume, 0, &mut SIZE.clone())?;
        return limit_ratio(&p, &d, side, x, assume, false);
    }
    if let N::Call(f, arg) = a {
        if f == "ln" {
            if let Some(p) = polynomial(arg, x)? {
                let p = shifted(&p, &c);
                if is(&p[0], 0) {
                    let (i, coefficient) = first(&p)
                        .ok_or_else(|| problem("Real ln is undefined on this interval"))?;
                    let coefficient = sign(coefficient, x, assume).ok_or_else(unsupported)?;
                    if (side == 0 && i % 2 == 1) || !(coefficient ^ (side < 0 && i % 2 == 1)) {
                        return Err(problem(
                            "The approach is not entirely in the real logarithm domain",
                        ));
                    }
                    return Ok("-∞".into());
                }
            }
        }
        if f == "sqrt" {
            if let Some(p) = polynomial(arg, x)? {
                let p = shifted(&p, &c);
                if is(&p[0], 0) {
                    if let Some((order, leading)) = first(&p) {
                        let positive = sign(leading, x, assume).ok_or_else(unsupported)?;
                        if (side == 0 && order % 2 == 1)
                            || !(positive ^ (side < 0 && order % 2 == 1))
                        {
                            return Err(problem(
                                "The approach is not entirely in the real square-root domain",
                            ));
                        }
                    }
                    return Ok("0".into());
                }
            }
        }
        if f == "abs" {
            let inner = limit(arg, x, parameter, assume)?;
            return match inner.as_str() {
                "∞" | "-∞" => Ok("∞".into()),
                "0" => Ok("0".into()),
                result if !result.starts_with("does not exist") => Ok(format!("abs({})", result)),
                _ => Err(unsupported()),
            };
        }
    }
    Ok(render(&jet(a, x, &c, 1, assume, 0, &mut SIZE.clone())?[0]))
}
fn poly_display(
    terms: impl IntoIterator<Item = (i64, N)>,
    variable: &N,
) -> Result<String, KalkError> {
    let out = terms.into_iter().try_fold(n(0), |acc, (k, c)| {
        if is(&c, 0) {
            return Ok(acc);
        }
        let term = if k == 0 {
            c
        } else {
            dm(c, power(variable.clone(), n(k))?)
        };
        Ok(add(acc, term))
    })?;
    check(&out)?;
    Ok(render(&out))
}
pub(super) fn taylor(
    a: &N,
    x: &str,
    parameter: &str,
    order: u8,
    assume: Assumption,
) -> Result<String, KalkError> {
    if order > 16 {
        return Err(problem("Symbolic Taylor order must be 0 through 16"));
    }
    let c = num(expression(parameter, x)?)?;
    if matches!(assume, Assumption::Positive | Assumption::Nonnegative) && c.is_negative() {
        return Err(problem("Series center contradicts the stated assumption"));
    }
    let p = if let Some(polynomial) = polynomial(a, x)? {
        shifted(&polynomial, &c)
            .into_iter()
            .take(order as usize + 1)
            .collect()
    } else {
        jet(a, x, &c, order as usize + 1, assume, 0, &mut SIZE.clone())?
    };
    let v = sub(N::Var(x.into()), N::Num(c));
    let out = poly_display(p.into_iter().enumerate().map(|(k, y)| (k as i64, y)), &v)?;
    Ok(format!(
        "{} + O(({})^{})",
        out,
        render(&v),
        u32::from(order) + 1
    ))
}
pub(super) fn asymptotic(
    a: &N,
    x: &str,
    parameter: &str,
    order: u8,
    assume: Assumption,
) -> Result<String, KalkError> {
    if order > 12 {
        return Err(problem("Asymptotic order must be 0 through 12"));
    }
    let plus = at_infinity(parameter)
        .ok_or_else(|| problem("Asymptotic expansion requires inf or -inf"))?;
    if !plus && matches!(assume, Assumption::Positive | Assumption::Nonnegative) {
        return Err(problem(
            "Negative infinity contradicts the stated variable assumption",
        ));
    }
    let dir = if plus { "" } else { "-" };
    let v = N::Var(x.into());
    let Some((p, d)) = rational_parts(a, x)? else {
        if let Some(grows) = exp_trend(a, x, plus)? {
            if grows {
                return Err(problem(
                    "This exponential is not asymptotic to an algebraic series",
                ));
            }
            return Ok(format!(
                "0 + O({}^{}) as {} → {}∞",
                x,
                -i64::from(order) - 1,
                x,
                dir
            ));
        }
        let reciprocal = reciprocal_coordinate(a, x)?;
        check(&reciprocal)?;
        let out = jet(
            &reciprocal,
            x,
            &q(0),
            order as usize + 1,
            Assumption::Real,
            0,
            &mut SIZE.clone(),
        )?;
        let displayed = poly_display(
            out.into_iter().enumerate().map(|(k, y)| (-(k as i64), y)),
            &v,
        )?;
        return Ok(format!(
            "{} + O({}^{}) as {} → {}∞",
            displayed,
            x,
            -i64::from(order) - 1,
            x,
            dir
        ));
    };
    if p.is_empty() {
        return Ok("0".into());
    }
    let lead = *p.keys().next_back().unwrap() as i64 - *d.keys().next_back().unwrap() as i64;
    let a = dense(&p).into_iter().rev().collect::<Vec<_>>();
    let b = dense(&d).into_iter().rev().collect::<Vec<_>>();
    let out = div_series(&a, &b, order as usize + 1)?;
    let displayed = poly_display(
        out.into_iter()
            .enumerate()
            .map(|(k, y)| (lead - k as i64, y)),
        &v,
    )?;
    Ok(format!(
        "{} + O({}^{}) as {} → {}∞",
        displayed,
        x,
        lead - i64::from(order) - 1,
        x,
        dir
    ))
}
