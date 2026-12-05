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
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::rc::Rc;
type LastResult = Option<Rc<kalk::calculation_result::CalculationResult>>;
const UNDO_LIMIT: usize = 32;

pub(crate) struct Startup {
    pub(crate) base: u8,
    pub(crate) precision: u32,
    pub(crate) format: ScientificNotationFormat,
    pub(crate) no_leading_equal: bool,
    pub(crate) style: output::Style,
    pub(crate) timeout_ms: u32,
    pub(crate) settings: crate::config::Settings,
    pub(crate) report: crate::config::Report,
    pub(crate) abbreviations: BTreeMap<String, String>,
}

#[derive(Default)]
struct Suggestions {
    abbreviations: BTreeMap<String, String>,
    definitions: Vec<(String, &'static str)>,
    signatures: BTreeMap<String, String>,
}

fn user_signatures(parser: &mut parser::Context) -> BTreeMap<String, String> {
    parser
        .user_function_signatures()
        .into_iter()
        .map(|(name, arguments)| {
            let signature = format!("{name}({})", arguments.join(", "));
            (name, signature)
        })
        .collect()
}

struct Snapshot {
    parser: parser::Context,
    session: crate::session::Session,
    last: LastResult,
}

struct Context {
    base: u8,
    mode: ScientificNotationFormat,
    style: output::Style,
    precision: u32,
    initial: parser::Context,
    session: crate::session::Session,
    last: LastResult,
    undo: VecDeque<Snapshot>,
    redo: VecDeque<Snapshot>,
    report: crate::config::Report,
    suggestions: Rc<RefCell<Suggestions>>,
    history: crate::history::History,
    preview: String,
    autosave: bool,
    recovery_pending: bool,
    warned_about_autosave: bool,
    timeout: Option<u32>,
}

pub(crate) fn start(parser: &mut parser::Context, startup: Startup) {
    let Startup {
        base,
        precision,
        format,
        no_leading_equal,
        style,
        settings,
        report,
        timeout_ms,
        abbreviations,
    } = startup;
    let suggestions = Rc::new(RefCell::new(Suggestions {
        abbreviations,
        definitions: parser.user_definitions(),
        signatures: user_signatures(parser),
    }));
    let interactive = atty::is(atty::Stream::Stdin) && atty::is(atty::Stream::Stdout);
    let persist_history = settings.history_save.unwrap_or(interactive);
    let mut history =
        crate::history::History::open(settings.history_size.unwrap_or(200), persist_history);
    let mut editor = Editor::<RLHelper>::new();
    editor.set_helper(Some(RLHelper {
        highlighter: LineHighlighter {},
        pretty_input: interactive && std::env::var_os("KALKER_ASCII_INPUT").is_none(),
        validator: MatchingBracketValidator::new(),
        suggestions: Rc::clone(&suggestions),
    }));
    editor.set_max_history_size(history.capacity);
    editor.bind_sequence(
        rustyline::KeyEvent::ctrl('R'),
        rustyline::Cmd::ReverseSearchHistory,
    );
    let mut loaded_legacy = false;
    if history.capacity > 0 && persist_history && history.inputs().next().is_none() {
        if let Some(directory) = crate::distribution::history_dir() {
            let legacy = directory.join("history.txt");
            if legacy
                .metadata()
                .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= 1_048_576)
                && editor.load_history(&legacy).is_ok()
            {
                for input in editor.history().iter() {
                    history.push(input, "");
                }
                loaded_legacy = true;
            }
        }
    }
    if !loaded_legacy {
        for input in history.inputs() {
            editor.add_history_entry(input);
        }
    }

    // If in tty, print the welcome message.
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

    let recovery_pending = crate::session::has_recovery(report.profile.as_deref());
    if interactive && recovery_pending {
        println!(
            "{}",
            tr(
                "Autosaved session available. Use :recover or :discard-recovery.",
                "Найдена автосохранённая сессия. Используй :recover или :discard-recovery."
            )
        );
    }
    let mut repl = Context {
        base,
        mode: format,
        style,
        precision,
        initial: parser.fork(),
        session: crate::session::Session::default(),
        last: None,
        undo: VecDeque::new(),
        redo: VecDeque::new(),
        report,
        suggestions,
        history,
        preview: String::new(),
        autosave: settings.autosave.unwrap_or(false),
        recovery_pending,
        warned_about_autosave: false,
        timeout: (timeout_ms != 0).then_some(timeout_ms),
    };

