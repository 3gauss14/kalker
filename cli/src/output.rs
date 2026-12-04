use crate::language::{active, russian, tr};
use kalk::{
    calculation_result::CalculationResult,
    errors::KalkError,
    kalk_value::{KalkValue, ScientificNotationFormat},
    parser,
};
use unicode_width::UnicodeWidthStr;

pub(crate) const DEFAULT_PRECISION: u32 = 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Pretty,
    Raw,
    Json,
    Latex,
    Markdown,
}

impl Style {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "pretty" => Some(Self::Pretty),
            "raw" => Some(Self::Raw),
            "json" => Some(Self::Json),
            "latex" => Some(Self::Latex),
            "markdown" => Some(Self::Markdown),
            _ => None,
        }
    }
}

pub fn evaluate(
    parser: &mut parser::Context,
    input: &str,
    precision: u32,
    base: u8,
) -> Result<Option<CalculationResult>, String> {
    let mut trial = parser.fork();
    let mut result = parser::eval(&mut trial, input, precision)
        .map_err(|error| annotate(&trial, input, error))?;
    if let Some(result) = &mut result {
        if base != 10 && !result.set_radix(base) {
            return Err(tr(
                "Base must be between 2 and 36.",
                "Основание должно быть от 2 до 36.",
            )
            .into());
        }
    }
    *parser = trial;
    Ok(result)
}

pub fn render(
    result: Option<&CalculationResult>,
    style: Style,
    format: ScientificNotationFormat,
    no_leading_equal: bool,
) {
    if style == Style::Json {
        let payload = result.map_or("null".into(), |r| {
            format!(
                "{{\"value\":{},\"exact\":{},\"approximate\":{},\"explanation\":{}}}",
                json_value(r.value()),
                r.exact_form().map_or("null".into(), |x| quote(&x)),
                r.is_approximation(),
                quote(&r.explanation())
            )
        });
        println!("{{\"schema\":1,\"result\":{payload}}}");
    } else if let Some(r) = result {
        let rendered = match style {
            Style::Raw => r.to_string_big(),
            Style::Latex => tex_result(r),
            Style::Markdown => format!("$$\n{}\n$$", tex_result(r)),
            _ => {
                let text = r.to_string_pretty_format(format);
                if no_leading_equal {
                    text.trim_start_matches(|c| c == '=' || c == '≈')
                        .trim_start()
                        .to_string()
                } else {
                    text
                }
            }
        };
        println!("{rendered}");
    }
}

fn annotate(parser: &parser::Context, input: &str, error: KalkError) -> String {
    let (offset, marker, hint) = match &error {
        KalkError::UndefinedFn(name) | KalkError::IncorrectAmountOfArguments(_, name, _) => (
            parser::function_offset(input, name),
            UnicodeWidthStr::width(name.as_str()).clamp(1, 16),
            if matches!(error, KalkError::UndefinedFn(_)) {
                crate::help::suggest(name).map(|name| kalk::locale::suggestion(active(), name))
            } else {
                Some(if russian() {
                    format!("Синтаксис: `help {name}`.")
                } else {
                    format!("Try `help {name}` for usage.")
                })
            },
        ),
        KalkError::UndefinedVar(variable) => parser::unresolved_call(input, variable)
            .and_then(|(name, offset)| {
                crate::help::suggest(&name).map(|candidate| {
                    (
                        Some(offset),
                        UnicodeWidthStr::width(name.as_str()).clamp(1, 16),
                        Some(kalk::locale::suggestion(active(), candidate)),
                    )
                })
            })
            .unwrap_or((None, 1, None)),
        KalkError::UnexpectedToken(_, _)
        | KalkError::Expected(_)
        | KalkError::UnableToParseExpression => (parser.error_offset(), 1, None),
        _ => (None, 1, None),
    };
    let mut text = error.localized(active());
    if let Some(offset) = offset {
        let mut lines = input.split('\n').enumerate();
        let mut remaining = offset;
        if let Some((line_no, line)) = lines.find(|(_, line)| {
            let len = line.chars().count();
            if remaining <= len {
                true
            } else {
                remaining -= len + 1;
                false
            }
        }) {
            if line.chars().count() <= 240 {
                let visible = line.replace('\t', "    ");
                let prefix = line
                    .chars()
                    .take(remaining)
                    .collect::<String>()
                    .replace('\t', "    ");
                text.push_str(&format!(
                    "\n{} | {}\n{} | {}{}",
                    line_no + 1,
                    visible,
                    " ".repeat((line_no + 1).to_string().len()),
                    " ".repeat(UnicodeWidthStr::width(prefix.as_str())),
                    "^".repeat(marker)
                ));
            }
        }
    }
    if let Some(hint) = hint {
        text.push('\n');
        text.push_str(&hint);
    }
    text
}

