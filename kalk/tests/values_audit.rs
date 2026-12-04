use kalk::kalk_value::ScientificNotationFormat;
use kalk::parser::{self, Context};

fn evaluate(
    expr: &str,
) -> Result<kalk::calculation_result::CalculationResult, kalk::errors::KalkError> {
    let mut ctx = Context::new();
    #[cfg(feature = "rug")]
    let result = parser::eval(&mut ctx, expr, 53)?;
    #[cfg(not(feature = "rug"))]
    let result = parser::eval(&mut ctx, expr)?;
    Ok(result.unwrap())
}

#[test]
fn scalar_left_and_matrix_product_preserve_operand_order() {
    assert_eq!(evaluate("10-[1,2]").unwrap().to_string(), "(9, 8)");
    let result = evaluate("(1,0)*[1,2,3;4,5,6]").unwrap();
    assert_eq!(result.to_string(), "(1, 2, 3)");
    assert_eq!(
        evaluate("10-[1,2;3,4]")
            .unwrap()
            .to_string()
            .split_whitespace()
            .collect::<String>(),
        "[9,87,6]"
    );
}

#[test]
fn comparisons_and_powers_agree_with_mathematical_values() {
    for expr in ["(1,2)=(1,2,3)", "[1,2;3,4]=[1,2;3,4;5,6]"] {
        assert_eq!(evaluate(expr).unwrap().to_string(), "false");
    }
    assert_eq!(evaluate("0<10^(-9)").unwrap().to_string(), "true");
    assert!(evaluate("[1,2;3,4]^1.0000001").is_err());
    assert_eq!(
        evaluate("[1,2;3,4]^0")
            .unwrap()
            .to_string()
            .split_whitespace()
            .collect::<String>(),
        "[1,00,1]"
    );
    assert!((evaluate("(-2)^1.5").unwrap().imaginary_to_f64() + 2.82842712474619).abs() < 1e-10);
}

#[test]
fn formatting_never_turns_a_nonzero_value_into_zero() {
    assert_eq!(evaluate("0").unwrap().to_string_big(), "0");
    assert_eq!(evaluate("100").unwrap().to_string_big(), "100");
    assert!(evaluate("1-2i").unwrap().to_string_big().contains(" - 2i"));
    assert_eq!(evaluate("(i,-2i)").unwrap().to_string(), "(i, -2i)");
    let display = evaluate("1+10^(-17)i")
        .unwrap()
        .to_string_pretty_format(ScientificNotationFormat::Normal);
    assert!(display.contains("10^-17 i"), "{}", display);
}

#[test]
fn augmented_columns_do_not_change_matrix_numerical_rank() {
    assert_eq!(
        evaluate("rank([1,1;1,1+5*10^(-15)])").unwrap().to_f64(),
        2.0
    );
    assert!(evaluate("inv([1,1;1,1+5*10^(-15)])").is_ok());
    assert!(evaluate("linsolve([1,0;0,0],(10^20,1))").is_err());
    assert_eq!(evaluate("rref([1,2])").unwrap().to_string(), "[1, 2]");
}

#[test]
fn radix_formats_each_complex_component_and_decimal_suffix_parses() {
    let mut result = evaluate("-1.5+(10^10)i").unwrap();
    assert!(result.set_radix(16));
    let pretty = result.to_string_pretty();
    assert!(pretty.contains("-1.8₁₆ + 2540be400₁₆i"), "{}", pretty);
    assert_eq!(evaluate("23.5_10").unwrap().to_f64(), 23.5);
}

#[cfg(feature = "rug")]
#[test]
fn values_outside_f64_range_keep_magnitude() {
    for (expr, expected) in [("10^600", "10^600"), ("10^(-600)", "10^-600")] {
        let result = evaluate(expr).unwrap().to_string_pretty();
        assert!(
            result.contains(expected) && !result.contains('∞'),
            "{}",
            result
        );
    }
    let result = evaluate("(10^600,-i)").unwrap().to_string();
    assert_eq!(result, "(10^600, -i)");
}

#[test]
fn complex_division_avoids_square_overflow_or_underflow() {
    for expr in [
        "(1e200+1e200i)/(1e200+1e200i)",
        "(1e-200+1e-200i)/(1e-200+1e-200i)",
    ] {
        let result = evaluate(expr).unwrap();
        assert!((result.to_f64() - 1.0).abs() < 1e-12 && result.imaginary_to_f64() == 0.0);
    }
}

#[test]
fn unit_products_and_quotients_keep_dimensions() {
    let with_units = |expr| evaluate(&format!("unit m = cm / 100\nunit s = min * 60\n{}", expr));
    let m_times_s = with_units("(2 m)*(3 s)").unwrap().to_string_pretty();
    assert!(m_times_s.contains("6 m*s"), "{}", m_times_s);
    let cancel = with_units("((2 m)*(3 s))/(3 s)")
        .unwrap()
        .to_string_pretty();
    assert!(
        cancel.contains("2 m") && !cancel.contains('*'),
        "{}",
        cancel
    );
    let scaled = with_units("(1 m)+(2 cm)").unwrap();
    assert!((scaled.to_f64() - 1.02).abs() < 1e-14);
    let z = with_units("(1 m)+((2+3i) cm)").unwrap();
    assert!((z.to_f64() - 1.02).abs() < 1e-14 && (z.imaginary_to_f64() - 0.03).abs() < 1e-14);
    assert!(with_units("(2 m)+(3 s)").is_err());
}
