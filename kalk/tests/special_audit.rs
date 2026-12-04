use kalk::parser;

fn eval(input: &str) -> (f64, f64) {
    let mut context = parser::Context::new();
    #[cfg(feature = "rug")]
    let result = parser::eval(&mut context, input, 128);
    #[cfg(not(feature = "rug"))]
    let result = parser::eval(&mut context, input);
    let value = result
        .unwrap_or_else(|e| panic!("{}: {}", input, e))
        .unwrap();
    (value.to_f64(), value.imaginary_to_f64())
}

#[test]
fn polylog_finite_extreme_complex_components() {
    let (re, im) = eval("polylog(0,1.6*10^308+1.6*10^308*i)");
    assert!((re + 1.0).abs() < 1e-14);
    assert!((im - 3.125e-309).abs() < 1e-320);
    let (re, im) = eval("polylog(1,1.6*10^308+1.6*10^308*i)");
    assert!((re + 710.0127858616918).abs() < 1e-11);
    assert!((im - 2.356194490192345).abs() < 1e-14);
}

#[test]
fn lambert_real_argument_rounded_below_branch_point() {
    for (branch, sign) in [(0, 1.0), (-1, -1.0)] {
        let (re, im) = eval(&format!("lambertw(-0.36787944117144233,{})", branch));
        assert!((re + 1.0).abs() <= f64::EPSILON);
        assert!((im - sign * 8.22007972e-9).abs() < 1e-16, "{}", im);
    }
}

#[test]
#[cfg(not(feature = "rug"))]
fn erfinv_near_zero_rounds_subnormally() {
    assert_eq!(eval("erfinv(10^-323/2)").0.to_bits(), 1);
    assert_eq!(eval("erfinv(-10^-323/2)").0.to_bits(), (1 << 63) | 1);
}

#[test]
#[cfg(not(feature = "rug"))]
fn quadrature_preserves_subnormal_final_integrals() {
    assert_eq!(eval("gaussquad(1,0,10^-323/2,1)").0.to_bits(), 1);
    assert_eq!(eval("gaussquad(1,0,10^-323/2,8)").0.to_bits(), 1);
    assert_eq!(eval("contourint(1,t,0,10^-323/2,2)").0.to_bits(), 1);
}

#[test]
fn contour_preserves_small_additive_motion_with_large_coordinates() {
    for input in [
        "contourint(1,10^15+t,0,1,16)",
        "contourint(1,10^15+t,0,1,128)",
        "contourint(1,10^13+t,0,1,64)",
        "contourint(1,t,10^15,10^15+1,64)",
    ] {
        let (re, im) = eval(input);
        assert!((re - 1.0).abs() < 1e-12 && im == 0.0, "{}: {}", input, re);
    }
}

#[test]
fn contour_differentiates_additive_translations_with_nonconstant_integrand() {
    let (re, im) = eval("contourint(Im(z),10^15+t+i*t,0,1,16)");
    assert!(
        (re - 0.5).abs() < 1e-10 && (im - 0.5).abs() < 1e-10,
        "{} + {}i",
        re,
        im
    );
}
