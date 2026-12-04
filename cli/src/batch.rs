use crate::{
    language::{active, tr},
    output, session,
};
use kalk::{kalk_value::ScientificNotationFormat, parser};
use std::{
    collections::HashSet,
    fs,
    io::{self, BufRead, Read},
    path::{Component, Path, PathBuf},
};

const MAX_SOURCE: usize = 1024 * 1024;
const MAX_REQUEST: usize = 65536;
const MAX_DEPTH: usize = 16;
const MAX_FILES: usize = 128;

fn emit_error(code: &str, message: &str) {
    println!(
        "{{\"schema\":1,\"error\":{{\"code\":{},\"message\":{}}}}}",
        output::quote(code),
        output::quote(message)
    );
}

/// One UTF-8 expression/declaration per input line, one stable JSON reply
/// per line. A failed request never contaminates subsequent state.
pub fn run(context: &mut parser::Context, precision: u32) -> Result<(), String> {
    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let mut failed = false;
    loop {
        let mut bytes = Vec::new();
        let n = reader
            .by_ref()
            .take((MAX_REQUEST + 1) as u64)
            .read_until(b'\n', &mut bytes)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if n > MAX_REQUEST {
            if bytes.last() != Some(&b'\n') {
                // Drain only the failing line and cap memory even for very long input.
                loop {
                    let available = reader.fill_buf().map_err(|e| e.to_string())?;
                    if available.is_empty() {
                        break;
                    }
                    let eol = available.iter().position(|&b| b == b'\n');
                    let consumed = eol.map_or(available.len(), |i| i + 1);
                    reader.consume(consumed);
                    if eol.is_some() {
                        break;
                    }
                }
            }
            emit_error(
                "input_too_large",
                tr("Input line exceeds 64 KiB.", "Строка длиннее 64 КиБ."),
            );
            failed = true;
            continue;
        }
        let input = match std::str::from_utf8(&bytes) {
            Ok(input) => input.trim_end_matches(['\r', '\n']),
            Err(_) => {
                emit_error(
                    "invalid_utf8",
                    tr("Input must be UTF-8.", "Ввод должен быть в UTF-8."),
                );
                failed = true;
                continue;
            }
        };
        match output::evaluate_detailed(context, input, precision, 10) {
            Ok(result) => output::render(
                result.as_ref(),
                output::Style::Json,
                ScientificNotationFormat::Normal,
                false,
            ),
            Err(error) => {
                failed = true;
                emit_error(error.code, &error.message);
            }
        }
    }
    if failed {
        return Err(tr(
            "Some requests failed; see their JSON replies.",
            "Некоторые запросы не выполнены, см. ответы JSON.",
        )
        .into());
    }
    Ok(())
}

pub fn check(context: &mut parser::Context, path: &str) -> Result<(), String> {
    let input = read_script(Path::new(path))?;
    let mut trial = context.fork();
    parser::parse(&mut trial, &input).map_err(|e| format!("{path}: {}", e.localized(active())))?;
    println!("{}", tr("Syntax OK.", "Синтаксис проверен."));
    Ok(())
}

pub fn read_script(path: &Path) -> Result<String, String> {
    let top = fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let root = top.parent().ok_or("Script must have a parent directory.")?;
    let mut seen = HashSet::new();
    let mut open = HashSet::new();
    let mut size = 0;
    expand(&top, root, &mut seen, &mut open, &mut size, 0)
}

