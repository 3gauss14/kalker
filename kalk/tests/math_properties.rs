use kalk::{calculation_result::CalculationResult, parser};

fn result(src: &str) -> CalculationResult {
    let mut context = parser::Context::new();
    #[cfg(feature = "rug")]
    let result = parser::eval(&mut context, src, 160);
    #[cfg(not(feature = "rug"))]
    let result = parser::eval(&mut context, src);
    result.unwrap_or_else(|e| panic!("{}: {}", src, e)).unwrap()
}

fn close(src: &str, expected: f64, tolerance: f64) {
    let real = result(src).to_f64();
    assert!(
        (real - expected).abs() <= tolerance,
        "{}: {} != {}",
        src,
        real,
        expected
    );
}

#[test]
fn independent_small_integer_oracles() {
    // Deterministic varied inputs; reference arithmetic uses Rust integers,
    // not the calculator's lexer, symbolic rules or numeric backend.
    let mut state = 0x831cu32;
    let mut random = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        i64::from((state >> 16) % 31) - 15
    };
    for _ in 0..64 {
        let (a, b, c, d) = (random(), random(), random(), random());
        close(
            &format!("det([{a},{b};{c},{d}])"),
            (a * d - b * c) as f64,
            0.0,
        );
        let expression = format!("(({a})^2+({b})*({c})-({d}))");
        let value = result(&expression);
        assert_eq!(
            value.exact_form().unwrap(),
            (a * a + b * c - d).to_string(),
            "{}",
            expression
        );
        if d != 0 {
            close(
                &format!("(({a})+({b})/({d}))*({d})"),
                (a * d + b) as f64,
                0.0,
            );
        }
    }
}

#[test]
fn independent_series_and_recurrence_checks() {
    for s in 2_i32..=6 {
        let sum: f64 = (1..=12_000).map(|k| (k as f64).powi(-s)).sum();
        // Integral-test tail bound for sum_{k > N} k^{-s}.
        let upper = 12_000_f64.powi(1 - s) / f64::from(s - 1);
        let actual = result(&format!("zeta({s})")).to_f64();
        assert!(
            actual >= sum - 2e-12 && actual <= sum + upper + 2e-12,
            "zeta({}): {} not in [{}, {}]",
            s,
            actual,
            sum,
            sum + upper
        );
    }
    for k in 1..=12 {
        let x = k as f64 / 4.0;
        close(&format!("gamma({x}+1)/gamma({x})"), x, 2e-12);
        close(&format!("erf({x})+erfc({x})"), 1.0, 5e-14);
    }
}
