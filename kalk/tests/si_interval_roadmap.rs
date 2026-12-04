use kalk::{
    calculation_result::CalculationResult,
    errors::KalkError,
    parser::{eval, Context},
};

fn run(ctx: &mut Context, input: &str) -> Result<Option<CalculationResult>, KalkError> {
    #[cfg(feature = "rug")]
    return eval(ctx, input, 128);
    #[cfg(not(feature = "rug"))]
    return eval(ctx, input);
}

fn result(ctx: &mut Context, input: &str) -> CalculationResult {
    run(ctx, input)
        .unwrap_or_else(|e| panic!("{}: {}", input, e))
        .unwrap()
}

#[test]
fn si_dimensions_normalize_compounds_and_scaled_inputs() {
    let mut ctx = Context::new();
    for (input, expected) in [
        ("2 kg·m/s² + 3 N", 5.0),
        ("1 N to kg·m/s²", 1.0),
        ("3 cm + 2 m", 2.03),
        ("(3 kg)*(2 m)/(2 s)^2", 1.5),
        ("1 kg*m*s^-2 + 1 N", 2.0),
    ] {
        let v = result(&mut ctx, input);
        assert!((v.to_f64() - expected).abs() < 1e-14, "{}", input);
    }
    for input in ["1 m + 2 s", "1 N = 1 J", "2 kg + 1", "1 N to kg"] {
        assert!(run(&mut ctx, input).is_err(), "{}", input);
    }
    assert_eq!(result(&mut ctx, "1 N = 1 kg*m/s^2").to_string_big(), "true");
    assert!((result(&mut ctx, "2 m*x=8 m").to_f64() - 4.0).abs() < 1e-10);
    assert!(run(&mut ctx, "2 m*x=8 s").is_err());
    assert_eq!(result(&mut ctx, "m=4; s=2; m/s").to_f64(), 2.0);
    let mut ctx = Context::new();
    run(&mut ctx, "unit ft = m / 0.3048").unwrap();
    // Existing user unit, angle conversion, and affine declaration paths.
    assert!((result(&mut ctx, "1 ft to m").to_f64() - 0.3048).abs() < 1e-14);
    assert!((result(&mut ctx, "tempconvert(32,2,0)").to_f64()).abs() < 1e-14);
    assert!((result(&mut ctx, "tempdelta(32,2,0)").to_f64() - 160.0 / 9.0).abs() < 1e-14);
    assert!((result(&mut ctx, "sin(90 deg)").to_f64() - 1.0).abs() < 1e-14);
}

#[test]
fn composite_exact_and_interval_plans_are_source_derived() {
    let mut ctx = Context::new();
    for (input, exact) in [
        ("[0.1+0.2,0.5][[1]]", "3/10"),
        ("[0.3/7,0;0,1][[1,1]]", "3/70"),
        ("sqrt(0.0625)+floor(-1.1)", "-7/4"),
        ("raw=[0.1/3,0.2]; raw[[1]]+0.1/3", "1/15"),
    ] {
        assert_eq!(
            result(&mut ctx, input).exact_form().as_deref(),
            Some(exact),
            "{}",
            input
        );
    }
    for input in [
        "interval_pow([-2,3],2) = [(0,1),(9,1)]",
        "uncertainty_linear([1,-1],[1,1;1,1]) = [(0,1),0]",
        "uncertainty_linear([1,1],[1,1;1,1]) = [(4,1),2]",
    ] {
        assert_eq!(result(&mut ctx, input).to_string_big(), "true", "{}", input);
    }
    let range = result(&mut ctx, "interval(0.1,0.3)*2-0.1");
    assert_eq!(range.value(), result(&mut ctx, "[(1,10),(1,2)]").value());
    let bound = result(&mut ctx, "u=uncertainty(0.3,0.1); u^2");
    assert_eq!(bound.value(), result(&mut ctx, "[(1,25),(4,25)]").value());
    assert_eq!(
        result(&mut ctx, "interval(1,2)*2=interval(2,4)").to_string_big(),
        "true"
    );
    assert!(run(&mut ctx, "[unset_variable,2][[2]]").is_err());
    assert!(run(&mut ctx, "interval(1,2)/interval(-1,1)").is_err());
    assert!(run(&mut ctx, "uncertainty_linear([1,1],[1,2;2,1])").is_err());
}
