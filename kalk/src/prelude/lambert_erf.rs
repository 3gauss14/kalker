use crate::{
    as_number_or_return,
    errors::KalkError,
    float,
    kalk_value::{KalkFloat, KalkValue},
    primitive,
};
#[cfg(not(feature = "rug"))]
use std::f64::consts::PI;
use std::f64::consts::{E, TAU};
use std::ops::{Add, Div, Mul, Neg, Sub};

fn dimensionless(x: KalkValue) -> Result<(KalkFloat, KalkFloat), KalkError> {
    let (real, imaginary, unit) = as_number_or_return!(x);
    if unit.is_some() {
        return Err(KalkError::InvalidUnit);
    }
    Ok((real, imaginary))
}

fn real_input(x: KalkValue) -> Result<KalkFloat, KalkError> {
    let (real, imaginary) = dimensionless(x)?;
    if imaginary != 0.0 {
        return Err(KalkError::ExpectedReal);
    }
    if real.is_nan() {
        return Err(KalkError::Expected("a real number other than NaN".into()));
    }
    Ok(real)
}

pub fn lambertw(x: KalkValue) -> Result<KalkValue, KalkError> {
    lambertw_branch(x, KalkValue::from(0.0))
}

pub fn lambertw_branch(x: KalkValue, branch: KalkValue) -> Result<KalkValue, KalkError> {
    let (real, imaginary) = dimensionless(x)?;
    let branch = real_input(branch)?;
    if !branch.is_finite() || branch < -1024.0 || branch > 1024.0 || branch.clone().fract() != 0.0 {
        return Err(KalkError::Expected(
            "an integer branch from -1024 to 1024".into(),
        ));
    }
    let k = primitive!(branch) as i32;
    let z = C::new(primitive!(real), primitive!(imaginary));
    if !z.re.is_finite()
        || !z.im.is_finite()
        || (z.re == 0.0 && real != 0.0)
        || (z.im == 0.0 && imaginary != 0.0)
    {
        return Err(KalkError::Expected(
            "a finite argument representable in binary64".into(),
        ));
    }

    if z.im == 0.0 && (k == 0 || (k == -1 && z.re < 0.0)) {
        let distance = shifted_e_times(z.re);
        if distance >= 0.0 {
            return Ok(KalkValue::from(real_lambertw(z.re, k)));
        }
        // On the upper lip of the real cut the two adjacent branches
        // are conjugate here. Use the expansion directly because the
        // logarithmic residual is ill-conditioned at the branch point.
        if distance > -2.0e-7 {
            let p = C::new(
                0.0,
                (-2.0 * distance).sqrt() * if k == 0 { 1.0 } else { -1.0 },
            );
            let one = C::from(1.0);
            let w = -one
                + p * (one
                    + p * (C::from(-1.0 / 3.0)
                        + p * (C::from(11.0 / 72.0) - p * C::from(43.0 / 540.0))));
            return Ok(KalkValue::Number(float!(w.re), float!(w.im), None));
        }
    }
    if z == C::from(0.0) {
        return Err(KalkError::EvaluationError(
            "only the principal Lambert W branch is defined at zero".into(),
        ));
    }
    let w = complex_lambertw(z, k).ok_or_else(|| {
        KalkError::EvaluationError("Lambert W did not converge on the requested branch".into())
    })?;
    Ok(KalkValue::Number(float!(w.re), float!(w.im), None))
}

// The low part of e makes e*x + 1 accurate close to the branch point,
// where losing this difference would amplify rounding in the square root.
fn shifted_e_times(x: f64) -> f64 {
    const E_LO: f64 = 1.4456468917292502e-16;
    x.mul_add(E, 1.0) + x * E_LO
}

