use std::f64::consts::TAU;

const SAMPLE_COUNT: usize = 512;
const TRACE_POINTS: usize = 960;
const TERMS: usize = 128;
const HEIGHT: usize = 10;
const WHEEL_WIDTH: usize = 13;
const INK_WIDTH: usize = 46;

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

    fn pixel(&self, p: Point, low: Point, high: Point) -> Option<(usize, usize)> {
        let x = (p.x - low.x) / (high.x - low.x);
        let y = (high.y - p.y) / (high.y - low.y);
        if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) {
            Some((
                (x * (2 * self.cols - 1) as f64).round() as usize,
                (y * (4 * self.rows - 1) as f64).round() as usize,
            ))
        } else {
            None
        }
    }

    fn point(&mut self, p: Point, low: Point, high: Point) {
        if let Some((x, y)) = self.pixel(p, low, high) {
            self.dot(x, y);
        }
    }

    fn row(&self, y: usize, pen: Option<(usize, usize)>) -> String {
        self.cells[y * self.cols..(y + 1) * self.cols]
            .iter()
            .enumerate()
            .map(|(x, &mask)| {
                if matches!(pen, Some((px, py)) if (px / 2, py / 4) == (x, y)) {
                    '+'
                } else if mask == 0 {
                    ' '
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
    low: Point,
    high: Point,
}

fn signature() -> Signature {
    let terms = fourier(&sample_stroke(), 120, TERMS);
    // The first half-period writes the signature; the second retraces it.
    let points: Vec<_> = (0..=TRACE_POINTS)
        .map(|j| evaluate(&terms, j as f64 / (2 * TRACE_POINTS) as f64))
        .collect();
    let (low, high) = points
        .iter()
        .fold((points[0], points[0]), |(low, high), p| {
            (
                Point::new(low.x.min(p.x), low.y.min(p.y)),
                Point::new(high.x.max(p.x), high.y.max(p.y)),
            )
        });
    Signature {
        terms,
        points,
        low,
        high,
    }
}

fn epicycles(terms: &[Term], t: f64) -> Canvas {
    let mut wheels = Canvas::new(WHEEL_WIDTH, HEIGHT);
    // Omit the translation, and show the three largest rotating terms.
    let mut center = Point::default();
    let range = terms[1..4]
        .iter()
        .map(|v| v.coefficient.distance(Point::default()))
        .sum::<f64>()
        * 1.04;
    // Terminal cells are roughly twice as tall as they are wide.
    let vertical = range * (2 * HEIGHT) as f64 / WHEEL_WIDTH as f64;
    let low = Point::new(-range, -vertical);
    let high = Point::new(range, vertical);
    for term in &terms[1..4] {
        let step = term.coefficient.rotate(TAU * f64::from(term.frequency) * t);
        for j in 0..96 {
            let p = center.add(term.coefficient.rotate(TAU * j as f64 / 96.0));
            wheels.point(p, low, high);
        }
        for j in 0..=24 {
            wheels.point(center.add(step.scale(j as f64 / 24.0)), low, high);
        }
        center = center.add(step);
    }
    wheels
}

pub(super) fn frames() -> Vec<(String, u64)> {
    let trace = signature();
    let mut ink = Canvas::new(INK_WIDTH, HEIGHT);
    let count = 48;
    let mut last = 0;
    (0..=count)
        .map(|frame| {
            let end = 1 + TRACE_POINTS * frame / count;
            for &p in &trace.points[last..end] {
                ink.point(p, trace.low, trace.high);
            }
            last = end;
            let wheels = epicycles(&trace.terms, frame as f64 / (2 * count) as f64);
            let pen = if frame < count {
                ink.pixel(trace.points[end - 1], trace.low, trace.high)
            } else {
                None
            };
            let mut lines = vec![format!(
                "{:<width$}{}",
                "3 circles shown",
                "Pen tip (sum of all terms)",
                width = WHEEL_WIDTH + 3,
            )];
            lines.extend(
                (0..HEIGHT).map(|y| format!("{}   {}", wheels.row(y, None), ink.row(y, pen))),
            );
            lines.push(format!("vagabnd  /  {} Fourier terms", trace.terms.len()));
            lines.push("Add the rotating arrows tip to tail. The sum moves the pen.".into());
            (lines.join("\n"), if frame == count { 0 } else { 70 })
        })
        .collect()
}

#[cfg(test)]
#[path = "signature_tests.rs"]
mod tests;
