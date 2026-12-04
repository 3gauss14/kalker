//! Exact arithmetic and bounded enumeration shared by the calculator backends.
mod extensions;
mod number_theory;
mod polynomial;
pub use extensions::*;

pub use number_theory::*;
pub use polynomial::*;

use crate::{errors::KalkError, kalk_value::KalkValue, primitive};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::ToPrimitive;
use std::convert::TryInto;

const SAFE: i128 = (1 << 53) - 1;

fn error(message: &str) -> KalkError {
    KalkError::EvaluationError(message.into())
}

fn vector(value: KalkValue) -> Result<Vec<KalkValue>, KalkError> {
    match value {
        KalkValue::Vector(values) => Ok(values),
        _ => Err(KalkError::Expected("a vector".into())),
    }
}

fn integer(value: KalkValue) -> Result<i128, KalkError> {
    match value {
        KalkValue::Number(re, im, None)
            if im == 0.0
                && re.is_finite()
                && re.clone().fract() == 0.0
                && re >= -(SAFE as f64)
                && re <= SAFE as f64 =>
        {
            Ok(primitive!(re) as i128)
        }
        KalkValue::Number(_, _, Some(_)) => Err(KalkError::InvalidUnit),
        _ => Err(KalkError::Expected(
            "an exact dimensionless integer with |n| < 2^53".into(),
        )),
    }
}

fn output(n: i128) -> Result<KalkValue, KalkError> {
    if !(-SAFE..=SAFE).contains(&n) {
        return Err(error(
            "Exact output exceeds the shared integer range |n| < 2^53",
        ));
    }
    Ok(KalkValue::from(n as f64))
}

fn v(values: impl IntoIterator<Item = KalkValue>) -> KalkValue {
    KalkValue::Vector(values.into_iter().collect())
}

fn integers(values: impl IntoIterator<Item = i128>) -> Result<KalkValue, KalkError> {
    Ok(KalkValue::Vector(
        values.into_iter().map(output).collect::<Result<_, _>>()?,
    ))
}

fn fraction(value: KalkValue) -> Result<BigRational, KalkError> {
    match value {
        KalkValue::Vector(parts) => {
            let [n, d]: [KalkValue; 2] = parts
                .try_into()
                .map_err(|_| error("Use a [numerator, denominator] pair for an exact rational"))?;
            let n = integer(n)?;
            let d = integer(d)?;
            if d == 0 {
                return Err(error("An exact rational cannot have zero denominator"));
            }
            Ok(BigRational::new(BigInt::from(n), BigInt::from(d)))
        }
        scalar => Ok(BigRational::from_integer(BigInt::from(integer(scalar)?))),
    }
}

fn out_fraction(q: &BigRational) -> Result<KalkValue, KalkError> {
    let overflow = || error("Exact rational output exceeds the shared integer range |n| < 2^53");
    integers([
        q.numer().to_i128().ok_or_else(overflow)?,
        q.denom().to_i128().ok_or_else(overflow)?,
    ])
}

#[cfg(test)]
mod tests {
    use crate::parser::{self, Context};

    fn eval(
        expr: &str,
    ) -> Result<Option<crate::calculation_result::CalculationResult>, crate::errors::KalkError>
    {
        let mut ctx = Context::new();
        #[cfg(feature = "rug")]
        return parser::eval(&mut ctx, expr, 128);
        #[cfg(not(feature = "rug"))]
        return parser::eval(&mut ctx, expr);
    }

    fn eq(expr: &str) {
        assert_eq!(
            eval(expr)
                .unwrap_or_else(|e| panic!("{}: {}", expr, e))
                .unwrap()
                .to_string_big(),
            "true",
            "{expr}"
        );
    }

    #[test]
    fn exact_polynomial_operations_use_ascending_coefficients() {
        eq("polydiv([-1,0,1],[-1,1])=[(1,1),(1,1)]");
        eq("polyrem([1,0,1],[-1,1])=[(2,1)]");
        eq("polyrem([(1,2),0,1],[-1,1])=[(3,2)]");
        eq("polygcd([-1,0,1],[-1,1])=[(-1,1),(1,1)]");
        eq("quadexact([-2,0,1])=[(0,1),(1,1),(2,1)]");
        eq("quadexact([1,0,1])=[(0,1),(1,1),(-1,1)]");
        assert!(eval("polydiv([1,3],[0,0])").is_err());
    }

