use super::*;

#[test]
fn dft_recovers_a_single_rotating_vector() {
    let v = Point::new(1.0, -0.5);
    let offset = Point::new(2.0, 3.0);
    let samples: Vec<_> = (0..32)
        .map(|j| offset.add(v.rotate(TAU * j as f64 / 32.0)))
        .collect();
    let terms = fourier(&samples, 8, 2);
    assert_eq!(terms[0].frequency, 0);
    assert_eq!(terms[1].frequency, 1);
    let expected = offset.add(v.rotate(TAU / 4.0));
    let reconstructed = evaluate(&terms, 0.25);
    assert!(reconstructed.distance(expected) < 1e-12);
}

#[test]
fn signature_returns_to_its_start_over_a_period() {
    let signature = signature();
    assert_eq!(signature.points.len(), TRACE_POINTS + 1);
    assert!(signature.terms.len() > 100);
    assert!(evaluate(&signature.terms, 1.0).distance(signature.points[0]) < 1e-10);
    assert!(
        signature
            .points
            .first()
            .unwrap()
            .distance(*signature.points.last().unwrap())
            > 5.0
    );
}

#[test]
fn canvas_dot_order_matches_braille() {
    let mut canvas = Canvas::new(2, 1);
    canvas.dot(0, 0);
    canvas.dot(1, 3);
    canvas.dot(2, 1);
    assert_eq!(canvas.row(0, &[' '; 2]), "⢁⠂");
}

#[test]
fn frames_leave_time_to_follow_the_fourier_pen() {
    let frames = frames();
    let elapsed = frames.iter().map(|(_, duration)| *duration).sum::<u64>();
    assert_eq!(elapsed, 3_600);
    assert_eq!(frames.len(), 121);
    assert!(frames[..120].iter().all(|(_, duration)| *duration == 30));
    let first = &frames.first().unwrap().0;
    let last = &frames.last().unwrap().0;
    assert!(first.contains("Fixed pen"));
    assert!(first.contains("3 of 127 rotors"));
    assert!(first.contains('+'));
    assert!(!last.contains('+'));
    assert!(last.contains("128 Fourier terms"));
}

#[test]
fn the_pen_is_fixed_while_the_completed_stroke_scrolls() {
    let trace = signature();
    let camera = Camera::fit(&trace);
    let canvas = Canvas::new(INK_COLS, HEIGHT);
    let anchor = canvas.pixel(camera.anchor).unwrap();
    let mut previous = None;
    for frame in 0..=STEPS {
        let sample = frame_sample(frame);
        let pen = trace.points[sample];
        assert_eq!(canvas.pixel(camera.project(pen, pen)), Some(anchor));
        for &p in &trace.points[..=sample] {
            assert!(canvas.pixel(camera.project(p, pen)).is_some());
        }
        previous = Some(canvas.pixel(camera.project(trace.points[0], pen)).unwrap());
    }
    assert!(anchor.0 > previous.unwrap().0 + 50);
}

#[test]
fn rotor_hands_move_around_fixed_centers_at_their_fourier_phase() {
    let trace = signature();
    for rotor in Rotor::bank(&trace) {
        let a = rotor.center.add(rotor.vector(0.0));
        let b = rotor
            .center
            .add(rotor.vector(0.25 / f64::from(rotor.term.frequency)));
        assert!(a.distance(b) > 1e-3);
        assert!((a.distance(rotor.center) - b.distance(rotor.center)).abs() < 1e-12);
    }
}
