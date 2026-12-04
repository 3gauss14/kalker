// Optional exact display for a bounded subset of the evaluated AST.
// This never replaces the calculator's numerical evaluation.
use std::collections::BTreeMap;
use std::convert::{TryFrom, TryInto};

use crate::{
    ast::Expr,
    lexer::{Token, TokenKind},
    prelude::bernoulli,
    primitive,
    symbol_table::SymbolTable,
};

const MAX_TERMS: usize = 12;
const MAX_POWER: i8 = 16;
const MAX_RADICAL: u32 = 100_000_000;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Fraction(i128, i128);

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Fraction {
    fn new(n: i128, d: i128) -> Option<Self> {
        if d == 0 {
            return None;
        }
        let g = i128::try_from(gcd(n.unsigned_abs(), d.unsigned_abs())).ok()?;
        let sign = d.signum();
        Some(Self((n / g).checked_mul(sign)?, (d / g).checked_mul(sign)?))
    }

    fn decimal(text: &str) -> Option<Self> {
        let text = text.trim();
        let (mantissa, exponent) = match text.find(['e', 'E']) {
            Some(i) => (&text[..i], text[i + 1..].parse::<i32>().ok()?),
            None => (text, 0),
        };
        let magnitude = mantissa.strip_prefix('-').unwrap_or(mantissa);
        let mut after_dot = false;
        let mut seen_digit = false;
        let mut n = 0_i128;
        let mut decimal_places = 0_i32;
        for c in magnitude.bytes() {
            if c == b'.' && !after_dot {
                after_dot = true;
            } else if c.is_ascii_digit() {
                seen_digit = true;
                n = n.checked_mul(10)?.checked_add(i128::from(c - b'0'))?;
                if after_dot {
                    decimal_places = decimal_places.checked_add(1)?;
                }
            } else {
                return None;
            }
        }
        if !seen_digit {
            return None;
        }
        if n == 0 {
            return Some(Self(0, 1));
        }
        let mut scale = decimal_places.checked_sub(exponent)?;
        while scale > 0 && n % 10 == 0 {
            n /= 10;
            scale -= 1;
        }
        if mantissa.starts_with('-') {
            n = -n;
        }
        if scale < 0 {
            Self::new(
                n.checked_mul(10_i128.checked_pow(scale.unsigned_abs())?)?,
                1,
            )
        } else {
            Self::new(n, 10_i128.checked_pow(scale as u32)?)
        }
    }

    fn add(self, b: Self) -> Option<Self> {
        Self::new(
            self.0
                .checked_mul(b.1)?
                .checked_add(b.0.checked_mul(self.1)?)?,
            self.1.checked_mul(b.1)?,
        )
    }

    fn mul(self, b: Self) -> Option<Self> {
        Self::new(self.0.checked_mul(b.0)?, self.1.checked_mul(b.1)?)
    }

    fn neg(self) -> Option<Self> {
        Some(Self(self.0.checked_neg()?, self.1))
    }

    fn integer(self) -> Option<i128> {
        (self.1 == 1).then_some(self.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Basis {
    pi: i8,
    e: i8,
    root: u32,
}

const ONE: Basis = Basis {
    pi: 0,
    e: 0,
    root: 1,
};

impl Basis {
    fn product(self, b: Self) -> Option<(Self, i128)> {
        let pi = self.pi.checked_add(b.pi)?;
        let e = self.e.checked_add(b.e)?;
        let g = gcd(u128::from(self.root), u128::from(b.root)) as u32;
        let root = (self.root / g).checked_mul(b.root / g)?;
        if pi.abs() > MAX_POWER || e.abs() > MAX_POWER || root > MAX_RADICAL {
            return None;
        }
        Some((Self { pi, e, root }, i128::from(g)))
    }

    fn inverse(self) -> Self {
        Self {
            pi: -self.pi,
            e: -self.e,
            root: self.root,
        }
    }

    fn numeric(self) -> f64 {
        std::f64::consts::PI.powi(i32::from(self.pi))
            * std::f64::consts::E.powi(i32::from(self.e))
            * f64::from(self.root).sqrt()
    }
}

struct Exact(BTreeMap<Basis, Fraction>);

impl Exact {
    fn term(basis: Basis, coefficient: Fraction) -> Self {
        if coefficient.0 == 0 {
            Self(BTreeMap::new())
        } else {
            Self(BTreeMap::from([(basis, coefficient)]))
        }
    }

    fn integer(value: i128) -> Self {
        Self::term(ONE, Fraction(value, 1))
    }

    fn single(&self) -> Option<(Basis, Fraction)> {
        if self.0.is_empty() {
            return Some((ONE, Fraction(0, 1)));
        }
        if self.0.len() != 1 {
            return None;
        }
        self.0.iter().next().map(|(b, q)| (*b, *q))
    }

    fn rational(&self) -> Option<Fraction> {
        let (basis, coefficient) = self.single()?;
        (basis == ONE).then_some(coefficient)
    }

    fn insert(&mut self, basis: Basis, coefficient: Fraction) -> Option<()> {
        let combined = self
            .0
            .get(&basis)
            .copied()
            .unwrap_or(Fraction(0, 1))
            .add(coefficient)?;
        if combined.0 == 0 {
            self.0.remove(&basis);
        } else {
            self.0.insert(basis, combined);
        }
        (self.0.len() <= MAX_TERMS).then_some(())
    }

    fn add(mut self, rhs: Self, subtract: bool) -> Option<Self> {
        for (basis, coefficient) in rhs.0 {
            self.insert(
                basis,
                if subtract {
                    coefficient.neg()?
                } else {
                    coefficient
                },
            )?;
        }
        Some(self)
    }

    fn mul(&self, rhs: &Self) -> Option<Self> {
        let mut out = Self::integer(0);
        for (&a, &x) in &self.0 {
            for (&b, &y) in &rhs.0 {
                let (basis, scalar) = a.product(b)?;
                out.insert(basis, x.mul(y)?.mul(Fraction(scalar, 1))?)?;
            }
        }
        Some(out)
    }

    fn inverse(&self) -> Option<Self> {
        let (basis, q) = self.single()?;
        let den = q.0.checked_mul(i128::from(basis.root))?;
        Some(Self::term(basis.inverse(), Fraction::new(q.1, den)?))
    }

    fn pow(&self, exponent: i128) -> Option<Self> {
        if !(-16..=16).contains(&exponent) || (self.0.is_empty() && exponent == 0) {
            return None;
        }
        let inverse;
        let base = if exponent < 0 {
            inverse = self.inverse()?;
            &inverse
        } else {
            self
        };
        let mut out = Self::integer(1);
        for _ in 0..exponent.unsigned_abs() {
            out = out.mul(base)?;
        }
        Some(out)
    }

    fn sqrt(&self) -> Option<Self> {
        let Fraction(n, d) = self.rational()?;
        if n == 0 {
            return Some(Self::integer(0));
        }
        let mut root = u32::try_from(n.checked_mul(d)?).ok()?;
        if root > MAX_RADICAL {
            return None;
        }
        let mut outside = 1_i128;
        let mut f = 2;
        while f * f <= root {
            while root % (f * f) == 0 {
                outside *= i128::from(f);
                root /= f * f;
            }
            f += 1;
        }
        Some(Self::term(
            Basis { root, ..ONE },
            Fraction::new(outside, d)?,
        ))
    }

    fn numeric(&self) -> f64 {
        self.0
            .iter()
            .map(|(b, q)| (q.0 as f64 / q.1 as f64) * b.numeric())
            .sum()
    }

    fn display(&self) -> String {
        if self.0.is_empty() {
            return "0".into();
        }
        let mut out = String::new();
        for (basis, &Fraction(n, d)) in &self.0 {
            let negative = n < 0;
            if out.is_empty() {
                if negative {
                    out.push('-');
                }
            } else {
                out.push_str(if negative { " - " } else { " + " });
            }
            let mut numerator = Vec::new();
            if n.unsigned_abs() != 1
                || *basis == ONE
                || (basis.pi <= 0 && basis.e <= 0 && basis.root == 1)
            {
                numerator.push(n.unsigned_abs().to_string());
            }
            let mut denominator = Vec::new();
            if d != 1 {
                denominator.push(d.to_string());
            }
            for (name, power) in [("π", basis.pi), ("e", basis.e)] {
                if power == 0 {
                    continue;
                }
                let exponent = power.unsigned_abs();
                let factor = if exponent == 1 {
                    name.to_owned()
                } else {
                    let superscript: String = exponent
                        .to_string()
                        .bytes()
                        .map(|digit| {
                            ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹']
                                [(digit - b'0') as usize]
                        })
                        .collect();
                    format!("{}{}", name, superscript)
                };
                if power > 0 {
                    numerator.push(factor);
                } else {
                    denominator.push(factor);
                }
            }
            if basis.root != 1 {
                let radical = format!("√{}", basis.root);
                if numerator.len() == 1 && n.unsigned_abs() != 1 && basis.pi <= 0 && basis.e <= 0 {
                    numerator[0].push_str(&radical);
                } else {
                    numerator.push(radical);
                }
            }
            out.push_str(&numerator.join("*"));
            match denominator.len() {
                0 => (),
                1 => {
                    out.push('/');
                    out.push_str(&denominator[0]);
                }
                _ => out.push_str(&format!("/({})", denominator.join("*"))),
            }
        }
        out
    }
}

fn from_bernoulli(n: u32) -> Option<Fraction> {
    use crate::kalk_value::KalkValue;
    let KalkValue::Vector(pair) = bernoulli(KalkValue::from(f64::from(n))).ok()? else {
        return None;
    };
    let to_small_int = |x: &KalkValue| {
        let x = x.to_f64();
        (x.is_finite() && x.fract() == 0.0 && x.abs() < (1_u64 << 53) as f64).then_some(x as i128)
    };
    Fraction::new(to_small_int(pair.first()?)?, to_small_int(pair.get(1)?)?)
}

fn zeta(n: i128) -> Option<Exact> {
    // Euler's formula for even positives, and the Bernoulli formula at nonpositive integers.
    if (-15..=0).contains(&n) {
        let k = -n;
        let b = from_bernoulli(u32::try_from(k + 1).ok()?)?;
        let sign = if k % 2 == 0 { 1 } else { -1 };
        return Some(Exact::term(ONE, b.mul(Fraction(sign, k + 1))?));
    }
    if !(2..=16).contains(&n) || n % 2 != 0 {
        return None;
    }
    let b = from_bernoulli(u32::try_from(n).ok()?)?;
    let factorial = (1..=n).product::<i128>();
    let sign = if n % 4 == 2 { 1 } else { -1 };
    let coefficient = b.mul(Fraction::new(
        sign * 2_i128.pow((n - 1).try_into().ok()?),
        factorial,
    )?)?;
    Some(Exact::term(
        Basis {
            pi: n.try_into().ok()?,
            ..ONE
        },
        coefficient,
    ))
}

fn sin_twelfths(k: i128) -> Option<Exact> {
    let k = k.rem_euclid(24);
    let half = k % 12;
    let sign = if k >= 12 { -1 } else { 1 };
    let (radicand, numerator, denominator) = match half.min(12 - half) {
        0 => (1, 0, 1),
        2 => (1, sign, 2),
        3 => (2, sign, 2),
        4 => (3, sign, 2),
        6 => (1, sign, 1),
        _ => return None,
    };
    Some(Exact::term(
        Basis {
            root: radicand,
            ..ONE
        },
        Fraction(numerator, denominator),
    ))
}

fn call(name: &str, a: Exact, angle_unit: &str) -> Option<Exact> {
    match name {
        "sqrt" | "√" => a.sqrt(),
        "zeta" => zeta(a.rational()?.integer()?),
        "beta_dirichlet" => match a.rational()?.integer()? {
            0 => Some(Exact::term(ONE, Fraction(1, 2))),
            1 => Some(Exact::term(Basis { pi: 1, ..ONE }, Fraction(1, 4))),
            _ => None,
        },
        "abs" => {
            let (basis, q) = a.single()?;
            Some(Exact::term(basis, Fraction(q.0.checked_abs()?, q.1)))
        }
        "exp" => {
            let exponent: i8 = a.rational()?.integer()?.try_into().ok()?;
            if !(-MAX_POWER..=MAX_POWER).contains(&exponent) {
                return None;
            }
            Some(Exact::term(Basis { e: exponent, ..ONE }, Fraction(1, 1)))
        }
        "ln" => {
            let (basis, q) = a.single()?;
            if basis.pi == 0 && basis.root == 1 && q == Fraction(1, 1) {
                Some(Exact::integer(i128::from(basis.e)))
            } else {
                None
            }
        }
        "sin" | "cos" | "tan" => {
            let (basis, coefficient) = a.single()?;
            let k = match angle_unit {
                "rad" if basis == (Basis { pi: 1, ..ONE }) => {
                    coefficient.mul(Fraction(12, 1))?.integer()?
                }
                "rad" if coefficient.0 == 0 => 0,
                "deg" if basis == ONE => coefficient.mul(Fraction(1, 15))?.integer()?,
                _ => return None,
            }
            .rem_euclid(24);
            match name {
                "sin" => sin_twelfths(k),
                "cos" => sin_twelfths(k + 6),
                _ => sin_twelfths(k)?.mul(&sin_twelfths(k + 6)?.inverse()?),
            }
        }
        _ => None,
    }
}

fn simplify(
    expr: &Expr,
    symbols: &SymbolTable,
    angle_unit: &str,
    literals: &BTreeMap<u64, Option<Fraction>>,
    budget: &mut usize,
) -> Option<Exact> {
    *budget = budget.checked_sub(1)?;
    let mut visit = |e| simplify(e, symbols, angle_unit, literals, budget);
    match expr {
        Expr::Literal(n) => Some(Exact::term(
            ONE,
            literals.get(&primitive!(n).to_bits()).copied().flatten()?,
        )),
        Expr::Group(expr) => visit(expr),
        Expr::Var(identifier) if symbols.get_var(&identifier.full_name).is_none() => {
            match identifier.full_name.as_str() {
                "pi" | "π" => Some(Exact::term(Basis { pi: 1, ..ONE }, Fraction(1, 1))),
                "tau" | "τ" => Some(Exact::term(Basis { pi: 1, ..ONE }, Fraction(2, 1))),
                "e" => Some(Exact::term(Basis { e: 1, ..ONE }, Fraction(1, 1))),
                _ => None,
            }
        }
        Expr::Unary(TokenKind::Minus, inner) => Exact::integer(0).add(visit(inner)?, true),
        Expr::Binary(lhs, op, rhs) => {
            let left = visit(lhs)?;
            let right = visit(rhs)?;
            match op {
                TokenKind::Plus => left.add(right, false),
                TokenKind::Minus => left.add(right, true),
                TokenKind::Star => left.mul(&right),
                TokenKind::Slash => left.mul(&right.inverse()?),
                TokenKind::Power => left.pow(right.rational()?.integer()?),
                _ => None,
            }
        }
        Expr::FnCall(identifier, arguments)
            if identifier.prime_count == 0 && symbols.get_fn(&identifier.full_name).is_none() =>
        {
            match arguments.as_slice() {
                [a] => call(&identifier.full_name, visit(a)?, angle_unit),
                [a, b]
                    if identifier.full_name == "polylog"
                        && visit(a)?.rational()?.integer()? == 2 =>
                {
                    match visit(b)?.rational()?.integer()? {
                        1 => zeta(2),
                        -1 => zeta(2)?.mul(&Exact::term(ONE, Fraction(-1, 2))),
                        _ => None,
                    }
                }
                _ => None,
            }
        }
        _ => None,
    }
}

pub(crate) fn exact_form(
    expr: &Expr,
    symbols: &SymbolTable,
    angle_unit: &str,
    tokens: &[Token],
) -> Option<(String, f64)> {
    // Recover exact decimal values from source, never from a formatted
    // approximation. If distinct literals collapse to the same binary64
    // key we cannot tell which occurrence the AST retained, so abstain.
    let mut literals: BTreeMap<u64, Option<Fraction>> = BTreeMap::new();
    for token in tokens.iter().filter(|t| t.kind == TokenKind::Literal) {
        let number = token.value.parse::<f64>().ok()?;
        if !number.is_finite() {
            return None;
        }
        let exact = Fraction::decimal(&token.value)?;
        literals
            .entry(number.to_bits())
            .and_modify(|previous| {
                if *previous != Some(exact) {
                    *previous = None;
                }
            })
            .or_insert(Some(exact));
    }
    let exact = simplify(expr, symbols, angle_unit, &literals, &mut 128)?;
    Some((exact.display(), exact.numeric()))
}
