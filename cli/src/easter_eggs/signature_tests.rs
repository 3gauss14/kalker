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
    assert_eq!(canvas.row(0), "⢁⠂");
}
