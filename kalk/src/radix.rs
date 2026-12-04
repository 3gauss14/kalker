use crate::kalk_value::KalkFloat;

pub fn parse_float_radix(value: &str, radix: u8) -> Option<KalkFloat> {
    if !(2..=36).contains(&radix) {
        return None;
    }
    let value = match value.split_once('_') {
        Some((digits, suffix)) if suffix.parse::<u8>().ok() == Some(radix) => digits,
        Some(_) => return None,
        None => value,
    };
    if radix == 10 {
        #[cfg(feature = "rug")]
        return rug::Float::parse(value)
            .ok()
            .map(|valid| crate::float!(valid));
        #[cfg(not(feature = "rug"))]
        return value.parse::<f64>().ok();
    }
    let unsigned = value.strip_prefix(['-', '+']).unwrap_or(value);
    let mut point = false;
    let mut digit_count = 0;
    for c in unsigned.chars() {
        if c == '.' && !point {
            point = true;
        } else {
            c.to_digit(radix as u32)?;
            digit_count += 1;
        }
    }
    if digit_count == 0 {
        return None;
    }
    #[cfg(feature = "rug")]
    return rug::Float::parse_radix(value, radix.into())
        .ok()
        .map(|valid| crate::float!(valid));
    #[cfg(not(feature = "rug"))]
    {
        let base = f64::from(radix);
        let (integer, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let whole = integer.chars().fold(0.0, |sum, c| {
            sum * base + f64::from(c.to_digit(radix.into()).unwrap())
        });
        let fract = fraction.chars().rev().fold(0.0, |sum, c| {
            (sum + f64::from(c.to_digit(radix.into()).unwrap())) / base
        });
        let result = whole + fract;
        Some(if value.starts_with('-') {
            -result
        } else {
            result
        })
    }
}

#[cfg(not(feature = "rug"))]
const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

#[cfg(feature = "rug")]
fn float_to_radix_native(value: &KalkFloat, radix: u8) -> String {
    if !value.is_finite() || !(2..=36).contains(&radix) {
        return value.to_string();
    }
    if value == &0.0 {
        return String::from("0");
    }
    // MPFR's native-radix mantissa round-trips at the original precision.
    let (negative, mantissa, exponent) = value.to_sign_string_exp(i32::from(radix), None);
    let digits = mantissa.trim_end_matches('0');
    let exponent = exponent.expect("finite nonzero value");
    let sign = if negative { "-" } else { "" };
    if !(-64..=320).contains(&exponent) {
        let rest = &digits[1..];
        let point = if rest.is_empty() { "" } else { "." };
        return format!("{sign}{}{point}{rest}@{}", &digits[..1], exponent - 1);
    }
    if exponent <= 0 {
        format!("{sign}0.{}{digits}", "0".repeat((-exponent) as usize))
    } else if exponent as usize >= digits.len() {
        format!(
            "{sign}{digits}{}",
            "0".repeat(exponent as usize - digits.len())
        )
    } else {
        let (whole, fractional) = digits.split_at(exponent as usize);
        format!("{sign}{whole}.{fractional}")
    }
}

#[cfg(not(feature = "rug"))]
fn float_to_radix_native(value: &KalkFloat, radix: u8) -> String {
    if !(2..=36).contains(&radix) || !value.is_finite() {
        return value.to_string();
    }
    let base = f64::from(radix);
    // Expand the exact 53-bit binary significand instead of narrowing to
    // i64 or repeatedly dividing a large, already-rounded f64 integer.
    let bits = value.abs().to_bits();
    let shift = ((bits >> 52) as i32 & 2047) - 1023 - 52;
    let significand = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
    let mut integer = if value.abs() < 1.0 {
        0
    } else if shift < 0 {
        significand >> -shift
    } else {
        significand
    };
    let mut digits = Vec::new();
    let base_u64 = u64::from(radix);
    loop {
        digits.push((integer % base_u64) as u8);
        integer /= base_u64;
        if integer == 0 {
            break;
        }
    }
    for _ in 0..shift.max(0) {
        let mut carry = 0;
        for digit in &mut digits {
            let doubled = *digit * 2 + carry;
            *digit = doubled % radix;
            carry = doubled / radix;
        }
        if carry != 0 {
            digits.push(carry);
        }
    }
    let sign = if *value < 0.0 { "-" } else { "" };
    let mut output = String::from(sign);
    output.extend(
        digits
            .into_iter()
            .rev()
            .map(|digit| DIGITS[digit as usize] as char),
    );
    let mut fractional = value.abs().fract();
    if fractional > 0.0 {
        output.push('.');
        let maximum_significant_digits =
            (f64::MANTISSA_DIGITS as f64 / base.log2()).ceil() as usize + 1;
        let mut significant_digits = 0;
        while fractional > 0.0 && significant_digits < maximum_significant_digits {
            fractional *= base;
            let digit = fractional.trunc();
            if digit >= base {
                // Very rare final-digit round-up; maintain a valid digit.
                output.push(DIGITS[usize::from(radix) - 1] as char);
                break;
            }
            output.push(DIGITS[digit as usize] as char);
            if digit > 0.0 || significant_digits > 0 {
                significant_digits += 1;
            }
            fractional -= digit;
        }
    }
    output
}

pub(crate) fn to_radix_pretty_native(value: &KalkFloat, radix: u8) -> String {
    if radix == 10 || !(2..=36).contains(&radix) || !value.is_finite() {
        crate::kalk_value::format_number_big(value)
    } else {
        format!(
            "{}{}",
            float_to_radix_native(value, radix),
            crate::text_utils::normal_to_subscript(radix.to_string().chars())
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::float;

    #[test]
    fn signs_fractions_and_large_values() {
        assert_eq!(parse_float_radix("-1.8_16", 16), Some(float!(-1.5)));
        assert_eq!(parse_float_radix("1.5_10", 10), Some(float!(1.5)));
        assert!(parse_float_radix("1.8_10", 16).is_none());
        assert_eq!(float_to_radix_native(&float!(-1.5), 16), "-1.8");
        assert_eq!(float_to_radix_native(&float!(-0.5), 16), "-0.8");
        let p80 = float!(2.0_f64.powi(80));
        assert_eq!(float_to_radix_native(&p80, 16), "100000000000000000000");
        #[cfg(feature = "rug")]
        {
            let digits = "100000000000000000001";
            let value = parse_float_radix(digits, 16).unwrap();
            assert_ne!(value, p80);
            assert_eq!(float_to_radix_native(&value, 16), digits);
        }
    }
}
