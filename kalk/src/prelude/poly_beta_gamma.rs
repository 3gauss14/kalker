use crate::{as_number_or_return, errors::KalkError, float, kalk_value::KalkValue, primitive};
use std::f64::consts::PI;
use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, PartialEq)]
struct C(f64, f64);

impl C {
    const ZERO: Self = Self(0.0, 0.0);
    const ONE: Self = Self(1.0, 0.0);

    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }

    fn scale(self, factor: f64) -> Self {
        Self(self.0 * factor, self.1 * factor)
    }

    fn div(self, rhs: Self) -> Self {
        // Scale the divisor before forming its norm to avoid squaring huge or tiny values.
        let scale = rhs.0.abs().max(rhs.1.abs());
        let a = rhs.0 / scale;
        let b = rhs.1 / scale;
        let squared = a * a + b * b;
        Self(
            ((self.0 * a + self.1 * b) / squared) / scale,
            ((self.1 * a - self.0 * b) / squared) / scale,
        )
    }

    fn ln(self) -> Self {
        let (a, b) = (self.0.abs(), self.1.abs());
        let large = a.max(b);
        let small = a.min(b);
        // The components can be finite even when their norm exceeds binary64.
        let log_norm = if large == 0.0 {
            f64::NEG_INFINITY
        } else {
            large.ln() + 0.5 * (small / large).powi(2).ln_1p()
        };
        Self(log_norm, self.1.atan2(self.0))
    }

    fn ln_one_minus(self) -> Self {
        if self.abs() < 0.25 {
            // log|1-z| = log1p(-2x+x²+y²)/2, even if 1-x rounds to 1.
            let (x, y) = (self.0, self.1);
            Self(0.5 * (x * (x - 2.0) + y * y).ln_1p(), (-y).atan2(1.0 - x))
        } else {
            (Self::ONE - self).ln()
        }
    }

    fn exp(self) -> Self {
        Self(self.1.cos(), self.1.sin()).scale(self.0.exp())
    }

    fn sin(self) -> Self {
        Self(self.0.sin() * self.1.cosh(), self.0.cos() * self.1.sinh())
    }
}

impl Add for C {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0, self.1 + rhs.1)
    }
}

impl Sub for C {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0, self.1 - rhs.1)
    }
}

impl Mul for C {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self {
        Self(
            self.0 * rhs.0 - self.1 * rhs.1,
            self.0 * rhs.1 + self.1 * rhs.0,
        )
    }
}

impl Neg for C {
    type Output = Self;
    fn neg(self) -> Self {
        Self(-self.0, -self.1)
    }
}

fn range_error(message: &str) -> KalkError {
    KalkError::EvaluationError(message.into())
}

fn number(value: KalkValue) -> Result<(C, bool), KalkError> {
    let (re, im, unit) = as_number_or_return!(value);
    if unit.is_some() {
        return Err(KalkError::InvalidUnit);
    }
    if !re.is_finite() || !im.is_finite() {
        return Err(KalkError::Expected("a finite number".into()));
    }
    let value = C(primitive!(re), primitive!(im));
    if !value.0.is_finite()
        || !value.1.is_finite()
        || (value.0 == 0.0 && re != 0.0)
        || (value.1 == 0.0 && im != 0.0)
    {
        return Err(range_error("argument outside binary64 range"));
    }
    let is_integer = im == 0.0 && re.fract() == 0.0;
    Ok((value, is_integer))
}

fn into_value(z: C) -> Result<KalkValue, KalkError> {
    if !z.0.is_finite() || !z.1.is_finite() {
        return Err(range_error("result outside binary64 range"));
    }
    Ok(KalkValue::Number(float!(z.0), float!(z.1), None))
}

