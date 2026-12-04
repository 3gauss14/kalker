use crate::{as_number_or_return, errors::KalkError, float, kalk_value::KalkValue, primitive};

const HEX_LIMIT: u32 = 1_000_000;
#[cfg(feature = "rug")]
const BERNOULLI_LIMIT: u32 = 128;
#[cfg(not(feature = "rug"))]
const BERNOULLI_LIMIT: u32 = 34;
#[cfg(feature = "rug")]
const PARTITION_LIMIT: u32 = 5_000;
#[cfg(not(feature = "rug"))]
const PARTITION_LIMIT: u32 = 299;

fn index(value: KalkValue, min: u32, max: u32) -> Result<u32, KalkError> {
    let (real, imaginary, unit) = as_number_or_return!(value);
    if imaginary != 0f64 {
        return Err(KalkError::ExpectedReal);
    }
    if unit.is_some() {
        return Err(KalkError::InvalidUnit);
    }
    if !real.is_finite()
        || real < f64::from(min)
        || real > f64::from(max)
        || real.clone().fract() != 0f64
    {
        return Err(KalkError::Expected(format!(
            "an integer between {} and {}",
            min, max
        )));
    }
    Ok(primitive!(real) as u32)
}

// BBP uses the fractional part of 16^(n-1) * pi. Evaluate the four
// component series modulo 1 with an exact 80-bit fixed-point scale.
const BBP_SCALE: i128 = 1 << 80;
const BBP_TAIL_TERMS: u32 = 20;

fn pow16_mod(mut exponent: u32, modulus: u64) -> u64 {
    let mut power = 16 % modulus;
    let mut result = 1 % modulus;
    while exponent > 0 {
        if exponent & 1 == 1 {
            result = result * power % modulus;
        }
        power = power * power % modulus;
        exponent >>= 1;
    }
    result
}

fn bbp_sum(index: u32, j: u64) -> i128 {
    let mut sum = 0;
    for k in 0..=index {
        let denominator = 8 * u64::from(k) + j;
        let numerator = pow16_mod(index - k, denominator);
        sum += BBP_SCALE * i128::from(numerator) / i128::from(denominator);
    }

    for k in 1..=BBP_TAIL_TERMS {
        let denominator = i128::from(8 * u64::from(index + k) + j) << (4 * k);
        sum += BBP_SCALE / denominator;
    }
    sum
}

pub fn pi_hex(value: KalkValue) -> Result<KalkValue, KalkError> {
    let n = index(value, 1, HEX_LIMIT)? - 1;
    let estimate = 4 * bbp_sum(n, 1) - 2 * bbp_sum(n, 4) - bbp_sum(n, 5) - bbp_sum(n, 6);
    // Each fixed-point division rounds down by less than one unit.
    // The omitted tail of each scaled series is bounded by
    // 2^80 * sum_{k > 20} 16^-k = 1/15.
    let radius = 4 * (i128::from(n + 1 + BBP_TAIL_TERMS) + 1);
    let bin = BBP_SCALE / 16;
    let low = (estimate - radius).div_euclid(bin);
    let high = (estimate + radius).div_euclid(bin);
    if low != high {
        return Err(KalkError::EvaluationError(
            "pi_hex cannot resolve this digit with its fixed-point precision".into(),
        ));
    }
    Ok(KalkValue::from(low.rem_euclid(16) as f64))
}

fn fraction(numerator: KalkValue, denominator: KalkValue) -> KalkValue {
    KalkValue::Vector(vec![numerator, denominator])
}

#[cfg(feature = "rug")]
fn integer_as_value(value: rug::Integer) -> KalkValue {
    let precision = value.significant_bits().max(1024);
    KalkValue::Number(rug::Float::with_val(precision, value), float!(0), None)
}

pub fn bernoulli(value: KalkValue) -> Result<KalkValue, KalkError> {
    let n = index(value, 0, BERNOULLI_LIMIT)? as usize;
    if n == 1 {
        return Ok(fraction(KalkValue::from(-1.0), KalkValue::from(2.0)));
    }
    if n % 2 == 1 {
        return Ok(fraction(KalkValue::from(0.0), KalkValue::from(1.0)));
    }
    Ok(bernoulli_even(n))
}

#[cfg(feature = "rug")]
fn bernoulli_even(n: usize) -> KalkValue {
    // Akiyama–Tanigawa triangular recurrence over exact rationals.
    use rug::Rational;
    let mut row = vec![Rational::new(); n + 1];
    for m in 0..=n {
        row[m] = Rational::from((1, m + 1));
        for j in (1..=m).rev() {
            let next = row[j].clone();
            row[j - 1] -= next;
            row[j - 1] *= j;
        }
    }
    let (num, den) = row.remove(0).into_numer_denom();
    fraction(integer_as_value(num), integer_as_value(den))
}