    loop {
        let prompt = if !interactive {
            String::new()
        } else if let Some(prompt) = &settings.prompt {
            prompt.clone()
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
                let input = input.trim();
                if input.is_empty() {
                    continue;
                }
                repl.preview.clear();
                if let Err(error) = eval_repl(&mut repl, parser, input, no_leading_equal) {
                    print_err(&error);
                    repl.preview = tr("error", "ошибка").into();
                }
                if !command_is(input, ":history")
                    && repl.history.capacity > 0
                    && input.len() <= 4096
                {
                    editor.add_history_entry(input);
                    repl.history.push(input, &repl.preview);
                }
                let mut live = repl.suggestions.borrow_mut();
                live.definitions = parser.user_definitions();
                live.signatures = user_signatures(parser);
            }
            Err(ReadlineError::Interrupted) => continue,
            _ => break,
        }
    }

    if let Err(error) = repl.history.save() {
        print_err(&format!(
            "{} {error}",
            tr("Unable to save history:", "Не удалось записать историю:")
        ));
    }
}

fn command_is(input: &str, expected: &str) -> bool {
    input.split_whitespace().next() == Some(expected)
}

fn snapshot(repl: &Context, previous: parser::Context) -> Snapshot {
    Snapshot {
        parser: previous,
        session: repl.session.clone(),
        last: repl.last.clone(),
    }
}

fn remember_undo(repl: &mut Context, previous: parser::Context) {
    if repl.undo.len() == UNDO_LIMIT {
        repl.undo.pop_front();
    }
    repl.undo.push_back(snapshot(repl, previous));
    repl.redo.clear();
}

fn history_action(
    repl: &mut Context,
    parser: &mut parser::Context,
    undo: bool,
) -> Result<(), String> {
    let saved = if undo {
        repl.undo.pop_back()
    } else {
        repl.redo.pop_back()
    }
    .ok_or_else(|| {
        if undo {
            tr("Nothing to undo.", "Нечего отменять.")
        } else {
            tr("Nothing to redo.", "Нечего повторять.")
        }
    })?;
    let previous = std::mem::replace(parser, saved.parser.set_timeout(repl.timeout));
    let snapshot = snapshot(repl, previous);
    let queue = if undo { &mut repl.redo } else { &mut repl.undo };
    if queue.len() == UNDO_LIMIT {
        queue.pop_front();
    }
    queue.push_back(snapshot);
    repl.session = saved.session;
    repl.last = saved.last;
    repl.persist();
    println!(
        "{}",
        if undo {
            tr("Undone.", "Отменено.")
        } else {
            tr("Redone.", "Повторено.")
        }
    );
    Ok(())
}

impl Context {
    fn persist(&mut self) {
        if !self.autosave || self.recovery_pending {
            return;
        }
        if let Err(error) = self.session.autosave(self.report.profile.as_deref()) {
            if !self.warned_about_autosave {
                print_err(&format!(
                    "{} {error}",
                    tr("Autosave failed:", "Ошибка автосохранения:")
                ));
                self.warned_about_autosave = true;
            }
        } else {
            self.warned_about_autosave = false;
        }
    }

    fn set_last(&mut self, result: LastResult) {
        if let Some(result) = result {
            self.preview = printable(&result.to_string_pretty());
            self.last = Some(result);
        } else {
            self.preview = tr("definition", "определение").into();
        }
    }

