use crate::{errors::KalkError, kalk_value::KalkValue, lexer::TokenKind};
use num_rational::BigRational as Q;
use num_traits::{One, Signed, ToPrimitive, Zero};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Interval {
    pub(crate) lo: Q,
    pub(crate) hi: Q,
}

fn error(message: &str) -> KalkError {
    KalkError::EvaluationError(message.into())
}

impl Interval {
    pub(crate) fn new(lo: Q, hi: Q) -> Result<Self, KalkError> {
        if lo > hi {
            return Err(error("Interval lower bound exceeds the upper bound"));
        }
        let bounded = |q: &Q| q.numer().bits() <= 16_384 && q.denom().bits() <= 16_384;
        if !bounded(&lo) || !bounded(&hi) {
            return Err(error("Exact interval exceeded its arithmetic budget"));
        }
        Ok(Self { lo, hi })
    }

    pub(crate) fn radius(center: Q, radius: Q) -> Result<Self, KalkError> {
        if radius.is_negative() {
            return Err(error("Uncertainty radius must be nonnegative"));
        }
        Self::new(&center - &radius, center + radius)
    }

    pub(crate) fn point(q: Q) -> Self {
        Self {
            lo: q.clone(),
            hi: q,
        }
    }

    pub(crate) fn negate(self) -> Self {
        Self {
            lo: -self.hi,
            hi: -self.lo,
        }
    }

    fn includes_zero(&self) -> bool {
        self.lo <= Q::zero() && self.hi >= Q::zero()
    }

    fn invert(self) -> Result<Self, KalkError> {
        if self.includes_zero() {
            return Err(error("An interval divisor may not contain zero"));
        }
        Self::new(self.hi.recip(), self.lo.recip())
    }

    pub(crate) fn binary(self, op: &TokenKind, rhs: Self) -> Result<Self, KalkError> {
        match op {
            TokenKind::Plus => Self::new(self.lo + rhs.lo, self.hi + rhs.hi),
            TokenKind::Minus => Self::new(self.lo - rhs.hi, self.hi - rhs.lo),
            TokenKind::Star => {
                let products = [
                    &self.lo * &rhs.lo,
                    &self.lo * &rhs.hi,
                    &self.hi * &rhs.lo,
                    &self.hi * &rhs.hi,
                ];
                Self::new(
                    products.iter().min().unwrap().clone(),
                    products.iter().max().unwrap().clone(),
                )
            }
            TokenKind::Slash => self.binary(&TokenKind::Star, rhs.invert()?),
            TokenKind::Power if rhs.lo == rhs.hi && rhs.lo.is_integer() => {
                let exponent = rhs
                    .lo
                    .numer()
                    .to_i32()
                    .ok_or_else(|| error("Expected interval power between -64 and 64"))?;
                self.power(exponent)
            }
            TokenKind::Power => Err(error("Use a single integer exponent for an interval power")),
            _ => Err(error("Unsupported interval operator")),
        }
    }

    pub(crate) fn power(self, n: i32) -> Result<Self, KalkError> {
        if !(-64..=64).contains(&n) {
            return Err(error("Expected interval power between -64 and 64"));
        }
        if n == 0 && self.includes_zero() {
            return Err(error("Interval power contains the undefined case 0^0"));
        }
        if n < 0 {
            return self.invert()?.power(-n);
        }
        if n == 0 {
            return Ok(Self::point(Q::one()));
        }
        if [&self.lo, &self.hi]
            .iter()
            .any(|q| q.numer().bits().max(q.denom().bits()).saturating_sub(1) * n as u64 > 16_384)
        {
            return Err(error("Exact interval power exceeded its arithmetic budget"));
        }
        let a = self.lo.pow(n);
        let b = self.hi.pow(n);
        if n % 2 == 0 && self.includes_zero() {
            Self::new(Q::zero(), a.max(b))
        } else {
            Self::new(a.clone().min(b.clone()), a.max(b))
        }
    }

    pub(crate) fn to_value(&self) -> Result<KalkValue, KalkError> {
        use num_traits::ToPrimitive;
        let endpoint = |q: &Q| {
            let cap = (1i128 << 53) - 1;
            let fit = |x: &num_bigint::BigInt| {
                x.to_i128()
                    .filter(|x| x.unsigned_abs() <= cap as u128)
                    .map(|x| KalkValue::from(x as i64))
                    .ok_or_else(|| {
                        error("An exact interval endpoint exceeds the shared integer output range")
                    })
            };
            Ok(KalkValue::Vector(vec![fit(q.numer())?, fit(q.denom())?]))
        };
        Ok(KalkValue::Vector(vec![
            endpoint(&self.lo)?,
            endpoint(&self.hi)?,
        ]))
    }
}
