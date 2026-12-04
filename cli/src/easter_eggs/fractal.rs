const WIDTH: usize = 53;
const FIELD_HEIGHT: usize = 14;
const MAX_STEPS: u8 = 36;
const SIN_60: f64 = 0.866_025_403_784_438_6;
const ROOTS: [(f64, f64); 3] = [(1.0, 0.0), (-0.5, SIN_60), (-0.5, -SIN_60)];

// Negative space inside a light outline suggests the shadow of a coat and hat.
const COAT: [&str; 14] = [
    ".......###.......",
    "......#####......",
    "...###########...",
    ".......####......",
    ".......###.......",
    ".....#######.....",
    "....##########...",
    "...############..",
    "...############..",
    "...############..",
    "..#############..",
    "..##############.",
    "....#####.####...",
    "....####...###...",
];

/// Newton iteration for z³−1. Use (2z + 1/z²)/3 to avoid expanding z³.
fn basin(mut re: f64, mut im: f64) -> Option<(usize, u8)> {
    for step in 0..MAX_STEPS {
        for (root, &(x, y)) in ROOTS.iter().enumerate() {
            if (re - x).powi(2) + (im - y).powi(2) < 1e-12 {
                return Some((root, step));
            }
        }
        let squared_radius = re * re + im * im;
        if squared_radius < 1e-16 {
            return None;
        }
        let inverse_squared = squared_radius * squared_radius;
        let next_re = (2.0 * re + (re * re - im * im) / inverse_squared) / 3.0;
        im = (2.0 * im - 2.0 * re * im / inverse_squared) / 3.0;
        re = next_re;
    }
    None
}

fn texture(x: usize, y: usize) -> char {
    let re = (x as f64 / (WIDTH - 3) as f64 - 0.5) * 5.2 + 0.14;
    let im = (0.5 - y as f64 / (FIELD_HEIGHT - 1) as f64) * 2.9;
    match basin(re, im) {
        Some((0, 0..=4)) => '·',
        Some((0, 5..=7)) => '░',
        Some((0, 8..=12)) => '▒',
        Some((1, 0..=3)) => '░',
        Some((1, 4..=6)) => '▒',
        Some((1, 7..=10)) => '▓',
        Some((2, 0..=4)) => '·',
        Some((2, 5..=6)) => ':',
        Some((2, 7..=10)) => '░',
        Some((2, 11..=14)) => '▒',
        Some(_) => '▓',
        None => '·',
    }
}

fn inside_coat(x: isize, y: isize) -> bool {
    x >= 0
        && y >= 0
        && COAT
            .get(y as usize)
            .and_then(|row| row.as_bytes().get(x as usize))
            == Some(&b'#')
}

fn coat_pixel(x: usize, y: usize, level: usize) -> Option<char> {
    let x = x as isize - ((WIDTH - 2 - COAT[0].len()) / 2) as isize;
    let y = y as isize;
    if !inside_coat(x, y) || (x as usize * 29 + y as usize * 17) % 7 >= level {
        return None;
    }
    let outline = !inside_coat(x - 1, y)
        || !inside_coat(x + 1, y)
        || !inside_coat(x, y - 1)
        || !inside_coat(x, y + 1);
    let seam = (x, y) == (8, 8) || (x, y) == (8, 10);
    Some(if outline {
        '█'
    } else if seam {
        '·'
    } else {
        ' '
    })
}

fn bar(left: char, right: char, label: &str) -> String {
    let available = WIDTH - 2;
    let spare = available - label.chars().count();
    format!(
        "{}{}{}{}{}",
        left,
        "─".repeat(spare / 2),
        label,
        "─".repeat(spare - spare / 2),
        right
    )
}

fn render(level: usize) -> String {
    let mut rows = vec![bar('╭', '╮', "  NEWTON BASINS  /  z³ − 1  ")];
    for y in 0..FIELD_HEIGHT {
        let mut row = String::new();
        row.push('│');
        for x in 0..WIDTH - 2 {
            row.push(coat_pixel(x, y, level).unwrap_or_else(|| texture(x, y)));
        }
        row.push('│');
        rows.push(row);
    }
    rows.push(bar('╰', '╯', if level == 7 { "  vagabnd  " } else { "" }));
    rows.join("\n")
}

/// Each frame occupies exactly the same character grid, with no trailing newline.
pub(super) fn frames() -> Vec<(String, u64)> {
    [240, 65, 65, 75, 85, 100, 120, 450]
        .iter()
        .enumerate()
        .map(|(level, &duration)| (render(level), duration))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newton_basins_are_classified_by_root() {
        assert_eq!(basin(1.7, 0.1).unwrap().0, 0);
        assert_eq!(basin(-0.9, 1.1).unwrap().0, 1);
        assert_eq!(basin(-0.9, -1.1).unwrap().0, 2);
        assert!(basin(0.0, 0.0).is_none());
    }

    #[test]
    fn frames_keep_their_dimensions_as_the_shadow_appears() {
        let rendered = frames();
        assert!(rendered.len() >= 5);
        let first = &rendered.first().unwrap().0;
        let last = &rendered.last().unwrap().0;
        assert!(!first.contains("vagabnd"));
        assert!(last.contains("vagabnd"));
        assert!(!last.ends_with('\n'));
        assert!(last.contains('█'));
        assert!(!first.contains('█'));

        let width = first.lines().next().unwrap().chars().count();
        let height = first.lines().count();
        assert!(width <= 60);
        for (frame, duration) in rendered {
            assert!(duration > 0);
            assert!(!frame.contains('\x1b'));
            assert_eq!(frame.lines().count(), height);
            assert!(frame.lines().all(|line| line.chars().count() == width));
        }
    }
}
