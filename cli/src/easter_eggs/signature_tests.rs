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
    assert!((3_000..=4_000).contains(&elapsed), "{} ms", elapsed);
    assert!(frames.len() >= 40);
    let first = &frames.first().unwrap().0;
    let last = &frames.last().unwrap().0;
    assert!(first.contains("One path: circles -> joints -> pen"));
    assert!(first.contains(": remaining vectors   + pen"));
    assert!(first.contains('+'));
    assert!(!last.contains('+'));
    assert!(last.contains("128 Fourier terms"));
}

#[test]
fn the_drawn_pen_is_the_tip_of_the_partial_chain_plus_remaining_terms() {
    let trace = signature();
    let mut view = trace.view;
    let guides = Construction::at(&trace, 417);
    guides.include_circles(&mut view);
    let view = view.with_margin();
    let expected = trace
        .terms
        .iter()
        .skip(1 + SHOWN)
        .fold(guides.joints[SHOWN], |sum, term| {
            sum.add(
                term.coefficient
                    .rotate(TAU * f64::from(term.frequency) * phase(417)),
            )
        });
    assert!(guides.pen.distance(expected) < 1e-12);

    let ink = Canvas::new(WIDTH, HEIGHT);
    let mut layer = vec![' '; WIDTH * HEIGHT];
    guides.draw(&ink, &mut layer, view);
    let (px, py) = ink.pixel(expected, view.low, view.high).unwrap();
    assert_eq!(layer[(py / 4) * WIDTH + px / 2], '+');
}