// DLMF 5.11.1. Shift right before Stirling's expansion. Summing principal
// logs in the recurrence preserves the analytic log-gamma branch rather
// than taking the principal log of the final Gamma value.
fn log_gamma_inner(mut z: C) -> C {
    const STIRLING: [f64; 10] = [
        1.0 / 12.0,
        -1.0 / 360.0,
        1.0 / 1260.0,
        -1.0 / 1680.0,
        1.0 / 1188.0,
        -691.0 / 360360.0,
        1.0 / 156.0,
        -3617.0 / 122400.0,
        43867.0 / 244188.0,
        -174611.0 / 125400.0,
    ];
    let mut shift = C::ZERO;
    while z.0 < 16.0 {
        shift = shift + z.ln();
        z = z + C::ONE;
    }
    let inv = C::ONE.div(z);
    let inv_sq = inv * inv;
    let mut correction = C::ZERO;
    for coefficient in STIRLING.iter().rev() {
        correction = correction * inv_sq + C(*coefficient, 0.0);
    }
    (z - C(0.5, 0.0)) * z.ln() - z + C(0.5 * (2.0 * PI).ln(), 0.0) + inv * correction - shift
}

pub fn loggamma(value: KalkValue) -> Result<KalkValue, KalkError> {
    let (z, is_integer) = number(value)?;
    if z.1 == 0.0 && z.0 <= 0.0 && z.0.fract() == 0.0 {
        return Err(range_error(if is_integer {
            "loggamma has poles at non-positive integers"
        } else {
            "argument too close to a loggamma pole at binary64 precision"
        }));
    }
    if z.0 < -128.0 || z.abs() > 1e6 {
        return Err(range_error(
            "loggamma requires Re(z) >= -128 and |z| <= 1000000",
        ));
    }
    if is_integer && (z == C::ONE || z == C(2.0, 0.0)) {
        return into_value(C::ZERO);
    }
    into_value(log_gamma_inner(z))
}

// Euler's transformation of the alternating series; halving differences
// as we form them avoids large intermediate binomial coefficients.
fn alternating(s: C, step: usize) -> C {
    const TERMS: usize = 160;
    let mut row = [C::ZERO; TERMS];
    for (index, value) in row.iter_mut().enumerate() {
        *value = (-s.scale(((1 + step * index) as f64).ln())).exp();
    }
    let mut sum = C::ZERO;
    for len in (1..=TERMS).rev() {
        sum = sum + row[0].scale(0.5);
        for i in 0..len - 1 {
            row[i] = (row[i] - row[i + 1]).scale(0.5);
        }
    }
    sum
}

fn check_order(s: C) -> Result<(), KalkError> {
    if s.0 < -128.0 || s.1.abs() > 64.0 {
        Err(range_error(
            "order requires Re(s) >= -128 and |Im(s)| <= 64",
        ))
    } else {
        Ok(())
    }
}

fn beta_inner(s: C, is_integer: bool) -> Result<C, KalkError> {
    check_order(s)?;
    if s.0 >= 0.0 {
        return Ok(alternating(s, 2));
    }

    let denominator = (s + C::ONE).scale(0.5);
    if denominator.1 == 0.0 && denominator.0 <= 0.0 && denominator.0.fract() == 0.0 {
        return if is_integer {
            Ok(C::ZERO)
        } else {
            Err(range_error(
                "argument too close to a beta zero at binary64 precision",
            ))
        };
    }

    // Completed L-function: Λ(s) = (4/π)^((s+1)/2) Γ((s+1)/2) β(s),
    // with Λ(s) = Λ(1-s) for the real odd character modulo 4.
    let scale = ((C(0.5, 0.0) - s).scale((4.0 / PI).ln()) + log_gamma_inner(C::ONE - s.scale(0.5))
        - log_gamma_inner(denominator))
    .exp();
    let value = scale * alternating(C::ONE - s, 2);
    // For real s, avoid a false imaginary component from exp(i*k*π).
    Ok(if s.1 == 0.0 { C(value.0, 0.0) } else { value })
}

pub fn beta_dirichlet(value: KalkValue) -> Result<KalkValue, KalkError> {
    let (s, is_integer) = number(value)?;
    into_value(beta_inner(s, is_integer)?)
}

