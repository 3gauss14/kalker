mod batch;
mod config;
mod distribution;
mod easter_eggs;
mod history;
mod tutorial;
use kalk::help;
mod interrupt;
mod language;
use kalk::locale::Locale;
use language::{active, russian, tr};
mod output;
mod plot;
mod repl;
mod session;

use kalk::kalk_value::ScientificNotationFormat;
use kalk::parser;
use seahorse::{error::FlagError, App, Context, Flag, FlagType};
use std::{
    convert::TryFrom,
    env,
    path::{Path, PathBuf},
};

fn main() {
    let mut args: Vec<String> = env::args().collect();
    if args.get(1).is_some_and(|s| s == "check") && args.len() == 3 {
        args[1] = "--check".into();
    }
    if let Ok(tag) = env::var("KALKER_LANG") {
        language::set(Locale::from_tag(&tag).unwrap_or_default());
    }
    // Read the language before Seahorse prints help. Preserve all positional arguments,
    // including any after `--`.
    let mut index = 1;
    while index < args.len() && args[index] != "--" {
        if let Some(tag) = args[index].strip_prefix("--lang=").map(str::to_owned) {
            language::set(
                Locale::from_tag(&tag).unwrap_or_else(|| fail("Языки / Languages: ru, en")),
            );
            args[index] = "--lang".into();
            args.insert(index + 1, tag);
            index += 2;
        } else if args[index] == "--lang" {
            let tag = args
                .get(index + 1)
                .and_then(|tag| Locale::from_tag(tag))
                .unwrap_or_else(|| fail("Укажи язык / Specify a language: --lang ru or --lang en"));
            language::set(tag);
            index += 2;
        } else {
            index += 1;
        }
    }
    for option in ["--config", "--profile"] {
        split_equals_option(&mut args, option);
    }
    distribution::configure_portable(has_flag(&args, "--portable")).unwrap_or_else(|e| fail(&e));
    if let Some(result) = distribution::command(&args[1..]) {
        result.unwrap_or_else(|error| fail(&error));
        return;
    }
    if has_flag(&args, "--doctor") {
        distribution::print_doctor();
        return;
    }
    if let Some(help_index) = args
        .iter()
        .skip(1)
        .position(|a| a == "help" || a == ":help")
    {
        for value in args.iter_mut().skip(help_index + 2) {
            if value == "--examples" {
                *value = "examples".into();
            }
        }
    }
    if args.get(1).map(String::as_str) == Some("--editor-check") {
        batch::editor_check().unwrap_or_else(|e| fail(&e));
        return;
    }
    let startup = StartupConfig::load(&args).unwrap_or_else(|e| fail(&e));
    STARTUP.with(|state| state.replace(Some(startup)));
    let app = App::new("kalker")
        .author(env!("CARGO_PKG_AUTHORS"))
        .version(env!("CARGO_PKG_VERSION"))
        .usage(tr("kalker [options] [input]", "kalker [параметры] [выражение]"))
        .flag(Flag::new("lang", FlagType::String).description(tr("Interface language: en or ru", "Язык интерфейса: ru или en")))
        .action(run_action)
        .flag(Flag::new("config", FlagType::String).description(tr("Read settings from this TOML file", "Прочитать настройки из этого файла TOML")))
        .flag(Flag::new("no-config", FlagType::Bool).description(tr("Ignore config.toml and profiles", "Не загружать config.toml и профили")))
        .flag(Flag::new("profile", FlagType::String).description(tr("Select a named settings profile", "Выбрать именованный профиль настроек")))
        .flag(Flag::new("portable", FlagType::Bool).description(tr("Keep settings next to the executable", "Хранить настройки рядом с программой")))
        .flag(Flag::new("doctor", FlagType::Bool).description(tr("Show installation diagnostics", "Показать диагностику установки")))
        .flag(Flag::new("simplify-real", FlagType::String).description(tr("Simplify a scalar expression under a real variable assumption", "Упростить выражение в предположении действительной переменной")))
        .flag(Flag::new("answer-check", FlagType::String).description(tr("Compare your expression with an expected answer", "Сравнить выражение с ожидаемым ответом")))
        .flag(Flag::new("batch", FlagType::Bool).description(tr("Read one expression per input line and return JSON Lines", "Вычислять одно выражение на строку ввода и выводить JSON Lines")))
        .flag(Flag::new("check", FlagType::String).description(tr("Check a .kalker script without evaluating it", "Проверить синтаксис файла .kalker без выполнения")))
        .flag(Flag::new("import-csv", FlagType::String).description(tr("Read a numeric CSV file as a Kalker matrix", "Прочитать числовой CSV как матрицу Kalker")))
        .flag(Flag::new("export-csv", FlagType::String).description(tr("Evaluate a matrix expression and print CSV", "Вычислить матричное выражение и вывести CSV")))
        .flag(Flag::new("auto-precision", FlagType::String).description(tr("Rerun approximate scalar results to a target digit count or off", "Повторять неточные скалярные вычисления до цели в цифрах или off")))
        .flag(Flag::new("display-digits", FlagType::String).description(tr("Set displayed significant digits, or auto (pretty output)", "Число значащих цифр при выводе или auto (обычный вывод)")))
        .flag(Flag::new("base", FlagType::Int).description(tr("Also display results in this number base", "Также выводить результаты в этой системе счисления")))
        .flag(Flag::new("format", FlagType::String).description(tr("Output: pretty, raw, json, latex or markdown", "Формат вывода: pretty, raw, json, latex или markdown")))
        .flag(
            Flag::new("input-file", FlagType::String)
                .description(tr("Load a file with predefined variables and functions. End lines with a semicolon.", "Загрузить файл с переменными и функциями. Разделяй команды точкой с запятой."))
                .alias("i"),
        )
        .flag(
            Flag::new("precision", FlagType::Int)
                .description(tr("Set arithmetic precision in bits (use --raw to display all computed digits)", "Задать рабочую точность в битах. --raw показывает все вычисленные цифры."))
                .alias("p"),
        )
        .flag(Flag::new("run", FlagType::String)
            .description(tr("Run a .kalker script; assert(...) fails with a nonzero exit", "Выполнить файл .kalker. Невыполненный assert(...) даёт ненулевой код завершения.")))
        .flag(Flag::new("json", FlagType::Bool)
            .description(tr("Output stable typed JSON instead of human-readable text", "Выводить результат в типизированном JSON вместо обычного текста.")))
        .flag(Flag::new("digits", FlagType::Int)
            .description(tr("Request at least this working precision in decimal digits (not an accuracy guarantee)", "Задать рабочую точность в десятичных цифрах. Это не гарантия их достоверности.")))
        .flag(Flag::new("timeout-ms", FlagType::Int)
            .description(tr("Limit individual evaluations to this many milliseconds (default: 10000)", "Ограничить время вычисления в миллисекундах (по умолчанию 10000).")))
        .flag(
            Flag::new("eng", FlagType::Bool)
                .description(tr("Engineering mode. Modes can also be switched between by typing `mode [normal|eng]`.", "Инженерный формат чисел. В терминале переключается командой mode normal или mode eng."))
        )
        .flag(
            Flag::new("angle-unit", FlagType::String)
                .description(tr("Unit used for angles, either rad or deg. This can also be specified using an environment variable with the name 'ANGLE_UNIT'.", "Единица измерения углов: rad или deg. Можно задать через ANGLE_UNIT."))
                .alias("a"),
        )
        .flag(
            Flag::new("max-recursion-depth", FlagType::Int)
                .description(tr("The maximum allowed recursion depth. This is used to avoid crashes.", "Максимально допустимая глубина рекурсии.")),
        )
        .flag(
            Flag::new("no-leading-eq", FlagType::Bool)
                .description(tr("Don't include an equal sign at the start of results", "Не выводить знак равенства перед результатом."))
        )
        .flag(
            Flag::new("raw", FlagType::Bool)
                .description(tr("Print the full-precision result without pretty or engineering formatting.", "Вывести результат с полной рабочей точностью, без округления для показа."))
                .alias("r")
        );

    if russian()
        && args
            .iter()
            .skip(1)
            .take_while(|arg| *arg != "--")
            .any(|arg| arg == "--help" || arg == "-h")
    {
        println!(
            "Kalker {}\n\nЗапуск: {}\n\nПараметры:",
            env!("CARGO_PKG_VERSION"),
            app.usage.as_deref().unwrap_or("kalker")
        );
        for flag in app.flags.as_deref().unwrap_or_default() {
            let suffix = match flag.flag_type {
                FlagType::Bool => "",
                FlagType::String => " <текст>",
                FlagType::Int => " <целое>",
                FlagType::Float => " <число>",
            };
            let aliases = flag
                .alias
                .as_deref()
                .unwrap_or_default()
                .iter()
                .map(|name| format!("-{name}, "))
                .collect::<String>();
            println!(
                "  {aliases}--{}{suffix}\n      {}",
                flag.name,
                flag.description.as_deref().unwrap_or("")
            );
        }
        println!("  -h, --help\n      Показать справку.");
        return;
    }
    app.run(args);
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter()
        .skip(1)
        .take_while(|arg| arg.as_str() != "--")
        .any(|arg| arg == name)
}

