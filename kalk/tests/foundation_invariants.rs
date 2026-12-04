use kalk::{kalk_value::KalkValue, parser};

#[test]
fn arithmetic_enclosures_temperatures_and_branches_follow_their_contract() {
    let mut c = parser::Context::new();
    #[cfg(feature = "rug")]
    let mut eval = |s| parser::eval(&mut c, s, 128);
    #[cfg(not(feature = "rug"))]
    let mut eval = |s| parser::eval(&mut c, s);
    for s in [
        "assert(9007199254740993>9007199254740992)",
        "assert(1/3+1/6=1/2)",
        "assert(0.1+0.2=0.3 and 1=1)",
        "assert(1=1 or 1/0=0)",
        "assert(10+50%=15)",
        "assert(10+(50%)=21/2)",
        "assert(10-50%=5)",
        "assert(interval_mul([-1,2],[3,4])[[1]][[1]]=-4)",
        "assert(interval_mul([-1,2],[3,4])[[2]][[1]]=8)",
        "assert(abs(Im(log_branch(-1,1))-3*pi)<1e-12)",
        "assert(abs(tempconvert(0,0,1)-273.15)<1e-9)",
        "assert(abs(tempdelta(1,0,2)-1.8)<1e-12)",
        "assert(qty_check(qty_mul(qty(2,[1,0,0,0,0,0,0]),qty(3,[0,1,-2,0,0,0,0])),qty(1,[1,1,-2,0,0,0,0])))"
    ] {
        let v=eval(s).unwrap_or_else(|e|panic!("{}: {}",s,e)).unwrap();
        assert_eq!(v.value(),&KalkValue::Boolean(true),"{}",s);
    }
    for s in [
        "assert(9007199254740992=9007199254740993)",
        "interval_div([1,2],[-1,1])",
        "tempconvert(-300,0,1)",
        "qty_add(qty(1,[1,0,0,0,0,0,0]),qty(1,[0,1,0,0,0,0,0]))",
        "ode(t,t,t,0,1,2)",
    ] {
        assert!(eval(s).is_err(), "{}", s);
    }
    #[cfg(feature = "rug")]
    assert!(
        matches!(eval("verify_precision(ln(2))").unwrap().unwrap().value(),KalkValue::Vector(v) if v.len()==4)
    );
}

#[test]
fn trace_reports_method_and_stops_without_promising_a_proof() {
    let mut c = parser::Context::new();
    #[cfg(feature = "rug")]
    let result = parser::eval(&mut c, "integrate(0,1,x^2,dx)", 128);
    #[cfg(not(feature = "rug"))]
    let result = parser::eval(&mut c, "integrate(0,1,x^2,dx)");
    let result = result.unwrap().unwrap();
    assert!(result.explanation().contains("Adaptive quadrature"));
    assert!(result
        .explanation_language("ru")
        .contains("Адаптивная квадратура"));
}