    fn restore(
        &mut self,
        parser: &mut parser::Context,
        restored: crate::session::Session,
    ) -> Result<(), String> {
        let mut candidate = self.initial.fork();
        let mut last = None;
        for step in restored.chunks() {
            let (bits, source) = step?;
            if let Some(name) = source.strip_prefix(":unset ") {
                if !candidate.forget_definition(name) {
                    return Err(format!(
                        "{} {name}",
                        tr(
                            "Definition missing while restoring:",
                            "При восстановлении не найдено определение:"
                        )
                    ));
                }
            } else if let Some(result) = output::evaluate(&mut candidate, source, bits, self.base)?
            {
                last = Some(Rc::new(result));
            }
        }
        let previous = std::mem::replace(parser, candidate);
        remember_undo(self, previous);
        self.session = restored;
        self.last = last;
        Ok(())
    }
}

fn printable(text: &str) -> String {
    text.chars()
        .take(180)
        .filter_map(|c| {
            if matches!(c, '\n' | '\r') {
                Some('↵')
            } else if c == '\t' {
                Some(' ')
            } else if c.is_control() {
                None
            } else {
                Some(c)
            }
        })
        .collect()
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
            repl.report.current("language", lang.tag());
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
        ":copy" => {
            let result = repl.last.as_ref().ok_or(tr(
                "No previous result.",
                "Предыдущего результата пока нет.",
            ))?;
            output::copy_result(result, arg)?;
            println!("{}", tr("Copied.", "Скопировано."));
            return Ok(());
        }
        ":format" => {
            repl.style = output::Style::parse(arg).ok_or(tr(
                "Usage: :format pretty|raw|json|latex|markdown",
                "Формат: :format pretty|raw|json|latex|markdown",
            ))?;
            repl.report.current("format", arg);
            return Ok(());
        }
        ":autoprec" => {
            output::auto_precision(arg)?;
            repl.report.current("auto_precision", arg);
            return Ok(());
        }
        ":display" => {
            output::display_digits(arg)?;
            repl.report.current("display_digits", arg);
            return Ok(());
        }
        ":digits" => {
            let digits = arg
                .parse()
                .map_err(|_| tr("Usage: :digits N", "Формат: :digits N"))?;
            repl.precision = crate::digit_precision(digits)?;
            repl.report.current("precision_bits", repl.precision);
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
            repl.timeout = limit;
            repl.report.current("timeout_ms", millis);
            return Ok(());
        }
        ":save" => {
            repl.session.save(arg)?;
            println!("{} {arg}", tr("Saved session:", "Сессия сохранена:"));
            return Ok(());
        }
        ":load" => {
            repl.restore(parser, crate::session::Session::read(arg)?)?;
            repl.persist();
            println!("{} {arg}", tr("Loaded session:", "Сессия загружена:"));
            return Ok(());
        }
        ":run" => {
            let source = crate::batch::read_script(std::path::Path::new(arg))?;
            return evaluate(repl, parser, &source, no_leading_equal);
        }
        ":config" if arg == "show" || arg.is_empty() => {
            println!("{}", repl.report.render());
            return Ok(());
        }
        ":profiles" if arg.is_empty() => {
            if repl.report.profiles.is_empty() {
                println!("{}", tr("No profiles configured.", "Профили не настроены."));
            }
            for profile in &repl.report.profiles {
                println!(
                    "{} {profile}",
                    if repl.report.profile.as_ref() == Some(profile) {
                        "*"
                    } else {
                        " "
                    }
                );
            }
            return Ok(());
        }
        ":abbr" => {
            let mut candidates = repl.suggestions.borrow_mut();
            if arg.is_empty() {
                for (name, value) in &candidates.abbreviations {
                    println!("{name} = {value}");
                }
            } else {
                let (name, value) = arg
                    .split_once(char::is_whitespace)
                    .map(|(name, value)| (name, value.trim()))
                    .ok_or(tr(
                        "Usage: :abbr NAME EXPRESSION",
                        "Формат: :abbr ИМЯ ВЫРАЖЕНИЕ",
                    ))?;
                if !crate::config::valid_abbreviation(name, value) {
                    return Err(tr(
                        "Invalid abbreviation name or expansion.",
                        "Недопустимое имя или значение сокращения.",
                    )
                    .into());
                }
                if candidates.abbreviations.len() >= 256
                    && !candidates.abbreviations.contains_key(name)
                {
                    return Err(tr(
                        "Too many abbreviations (limit 256).",
                        "Слишком много сокращений (предел 256).",
                    )
                    .into());
                }
                candidates.abbreviations.insert(name.into(), value.into());
            }
            return Ok(());
        }
        ":history" => {
            let count = if arg.is_empty() {
                20
            } else {
                arg.parse::<usize>()
                    .ok()
                    .filter(|n| *n <= 10_000)
                    .ok_or(tr(
                        "Usage: :history [0–10000]",
                        "Формат: :history [0–10000]",
                    ))?
            };
            for (input, preview) in repl.history.recent(count) {
                if preview.is_empty() {
                    println!("{}", printable(input));
                } else {
                    println!("{}  →  {}", printable(input), printable(preview));
                }
            }
            return Ok(());
        }
        ":sessions" if arg.is_empty() => {
            for (name, date) in crate::session::list()? {
                println!("{name}  {date}");
            }
            return Ok(());
        }
        ":session" => {
            let words: Vec<_> = arg.split_whitespace().collect();
            match words.as_slice() {
                ["rename", old, new] => crate::session::rename(old, new)?,
                ["delete", name] => crate::session::delete(name)?,
                ["list"] => {
                    for (name, date) in crate::session::list()? {
                        println!("{name}  {date}");
                    }
                }
                _ => {
                    return Err(tr(
                        "Usage: :session list | rename OLD NEW | delete NAME",
                        "Формат: :session list | rename СТАРОЕ НОВОЕ | delete ИМЯ",
                    )
                    .into())
                }
            }
            return Ok(());
        }
        ":recover" if arg.is_empty() => {
            repl.restore(
                parser,
                crate::session::Session::recover(repl.report.profile.as_deref())?,
            )?;
            repl.recovery_pending = false;
            repl.persist();
            println!(
                "{}",
                tr(
                    "Autosaved session restored.",
                    "Автосохранённая сессия восстановлена."
                )
            );
            return Ok(());
        }
        ":discard-recovery" if arg.is_empty() => {
            crate::session::discard_recovery(repl.report.profile.as_deref())?;
            repl.recovery_pending = false;
            return Ok(());
        }
        ":autosave" => {
            match arg {
                "" | "show" => println!("autosave = {}", repl.autosave),
                "on" => {
                    repl.autosave = true;
                    repl.report.current("autosave", true);
                    if repl.recovery_pending {
                        println!("{}", tr("Recover or discard the previous autosave before writing a new one.",
                            "Восстанови или удали предыдущее автосохранение перед записью нового."));
                    } else {
                        repl.persist();
                    }
                }
                "off" => {
                    repl.autosave = false;
                    repl.report.current("autosave", false);
                }
                _ => {
                    return Err(tr(
                        "Usage: :autosave [on|off|show]",
                        "Формат: :autosave [on|off|show]",
                    )
                    .into())
                }
            }
            return Ok(());
        }
        ":vars" | ":functions" | ":units" if arg.is_empty() => {
            let kind = match cmd {
                ":vars" => "variable",
                ":functions" => "function",
                _ => "unit",
            };
            for (name, _) in parser
                .user_definitions()
                .into_iter()
                .filter(|(_, ty)| *ty == kind)
            {
                println!("{name}");
            }
            return Ok(());
        }
        ":unset" => {
            if arg.is_empty() || arg.chars().any(char::is_whitespace) {
                return Err(tr("Usage: :unset NAME", "Формат: :unset ИМЯ").into());
            }
            let mut candidate = parser.fork();
            if !candidate.forget_definition(arg) {
                return Err(format!(
                    "{} {arg}",
                    tr(
                        "No removable definition named",
                        "Нет доступного для удаления определения"
                    )
                ));
            }
            let previous = std::mem::replace(parser, candidate);
            remember_undo(repl, previous);
            repl.session.remember(input, repl.precision);
            repl.persist();
            return Ok(());
        }
        ":reset" if arg.is_empty() => {
            let previous = std::mem::replace(parser, repl.initial.fork());
            remember_undo(repl, previous);
            repl.session = crate::session::Session::default();
            repl.last = None;
            repl.persist();
            return Ok(());
        }
        ":undo" if arg.is_empty() => return history_action(repl, parser, true),
        ":redo" if arg.is_empty() => return history_action(repl, parser, false),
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
            return evaluate_in(repl, parser, &source, no_leading_equal, false);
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
            repl.report.current("base", repl.base);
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
            repl.report.current("scientific_mode", arg);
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
    evaluate_in(repl, parser, input, no_leading_equal, true)
}

