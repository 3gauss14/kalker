use crate::language::{active, russian, set, tr};
use crate::output;
use crate::output::print_err;
use ansi_term::Colour::{self, Cyan};
use kalk::kalk_value::ScientificNotationFormat;
use kalk::locale::Locale;
use kalk::parser;
use lazy_static::lazy_static;
use regex::Captures;
use regex::Regex;
use rustyline::completion::Completer;
use rustyline::config::Configurer;
use rustyline::error::ReadlineError;
use rustyline::highlight::Highlighter;
use rustyline::hint::Hinter;
use rustyline::validate::MatchingBracketValidator;
use rustyline::validate::ValidationContext;
use rustyline::validate::ValidationResult;
use rustyline::validate::Validator;
use rustyline::{Editor, Helper};
use std::borrow::Cow;
use std::borrow::Cow::Owned;
use std::collections::HashMap;
use std::fs;

struct Context {
    base: u8,
    mode: ScientificNotationFormat,
    style: output::Style,
    precision: u32,
    initial: parser::Context,
    session: crate::session::Session,
    last: Option<kalk::calculation_result::CalculationResult>,
}

pub fn start(
    parser: &mut parser::Context,
    precision: u32,
    format: ScientificNotationFormat,
    no_leading_equal: bool,
    style: output::Style,
) {
    let mut editor = Editor::<RLHelper>::new();
    editor.set_helper(Some(RLHelper {
        highlighter: LineHighlighter {},
        validator: MatchingBracketValidator::new(),
    }));
    editor.set_max_history_size(30);

    // Load history
    let mut history_path = None;
    if let Some(cache_path) = dirs::cache_dir() {
        let mut cache_path = cache_path;
        cache_path.push("kalker");
        if fs::create_dir_all(cache_path.as_path()).is_ok() {
            cache_path.push("history.txt");
            let history = cache_path.into_os_string().into_string().unwrap();
            editor.load_history(&history).ok();
            history_path = Some(history)
        }
    }

    // If in tty, print the welcome message
    let interactive = atty::is(atty::Stream::Stdin) && atty::is(atty::Stream::Stdout);
    if interactive {
        println!("kalker");
        println!(
            "{}",
            ansi_term::Color::Fixed(246).paint(tr(
                "Type 'help' for instructions.",
                "Введи help для справки."
            ))
        );
    }

    let mut repl = Context {
        base: 10u8,
        mode: format,
        style,
        precision,
        initial: parser.fork(),
        session: crate::session::Session::default(),
        last: None,
    };

    loop {
        let prompt = if !interactive {
            String::new()
        } else if cfg!(windows) {
            String::from(">> ")
        } else {
            Cyan.paint(">> ").to_string()
        };
        let readline = editor.readline(&prompt);

        match readline {
            Ok(input) => {
                if input.trim() == "exit" {
                    break;
                }
                editor.add_history_entry(input.as_str());
                if let Err(error) = eval_repl(&mut repl, parser, &input, no_leading_equal) {
                    print_err(&error);
                }
            }
            Err(ReadlineError::Interrupted) => continue,
            _ => break,
        }
    }

    if let Some(history_path) = history_path {
        editor.save_history(&history_path).ok();
    }
}

pub(crate) fn help_query(input: &str) -> Option<&str> {
    let input = input.trim();
    let mut parts = input.splitn(2, char::is_whitespace);
    match parts.next()? {
        "help" | ":help" => Some(parts.next().unwrap_or("").trim()),
        _ => None,
    }
}