fn expand(
    file: &Path,
    root: &Path,
    seen: &mut HashSet<PathBuf>,
    open: &mut HashSet<PathBuf>,
    size: &mut usize,
    depth: usize,
) -> Result<String, String> {
    if !file.starts_with(root) {
        return Err("Module resolved outside the script directory.".into());
    }
    if open.contains(file) {
        return Err(format!("Circular module import: {}", file.display()));
    }
    if seen.contains(file) {
        return Ok(String::new());
    }
    if depth > MAX_DEPTH || seen.len() + open.len() >= MAX_FILES {
        return Err("Script import limit exceeded.".into());
    }
    open.insert(file.into());
    let source = session::read_source(file)?;
    *size = size
        .checked_add(source.len())
        .ok_or("Script imports exceed 1 MiB.")?;
    if *size > MAX_SOURCE {
        return Err("Script imports exceed 1 MiB.".into());
    }
    let mut script = String::new();
    for (row, line) in source.lines().enumerate() {
        let prefix = line.trim_start();
        if let Some(reference) = prefix
            .strip_prefix("use ")
            .or_else(|| prefix.strip_prefix("use\t"))
        {
            let reference = reference
                .trim()
                .strip_prefix('"')
                .and_then(|p| p.split_once('"'))
                .filter(|(_, trailing)| {
                    let tail = trailing.trim();
                    tail.is_empty() || tail.starts_with('#')
                })
                .map(|(path, _)| path)
                .ok_or_else(|| {
                    format!(
                        "{}:{}: expected use \"relative.kalker\"",
                        file.display(),
                        row + 1
                    )
                })?;
            let relative = Path::new(reference);
            if relative.extension().and_then(|v| v.to_str()) != Some("kalker")
                || relative
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_)))
            {
                return Err(format!(
                    "{}:{}: import must use a relative .kalker path without '..'",
                    file.display(),
                    row + 1
                ));
            }
            let candidate = file.parent().ok_or("No script directory.")?.join(relative);
            let resolved = fs::canonicalize(&candidate)
                .map_err(|e| format!("{}: {e}", candidate.display()))?;
            script.push_str(&expand(&resolved, root, seen, open, size, depth + 1)?);
        } else {
            script.push_str(line.split_once('#').map_or(line, |(before, _)| before));
        }
        script.push('\n');
    }
    open.remove(file);
    seen.insert(file.into());
    Ok(script)
}

fn decimal_literal(text: &str) -> bool {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (mantissa, exponent) = unsigned
        .split_once(['e', 'E'])
        .map_or((unsigned, None), |(a, b)| (a, Some(b)));
    if let Some(exponent) = exponent {
        if exponent
            .parse::<i32>()
            .map_or(true, |e| e.unsigned_abs() > 1_000_000)
        {
            return false;
        }
    }
    let mut dot = false;
    let mut digits = 0;
    for c in mantissa.bytes() {
        if c == b'.' && !dot {
            dot = true;
        } else if c.is_ascii_digit() {
            digits += 1;
        } else {
            return false;
        }
    }
    digits > 0
}