fn evaluate_in(
    repl: &mut Context,
    parser: &mut parser::Context,
    input: &str,
    no_leading_equal: bool,
    show: bool,
) -> Result<(), String> {
    let mut candidate = parser.fork();
    let result = output::evaluate(&mut candidate, input, repl.precision, repl.base)?;
    let changed = !parser.definitions_equal(&mut candidate);
    let previous = std::mem::replace(parser, candidate);
    if changed {
        remember_undo(repl, previous);
    }
    if show {
        output::render(result.as_ref(), repl.style, repl.mode, no_leading_equal);
    }
    repl.session.remember(input, repl.precision);
    repl.set_last(result.map(Rc::new));
    repl.persist();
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
    pretty_input: bool,
    validator: MatchingBracketValidator,
    suggestions: Rc<RefCell<Suggestions>>,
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
        let prefix_start = identifier_start(slice);
        let prefix = &slice[prefix_start..];
        let live = self.suggestions.borrow();
        if let Some(expansion) = live.abbreviations.get(prefix) {
            return Ok((prefix_start, vec![expansion.clone()]));
        }

        if let Some((start, expansion)) = symbol_completion(slice) {
            return Ok((start, vec![expansion]));
        }
        if prefix.is_empty() || prefix.starts_with(|c: char| c.is_ascii_digit()) {
            return Ok((pos, Vec::new()));
        }
        let mut candidates: Vec<_> = crate::help::function_candidates(prefix)
            .into_iter()
            .map(|name| format!("{name}()"))
            .collect();
        candidates.extend(live.definitions.iter().filter_map(|(name, kind)| {
            if !name.starts_with(prefix) {
                return None;
            }
            Some(if *kind == "function" {
                format!("{name}()")
            } else {
                name.clone()
            })
        }));
        candidates.sort_unstable();
        candidates.dedup();
        candidates.truncate(128);
        Ok((prefix_start, candidates))
    }

    fn update(&self, line: &mut rustyline::line_buffer::LineBuffer, start: usize, elected: &str) {
        let count = line.as_str()[start..line.pos()].chars().count();
        line.backspace(count);
        line.insert_str(line.pos(), elected);
        line.move_forward(
            if elected.ends_with("()")
                || elected.ends_with("⟦⟧")
                || elected.ends_with("⌊⌋")
                || elected.ends_with("⌈⌉")
            {
                elected.chars().count() - 1
            } else {
                elected.chars().count()
            },
        );
    }
}

