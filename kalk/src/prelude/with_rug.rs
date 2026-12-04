pub mod special_funcs {
    use crate::{errors::KalkError, float, kalk_value::KalkValue};

    pub fn factorial(x: KalkValue) -> Result<KalkValue, KalkError> {
        let real = super::super::gamma_argument(x, true)?;
        let result = (real + 1f64).gamma();
        if result.is_finite() {
            Ok(KalkValue::Number(result, float!(0), None))
        } else {
            Err(KalkError::EvaluationError(
                "gamma result is outside the numeric range".into(),
            ))
        }
    }
}

pub(crate) mod funcs {
    use crate::errors::KalkError;
    use crate::kalk_value::KalkValue;
    use crate::prelude::funcs::abs;
    use crate::{as_number_or_return, float};

    pub fn arg(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, unit) = as_number_or_return!(x);

        Ok(KalkValue::Number(imaginary.atan2(&real), float!(0), unit))
    }

    pub fn gamma(x: KalkValue) -> Result<KalkValue, KalkError> {
        let result = super::super::gamma_argument(x, false)?.gamma();
        if result.is_finite() {
            Ok(KalkValue::Number(result, float!(0), None))
        } else {
            Err(KalkError::EvaluationError(
                "gamma result is outside the numeric range".into(),
            ))
        }
    }

    pub fn hypot(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        let (a, _, unit) = as_number_or_return!(abs(x)?);
        let (b, _, _) = as_number_or_return!(abs(y)?);
        Ok(KalkValue::Number(a.hypot(&b), float!(0), unit))
    }
}