fn split_equals_option(args: &mut Vec<String>, name: &str) {
    let prefix = format!("{name}=");
    let mut index = 1;
    while index < args.len() && args[index] != "--" {
        if let Some(value) = args[index].strip_prefix(&prefix).map(str::to_owned) {
            args[index] = name.into();
            args.insert(index + 1, value);
            index += 2;
        } else {
            index += 1;
        }
    }
}

fn option<'a>(args: &'a [String], name: &str) -> Result<Option<&'a str>, String> {
    let mut result = None;
    for (index, arg) in args
        .iter()
        .enumerate()
        .skip(1)
        .take_while(|(_, a)| a.as_str() != "--")
    {
        if arg == name {
            let value = args
                .get(index + 1)
                .map(String::as_str)
                .filter(|v| !v.starts_with("--") && !v.is_empty());
            result = Some(value.ok_or_else(|| {
                format!("{name}: {}", tr("missing value", "не указано значение"))
            })?);
        }
    }
    Ok(result)
}

struct StartupConfig {
    config: config::Config,
    path: Option<PathBuf>,
    profile: Option<String>,
    settings: config::Settings,
    language_origin: Option<&'static str>,
}

impl StartupConfig {
    fn load(args: &[String]) -> Result<Self, String> {
        let explicit = option(args, "--config")?;
        let named = option(args, "--profile")?;
        let off = has_flag(args, "--no-config");
        if off && (explicit.is_some() || named.is_some()) {
            return Err(tr(
                "Do not combine --no-config with --config or --profile.",
                "Не сочетай --no-config с --config или --profile.",
            )
            .into());
        }
        let path = if off {
            None
        } else if let Some(path) = explicit {
            Some(PathBuf::from(path))
        } else {
            distribution::config_dir()
                .map(|dir| dir.join("config.toml"))
                .filter(|path| path.exists())
        };
        let config = match &path {
            Some(path) => config::Config::load(path)?,
            None => config::Config::default(),
        };
        let profile = if off {
            None
        } else {
            named
                .map(str::to_owned)
                .or_else(|| env::var("KALKER_PROFILE").ok())
                .or_else(|| config.default_profile.clone())
        };
        let settings = config.select(profile.as_deref())?;
        let language_origin = if option(args, "--lang")?.is_some() {
            Some("--lang")
        } else if env::var("KALKER_LANG")
            .ok()
            .and_then(|tag| Locale::from_tag(&tag))
            .is_some()
        {
            Some("KALKER_LANG")
        } else {
            if let Some(tag) = settings.language.as_deref().and_then(Locale::from_tag) {
                language::set(tag);
            }
            None
        };
        Ok(Self {
            config,
            path,
            profile,
            settings,
            language_origin,
        })
    }
}

