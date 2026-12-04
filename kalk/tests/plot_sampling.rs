use kalk::{errors::KalkError, parser};

#[test]
fn lexical_samples_do_not_replace_global_or_ans() {
    let mut context = parser::Context::new();
    #[cfg(feature = "rug")]
    parser::eval(&mut context, "x=3\nf(u)=x+u\n42", 80).unwrap();
    #[cfg(not(feature = "rug"))]
    parser::eval(&mut context, "x=3\nf(u)=x+u\n42").unwrap();

    let (mut sampler, lo, hi) = parser::prepare_plot(
        &mut context,
        "f(x)+ans",
        "x",
        "0",
        "x",
        #[cfg(feature = "rug")]
        80,
    )
    .unwrap();
    assert_eq!((lo, hi), (0.0, 3.0));
    assert_eq!(sampler.sample(1.0, 60).unwrap(), (46.0, 0.0));
    assert_eq!(sampler.sample(2.0, 60).unwrap(), (47.0, 0.0));
    #[cfg(not(target_arch = "wasm32"))]
    assert_eq!(sampler.sample(1.0, 0), Err(KalkError::TimedOut));

    #[cfg(feature = "rug")]
    let result = parser::eval(&mut context, "x+ans", 80).unwrap().unwrap();
    #[cfg(not(feature = "rug"))]
    let result = parser::eval(&mut context, "x+ans").unwrap().unwrap();
    assert_eq!(result.to_f64(), 45.0);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn gesture_cancel_stops_sampling() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static INTERRUPT: AtomicBool = AtomicBool::new(false);
    let mut context =
        parser::Context::new().set_interrupt_check(|| INTERRUPT.load(Ordering::Relaxed));
    let (mut sampler, ..) = parser::prepare_plot(
        &mut context,
        "sin(t)",
        "t",
        "-1",
        "1",
        #[cfg(feature = "rug")]
        80,
    )
    .unwrap();
    INTERRUPT.store(true, Ordering::Relaxed);
    assert_eq!(sampler.sample(1.0, 60), Err(KalkError::Interrupted));
}