    #[test]
    fn factors_recompose_and_repeat_with_multiplicity() {
        eq("polyfactor([2,0,3,0,1])[[1]]=[1,1]");
        let result = eval("polyfactor([2,0,3,0,1])").unwrap().unwrap();
        let super::KalkValue::Vector(rows) = result.value() else {
            panic!("expected vector")
        };
        let super::KalkValue::Vector(factors) = &rows[1] else {
            panic!("expected factors")
        };
        assert_eq!(factors.len(), 2);
        let actual: Vec<_> = factors
            .iter()
            .map(|factor| {
                let super::KalkValue::Vector(fields) = factor else {
                    panic!("expected factor fields")
                };
                let super::KalkValue::Vector(coeffs) = &fields[0] else {
                    panic!("expected coefficients")
                };
                assert_eq!(coeffs.len(), 3);
                let super::KalkValue::Vector(constant) = &coeffs[0] else {
                    panic!("expected fraction")
                };
                assert_eq!(constant[1].to_f64(), 1.0);
                constant[0].to_f64() as i32
            })
            .collect();
        assert!(actual == [1, 2] || actual == [2, 1]);
        // (x-1)^2 * (x+2)
        eq("polyfactor([2,-3,0,1])[[2]][[2]][[2]]=2");
    }

    #[test]
    fn numeric_roots_and_certified_isolation() {
        let roots_result = eval("polyroots([2,-3,2,-2,0,1])").unwrap().unwrap();
        let super::KalkValue::Vector(rows) = roots_result.value() else {
            panic!("expected roots")
        };
        assert_eq!(rows.len(), 4);
        let mut observed = Vec::new();
        for row in rows {
            let super::KalkValue::Vector(parts) = row else {
                panic!("expected root row")
            };
            assert!(parts[2].to_f64() <= 1e-10);
            observed.push((
                parts[0].to_f64(),
                parts[0].imaginary_to_f64(),
                parts[1].to_f64(),
            ));
        }
        for (x, y, multiplicity) in [
            (-2.0, 0.0, 1.0),
            (1.0, 0.0, 2.0),
            (0.0, 1.0, 1.0),
            (0.0, -1.0, 1.0),
        ] {
            assert!(observed
                .iter()
                .any(|&(re, im, m)| (re - x).hypot(im - y) < 1e-10 && m == multiplicity));
        }
        eq("polyroots([0,0,-1,1])[[1]]=[0,2,0]");
        eq("polyisolate([1,0,1])=[]");
        let result = eval("polyisolate([2,-3,0,1])").unwrap().unwrap();
        let super::KalkValue::Vector(rows) = result.value() else {
            panic!("expected intervals")
        };
        assert_eq!(rows.len(), 2);
        for (row, (root, m)) in rows.iter().zip([(-2.0, 1.0), (1.0, 2.0)]) {
            let super::KalkValue::Vector(parts) = row else {
                panic!("expected interval row")
            };
            let bounds = |i: usize| {
                let super::KalkValue::Vector(f) = &parts[i] else {
                    panic!("expected bound")
                };
                f[0].to_f64() / f[1].to_f64()
            };
            assert!(bounds(0) < root && root < bounds(1));
            assert!(bounds(1) - bounds(0) <= 2f64.powi(-20));
            assert_eq!(parts[2].to_f64(), m);
        }
    }

    #[test]
    fn enumerations_and_number_theory_are_checked() {
        eq("combinations(3,2)=[(1,2),(1,3),(2,3)]");
        eq("kperms(3,2)=[(1,2),(1,3),(2,1),(2,3),(3,1),(3,2)]");
        eq("partitions(4)=[(1,1,1,1),(1,1,2),(1,3),(2,2),[4] ]");
        eq("sieve(10)=[2,3,5,7]");
        eq("totient(36)=12");
        eq("xgcd(30,18)=[6,-1,2]");
        eq("crt([2,6],[4,8])=[6,8]");
        eq("congruence(6,8,14)=[6,7]");
        eq("continued_fraction([355,113],10)=[3,7,16]");
        eq("convergents([3,7,16])=[(3,1),(22,7),(355,113)]");
        for bad in [
            "crt([0,1],[2,2])",
            "congruence(6,7,14)",
            "partitions(64)",
            "kperms(64,2+1)",
            "combinations(32,16)",
        ] {
            assert!(eval(bad).is_err(), "{}", bad);
        }
    }
}