#[cfg(not(feature = "rug"))]
fn bernoulli_even(n: usize) -> KalkValue {
    // Beyond B_34, the numerator of B_36 exceeds the exact f64 integer range.
    const EVEN: [(i64, u32); 18] = [
        (1, 1),
        (1, 6),
        (-1, 30),
        (1, 42),
        (-1, 30),
        (5, 66),
        (-691, 2730),
        (7, 6),
        (-3617, 510),
        (43867, 798),
        (-174611, 330),
        (854513, 138),
        (-236364091, 2730),
        (8553103, 6),
        (-23749461029, 870),
        (8615841276005, 14322),
        (-7709321041217, 510),
        (2577687858367, 6),
    ];
    let (num, den) = EVEN[n / 2];
    fraction(KalkValue::from(num as f64), KalkValue::from(f64::from(den)))
}

#[cfg(feature = "rug")]
type PartitionInteger = rug::Integer;
#[cfg(not(feature = "rug"))]
type PartitionInteger = i128;

pub fn partition(value: KalkValue) -> Result<KalkValue, KalkError> {
    let n = index(value, 0, PARTITION_LIMIT)? as usize;
    let mut p = Vec::with_capacity(n + 1);
    p.push(PartitionInteger::from(1));
    for m in 1..=n {
        let mut sum = PartitionInteger::from(0);
        // Euler's recurrence: pairs of generalized pentagonal numbers
        // enter with alternating signs, +,+,-,-,+,+,... .
        for k in 1.. {
            let first = k * (3 * k - 1) / 2;
            if first > m {
                break;
            }
            let second = first + k;
            if k % 2 == 1 {
                sum += &p[m - first];
                if second <= m {
                    sum += &p[m - second];
                }
            } else {
                sum -= &p[m - first];
                if second <= m {
                    sum -= &p[m - second];
                }
            }
        }
        p.push(sum);
    }
    let result = p.pop().expect("p(0) is present");
    #[cfg(feature = "rug")]
    return Ok(integer_as_value(result));
    #[cfg(not(feature = "rug"))]
    return Ok(KalkValue::from(result as f64));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::float;

    #[test]
    fn pi_hex_matches_known_digits_and_validates_index() {
        for (i, digit) in "243F6A8885A308D3".chars().enumerate() {
            assert_eq!(
                pi_hex(KalkValue::from((i + 1) as f64)).unwrap(),
                KalkValue::from(f64::from(digit.to_digit(16).unwrap()))
            );
        }
        assert_eq!(
            pi_hex(KalkValue::from(2000.0)).unwrap(),
            KalkValue::from(5.0)
        );
        assert!(pi_hex(KalkValue::from(0.0)).is_err());
        assert!(pi_hex(KalkValue::from(1_000_001.0)).is_err());
    }

    #[test]
    fn bernoulli_returns_exact_fractions() {
        for (n, numerator, denominator) in [
            (0., 1., 1.),
            (1., -1., 2.),
            (3., 0., 1.),
            (10., 5., 66.),
            (12., -691., 2730.),
            (34., 2_577_687_858_367., 6.),
        ] {
            assert_eq!(
                bernoulli(KalkValue::from(n)).unwrap(),
                fraction(KalkValue::from(numerator), KalkValue::from(denominator)),
            );
        }
    }

    #[test]
    fn partition_uses_generalized_pentagonal_numbers() {
        for (n, expected) in [
            (0., 1.),
            (1., 1.),
            (5., 7.),
            (19., 490.),
            (100., 190_569_292.),
        ] {
            assert_eq!(
                partition(KalkValue::from(n)).unwrap(),
                KalkValue::from(expected)
            );
        }
    }

    #[test]
    fn integer_functions_reject_invalid_inputs() {
        for function in [bernoulli as fn(KalkValue) -> _, partition, pi_hex] {
            for n in [-1., 1.5, f64::NAN, f64::INFINITY] {
                assert!(function(KalkValue::from(n)).is_err());
            }
            assert!(function(KalkValue::Number(float!(1), float!(1), None)).is_err());
            assert!(function(KalkValue::Number(float!(1), float!(0), Some("m".into()))).is_err());
        }
    }

    #[cfg(not(feature = "rug"))]
    #[test]
    fn double_backend_does_not_round_exact_results() {
        assert!(partition(KalkValue::from(300.)).is_err());
        assert!(bernoulli(KalkValue::from(36.)).is_err());
        assert_eq!(
            partition(KalkValue::from(299.)).unwrap(),
            KalkValue::from(8_620_496_275_465_025.)
        );
    }

    #[cfg(feature = "rug")]
    #[test]
    fn rug_backend_keeps_large_integers_exact() {
        use rug::Integer;
        let expected = Integer::from_str_radix("9253082936723602", 10).unwrap();
        let value = partition(KalkValue::from(300.)).unwrap();
        assert_eq!(value, integer_as_value(expected));

        let expected = Integer::from_str_radix(
            "169820168825442121851975101689306431361757683049829233322203824652329144349",
            10,
        )
        .unwrap();
        assert_eq!(
            partition(KalkValue::from(5000.)).unwrap(),
            integer_as_value(expected)
        );

        let numerator = Integer::from_str_radix("-26315271553053477373", 10).unwrap();
        assert_eq!(
            bernoulli(KalkValue::from(36.)).unwrap(),
            fraction(integer_as_value(numerator), KalkValue::from(1919190.))
        );
    }
}
