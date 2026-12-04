use crate::{
    language::{active, tr},
    output, session,
};
use kalk::{kalk_value::ScientificNotationFormat, parser};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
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
    let mut loader = ScriptLoader {
        root,
        seen: HashSet::new(),
        open: HashSet::new(),
        exports: BTreeMap::new(),
        alias_paths: BTreeMap::new(),
        bytes: 0,
    };
    loader.expand(&top, None, None, 0)
}

struct ScriptLoader<'a> {
    root: &'a Path,
    seen: HashSet<(PathBuf, Option<String>)>,
    open: HashSet<PathBuf>,
    exports: BTreeMap<String, BTreeSet<String>>,
    alias_paths: BTreeMap<String, PathBuf>,
    bytes: usize,
}

impl ScriptLoader<'_> {
    fn expand(
        &mut self,
        file: &Path,
        alias: Option<&str>,
        scope: Option<&str>,
        depth: usize,
    ) -> Result<String, String> {
        use kalk::script_namespace;
        if !file.starts_with(self.root) {
            return Err("Module resolved outside the script directory.".into());
        }
        if self.open.contains(file) {
            return Err(format!("Circular module import: {}", file.display()));
        }
        let key = (file.to_owned(), alias.or(scope).map(str::to_owned));
        if let Some(name) = alias {
            if !script_namespace::valid_name(name)
                || self
                    .alias_paths
                    .get(name)
                    .is_some_and(|previous| previous != file)
            {
                return Err(format!("Duplicate or invalid module alias: {name}"));
            }
            self.alias_paths
                .entry(name.into())
                .or_insert_with(|| file.into());
        }
        if self.seen.contains(&key) {
            return Ok(String::new());
        }
        if depth > MAX_DEPTH || self.seen.len() + self.open.len() >= MAX_FILES {
            return Err("Script import limit exceeded.".into());
        }
        self.open.insert(file.into());
        let source = session::read_source(file)?;
        self.bytes = self
            .bytes
            .checked_add(source.len())
            .ok_or("Script imports exceed 1 MiB.")?;
        if self.bytes > MAX_SOURCE {
            return Err("Script imports exceed 1 MiB.".into());
        }
        let mut script = String::new();
        for (row, line) in source.lines().enumerate() {
            let prefix = line.trim_start();
            if let Some(reference) = prefix
                .strip_prefix("use ")
                .or_else(|| prefix.strip_prefix("use\t"))
            {
                let (reference, tail) = reference
                    .trim()
                    .strip_prefix('"')
                    .and_then(|p| p.split_once('"'))
                    .ok_or_else(|| {
                        format!(
                            "{}:{}: expected use \"relative.kalker\" [as name]",
                            file.display(),
                            row + 1
                        )
                    })?;
                let tail = tail
                    .split_once('#')
                    .map_or(tail, |(before, _)| before)
                    .trim();
                let child_alias = if tail.is_empty() {
                    None
                } else {
                    let rest = tail
                        .strip_prefix("as ")
                        .ok_or("An import alias must be written as: as name")?
                        .trim();
                    if scope.is_some() || alias.is_some() {
                        return Err(
                            "An aliased module may include only unaliased definition files.".into(),
                        );
                    }
                    Some(rest)
                };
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
                script.push_str(&self.expand(
                    &resolved,
                    child_alias,
                    alias.or(scope),
                    depth + 1,
                )?);
            } else {
                let line = line.split_once('#').map_or(line, |(before, _)| before);
                if line.contains("::") {
                    if scope.is_some() || alias.is_some() {
                        return Err("An aliased module cannot refer to other namespaces.".into());
                    }
                    script.push_str(
                        &script_namespace::link_references(line, &self.exports).map_err(|e| {
                            format!("{}:{}: {}", file.display(), row + 1, e.localized(active()))
                        })?,
                    );
                } else {
                    script.push_str(line);
                }
            }
            script.push('\n');
        }
        self.open.remove(file);
        self.seen.insert(key);
        if let Some(alias) = alias {
            let (rewritten, exports) = script_namespace::qualify(&script, alias)
                .map_err(|e| format!("{}: {}", file.display(), e.localized(active())))?;
            self.exports.insert(alias.into(), exports);
            return Ok(rewritten);
        }
        Ok(script)
    }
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
    use kalk::kalk_value::KalkValue as Value;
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
        output::evaluate(&mut context.fork(), text, precision, 10)?
            .ok_or_else(|| tr("Expected a value.", "Ожидается результат.").to_owned())
    };
    let a = expression(context, expected)?;
    let b = expression(context, answer)?;
    let signatures = (
        parser::answer_signature(context, expected),
        parser::answer_signature(context, answer),
    );
    let yes = tr("Answers are exactly equal.", "Ответы точно совпадают.");
    let no = tr(
        "Answers are proven different.",
        "Ответы доказуемо различаются.",
    );
    if let (Some(a), Some(b)) = signatures {
        if a == b {
            println!("{yes}");
            return Ok(());
        }
        return Err(no.into());
    }
    if let (Some(x), Some(y)) = (a.exact_form(), b.exact_form()) {
        if x == y {
            println!("{yes}");
            return Ok(());
        }
    }
    if let (Value::Boolean(x), Value::Boolean(y)) = (a.value(), b.value()) {
        if x == y {
            println!("{yes}");
            return Ok(());
        }
        return Err(no.into());
    }
    fn close(
        a: &Value,
        b: &Value,
        largest: &mut kalk::kalk_value::KalkFloat,
        depth: usize,
    ) -> Result<bool, String> {
        if depth > 64 {
            return Err("Answer structure is nested too deeply.".into());
        }
        match (a, b) {
            (Value::Number(ar, ai, au), Value::Number(br, bi, bu)) if au == bu => {
                if !a.is_finite() || !b.is_finite() {
                    return Err(tr(
                        "Answer components must be finite.",
                        "Компоненты ответа должны быть конечными.",
                    )
                    .into());
                }
                let delta = (ar.clone() - br).hypot(&(ai.clone() - bi));
                let scale = ar.clone().hypot(ai).max(&br.clone().hypot(bi)).clone();
                if delta > *largest {
                    *largest = delta.clone();
                }
                Ok(delta.is_finite() && delta <= scale * 1e-10)
            }
            (Value::Vector(a), Value::Vector(b)) if a.len() == b.len() => {
                let mut all = true;
                for (a, b) in a.iter().zip(b) {
                    all &= close(a, b, largest, depth + 1)?;
                }
                Ok(all)
            }
            (Value::Matrix(a), Value::Matrix(b))
                if a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.len() == b.len()) =>
            {
                let mut all = true;
                for (a, b) in a.iter().flatten().zip(b.iter().flatten()) {
                    all &= close(a, b, largest, depth + 1)?;
                }
                Ok(all)
            }
            (Value::Boolean(a), Value::Boolean(b)) => Ok(a == b),
            _ => Err(tr(
                "Answer shape, type or units differ.",
                "Тип, форма или единицы ответа различаются.",
            )
            .into()),
        }
    }
    let mut largest = kalk::kalk_value::KalkFloat::with_val(53, 0);
    if close(a.value(), b.value(), &mut largest, 0)? {
        println!(
            "{} {largest:.6e}",
            tr(
                "Numerically close, not proven equal; maximum absolute difference:",
                "Численно близки, равенство не доказано. Максимальное абсолютное расхождение:"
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

/// Parser-only diagnostics for editors. Always speak one JSON record and
/// never load project startup defaults or evaluate the document.
pub fn editor_check() -> Result<(), String> {
    let mut bytes = Vec::new();
    io::stdin()
        .lock()
        .take((MAX_SOURCE + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_SOURCE {
        emit_error("input_too_large", "Editor input exceeds 1 MiB.");
        return Ok(());
    }
    let source = match std::str::from_utf8(&bytes) {
        Ok(source) => source,
        Err(_) => {
            emit_error("invalid_utf8", "Editor input must be UTF-8.");
            return Ok(());
        }
    };
    let mut context = parser::Context::new();
    fn diagnostic(line: usize, column: usize, code: &str, message: &str) {
        println!("{{\"schema\":1,\"diagnostics\":[{{\"line\":{line},\"column\":{column},\"code\":{},\"message\":{}}}]}}",
            output::quote(code),output::quote(message));
    }
    let mut aliases = BTreeSet::new();
    let mut lines = Vec::new();
    for (row, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(reference) = trimmed
            .strip_prefix("use ")
            .or_else(|| trimmed.strip_prefix("use\t"))
        {
            let args = reference
                .trim()
                .strip_prefix('"')
                .and_then(|p| p.split_once('"'));
            let Some((file, rest)) = args else {
                diagnostic(
                    row,
                    0,
                    "syntax_error",
                    tr(
                        "Expected a quoted relative module path.",
                        "Ожидается относительный путь к модулю в кавычках.",
                    ),
                );
                return Ok(());
            };
            let file = Path::new(file);
            if file.extension().and_then(|p| p.to_str()) != Some("kalker")
                || file
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_)))
            {
                diagnostic(
                    row,
                    0,
                    "syntax_error",
                    tr(
                        "Module import must name a relative .kalker file.",
                        "Для импорта нужен относительный путь к файлу .kalker.",
                    ),
                );
                return Ok(());
            }
            let rest = rest.split_once('#').map_or(rest, |(a, _)| a).trim();
            if !rest.is_empty() {
                let Some(alias) = rest
                    .strip_prefix("as ")
                    .map(str::trim)
                    .filter(|a| kalk::script_namespace::valid_name(a))
                else {
                    diagnostic(
                        row,
                        0,
                        "syntax_error",
                        tr(
                            "Expected as followed by a module alias.",
                            "Ожидается as, затем имя модуля.",
                        ),
                    );
                    return Ok(());
                };
                if !aliases.insert(alias.to_owned()) {
                    diagnostic(
                        row,
                        0,
                        "syntax_error",
                        tr("Duplicate module alias.", "Имя модуля уже использовано."),
                    );
                    return Ok(());
                }
            }
            lines.push(String::new());
        } else {
            let code = line.split_once('#').map_or(line, |(a, _)| a);
            match kalk::script_namespace::mask_links_for_editor(code, &aliases) {
                Ok(line) => lines.push(line),
                Err(e) => {
                    diagnostic(row, 0, e.code(), &e.localized(active()));
                    return Ok(());
                }
            }
        }
    }
    let source = lines.join("\n");
    if let Err(error) = parser::parse(&mut context, &source) {
        let offset = context.error_offset().unwrap_or(0);
        let prefix: String = source.chars().take(offset).collect();
        let line = prefix.bytes().filter(|&b| b == b'\n').count();
        let column = prefix
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .encode_utf16()
            .count();
        println!("{{\"schema\":1,\"diagnostics\":[{{\"line\":{line},\"column\":{column},\"code\":{},\"message\":{}}}]}}",
            output::quote(error.code()),output::quote(&error.localized(active())));
    } else {
        println!("{{\"schema\":1,\"diagnostics\":[]}}");
    }
    Ok(())
}
