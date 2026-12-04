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
    assert_eq!(canvas.row(0, None), "⢁⠂");
}

#[test]
fn frames_leave_time_to_follow_the_fourier_pen() {
    let frames = frames();
    let elapsed = frames.iter().map(|(_, duration)| *duration).sum::<u64>();
    assert!((3_000..=4_000).contains(&elapsed), "{} ms", elapsed);
    assert!(frames.len() >= 40);
    let first = &frames.first().unwrap().0;
    let last = &frames.last().unwrap().0;
    assert!(first.contains("3 circles shown"));
    assert!(first.contains("Pen tip (sum of all terms)"));
    assert!(first.contains('+'));
    assert!(!last.contains('+'));
    assert!(last.contains("128 Fourier terms"));
}
