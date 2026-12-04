//! Binary64 statistical tools with explicit finite-input validation.
use super::lambert_erf::erfc;
use crate::{errors::KalkError, kalk_value::KalkValue};
use std::f64::consts::{SQRT_2, TAU};

type Value = Result<KalkValue, KalkError>;

fn error(msg: &str) -> KalkError {
    KalkError::EvaluationError(msg.into())
}
fn real(value: &KalkValue) -> Result<f64, KalkError> {
    if !matches!(value, KalkValue::Number(..)) || value.has_imaginary() || value.has_unit() {
        return Err(error("Expected a finite unitless real number"));
    }
    let x = value.to_f64();
    if !x.is_finite() {
        return Err(error("Expected a finite unitless real number"));
    }
    Ok(x)
}
fn probability(value: &KalkValue) -> Result<f64, KalkError> {
    let v = real(value)?;
    if !(0. ..=1.).contains(&v) {
        return Err(error("Probability must be from 0 to 1"));
    }
    Ok(v)
}
fn integer(value: &KalkValue, cap: u64) -> Result<u64, KalkError> {
    let x = real(value)?;
    if x < 0. || x > cap as f64 || x.fract() != 0. {
        return Err(error("Expected a bounded nonnegative integer"));
    }
    #[cfg(feature = "rug")]
    if value.to_float().fract() != 0. {
        return Err(error("Expected a bounded nonnegative integer"));
    }
    Ok(x as u64)
}
fn vector(value: KalkValue) -> Result<Vec<f64>, KalkError> {
    match value {
        KalkValue::Vector(v) if (2..=100_000).contains(&v.len()) => v.iter().map(real).collect(),
        _ => Err(error("Expected a vector with 2 through 100000 entries")),
    }
}

fn compensated(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut total: f64 = 0.;
    let mut correction: f64 = 0.;
    for x in values {
        let next = total + x;
        correction += if total.abs() >= x.abs() {
            (total - next) + x
        } else {
            (x - next) + total
        };
        total = next;
    }
    total + correction
}

pub(super) fn linregress(x: KalkValue, y: KalkValue) -> Value {
    let mut x = vector(x)?;
    let mut y = vector(y)?;
    if x.len() != y.len() {
        return Err(error("Regression requires equally sized vectors"));
    }
    let n = x.len() as f64;
    let xs = x.iter().map(|v| v.abs()).fold(0., f64::max);
    let ys = y.iter().map(|v| v.abs()).fold(0., f64::max);
    if xs == 0. {
        return Err(error("Regression requires distinct x values"));
    }
    for xi in &mut x {
        *xi /= xs;
    }
    for yi in &mut y {
        *yi /= if ys == 0. { 1. } else { ys };
    }
    let xm = compensated(x.iter().copied()) / n;
    let ym = compensated(y.iter().copied()) / n;
    let xx = compensated(x.iter().map(|xi| (xi - xm).powi(2)));
    if xx == 0. {
        return Err(error(
            "Regression requires distinct x values at working precision",
        ));
    }
    let xy = compensated(x.iter().zip(&y).map(|(xi, yi)| (xi - xm) * (yi - ym)));
    let beta = xy / xx;
    let slope = if ys <= xs {
        beta * (ys / xs)
    } else {
        (beta * ys) / xs
    };
    let intercept = (-beta).mul_add(xm, ym) * ys;
    let errors: Vec<f64> = x
        .iter()
        .zip(&y)
        .map(|(xi, yi)| (-beta).mul_add(xi - xm, yi - ym))
        .collect();
    let loss = compensated(errors.iter().map(|r| r * r));
    let total = compensated(y.iter().map(|yi| (yi - ym).powi(2)));
    let r2 = if total > 0. {
        KalkValue::from((1. - loss / total).clamp(0., 1.))
    } else {
        KalkValue::Vector(vec![])
    };
    if !slope.is_finite() || !intercept.is_finite() || errors.iter().any(|e| !(e * ys).is_finite())
    {
        return Err(error("Regression parameters exceed the numeric range"));
    }
    Ok(KalkValue::Vector(vec![
        KalkValue::from(slope),
        KalkValue::from(intercept),
        r2,
        KalkValue::Vector(
            errors
                .into_iter()
                .map(|e| KalkValue::from(e * ys))
                .collect(),
        ),
    ]))
}

fn std_cdf(x: f64) -> Result<f64, KalkError> {
    Ok(0.5 * erfc(KalkValue::from(-x / SQRT_2))?.to_f64())
}

