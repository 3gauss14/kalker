#[path = "plot_extended.rs"]
mod extended;
use crate::language::{active, tr};
#[cfg(test)]
mod tests {
    use super::*;
    use kalk::parser;

    #[test]
    fn plots_sine_in_braille_and_preserves_full_session() {
        let mut context = parser::Context::new();
        parser::eval(&mut context, "x=3\nf(u)=sin(u)+x\n42", 80).unwrap();
        let (mut sampler, ..) =
            parser::prepare_plot(&mut context, "f(x)-3+ans-42", "x", "-π", "π", 80).unwrap();
        assert!((sampler.sample(1.0, 60).unwrap().0 - 1.0f64.sin()).abs() < 1e-14);
        assert!(matches!(
            sampler.sample(1.0, 0),
            Err(kalk::errors::KalkError::TimedOut)
        ));
        let image = render("plot(f(x)-3+ans-42, x, -π, π)", &mut context, 80, (40, 13))
            .unwrap()
            .unwrap();
        assert_eq!(image.lines().count(), 13);
        assert!(image.lines().all(|line| line.chars().count() <= 40));
        assert!(
            image
                .chars()
                .filter(|c| ('\u{2801}'..='\u{28ff}').contains(c))
                .count()
                > 25
        );
        assert_eq!(
            parser::eval(&mut context, "x+ans", 80)
                .unwrap()
                .unwrap()
                .to_f64(),
            45.0
        );
    }

    #[test]
    fn complex_curves_and_errors_do_not_create_bindings() {
        let mut context = parser::Context::new();
        let mut plot = |input| render(input, &mut context, 80, (40, 13));
        assert!(plot("plotc(exp(i*t), t, 0, 2*pi)").unwrap().is_ok());
        assert!(plot("plot(i*t,t,1,2)").unwrap().is_err());
        assert!(plot("plot([1,2],t,0,1)").unwrap().is_err());
        assert!(plot("plot(sin(t),t,1,1)").unwrap().is_err());
        assert!(plot("plot(x, x, 0, 1); a=7").unwrap().is_err());
        assert!(plot("plot(x, x, 0, 1).").unwrap().is_err());
        assert!(plot("plotter(0)").is_none());
        for identifier in ["x", "t", "a"] {
            assert!(!context.has_variable(identifier));
        }
    }

    #[test]
    fn does_not_bridge_a_missing_sample_or_a_large_jump() {
        let mut canvas = Canvas::new(8, 8);
        let x = Range::from_bounds(-1.0, 1.0);
        let y = Range::from_bounds(-1.0, 1.0);
        let points = [
            Some((-1.0, 0.9)),
            Some((-0.5, 0.9)),
            None,
            Some((0.25, 0.8)),
            Some((0.45, -0.8)),
            Some((1.0, -0.9)),
        ];
        canvas.draw(&points, x, y);
        assert!((4..8).all(|row| (3..5).all(|col| !canvas.has(col, row))));
        assert!((6..24).all(|row| (9..12).all(|col| !canvas.has(col, row))));
    }

    #[test]
    fn constants_and_extreme_ranges_do_not_break_scaling() {
        let mut context = parser::Context::new();
        let constant = render("plot(5,x,0,1)", &mut context, 80, (31, 12))
            .unwrap()
            .unwrap();
        assert!(constant.lines().take(10).any(|line| {
            line.chars()
                .filter(|c| ('\u{2801}'..='\u{28ff}').contains(c))
                .count()
                > 20
        }));
        assert!(
            render("plot(x,x,-(10^308),10^308)", &mut context, 80, (31, 12))
                .unwrap()
                .is_ok()
        );
    }
}

use kalk::parser;
use std::time::{Duration, Instant};

const DEFAULT_VIEWPORT: (usize, usize) = (56, 16);
const LIMIT: Duration = Duration::from_millis(750);
type Point = (f64, f64);

/// Handles only standalone plot commands. The returned picture has no
/// ANSI escapes or final newline, so callers may use ordinary println!.
pub fn run(
    input: &str,
    parser: &mut parser::Context,
    precision: u32,
) -> Option<Result<String, String>> {
    render(
        input,
        parser,
        precision,
        dimensions().unwrap_or(DEFAULT_VIEWPORT),
    )
}