fn real_lambertw(x: f64, k: i32) -> f64 {
    let distance = shifted_e_times(x);
    if distance < 2.0e-7 {
        let p = (2.0 * distance).sqrt() * if k == 0 { 1.0 } else { -1.0 };
        return -1.0 + p * (1.0 + p * (-1.0 / 3.0 + p * (11.0 / 72.0 - p * 43.0 / 540.0)));
    }
    if k == 0 && x.abs() < 1e-12 {
        return x * (1.0 - x);
    }

    let (mut lo, mut hi, target) = if k == -1 {
        let log_x = (-x).ln();
        (2.0 * log_x - 2.0, -1.0, log_x)
    } else if x < 0.0 {
        (-1.0, 0.0, x)
    } else {
        (0.0, 1.0 + x.max(1.0).ln(), x.ln())
    };
    for _ in 0..128 {
        let mid = 0.5 * (lo + hi);
        if mid == lo || mid == hi {
            return mid;
        }
        let value = if k == -1 {
            mid + (-mid).ln()
        } else if x < 0.0 {
            mid * mid.exp()
        } else {
            mid + mid.ln()
        };
        if value == target {
            return mid;
        }
        if value < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

// Compute the branches of W using w + Log(w) = Log(z) + 2*pi*i*k.
// Iterating in log space avoids under/overflow in w*exp(w) for extreme z and k;
// the same equation is used to validate the branch, not merely w*exp(w) == z.
fn complex_lambertw(z: C, k: i32) -> Option<C> {
    if k == 0 && z.abs() < f64::EPSILON {
        return Some(z);
    }
    let t = z.log() + C::new(0.0, TAU * f64::from(k));
    let one = C::from(1.0);
    let branch_distance = C::new(shifted_e_times(z.re), E * z.im);
    let mut seeds = Vec::with_capacity(10);

    // DLMF 4.13: Puiseux expansion at the square-root branch point.
    if branch_distance.abs() < 1.1 && (k == 0 || k == if z.im >= 0.0 { -1 } else { 1 }) {
        let mut p = (branch_distance * C::from(2.0)).sqrt();
        if k != 0 {
            p = -p;
        }
        seeds.push(
            -one + p
                * (one
                    + p * (C::from(-1.0 / 3.0)
                        + p * (C::from(11.0 / 72.0) - p * C::from(43.0 / 540.0)))),
        );
    }
    if k == 0 && z.abs() < 3.0 {
        if z.abs() < 0.5 {
            seeds.push(z - z * z + C::from(1.5) * z * z * z);
        }
        if z != -one {
            seeds.push((one + z).log());
        }
    }
    if t != C::from(0.0) {
        let l = t.log();
        // DLMF 4.13.10: first terms of the large-argument / large-branch expansion.
        seeds.push(t - l + l / t);
        seeds.push(t - l);
    }
    if k == 0 {
        seeds.extend([1.0, 0.01, -0.3, -1.0].iter().map(|&re| C::new(re, t.im)));
        seeds.push(z);
    }

    seeds.into_iter().find_map(|seed| iterate_w(seed, t))
}

fn iterate_w(mut w: C, t: C) -> Option<C> {
    let zero = C::from(0.0);
    let one = C::from(1.0);
    let tolerance = 8.0 * f64::EPSILON * (1.0 + t.abs());
    for _ in 0..80 {
        if w == zero || w == -one {
            return None;
        }
        let residual = w + w.log() - t;
        let error = residual.abs();
        if error <= tolerance {
            return Some(w);
        }
        let mut step = residual * (w / (one + w));
        let next = (0..20).find_map(|_| {
            let candidate = w - step;
            step = step * C::from(0.5);
            if candidate != zero && (candidate + candidate.log() - t).abs() < error {
                Some(candidate)
            } else {
                None
            }
        });
        w = next?;
    }
    None
}

#[derive(Clone, Copy, PartialEq)]
struct C {
    re: f64,
    im: f64,
}

impl C {
    fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }

    fn log(self) -> Self {
        let a = self.re.abs();
        let b = self.im.abs();
        let large = a.max(b);
        let small = a.min(b);
        // Keep log|z| finite even when the magnitude itself is unrepresentable.
        let log_mag = if large == 0.0 {
            f64::NEG_INFINITY
        } else {
            large.ln() + 0.5 * (small / large).powi(2).ln_1p()
        };
        Self::new(log_mag, self.im.atan2(self.re))
    }

    fn sqrt(self) -> Self {
        let radius = self.abs().sqrt();
        let theta = 0.5 * self.im.atan2(self.re);
        let (sin, cos) = theta.sin_cos();
        Self::new(radius * cos, radius * sin)
    }
}

impl From<f64> for C {
    fn from(x: f64) -> Self {
        Self::new(x, 0.0)
    }
}

impl Add for C {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.re + rhs.re, self.im + rhs.im)
    }
}

impl Sub for C {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.re - rhs.re, self.im - rhs.im)
    }
}

impl Mul for C {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self {
        Self::new(
            self.re * rhs.re - self.im * rhs.im,
            self.im * rhs.re + self.re * rhs.im,
        )
    }
}

impl Div for C {
    type Output = Self;
    fn div(self, rhs: Self) -> Self {
        let scale = rhs.re.abs().max(rhs.im.abs());
        let a = rhs.re / scale;
        let b = rhs.im / scale;
        let denominator = a * a + b * b;
        let x = self.re / scale;
        let y = self.im / scale;
        Self::new((x * a + y * b) / denominator, (y * a - x * b) / denominator)
    }
}

impl Neg for C {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.re, -self.im)
    }
}

pub fn erf(x: KalkValue) -> Result<KalkValue, KalkError> {
    let real = real_input(x)?;
    #[cfg(feature = "rug")]
    let y = real.erf();
    #[cfg(not(feature = "rug"))]
    let y = erf64(real);
    Ok(KalkValue::Number(y, float!(0), None))
}

