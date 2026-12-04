//! Coherent SI dimensions for explicitly suffixed quantities.
use crate::{
    errors::KalkError,
    kalk_value::KalkValue,
    lexer::{Token, TokenKind},
};
use num_bigint::BigInt;
use num_rational::BigRational;

const SI: &str = "\u{1}si:";
const SYMBOLS: [&str; 7] = ["kg", "m", "s", "A", "K", "mol", "cd"];

fn unit(symbol: &str) -> Option<([i32; 7], i32)> {
    let derived = |m, l, t, i, q, d| Some(([m, l, t, i, q, 0, 0], d));
    match symbol {
        "kg" => derived(1, 0, 0, 0, 0, 0),
        "g" => derived(1, 0, 0, 0, 0, -3),
        "mg" => derived(1, 0, 0, 0, 0, -6),
        "m" => derived(0, 1, 0, 0, 0, 0),
        "km" => derived(0, 1, 0, 0, 0, 3),
        "cm" => derived(0, 1, 0, 0, 0, -2),
        "mm" => derived(0, 1, 0, 0, 0, -3),
        "s" => derived(0, 0, 1, 0, 0, 0),
        "ms" => derived(0, 0, 1, 0, 0, -3),
        "A" => derived(0, 0, 0, 1, 0, 0),
        "K" => derived(0, 0, 0, 0, 1, 0),
        "mol" => Some(([0, 0, 0, 0, 0, 1, 0], 0)),
        "cd" => Some(([0, 0, 0, 0, 0, 0, 1], 0)),
        "Hz" | "Bq" => derived(0, 0, -1, 0, 0, 0),
        "N" => derived(1, 1, -2, 0, 0, 0),
        "Pa" => derived(1, -1, -2, 0, 0, 0),
        "J" => derived(1, 2, -2, 0, 0, 0),
        "W" => derived(1, 2, -3, 0, 0, 0),
        "C" => derived(0, 0, 1, 1, 0, 0),
        "V" => derived(1, 2, -3, -1, 0, 0),
        "F" => derived(-1, -2, 4, 2, 0, 0),
        "Ohm" | "Ω" => derived(1, 2, -3, -2, 0, 0),
        "T" => derived(1, 0, -2, -1, 0, 0),
        "L" => derived(0, 3, 0, 0, 0, -3),
        _ => None,
    }
}

fn super_number(s: &str) -> Option<i32> {
    let text: String = s
        .chars()
        .map(|c| {
            Some(match c {
                '⁰' => '0',
                '¹' => '1',
                '²' => '2',
                '³' => '3',
                '⁴' => '4',
                '⁵' => '5',
                '⁶' => '6',
                '⁷' => '7',
                '⁸' => '8',
                '⁹' => '9',
                '⁺' => '+',
                '⁻' => '-',
                _ => return None,
            })
        })
        .collect::<Option<_>>()?;
    text.parse().ok()
}

fn atom(value: &str) -> Option<(&str, i32)> {
    if unit(value).is_some() {
        return Some((value, 1));
    }
    let off = value.find(['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹', '⁺', '⁻'])?;
    let (name, exp) = value.split_at(off);
    unit(name)?;
    Some((name, super_number(exp)?))
}

fn term(tokens: &[Token], mut pos: usize) -> Result<Option<(&str, i32, usize)>, KalkError> {
    let Some(token) = tokens.get(pos).filter(|t| t.kind == TokenKind::Identifier) else {
        return Ok(None);
    };
    let Some((name, mut exponent)) = atom(&token.value) else {
        return Ok(None);
    };
    pos += 1;
    if name == token.value && tokens.get(pos).is_some_and(|t| t.kind == TokenKind::Power) {
        let start = pos;
        pos += 1;
        let negative = tokens.get(pos).is_some_and(|t| t.kind == TokenKind::Minus);
        if negative || tokens.get(pos).is_some_and(|t| t.kind == TokenKind::Plus) {
            pos += 1;
        }
        let Some(exp) = tokens
            .get(pos)
            .filter(|t| t.kind == TokenKind::Literal)
            .and_then(|t| t.value.trim().parse::<i32>().ok())
        else {
            // Leave general math powers to the caller.
            return Ok(Some((name, 1, start)));
        };
        exponent = if negative { -exp } else { exp };
        pos += 1;
    }
    if !(-32..=32).contains(&exponent) {
        return Err(KalkError::InvalidUnit);
    }
    Ok(Some((name, exponent, pos)))
}

