use std::f64::consts::TAU;

const SAMPLE_COUNT: usize = 512;
const TRACE_POINTS: usize = 960;
const TERMS: usize = 128;
const HEIGHT: usize = 16;
const WIDTH: usize = 60;
const SHOWN: usize = 3;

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

    fn mark(&self, layer: &mut [char], point: Point, view: View, symbol: char) {
        if let Some((x, y)) = self.pixel(point, view.low, view.high) {
            layer[(y / 4) * self.cols + x / 2] = symbol;
        }
    }

    fn row(&self, y: usize, layer: &[char]) -> String {
        let start = y * self.cols;
        self.cells[start..start + self.cols]
            .iter()
            .zip(&layer[start..start + self.cols])
            .map(|(&mask, &guide)| {
                if mask == 0 || matches!(guide, 'o' | '+' | '*' | ':') {
                    guide
                } else {
                    char::from_u32(0x2800 + u32::from(mask)).unwrap()
                }
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
struct View {
    low: Point,
    high: Point,
}

impl View {
    fn include(&mut self, p: Point) {
        self.low = Point::new(self.low.x.min(p.x), self.low.y.min(p.y));
        self.high = Point::new(self.high.x.max(p.x), self.high.y.max(p.y));
    }

    fn with_margin(self) -> Self {
        let center = self.low.add(self.high).scale(0.5);
        let half = self.high.sub(self.low).scale(0.53);
        // Plotting cells are about twice as tall as they are wide.
        let aspect = WIDTH as f64 / (2 * HEIGHT) as f64;
        let half = Point::new(half.x.max(half.y * aspect), half.y.max(half.x / aspect));
        Self {
            low: center.sub(half),
            high: center.add(half),
        }
    }
}

struct Signature {
    terms: Vec<Term>,
    points: Vec<Point>,
    view: View,
}

fn phase(sample: usize) -> f64 {
    sample as f64 / (2 * TRACE_POINTS) as f64
}

fn signature() -> Signature {
    let terms = fourier(&sample_stroke(), 120, TERMS);
    // The first half-period writes the signature; the second retraces it.
    let points: Vec<_> = (0..=TRACE_POINTS)
        .map(|sample| evaluate(&terms, phase(sample)))
        .collect();
    let mut view = View {
        low: points[0],
        high: points[0],
    };
    for &p in &points {
        view.include(p);
    }
    Signature {
        terms,
        points,
        view,
    }
}

struct Construction {
    joints: [Point; SHOWN + 1],
    pen: Point,
}

impl Construction {
    fn at(trace: &Signature, sample: usize) -> Self {
        // Start at the constant Fourier term, then attach the largest
        // rotating vectors head to tail. The pen uses this same sample of
        // the full Fourier sum, not a second animated time parameter.
        let mut joints = [trace.terms[0].coefficient; SHOWN + 1];
        for (i, term) in trace.terms[1..=SHOWN].iter().enumerate() {
            let arrow = term
                .coefficient
                .rotate(TAU * f64::from(term.frequency) * phase(sample));
            joints[i + 1] = joints[i].add(arrow);
        }
        Self {
            joints,
            pen: trace.points[sample],
        }
    }

    fn include_circles(&self, view: &mut View) {
        for pair in self.joints.windows(2) {
            let radius = pair[0].distance(pair[1]);
            let delta = Point::new(radius, radius);
            view.include(pair[0].sub(delta));
            view.include(pair[0].add(delta));
        }
    }

    fn draw(&self, canvas: &Canvas, layer: &mut [char], view: View) {
        let mut mark = |p, symbol| canvas.mark(layer, p, view, symbol);

        // A ring marks where each arrow may point. Its center is the
        // previous arrow's tip, not a separate origin.
        for pair in self.joints.windows(2) {
            let radius = pair[0].distance(pair[1]);
            for i in 0..192 {
                let v = Point::new(radius, 0.0).rotate(TAU * i as f64 / 192.0);
                mark(pair[0].add(v), '·');
            }
        }
        for pair in self.joints.windows(2) {
            for i in 0..=96 {
                mark(
                    pair[0].add(pair[1].sub(pair[0]).scale(i as f64 / 96.0)),
                    '*',
                );
            }
        }

        // Combine the smaller arrows into one dotted segment ending at the
        // true pen. Rendering every tiny ring would obscure the signature.
        let tail = self.joints[SHOWN];
        for i in 0..=96 {
            mark(tail.add(self.pen.sub(tail).scale(i as f64 / 96.0)), ':');
        }
        for &joint in &self.joints {
            mark(joint, 'o');
        }
        mark(self.pen, '+');
    }
}

pub(super) fn frames() -> Vec<(String, u64)> {
    const STEPS: usize = 48;
    let trace = signature();
    let construction: Vec<_> = (0..=STEPS)
        .map(|frame| Construction::at(&trace, TRACE_POINTS * frame / STEPS))
        .collect();
    // Keep a single viewport for both the geometry and the ink, so their
    // positions match on every frame, including as the guides disappear.
    let mut view = trace.view;
    for frame in &construction {
        frame.include_circles(&mut view);
    }
    let view = view.with_margin();
    let mut ink = Canvas::new(WIDTH, HEIGHT);
    let mut last = 0;
    construction
        .iter()
        .enumerate()
        .map(|(frame, guides)| {
            let end = 1 + TRACE_POINTS * frame / STEPS;
            for &p in &trace.points[last..end] {
                ink.point(p, view.low, view.high);
            }
            last = end;
            let mut layer = vec![' '; WIDTH * HEIGHT];
            let mut lines = Vec::with_capacity(HEIGHT + 3);
            if frame < STEPS {
                guides.draw(&ink, &mut layer, view);
                lines.push("One path: circles -> joints -> pen".into());
            } else {
                lines.push(String::new());
            }
            lines.extend((0..HEIGHT).map(|y| ink.row(y, &layer)));
            lines.push(format!("vagabnd  /  {} Fourier terms", trace.terms.len()));
            lines.push(if frame < STEPS {
                "o joined arrows   : remaining vectors   + pen".into()
            } else {
                "The pen traces the sum of the rotating arrows.".into()
            });
            (lines.join("\n"), if frame == STEPS { 0 } else { 70 })
        })
        .collect()
}

#[cfg(test)]
#[path = "signature_tests.rs"]
mod tests;