thread_local! {
    static STARTUP: std::cell::RefCell<Option<StartupConfig>> = const { std::cell::RefCell::new(None) };
}
fn run_action(context: &Context) {
    STARTUP.with(|state| {
        let config = state.take().expect("startup settings");
        default_action(context, &config);
    });
}

fn default_action(context: &Context, startup: &StartupConfig) {
    #[cfg(windows)]
    ansi_term::enable_ansi_support().unwrap_or_default();

    let args = &context.args;
    if args.first().map(String::as_str) == Some("symbolic") {
        if !(4..=7).contains(&args.len()) {
            fail(tr(
                "Usage: kalker symbolic OP EXPR VARIABLE [POINT_OR_REPLACEMENT] [ORDER] [ASSUMPTION]",
                "Формат: kalker symbolic ОПЕРАЦИЯ ВЫРАЖЕНИЕ ПЕРЕМЕННАЯ [ТОЧКА_ИЛИ_ЗАМЕНА] [ПОРЯДОК] [ПРЕДПОЛОЖЕНИЕ]"));
        }
        let order = args
            .get(5)
            .map(|s| {
                s.parse::<u8>()
                    .unwrap_or_else(|_| fail("Invalid symbolic order."))
            })
            .unwrap_or(1);
        let param = args.get(4).map(String::as_str).filter(|s| *s != "_");
        let assume = args.get(6).map(String::as_str).unwrap_or("real");
        let output =
            kalk::symbolic_calculus::run(&args[1], &args[2], &args[3], param, order, assume)
                .unwrap_or_else(|e| fail(&e.localized(active())));
        println!("{output}");
        return;
    }
    if args.first().map(String::as_str) == Some("tutor") {
        tutorial::run(&args[1..], active()).unwrap_or_else(|e| fail(&e));
        return;
    }
    let s = &startup.settings;
    let profile = startup
        .profile
        .as_ref()
        .and_then(|name| startup.config.profiles.get(name));
    let mut report = config::Report::default();
    report.path = startup.path.clone();
    report.profile = startup.profile.clone();
    report.profiles = startup.config.profiles.keys().cloned().collect();
    let default = tr("built-in default", "по умолчанию");
    let file = "config.toml";
    let profile_origin = startup
        .profile
        .as_ref()
        .map(|name| format!("{}:{name}", tr("profile", "профиль")));
    macro_rules! origin {
        ($name:ident) => {
            if profile.is_some_and(|p| p.$name.is_some()) {
                profile_origin.as_deref().unwrap_or(file)
            } else if startup.config.defaults.$name.is_some() {
                file
            } else {
                default
            }
        };
    }

    let angle_flag = match context.string_flag("angle-unit") {
        Ok(unit) => Some(unit),
        Err(FlagError::NotFound) => None,
        Err(_) => fail(tr(
            "Invalid angle unit. Expected 'rad' or 'deg'.",
            "Недопустимая единица угла. Используй rad или deg.",
        )),
    };
    let env_angle = env::var("ANGLE_UNIT").ok();
    let angle_origin = if angle_flag.is_some() {
        "--angle-unit"
    } else if env_angle.is_some() {
        "ANGLE_UNIT"
    } else {
        origin!(angle_unit)
    };
    let angle_unit = angle_flag
        .or(env_angle)
        .or_else(|| s.angle_unit.clone())
        .unwrap_or_else(|| "rad".into());
    if !matches!(angle_unit.as_str(), "rad" | "deg") {
        fail(tr(
            "Invalid angle unit. Expected 'rad' or 'deg'.",
            "Недопустимая единица угла. Используй rad или deg.",
        ));
    }
    let cli_timeout = nonnegative_option(context, "timeout-ms");
    let timeout = cli_timeout.or(s.timeout_ms).unwrap_or(10_000);
    let mut parser_context = parser::Context::new()
        .set_angle_unit(&angle_unit)
        .set_timeout((timeout != 0).then_some(timeout));
    let bits = positive_option(context, "precision");
    let digits = positive_option(context, "digits");
    if bits.is_some() && digits.is_some() {
        fail(tr(
            "Use either --precision (bits) or --digits, not both.",
            "Укажи либо --precision (биты), либо --digits, но не оба флага.",
        ));
    }
    let digits_bits = |digits| digit_precision(digits).unwrap_or_else(|e| fail(e));
    let (precision, precision_origin) = if let Some(bits) = bits {
        (bits, "--precision")
    } else if let Some(digits) = digits {
        (digits_bits(digits), "--digits")
    } else if let Some(bits) = s.precision {
        (bits, origin!(precision))
    } else if let Some(digits) = s.digits {
        (digits_bits(digits), origin!(digits))
    } else {
        (output::DEFAULT_PRECISION, default)
    };
    if precision > 1_000_000 {
        fail(tr(
            "Precision must not exceed 1000000 bits.",
            "Точность не должна превышать 1000000 бит.",
        ));
    }
    let eng = context.bool_flag("eng");
    let scientific_mode = if eng {
        "eng"
    } else {
        s.scientific_mode.as_deref().unwrap_or("normal")
    };
    let format = if scientific_mode == "eng" {
        ScientificNotationFormat::Engineering
    } else {
        ScientificNotationFormat::Normal
    };
    let cli_recursion = positive_option(context, "max-recursion-depth");
    let max_recursion_depth = cli_recursion.or(s.max_recursion_depth);
    if let Some(depth) = max_recursion_depth {
        parser_context = parser_context.set_max_recursion_depth(depth);
    }
    let cli_base = positive_option(context, "base");
    let base = cli_base.or(s.base.map(u32::from)).unwrap_or(10);
    if !(2..=36).contains(&base) {
        fail(tr(
            "Base must be 2–36.",
            "Основание системы счисления должно быть от 2 до 36.",
        ));
    }
    let base = base as u8;
    let cli_format = string_option(context, "format");
    let raw = context.bool_flag("raw");
    let json = context.bool_flag("json");
    if usize::from(raw) + usize::from(json) + usize::from(cli_format.is_some()) > 1 {
        fail(tr(
            "Use only one of --format, --raw and --json.",
            "Укажи только один из флагов --format, --raw или --json.",
        ));
    }
    let output_name = if raw {
        "raw"
    } else if json {
        "json"
    } else {
        cli_format
            .as_deref()
            .or(s.format.as_deref())
            .unwrap_or("pretty")
    };
    let style = output::Style::parse(output_name)
        .unwrap_or_else(|| fail(tr("Invalid output format.", "Недопустимый формат вывода.")));
    if let Some(value) = string_option(context, "auto-precision") {
        output::auto_precision(&value).unwrap_or_else(|e| fail(&e));
    }
    let cli_display_digits = string_option(context, "display-digits");
    let display_digits = cli_display_digits
        .as_deref()
        .or(s.display_digits.as_deref())
        .unwrap_or("auto");
    output::display_digits(display_digits).unwrap_or_else(|error| fail(&error));
    report.set(
        "display_digits",
        display_digits,
        if cli_display_digits.is_some() {
            "--display-digits"
        } else {
            origin!(display_digits)
        },
    );
    let no_equal_flag = context.bool_flag("no-leading-eq");
    let no_leading_equal = no_equal_flag || s.no_leading_equal.unwrap_or(false);
    report.set(
        "language",
        active().tag(),
        startup.language_origin.unwrap_or(origin!(language)),
    );
    report.set("angle_unit", &angle_unit, angle_origin);
    report.set("precision_bits", precision, precision_origin);
    report.set(
        "timeout_ms",
        timeout,
        if cli_timeout.is_some() {
            "--timeout-ms"
        } else {
            origin!(timeout_ms)
        },
    );
    report.set(
        "base",
        base,
        if cli_base.is_some() {
            "--base"
        } else {
            origin!(base)
        },
    );
    report.set(
        "format",
        output_name,
        if raw {
            "--raw"
        } else if json {
            "--json"
        } else if cli_format.is_some() {
            "--format"
        } else {
            origin!(format)
        },
    );
    report.set(
        "scientific_mode",
        scientific_mode,
        if eng {
            "--eng"
        } else {
            origin!(scientific_mode)
        },
    );
    report.set(
        "no_leading_equal",
        no_leading_equal,
        if no_equal_flag {
            "--no-leading-eq"
        } else {
            origin!(no_leading_equal)
        },
    );
    if let Some(depth) = max_recursion_depth {
        report.set(
            "max_recursion_depth",
            depth,
            if cli_recursion.is_some() {
                "--max-recursion-depth"
            } else {
                origin!(max_recursion_depth)
            },
        );
    }
    report.set(
        "history_size",
        s.history_size.unwrap_or(200),
        origin!(history_size),
    );
    report.set(
        "history_save",
        s.history_save
            .unwrap_or_else(|| atty::is(atty::Stream::Stdin) && atty::is(atty::Stream::Stdout)),
        origin!(history_save),
    );
    report.set("autosave", s.autosave.unwrap_or(false), origin!(autosave));
    report.set(
        "prompt",
        format!("{:?}", s.prompt.as_deref().unwrap_or(">> ")),
        origin!(prompt),
    );
    let script_path = string_option(context, "run");
    let check_subcommand = context.args.len() == 2 && context.args[0] == "check";
    let check_flag = string_option(context, "check");
    if check_subcommand && check_flag.is_some() {
        fail(tr(
            "Pass the check path only once.",
            "Укажи путь для проверки только один раз.",
        ));
    }
    let check_path = check_flag.or_else(|| check_subcommand.then(|| context.args[1].clone()));
    let batch = context.bool_flag("batch");
    let answer_check = string_option(context, "answer-check");
    let simplify_real = string_option(context, "simplify-real");
    if answer_check.is_some() && simplify_real.is_some() {
        fail(tr(
            "Select one symbolic command.",
            "Выбери одну символьную команду.",
        ));
    }
    let import_csv = string_option(context, "import-csv");
    let export_csv = string_option(context, "export-csv");
    let mode_flags = usize::from(script_path.is_some())
        + usize::from(check_path.is_some())
        + usize::from(batch)
        + usize::from(import_csv.is_some())
        + usize::from(export_csv.is_some());
    if mode_flags > 1
        || mode_flags > 0
            && ((!context.args.is_empty() && !check_subcommand)
                || answer_check.is_some()
                || simplify_real.is_some())
    {
        fail(tr(
            "Select only one mode: batch, check, run, CSV import/export, or a direct expression.",
            "Выбери только один режим: batch, check, run, импорт/экспорт CSV или выражение.",
        ));
    }
    if mode_flags == 0
        && answer_check.is_none()
        && simplify_real.is_none()
        && matches!(
            context.args.join(" ").trim(),
            "config show" | ":config show"
        )
    {
        println!("{}", report.render());
        return;
    }

    if let Some(input_file_path) = get_input_file_by_name("default") {
        if let Err(error) = load_input_file(&input_file_path, precision, &mut parser_context) {
            fail(&error);
        }
    }

    match context.string_flag("input-file") {
        Ok(path) => {
            if let Err(error) = load_input_file(&path, precision, &mut parser_context) {
                fail(&error);
            }
        }
        Err(FlagError::NotFound) => {}
        Err(_) => fail(tr(
            "--input-file requires a path.",
            "После --input-file требуется путь.",
        )),
    }

    if let Some(path) = import_csv {
        batch::import_csv(&path, style == output::Style::Json).unwrap_or_else(|e| fail(&e));
        return;
    }
    if let Some(expr) = export_csv {
        batch::export_csv(&mut parser_context, &expr, precision).unwrap_or_else(|e| fail(&e));
        return;
    }
    if style == output::Style::Json && (answer_check.is_some() || simplify_real.is_some()) {
        fail(tr(
            "These symbolic commands return text, not JSON.",
            "Эти символьные команды возвращают текст, а не JSON.",
        ));
    }
    if let Some(name) = simplify_real {
        if context.args.is_empty() {
            fail(tr(
                "Provide the expression to simplify.",
                "Укажи выражение для упрощения.",
            ));
        }
        let input = context.args.join(" ");
        let result = parser::simplify_real(&mut parser_context, &input, &name)
            .unwrap_or_else(|e| fail(&e.localized(active())));
        println!("{result}");
        return;
    }
    if let Some(expected) = answer_check {
        if context.args.is_empty() {
            fail(tr(
                "Provide the expression to check.",
                "Укажи выражение для проверки.",
            ));
        }
        batch::check_answer(
            &mut parser_context,
            &expected,
            &context.args.join(" "),
            precision,
        )
        .unwrap_or_else(|e| fail(&e));
        return;
    }
    if let Some(path) = check_path {
        batch::check(&mut parser_context, &path).unwrap_or_else(|e| fail(&e));
        return;
    }
    if batch {
        batch::run(&mut parser_context, precision).unwrap_or_else(|e| fail(&e));
        return;
    }

    if let Some(path) = script_path {
        let source = batch::read_script(Path::new(&path)).unwrap_or_else(|e| fail(&e));
        let result = output::evaluate(&mut parser_context, &source, precision, base)
            .unwrap_or_else(|e| fail(&format!("{path}: {e}")));
        output::render(result.as_ref(), style, format, no_leading_equal);
    } else if context.args.is_empty() {
        interrupt::install();
        parser_context = parser_context.set_interrupt_check(interrupt::cancelled);
        repl::start(
            &mut parser_context,
            repl::Startup {
                precision,
                format,
                no_leading_equal,
                style,
                base,
                report,
                timeout_ms: timeout,
                settings: s.clone(),
                abbreviations: startup.config.abbreviations.clone(),
            },
        );
    } else {
        let input = context.args.join(" ");
        if let Some(query) = repl::help_query(&input) {
            println!("{}", help::render_for(query, active()));
        } else if let Some(plot) = plot::run(&input, &mut parser_context, precision) {
            println!("{}", plot.unwrap_or_else(|e| fail(&e)));
        } else {
            let result = output::evaluate(&mut parser_context, &input, precision, base)
                .unwrap_or_else(|e| fail(&e));
            output::render(result.as_ref(), style, format, no_leading_equal);
        }
    }
}