fn put(out: &mut [i32; 7], decimal: &mut i32, name: &str, exp: i32) -> Result<(), KalkError> {
    let (dimension, scale) = unit(name).ok_or(KalkError::InvalidUnit)?;
    for (out, p) in out.iter_mut().zip(dimension) {
        *out += p * exp;
        if out.abs() > 32 {
            return Err(KalkError::InvalidUnit);
        }
    }
    *decimal += scale * exp;
    if decimal.abs() > 128 {
        return Err(KalkError::InvalidUnit);
    }
    Ok(())
}

pub(crate) fn parse_suffix(
    tokens: &[Token],
    start: usize,
) -> Result<Option<(String, usize)>, KalkError> {
    let Some((name, exponent, mut end)) = term(tokens, start)? else {
        return Ok(None);
    };
    let (mut dims, mut decimal) = ([0; 7], 0);
    put(&mut dims, &mut decimal, name, exponent)?;
    for _ in 0..31 {
        let power = match tokens.get(end).map(|t| t.kind) {
            Some(TokenKind::Star) => 1,
            Some(TokenKind::Slash) => -1,
            _ => break,
        };
        let Some((name, exponent, next)) = term(tokens, end + 1)? else {
            break;
        };
        put(&mut dims, &mut decimal, name, power * exponent)?;
        end = next;
    }
    let encoded = format!(
        "{SI}{decimal}:{}",
        canonical(&dims).as_deref().unwrap_or("")
    );
    Ok(Some((encoded, end)))
}

fn canonical(dims: &[i32; 7]) -> Option<String> {
    let mut terms: Vec<_> = SYMBOLS
        .iter()
        .zip(dims)
        .filter_map(|(name, p)| match p {
            0 => None,
            1 => Some(name.to_string()),
            _ => Some(format!("{name}^{p}")),
        })
        .collect();
    terms.sort_unstable_by(|a, b| a.split('^').next().cmp(&b.split('^').next()));
    (!terms.is_empty()).then(|| terms.join("*"))
}

fn label_dims(label: &str) -> Option<[i32; 7]> {
    let (mut dims, mut decimal) = ([0; 7], 0);
    for term in label.split('*') {
        let (name, exponent) = match term.split_once('^') {
            Some((name, p)) => (name, p.parse::<i32>().ok()?),
            None => (term, 1),
        };
        if !(-32..=32).contains(&exponent) {
            return None;
        }
        put(&mut dims, &mut decimal, name, exponent).ok()?;
    }
    (decimal == 0).then_some(dims)
}

pub(crate) fn native_label(label: &str) -> bool {
    label_dims(label).is_some()
}

pub(crate) fn tagged(label: &str) -> bool {
    label.starts_with(SI)
}

fn decoded(label: &str) -> Option<(i32, &str)> {
    let (scale, unit) = label.strip_prefix(SI)?.split_once(':')?;
    Some((scale.parse().ok()?, unit))
}

pub(crate) fn attach(
    value: KalkValue,
    label: &str,
    precision: u32,
) -> Result<KalkValue, KalkError> {
    let (scale, label) = decoded(label).ok_or(KalkError::InvalidUnit)?;
    let value = match value {
        KalkValue::Number(re, im, None) => KalkValue::Number(re, im, None),
        _ => return Err(KalkError::InvalidUnit),
    };
    let ratio = BigRational::from_integer(BigInt::from(10)).pow(scale);
    let factor = crate::exact::numeric_value(&ratio, precision).ok_or(KalkError::InvalidUnit)?;
    let KalkValue::Number(re, im, _) = value.mul_without_unit(&factor)? else {
        unreachable!()
    };
    Ok(KalkValue::Number(
        re,
        im,
        (!label.is_empty()).then(|| label.to_owned()),
    ))
}

pub(crate) fn convert(value: KalkValue, from: &str, to: &str) -> Result<KalkValue, KalkError> {
    let (scale, label) = decoded(to).ok_or(KalkError::InvalidUnit)?;
    let from_dims = label_dims(from).ok_or(KalkError::InvalidUnit)?;
    // Arithmetic is always stored in coherent SI; accepting a scaled output
    // target without preserving its separate display scale would mislabel ans.
    if scale != 0 || label_dims(label) != Some(from_dims) {
        return Err(KalkError::InvalidUnit);
    }
    match value {
        KalkValue::Number(re, im, None) => Ok(KalkValue::Number(re, im, Some(label.to_owned()))),
        _ => Err(KalkError::InvalidUnit),
    }
}
