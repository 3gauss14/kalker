const WIDTH: usize = 55;
const HEIGHT: usize = 15;
const CENTRE: usize = 27;
const TIP: usize = 12;

// The catalogue stays still while the connecting strokes appear and fade.
const BACKGROUND: &[(usize, usize, char)] = &[
    (3, 0, '·'),
    (23, 0, '⋆'),
    (49, 0, '·'),
    (9, 1, '·'),
    (30, 1, '·'),
    (45, 1, '✧'),
    (1, 2, '·'),
    (13, 2, '⋆'),
    (25, 2, '·'),
    (42, 2, '·'),
    (54, 2, '⋆'),
    (6, 3, '✧'),
    (47, 3, '·'),
    (11, 4, '·'),
    (32, 4, '·'),
    (51, 4, '·'),
    (2, 5, '·'),
    (22, 5, '·'),
    (28, 5, '⋆'),
    (44, 5, '·'),
    (15, 6, '·'),
    (40, 6, '✧'),
    (48, 6, '·'),
    (4, 7, '⋆'),
    (10, 7, '·'),
    (26, 7, '·'),
    (37, 7, '·'),
    (53, 7, '·'),
    (0, 8, '·'),
    (18, 8, '·'),
    (48, 8, '⋆'),
    (8, 9, '·'),
    (35, 9, '·'),
    (41, 9, '·'),
    (14, 10, '✧'),
    (45, 10, '·'),
    (54, 10, '·'),
    (3, 11, '·'),
    (20, 11, '·'),
    (35, 11, '·'),
    (49, 11, '⋆'),
    (9, 12, '⋆'),
    (44, 12, '·'),
    (1, 13, '·'),
    (16, 13, '·'),
    (38, 13, '⋆'),
    (51, 13, '·'),
    (6, 14, '·'),
];

#[derive(Clone, Copy)]
enum Light {
    Quiet,
    Connect(usize),
    Afterglow,
    Fade,
    Signed,
}

fn render(light: Light) -> String {
    let mut sky = [[' '; WIDTH]; HEIGHT];
    for &(x, y, glyph) in BACKGROUND {
        sky[y][x] = glyph;
    }

    for (y, row) in sky.iter_mut().enumerate().take(TIP).skip(1) {
        let offset = TIP - y;
        let left = CENTRE - offset;
        let right = CENTRE + offset;
        let star = matches!(y, 1 | 5 | 9);
        match light {
            Light::Connect(until) if y <= until => {
                row[left] = if star { '✦' } else { '╲' };
                row[right] = if star { '✦' } else { '╱' };
            }
            Light::Afterglow if !star && y % 2 == 0 => {
                row[left] = '·';
                row[right] = '·';
            }
            _ if star => {
                let glyph = if matches!(light, Light::Afterglow) {
                    '✧'
                } else {
                    '⋆'
                };
                row[left] = glyph;
                row[right] = glyph;
            }
            _ => {}
        }
    }

    sky[TIP][CENTRE] = match light {
        Light::Connect(TIP) => '◆',
        Light::Afterglow => '✧',
        _ => '⋆',
    };

    if matches!(light, Light::Signed) {
        for (index, ch) in "vagabnd".chars().enumerate() {
            sky[HEIGHT - 1][CENTRE - 3 + index] = ch;
        }
    }

    sky.iter()
        .map(|row| row.iter().collect::<String>().trim_end().to_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Width at most 55 characters, 15 lines, no final newline.
pub(super) fn frames() -> Vec<(String, u64)> {
    [
        (Light::Quiet, 430),
        (Light::Connect(4), 170),
        (Light::Connect(8), 170),
        (Light::Connect(TIP), 900),
        (Light::Afterglow, 300),
        (Light::Fade, 220),
        (Light::Signed, 1),
    ]
    .iter()
    .copied()
    .map(|(light, milliseconds)| (render(light), milliseconds))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starfield_draws_then_erases_a_v() {
        let frames = frames();
        let initial = &frames.first().unwrap().0;
        let final_sky = &frames.last().unwrap().0;
        let lit = frames
            .iter()
            .map(|(frame, _)| frame)
            .find(|frame| frame.matches('╲').count() >= 7 && frame.matches('╱').count() >= 7)
            .unwrap();

        let lit_rows: Vec<_> = lit.lines().collect();
        assert_eq!(lit_rows[12].chars().nth(27), Some('◆'));
        assert!(!initial.contains(['╲', '╱']));
        assert!(!final_sky.contains(['╲', '╱']));
        assert!(final_sky.ends_with("vagabnd"));
        assert!(frames.len() >= 6);
        for (frame, duration) in frames {
            assert!(duration > 0);
            assert!(!frame.ends_with('\n'));
            assert_eq!(frame.lines().count(), 15);
            assert!(frame.lines().all(|line| line.chars().count() <= 60));
        }
    }
}
