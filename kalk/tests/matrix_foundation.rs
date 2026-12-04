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
fn decomposition_and_analysis_entrypoints_are_callable() {
    for expr in [
        "lu([1,2;3,4])",
        "qr([1,2,3;4,5,6])",
        "cholesky([4,2;2,3])",
        "charpoly([2,0;0,3])",
        "matnorms([2,0;0,3])",
        "pinv([1,2;2,4])",
        "svd([1,2,3;4,5,6])",
        "eigencheck([2,0;0,3],3,(0,1))",
        "eigh([2,1;1,2])",
        "leastsq([1;1],(1,3))",
    ] {
        evaluate(expr).unwrap_or_else(|error| panic!("{}: {}", expr, error));
    }
    assert_eq!(evaluate("matcond([2,0;0,3])").unwrap().to_f64(), 1.5);
    assert!(evaluate("cholesky([1,2;2,1])").is_err());
    assert!(evaluate("eigencheck([2,0;0,3],3,(0,0))").is_err());
    assert!(evaluate("eigh([2,1;0,2])").is_err());
}

#[test]
fn exact_integer_pairs_and_structured_solvers_are_callable() {
    for (expr, expected) in [
        ("linsolveq([1,1],[2,3],[1],[1])⟦1⟧", 2.0),
        ("linsolveq([0],[1],[1],[1])⟦1⟧", 0.0),
        ("linsolve_method([2,1;1,2],(4,5),3)⟦2⟧", 2.0),
        ("tridisolve([1,1],[2,3,2],[1,1],[4,10,8])⟦3⟧", 3.0),
        ("sparsemv([1,2,3;2,1,-2],[4,5],2)⟦2⟧", -8.0),
        ("detq([1,0;0,1],[2,1;1,3])⟦2⟧", 6.0),
    ] {
        let value = evaluate(expr)
            .unwrap_or_else(|error| panic!("{}: {}", expr, error))
            .to_f64();
        assert!((value - expected).abs() < 1e-12, "{}: {}", expr, value);
    }
    assert!(evaluate("invq([1,0;0,1],[2,1;1,3])").is_ok());
    assert!(evaluate("rrefq([1,1],[2,3])").is_ok());
    assert!(evaluate("rrefq([1,1],[2,0])").is_err());
}