impl Highlighter for RLHelper {
    fn reformats_input(&self) -> bool {
        self.pretty_input
    }

    fn format_input(&self, line: &str, pos: usize) -> Option<(String, usize)> {
        display_indices(line, pos)
    }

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

struct ArgumentHint(String);
impl rustyline::hint::Hint for ArgumentHint {
    fn display(&self) -> &str {
        &self.0
    }
    fn completion(&self) -> Option<&str> {
        None
    }
}

impl Hinter for RLHelper {
    type Hint = ArgumentHint;

    fn hint(&self, line: &str, pos: usize, _: &rustyline::Context) -> Option<ArgumentHint> {
        let function = active_call(line.get(..pos)?)?;
        if let Some(signature) = crate::help::signature(function) {
            return Some(ArgumentHint(format!("   {signature}")));
        }
        self.suggestions
            .borrow()
            .signatures
            .get(function)
            .map(|signature| ArgumentHint(format!("   {signature}")))
    }
}

fn ident_character(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '\'' | '∮')
}

fn identifier_start(text: &str) -> usize {
    text.char_indices()
        .rev()
        .take_while(|(_, c)| ident_character(*c))
        .last()
        .map_or(text.len(), |(index, _)| index)
}

/// Render integer exponents and numeric subscripts without changing source.
fn display_indices(line: &str, pos: usize) -> Option<(String, usize)> {
    lazy_static! {
        static ref INDICES: Regex = Regex::new(r"\^[+-]?[0-9]+|_[0-9]+").unwrap();
        static ref NON_INTEGER_TAIL: Regex = Regex::new(r"^(?:[.\^_!]|[eE][+-]?[0-9])").unwrap();
    }
    let command = line.split_whitespace().next().unwrap_or("");
    if command.starts_with(':') || matches!(command, "help" | "load" | "exit" | "clear") {
        return None;
    }

    const SUPER: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let mut display = String::new();
    let mut copied = 0;
    let mut cursor = None;
    for matched in INDICES.find_iter(line) {
        let start = matched.start();
        let end = matched.end();
        let marker = line.as_bytes()[start];
        let before = line[..start].chars().next_back();
        let tail = &line[end..];
        if before.is_none_or(|c| {
            !(c.is_alphanumeric()
                || matches!(c, '\'' | ')' | ']' | '⟧' | '}' | '⌋' | '⌉' | '|' | '!'))
        }) || NON_INTEGER_TAIL.is_match(tail)
            || tail.chars().next().is_some_and(|c| {
                kalk::text_utils::is_subscript(&c)
                    || kalk::text_utils::is_superscript(&c)
                    || (marker == b'_' && (c.is_alphabetic() || c == '\''))
            })
            // Reveal the original marker while the cursor is just after it.
            // Otherwise that editing position would have no visible column.
            || pos == start + 1
        {
            continue;
        }

        if (copied..=start).contains(&pos) {
            cursor = Some(display.len() + pos - copied);
        }
        display.push_str(&line[copied..start]);
        let shown_start = display.len();
        let digits = &line[start + 1..end];
        if marker == b'_' {
            display.push_str(&kalk::text_utils::normal_to_subscript(digits.chars()));
        } else {
            display.extend(digits.bytes().map(|b| match b {
                b'-' => '⁻',
                b'+' => '⁺',
                _ => SUPER[(b - b'0') as usize],
            }));
        }
        if pos > start && pos < end {
            cursor = Some(
                display[shown_start..]
                    .char_indices()
                    .nth(pos - start - 1)
                    .map_or(display.len(), |(offset, _)| shown_start + offset),
            );
        }
        copied = end;
    }
    if copied == 0 {
        return None;
    }
    if pos >= copied {
        cursor = Some(display.len() + pos - copied);
    }
    display.push_str(&line[copied..]);
    Some((display, cursor?))
}