pub(crate) fn get_input_file_by_name(name: &str) -> Option<String> {
    let mut path = distribution::config_dir()?;
    if !config::profile_name(name) {
        return None;
    }
    path.push(name);
    path.set_extension("kalker");

    if path.exists() {
        Some(path.to_str()?.to_string())
    } else {
        None
    }
}

pub fn load_input_file(
    file_name: &str,
    precision: u32,
    parser_context: &mut parser::Context,
) -> Result<(), String> {
    let content = session::read_source(Path::new(file_name))?;
    output::evaluate(parser_context, &session::uncomment(&content), precision, 10)
        .map(|_| ())
        .map_err(|error| format!("{file_name}: {error}"))
}

pub fn digit_precision(digits: u32) -> Result<u32, &'static str> {
    let bits = (f64::from(digits) * std::f64::consts::LOG2_10).ceil();
    if digits == 0 || bits > 1_000_000.0 {
        Err(tr(
            "Requested precision must be 1–301029 decimal digits.",
            "Рабочая точность должна быть от 1 до 301029 десятичных цифр.",
        ))
    } else {
        Ok(bits as u32)
    }
}

fn string_option(context: &Context, name: &str) -> Option<String> {
    match context.string_flag(name) {
        Ok(value) => Some(value),
        Err(FlagError::NotFound) => None,
        Err(_) => fail(&format!(
            "--{name}: {}",
            tr("missing value", "не указано значение")
        )),
    }
}