pub fn erfc(x: KalkValue) -> Result<KalkValue, KalkError> {
    let real = real_input(x)?;
    #[cfg(feature = "rug")]
    let y = real.erfc();
    #[cfg(not(feature = "rug"))]
    let y = erfc64(real);
    Ok(KalkValue::Number(y, float!(0), None))
}

pub fn erfinv(x: KalkValue) -> Result<KalkValue, KalkError> {
    let real = real_input(x)?;
    if real <= -1.0 || real >= 1.0 {
        return Err(KalkError::EvaluationError(
            "erfinv requires -1 < x < 1".into(),
        ));
    }

    #[cfg(not(feature = "rug"))]
    let result = inverse_erf64(real);
    #[cfg(feature = "rug")]
    let result = inverse_erf_rug(real);
    Ok(KalkValue::Number(result, float!(0), None))
}

#[cfg(not(feature = "rug"))]
fn erf64(x: f64) -> f64 {
    let a = x.abs();
    let value = if a < 1.5f64.sqrt() {
        erf_small(a)
    } else {
        1.0 - erfc_positive(a)
    };
    value.copysign(x)
}

#[cfg(not(feature = "rug"))]
fn erfc64(x: f64) -> f64 {
    if x < 0.0 {
        2.0 - erfc_positive(-x)
    } else {
        erfc_positive(x)
    }
}

#[cfg(not(feature = "rug"))]
fn erf_small(x: f64) -> f64 {
    // Regularized lower incomplete gamma P(1/2, x^2) (DLMF 8.7.1).
    let xx = x * x;
    let mut term = 2.0;
    let mut sum = term;
    for n in 1..=64 {
        term *= xx / (0.5 + f64::from(n));
        sum += term;
        if term <= sum * f64::EPSILON {
            break;
        }
    }
    sum * (-xx).exp() / PI.sqrt() * x
}

#[cfg(not(feature = "rug"))]
fn erfc_positive(x: f64) -> f64 {
    if x < 1.5f64.sqrt() {
        return 1.0 - erf_small(x);
    }
    if x >= 28.0 {
        return 0.0;
    }

    // Upper incomplete gamma Q(1/2, x^2), evaluated with the modified Lentz
    // method using the continued fraction in DLMF 8.9.2.
    let xx = x * x;
    let mut b = xx + 0.5;
    let mut c = 1.0e300;
    let mut d = 1.0 / b;
    let mut h = d;
    for n in 1..=256 {
        let k = f64::from(n);
        let a = -k * (k - 0.5);
        b += 2.0;
        d = 1.0 / (a * d + b);
        c = b + a / c;
        let delta = c * d;
        h *= delta;
        if (delta - 1.0).abs() <= 2.0 * f64::EPSILON {
            break;
        }
    }
    if x < 26.0 {
        (-xx).exp() * ((x / PI.sqrt()) * h)
    } else {
        // Combine the exponents before exp so subnormal tails don't underflow early.
        (-xx + ((x / PI.sqrt()) * h).ln()).exp()
    }
}

