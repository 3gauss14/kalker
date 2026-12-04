use super::{error, fraction, integer, out_fraction, v, vector};
use crate::{errors::KalkError, kalk_value::KalkValue, prelude};
use num_rational::BigRational;
use num_traits::Zero;
type Value = Result<KalkValue, KalkError>;
type Interval = [BigRational; 2];

fn interval(value: KalkValue) -> Result<Interval, KalkError> {
    let v = vector(value)?;
    if v.len() != 2 {
        return Err(error("An interval is [lower,upper]"));
    }
    let lo = fraction(v[0].clone())?;
    let hi = fraction(v[1].clone())?;
    if lo > hi {
        return Err(error("Interval lower bound exceeds the upper bound"));
    }
    Ok([lo, hi])
}
fn pack(lo: BigRational, hi: BigRational) -> Value {
    Ok(v([out_fraction(&lo)?, out_fraction(&hi)?]))
}
pub fn interval_add(a: KalkValue, b: KalkValue) -> Value {
    let [a, b0] = interval(a)?;
    let [c, d] = interval(b)?;
    pack(a + c, b0 + d)
}
pub fn interval_sub(a: KalkValue, b: KalkValue) -> Value {
    let [a, b0] = interval(a)?;
    let [c, d] = interval(b)?;
    pack(a - d, b0 - c)
}
fn products(a: Interval, b: Interval) -> Value {
    let products = [&a[0] * &b[0], &a[0] * &b[1], &a[1] * &b[0], &a[1] * &b[1]];
    let lo = products
        .iter()
        .min()
        .ok_or_else(|| error("Empty interval"))?
        .clone();
    let hi = products
        .iter()
        .max()
        .ok_or_else(|| error("Empty interval"))?
        .clone();
    pack(lo, hi)
}
pub fn interval_mul(a: KalkValue, b: KalkValue) -> Value {
    products(interval(a)?, interval(b)?)
}
pub fn interval_div(a: KalkValue, b: KalkValue) -> Value {
    let [lo, hi] = interval(b)?;
    let zero = BigRational::zero();
    if lo <= zero && hi >= zero {
        return Err(error("An interval divisor may not contain zero"));
    }
    products(interval(a)?, [hi.recip(), lo.recip()])
}
pub fn uncertainty(value: KalkValue, radius: KalkValue) -> Value {
    let center = fraction(value)?;
    let radius = fraction(radius)?;
    if radius < BigRational::zero() {
        return Err(error("An uncertainty radius must be nonnegative"));
    }
    pack(&center - &radius, center + radius)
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
