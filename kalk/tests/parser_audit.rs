use kalk::parser::{self, Context};

#[cfg(feature = "rug")]
fn evaluate(
    context: &mut Context,
    expression: &str,
) -> Result<Option<kalk::calculation_result::CalculationResult>, kalk::errors::KalkError> {
    parser::eval(context, expression, 128)
}
#[cfg(not(feature = "rug"))]
fn evaluate(
    context: &mut Context,
    expression: &str,
) -> Result<Option<kalk::calculation_result::CalculationResult>, kalk::errors::KalkError> {
    parser::eval(context, expression)
}

#[test]
fn rejects_malformed_radix_literals() {
    let mut context = Context::new();
    for expression in ["0b102", "0x", "1_1", "1_37", "0x1..2"] {
        assert!(
            evaluate(&mut context, expression).is_err(),
            "{}",
            expression
        );
    }
}

fn number(context: &mut Context, expression: &str, expected: f64) {
    let actual = evaluate(context, expression)
        .unwrap_or_else(|error| panic!("{}: {}", expression, error))
        .unwrap()
        .to_f64();
    assert!(
        (actual - expected).abs() < 1e-10,
        "{}: {} != {}",
        expression,
        actual,
        expected
    );
}

#[test]
fn arithmetic_and_comparisons() {
    let mut context = Context::new();
    for (expression, expected) in [
        ("0x1E3", 483.0),
        ("123_10", 123.0),
        ("1E+3", 1000.0),
        ("1e3", 1000.0),
        ("1e-3", 0.001),
        ("2e", 2.0 * std::f64::consts::E),
        ("2 e-3", 2.0 * std::f64::consts::E - 3.0),
        ("-2^2", -4.0),
        ("2^-2", 0.25),
        ("2^3^2", 512.0),
        ("10/50%", 20.0),
        ("8% - 1", -0.92),
        ("8 % 3", 2.0),
        ("8 mod -3", 2.0),
        ("[1,2;3,4][[2]][[1]]", 3.0),
    ] {
        number(&mut context, expression, expected);
    }
    for (expression, expected) in [
        ("1<2<3<4", "true"),
        ("10/50%=20", "true"),
        ("false and sin(2i)>0", "false"),
        ("true or sin(2i)>0", "true"),
    ] {
        assert_eq!(
            evaluate(&mut context, expression)
                .unwrap()
                .unwrap()
                .to_string_pretty()
                .trim_start_matches("= ")
                .to_lowercase(),
            expected
        );
    }
    assert!(evaluate(&mut context, "[1,2][[1.8]]").is_err());
}

#[test]
fn failed_function_definition_does_not_replace_existing_definition() {
    let mut context = Context::new();
    evaluate(&mut context, "f(x)=x+10").unwrap();
    assert!(evaluate(&mut context, "f(x)=").is_err());
    number(&mut context, "f(2)", 12.0);
    evaluate(&mut context, "foo(longname)=longname+1").unwrap();
    number(&mut context, "foo(2)", 3.0);
    assert!(evaluate(&mut context, "bad(x,x)=x").is_err());
    assert!(evaluate(&mut context, "bad(x,2)=x").is_err());
}

#[test]
fn loops_and_comprehensions_have_lexical_bindings() {
    let mut context = Context::new();
    number(&mut context, "sum(k=1,2,sum(k=1,3,k))", 12.0);
    evaluate(&mut context, "k=3").unwrap();
    number(&mut context, "sum(k=k,5,k)", 12.0);
    evaluate(&mut context, "f(x)=sum(x=1,3,x)").unwrap();
    number(&mut context, "f(7)", 6.0);
    number(&mut context, "sum(j=1,2,[j,2*j])[[2]]", 6.0);
    evaluate(&mut context, "j=sum(j=1,3,j)").unwrap();
    number(&mut context, "j", 6.0);
    assert!(evaluate(&mut context, "loopvar=sum(loopvar=loopvar,3,loopvar)").is_err());
    evaluate(&mut context, "out=[out:1<=out<=3]").unwrap();
    number(&mut context, "out[[2]]", 2.0);
    assert!(evaluate(&mut context, "sum(j=1.5,3,j)").is_err());
    assert!(evaluate(&mut context, "sum(j=1,3+i,j)").is_err());

    for (expression, expected) in [
        ("[x:1<x and x<3 and x<5][[1]]", 2.0),
        ("[x:1.5<=x and x<3.2][[2]]", 3.0),
        ("[(x,y):0<x<5 and x mod 2=0,0<y<3][[3]][[1]]", 4.0),
        ("[(x,y):0<=x<3 and x!=0,0<y<3/x][[2]][[2]]", 2.0),
    ] {
        number(&mut context, expression, expected);
    }
    assert!(evaluate(&mut context, "[x:1<x and x<3 and x<5][[2]]").is_err());
    evaluate(&mut context, "x=20").unwrap();
    number(&mut context, "[x:1<x<5][[1]]", 2.0);
    number(&mut context, "x", 20.0);
}

#[test]
fn units_equation_display_and_ans_keep_their_types() {
    let mut context = Context::new();
    evaluate(&mut context, "unit km=m/1000").unwrap();
    let result = evaluate(&mut context, "1000m to km").unwrap().unwrap();
    assert_eq!(result.to_f64(), 1.0);
    assert!(result.to_string_pretty().ends_with("km"));
    number(&mut context, "1000m to m", 1000.0);
    assert!(evaluate(&mut context, "1000m to 1").is_err());

    let result = evaluate(&mut context, "(2x=4)+1").unwrap().unwrap();
    assert!(!result.to_string_pretty().contains("x "));
    let result = evaluate(&mut context, "(1=1,2=2)").unwrap().unwrap();
    assert!(result.to_string_pretty().contains("true"));
    evaluate(&mut context, "[1,2,3]").unwrap();
    number(&mut context, "ans[[3]]", 3.0);

    evaluate(&mut context, "T=3").unwrap();
    number(&mut context, "2^T", 8.0);
    number(&mut context, "[1,2;3,4]ᵀ[[1,2]]", 3.0);
}

#[test]
fn group_delimiters_and_suffixed_hex_are_unambiguous() {
    let mut context = Context::new();
    assert!(evaluate(&mut context, "(1+2]").is_err());
    assert!(evaluate(&mut context, "[1,2)").is_err());
    number(&mut context, "12a_16", 298.0);
    number(&mut context, "12a₁₆", 298.0);
    number(&mut context, "0X1E3", 483.0);
    assert!(evaluate(&mut context, "0b102₁₀").is_err());
    number(&mut context, "csc⁻¹(1)", std::f64::consts::FRAC_PI_2);
    number(&mut context, "cosech⁻¹(1)", 1f64.asinh());
}
