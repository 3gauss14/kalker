use kalk::parser;

fn evaluate(input: &str) -> Result<(f64, f64), kalk::errors::KalkError> {
    let mut c = parser::Context::new();
    #[cfg(feature = "rug")]
    let result = parser::eval(&mut c, input, 160);
    #[cfg(not(feature = "rug"))]
    let result = parser::eval(&mut c, input);
    let value = result?.expect("reference expression returns a value");
    Ok((value.to_f64(), value.imaginary_to_f64()))
}
#[test]
fn values_near_poles_and_on_both_sides_of_complex_cuts() {
    for line in include_str!("data/special-reference.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let fields = line.split('\t').collect::<Vec<_>>();
        let [expression, r, i, tolerance] = fields.as_slice() else {
            panic!("bad fixture {}", line);
        };
        let (r, i, tolerance): (f64, f64, f64) = (
            r.parse().unwrap(),
            i.parse().unwrap(),
            tolerance.parse().unwrap(),
        );
        let (a, b) = evaluate(expression).unwrap_or_else(|e| panic!("{}: {}", expression, e));
        assert!(
            a.is_finite() && b.is_finite(),
            "{} returned nonfinite data",
            expression
        );
        let error = (a - r).hypot(b - i);
        let scale = r.hypot(i).max(f64::MIN_POSITIVE);
        assert!(
            error <= scale * tolerance,
            "{} got {}+{}i, expected {}+{}i, normalized error {}",
            expression,
            a,
            b,
            r,
            i,
            error / scale
        );
    }
}
#[test]
fn exact_poles_do_not_silently_return_finite_values() {
    for source in [
        "zeta(1)",
        "loggamma(0)",
        "loggamma(-1)",
        "polylog(1,1)",
        "polylog(0,1)",
    ] {
        assert!(
            evaluate(source).is_err(),
            "{} should reject the pole",
            source
        );
    }
}
