pub mod special_funcs {
    use crate::{errors::KalkError, kalk_value::KalkValue};

    pub fn factorial(x: KalkValue) -> Result<KalkValue, KalkError> {
        let real = super::super::gamma_argument(x, true)?;
        super::funcs::gamma_output(real + 1.0)
    }
}

pub(crate) mod funcs {
    use crate::errors::KalkError;
    use crate::kalk_value::KalkValue;
    use crate::prelude::funcs::abs;
    use crate::{as_number_or_return, float};

    pub fn arg(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, unit) = as_number_or_return!(x);

        // i(ln|x| - ln(x))
        Ok(KalkValue::Number(imaginary.atan2(real), float!(0), unit))
    }

    pub fn gamma(x: KalkValue) -> Result<KalkValue, KalkError> {
        gamma_output(super::super::gamma_argument(x, false)?)
    }

    pub(super) fn gamma_output(x: f64) -> Result<KalkValue, KalkError> {
        let result = if (1.0..=171.0).contains(&x) && x.fract() == 0.0 {
            (1..x as u64).fold(1.0, |product, k| product * k as f64)
        } else {
            precise_gamma(x)
        };
        if result.is_finite() {
            Ok(KalkValue::Number(result, float!(0), None))
        } else {
            Err(KalkError::EvaluationError(
                "gamma result is outside the numeric range".into(),
            ))
        }
    }

    // Lanczos approximation evaluated in the logarithmic domain so its
    // individual factors don't overflow a finite result.
    fn log_gamma_positive(x: f64) -> f64 {
        let coefficients = [
            676.5203681218851,
            -1259.1392167224028,
            771.3234287776531,
            -176.6150291621406,
            12.507343278686905,
            -0.13857109526572012,
            9.9843695780195716e-6,
            1.5056327351493116e-7,
        ];
        let t = x + 6.5;
        let a = coefficients
            .iter()
            .enumerate()
            .fold(0.9999999999998099, |sum, (i, coefficient)| {
                sum + coefficient / (x + i as f64)
            });
        0.5 * (2.0 * std::f64::consts::PI).ln() + (x - 0.5) * t.ln() - t + a.ln()
    }

    fn precise_gamma(x: f64) -> f64 {
        let pi = std::f64::consts::PI;
        if x < 0.5 {
            // Reduce before multiplying by π to retain precision close to poles.
            let integer = x.round();
            let mut sine = (pi * (x - integer)).sin();
            if integer.rem_euclid(2.0) != 0.0 {
                sine = -sine;
            }
            sine.signum() * (pi.ln() - sine.abs().ln() - log_gamma_positive(1.0 - x)).exp()
        } else {
            log_gamma_positive(x).exp()
        }
    }

    pub fn hypot(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        let (a, _, unit) = as_number_or_return!(abs(x)?);
        let (b, _, _) = as_number_or_return!(abs(y)?);
        Ok(KalkValue::Number(a.hypot(b), float!(0), unit))
    }
}
