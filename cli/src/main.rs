mod easter_eggs;
use kalk::help;
mod interrupt;
mod output;
mod plot;
mod repl;
mod session;

use kalk::kalk_value::ScientificNotationFormat;
use kalk::parser;
use seahorse::{error::FlagError, App, Context, Flag, FlagType};
use std::{convert::TryFrom, env, path::Path};

fn main() {
    let args: Vec<String> = env::args().collect();
    let app = App::new("kalker")
        .author(env!("CARGO_PKG_AUTHORS"))
        .version(env!("CARGO_PKG_VERSION"))
        .usage("kalker [options] [input]")
        .action(default_action)
        .flag(
            Flag::new("input-file", FlagType::String)
                .description("Load a file with predefined variables and functions. End lines with a semicolon.")
                .alias("i"),
        )
        .flag(
            Flag::new("precision", FlagType::Int)
                .description("Set arithmetic precision in bits (use --raw to display all computed digits)")
                .alias("p"),
        )
        .flag(Flag::new("run", FlagType::String)
            .description("Run a .kalker script; assert(...) fails with a nonzero exit"))
        .flag(Flag::new("json", FlagType::Bool)
            .description("Output stable typed JSON instead of human-readable text"))
        .flag(Flag::new("digits", FlagType::Int)
            .description("Request at least this working precision in decimal digits (not an accuracy guarantee)"))
        .flag(Flag::new("timeout-ms", FlagType::Int)
            .description("Limit individual evaluations to this many milliseconds (default: 10000)"))
        .flag(
            Flag::new("eng", FlagType::Bool)
                .description("Engineering mode. Modes can also be switched between by typing `mode [normal|eng]`.")
        )
        .flag(
            Flag::new("angle-unit", FlagType::String)
                .description("Unit used for angles, either rad or deg. This can also be specified using an environment variable with the name 'ANGLE_UNIT'.")
                .alias("a"),
        )
        .flag(
            Flag::new("max-recursion-depth", FlagType::Int)
                .description("The maximum allowed recursion depth. This is used to avoid crashes."),
        )
        .flag(
            Flag::new("no-leading-eq", FlagType::Bool)
                .description("Don't include an equal sign at the start of results")
        )
        .flag(
            Flag::new("raw", FlagType::Bool)
                .description("Print the full-precision result without pretty or engineering formatting.")
                .alias("r")
        );

    app.run(args);
}

fn default_action(context: &Context) {
    #[cfg(windows)]
    ansi_term::enable_ansi_support().unwrap_or_default();

    let angle_unit = match context.string_flag("angle-unit") {
        Ok(unit) => unit,
        Err(FlagError::NotFound) => env::var("ANGLE_UNIT").unwrap_or_else(|_| "rad".into()),
        Err(_) => fail("Invalid angle unit. Expected 'rad' or 'deg'."),
    };
    if angle_unit != "rad" && angle_unit != "deg" {
        fail("Invalid angle unit. Expected 'rad' or 'deg'.");
    }
    let mut parser_context = parser::Context::new()
        .set_angle_unit(&angle_unit)
        .set_timeout(Some(
            positive_option(context, "timeout-ms").unwrap_or(10_000),
        ));
    let bits = positive_option(context, "precision");
    let digits = positive_option(context, "digits");
    if bits.is_some() && digits.is_some() {
        fail("Use either --precision (bits) or --digits, not both.");
    }
    let precision = digits
        .map(|digits| digit_precision(digits).unwrap_or_else(|e| fail(e)))
        .or(bits)
        .unwrap_or(output::DEFAULT_PRECISION);
    if precision > 1_000_000 {
        fail("Precision must not exceed 1000000 bits.");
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
        Err(_) => fail("--input-file requires a path."),
    }

    let style = match (context.bool_flag("raw"), context.bool_flag("json")) {
        (true, true) => fail("Use either --raw or --json, not both."),
        (true, false) => output::Style::Raw,
        (false, true) => output::Style::Json,
        _ => output::Style::Pretty,
    };
    let no_leading = context.bool_flag("no-leading-eq");
    let script_path = match context.string_flag("run") {
        Ok(path) => Some(path),
        Err(FlagError::NotFound) => None,
        Err(_) => fail("--run requires a .kalker file path."),
    };
    if let Some(path) = script_path {
        if !context.args.is_empty() {
            fail("Use --run or a direct expression, not both.");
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
            println!("{}", help::render(query));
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
        Err("Requested precision must be 1–301029 decimal digits.")
    } else {
        Ok(bits as u32)
    }
}

fn positive_option(context: &Context, name: &str) -> Option<u32> {
    match context.int_flag(name) {
        Ok(value) => match u32::try_from(value) {
            Ok(value) if value > 0 => Some(value),
            _ => fail(&format!("--{name} requires a positive integer.")),
        },
        Err(FlagError::NotFound) => None,
        Err(_) => fail(&format!("--{name} requires a positive integer.")),
    }
}

fn fail(error: &str) -> ! {
    output::print_err(error);
    std::process::exit(1)
}