fn render(
    input: &str,
    parser: &mut parser::Context,
    precision: u32,
    viewport: (usize, usize),
) -> Option<Result<String, String>> {
    let input = input.trim();
    if let Some(result) = extended::run(input, parser, precision, viewport) {
        return Some(result);
    }
    let (parametric, rest) = ["plotc", "plot"].iter().find_map(|command| {
        let rest = input.strip_prefix(command)?.trim_start();
        rest.strip_prefix('(')
            .map(|rest| (*command == "plotc", rest))
    })?;
    Some((|| {
        let deadline = Instant::now() + LIMIT;
        let [expression, variable, lo, hi] = arguments(rest)?;
        let columns = viewport.0.min(72);
        let rows = viewport.1.min(22);
        if columns < 20 || rows < 8 {
            return Err(tr(
                "Plot needs a terminal at least 20 columns by 8 rows.",
                "Для графика нужно окно не меньше 20 столбцов и 8 строк.",
            )
            .into());
        }
        let (mut sampler, lo, hi) =
            parser::prepare_plot(parser, expression, variable, lo, hi, precision)
                .map_err(|error| error.localized(active()))?;
        let n = 4 * columns + 1;
        let mut points = Vec::with_capacity(n);
        let mut first_error = None;
        for i in 0..n {
            let time_left = deadline
                .saturating_duration_since(Instant::now())
                .as_millis();
            if time_left == 0 {
                return Err(tr(
                    "Plot timed out; try a simpler expression.",
                    "Превышено время построения графика. Попробуй упростить выражение.",
                )
                .into());
            }
            let t = i as f64 / (n - 1) as f64;
            let parameter = interpolate(lo, hi, t);
            let sample = match sampler.sample(parameter, time_left as u32) {
                Ok(pair) if parametric => Some(pair),
                Ok((real, imaginary)) if imaginary == 0.0 => Some((parameter, real)),
                Ok(_) => {
                    first_error.get_or_insert_with(|| {
                        tr("Expected real values; use plotc for a complex trajectory.","Ожидаются действительные значения. Для комплексной траектории используй plotc.").into()
                    });
                    None
                }
                Err(error) => {
                    match error {
                        kalk::errors::KalkError::TimedOut => {
                            return Err(tr(
                                "Plot timed out; try a simpler expression.",
                                "Превышено время построения графика. Попробуй упростить выражение.",
                            )
                            .into());
                        }
                        kalk::errors::KalkError::Interrupted => {
                            return Err(error.localized(active()))
                        }
                        _ => {}
                    }
                    first_error.get_or_insert_with(|| error.localized(active()));
                    None
                }
            };
            points.push(sample);
        }
        if points.iter().all(Option::is_none) {
            return Err(first_error.unwrap_or_else(|| {
                tr(
                    "No plottable values in this interval.",
                    "На этом отрезке нет значений для построения графика.",
                )
                .into()
            }));
        }
        let x = if parametric {
            Range::from_points(points.iter().flatten().map(|point| point.0))
        } else {
            Range::from_bounds(lo, hi)
        };
        let y = Range::from_points(points.iter().flatten().map(|point| point.1));
        let mut canvas = Canvas::new(columns, rows - 2);
        canvas.axes(x, y);
        canvas.draw(&points, x, y);
        let mut image = canvas.braille();
        let labels = if parametric { ["Re", "Im"] } else { ["x", "y"] };
        for (label, axis) in [(labels[0], x), (labels[1], y)] {
            let line = format!("{}: {:.3e} .. {:.3e}", label, axis.low, axis.high);
            let line = if line.len() <= columns {
                line
            } else {
                format!("{}:{:.0e}..{:.0e}", label, axis.low, axis.high)
            };
            image.push('\n');
            image.push_str(&line);
        }
        Ok(image)
    })())
}

fn interpolate(lo: f64, hi: f64, t: f64) -> f64 {
    if t == 0.0 {
        return lo;
    }
    if t == 1.0 {
        return hi;
    }
    let span = hi - lo;
    if span.is_finite() {
        span.mul_add(t, lo).clamp(lo, hi)
    } else {
        // Finite endpoints of opposite signs may have an infinite span.
        (lo * (1.0 - t) + hi * t).clamp(lo, hi)
    }
}

