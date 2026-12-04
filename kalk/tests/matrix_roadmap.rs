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
fn nonsymmetric_eig_and_complex_eigencheck_are_available() {
    // Characteristic roots of the real companion matrix for x^3 - 1.
    let result = evaluate("eig([0,0,1;1,0,0;0,1,0])").unwrap().to_string();
    assert!(result.contains('i'), "{}", result);
    let r = evaluate("eigencheck([0,-1;1,0],i,(1,-i))⟦1⟧").unwrap();
    assert_eq!(r.to_f64(), 0.0);
    assert!(evaluate("eig([1,2,3;4,5,6])").is_err());
}

#[test]
fn elementary_row_operation_can_be_replayed_and_checked() {
    assert_eq!(
        evaluate("rowop([1,2;3,4],(3,2,1,3))⟦2,2⟧")
            .unwrap()
            .to_f64(),
        -2.0
    );
    let response = evaluate("rowverify([1,2;3,4],[1,2;0,-2],(3,2,1,3))")
        .unwrap()
        .to_string();
    assert!(response.starts_with("(true, 0)"), "{}", response);
    assert!(evaluate("rowop([1,2;3,4],(2,2,0,0))").is_err());
}
