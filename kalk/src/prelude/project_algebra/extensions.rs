use super::{error, fraction, integer, out_fraction, v, vector};
use crate::{errors::KalkError, kalk_value::KalkValue, prelude};
use num_rational::BigRational;
use num_traits::Zero;
type Value = Result<KalkValue, KalkError>;
use crate::{intervals::Interval, lexer::TokenKind};
use std::convert::{TryFrom, TryInto};

fn interval(value: KalkValue) -> Result<Interval, KalkError> {
    let [a, b]: [KalkValue; 2] = vector(value)?
        .try_into()
        .map_err(|_| error("An interval is [lower,upper]"))?;
    Interval::new(fraction(a)?, fraction(b)?)
}
pub fn interval_construct(a: KalkValue, b: KalkValue) -> Value {
    Interval::new(fraction(a)?, fraction(b)?)?.to_value()
}
pub fn interval_add(a: KalkValue, b: KalkValue) -> Value {
    interval(a)?
        .binary(&TokenKind::Plus, interval(b)?)?
        .to_value()
}
pub fn interval_sub(a: KalkValue, b: KalkValue) -> Value {
    interval(a)?
        .binary(&TokenKind::Minus, interval(b)?)?
        .to_value()
}
pub fn interval_mul(a: KalkValue, b: KalkValue) -> Value {
    interval(a)?
        .binary(&TokenKind::Star, interval(b)?)?
        .to_value()
}
pub fn interval_div(a: KalkValue, b: KalkValue) -> Value {
    interval(a)?
        .binary(&TokenKind::Slash, interval(b)?)?
        .to_value()
}
pub fn interval_pow(a: KalkValue, b: KalkValue) -> Value {
    let n = i32::try_from(integer(b)?)
        .map_err(|_| error("Expected interval power between -64 and 64"))?;
    interval(a)?.power(n)?.to_value()
}
pub fn uncertainty(value: KalkValue, radius: KalkValue) -> Value {
    Interval::radius(fraction(value)?, fraction(radius)?)?.to_value()
}

/// First-order statistical propagation for a linear contrast: w^T Cov w.
/// Exact LDLᵀ Schur complements validate positive semidefiniteness, including
/// singular matrices (e.g. perfectly correlated variables).
pub fn uncertainty_linear(weights: KalkValue, covariance: KalkValue) -> Value {
    let w = vector(weights)?
        .into_iter()
        .map(fraction)
        .collect::<Result<Vec<_>, _>>()?;
    let n = w.len();
    let rows = match covariance {
        KalkValue::Matrix(rows) => rows,
        KalkValue::Vector(rows) => rows
            .into_iter()
            .map(vector)
            .collect::<Result<Vec<_>, _>>()?,
        _ => return Err(error("Expected a covariance matrix")),
    };
    if n == 0 || n > 16 || rows.len() != n || rows.iter().any(|row| row.len() != n) {
        return Err(error("Covariance must be square and match 1 to 16 weights"));
    }
    let mut m = rows
        .into_iter()
        .map(|row| row.into_iter().map(fraction).collect::<Result<Vec<_>, _>>())
        .collect::<Result<Vec<_>, _>>()?;
    let mut var = BigRational::zero();
    for i in 0..n {
        for j in 0..n {
            if m[i][j] != m[j][i] {
                return Err(error("Covariance matrix must be symmetric"));
            }
            var += &w[i] * &m[i][j] * &w[j];
        }
    }
    let psd = || error("Covariance matrix must be positive semidefinite");
    for i in 0..n {
        let pivot = m[i][i].clone();
        if pivot < BigRational::zero() {
            return Err(psd());
        }
        if pivot.is_zero() {
            if (i + 1..n).any(|j| !m[i][j].is_zero()) {
                return Err(psd());
            }
            continue;
        }
        for r in i + 1..n {
            for c in r..n {
                let correction = &m[i][r] * &m[i][c] / &pivot;
                m[r][c] -= correction;
                let entry = m[r][c].clone();
                m[c][r] = entry;
            }
        }
    }
    let value = crate::exact::numeric_value(&var, 128)
        .ok_or_else(|| error("Variance cannot be represented"))?;
    Ok(v([out_fraction(&var)?, prelude::sqrt(value)?]))
}
fn branch_log(z: KalkValue, k: KalkValue) -> Value {
    let k = integer(k)?;
    if !(-4096..=4096).contains(&k) {
        return Err(error("Complex branch index must be from -4096 to 4096"));
    }
    if !matches!(&z, KalkValue::Number(_, _, None))
        || !z.is_finite()
        || (z.to_float() == 0.0 && !z.has_imaginary())
    {
        return Err(error(
            "A complex log branch requires a finite nonzero unitless number",
        ));
    }
    #[cfg(feature = "rug")]
    let bits = z.to_float().prec();
    #[cfg(not(feature = "rug"))]
    let bits = 53;
    let offset = prelude::constant_value("tau", bits)
        .ok_or_else(|| error("Missing constant tau"))?
        .to_float()
        * (k as f64);
    prelude::ln(z)?.add_without_unit(&KalkValue::Number(crate::float!(0), offset, None))
}
pub fn log_branch(z: KalkValue, k: KalkValue) -> Value {
    branch_log(z, k)
}
pub fn pow_branch(z: KalkValue, w: KalkValue, k: KalkValue) -> Value {
    prelude::exp(w.mul_without_unit(&branch_log(z, k)?)?)
}
pub fn root_branch(z: KalkValue, n: KalkValue, k: KalkValue) -> Value {
    let n = integer(n)?;
    if !(1..=4096).contains(&n) {
        return Err(error("Root degree must be an integer from 1 to 4096"));
    }
    prelude::exp(branch_log(z, k)?.div_without_unit(&KalkValue::from(n as i64))?)
}
fn temp(value: KalkValue, from: KalkValue, to: KalkValue, delta: bool) -> Value {
    if !matches!(&value, KalkValue::Number(_, _, None))
        || value.has_imaginary()
        || !value.is_finite()
    {
        return Err(error(
            "Expected a finite real temperature without unit suffix",
        ));
    }
    let from = integer(from)?;
    let to = integer(to)?;
    if !(0..=2).contains(&from) || !(0..=2).contains(&to) {
        return Err(error(
            "Temperature units: 0 Celsius, 1 Kelvin, 2 Fahrenheit",
        ));
    }
    let v = value.to_f64();
    let c = match (from, delta) {
        (1, false) => v - 273.15,
        (2, false) => (v - 32.) * (5. / 9.),
        (2, true) => v * (5. / 9.),
        _ => v,
    };
    if !delta && c < -273.15 {
        return Err(error("Temperature is below absolute zero"));
    }
    let dest = match (to, delta) {
        (1, false) => c + 273.15,
        (2, false) => c * (9. / 5.) + 32.,
        (2, true) => c * (9. / 5.),
        _ => c,
    };
    if !dest.is_finite() {
        return Err(error("Temperature conversion overflowed"));
    }
    Ok(KalkValue::from(dest))
}
pub fn tempconvert(v: KalkValue, from: KalkValue, to: KalkValue) -> Value {
    temp(v, from, to, false)
}
pub fn tempdelta(v: KalkValue, from: KalkValue, to: KalkValue) -> Value {
    temp(v, from, to, true)
}