fn arguments(input: &str) -> Result<[&str; 4], String> {
    let usage = tr(
        "Use plot(expression, variable, min, max) or plotc(expression, variable, min, max).",
        "Формат: plot(expression, variable, min, max) или plotc(expression, variable, min, max).",
    );
    if input.len() > 1024 || input.chars().any(|c| c.is_control() && c != '\t') {
        return Err(tr(
            "Plot expects one command no longer than 1024 bytes.",
            "Команда построения графика должна быть не длиннее 1024 байт.",
        )
        .into());
    }
    let input = input.strip_suffix(')').ok_or(usage)?;
    let mut args = [""; 4];
    let mut closing = Vec::new();
    let mut start = 0;
    let mut count = 0;
    for (pos, ch) in input.char_indices() {
        let close = match ch {
            '(' => Some(')'),
            '[' => Some(']'),
            '⟦' => Some('⟧'),
            '{' => Some('}'),
            '⌈' => Some('⌉'),
            '⌊' => Some('⌋'),
            '|' if closing.last() == Some(&'|') => {
                closing.pop();
                None
            }
            '|' => Some('|'),
            ')' | ']' | '⟧' | '}' | '⌉' | '⌋' => {
                if closing.pop() != Some(ch) {
                    return Err(usage.into());
                }
                None
            }
            ',' if closing.is_empty() => {
                if count == 3 {
                    return Err(usage.into());
                }
                args[count] = input[start..pos].trim();
                count += 1;
                start = pos + 1;
                None
            }
            ';' => return Err(usage.into()),
            _ => None,
        };
        if let Some(close) = close {
            closing.push(close);
            if closing.len() > 32 {
                return Err(tr(
                    "Plot expression is nested too deeply.",
                    "Слишком глубокая вложенность в выражении для графика.",
                )
                .into());
            }
        }
    }
    args[3] = input[start..].trim();
    if count != 3 || !closing.is_empty() || args.iter().any(|arg| arg.is_empty()) {
        Err(usage.into())
    } else {
        Ok(args)
    }
}

#[derive(Clone, Copy)]
struct Range {
    low: f64,
    high: f64,
}

impl Range {
    fn from_bounds(low: f64, high: f64) -> Self {
        Self { low, high }
    }

    fn from_points(points: impl Iterator<Item = f64>) -> Self {
        let mut values: Vec<_> = points.collect();
        values.sort_unstable_by(f64::total_cmp);
        // Ignore the outer 2.5% at each end only when they are well outside
        // the central span; regular paths and smooth extrema stay visible.
        let last = values.len() - 1;
        let edge = values.len() / 40;
        let mut low = values[0];
        let mut high = values[last];
        let near_low = values[edge];
        let near_high = values[last - edge];
        let scale = low.abs().max(high.abs()).max(f64::MIN_POSITIVE);
        let central_span = near_high / scale - near_low / scale;
        if central_span > 0.0 {
            if near_low / scale - low / scale > central_span {
                low = near_low;
            }
            if high / scale - near_high / scale > central_span {
                high = near_high;
            }
        }
        Self::from_bounds(low, high)
    }

    fn fraction(self, p: f64) -> Option<f64> {
        if p < self.low || p > self.high {
            return None;
        }
        if self.low == self.high {
            return Some(0.5);
        }
        let width = self.high - self.low;
        if width.is_finite() {
            return Some((p - self.low) / width);
        }
        let scale = self.low.abs().max(self.high.abs());
        Some((p / scale - self.low / scale) / (self.high / scale - self.low / scale))
    }
}

struct Canvas {
    columns: usize,
    rows: usize,
    cells: Vec<u8>,
}

impl Canvas {
    const DOTS: [[u8; 2]; 4] = [[1, 8], [2, 16], [4, 32], [64, 128]];

    fn new(columns: usize, rows: usize) -> Self {
        Self {
            columns,
            rows,
            cells: vec![0; columns * rows],
        }
    }

