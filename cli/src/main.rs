mod easter_eggs;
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
use std::{convert::TryFrom, env, path::Path};

fn main() {
    let mut args: Vec<String> = env::args().collect();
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
    let app = App::new("kalker")
        .author(env!("CARGO_PKG_AUTHORS"))
        .version(env!("CARGO_PKG_VERSION"))
        .usage(tr("kalker [options] [input]", "kalker [параметры] [выражение]"))
        .flag(Flag::new("lang", FlagType::String).description(tr("Interface language: en or ru", "Язык интерфейса: ru или en")))
        .action(default_action)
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

fn default_action(context: &Context) {
    #[cfg(windows)]
    ansi_term::enable_ansi_support().unwrap_or_default();

    let angle_unit = match context.string_flag("angle-unit") {
        Ok(unit) => unit,
        Err(FlagError::NotFound) => env::var("ANGLE_UNIT").unwrap_or_else(|_| "rad".into()),
        Err(_) => fail(tr(
            "Invalid angle unit. Expected 'rad' or 'deg'.",
            "Недопустимая единица угла. Используй rad или deg.",
        )),
    };
    if angle_unit != "rad" && angle_unit != "deg" {
        fail(tr(
            "Invalid angle unit. Expected 'rad' or 'deg'.",
            "Недопустимая единица угла. Используй rad или deg.",
        ));
    }
    let mut parser_context = parser::Context::new()
        .set_angle_unit(&angle_unit)
        .set_timeout(Some(
            positive_option(context, "timeout-ms").unwrap_or(10_000),
        ));
    let bits = positive_option(context, "precision");
    let digits = positive_option(context, "digits");
    if bits.is_some() && digits.is_some() {
        fail(tr(
            "Use either --precision (bits) or --digits, not both.",
            "Укажи либо --precision (биты), либо --digits, но не оба флага.",
        ));
    }
    let precision = digits
        .map(|digits| digit_precision(digits).unwrap_or_else(|e| fail(e)))
        .or(bits)
        .unwrap_or(output::DEFAULT_PRECISION);
    if precision > 1_000_000 {
        fail(tr(
            "Precision must not exceed 1000000 bits.",
            "Точность не должна превышать 1000000 бит.",
        ));
    }
    let format = if context.bool_flag("eng") {
        ScientificNotationFormat::Engineering
    } else {
        ScientificNotationFormat::Normal
    };

    if let Some(max_recursion_depth) = positive_option(context, "max-recursion-depth") {
        parser_context = parser_context.set_max_recursion_depth(max_recursion_depth);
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

    let style = match (context.bool_flag("raw"), context.bool_flag("json")) {
        (true, true) => fail(tr(
            "Use either --raw or --json, not both.",
            "Укажи либо --raw, либо --json, но не оба флага.",
        )),
        (true, false) => output::Style::Raw,
        (false, true) => output::Style::Json,
        _ => output::Style::Pretty,
    };
    let no_leading = context.bool_flag("no-leading-eq");
    let script_path = match context.string_flag("run") {
        Ok(path) => Some(path),
        Err(FlagError::NotFound) => None,
        Err(_) => fail(tr(
            "--run requires a .kalker file path.",
            "После --run требуется путь к файлу .kalker.",
        )),
    };
    if let Some(path) = script_path {
        if !context.args.is_empty() {
            fail(tr(
                "Use --run or a direct expression, not both.",
                "Используй --run или передай выражение напрямую, но не одновременно.",
            ));
        }
        let source = session::read_source(Path::new(&path)).unwrap_or_else(|e| fail(&e));
        let result = output::evaluate(
            &mut parser_context,
            &session::uncomment(&source),
            precision,
            10,
        )
        .unwrap_or_else(|e| fail(&format!("{path}: {e}")));
        output::render(result.as_ref(), style, format, no_leading);
    } else if context.args.is_empty() {
        interrupt::install();
        parser_context = parser_context.set_interrupt_check(interrupt::cancelled);
        repl::start(&mut parser_context, precision, format, no_leading, style);
    } else {
        let input = context.args.join(" ");
        if let Some(query) = repl::help_query(&input) {
            println!("{}", help::render_for(query, active()));
        } else if let Some(plot) = plot::run(&input, &mut parser_context, precision) {
            println!("{}", plot.unwrap_or_else(|e| fail(&e)));
        } else {
            let result = output::evaluate(&mut parser_context, &input, precision, 10)
                .unwrap_or_else(|e| fail(&e));
            output::render(result.as_ref(), style, format, no_leading);
        }
    }
}

pub(crate) fn get_input_file_by_name(name: &str) -> Option<String> {
    let mut path = dirs::config_dir()?;
    path.push("kalker");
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
