use super::*;
use std::fmt::Write as _;

const COLORS: [&str; 6] = [
    "#55ddee", "#f7b267", "#b8a1ff", "#91e5a0", "#ff8db3", "#eee684",
];
type Curve = Vec<Option<Point>>;

pub(super) fn run(
    input: &str,
    ctx: &mut parser::Context,
    precision: u32,
    viewport: (usize, usize),
) -> Option<Result<String, String>> {
    let (name, body) = input.split_once('(')?;
    let name = name.trim();
    if !matches!(
        name,
        "plotmulti"
            | "plotsvg"
            | "plotmarks"
            | "plottangent"
            | "plotpolar"
            | "plotparam"
            | "plotlog"
            | "plotbounds"
            | "plotcolor"
            | "plotimplicit"
            | "plotheat"
            | "plotcontour"
            | "plotdomain"
    ) {
        return None;
    }
    Some((|| {
        let deadline = Instant::now() + LIMIT;
        let values = split(
            body.strip_suffix(')')
                .ok_or("Expected a complete plotting call.")?,
        )?;
        if matches!(
            name,
            "plotimplicit" | "plotheat" | "plotcontour" | "plotdomain"
        ) {
            return plane(name, &values, ctx, precision, deadline);
        }
        let count = match name {
            "plotparam" | "plottangent" => 5,
            "plotbounds" => 6,
            _ => 4,
        };
        if values.len() != count {
            return Err(format!("{} expects {} arguments.", name, count));
        }
        let (expr, var, low, high) = if name == "plotparam" {
            (values[0], values[2], values[3], values[4])
        } else {
            (values[0], values[1], values[2], values[3])
        };
        let formulas = if let Some(list) = expr.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
        {
            split(list)?
        } else {
            vec![expr]
        };
        if formulas.len() > 6 || (name == "plotparam" && formulas.len() != 1) {
            return Err("Plot supports up to six curves.".into());
        }
        let mut curves = Vec::new();
        let mut domain = None;
        for expression in formulas {
            let (mut f, lo, hi) =
                parser::prepare_plot(ctx, expression, var, low, high, precision).map_err(err)?;
            domain = Some((lo, hi));
            if name == "plotlog" && lo <= 0.0 {
                return Err("Logarithmic bounds must be positive.".into());
            }
            let second = if name == "plotparam" {
                Some(
                    parser::prepare_plot(ctx, values[1], var, low, high, precision)
                        .map_err(err)?
                        .0,
                )
            } else {
                None
            };
            let mut second = second;
            let mut points = Vec::new();
            for index in 0..=240 {
                let fraction = index as f64 / 240.0;
                let t = if name == "plotlog" {
                    interpolate(lo.ln(), hi.ln(), fraction).exp()
                } else {
                    interpolate(lo, hi, fraction)
                };
                let v = real(f.sample(t, left(deadline)?))?;
                let p = match (name, v) {
                    ("plotpolar", Some(r)) => Some((r * t.cos(), r * t.sin())),
                    ("plotparam", Some(x)) => {
                        real(second.as_mut().unwrap().sample(t, left(deadline)?))?.map(|y| (x, y))
                    }
                    ("plotlog", Some(y)) if y > 0.0 => Some((t.log10(), y.log10())),
                    ("plotlog", _) => None,
                    (_, Some(y)) => Some((t, y)),
                    _ => None,
                };
                points.push(p.filter(|(x, y)| x.is_finite() && y.is_finite()));
            }
            if name == "plottangent" {
                let (t, _) = bounds(ctx, values[4], high, precision)?;
                if !(lo < t && t < hi) {
                    return Err("Tangent point must be inside the plotted interval.".into());
                }
                let h = ((hi - lo) * 1e-5).min((t - lo).min(hi - t) * 0.25);
                if h <= 0.0 || t + h == t {
                    return Err("Cannot resolve a tangent at this scale.".into());
                }
                let values = [t - h, t, t + h]
                    .iter()
                    .map(|&x| {
                        real(f.sample(x, left(deadline)?))?
                            .ok_or("Tangent is undefined.".to_owned())
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let slope = (values[2] - values[0]) / (2.0 * h);
                if !slope.is_finite() {
                    return Err("Tangent is not finite.".into());
                }
                curves.push(
                    (0..=240)
                        .map(|k| {
                            let x = interpolate(lo, hi, k as f64 / 240.0);
                            let y = slope.mul_add(x - t, values[1]);
                            y.is_finite().then_some((x, y))
                        })
                        .collect(),
                );
            }
            curves.push(points);
        }
        if curves.iter().flatten().all(Option::is_none) {
            return Err("No plottable values.".into());
        }
        let (lo, hi) = domain.unwrap();
        let x = match name {
            "plotparam" | "plotpolar" => {
                Range::from_points(curves.iter().flatten().flatten().map(|p| p.0))
            }
            "plotlog" => Range::from_bounds(lo.log10(), hi.log10()),
            _ => Range::from_bounds(lo, hi),
        };
        let y = if name == "plotbounds" {
            let (a, b) = bounds(ctx, values[4], values[5], precision)?;
            Range::from_bounds(a, b)
        } else {
            Range::from_points(curves.iter().flatten().flatten().map(|p| p.1))
        };
        if name == "plotsvg" {
            return Ok(svg_curves(&curves, x, y));
        }
        let (w, h) = (viewport.0.min(72), viewport.1.min(22));
        if w < 20 || h < 8 {
            return Err("Plot needs at least 20 columns and 8 rows.".into());
        }
        let mut canvas = Canvas::new(w, h - 3);
        canvas.axes(x, y);
        for curve in &curves {
            canvas.draw(curve, x, y);
        }
        let notes = if name == "plotmarks" {
            let mut labels = String::new();
            for curve in &curves {
                for pole in possible_poles(curve) {
                    if let Some(a) = x.fraction(pole) {
                        let column = canvas.dot_x(a);
                        for row in (1..4 * (h - 3)).step_by(4) {
                            canvas.put(column, row);
                        }
                        let _ = write!(
                            labels,
                            "\n{} x≈{:.4}",
                            tr(
                                "Possible vertical asymptote:",
                                "Возможная вертикальная асимптота:"
                            ),
                            pole
                        );
                    }
                }
            }
            labels
                + &marks(&curves, |point| {
                    if let (Some(a), Some(b)) = (x.fraction(point.0), y.fraction(point.1)) {
                        let (u, v) = (canvas.dot_x(a), canvas.dot_y(b));
                        for col in u.saturating_sub(1)..=(u + 1).min(2 * w - 1) {
                            canvas.put(col, v);
                        }
                        for row in v.saturating_sub(1)..=(v + 1).min(4 * (h - 3) - 1) {
                            canvas.put(u, row);
                        }
                    }
                })
        } else {
            String::new()
        };
        let image = if name == "plotcolor"
            && atty::is(atty::Stream::Stdout)
            && std::env::var_os("NO_COLOR").is_none()
            && palette().2
        {
            colored(&curves, canvas, x, y)
        } else {
            canvas.braille()
        };
        Ok(format!(
            "{}\nx: {:.2e} .. {:.2e}\ny: {:.2e} .. {:.2e}{}",
            image, x.low, x.high, y.low, y.high, notes
        ))
    })())
}

fn err(e: kalk::errors::KalkError) -> String {
    e.localized(active())
}
fn left(deadline: Instant) -> Result<u32, String> {
    let ms = deadline
        .saturating_duration_since(Instant::now())
        .as_millis() as u32;
    if ms == 0 {
        Err("Plot timed out.".into())
    } else {
        Ok(ms)
    }
}
fn real(v: Result<Point, kalk::errors::KalkError>) -> Result<Option<f64>, String> {
    match v {
        Ok((r, i)) if i == 0.0 => Ok(Some(r)),
        Err(e @ (kalk::errors::KalkError::TimedOut | kalk::errors::KalkError::Interrupted)) => {
            Err(err(e))
        }
        _ => Ok(None),
    }
}
fn bounds(ctx: &mut parser::Context, a: &str, b: &str, p: u32) -> Result<Point, String> {
    parser::prepare_plot(ctx, "0", "plotboundvariable", a, b, p)
        .map(|(_, a, b)| (a, b))
        .map_err(err)
}
fn split(text: &str) -> Result<Vec<&str>, String> {
    if text.len() > 1024 || text.chars().any(|c| c.is_control() || c == ';') {
        return Err("Plot arguments are too long or invalid.".into());
    }
    let mut close = Vec::new();
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        match c {
            '(' => close.push(')'),
            '[' => close.push(']'),
            '{' => close.push('}'),
            '⟦' => close.push('⟧'),
            '⌈' => close.push('⌉'),
            '⌊' => close.push('⌋'),
            '|' if close.last() == Some(&'|') => {
                close.pop();
            }
            '|' => close.push('|'),
            ')' | ']' | '}' | '⟧' | '⌉' | '⌋' if close.pop() != Some(c) => {
                return Err("Mismatched plot delimiters.".into())
            }
            ',' if close.is_empty() => {
                out.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
        if close.len() > 32 || out.len() > 8 {
            return Err("Plot argument limit exceeded.".into());
        }
    }
    out.push(text[start..].trim());
    if !close.is_empty() || out.iter().any(|a| a.is_empty()) {
        Err("Incomplete plot arguments.".into())
    } else {
        Ok(out)
    }
}

fn svg_start() -> String {
    String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="400" viewBox="0 0 640 400"><rect width="640" height="400" fill="#141820"/>"##,
    )
}
fn svg_curves(curves: &[Curve], x: Range, y: Range) -> String {
    let mut out = svg_start();
    for (i, curve) in curves.iter().enumerate() {
        let _ = write!(
            out,
            r#"<path fill="none" stroke="{}" stroke-width="2" d=""#,
            palette().0[i % COLORS.len()]
        );
        let mut prior = None::<Point>;
        for p in curve {
            let scaled = p.and_then(|(a, b)| Some((x.fraction(a)?, y.fraction(b)?)));
            if let Some((a, b)) = scaled {
                let command =
                    if prior.is_some_and(|(c, d)| (a - c).abs() <= 0.28 && (b - d).abs() <= 0.28) {
                        "L"
                    } else {
                        "M"
                    };
                let _ = write!(
                    out,
                    "{} {:.2} {:.2} ",
                    command,
                    8.0 + 624.0 * a,
                    392.0 - 384.0 * b
                );
            }
            prior = scaled;
        }
        out.push_str("\"/>");
    }
    out.push_str("</svg>");
    out
}
// A display heuristic, not a proof: both sides of a candidate gap
// must grow toward it and reverse sign. A bounded step is not a pole.
fn possible_poles(curve: &Curve) -> Vec<f64> {
    let mut magnitude: Vec<f64> = curve.iter().flatten().map(|p| p.1.abs()).collect();
    if magnitude.len() < 12 {
        return Vec::new();
    }
    magnitude.sort_unstable_by(f64::total_cmp);
    let scale = magnitude[magnitude.len() / 2].max(f64::MIN_POSITIVE);
    let mut result = Vec::new();
    for index in 2..curve.len() - 3 {
        let (left, right) = match (curve[index], curve[index + 1]) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) => {
                if let Some(b) = curve[index + 2] {
                    (a, b)
                } else {
                    continue;
                }
            }
            _ => continue,
        };
        let (Some(a), Some(b)) = (curve[index - 2], curve[index + 3]) else {
            continue;
        };
        if left.1.is_sign_negative() != right.1.is_sign_negative()
            && left.1.is_sign_negative() == a.1.is_sign_negative()
            && right.1.is_sign_negative() == b.1.is_sign_negative()
            && left.1.abs() / scale > 5.0
            && right.1.abs() / scale > 5.0
            && left.1.abs() / a.1.abs() > 1.5
            && right.1.abs() / b.1.abs() > 1.5
        {
            result.push(interpolate(left.0, right.0, 0.5));
            if result.len() == 4 {
                break;
            }
        }
    }
    result
}