    fn cell(&self, x: usize, y: usize) -> usize {
        y / 4 * self.columns + x / 2
    }

    fn put(&mut self, x: usize, y: usize) {
        let cell = self.cell(x, y);
        self.cells[cell] |= Self::DOTS[y % 4][x % 2];
    }

    #[cfg(test)]
    fn has(&self, x: usize, y: usize) -> bool {
        self.cells[self.cell(x, y)] & Self::DOTS[y % 4][x % 2] != 0
    }

    fn dot_x(&self, fraction: f64) -> usize {
        (fraction * (2 * self.columns - 1) as f64).round() as usize
    }

    fn dot_y(&self, fraction: f64) -> usize {
        ((1.0 - fraction) * (4 * self.rows - 1) as f64).round() as usize
    }

    fn axes(&mut self, x: Range, y: Range) {
        if let Some(zero) = x.fraction(0.0) {
            for row in (0..4 * self.rows).step_by(4) {
                self.put(self.dot_x(zero), row);
            }
        }
        if let Some(zero) = y.fraction(0.0) {
            for col in (0..2 * self.columns).step_by(4) {
                self.put(col, self.dot_y(zero));
            }
        }
    }

    fn draw(&mut self, samples: &[Option<Point>], x: Range, y: Range) {
        let mut previous: Option<Point> = None;
        for sample in samples {
            let point = sample.and_then(|(a, b)| Some((x.fraction(a)?, y.fraction(b)?)));
            if let Some((a, b)) = point {
                let current = (self.dot_x(a), self.dot_y(b));
                self.put(current.0, current.1);
                if let Some((before_a, before_b)) = previous {
                    // A long leap in one sample can be a pole or jump. Draw
                    // each endpoint but do not paint an artificial bridge.
                    if (a - before_a).abs() <= 0.28 && (b - before_b).abs() <= 0.28 {
                        self.line((self.dot_x(before_a), self.dot_y(before_b)), current);
                    }
                }
            }
            previous = point;
        }
    }

    fn line(&mut self, start: (usize, usize), end: (usize, usize)) {
        let (mut x, mut y) = (start.0 as i32, start.1 as i32);
        let (a, b) = (end.0 as i32, end.1 as i32);
        let (dx, dy) = ((a - x).abs(), -(b - y).abs());
        let (sx, sy) = ((a - x).signum(), (b - y).signum());
        let mut error = dx + dy;
        loop {
            self.put(x as usize, y as usize);
            if (x, y) == (a, b) {
                return;
            }
            let twice = 2 * error;
            if twice >= dy {
                error += dy;
                x += sx;
            }
            if twice <= dx {
                error += dx;
                y += sy;
            }
        }
    }

    fn braille(&self) -> String {
        self.cells
            .chunks_exact(self.columns)
            .map(|row| {
                row.iter()
                    .map(|&mask| {
                        if mask == 0 {
                            ' '
                        } else {
                            char::from_u32(0x2800 + u32::from(mask)).unwrap()
                        }
                    })
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(unix)]
fn dimensions() -> Option<(usize, usize)> {
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    // TIOCGWINSZ writes the correctly sized structure on success.
    let result = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) };
    (result == 0 && size.ws_col > 0 && size.ws_row > 0)
        .then_some((usize::from(size.ws_col), usize::from(size.ws_row)))
}

#[cfg(windows)]
fn dimensions() -> Option<(usize, usize)> {
    use winapi::um::{
        processenv::GetStdHandle,
        winbase::STD_OUTPUT_HANDLE,
        wincon::{GetConsoleScreenBufferInfo, CONSOLE_SCREEN_BUFFER_INFO},
    };
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    // Both Windows calls are synchronous; info remains alive for the write.
    let ok = unsafe { GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &mut info) };
    let width = i32::from(info.srWindow.Right) - i32::from(info.srWindow.Left) + 1;
    let height = i32::from(info.srWindow.Bottom) - i32::from(info.srWindow.Top) + 1;
    (ok != 0 && width > 0 && height > 0).then_some((width as usize, height as usize))
}

#[cfg(not(any(unix, windows)))]
fn dimensions() -> Option<(usize, usize)> {
    None
}
