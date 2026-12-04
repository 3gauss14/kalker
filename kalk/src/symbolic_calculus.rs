//! Isolated, bounded symbolic calculus; never evaluates user-defined functions.
use crate::{
    ast::{Expr, Stmt},
    errors::KalkError,
    lexer::{Lexer, TokenKind},
    parser::{self, Context},
};
use num_rational::BigRational as Q;
use num_traits::{Signed, ToPrimitive, Zero};
use std::collections::BTreeMap;

#[path = "symbolic_calculus_series.rs"]
mod series;
const SIZE: usize = 4096;
const TERMS: usize = 192;

#[derive(Clone, Debug, PartialEq, Eq)]
enum N {
    Num(Q),
    Var(String),
    Sum(Box<N>, Box<N>),
    Product(Box<N>, Box<N>),
    Quotient(Box<N>, Box<N>),
    Power(Box<N>, Box<N>),
    Call(String, Box<N>),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Assumption {
    Real,
    Positive,
    Nonnegative,
    Nonzero,
}
fn problem(s: &str) -> KalkError {
    KalkError::EvaluationError(s.into())
}
fn unsupported() -> KalkError {
    problem("Outside the supported symbolic subset")
}
fn budget() -> KalkError {
    problem("Symbolic computation exceeded its expression or coefficient budget")
}
fn q(n: i64) -> Q {
    Q::from_integer(n.into())
}
fn n(n: i64) -> N {
    N::Num(q(n))
}
fn boxed(a: N, b: N, f: impl FnOnce(Box<N>, Box<N>) -> N) -> N {
    f(Box::new(a), Box::new(b))
}
fn is(n: &N, arg: i64) -> bool {
    matches!(n,N::Num(value)if value==&q(arg))
}
fn call(name: &str, a: N) -> N {
    N::Call(name.into(), Box::new(a))
}
fn neg(a: N) -> N {
    match a {
        N::Num(v) => N::Num(-v),
        N::Product(l, r) if is(&l, -1) => *r,
        other => boxed(n(-1), other, N::Product),
    }
}
fn add(a: N, b: N) -> N {
    match (&a, &b) {
        (N::Num(x), N::Num(y)) => N::Num(x + y),
        (_, x) if is(x, 0) => a,
        (x, _) if is(x, 0) => b,
        _ => boxed(a, b, N::Sum),
    }
}
fn sub(a: N, b: N) -> N {
    add(a, neg(b))
}
fn mul(a: N, b: N) -> N {
    match (&a, &b) {
        (N::Num(x), N::Num(y)) => N::Num(x * y),
        (_, x) if is(x, 1) => a,
        (x, _) if is(x, 1) => b,
        _ => boxed(a, b, N::Product),
    }
}
// Omit structurally absent derivative terms, not factors in the input.
fn dm(a: N, b: N) -> N {
    if is(&a, 0) || is(&b, 0) {
        n(0)
    } else {
        mul(a, b)
    }
}
fn div(a: N, b: N) -> Result<N, KalkError> {
    match (&a, &b) {
        (_, N::Num(y)) if y.is_zero() => Err(problem("Zero denominator in symbolic expression")),
        (N::Num(x), N::Num(y)) => Ok(N::Num(x / y)),
        (_, x) if is(x, 1) => Ok(a),
        _ => Ok(boxed(a, b, N::Quotient)),
    }
}
fn power(a: N, b: N) -> Result<N, KalkError> {
    if is(&b, 1) {
        return Ok(a);
    }
    if let (N::Num(x), N::Num(y)) = (&a, &b) {
        if y.is_integer() {
            if let Some(e) = y.to_integer().to_i32().filter(|z| z.unsigned_abs() <= 64) {
                if x.is_zero() && e <= 0 {
                    return Err(problem("Zero to a nonpositive integer power"));
                }
                if x.numer().bits().max(x.denom().bits()) * u64::from(e.unsigned_abs()) > 8192 {
                    return Err(budget());
                }
                return Ok(N::Num(x.pow(e)));
            }
        }
    }
    Ok(boxed(a, b, N::Power))
}
fn depends(a: &N, x: &str) -> bool {
    match a {
        N::Num(_) => false,
        N::Var(name) => name == x,
        N::Sum(l, r) | N::Product(l, r) | N::Quotient(l, r) | N::Power(l, r) => {
            depends(l, x) || depends(r, x)
        }
        N::Call(_, l) => depends(l, x),
    }
}
fn check(n: &N) -> Result<(), KalkError> {
    fn walk(n: &N, fuel: &mut usize, depth: usize) -> Result<(), KalkError> {
        if depth > 96 {
            return Err(budget());
        }
        *fuel = fuel.checked_sub(1).ok_or_else(budget)?;
        match n {
            N::Num(x) if x.numer().bits().max(x.denom().bits()) > 8192 => Err(budget()),
            N::Num(_) | N::Var(_) => Ok(()),
            N::Call(_, x) => walk(x, fuel, depth + 1),
            N::Sum(a, b) | N::Product(a, b) | N::Quotient(a, b) | N::Power(a, b) => {
                walk(a, fuel, depth + 1)?;
                walk(b, fuel, depth + 1)
            }
        }
    }
    walk(n, &mut SIZE.clone(), 0)
}
fn render(n: &N) -> String {
    match n {
        N::Num(x) if x.is_integer() => x.to_integer().to_string(),
        N::Num(x) => format!("({}/{})", x.numer(), x.denom()),
        N::Var(x) => x.clone(),
        N::Sum(a, b) => format!("({} + {})", render(a), render(b)),
        N::Product(a, b) if is(a, -1) => format!("-({})", render(b)),
        N::Product(a, b) => format!("({}*{})", render(a), render(b)),
        N::Quotient(a, b) => format!("({}/{})", render(a), render(b)),
        N::Power(a, b) => format!("(({})^({}))", render(a), render(b)),
        N::Call(name, x) => format!("{}({})", name, render(x)),
    }
}
fn variable(name: &str) -> bool {
    let t = Lexer::new(name).lex();
    matches!(t.as_slice(),[token,eof] if token.kind==TokenKind::Identifier && token.value==name && eof.kind==TokenKind::Eof)
        && name.len() <= 64
        && !crate::prelude::is_constant(name)
        && !crate::prelude::is_prelude_func(name)
        && !matches!(name, "i" | "ans")
}
fn allowed_call(name: &str) -> bool {
    matches!(
        name,
        "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "sinh"
            | "cosh"
            | "tanh"
            | "ln"
            | "exp"
            | "sqrt"
            | "abs"
    )
}
fn expression(source: &str, var: &str) -> Result<N, KalkError> {
    if source.len() > 4096 {
        return Err(budget());
    }
    let tokens = Lexer::new(source).lex();
    if tokens.len() > 160 {
        return Err(budget());
    }
    let mut depth = 0usize;
    for t in &tokens {
        match t.kind {
            TokenKind::OpenParenthesis => {
                depth += 1;
                if depth > 32 {
                    return Err(budget());
                }
            }
            TokenKind::ClosedParenthesis => {
                depth = depth.saturating_sub(1);
            }
            TokenKind::Identifier
                if t.value == var
                    || matches!(t.value.as_str(), "pi" | "π" | "e")
                    || allowed_call(&t.value) =>
            {
                ()
            }
            TokenKind::Literal
            | TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Star
            | TokenKind::Slash
            | TokenKind::Power
            | TokenKind::Eof => (),
            _ => return Err(unsupported()),
        }
    }
    let mut ctx = Context::new();
    if ctx.has_variable(var) {
        return Err(problem(
            "The symbolic variable conflicts with a built-in name",
        ));
    }
    parser::parse(&mut ctx, &format!("{}=0", var))?;
    let parsed = parser::parse(&mut ctx, source)?;
    let [Stmt::Expr(expr)] = parsed.as_slice() else {
        return Err(unsupported());
    };
    let answer = from_expr(expr, var, 0)?;
    check(&answer)?;
    validate_real(&answer)?;
    Ok(answer)
}
fn from_expr(e: &Expr, var: &str, depth: usize) -> Result<N, KalkError> {
    if depth > 48 {
        return Err(budget());
    }
    let rec = |e: &Expr| from_expr(e, var, depth + 1);
    Ok(match e {
        Expr::Literal(x) => {
            if !x.is_finite() || x.clone().abs() > 1e12 {
                return Err(problem("Write a bounded exact integer or rational literal"));
            }
            let mut scaled = x.clone();
            let mut value = None;
            for k in 0..=20 {
                if scaled.clone().fract() == 0.0 && scaled.clone().abs() <= 9_007_199_254_740_992.0
                {
                    value = Some(Q::new(
                        (crate::primitive!(scaled.clone()) as i64).into(),
                        (1i64 << k).into(),
                    ));
                    break;
                }
                scaled *= 2.0;
            }
            N::Num(value.ok_or_else(|| {
                problem("Use an explicit fraction for this non-dyadic decimal literal")
            })?)
        }
        Expr::Var(id)
            if id.full_name == var || matches!(id.full_name.as_str(), "pi" | "π" | "e") =>
        {
            N::Var(id.full_name.clone())
        }
        Expr::Group(e) => rec(e)?,
        Expr::Unary(TokenKind::Minus, e) => neg(rec(e)?),
        Expr::Binary(a, op, b) => {
            let a = rec(a)?;
            let b = rec(b)?;
            match op {
                TokenKind::Plus => add(a, b),
                TokenKind::Minus => sub(a, b),
                TokenKind::Star => mul(a, b),
                TokenKind::Slash => div(a, b)?,
                TokenKind::Power => power(a, b)?,
                _ => return Err(unsupported()),
            }
        }
        Expr::FnCall(id, args) if allowed_call(&id.full_name) && args.len() == 1 => {
            call(&id.full_name, rec(&args[0])?)
        }
        _ => return Err(unsupported()),
    })
}
// A branch rewrite is only safe if the expression underneath is known
// real; a real symbol does not make e.g. ln(-x) necessarily real.
fn real_total(a: &N) -> bool {
    match a {
        N::Num(_) | N::Var(_) => true,
        N::Sum(l, r) | N::Product(l, r) => real_total(l) && real_total(r),
        N::Power(l, r) => {
            real_total(l) && matches!(r.as_ref(), N::Num(e) if e.is_integer() && e.is_positive())
        }
        N::Call(f, u)
            if matches!(
                f.as_str(),
                "exp" | "abs" | "sin" | "cos" | "sinh" | "cosh" | "atan" | "tanh"
            ) =>
        {
            real_total(u)
        }
        _ => false,
    }
}
fn validate_real(a: &N) -> Result<(), KalkError> {
    match a {
        N::Call(f, u) => {
            if let N::Num(v) = u.as_ref() {
                let invalid = match f.as_str() {
                    "ln" => !v.is_positive(),
                    "sqrt" => v.is_negative(),
                    "asin" | "acos" => v.abs() > q(1),
                    _ => false,
                };
                if invalid {
                    return Err(problem(
                        "This expression is outside the real function domain",
                    ));
                }
            }
            validate_real(u)
        }
        N::Sum(l, r) | N::Product(l, r) | N::Quotient(l, r) | N::Power(l, r) => {
            validate_real(l)?;
            validate_real(r)
        }
        _ => Ok(()),
    }
}
fn positive(a: &N, x: &str, assume: Assumption) -> bool {
    match a {
        N::Num(y) => y.is_positive(),
        N::Var(v) => {
            matches!(v.as_str(), "pi" | "π" | "e") || v == x && assume == Assumption::Positive
        }
        N::Call(f, u) if f == "exp" => real_total(u),
        N::Product(l, r) | N::Quotient(l, r) => positive(l, x, assume) && positive(r, x, assume),
        _ => false,
    }
}
fn nonzero(a: &N, x: &str, assume: Assumption) -> bool {
    positive(a, x, assume)
        || matches!(a,N::Num(v) if !v.is_zero())
        || matches!(a,N::Var(v) if v==x && assume==Assumption::Nonzero)
}
fn simplify(a: N, x: &str, assume: Assumption) -> Result<N, KalkError> {
    let s = |a: N| simplify(a, x, assume);
    Ok(match a {
        N::Num(_) | N::Var(_) => a,
        N::Sum(l, r) => add(s(*l)?, s(*r)?),
        N::Product(l, r) => mul(s(*l)?, s(*r)?),
        N::Quotient(l, r) => {
            let l = s(*l)?;
            let r = s(*r)?;
            if l == r && nonzero(&l, x, assume) {
                n(1)
            } else {
                div(l, r)?
            }
        }
        N::Power(l, r) => power(s(*l)?, s(*r)?)?,
        N::Call(f, arg) => {
            let arg = s(*arg)?;
            match (f.as_str(), &arg) {
                ("ln", N::Call(g, u)) if g == "exp" && real_total(u) => (**u).clone(),
                ("exp", N::Call(g, u)) if g == "ln" && positive(u, x, assume) => (**u).clone(),
                ("abs", _)
                    if positive(&arg, x, assume)
                        || matches!(&arg,N::Var(v)if v==x&&assume==Assumption::Nonnegative) =>
                {
                    arg
                }
                ("sqrt", N::Power(base, e)) if is(e, 2) && real_total(base) => {
                    s(call("abs", (**base).clone()))?
                }
                ("abs", N::Num(v)) => N::Num(v.abs()),
                ("sin" | "tan" | "sinh" | "tanh" | "asin" | "atan" | "sqrt", _) if is(&arg, 0) => {
                    n(0)
                }
                ("cos" | "cosh" | "exp", _) if is(&arg, 0) => n(1),
                ("ln", _) if is(&arg, 1) => n(0),
                _ => call(&f, arg),
            }
        }
    })
}
fn substitute(a: &N, x: &str, value: &N) -> Result<N, KalkError> {
    let s = |a: &N| substitute(a, x, value);
    Ok(match a {
        N::Var(name) if name == x => value.clone(),
        N::Num(_) | N::Var(_) => a.clone(),
        N::Sum(l, r) => add(s(l)?, s(r)?),
        N::Product(l, r) => mul(s(l)?, s(r)?),
        N::Quotient(l, r) => div(s(l)?, s(r)?)?,
        N::Power(l, r) => power(s(l)?, s(r)?)?,
        N::Call(f, a) => call(f, s(a)?),
    })
}
fn derivative(a: &N, x: &str, assume: Assumption, fuel: &mut usize) -> Result<N, KalkError> {
    *fuel = fuel.checked_sub(1).ok_or_else(budget)?;
    if !depends(a, x) {
        return Ok(n(0));
    }
    let mut d = |a: &N| derivative(a, x, assume, fuel);
    Ok(match a {
        N::Var(_) => n(1),
        N::Sum(l, r) => add(d(l)?, d(r)?),
        N::Product(l, r) => add(dm(d(l)?, (**r).clone()), dm((**l).clone(), d(r)?)),
        N::Quotient(l, r) => {
            if !depends(r, x) {
                div(d(l)?, (**r).clone())?
            } else {
                div(
                    sub(dm(d(l)?, (**r).clone()), dm((**l).clone(), d(r)?)),
                    power((**r).clone(), n(2))?,
                )?
            }
        }
        N::Power(l, r) => {
            if let N::Num(e) = r.as_ref() {
                if e.is_zero() {
                    n(0)
                } else {
                    dm(
                        dm(N::Num(e.clone()), power((**l).clone(), N::Num(e - q(1)))?),
                        d(l)?,
                    )
                }
            } else {
                if !positive(l, x, assume) {
                    return Err(problem("Variable powers require an explicitly positive base for symbolic differentiation"));
                }
                dm(
                    a.clone(),
                    add(
                        dm(d(r)?, call("ln", (**l).clone())),
                        dm((**r).clone(), div(d(l)?, (**l).clone())?),
                    ),
                )
            }
        }
        N::Call(f, l) => {
            let u = (**l).clone();
            if f == "ln" {
                if let N::Call(g, v) = &u {
                    if g == "abs" {
                        // This derivative is valid on every interval where
                        // the inner expression does not vanish.
                        return div(d(v)?, (**v).clone());
                    }
                }
            }
            let du = d(l)?;
            let outer = match f.as_str() {
                "exp" => call("exp", u),
                "sin" => call("cos", u),
                "cos" => neg(call("sin", u)),
                "sinh" => call("cosh", u),
                "cosh" => call("sinh", u),
                "tan" => div(n(1), power(call("cos", u), n(2))?)?,
                "tanh" => div(n(1), power(call("cosh", u), n(2))?)?,
                "ln" => div(n(1), u)?,
                "sqrt" => div(n(1), mul(n(2), call("sqrt", u)))?,
                "atan" => div(n(1), add(n(1), power(u, n(2))?))?,
                "asin" | "acos" => {
                    let v = div(n(1), call("sqrt", sub(n(1), power(u, n(2))?)))?;
                    if f == "acos" {
                        neg(v)
                    } else {
                        v
                    }
                }
                "abs" if positive(&u, x, assume) => n(1),
                _ => {
                    return Err(problem(
                        "This call needs a stronger differentiability assumption",
                    ))
                }
            };
            dm(outer, du)
        }
        N::Num(_) => n(0),
    })
}

type Mono = Vec<String>;
type P = BTreeMap<Mono, Q>;
fn bump(p: &mut P, key: Mono, coeff: Q) -> Result<(), KalkError> {
    if coeff.is_zero() {
        return Ok(());
    }
    let next = p.remove(&key).unwrap_or_else(Q::zero) + coeff;
    if next.numer().bits().max(next.denom().bits()) > 8192 {
        return Err(budget());
    }
    if !next.is_zero() {
        p.insert(key, next);
    }
    if p.len() > TERMS {
        return Err(budget());
    }
    Ok(())
}
fn pconstant(a: Q) -> P {
    if a.is_zero() {
        P::new()
    } else {
        BTreeMap::from([(vec![], a)])
    }
}
fn patom(a: String) -> P {
    BTreeMap::from([(vec![a], q(1))])
}
fn padd(mut a: P, b: P) -> Result<P, KalkError> {
    for (k, v) in b {
        bump(&mut a, k, v)?;
    }
    Ok(a)
}
fn pmul(a: &P, b: &P) -> Result<P, KalkError> {
    if a.len().saturating_mul(b.len()) > 10_000 {
        return Err(budget());
    }
    let mut out = P::new();
    for (ka, va) in a {
        for (kb, vb) in b {
            if ka.len() + kb.len() > 64 {
                return Err(budget());
            }
            let mut key = ka.clone();
            key.extend_from_slice(kb);
            key.sort();
            bump(&mut out, key, va * vb)?;
        }
    }
    Ok(out)
}
fn ppow(a: &P, e: u32) -> Result<P, KalkError> {
    (0..e).try_fold(pconstant(q(1)), |c, _| pmul(&c, a))
}
fn field(a: &N, fuel: &mut usize) -> Result<(P, P), KalkError> {
    *fuel = fuel.checked_sub(1).ok_or_else(budget)?;
    let one = || pconstant(q(1));
    Ok(match a {
        N::Num(v) => (pconstant(v.clone()), one()),
        N::Var(s) => (patom(s.clone()), one()),
        N::Call(_, _) => (patom(render(a)), one()),
        N::Sum(l, r) => {
            let (a, b) = field(l, fuel)?;
            let (c, d) = field(r, fuel)?;
            (padd(pmul(&a, &d)?, pmul(&c, &b)?)?, pmul(&b, &d)?)
        }
        N::Product(l, r) => {
            let (a, b) = field(l, fuel)?;
            let (c, d) = field(r, fuel)?;
            (pmul(&a, &c)?, pmul(&b, &d)?)
        }
        N::Quotient(l, r) => {
            let (a, b) = field(l, fuel)?;
            let (c, d) = field(r, fuel)?;
            if c.is_empty() {
                return Err(problem("Zero denominator in symbolic expression"));
            }
            (pmul(&a, &d)?, pmul(&b, &c)?)
        }
        N::Power(l, r) => {
            let e = match r.as_ref() {
                N::Num(v) if v.is_integer() => {
                    v.to_integer().to_i32().filter(|e| e.unsigned_abs() <= 32)
                }
                _ => None,
            };
            if let Some(e) = e {
                let (a, b) = field(l, fuel)?;
                if e < 0 {
                    if a.is_empty() {
                        return Err(problem("Zero base for negative power"));
                    }
                    (ppow(&b, e.unsigned_abs())?, ppow(&a, e.unsigned_abs())?)
                } else {
                    (ppow(&a, e as u32)?, ppow(&b, e as u32)?)
                }
            } else {
                (patom(render(a)), one())
            }
        }
    })
}
fn equivalent(a: &N, b: &N) -> Result<bool, KalkError> {
    check(a)?;
    check(b)?;
    let (a, b1) = field(a, &mut SIZE.clone())?;
    let (c, d) = field(b, &mut SIZE.clone())?;
    Ok(pmul(&a, &d)? == pmul(&c, &b1)?)
}
fn polynomial_shape(a: &N, x: &str) -> bool {
    match a {
        N::Num(_) => true,
        N::Var(v) => v == x,
        N::Sum(a, b) | N::Product(a, b) => polynomial_shape(a, x) && polynomial_shape(b, x),
        N::Quotient(a, b) => {
            polynomial_shape(a, x) && matches!(b.as_ref(),N::Num(v)if !v.is_zero())
        }
        N::Power(a, b) => {
            polynomial_shape(a, x)
                && matches!(b.as_ref(),N::Num(v)if v.is_integer()&&v.to_integer().to_u32().is_some_and(|e|(1..=32).contains(&e)))
        }
        _ => false,
    }
}
fn coeffs(p: P, x: &str) -> Result<BTreeMap<usize, Q>, KalkError> {
    let mut coefficients = BTreeMap::new();
    for (k, v) in p {
        if k.iter().any(|s| s != x) {
            return Err(unsupported());
        }
        coefficients.insert(k.len(), v);
    }
    Ok(coefficients)
}
fn polynomial(a: &N, x: &str) -> Result<Option<BTreeMap<usize, Q>>, KalkError> {
    if !polynomial_shape(a, x) {
        return Ok(None);
    }
    let (p, d) = field(a, &mut SIZE.clone())?;
    let Some(denom) = d.get(&vec![]) else {
        return Ok(None);
    };
    if d.len() != 1 || denom.is_zero() {
        return Ok(None);
    }
    Ok(Some(
        coeffs(p, x)?
            .into_iter()
            .map(|(k, y)| (k, y / denom))
            .collect(),
    ))
}
fn monomial(v: Q, x: &str, k: usize) -> Result<N, KalkError> {
    let term = match k {
        0 => n(1),
        1 => N::Var(x.into()),
        _ => power(N::Var(x.into()), n(k as i64))?,
    };
    Ok(mul(N::Num(v), term))
}
fn from_poly(p: BTreeMap<usize, Q>, x: &str) -> Result<N, KalkError> {
    p.into_iter()
        .rev()
        .try_fold(n(0), |acc, (k, v)| Ok(add(acc, monomial(v, x, k)?)))
}
fn affine(a: &N, x: &str) -> Result<Option<Q>, KalkError> {
    Ok(polynomial(a, x)?.and_then(|p| {
        if p.keys().all(|&d| d <= 1) {
            p.get(&1).cloned().filter(|v| !v.is_zero())
        } else {
            None
        }
    }))
}
fn primitive(a: &N, x: &str, depth: usize) -> Result<N, KalkError> {
    if depth > 48 {
        return Err(budget());
    }
    if let Some(p) = polynomial(a, x)? {
        return from_poly(
            p.into_iter()
                .map(|(k, v)| (k + 1, v / q(k as i64 + 1)))
                .collect(),
            x,
        );
    }
    if !depends(a, x) {
        return Ok(mul(a.clone(), N::Var(x.into())));
    }
    let next = |a: &N| primitive(a, x, depth + 1);
    match a {
        N::Sum(l, r) => Ok(add(next(l)?, next(r)?)),
        N::Product(l, r) if !depends(l, x) => Ok(mul((**l).clone(), next(r)?)),
        N::Product(l, r) if !depends(r, x) => Ok(mul(next(l)?, (**r).clone())),
        N::Quotient(l, r) if !depends(r, x) => div(next(l)?, (**r).clone()),
        N::Quotient(l, r) if !depends(l, x) => {
            let slope = affine(r, x)?.ok_or_else(unsupported)?;
            div(
                mul((**l).clone(), call("ln", call("abs", (**r).clone()))),
                N::Num(slope),
            )
        }
        N::Power(l, r) if matches!(r.as_ref(),N::Num(v)if v.is_integer()) => {
            let slope = affine(l, x)?.ok_or_else(unsupported)?;
            let N::Num(e) = r.as_ref() else {
                unreachable!()
            };
            if e == &q(-1) {
                div(call("ln", call("abs", (**l).clone())), N::Num(slope))
            } else {
                let next = e + q(1);
                div(
                    power((**l).clone(), N::Num(next.clone()))?,
                    N::Num(slope * next),
                )
            }
        }
        N::Call(f, arg) => {
            let slope = affine(arg, x)?.ok_or_else(unsupported)?;
            let u = (**arg).clone();
            let p = match f.as_str() {
                "sin" => neg(call("cos", u)),
                "cos" => call("sin", u),
                "sinh" => call("cosh", u),
                "cosh" => call("sinh", u),
                "exp" => call("exp", u),
                "ln" => sub(mul(u.clone(), call("ln", u.clone())), u),
                _ => return Err(unsupported()),
            };
            div(p, N::Num(slope))
        }
        _ => Err(unsupported()),
    }
}

/// Run bounded symbolic calculus in a fresh context. Outputs are symbolic
/// formulas on the common real domain of the input and result, not an
/// assertion that excluded points have been filled in. See the roadmap docs.
pub fn run(
    operation: &str,
    input: &str,
    variable: &str,
    parameter: Option<&str>,
    order: u8,
    assumption: &str,
) -> Result<String, KalkError> {
    if !self::variable(variable) {
        return Err(problem("Choose one unreserved symbolic variable"));
    }
    let assume = match assumption {
        "" | "real" => Assumption::Real,
        "positive" => Assumption::Positive,
        "nonnegative" => Assumption::Nonnegative,
        "nonzero" => Assumption::Nonzero,
        _ => {
            return Err(problem(
                "Assumption must be real, positive, nonnegative or nonzero",
            ))
        }
    };
    let a = expression(input, variable)?;
    let required_parameter = || {
        parameter.ok_or_else(|| {
            problem("This symbolic operation needs a point or replacement expression")
        })
    };
    let ans = match operation {
        "diff" => {
            if !(1..=8).contains(&order) {
                return Err(problem(
                    "Symbolic differentiation order must be 1 through 8",
                ));
            }
            let mut output = a;
            for _ in 0..order {
                output = simplify(
                    derivative(&output, variable, assume, &mut SIZE.clone())?,
                    variable,
                    assume,
                )?;
                check(&output)?;
            }
            output
        }
        "anti" => {
            let p = simplify(primitive(&a, variable, 0)?, variable, assume)?;
            let checked = simplify(
                derivative(&p, variable, assume, &mut SIZE.clone())?,
                variable,
                assume,
            )?;
            if !equivalent(&a, &checked)? {
                return Err(problem(
                    "Antiderivative candidate failed its symbolic derivative check",
                ));
            }
            p
        }
        "subs" => {
            let p = expression(required_parameter()?, variable)?;
            let valid = match assume {
                Assumption::Real => true,
                Assumption::Positive => positive(&p, variable, assume),
                Assumption::Nonnegative => {
                    positive(&p, variable, assume)
                        || matches!(&p,N::Num(v) if !v.is_negative())
                        || matches!(&p,N::Var(name) if name==variable)
                }
                Assumption::Nonzero => nonzero(&p, variable, assume),
            };
            if depends(&a, variable) && !valid {
                return Err(problem(
                    "The replacement is not known to satisfy the stated assumption",
                ));
            }
            check_substitution(&a, &p, variable)?;
            let substituted = substitute(&a, variable, &p)?;
            validate_real(&substituted)?;
            simplify(substituted, variable, assume)?
        }
        "expand" => from_poly(polynomial(&a, variable)?.ok_or_else(unsupported)?, variable)?,
        "simplify" => simplify(a, variable, assume)?,
        "lim" => return series::limit(&a, variable, required_parameter()?, assume),
        "taylor" => return series::taylor(&a, variable, required_parameter()?, order, assume),
        "asymptotic" => {
            return series::asymptotic(&a, variable, parameter.unwrap_or("inf"), order, assume)
        }
        _ => return Err(problem("Unknown symbolic operation")),
    };
    check(&ans)?;
    validate_real(&ans)?;
    Ok(render(&ans))
}
fn check_substitution(a: &N, p: &N, x: &str) -> Result<(), KalkError> {
    fn cost(a: &N, x: &str, replace: usize) -> usize {
        match a {
            N::Var(v) if v == x => replace,
            N::Num(_) | N::Var(_) => 1,
            N::Sum(l, r) | N::Product(l, r) | N::Power(l, r) | N::Quotient(l, r) => {
                1 + cost(l, x, replace) + cost(r, x, replace)
            }
            N::Call(_, a) => 1 + cost(a, x, replace),
        }
    }
    if cost(a, x, cost(p, x, 1)) > SIZE {
        return Err(budget());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(formula: &str, point: f64) -> f64 {
        let mut ctx = Context::new();
        let code = format!("x={};{}", point, formula);
        #[cfg(feature = "rug")]
        let result = parser::eval(&mut ctx, &code, 192);
        #[cfg(not(feature = "rug"))]
        let result = parser::eval(&mut ctx, &code);
        result
            .unwrap_or_else(|e| panic!("{}: {}", code, e))
            .unwrap()
            .to_f64()
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-8, "{} != {}", a, b);
    }
    fn plain(op: &str, f: &str, point: Option<&str>, order: u8) -> String {
        run(op, f, "x", point, order, "real").unwrap_or_else(|e| panic!("{} {}: {}", op, f, e))
    }
    #[test]
    fn derivatives_use_chain_product_and_quotient_rules() {
        let formula = plain("diff", "sin(x^2)/(x+1)", None, 1);
        near(at(&formula, 1.), (4. * 1.0_f64.cos() - 1.0_f64.sin()) / 4.);
        near(
            at(&plain("diff", "x*exp(x)", None, 1), 0.5),
            1.5 * 0.5_f64.exp(),
        );
        near(at(&plain("diff", "x^3", None, 2), 2.), 12.);
        assert!(run("diff", "x^x", "x", None, 1, "real").is_err());
        let positive = run("diff", "x^x", "x", None, 1, "positive").unwrap();
        near(at(&positive, 2.), 4. * (1. + 2.0_f64.ln()));
    }
    #[test]
    fn elementary_antiderivatives_are_checked() {
        let result = plain("anti", "2*cos(3*x+1)+x^2", None, 1);
        let back = plain("diff", &result, None, 1);
        near(at(&back, 1.), 2. * 4.0_f64.cos() + 1.);
        let result = plain("anti", "3/(2*x+1)", None, 1);
        let back = plain("diff", &result, None, 1);
        near(at(&back, -1.), -3.);
        let result = plain("anti", "ln(2*x+1)", None, 1);
        near(at(&plain("diff", &result, None, 1), 1.), 3.0_f64.ln());
        assert!(run("anti", "exp(x^2)", "x", None, 1, "real").is_err());
    }
    #[test]
    fn limits_keep_direction_and_reject_unknown_denominators() {
        assert_eq!(plain("lim", "sin(x)/x", Some("0"), 1), "1");
        assert_eq!(plain("lim", "(1-cos(x))/x^2", Some("0"), 1), "(1/2)");
        assert_eq!(plain("lim", "(x^2-1)/(x-1)", Some("1"), 1), "2");
        assert_eq!(plain("lim", "(2*x^2+1)/(x^2-1)", Some("inf"), 1), "2");
        assert_eq!(plain("lim", "sin(x)/x", Some("inf"), 1), "0");
        assert_eq!(plain("lim", "exp(1/x)", Some("inf"), 1), "1");
        assert_eq!(plain("lim", "exp(x)", Some("-inf"), 1), "0");
        assert_eq!(plain("lim", "1/x", Some("0-"), 1), "-∞");
        assert_eq!(plain("lim", "1/x", Some("0+"), 1), "∞");
        assert!(plain("lim", "1/x", Some("0"), 1).contains("does not exist"));
        assert_eq!(plain("lim", "ln(x)", Some("0+"), 1), "-∞");
        assert_eq!(plain("lim", "sqrt(x)", Some("0+"), 1), "0");
        assert!(run("lim", "sqrt(x)", "x", Some("0"), 1, "real").is_err());
        assert!(run("lim", "x/cos(pi/2)", "x", Some("0"), 1, "real").is_err());
    }
    #[test]
    fn series_and_substitution_preserve_structure() {
        let t = plain("taylor", "exp(x)*sin(x)", Some("0"), 3);
        assert!(t.contains("O("));
        near(
            at(t.split(" + O(").next().unwrap(), 0.5),
            0.5 + 0.25 + 0.125 / 3.,
        );
        let a = plain("asymptotic", "(x+1)/(x-1)", Some("inf"), 2);
        near(
            at(a.split(" + O(").next().unwrap(), 100.),
            1. + 0.02 + 0.0002,
        );
        let elementary = plain("asymptotic", "exp(1/x)", Some("inf"), 2);
        near(at(elementary.split(" + O(").next().unwrap(), 10.), 1.105);
        near(at(&plain("expand", "(x+1)^3", None, 1), 2.), 27.);
        near(at(&plain("subs", "(x+1)^2", Some("x-1"), 1), 2.), 4.);
        assert!(run("subs", "1/x", "x", Some("0"), 1, "real").is_err());
    }
    #[test]
    fn branch_sensitive_rules_require_proofs() {
        assert_eq!(plain("simplify", "sqrt(x^2)", None, 1), "abs(x)");
        assert_eq!(
            run("simplify", "sqrt(x^2)", "x", None, 1, "nonnegative").unwrap(),
            "x"
        );
        assert_eq!(
            run("simplify", "x/x", "x", None, 1, "nonzero").unwrap(),
            "1"
        );
        assert_eq!(plain("simplify", "x/x", None, 1), "(x/x)");
        assert!(plain("simplify", "sqrt(ln(-x)^2)", None, 1).starts_with("sqrt"));
        assert!(run("simplify", "ln(-1)", "x", None, 1, "real").is_err());
        assert!(run("subs", "sqrt(x^2)", "x", Some("-2"), 1, "positive").is_err());
        assert!(run("diff", "x;quit", "x", None, 1, "real").is_err());
    }
}
