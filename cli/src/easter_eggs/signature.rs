use std::f64::consts::TAU;

const SAMPLE_COUNT: usize = 512;
const TRACE_POINTS: usize = 960;
const TERMS: usize = 128;
const HEIGHT: usize = 16;
const INK_COLS: usize = 48;
const ROTOR_COLS: usize = 11;
const ROTORS: usize = 3;
const STEPS: usize = 120;
const FRAME_MS: u64 = 30;

#[derive(Clone, Copy, Default)]
struct Point {
    x: f64,
    y: f64,
}

impl Point {
    fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    fn add(self, b: Self) -> Self {
        Self::new(self.x + b.x, self.y + b.y)
    }

    fn sub(self, b: Self) -> Self {
        Self::new(self.x - b.x, self.y - b.y)
    }

    fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s)
    }

    fn rotate(self, theta: f64) -> Self {
        let (s, c) = theta.sin_cos();
        Self::new(self.x * c - self.y * s, self.x * s + self.y * c)
    }

    fn distance(self, b: Self) -> f64 {
        (self.x - b.x).hypot(self.y - b.y)
    }
}

// One pen stroke, laid out letter by letter. Retracing it closes the input
// curve without adding a straight line from the final d back to the v.
const A: &[(f64, f64)] = &[
    (0.0, 0.16),
    (0.12, 0.77),
    (0.47, 1.02),
    (0.89, 0.88),
    (0.86, 0.43),
    (0.52, 0.08),
    (0.20, 0.04),
    (0.08, 0.38),
    (0.2, 0.8),
    (0.59, 0.98),
    (0.89, 0.83),
    (0.78, 0.28),
    (0.97, 0.03),
    (1.15, 0.22),
];
const LETTERS: &[&[(f64, f64)]] = &[
    &[(0.0, 1.05), (0.48, 0.0), (1.0, 1.07)],
    A,
    &[
        (0.0, 0.22),
        (0.16, 0.76),
        (0.49, 1.02),
        (0.90, 0.85),
        (0.83, 0.43),
        (0.56, 0.08),
        (0.22, 0.04),
        (0.09, 0.40),
        (0.2, 0.79),
        (0.62, 0.95),
        (0.91, 0.83),
        (0.70, -0.47),
        (0.39, -0.74),
        (0.10, -0.62),
        (0.14, -0.38),
        (0.50, -0.15),
        (1.16, 0.22),
    ],
    A,
    &[
        (0.0, 0.22),
        (0.23, 0.66),
        (0.45, 1.54),
        (0.37, 1.85),
        (0.21, 1.68),
        (0.12, 0.87),
        (0.17, 0.18),
        (0.43, 0.02),
        (0.76, 0.11),
        (0.98, 0.49),
        (0.90, 0.83),
        (0.66, 1.03),
        (0.42, 0.91),
        (0.28, 0.61),
        (0.59, 0.37),
        (1.15, 0.29),
    ],
    &[
        (0.0, 0.22),
        (0.24, 0.76),
        (0.29, 0.98),
        (0.22, 0.23),
        (0.22, 0.04),
        (0.44, 0.62),
        (0.71, 0.91),
        (0.91, 0.88),
        (0.97, 0.55),
        (0.86, 0.20),
        (0.96, 0.04),
        (1.16, 0.21),
    ],
    &[
        (0.0, 0.22),
        (0.14, 0.74),
        (0.47, 1.0),
        (0.89, 0.84),
        (0.79, 0.43),
        (0.52, 0.08),
        (0.20, 0.04),
        (0.08, 0.38),
        (0.2, 0.8),
        (0.6, 0.98),
        (0.89, 0.83),
        (1.05, 1.73),
        (0.99, 1.91),
        (0.85, 1.52),
        (0.70, 0.40),
        (0.80, 0.08),
        (1.06, 0.02),
        (1.31, 0.27),
    ],
];