fn eta(s: C, is_integer: bool) -> Result<C, KalkError> {
    check_order(s)?;
    if s.0 >= -1.0 {
        return Ok(alternating(s, 1));
    }
    if is_integer && s.0 % 2.0 == 0.0 {
        return Ok(C::ZERO);
    }
    let reflected = number(super::zeta::zeta(into_value(C::ONE - s)?)?)?.0;
    // ζ(s) = (2π)^s sin(π s/2) Γ(1-s) ζ(1-s)/π.
    let value = (C::ONE - ((C::ONE - s).scale(2.0f64.ln())).exp())
        * (s.scale((2.0 * PI).ln()) + log_gamma_inner(C::ONE - s)).exp()
        * s.scale(PI / 2.0).sin()
        * reflected.scale(1.0 / PI);
    Ok(if s.1 == 0.0 { C(value.0, 0.0) } else { value })
}

// Principal dilogarithm via DLMF 25.12.4 and 25.12.6 and the expansion
// Li₂(1-e^-w) = sum B_n w^(n+1)/(n+1)! inside |w| < 2π.
fn dilog(z: C, may_invert: bool) -> C {
    let zeta_two = C(PI * PI / 6.0, 0.0);
    if z == C::ZERO {
        return C::ZERO;
    }
    if z == C::ONE {
        return zeta_two;
    }
    if may_invert && z.abs() > 1.0 {
        // The value on the cut is the limit from below (negative imaginary part).
        let log = C(-z.0, if z.1 == 0.0 { 0.0 } else { -z.1 }).ln();
        return -zeta_two - (log * log).scale(0.5) - dilog(C::ONE.div(z), false);
    }
    let complement = C::ONE - z;
    if complement.abs() < 0.5 {
        return zeta_two - z.ln() * complement.ln() - dilog(complement, false);
    }
    if z.abs() < 0.125 {
        return polylog_series(C(2.0, 0.0), z);
    }
    const COEFFICIENTS: [f64; 12] = [
        2.7777777777777778e-2,
        -2.7777777777777778e-4,
        4.724111866969010e-6,
        -9.185773074661964e-8,
        1.897886998897100e-9,
        -4.064761645144226e-11,
        8.921691020456453e-13,
        -1.993929586072108e-14,
        4.518980029619918e-16,
        -1.035651761218125e-17,
        2.395218621026187e-19,
        -5.581785874325009e-21,
    ];
    let w = -complement.ln();
    let w2 = w * w;
    let mut correction = C::ZERO;
    for coefficient in COEFFICIENTS.iter().rev() {
        correction = correction * w2 + C(*coefficient, 0.0);
    }
    w - w2.scale(0.25) + w * w2 * correction
}

fn polylog_series(s: C, z: C) -> C {
    let radius = z.abs();
    let mut sum = C::ZERO;
    let mut compensation = C::ZERO;
    let mut power = z;
    for n in 1..=10000 {
        let term = power * (-s.scale((n as f64).ln())).exp();
        let delta = term - compensation;
        let next = sum + delta;
        compensation = (next - sum) - delta;
        sum = next;
        // Re(s) >= -1, so the ratio bound for the tail is r*(1+1/n).
        let bound = radius * (1.0 + 1.0 / n as f64);
        if bound < 1.0 && term.abs() * bound < (1.0 - bound) * 2e-16 * sum.abs() {
            break;
        }
        power = power * z;
    }
    sum
}