fn symbol_completion(text: &str) -> Option<(usize, String)> {
    if let Some((index, suffix)) = text
        .rsplit_once('_')
        .map(|(before, suffix)| (before.len(), suffix))
    {
        if index > 0 && !suffix.is_empty() && suffix.bytes().all(|c| c.is_ascii_digit()) {
            return Some((index, kalk::text_utils::normal_to_subscript(suffix.chars())));
        }
    }
    let function_glyphs = kalk::text_utils::FUNCTION_GLYPHS.iter().filter_map(|&(name, glyph)| {
        let before = text.strip_suffix(name)?;
        if before.chars().next_back().is_some_and(|c| ident_character(c) && !c.is_ascii_digit()) {
            return None;
        }
        Some((before.len(), format!("{glyph}()"), name.len()))
    });
    COMPLETION_FUNCS
        .iter()
        .filter_map(|(key, value)| {
            if let Some(before) = text.strip_suffix(key) {
                // Complete word-like commands only at an identifier boundary.
                if key.chars().next().is_some_and(ident_character)
                    && before
                        .chars()
                        .next_back()
                        .is_some_and(|c| ident_character(c) && !c.is_ascii_digit())
                {
                    return None;
                }
                Some((before.len(), (*value).to_owned(), key.len()))
            } else if key.starts_with(' ') && text == &key[1..] {
                Some((0, value[1..].to_owned(), key.len()))
            } else {
                None
            }
        })
        .chain(function_glyphs)
        .max_by_key(|(_, _, bytes)| *bytes)
        .map(|(start, value, _)| (start, value))
}