fn sample_stroke() -> Vec<Point> {
    let path: Vec<_> = LETTERS
        .iter()
        .enumerate()
        .flat_map(|(i, glyph)| {
            glyph
                .iter()
                .map(move |&(x, y)| Point::new(x + 1.19 * i as f64, y))
        })
        .collect();
    let closed: Vec<_> = path
        .iter()
        .copied()
        .chain(path.iter().rev().skip(1).copied())
        .collect();
    let lengths: Vec<_> = closed.windows(2).map(|p| p[0].distance(p[1])).collect();
    let step = lengths.iter().sum::<f64>() / SAMPLE_COUNT as f64;
    let (mut segment, mut start) = (0, 0.0);
    (0..SAMPLE_COUNT)
        .map(|j| {
            let at = j as f64 * step;
            while at > start + lengths[segment] && segment + 1 < lengths.len() {
                start += lengths[segment];
                segment += 1;
            }
            let a = closed[segment];
            a.add(
                closed[segment + 1]
                    .sub(a)
                    .scale((at - start) / lengths[segment]),
            )
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Term {
    frequency: i32,
    coefficient: Point,
}

fn fourier(samples: &[Point], bandwidth: i32, count: usize) -> Vec<Term> {
    let scale = 1.0 / samples.len() as f64;
    let term = |frequency| Term {
        frequency,
        coefficient: samples
            .iter()
            .enumerate()
            .fold(Point::default(), |sum, (j, z)| {
                sum.add(z.rotate(-TAU * f64::from(frequency) * j as f64 * scale))
            })
            .scale(scale),
    };
    let mut modes: Vec<_> = (-bandwidth..=bandwidth)
        .filter(|&k| k != 0)
        .map(term)
        .collect();
    modes.sort_by(|a, b| {
        let size = |p: Point| p.x * p.x + p.y * p.y;
        size(b.coefficient).total_cmp(&size(a.coefficient))
    });
    let mut terms = vec![term(0)];
    terms.extend(modes.into_iter().take(count.saturating_sub(1)));
    terms
}

fn evaluate(terms: &[Term], t: f64) -> Point {
    terms.iter().fold(Point::default(), |sum, term| {
        sum.add(term.coefficient.rotate(TAU * f64::from(term.frequency) * t))
    })
}

#[derive(Clone)]
struct Canvas {
    cols: usize,
    rows: usize,
    cells: Vec<u8>,
}

impl Canvas {
    fn new(cols: usize, rows: usize) -> Self {
        Self {
            cols,
            rows,
            cells: vec![0; cols * rows],
        }
    }

    fn dot(&mut self, x: usize, y: usize) {
        const MASK: [[u8; 2]; 4] = [[1, 8], [2, 16], [4, 32], [64, 128]];
        self.cells[(y / 4) * self.cols + x / 2] |= MASK[y % 4][x % 2];
    }

    fn pixel(&self, p: Point) -> Option<(usize, usize)> {
        let (x, y) = (p.x.round(), p.y.round());
        if (0.0..(2 * self.cols) as f64).contains(&x) && (0.0..(4 * self.rows) as f64).contains(&y)
        {
            Some((x as usize, y as usize))
        } else {
            None
        }
    }

    fn point(&mut self, p: Point) {
        if let Some((x, y)) = self.pixel(p) {
            self.dot(x, y);
        }
    }

    fn mark(&self, layer: &mut [char], point: Point, symbol: char) {
        if let Some((x, y)) = self.pixel(point) {
            layer[(y / 4) * self.cols + x / 2] = symbol;
        }
    }

    fn row(&self, y: usize, layer: &[char]) -> String {
        let start = y * self.cols;
        self.cells[start..start + self.cols]
            .iter()
            .zip(&layer[start..start + self.cols])
            .map(|(&mask, &guide)| {
                if mask == 0 || matches!(guide, 'o' | '+') {
                    guide
                } else {
                    char::from_u32(0x2800 + u32::from(mask)).unwrap()
                }
            })
            .collect()
    }
}

struct Signature {
    terms: Vec<Term>,
    points: Vec<Point>,
}

fn phase(sample: usize) -> f64 {
    sample as f64 / (2 * TRACE_POINTS) as f64
}

fn frame_sample(frame: usize) -> usize {
    TRACE_POINTS * frame / STEPS
}

fn signature() -> Signature {
    let terms = fourier(&sample_stroke(), 120, TERMS);
    // The first half-period writes the signature; the second retraces it.
    let points = (0..=TRACE_POINTS)
        .map(|sample| evaluate(&terms, phase(sample)))
        .collect();
    Signature { terms, points }
}

struct Camera {
    anchor: Point,
    scale: f64,
}

impl Camera {
    fn fit(trace: &Signature) -> Self {
        // Fit all translated frames once, not separately: this guarantees
        // consistent scale and a motionless on-screen pen, even in loops.
        let (mut left, mut right, mut vertical) = (0.0_f64, 0.0_f64, 0.0_f64);
        for frame in 0..=STEPS {
            let at = frame_sample(frame);
            let pen = trace.points[at];
            for &p in &trace.points[..=at] {
                let d = p.sub(pen);
                left = left.min(d.x);
                right = right.max(d.x);
                vertical = vertical.max(d.y.abs());
            }
        }
        let margin = 2.0;
        let width = (2 * INK_COLS - 1) as f64 - 2.0 * margin;
        let height = (4 * HEIGHT - 1) as f64 - 2.0 * margin;
        let scale = (width / (right - left)).min(height / (2.0 * vertical));
        let padding = (width - (right - left) * scale) / 2.0;
        let anchor = Point::new(
            (margin + padding - left * scale).round(),
            ((4 * HEIGHT - 1) as f64 / 2.0).round(),
        );
        Self { anchor, scale }
    }

    fn project(&self, point: Point, pen: Point) -> Point {
        let local = point.sub(pen).scale(self.scale);
        self.anchor.add(Point::new(local.x, -local.y))
    }
}

struct Rotor {
    term: Term,
    center: Point,
    scale: f64,
}

impl Rotor {
    fn bank(trace: &Signature) -> Vec<Self> {
        trace.terms[1..=ROTORS]
            .iter()
            .enumerate()
            .map(|(i, &term)| Self {
                term,
                center: Point::new((ROTOR_COLS - 1) as f64, 10.0 + 21.0 * i as f64),
                // Equal-size gauges show angular phase, not coefficient magnitude.
                scale: 8.5 / term.coefficient.distance(Point::default()),
            })
            .collect()
    }

    fn vector(&self, t: f64) -> Point {
        let v = self
            .term
            .coefficient
            .rotate(TAU * f64::from(self.term.frequency) * t);
        Point::new(v.x, -v.y).scale(self.scale)
    }

    fn ring(&self, canvas: &mut Canvas) {
        let radius = self.vector(0.0).distance(Point::default());
        for i in 0..160 {
            let p = Point::new(radius, 0.0).rotate(TAU * i as f64 / 160.0);
            canvas.point(self.center.add(p));
        }
    }

    fn hand(&self, t: f64, canvas: &mut Canvas, layer: &mut [char]) {
        let v = self.vector(t);
        for i in 0..=32 {
            canvas.point(self.center.add(v.scale(i as f64 / 32.0)));
        }
        canvas.mark(layer, self.center.add(v), 'o');
    }
}

pub(super) fn frames() -> Vec<(String, u64)> {
    let trace = signature();
    let camera = Camera::fit(&trace);
    let rotors = Rotor::bank(&trace);
    let mut rings = Canvas::new(ROTOR_COLS, HEIGHT);
    for rotor in &rotors {
        rotor.ring(&mut rings);
    }
    (0..=STEPS)
        .map(|frame| {
            let sample = frame_sample(frame);
            let moving = frame < STEPS;
            let pen = trace.points[sample];
            let mut ink = Canvas::new(INK_COLS, HEIGHT);
            let mut ink_layer = vec![' '; INK_COLS * HEIGHT];
            let mut panel = rings.clone();
            let mut panel_layer = vec![' '; ROTOR_COLS * HEIGHT];
            for &p in &trace.points[..=sample] {
                ink.point(camera.project(p, pen));
            }
            if moving {
                ink.mark(&mut ink_layer, camera.anchor, '+');
                for rotor in &rotors {
                    rotor.hand(phase(sample), &mut panel, &mut panel_layer);
                }
            }

            let mut lines = Vec::with_capacity(HEIGHT + 3);
            lines.push(if moving {
                format!("{:<width$} │ 3 rotors", "Fixed pen", width = INK_COLS)
            } else {
                String::new()
            });
            lines.extend((0..HEIGHT).map(|y| {
                let art = ink.row(y, &ink_layer);
                if moving {
                    format!("{} │ {}", art, panel.row(y, &panel_layer))
                } else {
                    art
                }
            }));
            lines.push(format!("vagabnd  /  {} Fourier terms", trace.terms.len()));
            lines.push(if moving {
                "3 of 127 rotors. Rings show phase; the sum drives the ink.".into()
            } else {
                " ".into()
            });
            (lines.join("\n"), if moving { FRAME_MS } else { 0 })
        })
        .collect()
}

#[cfg(test)]
#[path = "signature_tests.rs"]
mod tests;
