//! Real-domain binary64 special functions with explicit convergence budgets.
use super::{binary_real, count, err, uint};
use crate::{errors::KalkError, kalk_value::KalkValue};
use std::f64::consts::PI;

pub(super) fn supports(name: &str) -> bool {
    matches!(
        name,
        "besselj" | "airyai" | "airybi" | "polygamma" | "gammainc_p" | "gammainc_q" | "betainc"
    )
}
fn finite_result(x: f64) -> Result<KalkValue, KalkError> {
    if x.is_finite() {
        Ok(KalkValue::from(x))
    } else {
        Err(err("Special function overflowed binary64"))
    }
}
fn factorial(n: usize) -> f64 {
    (1..=n).map(|k| k as f64).product()
}

fn bessel(n: usize, x: f64) -> Result<f64, KalkError> {
    let ax = x.abs();
    if ax > 1024. {
        return Err(err("Integer-order Bessel J supports |x| <= 1024"));
    }
    if ax <= 4. || ax * ax <= n as f64 {
        let mut term = (ax * 0.5).powi(n as i32) / factorial(n);
        let mut sum = term;
        for k in 1..=256 {
            term *= -(ax * 0.5).powi(2) / (k * (n + k)) as f64;
            sum += term;
            if term == 0. || term.abs() <= sum.abs() * 2e-16 {
                return Ok(if x < 0. && n % 2 == 1 { -sum } else { sum });
            }
        }
        return Err(err("Bessel J series did not converge"));
    }
    // Integer-order integral, sampled on its full periodic extension.
    let points = ((ax + n as f64 + 32.).ceil() as usize * 4).next_power_of_two();
    let mut sum = 0.;
    let mut compensation = 0.;
    for i in 0..points {
        let t = 2. * PI * i as f64 / points as f64;
        let f = (n as f64 * t - ax * t.sin()).cos();
        let delta = f - compensation;
        let next = sum + delta;
        compensation = (next - sum) - delta;
        sum = next;
    }
    Ok(sum / points as f64 * if x < 0. && n % 2 == 1 { -1. } else { 1. })
}
fn airy(x: f64, bi: bool) -> Result<f64, KalkError> {
    if !(-8. ..=100.).contains(&x) {
        return Err(err("Real Airy Ai/Bi currently supports -8 <= x <= 100"));
    }
    if x >= 6.5 {
        let z = 2. / 3. * x.powf(1.5);
        let mut term = 1.;
        let mut sum = 1.;
        let sign = if bi { 1. } else { -1. };
        for k in 1..=256 {
            let k = k as f64;
            let next = term * sign * (6. * k - 5.) * (6. * k - 1.) / (72. * k * z);
            if next.abs() >= term.abs() {
                break;
            }
            term = next;
            sum += term;
            if term.abs() <= sum.abs() * 2e-16 {
                break;
            }
        }
        let denominator = PI.sqrt() * x.sqrt().sqrt();
        return Ok(if bi {
            z.exp() / denominator * sum
        } else {
            (-z).exp() / (2. * denominator) * sum
        });
    }
    // Ai/Bi y''=xy Taylor recurrence in the two independent families.
    let (a, b) = if bi {
        (0.6149266274460007, 0.4482883573538264)
    } else {
        (0.3550280538878172, -0.2588194037928068)
    };
    let mut t0 = a;
    let mut t1 = b * x;
    let mut sum = t0 + t1;
    let cube = x * x * x;
    for k in 1..=200 {
        t0 *= cube / ((3 * k) * (3 * k - 1)) as f64;
        t1 *= cube / ((3 * k + 1) * (3 * k)) as f64;
        sum += t0 + t1;
        if t0.abs().max(t1.abs()) <= sum.abs() * 2e-16 || (t0 == 0. && t1 == 0.) {
            return Ok(sum);
        }
    }
    Err(err("Airy series did not converge"))
}
const B: [f64; 8] = [
    1. / 6.,
    -1. / 30.,
    1. / 42.,
    -1. / 30.,
    5. / 66.,
    -691. / 2730.,
    7. / 6.,
    -3617. / 510.,
];
fn poly_gamma(n: usize, mut x: f64) -> Result<f64, KalkError> {
    if !(x > 0.) {
        return Err(err("Real polygamma requires x > 0"));
    }
    let mut sum = 0.;
    let m = factorial(n);
    let sign = if n % 2 == 0 { -1. } else { 1. };
    while x < 16. {
        sum += sign * m * x.powi(-(n as i32 + 1));
        x += 1.;
    }
    if n == 0 {
        let tail: f64 = B
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let k = 2 * (i + 1);
                b * x.powi(-(k as i32)) / k as f64
            })
            .sum();
        return Ok(sum + x.ln() - 0.5 / x - tail);
    }
    let s = n + 1;
    let mut z = x.powi(1 - s as i32) / (s - 1) as f64 + 0.5 * x.powi(-(s as i32));
    for (k, b) in B.iter().copied().enumerate() {
        let k = 2 * (k + 1);
        let rising = (s..s + k - 1).map(|i| i as f64).product::<f64>();
        z += b / factorial(k) * rising * x.powi(-((s + k - 1) as i32));
    }
    Ok(sum + sign * m * z)
}