pub fn quote(input: &str) -> String {
    let mut s = String::with_capacity(input.len() + 2);
    s.push('"');
    for c in input.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c if c <= '\u{001f}' => s.push_str(&format!("\\u{:04x}", c as u32)),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

fn json_value(value: &KalkValue) -> String {
    match value {
        KalkValue::Number(real, imaginary, unit) => format!(
            "{{\"type\":\"number\",\"real\":{},\"imaginary\":{},\"unit\":{}}}",
            quote(&real.to_string()),
            quote(&imaginary.to_string()),
            unit.as_ref().map_or("null".into(), |unit| quote(unit))
        ),
        KalkValue::Boolean(value) => format!("{{\"type\":\"boolean\",\"value\":{value}}}"),
        KalkValue::Vector(values) => {
            format!("{{\"type\":\"vector\",\"items\":{}}}", json_array(values))
        }
        KalkValue::Matrix(rows) => format!(
            "{{\"type\":\"matrix\",\"rows\":[{}]}}",
            rows.iter()
                .map(|row| json_array(row))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

fn json_array(values: &[KalkValue]) -> String {
    format!(
        "[{}]",
        values.iter().map(json_value).collect::<Vec<_>>().join(",")
    )
}

fn basic_tex(text: &str) -> String {
    let mut t = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let exponent = |ch| "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|k| k == ch);
        if exponent(c).is_some() || c == '⁻' {
            t.push_str("^{");
            let mut next = Some(c);
            while let Some(ch) = next {
                if ch == '⁻' {
                    t.push('-');
                } else if let Some(d) = exponent(ch) {
                    t.push(char::from(b'0' + d as u8));
                }
                next = chars.next_if(|&ch| exponent(ch).is_some() || ch == '⁻');
            }
            t.push('}');
        } else {
            match c {
                'π' => t.push_str("\\pi "),
                '√' => {
                    let mut radicand = String::new();
                    while let Some(digit) = chars.next_if(|ch| ch.is_ascii_digit()) {
                        radicand.push(digit);
                    }
                    t.push_str(&format!("\\sqrt{{{radicand}}}"));
                }
                '·' | '×' | '*' => t.push_str("\\cdot "),
                '≈' => t.push_str("\\approx "),
                '\\' => t.push_str("\\backslash "),
                '_' | '%' | '&' | '#' | '$' | '{' | '}' => {
                    t.push('\\');
                    t.push(c);
                }
                _ => t.push(c),
            }
        }
    }
    t
}

fn exact_tex(text: &str) -> String {
    if let Some((a, b)) = text.split_once('/') {
        if let Some(safe) = b
            .strip_prefix('(')
            .and_then(|b| b.strip_suffix(')'))
            .or(Some(b))
            .filter(|b| {
                !b.is_empty()
                    && b.chars().all(|c| {
                        c.is_ascii_digit()
                            || matches!(
                                c,
                                'π' | 'e'
                                    | '√'
                                    | '·'
                                    | '*'
                                    | '⁰'
                                    | '¹'
                                    | '²'
                                    | '³'
                                    | '⁴'
                                    | '⁵'
                                    | '⁶'
                                    | '⁷'
                                    | '⁸'
                                    | '⁹'
                            )
                    })
            })
        {
            return format!("\\frac{{{}}}{{{}}}", exact_tex(a), basic_tex(safe));
        }
    }
    if let Some(radicand) = text.strip_prefix("√(").and_then(|s| s.strip_suffix(')')) {
        return format!("\\sqrt{{{}}}", exact_tex(radicand));
    }
    if let Some(radicand) = text.strip_prefix('√') {
        return format!("\\sqrt{{{}}}", basic_tex(radicand));
    }
    basic_tex(text)
}

fn tex_result(result: &CalculationResult) -> String {
    if let Some(exact) = result.exact_form() {
        exact_tex(&exact)
    } else {
        tex_value(result.value())
    }
}

fn tex_value(value: &KalkValue) -> String {
    match value {
        KalkValue::Number(..) => {
            basic_tex(&value.to_string_pretty(ScientificNotationFormat::Normal))
        }
        KalkValue::Boolean(value) => format!("\\mathrm{{{value}}}"),
        KalkValue::Vector(values) => format!(
            "\\begin{{bmatrix}}{}\\end{{bmatrix}}",
            values.iter().map(tex_value).collect::<Vec<_>>().join(" & ")
        ),
        KalkValue::Matrix(rows) => format!(
            "\\begin{{bmatrix}}{}\\end{{bmatrix}}",
            rows.iter()
                .map(|r| r.iter().map(tex_value).collect::<Vec<_>>().join(" & "))
                .collect::<Vec<_>>()
                .join(" \\\\ ")
        ),
    }
}

pub fn print_err(msg: &str) {
    eprintln!("{msg}");
}
