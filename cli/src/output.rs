use kalk::{kalk_value::ScientificNotationFormat, parser};

pub(crate) const DEFAULT_PRECISION: u32 = 1024;

pub fn eval(
    parser: &mut parser::Context,
    input: &str,
    precision: u32,
    base: u8,
    format: ScientificNotationFormat,
    no_leading_equal: bool,
    raw: bool,
) -> Result<(), String> {
    match parser::eval(parser, input, precision) {
        Ok(Some(mut result)) => {
            if base != 10 && !result.set_radix(base) {
                return Err("Invalid base. Change it by typing eg. `base 10`.".into());
            }

            if !raw {
                let mut result_str = result.to_string_pretty_format(format);
                if no_leading_equal {
                    result_str = result_str
                        .trim_start_matches('=')
                        .trim_start_matches('≈')
                        .trim_start()
                        .to_string();
                }

                println!("{}", result_str);

                return Ok(());
            }

            println!("{}", result.to_string_big())
        }
        Ok(None) => {}
        Err(err) => return Err(err.to_string()),
    }
    Ok(())
}

pub fn print_err(msg: &str) {
    eprintln!("{}", msg);
}