fn lgamma(x: f64) -> f64 {
    // Lanczos g=7, positive real domain, with recurrence for x < 0.5.
    let c = [
        676.5203681218851,
        -1259.1392167224028,
        771.3234287776531,
        -176.6150291621406,
        12.507343278686905,
        -0.13857109526572012,
        9.984369578019572e-6,
        1.5056327351493116e-7,
    ];
    if x < 0.5 {
        return lgamma(x + 1.) - x.ln();
    }
    let z = x - 1.;
    let t = z + 7.5;
    let a = (0..c.len()).fold(0.9999999999998099, |a, i| a + c[i] / (z + i as f64 + 1.));
    0.9189385332046727 + (z + 0.5) * t.ln() - t + a.ln()
}
fn positive_shape(x: f64) -> Result<(), KalkError> {
    if x > 0. && x <= 100000. {
        Ok(())
    } else {
        Err(err("Shape parameters must be in (0, 100000]"))
    }
}
fn stabilize(x: f64) -> f64 {
    if x.abs() < 1e-300 {
        1e-300_f64.copysign(x)
    } else {
        x
    }
}
fn probability(x: f64) -> Result<f64, KalkError> {
    if !x.is_finite() || !(-2e-9..=1. + 2e-9).contains(&x) {
        return Err(err("Special-function probability lost convergence"));
    }
    Ok(x.clamp(0., 1.))
}
fn incomplete_gamma(a: f64, x: f64) -> Result<(f64, f64), KalkError> {
    positive_shape(a)?;
    if !(0. ..=1e6).contains(&x) {
        return Err(err("Incomplete gamma requires 0 <= x <= 1000000"));
    }
    if x == 0. {
        return Ok((0., 1.));
    }
    let prefactor = (a * x.ln() - x - lgamma(a)).exp();
    if x < a + 1. {
        let mut term = 1.;
        let mut sum = 1.;
        for k in 1..=8000 {
            term *= x / (a + k as f64);
            sum += term;
            if term <= sum * 1e-15 {
                let p = probability(prefactor / a * sum)?;
                return Ok((p, 1. - p));
            }
        }
    } else {
        let mut b = x + 1. - a;
        let mut c = 1e300;
        let mut d = 1. / stabilize(b);
        let mut h = d;
        for i in 1..=8000 {
            let i = i as f64;
            let an = i * (a - i);
            b += 2.;
            d = 1. / stabilize(an * d + b);
            c = stabilize(b + an / c);
            let delta = d * c;
            h *= delta;
            if (delta - 1.).abs() <= 1e-15 {
                let q = probability(prefactor * h)?;
                return Ok((1. - q, q));
            }
        }
    }
    Err(err(
        "Incomplete gamma did not converge within its iteration limit",
    ))
}
fn beta_fraction(a: f64, b: f64, x: f64) -> Result<f64, KalkError> {
    let sum = a + b;
    let ap1 = a + 1.;
    let am1 = a - 1.;
    let mut c = 1.;
    let mut d = 1. / stabilize(1. - sum * x / ap1);
    let mut h = d;
    for m in 1..=8000 {
        let m = m as f64;
        let twice = 2. * m;
        let p = m * (b - m) * x / ((am1 + twice) * (a + twice));
        d = 1. / stabilize(1. + p * d);
        c = stabilize(1. + p / c);
        h *= d * c;
        let q = -(a + m) * (sum + m) * x / ((a + twice) * (ap1 + twice));
        d = 1. / stabilize(1. + q * d);
        c = stabilize(1. + q / c);
        let delta = d * c;
        h *= delta;
        if (delta - 1.).abs() <= 1e-15 {
            return Ok(h);
        }
    }
    Err(err(
        "Incomplete beta did not converge within its iteration limit",
    ))
}
fn incomplete_beta(a: f64, b: f64, x: f64) -> Result<f64, KalkError> {
    positive_shape(a)?;
    positive_shape(b)?;
    if !(0. ..=1.).contains(&x) {
        return Err(err("Incomplete beta requires 0 <= x <= 1"));
    }
    if x == 0. || x == 1. {
        return Ok(x);
    }
    let prefactor = (lgamma(a + b) - lgamma(a) - lgamma(b) + a * x.ln() + b * (-x).ln_1p()).exp();
    if x < (a + 1.) / (a + b + 2.) {
        probability(prefactor * beta_fraction(a, b, x)? / a)
    } else {
        probability(1. - prefactor * beta_fraction(b, a, 1. - x)? / b)
    }
}

