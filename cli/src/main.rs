mod easter_eggs;
mod output;
mod repl;

use kalk::kalk_value::ScientificNotationFormat;
use kalk::parser;
use seahorse::{error::FlagError, App, Context, Flag, FlagType};
use std::{convert::TryFrom, env, fs};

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
        .set_timeout(None);
    let precision = positive_option(context, "precision").unwrap_or(output::DEFAULT_PRECISION);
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

    if context.args.is_empty() {
        // REPL
        repl::start(
            &mut parser_context,
            precision,
            format,
            context.bool_flag("no-leading-eq"),
            context.bool_flag("raw"),
        );
    } else {
        // Direct output
        if let Err(error) = output::eval(
            &mut parser_context,
            &context.args.join(" "),
            precision,
            10u8,
            format,
            context.bool_flag("no-leading-eq"),
            context.bool_flag("raw"),
        ) {
            fail(&error);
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
    let content = fs::read_to_string(file_name).map_err(|error| format!("{file_name}: {error}"))?;
    parser::eval(parser_context, &content, precision)
        .map(|_| ())
        .map_err(|error| format!("{file_name}: {error}"))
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