fn dimensions(value: KalkValue) -> Result<[i128; 7], KalkError> {
    let d = vector(value)?;
    if d.len() != 7 {
        return Err(error("A dimension vector must have seven SI exponents"));
    }
    let mut result = [0; 7];
    for (out, v) in result.iter_mut().zip(d) {
        *out = integer(v)?;
        if out.abs() > 32 {
            return Err(error("SI exponents must be between -32 and 32"));
        }
    }
    Ok(result)
}
fn safe_quantity_value(x: &KalkValue) -> Result<(), KalkError> {
    if !matches!(x, KalkValue::Number(_, _, None)) || !x.is_finite() {
        return Err(error(
            "Quantity value must be finite and have no built-in unit label",
        ));
    }
    Ok(())
}
fn pack_quantity(value: KalkValue, dims: [i128; 7]) -> Value {
    safe_quantity_value(&value)?;
    if dims.iter().any(|d| d.abs() > 32) {
        return Err(error("SI exponents must be between -32 and 32"));
    }
    Ok(v([
        value,
        v(<[i128; 7] as IntoIterator>::into_iter(dims).map(|d| KalkValue::from(d as i64))),
    ]))
}
fn quantity(value: KalkValue) -> Result<(KalkValue, [i128; 7]), KalkError> {
    let mut v = vector(value)?;
    if v.len() != 2 {
        return Err(error("Expected [value,dimension_vector]"));
    }
    let dims = dimensions(v.pop().unwrap())?;
    let x = v.pop().unwrap();
    safe_quantity_value(&x)?;
    Ok((x, dims))
}
pub fn qty(value: KalkValue, dims: KalkValue) -> Value {
    pack_quantity(value, dimensions(dims)?)
}
pub fn qty_add(a: KalkValue, b: KalkValue) -> Value {
    let (a, d) = quantity(a)?;
    let (b, e) = quantity(b)?;
    if d != e {
        return Err(error("Quantities have different dimensions"));
    }
    pack_quantity(a.add_without_unit(&b)?, d)
}
pub fn qty_mul(a: KalkValue, b: KalkValue) -> Value {
    let (a, mut d) = quantity(a)?;
    let (b, e) = quantity(b)?;
    for (d, e) in d.iter_mut().zip(e) {
        *d += e;
    }
    pack_quantity(a.mul_without_unit(&b)?, d)
}
pub fn qty_div(a: KalkValue, b: KalkValue) -> Value {
    let (a, mut d) = quantity(a)?;
    let (b, e) = quantity(b)?;
    for (d, e) in d.iter_mut().zip(e) {
        *d -= e;
    }
    pack_quantity(a.div_without_unit(&b)?, d)
}
pub fn qty_check(a: KalkValue, b: KalkValue) -> Value {
    let (_, a) = quantity(a)?;
    let (_, b) = quantity(b)?;
    Ok(KalkValue::Boolean(a == b))
}
