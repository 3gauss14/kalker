use crate::{as_number_or_return, errors::KalkError, float, kalk_value::KalkValue, primitive};

// A shared range keeps arguments and all scalar results exactly expressible
// in both calculators, including the browser's f64 backend.
const SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

fn as_integer(value: KalkValue) -> Result<i64, KalkError> {
    let (real, imaginary, unit) = as_number_or_return!(value);
    if imaginary != 0f64 {
        return Err(KalkError::ExpectedReal);
    }
    if unit.is_some() {
        return Err(KalkError::InvalidUnit);
    }
    if !real.is_finite()
        || real < -SAFE_INTEGER
        || real > SAFE_INTEGER
        || real.clone().fract() != 0f64
    {
        return Err(KalkError::Expected(
            "an exact integer between -(2^53 - 1) and 2^53 - 1".into(),
        ));
    }
    Ok(primitive!(real) as i64)
}

fn as_value(value: u64) -> KalkValue {
    KalkValue::from(value as f64)
}

fn mul_mod(a: u64, b: u64, modulus: u64) -> u64 {
    (u128::from(a) * u128::from(b) % u128::from(modulus)) as u64
}

fn pow_mod(mut base: u64, mut exponent: u64, modulus: u64) -> u64 {
    let mut result = 1 % modulus;
    while exponent != 0 {
        if exponent & 1 == 1 {
            result = mul_mod(result, base, modulus);
        }
        exponent >>= 1;
        if exponent != 0 {
            base = mul_mod(base, base, modulus);
        }
    }
    result
}

fn prime(n: u64) -> bool {
    if n < 2 {
        return false;
    }
    for p in [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37] {
        if n % p == 0 {
            return n == p;
        }
    }
    let shifts = (n - 1).trailing_zeros();
    let odd = (n - 1) >> shifts;
    // This witness set suffices for deterministic Miller–Rabin below 2^64.
    'witnesses: for a in [2, 325, 9375, 28178, 450775, 9780504, 1795265022] {
        let a = a % n;
        if a == 0 {
            continue;
        }
        let mut x = pow_mod(a, odd, n);
        if x == 1 || x == n - 1 {
            continue;
        }
        for _ in 1..shifts {
            x = mul_mod(x, x, n);
            if x == n - 1 {
                continue 'witnesses;
            }
        }
        return false;
    }
    true
}

pub fn isprime(value: KalkValue) -> Result<KalkValue, KalkError> {
    let n = as_integer(value)?;
    Ok(KalkValue::Boolean(n >= 2 && prime(n as u64)))
}

// Trial division with a mod-6 wheel. Testing primality only when n changes
// skips trial division entirely for a prime cofactor.
fn positive_factors(mut n: u64) -> Vec<u64> {
    let mut factors = Vec::new();
    for p in [2, 3] {
        while n % p == 0 {
            factors.push(p);
            n /= p;
        }
    }
    if prime(n) {
        factors.push(n);
        return factors;
    }
    let mut d = 5;
    let mut step = 2;
    while d <= n / d {
        if n % d == 0 {
            while n % d == 0 {
                factors.push(d);
                n /= d;
            }
            if prime(n) {
                factors.push(n);
                return factors;
            }
        }
        d += step;
        step = 6 - step;
    }
    if n > 1 {
        factors.push(n);
    }
    factors
}

fn nonzero(value: KalkValue) -> Result<i64, KalkError> {
    let n = as_integer(value)?;
    if n == 0 {
        return Err(KalkError::Expected("a nonzero integer".into()));
    }
    Ok(n)
}

pub fn factor(value: KalkValue) -> Result<KalkValue, KalkError> {
    let n = nonzero(value)?;
    let mut factors = Vec::new();
    if n < 0 {
        factors.push(KalkValue::from(-1.0));
    }
    factors.extend(positive_factors(n.abs() as u64).into_iter().map(as_value));
    Ok(KalkValue::Vector(factors))
}

pub fn divisors(value: KalkValue) -> Result<KalkValue, KalkError> {
    let n = nonzero(value)?;
    let factors = positive_factors(n.abs() as u64);
    let mut values = vec![1];
    let mut begin = 0;
    while begin < factors.len() {
        let p = factors[begin];
        let mut next = begin;
        let old_len = values.len();
        let mut power = 1;
        // Multiply the old divisors by each power of p exactly once.
        while next < factors.len() && factors[next] == p {
            power *= p;
            for k in 0..old_len {
                values.push(values[k] * power);
            }
            next += 1;
        }
        begin = next;
    }
    values.sort_unstable();
    Ok(KalkValue::Vector(
        values.into_iter().map(as_value).collect(),
    ))
}

