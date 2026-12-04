use kalk::parser::{eval, Context};

fn calculate(
    input: &str,
) -> Result<Option<kalk::calculation_result::CalculationResult>, kalk::errors::KalkError> {
    let mut context = Context::new();
    #[cfg(feature = "rug")]
    return eval(&mut context, input, 53);
    #[cfg(not(feature = "rug"))]
    return eval(&mut context, input);
}

fn scalar(input: &str) -> f64 {
    calculate(input).unwrap().unwrap().to_f64()
}

fn true_expression(input: &str) {
    assert_eq!(
        calculate(input).unwrap().unwrap().to_string_big(),
        "true",
        "{input}"
    );
}

#[test]
fn scalar_stability() {
    assert_eq!(
        scalar("roundto(9007199254739993,1)"),
        9_007_199_254_739_993.
    );
    assert!((scalar("lerp(-(10^308),10^308,1.1)/10^308") - 1.2).abs() < 1e-14);
    true_expression("(rat(0.05131578947368421,20) = [1,20])");
}

#[test]
fn preserves_small_terms_in_extreme_vectors() {
    assert_eq!(scalar("dot([10^200,-(10^200),1],[10^200,10^200,1])"), 1.0);
    assert!(scalar("norm(proj([10^300,0],[10^(-100),10^300])*10^100 - [0,1])") < 1e-12);
    assert!((scalar("wmean([10^300,0],[10^(-300),10^300])*10^300") - 1.0).abs() < 1e-12);
}

#[test]
fn numeric_prelude_domain_checks() {
    for expression in [
        "gamma(1+i)",
        "(2+i)!",
        "gamma(-2)",
        "(-1)!",
        "bitand(1.5, 1)",
        "bitand(i,1)",
        "bitshift(1,32)",
        "root(2,0)",
        "nCr(3,4)",
        "nPr(3,4)",
    ] {
        assert!(calculate(expression).is_err(), "{}", expression);
    }
    assert!((scalar("gamma(-0.5)") + 2. * std::f64::consts::PI.sqrt()).abs() < 1e-12);
    assert!((scalar("nCr(200, 3)") - 1_313_400.).abs() < 1e-8);
    assert!((scalar("nPr(200, 3)") - 7_880_400.).abs() < 1e-8);
    assert!((scalar("abs(10^200 + 10^200*i)/10^200") - 2f64.sqrt()).abs() < 1e-14);
    true_expression("gcd(4,3+i) = (1+i)");
    assert!(scalar("abs(det([i,2;3,4]) - (-6+4i))") < 1e-12);
}

#[test]
fn determinant_preserves_exact_small_integers() {
    true_expression("det([-9,3;5,-3]) = 12");
    true_expression("det([-4,-1;5,3]) = -7");
    true_expression("det([0,2,1;3,0,4;0,2,5]) = -24");
    true_expression("det([0,2,1;3,0,4;0,2,1]) = 0");
    assert_ne!(scalar("det([1,0;0,1.00000000001])"), 1.0);
}

#[test]
fn cot_avoids_cancellation_near_the_origin() {
    assert!((scalar("cot(1e-9)*1e-9") - 1.0).abs() < 1e-14);
    assert!(scalar("abs(cot(1e-9 + 1e-9*i)*2e-9 - (1-i))") < 1e-14);
    assert!(scalar("abs(cot(2+1000i) + i)") < 1e-14);
}