pub(super) fn normal_pdf(x: KalkValue) -> Value {
    let x = real(&x)?;
    Ok(KalkValue::from((-0.5 * x * x).exp() / TAU.sqrt()))
}
pub(super) fn normal_cdf(x: KalkValue) -> Value {
    Ok(KalkValue::from(std_cdf(real(&x)?)?))
}
pub(super) fn normal_quantile(p: KalkValue) -> Value {
    let p = probability(&p)?;
    if p == 0. || p == 1. {
        return Err(error("Normal quantile requires 0 < p < 1"));
    }
    if p == 0.5 {
        return Ok(KalkValue::from(0));
    }
    let target = p.min(1. - p);
    let mut lo = -40.;
    let mut hi = 0.;
    for _ in 0..64 {
        let mid = (lo + hi) * 0.5;
        if std_cdf(mid)? < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Ok(KalkValue::from(
        (lo + hi) * if p < 0.5 { 0.5 } else { -0.5 },
    ))
}

fn binomial(n: KalkValue, k: KalkValue, p: KalkValue, cumulative: bool) -> Value {
    let n = integer(&n, 4096)?;
    let k = integer(&k, n)?;
    let p = probability(&p)?;
    if p == 0. {
        return Ok(KalkValue::from(if cumulative || k == 0 { 1 } else { 0 }));
    }
    if p == 1. {
        return Ok(KalkValue::from(if k == n { 1 } else { 0 }));
    }
    let lnp = p.ln();
    let lnq = (-p).ln_1p();
    let mut coeff = 0.;
    let mut logs = Vec::with_capacity(k as usize + 1);
    for j in 0..=k {
        if cumulative || j == k {
            logs.push(coeff + j as f64 * lnp + (n - j) as f64 * lnq);
        }
        if j != k {
            coeff += ((n - j) as f64 / (j + 1) as f64).ln();
        }
    }
    let peak = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let p = peak.exp() * compensated(logs.into_iter().map(|v| (v - peak).exp()));
    Ok(KalkValue::from(p.clamp(0., 1.)))
}
pub(super) fn binomial_pmf(n: KalkValue, k: KalkValue, p: KalkValue) -> Value {
    binomial(n, k, p, false)
}
pub(super) fn binomial_cdf(n: KalkValue, k: KalkValue, p: KalkValue) -> Value {
    binomial(n, k, p, true)
}

pub(super) fn seeded_uniform(seed: KalkValue, count: KalkValue) -> Value {
    let mut seed = integer(&seed, (1u64 << 53) - 1)?;
    let count = integer(&count, 10_000)?;
    Ok(KalkValue::Vector(
        (0..count)
            .map(|_| {
                seed = seed.wrapping_add(0x9e3779b97f4a7c15);
                let mut v = seed;
                v = (v ^ (v >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
                v = (v ^ (v >> 27)).wrapping_mul(0x94d049bb133111eb);
                KalkValue::from(((v ^ (v >> 31)) >> 11) as f64 * (1.0 / 9007199254740992.))
            })
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distributions_match_known_identities() {
        assert_eq!(normal_cdf(KalkValue::from(0)).unwrap().to_f64(), 0.5);
        let q = normal_quantile(KalkValue::from(0.975)).unwrap().to_f64();
        assert!((q - 1.959963984540054).abs() < 2e-8);
        let pmf = binomial_pmf(KalkValue::from(4), KalkValue::from(2), KalkValue::from(0.5))
            .unwrap()
            .to_f64();
        assert!((pmf - 0.375).abs() < 1e-14);
        let cdf = binomial_cdf(KalkValue::from(4), KalkValue::from(2), KalkValue::from(0.5))
            .unwrap()
            .to_f64();
        assert!((cdf - 0.6875).abs() < 1e-14);
        assert!(normal_quantile(KalkValue::from(1)).is_err());
    }
    #[test]
    fn seeded_is_repeatable_and_bounded() {
        let results = seeded_uniform(KalkValue::from(13), KalkValue::from(12)).unwrap();
        assert_eq!(
            results,
            seeded_uniform(KalkValue::from(13), KalkValue::from(12)).unwrap()
        );
        assert_ne!(
            results,
            seeded_uniform(KalkValue::from(14), KalkValue::from(12)).unwrap()
        );
        let KalkValue::Vector(v) = results else {
            unreachable!()
        };
        assert!(v.iter().all(|n| (0. ..1.).contains(&n.to_f64())));
    }
}
