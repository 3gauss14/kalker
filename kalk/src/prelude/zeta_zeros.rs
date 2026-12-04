use std::f64::consts::PI;

use super::zeta::zeta;
use crate::{as_number_or_return, errors::KalkError, float, kalk_value::KalkValue, primitive};

// Left endpoints in quarters for the first 42 positive ordinates.
// These brackets are indexed against the Odlyzko table of zeta zeros;
// the function refines the zero using zeta rather than returning a table value.
// https://www-users.cse.umn.edu/~odlyzko/zeta_tables/
const BRACKETS: [u16; 42] = [
    56, 84, 100, 121, 131, 150, 163, 173, 192, 199, 211, 225, 237, 243, 260, 268, 278, 288, 302,
    308, 317, 331, 338, 349, 355, 369, 378, 383, 395, 405, 414, 421, 428, 444, 447, 457, 464, 475,
    485, 491, 497, 510,
];

fn on_critical_line(t: f64) -> Result<KalkValue, KalkError> {
    zeta(KalkValue::Number(float!(0.5), float!(t), None))
}

fn hardy(t: f64) -> Result<f64, KalkError> {
    // Re(e^(i theta) zeta(1/2+it)), using the Riemann–Siegel theta expansion.
    // The bracket table only uses t >= 14, away from the small-t regime.
    let inv = 1.0 / t;
    let q = inv * inv;
    let theta = 0.5 * t * ((t / (2.0 * PI)).ln() - 1.0) - PI / 8.0
        + inv * (1.0 / 48.0 + q * (7.0 / 5760.0 + q * (31.0 / 80640.0 + q * 127.0 / 430080.0)));
    let (sin, cos) = theta.sin_cos();
    let value = on_critical_line(t)?;
    Ok(cos * value.to_f64() - sin * value.imaginary_to_f64())
}

pub fn zetazero(value: KalkValue) -> Result<KalkValue, KalkError> {
    let (re, im, unit) = as_number_or_return!(value);
    let len = BRACKETS.len() as f64;
    if unit.is_some()
        || im != 0.0
        || !re.is_finite()
        || re < 1.0
        || re > len
        || re.clone().floor() != re
    {
        return Err(KalkError::Expected(format!(
            "an integer zero index from 1 to {}",
            BRACKETS.len()
        )));
    }
    let index = primitive!(re) as usize - 1;
    let mut lo = f64::from(BRACKETS[index]) * 0.25;
    let mut hi = lo + 0.25;
    let mut flo = hardy(lo)?;
    let fhi = hardy(hi)?;
    if !flo.is_finite() || !fhi.is_finite() || flo.is_sign_negative() == fhi.is_sign_negative() {
        return Err(KalkError::EvaluationError(
            "could not bracket zeta zero".into(),
        ));
    }
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        let fm = hardy(mid)?;
        if fm.is_sign_negative() == flo.is_sign_negative() {
            lo = mid;
            flo = fm;
        } else {
            hi = mid;
        }
    }
    let ordinate = 0.5 * (lo + hi);
    let residual = on_critical_line(ordinate)?;
    let residual_size = residual.to_f64().hypot(residual.imaginary_to_f64());
    if !residual_size.is_finite() || residual_size > 1e-8 {
        return Err(KalkError::EvaluationError(
            "zeta zero failed the residual check".into(),
        ));
    }
    Ok(KalkValue::Number(float!(0.5), float!(ordinate), None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_zeta_zeros() {
        for (n, expected) in [
            (1.0, 14.134725141734695),
            (2.0, 21.022039638771555),
            (20.0, 77.14484006887481),
            (42.0, 127.5166838795965),
        ] {
            let zero = zetazero(KalkValue::from(n)).unwrap();
            assert_eq!(zero.to_f64(), 0.5);
            assert!((zero.imaginary_to_f64() - expected).abs() < 1e-10);
        }
    }

    #[test]
    fn rejects_invalid_index() {
        for n in [0.0, 1.5, 43.0, f64::INFINITY] {
            assert!(zetazero(KalkValue::from(n)).is_err());
        }
    }
}
