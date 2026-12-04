use crate::{
    as_number_or_return,
    errors::KalkError,
    float,
    kalk_value::{KalkFloat, KalkValue},
    primitive,
};

const MAX_EXACT_INTEGER: i128 = (1 << 53) - 1;

fn real(value: KalkValue) -> Result<KalkFloat, KalkError> {
    let (re, im, unit) = as_number_or_return!(value);
    if im != 0.0 {
        return Err(KalkError::ExpectedReal);
    }
    if unit.is_some() {
        return Err(KalkError::InvalidUnit);
    }
    if !re.is_finite() {
        return Err(KalkError::Expected("a finite real argument".into()));
    }
    Ok(re)
}

fn signed_integer(value: KalkValue, min: i64, max: i64) -> Result<i64, KalkError> {
    let x = real(value)?;
    if x < min as f64 || x > max as f64 || x.clone().fract() != 0.0 {
        return Err(KalkError::Expected(format!(
            "an integer between {min} and {max}"
        )));
    }
    Ok(primitive!(x) as i64)
}

fn number(re: KalkFloat) -> Result<KalkValue, KalkError> {
    if !re.is_finite() {
        return Err(KalkError::EvaluationError("non-finite result".into()));
    }
    Ok(KalkValue::Number(re, float!(0), None))
}

pub(super) fn clamp(x: KalkValue, a: KalkValue, b: KalkValue) -> Result<KalkValue, KalkError> {
    let (x, a, b) = (real(x)?, real(a)?, real(b)?);
    if a > b {
        return Err(KalkError::EvaluationError(
            "clamp requires its lower bound <= its upper bound".into(),
        ));
    }
    number(if x < a {
        a
    } else if x > b {
        b
    } else {
        x
    })
}

pub(super) fn roundto(x: KalkValue, digits: KalkValue) -> Result<KalkValue, KalkError> {
    let x = real(x)?;
    let digits = signed_integer(digits, -15, 15)?;
    let scale = float!(10_i64.pow(digits.unsigned_abs() as u32));
    if digits >= 0 && x.clone().fract() == 0.0 {
        // Multiplication followed by division can otherwise change exact integers.
        return number(x);
    }
    if digits < 0 {
        return number((x / scale.clone()).round() * scale);
    }
    let scaled = x.clone() * scale.clone();
    if !scaled.is_finite() {
        // At this magnitude the spacing between representable values already
        // exceeds one, so rounding to zero or more places cannot change x.
        return number(x);
    }
    number(scaled.round() / scale)
}

pub(super) fn lerp(a: KalkValue, b: KalkValue, t: KalkValue) -> Result<KalkValue, KalkError> {
    let (a, b, t) = (real(a)?, real(b)?, real(t)?);
    if t == 0.0 || a == b {
        return number(a);
    }
    if t == 1.0 {
        return number(b);
    }
    if 0.0 < t && t < 1.0 && (a < 0.0) != (b < 0.0) {
        // The difference may overflow even though a convex combination is finite.
        return number(a * (float!(1) - t.clone()) + b * t);
    }
    let direct = a.clone() + (b.clone() - a.clone()) * t.clone();
    if direct.is_finite() {
        return number(direct);
    }
    let scale = if a.clone().abs() > b.clone().abs() {
        a.clone().abs()
    } else {
        b.clone().abs()
    };
    let a = a / scale.clone();
    let b = b / scale.clone();
    #[cfg(not(feature = "rug"))]
    let value = (b - a).mul_add(t, a);
    #[cfg(feature = "rug")]
    let value = (b - a.clone()) * t + a;
    number(value * scale)
}

pub(super) fn rat(x: KalkValue, maxden: KalkValue) -> Result<KalkValue, KalkError> {
    let x = real(x)?;
    let negative = x < 0.0;
    let x = x.abs();
    if x > MAX_EXACT_INTEGER as f64 {
        return Err(KalkError::Expected("abs(x) <= 2^53 - 1".into()));
    }
    let limit = i128::from(signed_integer(maxden, 1, 1_000_000)?);
    // Avoid constructing an enormous rational denominator for tiny MPFR values.
    if x < 0.25 / limit as f64 {
        return Ok(KalkValue::Vector(vec![
            KalkValue::from(0),
            KalkValue::from(1),
        ]));
    }
    let (mut p0, mut q0, mut p1, mut q1) = (0_i128, 1_i128, 1_i128, 0_i128);
    let mut z = x.clone();
    let (p, q) = loop {
        if q1 != 0 && z > ((limit - q0) / q1 + 1) as f64 {
            break best_boundary(&x, limit, p0, q0, p1, q1);
        }
        let a_float = z.clone().floor();
        // a is bounded by the input limit at the first step, and by the
        // denominator limit at subsequent steps.
        let a = primitive!(a_float) as i128;
        let (p2, q2) = (p0 + a * p1, q0 + a * q1);
        if q2 > limit {
            break best_boundary(&x, limit, p0, q0, p1, q1);
        }
        (p0, q0, p1, q1) = (p1, q1, p2, q2);
        let rest = z - a_float;
        if rest == 0.0 {
            break (p1, q1);
        }
        z = float!(1) / rest;
    };
    if p > MAX_EXACT_INTEGER {
        return Err(KalkError::Expected(
            "a numerator no larger than 2^53 - 1 in magnitude".into(),
        ));
    }
    Ok(KalkValue::Vector(vec![
        KalkValue::from(if negative { -p } else { p } as f64),
        KalkValue::from(q as f64),
    ]))
}

fn best_boundary(
    x: &KalkFloat,
    limit: i128,
    p0: i128,
    q0: i128,
    p1: i128,
    q1: i128,
) -> (i128, i128) {
    // The last full convergent and the last semiconvergent within the bound
    // are the two candidates for the closest fraction.
    let k = (limit - q0) / q1;
    let (p, q) = (p0 + k * p1, q0 + k * q1);
    use std::cmp::Ordering::*;
    let midpoint_numerator = p * q1 + p1 * q;
    let midpoint_denominator = 2 * q * q1;
    let below = p * q1 < p1 * q;
    let side = compare_with_fraction(x, midpoint_numerator, midpoint_denominator);
    if (side == Less && below)
        || (side == Greater && !below)
        || (side == Equal && (q, p) < (q1, p1))
    {
        (p, q)
    } else {
        (p1, q1)
    }
}

#[cfg(feature = "rug")]
fn compare_with_fraction(x: &KalkFloat, p: i128, q: i128) -> std::cmp::Ordering {
    x.to_rational()
        .expect("finite input")
        .cmp(&rug::Rational::from((p, q)))
}

#[cfg(not(feature = "rug"))]
fn compare_with_fraction(x: &KalkFloat, p: i128, q: i128) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let bits = x.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1_u64 << 52) - 1);
    let (mantissa, exponent) = if biased == 0 {
        (fraction, -1074)
    } else {
        (fraction | (1 << 52), biased - 1075)
    };
    let left = u128::from(mantissa) * q as u128;
    let right = p as u128;
    let shifted_compare = |a: u128, b: u128, shift: u32| {
        if a == 0 {
            return a.cmp(&b);
        }
        if shift >= a.leading_zeros() + 1 {
            Ordering::Greater
        } else {
            (a << shift).cmp(&b)
        }
    };
    if exponent >= 0 {
        shifted_compare(left, right, exponent as u32)
    } else {
        shifted_compare(right, left, (-exponent) as u32).reverse()
    }
}