fn active_call(line: &str) -> Option<&str> {
    let mut groups = Vec::new();
    for (index, c) in line.char_indices() {
        match c {
            '(' => {
                let left = line[..index].trim_end();
                let name = &left[identifier_start(left)..];
                groups.push((
                    ')',
                    (!name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()))
                        .then_some(name),
                ));
            }
            '[' => groups.push((']', None)),
            '{' => groups.push(('}', None)),
            ')' | ']' | '}' if groups.last().is_some_and(|(close, _)| *close == c) => {
                groups.pop();
            }
            _ => {}
        }
    }
    groups.into_iter().rev().find_map(|(_, name)| name)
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn index_preview_maps_cursor_without_rewriting_source() {
        let raw = "ζ + 10^-12 + 101_2 + log_2(8)";
        let rendered = "ζ + 10⁻¹² + 101₂ + log₂(8)";
        assert_eq!(
            display_indices(raw, raw.len()),
            Some((rendered.into(), rendered.len()))
        );
        for (prefix, visible) in [
            ("ζ", "ζ"),
            ("ζ + 10", "ζ + 10"),
            ("ζ + 10^-1", "ζ + 10⁻¹"),
            ("ζ + 10^-12", "ζ + 10⁻¹²"),
            ("ζ + 10^-12 + 101", "ζ + 10⁻¹² + 101"),
        ] {
            assert_eq!(
                display_indices(raw, prefix.len()),
                Some((rendered.into(), visible.len()))
            );
        }
        assert_eq!(
            display_indices(raw, "ζ + 10^".len()),
            Some(("ζ + 10^-12 + 101₂ + log₂(8)".into(), "ζ + 10^".len()))
        );
    }

    #[test]
    fn index_preview_leaves_non_integer_powers_and_commands_alone() {
        for raw in [
            "10^",
            "10^-",
            "10^(2+3)",
            "10^2.5",
            "10^2e-3",
            "10^2!",
            "log_",
            "_2",
            "10_2.5",
            ":run notes_2.kalk",
            "help log_2",
            "load foo^2",
        ] {
            assert_eq!(display_indices(raw, raw.len()), None, "{}", raw);
        }
        let raw = "10^2_16";
        let shown = "10^2₁₆";
        assert_eq!(display_indices(raw, raw.len()), Some((shown.into(), shown.len())));
    }

    #[test]
    fn hints_follow_nested_calls_and_do_not_offer_insertions() {
        assert_eq!(active_call("foo(sqrt(2"), Some("sqrt"));
        assert_eq!(active_call("foo(sqrt(2), [2"), Some("foo"));
        assert_eq!(active_call("foo(sqrt(2))"), None);
        let hint = ArgumentHint("sqrt(x)".into());
        assert_eq!(rustyline::hint::Hint::completion(&hint), None);
        let mut parser = parser::Context::new();
        parser::eval(&mut parser, "userfn(alpha,beta)=1", 80).unwrap();
        assert_eq!(
            user_signatures(&mut parser)
                .get("userfn")
                .map(String::as_str),
            Some("userfn(alpha, beta)")
        );
    }
    #[test]
    fn symbol_completion_keeps_words_and_plain_numbers_intact() {
        assert_eq!(symbol_completion("zeta"), Some((0, "ζ()".into())));
        assert_eq!(symbol_completion("2zeta"), Some((1, "ζ()".into())));
        assert_eq!(symbol_completion("my_zeta"), None);
        assert_eq!(symbol_completion("zetazero"), None);
        assert_eq!(symbol_completion("contourint"), Some((0, "∮()".into())));
        assert_eq!(active_call("∮(1/z"), Some("∮"));
        assert_eq!(symbol_completion("123"), None);
        assert_eq!(symbol_completion("x_12"), Some((1, "₁₂".into())));
        assert_eq!(symbol_completion("2sqrt"), Some((1, "√".into())));
        assert_eq!(symbol_completion("asinh"), Some((0, "sinh⁻¹()".into())));
    }
}