#[cfg(not(feature = "rug"))]
fn inverse_erf64(x: f64) -> f64 {
    // erfinv(x) = sqrt(pi)/2*x + O(x^3). Near zero the cubic is
    // below binary64 rounding error, including for subnormals.
    if x.abs() < 1e-8 {
        return x * 0.886226925452758;
    }
    // Invert the complement near |x|=1 so erf rounding does not flatten the tail.
    let a = x.abs();
    let use_erfc = a > 0.5;
    let mut lo = 0.0;
    let mut hi = if use_erfc { 8.0 } else { 2.0 * a };
    for _ in 0..64 {
        let mid = (lo + hi) * 0.5;
        if mid == lo || mid == hi {
            break;
        }
        let above = if use_erfc {
            erfc_positive(mid) < 1.0 - a
        } else {
            erf_small(mid) > a
        };
        if above {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    ((lo + hi) * 0.5).copysign(x)
}

#[cfg(feature = "rug")]
fn inverse_erf_rug(x: rug::Float) -> rug::Float {
    let negative = x < 0.0;
    let a = x.abs();
    let precision = a.prec();
    let mut lo = rug::Float::with_val(precision, 0);
    let use_erfc = a > 0.5;
    let target: rug::Float = if use_erfc {
        1.0f64 - a.clone()
    } else {
        a.clone()
    };
    let mut hi = if use_erfc {
        let mut hi = rug::Float::with_val(precision, 1);
        while hi.clone().erfc() > target {
            hi *= 2;
        }
        hi
    } else {
        a * 2
    };

    for _ in 0..precision.saturating_add(5) {
        let mid = (lo.clone() + hi.clone()) * 0.5f64;
        if mid == lo || mid == hi {
            break;
        }
        let above = if use_erfc {
            mid.clone().erfc() < target
        } else {
            mid.clone().erf() > target
        };
        if above {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let result = (lo + hi) * 0.5f64;
    if negative {
        -result
    } else {
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::float;

    fn known_lambert(re: f64, im: f64, branch: i32, want: (f64, f64)) {
        let z = KalkValue::Number(float!(re), float!(im), None);
        let got = lambertw_branch(z, KalkValue::from(f64::from(branch))).unwrap();
        assert!((got.to_f64() - want.0).abs() < 5e-13, "{:?}", got);
        assert!((got.imaginary_to_f64() - want.1).abs() < 5e-13, "{:?}", got);
    }

    #[test]
    fn lambert_real_and_complex_branches() {
        known_lambert(-0.1, 0.0, 0, (-0.11183255915896297, 0.0));
        known_lambert(-0.1, 0.0, -1, (-3.577152063957297, 0.0));
        known_lambert(0.0, 1.0, 0, (0.3746990207371175, 0.5764127230314353));
        known_lambert(0.0, 1.0, 1, (-1.8342717004078808, 5.985834988966547));
        known_lambert(0.0, 1.0, -1, (-1.089648913877781, -2.766362603273869));
        known_lambert(-1.0, 0.0, 0, (-0.3181315052047641, 1.3372357014306895));
        known_lambert(-1.0, 0.0, -1, (-0.3181315052047641, -1.3372357014306895));
        known_lambert(
            -1.0 / std::f64::consts::E,
            0.0,
            0,
            (-1.0, 8.220079714836618e-9),
        );
    }

    #[test]
    fn lambert_principal_and_invalid_branch() {
        assert_eq!(lambertw(KalkValue::from(0.0)).unwrap().to_f64(), 0.0);
        assert!(
            (lambertw(KalkValue::from(std::f64::consts::E))
                .unwrap()
                .to_f64()
                - 1.0)
                .abs()
                < 1e-14
        );
        assert!(lambertw_branch(KalkValue::from(0.0), KalkValue::from(-1.0)).is_err());
        assert!(lambertw_branch(KalkValue::from(1.0), KalkValue::from(0.5)).is_err());
    }

    #[test]
    fn lambert_keeps_accuracy_near_the_branch_point() {
        let branch_point = -1.0 / std::f64::consts::E;
        known_lambert(
            branch_point,
            1e-12,
            0,
            (-0.999998351288975, 1.6487297043207215e-6),
        );
        let next = f64::from_bits(branch_point.to_bits() - 1);
        known_lambert(next, 0.0, -1, (-1.0000000153042543, 0.0));
    }

    #[test]
    fn lambert_large_arguments_and_branch_indices() {
        let w = lambertw(KalkValue::from(1e300)).unwrap().to_f64();
        assert!((w - 684.2472086297608).abs() < 5e-12);
        let z = KalkValue::Number(float!(2.0), float!(3.0), None);
        let w = lambertw_branch(z, KalkValue::from(1024.0)).unwrap();
        assert!((w.to_f64() + 7.486783295196996).abs() < 3e-11);
        assert!((w.imaginary_to_f64() - 6433.392588210894).abs() < 3e-11);
        assert!(lambertw_branch(KalkValue::from(1.0), KalkValue::from(1025.0)).is_err());
    }

    #[test]
    fn error_functions_use_stable_tails() {
        assert_eq!(erf(KalkValue::from(0.0)).unwrap().to_f64(), 0.0);
        assert!((erf(KalkValue::from(1.0)).unwrap().to_f64() - 0.8427007929497149).abs() < 5e-15);
        let tail = erfc(KalkValue::from(10.0)).unwrap().to_f64();
        assert!((tail / 2.088487583762545e-45 - 1.0).abs() < 3e-14);
        assert!(
            (erfinv(KalkValue::from(-0.9)).unwrap().to_f64() + 1.1630871536766743).abs() < 1e-13
        );
        assert!(erfinv(KalkValue::from(1.0)).is_err());
        assert!(erf(KalkValue::Number(float!(1.0), float!(1.0), None)).is_err());
    }

    #[test]
    fn erfinv_round_trips_near_the_endpoints() {
        let y = 1.0 - 4.0 * f64::EPSILON;
        let x = erfinv(KalkValue::from(y)).unwrap();
        let complement = erfc(x).unwrap().to_f64();
        assert!((complement / (1.0 - y) - 1.0).abs() < 5e-13);
        let y = 1e-200;
        let x = erfinv(KalkValue::from(y)).unwrap();
        assert!((erf(x).unwrap().to_f64() / y - 1.0).abs() < 5e-14);
    }
}