fn nonnegative_option(context: &Context, name: &str) -> Option<u32> {
    match context.int_flag(name) {
        Ok(value) => Some(u32::try_from(value).unwrap_or_else(|_| {
            fail(&format!(
                "--{name}: {}",
                tr(
                    "expected a nonnegative integer",
                    "ожидается неотрицательное целое число"
                )
            ))
        })),
        Err(FlagError::NotFound) => None,
        Err(_) => fail(&format!(
            "--{name}: {}",
            tr(
                "expected a nonnegative integer",
                "ожидается неотрицательное целое число"
            )
        )),
    }
}

fn positive_option(context: &Context, name: &str) -> Option<u32> {
    match context.int_flag(name) {
        Ok(value) => match u32::try_from(value) {
            Ok(value) if value > 0 => Some(value),
            _ => fail(&if russian() {
                format!("Для --{name} требуется положительное целое число.")
            } else {
                format!("--{name} requires a positive integer.")
            }),
        },
        Err(FlagError::NotFound) => None,
        Err(_) => fail(&if russian() {
            format!("Для --{name} требуется положительное целое число.")
        } else {
            format!("--{name} requires a positive integer.")
        }),
    }
}

fn fail(error: &str) -> ! {
    output::print_err(error);
    std::process::exit(1)
}