pub(super) fn call(name: &str, values: &[KalkValue]) -> Result<KalkValue, KalkError> {
    let x = match (name, values) {
        ("besselj", [n, x]) => bessel(uint(n, 0, 128)?, binary_real(x)?)?,
        ("airyai" | "airybi", [x]) => airy(binary_real(x)?, name == "airybi")?,
        ("polygamma", [n, x]) => poly_gamma(uint(n, 0, 8)?, binary_real(x)?)?,
        ("gammainc_p" | "gammainc_q", [a, x]) => {
            let (p, q) = incomplete_gamma(binary_real(a)?, binary_real(x)?)?;
            if name == "gammainc_p" {
                p
            } else {
                q
            }
        }
        ("betainc", [a, b, x]) => {
            incomplete_beta(binary_real(a)?, binary_real(b)?, binary_real(x)?)?
        }
        _ => {
            return Err(count(
                name,
                match name {
                    "airyai" | "airybi" => 1,
                    "betainc" => 3,
                    _ => 2,
                },
                values.len(),
            ))
        }
    };
    finite_result(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: f64, b: f64, eps: f64) {
        assert!((a - b).abs() <= eps, "{} != {}", a, b);
    }
    #[test]
    fn identities_and_reference_values() {
        near(bessel(0, 0.).unwrap(), 1., 0.);
        near(bessel(1, 1.).unwrap(), 0.4400505857449335, 1e-14);
        near(bessel(0, 10.).unwrap(), -0.2459357644513483, 1e-13);
        near(airy(0., false).unwrap(), 0.3550280538878172, 0.);
        near(airy(3., true).unwrap(), 14.03732896373023, 1e-12);
        near(airy(-5., false).unwrap(), 0.3507610090241143, 1e-11);
        near(poly_gamma(0, 1.).unwrap(), -0.5772156649015329, 1e-13);
        near(poly_gamma(1, 1.).unwrap(), PI * PI / 6., 1e-13);
        let (p, q) = incomplete_gamma(1., 2.).unwrap();
        near(p, 1. - (-2.0_f64).exp(), 1e-14);
        near(p + q, 1., 1e-15);
        near(incomplete_beta(2., 2., 0.25).unwrap(), 0.15625, 1e-13);
    }
}
