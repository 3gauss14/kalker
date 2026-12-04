use kalk::calculation_result::CalculationResult;
use kalk::errors::KalkError;
use kalk::parser::{self, Context};

fn evaluate(expr: &str) -> Result<CalculationResult, KalkError> {
    let mut context = Context::new();
    #[cfg(feature = "rug")]
    let result = parser::eval(&mut context, expr, 128)?;
    #[cfg(not(feature = "rug"))]
    let result = parser::eval(&mut context, expr)?;
    Ok(result.expect("expected a calculator result"))
}

#[test]
fn report_and_residual_are_available_in_calculator_syntax() {
    for (expr, expected) in [
        ("linsolve_info([1,0;0,1],(2,3))⟦1⟧", 1.0),
        ("linsolve_info([1,0;0,0],(2,3))⟦1⟧", 0.0),
        ("linsolve_info([1,0;0,0],(2,0))⟦1⟧", 2.0),
        ("linsolve_info([1,0;0,1],(2,3))⟦3⟧", 0.0),
        ("linresidual([1,0;0,1],(0,0),(3,4))", 5.0),
    ] {
        assert_eq!(evaluate(expr).unwrap().to_f64(), expected, "{}", expr);
    }
    assert!(evaluate("linresidual([1,0;0,1],(0,0,0),(3,4))").is_err());
}

#[test]
fn row_trace_reports_pivot_swaps() {
    let result = evaluate("rref_ops([0,3;2,1])⟦2⟧").unwrap().to_string();
    assert!(result.starts_with("(1, 1, 2, 0,"), "{}", result);
}