/// Bounded, numeric-only CSV. No executable expressions or spreadsheet formula cells.
pub fn import_csv(path: &str, json: bool) -> Result<(), String> {
    let source = session::read_source(Path::new(path))?;
    let mut rows = Vec::new();
    let mut width = None;
    for (index, line) in source.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let row: Vec<&str> = line.split(',').map(str::trim).collect();
        if row.len() > 256 || rows.len() >= 256 || row.iter().any(|s| !decimal_literal(s)) {
            return Err(
                format!("{path}:{}: {}",index+1,tr(
                "CSV requires finite decimal numbers and at most 256 rows and columns.",
                "CSV должен содержать конечные десятичные числа и не более 256 строк и столбцов.")),
            );
        }
        if width.is_some_and(|n| n != row.len()) {
            return Err(format!(
                "{path}:{}: {}",
                index + 1,
                tr(
                    "Inconsistent CSV row width.",
                    "Неодинаковое число столбцов CSV."
                )
            ));
        }
        width = Some(row.len());
        rows.push(row);
    }
    if rows.is_empty() {
        return Err(tr("CSV is empty.", "CSV пуст.").into());
    }
    if json {
        // Preserve the literal decimal strings and the one-row/one-column shape.
        let data = rows
            .iter()
            .map(|row| {
                let cells = row
                    .iter()
                    .map(|value| {
                        format!(
                            "{{\"type\":\"number\",\"real\":{},\"imaginary\":\"0\",\"unit\":null}}",
                            output::quote(value)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                format!("[{cells}]")
            })
            .collect::<Vec<_>>()
            .join(",");
        println!("{{\"schema\":1,\"result\":{{\"value\":{{\"type\":\"matrix\",\"rows\":[{data}]}},\"exact\":null,\"approximate\":false,\"explanation\":\"Imported decimal CSV literals.\"}}}}");
    } else {
        println!(
            "matrix([ {} ])",
            rows.iter()
                .map(|row| format!(
                    "[{}]",
                    row.iter()
                        .map(|s| s.strip_prefix('+').unwrap_or(s))
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    Ok(())
}

pub fn export_csv(context: &mut parser::Context, expr: &str, precision: u32) -> Result<(), String> {
    use kalk::kalk_value::KalkValue;
    let result = output::evaluate(context, expr, precision, 10)?.ok_or(tr(
        "Expected a numeric result.",
        "Ожидается числовой результат.",
    ))?;
    let data: Vec<&[KalkValue]> = match result.value() {
        KalkValue::Matrix(rows) => rows.iter().map(Vec::as_slice).collect(),
        KalkValue::Vector(row) => vec![row],
        other => vec![std::slice::from_ref(other)],
    };
    if data.is_empty()
        || data
            .iter()
            .any(|row| row.is_empty() || row.len() != data[0].len())
    {
        return Err(tr(
            "CSV output requires a nonempty rectangular result.",
            "Для CSV нужен непустой прямоугольный результат.",
        )
        .into());
    }
    let mut lines = Vec::new();
    for row in data {
        let mut fields = Vec::new();
        for field in row {
            match field {
                KalkValue::Number(real, imaginary, None)
                    if imaginary == &0.0 && real.is_finite() =>
                {
                    let literal = real.to_string();
                    if !decimal_literal(&literal) {
                        return Err(tr(
                            "CSV exponent exceeds its supported range.",
                            "Показатель CSV вне допустимого диапазона.",
                        )
                        .into());
                    }
                    fields.push(literal)
                }
                _ => {
                    return Err(tr(
                        "CSV output requires finite real values without units.",
                        "Для CSV нужны конечные действительные числа без единиц измерения.",
                    )
                    .into())
                }
            }
        }
        lines.push(fields.join(","));
    }
    let output = lines.join("\n");
    if output.len() >= MAX_SOURCE {
        return Err(tr("CSV output exceeds 1 MiB.", "Размер CSV превышает 1 МиБ.").into());
    }
    println!("{output}");
    Ok(())
}

pub fn check_answer(
    context: &mut parser::Context,
    expected: &str,
    answer: &str,
    precision: u32,
) -> Result<(), String> {
    use kalk::ast::Stmt;
    use kalk::kalk_value::KalkValue;
    let expression = |context: &mut parser::Context, text: &str| {
        let statements =
            parser::parse(&mut context.fork(), text).map_err(|e| e.localized(active()))?;
        if !matches!(&statements[..], [Stmt::Expr(_)]) {
            return Err(tr(
                "Use a single expression for each answer.",
                "С каждой стороны нужно одно выражение.",
            )
            .into());
        }
        let value = output::evaluate(&mut context.fork(), text, precision, 10)?
            .ok_or(tr("Expected a value.", "Ожидается результат."))?;
        if !matches!(value.value(), KalkValue::Number(..)) || !value.value().is_finite() {
            return Err(tr(
                "Answer checking requires finite scalar results.",
                "Для проверки нужны конечные скалярные результаты.",
            )
            .into());
        }
        Ok::<_, String>(value)
    };
    let a = expression(context, expected)?;
    let b = expression(context, answer)?;
    if a.value().get_unit() != b.value().get_unit() {
        return Err(tr("Answer units differ.", "Единицы в ответах различаются.").into());
    }
    // Textual exact forms come only from established exact rules, never from decimal similarity.
    if let (Some(a_exact), Some(b_exact)) = (a.exact_form(), b.exact_form()) {
        if a_exact == b_exact {
            println!(
                "{}",
                tr("Answers are exactly equal.", "Ответы точно совпадают.")
            );
            return Ok(());
        }
    }
    let delta = expression(context, &format!("({expected})-({answer})"))?;
    if let Some(exact) = delta.exact_form() {
        if exact == "0" {
            println!(
                "{}",
                tr("Answers are exactly equal.", "Ответы точно совпадают.")
            );
            return Ok(());
        }
        return Err(tr(
            "Answers are proven different.",
            "Ответы доказуемо различаются.",
        )
        .into());
    }
    let norm = |r: &kalk::calculation_result::CalculationResult| {
        let KalkValue::Number(re, im, _) = r.value() else {
            unreachable!("scalar is checked above");
        };
        re.clone().hypot(im)
    };
    let difference = norm(&delta);
    let scale = norm(&a).max(&norm(&b)).clone();
    if scale.is_finite() && difference.is_finite() && difference <= scale * 1e-10 {
        println!(
            "{} {difference:.6e}",
            tr(
                "Numerically close, not proven equal; absolute difference:",
                "Численно близки, равенство не доказано. Абсолютное расхождение:"
            )
        );
        Ok(())
    } else {
        Err(tr(
            "Answers differ at the comparison precision.",
            "Ответы различаются при точности сравнения.",
        )
        .into())
    }
}