pub fn powmod(a: KalkValue, b: KalkValue, m: KalkValue) -> Result<KalkValue, KalkError> {
    let (base, exponent, modulus) = (as_integer(a)?, as_integer(b)?, as_integer(m)?);
    if exponent < 0 {
        return Err(KalkError::Expected("a nonnegative exponent".into()));
    }
    if modulus <= 0 {
        return Err(KalkError::Expected("a positive modulus".into()));
    }
    let base = base.rem_euclid(modulus) as u64;
    Ok(as_value(pow_mod(base, exponent as u64, modulus as u64)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::float;

    fn val(n: i64) -> KalkValue {
        KalkValue::from(n as f64)
    }

    fn vec_val(values: &[i64]) -> KalkValue {
        KalkValue::Vector(values.iter().copied().map(val).collect())
    }

    #[test]
    fn primality_handles_small_numbers_and_strong_pseudoprimes() {
        for (n, expected) in [
            (-7, false),
            (0, false),
            (1, false),
            (2, true),
            (3, true),
            (4, false),
            (97, true),
            (561, false),
            (341_550_071_728_321, false),
            (9_007_199_254_740_881, true),
            (9_007_199_254_740_991, false),
        ] {
            assert_eq!(isprime(val(n)), Ok(KalkValue::Boolean(expected)), "{}", n);
        }
    }

    #[test]
    fn factor_is_sorted_and_repeats_multiplicities() {
        assert_eq!(factor(val(360)), Ok(vec_val(&[2, 2, 2, 3, 3, 5])));
        assert_eq!(factor(val(-12)), Ok(vec_val(&[-1, 2, 2, 3])));
        assert_eq!(factor(val(1)), Ok(vec_val(&[])));
        assert_eq!(factor(val(-1)), Ok(vec_val(&[-1])));
        assert_eq!(
            factor(val(8_835_999_623_999_923)),
            Ok(vec_val(&[93_999_989, 94_000_007]))
        );
        assert!(factor(val(0)).is_err());
    }

    #[test]
    fn divisors_contains_each_positive_divisor_once() {
        assert_eq!(
            divisors(val(-36)),
            Ok(vec_val(&[1, 2, 3, 4, 6, 9, 12, 18, 36]))
        );
        assert_eq!(divisors(val(1)), Ok(vec_val(&[1])));
        assert_eq!(divisors(val(97)), Ok(vec_val(&[1, 97])));
        assert!(divisors(val(0)).is_err());
    }

    #[test]
    fn powmod_handles_extremes_without_rounding_or_overflow() {
        assert_eq!(powmod(val(2), val(10), val(1000)), Ok(val(24)));
        assert_eq!(powmod(val(-2), val(3), val(5)), Ok(val(2)));
        assert_eq!(powmod(val(0), val(0), val(3)), Ok(val(1)));
        assert_eq!(powmod(val(2), val(0), val(1)), Ok(val(0)));
        assert_eq!(
            powmod(
                val(-9_007_199_254_740_991),
                val(9_007_199_254_740_990),
                val(9_007_199_254_740_881)
            ),
            Ok(val(1_278_785_391_283_091))
        );
        assert!(powmod(val(2), val(-1), val(3)).is_err());
        assert!(powmod(val(2), val(1), val(0)).is_err());
        assert!(powmod(val(2), val(1), val(-1)).is_err());
    }

    #[test]
    fn integer_functions_are_available_in_calculator_syntax() {
        for (expression, expected) in [
            ("isprime(97)", KalkValue::Boolean(true)),
            ("factor(12)", vec_val(&[2, 2, 3])),
            ("divisors(-12)", vec_val(&[1, 2, 3, 4, 6, 12])),
            ("powmod(-2, 3, 5)", val(2)),
        ] {
            let mut context = crate::parser::Context::new();
            #[cfg(feature = "rug")]
            let value = crate::parser::eval(&mut context, expression, 64);
            #[cfg(not(feature = "rug"))]
            let value = crate::parser::eval(&mut context, expression);
            assert_eq!(
                value.unwrap().unwrap().get_value(),
                expected,
                "{}",
                expression
            );
        }
    }

    #[test]
    fn inputs_must_be_dimensionless_exact_safe_integers() {
        for x in [1.5, 9_007_199_254_740_992., f64::INFINITY, f64::NAN] {
            assert!(isprime(KalkValue::from(x)).is_err());
        }
        assert!(isprime(KalkValue::Number(float!(3), float!(1), None)).is_err());
        assert!(isprime(KalkValue::Number(float!(3), float!(0), Some("m".into()))).is_err());
        assert!(isprime(KalkValue::Boolean(true)).is_err());
    }
}