fn palette() -> ([&'static str; 6], [u8; 6], bool) {
    match std::env::var("KALKER_PLOT_PALETTE").ok().as_deref() {
        Some("mono") => (["#eef0f3"; 6], [0; 6], false),
        Some("warm") => (
            [
                "#ffc777", "#ff8c70", "#f34d95", "#a891ff", "#e8e090", "#ffadca",
            ],
            [33, 31, 35, 34, 32, 36],
            true,
        ),
        Some("contrast") => (
            [
                "#ffea00", "#08f7fe", "#ff00ba", "#ffffff", "#04ff00", "#ff7700",
            ],
            [93, 96, 95, 97, 92, 91],
            true,
        ),
        _ => (COLORS, [36, 33, 35, 32, 31, 34], true),
    }
}
fn marks(curves: &[Curve], mut mark: impl FnMut(Point)) -> String {
    let mut out = String::new();
    for (index, curve) in curves.iter().enumerate() {
        let poles = possible_poles(curve);
        let mut zeros = Vec::new();
        let mut extrema = Vec::new();
        let scale = curve.iter().flatten().map(|p| p.1.abs()).fold(0., f64::max);
        for w in curve.windows(3) {
            if let [Some(a), Some(b), Some(c)] = w {
                if zeros.len() < 5
                    && b.1.abs() < scale * 0.2
                    && c.1.abs() < scale * 0.2
                    && (b.1 == 0.0 || b.1.signum() != c.1.signum())
                    && !poles.iter().any(|&p| b.0 <= p && p <= c.0)
                {
                    let t = if b.1 == 0.0 {
                        0.0
                    } else {
                        (b.1 / (b.1 - c.1)).clamp(0.0, 1.0)
                    };
                    let x = interpolate(b.0, c.0, t);
                    mark((x, 0.0));
                    zeros.push(format!("{:.4}", x));
                }
                if extrema.len() < 5 && ((b.1 > a.1 && b.1 > c.1) || (b.1 < a.1 && b.1 < c.1)) {
                    mark(*b);
                    extrema.push(format!("{:.4}", b.0));
                }
            }
        }
        let _ = write!(
            out,
            "\n{}: roots≈[{}]; extrema≈[{}]",
            index + 1,
            zeros.join(", "),
            extrema.join(", ")
        );
    }
    for i in 0..curves.len() {
        for j in i + 1..curves.len() {
            let mut hits = Vec::new();
            let poles: Vec<_> = possible_poles(&curves[i])
                .into_iter()
                .chain(possible_poles(&curves[j]))
                .collect();
            for (u, v) in curves[i].windows(2).zip(curves[j].windows(2)) {
                if let ([Some(a), Some(b)], [Some(c), Some(d)]) = (u, v) {
                    let (l, r) = (a.1 - c.1, b.1 - d.1);
                    if hits.len() < 5
                        && l.is_finite()
                        && r.is_finite()
                        && !poles.iter().any(|&p| a.0 <= p && p <= b.0)
                        && (l == 0.0 && r != 0.0
                            || l != 0.0 && r != 0.0 && l.signum() != r.signum())
                    {
                        let f = l / (l - r);
                        let x = interpolate(a.0, b.0, f);
                        mark((x, a.1 * (1.0 - f) + b.1 * f));
                        hits.push(format!("{:.4}", x));
                    }
                }
            }
            let _ = write!(
                out,
                "\n{}×{}: intersections≈[{}]",
                i + 1,
                j + 1,
                hits.join(", ")
            );
        }
    }
    out
}
fn colored(curves: &[Curve], base: Canvas, x: Range, y: Range) -> String {
    let mut layers = Vec::new();
    for line in curves {
        let mut layer = Canvas::new(base.columns, base.rows);
        layer.draw(line, x, y);
        layers.push(layer);
    }
    let mut out = String::new();
    for row in 0..base.rows {
        for col in 0..base.columns {
            let i = row * base.columns + col;
            let mask = base.cells[i];
            if mask == 0 {
                out.push(' ');
                continue;
            }
            if let Some(n) = layers.iter().position(|layer| layer.cells[i] != 0) {
                let _ = write!(out, "\x1b[{}m", palette().1[n % 6]);
            }
            out.push(char::from_u32(0x2800 + u32::from(mask)).unwrap());
            out.push_str("\x1b[0m");
        }
        if row + 1 < base.rows {
            out.push('\n');
        }
    }
    out
}

fn plane(
    name: &str,
    args: &[&str],
    ctx: &mut parser::Context,
    p: u32,
    deadline: Instant,
) -> Result<String, String> {
    let (a, x, y, xlo, xhi, ylo, yhi) = match args {
        [a, x, y, xlo, xhi, ylo, yhi] => (*a, *x, *y, *xlo, *xhi, *ylo, *yhi),
        _ => return Err("Use (expression, x, y, xmin, xmax, ymin, ymax).".into()),
    };
    let (xl, xh) = bounds(ctx, xlo, xhi, p)?;
    let (yl, yh) = bounds(ctx, ylo, yhi, p)?;
    let mut sampler = parser::prepare_plane(ctx, a, x, y, p).map_err(err)?;
    const W: usize = 48;
    const H: usize = 30;
    let mut grid = vec![None; (W + 1) * (H + 1)];
    for j in 0..=H {
        for i in 0..=W {
            let u = interpolate(xl, xh, i as f64 / W as f64);
            let v = interpolate(yl, yh, 1.0 - j as f64 / H as f64);
            grid[j * (W + 1) + i] = match sampler.sample2(u, v, left(deadline)?) {
                Ok((r, i)) if name == "plotdomain" || i == 0.0 => Some((r, i)),
                Err(
                    e @ (kalk::errors::KalkError::TimedOut | kalk::errors::KalkError::Interrupted),
                ) => return Err(err(e)),
                _ => None,
            };
        }
    }
    let mut out = svg_start();
    if grid.iter().all(Option::is_none) {
        return Err("No plottable values.".into());
    }
    let lo = grid
        .iter()
        .flatten()
        .map(|p| p.0)
        .fold(f64::INFINITY, f64::min);
    let hi = grid
        .iter()
        .flatten()
        .map(|p| p.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let range = Range::from_bounds(lo, hi);
    for j in 0..H {
        for i in 0..W {
            let px = 640.0 * i as f64 / W as f64;
            let py = 400.0 * j as f64 / H as f64;
            let dx = 640.0 / W as f64;
            let dy = 400.0 / H as f64;
            let idx = j * (W + 1) + i;
            if name == "plotdomain" || name == "plotheat" {
                if let Some((r, v)) = grid[idx] {
                    let (hue, lum) = if name == "plotdomain" {
                        (
                            (v.atan2(r).to_degrees() + 360.0) % 360.0,
                            if r == 0.0 && v == 0.0 {
                                0.0
                            } else {
                                45.0 + 25.0 * r.hypot(v).min(f64::MAX).ln_1p().sin()
                            },
                        )
                    } else {
                        (240.0 * (1.0 - range.fraction(r).unwrap_or(0.5)), 55.0)
                    };
                    let _ = write!(
                        out,
                        r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="hsl({:.1},75%,{:.1}%)"/>"#,
                        px,
                        py,
                        dx + 0.03,
                        dy + 0.03,
                        hue,
                        lum
                    );
                }
            } else if let [Some(a), Some(b), Some(c), Some(d)] = [
                grid[idx],
                grid[idx + 1],
                grid[idx + W + 2],
                grid[idx + W + 1],
            ] {
                let levels = if name == "plotimplicit" {
                    vec![0.0]
                } else {
                    (1..=8)
                        .map(|k| interpolate(lo, hi, k as f64 / 9.0))
                        .collect()
                };
                for level in levels {
                    let corners = [
                        (px, py, a.0),
                        (px + dx, py, b.0),
                        (px + dx, py + dy, c.0),
                        (px, py + dy, d.0),
                    ];
                    let mut hits = Vec::new();
                    for k in 0..4 {
                        let (u, v, z) = corners[k];
                        let (x, y, w) = corners[(k + 1) % 4];
                        if (z < level) != (w < level) {
                            let f = Range::from_bounds(z.min(w), z.max(w))
                                .fraction(level)
                                .unwrap_or(0.5);
                            let f = if z < w { f } else { 1.0 - f };
                            hits.push((u + (x - u) * f, v + (y - v) * f));
                        }
                    }
                    // Do not guess across a four-edge saddle; split if the
                    // bilinear center decides which corners share a region.
                    if hits.len() == 4
                        && (0.25 * a.0 + 0.25 * b.0 + 0.25 * c.0 + 0.25 * d.0 < level)
                            == (a.0 < level)
                    {
                        hits.rotate_left(1);
                    }
                    for pair in hits.chunks_exact(2) {
                        let _ = write!(
                            out,
                            r##"<path d="M {:.2} {:.2} L {:.2} {:.2}" stroke="#55ddee" fill="none"/>"##,
                            pair[0].0, pair[0].1, pair[1].0, pair[1].1
                        );
                    }
                }
            }
        }
    }
    out.push_str("</svg>");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extended_commands_render() {
        let mut ctx = parser::Context::new();
        for input in [
            "plotmulti([sin(x),cos(x)],x,-3,3)",
            "plotmarks([x,x^2],x,-2,2)",
            "plottangent(x^2,x,-2,2,1)",
            "plotpolar(1,t,0,2*pi)",
            "plotparam(cos(t),sin(t),t,0,2*pi)",
            "plotlog(x^2,x,0.01,100)",
            "plotbounds(x,x,-1,1,-2,2)",
        ] {
            assert!(
                run(input, &mut ctx, 80, (48, 15)).unwrap().is_ok(),
                "{}",
                input
            );
        }
        for input in [
            "plotsvg([sin(x),cos(x)],x,-3,3)",
            "plotimplicit(x^2+y^2-1,x,y,-2,2,-2,2)",
            "plotdomain((x+i*y)^2,x,y,-2,2,-2,2)",
            "plotheat(x*y,x,y,-2,2,-2,2)",
            "plotcontour(x*y,x,y,-2,2,-2,2)",
        ] {
            let image = run(input, &mut ctx, 80, (48, 15))
                .unwrap()
                .unwrap_or_else(|e| panic!("{}: {}", input, e));
            assert!(
                image.starts_with("<svg") && image.ends_with("</svg>") && image.len() > 200,
                "{}",
                input
            );
        }
    }
    #[test]
    fn pole_detector_distinguishes_reciprocal_from_bounded_step() {
        let reciprocal = (-60..=60)
            .map(|k| (k != 0).then(|| (k as f64 / 60.0, 60.0 / k as f64)))
            .collect();
        let step = (-60..=60)
            .map(|k| Some((k as f64 / 60.0, if k < 0 { -1.0 } else { 1.0 })))
            .collect();
        let poles = possible_poles(&reciprocal);
        assert!(poles.iter().any(|x| x.abs() < 1e-12));
        assert!(possible_poles(&step).is_empty());
    }
    #[test]
    fn svg_leaves_gaps_and_escapes_input_by_not_embedding_it() {
        let svg = svg_curves(
            &[vec![Some((0., 0.)), None, Some((1., 1.))]],
            Range::from_bounds(0., 1.),
            Range::from_bounds(0., 1.),
        );
        assert_eq!(svg.matches("M ").count(), 2);
        assert!(!svg.contains(" L "));
    }
}