fn eval_repl(
    repl: &mut self::Context,
    parser: &mut parser::Context,
    input: &str,
    no_leading_equal: bool,
) -> Result<(), String> {
    let _evaluation = crate::interrupt::Evaluation::begin();
    let input = input.trim();
    if let Some(query) = help_query(input) {
        println!("{}", crate::help::render_for(query, active()));
        return Ok(());
    }
    let bare_vagabnd = input == "vagabnd" && !parser.has_variable("vagabnd");
    if crate::easter_eggs::run(input, bare_vagabnd) {
        return Ok(());
    }
    if let Some(plot) = crate::plot::run(input, parser, repl.precision) {
        println!("{}", plot?);
        return Ok(());
    }

    let (cmd, arg) = input
        .split_once(char::is_whitespace)
        .map_or((input, ""), |(c, a)| (c, a.trim()));
    match cmd {
        "" => return Ok(()),
        "clear" if arg.is_empty() => {
            print!("\x1B[2J");
            return Ok(());
        }
        ":lang" => {
            let lang = Locale::from_tag(arg).ok_or("Языки / Languages: :lang ru, :lang en")?;
            set(lang);
            println!(
                "{}",
                tr("Interface language: English.", "Язык интерфейса: русский.")
            );
            return Ok(());
        }
        ":why" if arg.is_empty() => {
            println!(
                "{}",
                repl.last.as_ref().map_or_else(
                    || tr("No previous result.", "Предыдущего результата пока нет.").into(),
                    |r| r.explanation_language(active().tag())
                )
            );
            return Ok(());
        }
        ":format" => {
            repl.style = output::Style::parse(arg).ok_or(tr(
                "Usage: :format pretty|raw|json|latex|markdown",
                "Формат: :format pretty|raw|json|latex|markdown",
            ))?;
            return Ok(());
        }
        ":digits" => {
            let digits = arg
                .parse()
                .map_err(|_| tr("Usage: :digits N", "Формат: :digits N"))?;
            repl.precision = crate::digit_precision(digits)?;
            return Ok(());
        }
        ":timeout" => {
            let millis: u32 = arg.parse().map_err(|_| {
                tr(
                    "Usage: :timeout MS (0 disables the limit)",
                    "Формат: :timeout MS (0 отключает лимит)",
                )
            })?;
            let limit = if millis == 0 { None } else { Some(millis) };
            *parser = parser.fork().set_timeout(limit);
            repl.initial = repl.initial.fork().set_timeout(limit);
            return Ok(());
        }
        ":save" => {
            repl.session.save(arg)?;
            println!("{} {arg}", tr("Saved session:", "Сессия сохранена:"));
            return Ok(());
        }
        ":load" => {
            let restored = crate::session::Session::read(arg)?;
            let mut candidate = repl.initial.fork();
            let mut last = None;
            for step in restored.chunks() {
                let (bits, source) = step?;
                if let Some(result) = output::evaluate(&mut candidate, source, bits, repl.base)? {
                    last = Some(result);
                }
            }
            *parser = candidate;
            repl.session = restored;
            repl.last = last;
            println!("{} {arg}", tr("Loaded session:", "Сессия загружена:"));
            return Ok(());
        }
        ":run" => {
            let source = crate::session::read_source(std::path::Path::new(arg))?;
            return evaluate(
                repl,
                parser,
                &crate::session::uncomment(&source),
                no_leading_equal,
            );
        }
        "load" if !arg.is_empty() => {
            let file = crate::get_input_file_by_name(arg).ok_or_else(|| {
                if russian() {
                    format!("Не удалось найти «{arg}»")
                } else {
                    format!("Unable to find '{arg}'")
                }
            })?;
            let source = crate::session::read_source(std::path::Path::new(&file))?;
            let source = crate::session::uncomment(&source);
            output::evaluate(parser, &source, repl.precision, repl.base)?;
            repl.session.remember(&source, repl.precision);
            return Ok(());
        }
        "base" if !arg.is_empty() && !arg.contains(char::is_whitespace) => {
            repl.base = arg
                .parse::<u8>()
                .ok()
                .filter(|x| (2..=36).contains(x))
                .ok_or(tr(
                    "Invalid number base. Expected an integer between 2 and 36.",
                    "Основание системы счисления должно быть целым числом от 2 до 36.",
                ))?;
            return Ok(());
        }
        "mode" => {
            repl.mode = match arg {
                "normal" => ScientificNotationFormat::Normal,
                "eng" => ScientificNotationFormat::Engineering,
                _ => {
                    return Err(tr(
                        "Invalid mode. Use `mode normal` or `mode eng`.",
                        "Недопустимый режим. Используй `mode normal` или `mode eng`.",
                    )
                    .into())
                }
            };
            return Ok(());
        }
        _ if cmd.starts_with(':') => {
            return Err(if russian() {
                format!("Неизвестная команда: {cmd}. Введи help.")
            } else {
                format!("Unknown command: {cmd}. Try help.")
            })
        }
        _ => {}
    }
    evaluate(repl, parser, input, no_leading_equal)
}