pub fn polylog(order: KalkValue, argument: KalkValue) -> Result<KalkValue, KalkError> {
    let (s, is_integer) = number(order.clone())?;
    let (z, exact_integer_argument) = number(argument)?;
    if z == C::ZERO {
        return into_value(C::ZERO);
    }
    if is_integer && s == C(2.0, 0.0) {
        if z.abs() > 1e150 {
            return Err(range_error("dilogarithm requires |z| <= 1e150"));
        }
        if z == C::ONE && !exact_integer_argument {
            return Err(range_error("argument too close to 1 at binary64 precision"));
        }
        return into_value(dilog(z, true));
    }
    if is_integer && s == C::ONE {
        if z == C::ONE {
            return Err(range_error("polylog(1, z) is singular at z = 1"));
        }
        return into_value(-z.ln_one_minus());
    }
    if is_integer && s == C::ZERO {
        if z == C::ONE {
            return Err(range_error("polylog(0, z) is singular at z = 1"));
        }
        let denominator = C::ONE - z;
        // For large z, avoid summing huge components in complex division.
        // Keep the original form for small z (avoiding cancellation near zero).
        return into_value(if z.abs() >= 2.0 {
            C::ONE.div(denominator) - C::ONE
        } else {
            z.div(denominator)
        });
    }
    if z == C::ONE && exact_integer_argument {
        // Special value in the order variable, analytically continued from Re(s) > 1.
        return super::zeta::zeta(order);
    }
    if z == C(-1.0, 0.0) && exact_integer_argument {
        return into_value(-eta(s, is_integer)?);
    }
    if z == C(0.0, 1.0) || z == C(0.0, -1.0) {
        let even_terms = -(-s.scale(2.0f64.ln())).exp() * eta(s, is_integer)?;
        let odd_terms = C(0.0, z.1) * beta_inner(s, is_integer)?;
        return into_value(even_terms + odd_terms);
    }
    if s.0 < -1.0 || s.1.abs() > 64.0 || z.abs() > 0.99 {
        return Err(range_error(
            "general polylog requires Re(s) >= -1, |Im(s)| <= 64 and |z| <= 0.99 (or z = ±1, ±i)",
        ));
    }
    into_value(polylog_series(s, z))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn point(re: f64, im: f64) -> KalkValue {
        KalkValue::Number(float!(re), float!(im), None)
    }

    fn assert_close(actual: KalkValue, re: f64, im: f64) {
        let scale = re.hypot(im).max(1.0);
        let error = (actual.to_f64() - re).hypot(actual.imaginary_to_f64() - im);
        assert!(error < 5e-11 * scale, "error {}", error);
    }

    #[test]
    fn dilogarithm_values_and_branch() {
        let li = |re, im| polylog(point(2.0, 0.0), point(re, im)).unwrap();
        assert_close(li(0.0, 1.0), -PI * PI / 48.0, 0.915965594177219);
        assert_close(li(2.0, 0.0), 2.4674011002723397, -2.177586090303602);
        assert_close(li(2.0, 1.0), 1.1866885370000578, 2.407740769345772);
        assert_close(li(-2.0, 0.0), -1.436746366883681, 0.0);
    }

    #[test]
    fn polylog_complex_order_and_boundary() {
        assert_close(
            polylog(point(0.5, 2.0), point(0.3, 0.2)).unwrap(),
            0.4260908295805601,
            0.1653638789266461,
        );
        assert_close(
            polylog(point(3.0, 0.0), point(-1.0, 0.0)).unwrap(),
            -0.9015426773696957,
            0.0,
        );
        assert_close(
            polylog(point(3.0, 0.0), point(1.0, 0.0)).unwrap(),
            1.2020569031595943,
            0.0,
        );
        assert!(polylog(point(3.0, 0.0), point(2.0, 1.0)).is_err());
        let tiny = polylog(point(1.0, 0.0), point(1e-100, 0.0)).unwrap();
        assert_eq!(tiny.to_f64(), 1e-100);
    }

    #[test]
    fn dirichlet_beta_special_values_and_continuation() {
        let beta = |re, im| beta_dirichlet(point(re, im)).unwrap();
        assert_close(beta(2.0, 0.0), 0.915965594177219, 0.0);
        assert_close(beta(1.0, 0.0), PI / 4.0, 0.0);
        assert_close(beta(-2.0, 0.0), -0.5, 0.0);
        assert_close(beta(-1.0, 0.0), 0.0, 0.0);
        assert_eq!(beta(-128.0, 0.0).imaginary_to_f64(), 0.0);
        assert_close(beta(-3.0, 12.0), 1271.4014876700656, -159.2720371514982);
        assert_close(beta(-3.0, -12.0), 1271.4014876700656, 159.2720371514982);
    }

    #[test]
    fn log_gamma_is_the_analytic_branch() {
        let lg = |re, im| loggamma(point(re, im)).unwrap();
        assert_close(lg(1.0, 0.0), 0.0, 0.0);
        assert_close(lg(3.0, 4.0), -1.7566267846037841, 4.742664438034658);
        assert_close(lg(-1.5, 0.0), 0.860047015376481, -2.0 * PI);
        assert_close(lg(-2.3, -6.0), -13.615698354465486, 0.27344115561582864);
        assert!(loggamma(point(-2.0, 0.0)).is_err());
    }
}