fn evaluate(
    repl: &mut Context,
    parser: &mut parser::Context,
    input: &str,
    no_leading_equal: bool,
) -> Result<(), String> {
    let result = output::evaluate(parser, input, repl.precision, repl.base)?;
    output::render(result.as_ref(), repl.style, repl.mode, no_leading_equal);
    repl.session.remember(input, repl.precision);
    if result.is_some() {
        repl.last = result;
    }
    Ok(())
}

struct LineHighlighter {}

impl Highlighter for LineHighlighter {
    fn highlight<'l>(&self, line: &'l str, _: usize) -> Cow<'l, str> {
        let mut coloured = line.to_string();

        let reg = Regex::new(
            r"(?x)
            (?P<op>([+\-/*%^!×÷⋅∧∨¬ᵀ]|if|otherwise|\b(and|or|mod|true|false|not)\b|load|exit|clear|help)) |
            (?P<radix>0[box][a-zA-Z0-9]+) |
            (?P<identifier>[^!-@\s_|^⌊⌋⌈⌉\[\]\{\}⟦⟧≠≥≤⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ᵀ]+(_\d+)?)",
        )
        .unwrap();

        coloured = reg
            .replace_all(&coloured, |caps: &Captures| {
                if let Some(cap) = caps.name("identifier") {
                    match cap.as_str() {
                        "rad" | "deg" | "°" => Colour::Yellow.paint(cap.as_str()).to_string(),
                        _ => Colour::Fixed(32).paint(cap.as_str()).to_string(),
                    }
                } else if let Some(cap) = caps.name("op") {
                    Colour::Fixed(172).paint(cap.as_str()).to_string()
                } else {
                    caps[0].to_string()
                }
            })
            .to_string();

        Owned(coloured)
    }
}

struct RLHelper {
    highlighter: LineHighlighter,
    validator: MatchingBracketValidator,
}

impl Helper for RLHelper {}

lazy_static! {
    pub static ref COMPLETION_FUNCS: HashMap<&'static str, &'static str> = {
        let mut m = HashMap::new();
        m.insert("ceil", "⌈⌉");
        m.insert("deg", "°");
        m.insert("floor", "⌊⌋");
        m.insert("gamma", "Γ");
        m.insert("sum", "Σ()");
        m.insert("prod", "∏()");
        m.insert("integrate", "∫()");
        m.insert("integral", "∫()");
        m.insert("phi", "ϕ");
        m.insert("pi", "π");
        m.insert("sqrt", "√");
        m.insert("tau", "τ");
        m.insert("(", "()");
        m.insert("[[", "⟦⟧");
        m.insert("!=", "≠");
        m.insert(">=", "≥");
        m.insert("<=", "≤");
        m.insert(" and", " ∧");
        m.insert(" or", " ∨");
        m.insert(" not", " ¬");
        m.insert("*", "×");
        m.insert("/", "÷");
        m.insert("^T", "ᵀ");
        m.insert("asin", "sin⁻¹()");
        m.insert("acos", "cos⁻¹()");
        m.insert("atan", "tan⁻¹()");
        m.insert("acot", "cot⁻¹()");
        m.insert("acsc", "csc⁻¹()");
        m.insert("asec", "sec⁻¹()");
        m.insert("asinh", "sinh⁻¹()");
        m.insert("acosh", "cosh⁻¹()");
        m.insert("atanh", "tanh⁻¹()");
        m.insert("acoth", "coth⁻¹()");
        m.insert("acsch", "csch⁻¹()");
        m.insert("asech", "sech⁻¹()");
        m.insert("cbrt", "∛");
        m
    };
}

impl Completer for RLHelper {
    type Candidate = String;
    fn complete(
        &self,
        line: &str,
        pos: usize,
        _ctx: &rustyline::Context<'_>,
    ) -> Result<(usize, Vec<Self::Candidate>), ReadlineError> {
        let slice = &line[..pos];
        if let Some(prefix) = help_query(slice) {
            if slice.chars().any(char::is_whitespace) {
                let start = pos - prefix.len();
                let candidates = crate::help::completion_candidates(prefix)
                    .into_iter()
                    .map(str::to_owned)
                    .collect();
                return Ok((start, candidates));
            }
        }
        for key in COMPLETION_FUNCS.keys() {
            let slice = &line[..pos];
            if slice.ends_with(key) {
                let value = *COMPLETION_FUNCS.get(key).unwrap();
                return Ok((pos - key.len(), vec![value.to_string()]));
            }

            // If the key starts with a space, it should also be expanded
            // if it is at the start of the line. To do this, the strings
            // are compared with the space removed in these situations.
            if key.starts_with(' ') && slice.len() == key.len() - 1 && slice == &key[1..] {
                let value = &(*COMPLETION_FUNCS.get(key).unwrap())[1..];
                return Ok((pos - (key.len() - 1), vec![value.to_string()]));
            }

            let mut subscript_digits = String::new();
            for c in slice.chars().rev() {
                if c.is_ascii_digit() {
                    subscript_digits.insert(0, c);
                } else {
                    break;
                }
            }

            let subscript_char_count = subscript_digits.chars().count();
            if subscript_char_count > 0 && pos - subscript_char_count > 0 {
                let value = kalk::text_utils::normal_to_subscript(subscript_digits.chars());
                return Ok((pos - subscript_char_count - 1, vec![value]));
            }
        }

        let prefix: String = slice
            .chars()
            .rev()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if prefix.is_empty() {
            return Ok((pos, Vec::new()));
        }
        let candidates = crate::help::function_candidates(&prefix)
            .into_iter()
            .map(|name| format!("{name}()"))
            .collect();
        Ok((pos - prefix.len(), candidates))
    }

    fn update(&self, line: &mut rustyline::line_buffer::LineBuffer, start: usize, elected: &str) {
        let count = line.as_str()[start..line.pos()].chars().count();
        line.backspace(count);
        line.insert_str(line.pos(), elected);
        line.move_forward(if elected.ends_with(')') || elected.ends_with('⟧') {
            elected.chars().count() - 1
        } else {
            elected.chars().count()
        });
    }
}

impl Highlighter for RLHelper {
    fn highlight_hint<'h>(&self, hint: &'h str) -> Cow<'h, str> {
        Owned(Colour::Fixed(244).paint(hint).to_string())
    }

    fn highlight<'l>(&self, line: &'l str, pos: usize) -> Cow<'l, str> {
        self.highlighter.highlight(line, pos)
    }

    fn highlight_candidate<'c>(
        &self,
        candidate: &'c str,
        _completion: rustyline::CompletionType,
    ) -> Cow<'c, str> {
        self.highlighter.highlight(candidate, 0)
    }

    fn highlight_char(&self, line: &str, _: usize) -> bool {
        !line.is_empty()
    }
}

impl Hinter for RLHelper {
    type Hint = String;

    fn hint(&self, _: &str, _: usize, _: &rustyline::Context) -> Option<String> {
        None
    }
}

impl Validator for RLHelper {
    fn validate(&self, ctx: &mut ValidationContext) -> Result<ValidationResult, ReadlineError> {
        let mut group_symbol_count = vec![0i32, 0i32, 0i32];

        for c in ctx.input().chars() {
            match c {
                '⌈' | '⌉' => group_symbol_count[0] += 1,
                '⌊' | '⌋' => group_symbol_count[1] += 1,
                '|' => group_symbol_count[2] += 1,
                _ => (),
            }
        }

        if !group_symbol_count.into_iter().all(|x| x % 2 == 0) {
            Ok(ValidationResult::Incomplete)
        } else {
            self.validator.validate(ctx)
        }
    }

    fn validate_while_typing(&self) -> bool {
        self.validator.validate_while_typing()
    }
}
