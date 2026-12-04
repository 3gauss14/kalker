const WIDTH: usize = 57;
const HEIGHT: usize = 11;
const PARCELS: usize = 18;

// The seven surviving routes, in street coordinates. Spaces are parcels,
// not part of a route: at no point is a text label drawn over the map.
const ROUTES: [[&str; 7]; 7] = [
    [
        "╷     ╷",
        "│     │",
        "│     │",
        "╲     ╱",
        " ╲   ╱ ",
        "  ╲ ╱  ",
        "   ╵   ",
    ],
    [
        "   ╷   ",
        "  ╱ ╲  ",
        " ╱   ╲ ",
        "╱     ╲",
        "├─────┤",
        "│     │",
        "╵     ╵",
    ],
    [
        "╭─────╴",
        "│      ",
        "│      ",
        "│   ╶─╮",
        "│     │",
        "│     │",
        "╰─────╯",
    ],
    [
        "   ╷   ",
        "  ╱ ╲  ",
        " ╱   ╲ ",
        "╱     ╲",
        "├─────┤",
        "│     │",
        "╵     ╵",
    ],
    [
        "┌────╮ ",
        "│     ╲",
        "│     ╱",
        "├────┤ ",
        "│     ╲",
        "│     ╱",
        "└────╯ ",
    ],
    [
        "╷     ╷",
        "│╲    │",
        "│ ╲   │",
        "│  ╲  │",
        "│   ╲ │",
        "│    ╲│",
        "╵     ╵",
    ],
    [
        "┌────╮ ",
        "│     ╲",
        "│     │",
        "│     │",
        "│     │",
        "│     ╱",
        "└────╯ ",
    ],
];

const BLACKOUT: [usize; PARCELS] = [17, 11, 16, 5, 10, 4, 15, 14, 9, 3, 8, 2, 13, 7, 1, 12, 6, 0];
const X_BOUNDS: [usize; 7] = [0, 9, 18, 28, 38, 48, WIDTH];

fn strong(c: char) -> char {
    match c {
        '╷' => '╻',
        '╵' => '╹',
        '╶' => '╺',
        '╴' => '╸',
        '│' => '┃',
        '─' => '━',
        '╭' | '┌' => '┏',
        '╮' => '┓',
        '╰' | '└' => '┗',
        '╯' => '┛',
        '├' => '┣',
        '┤' => '┫',
        c => c,
    }
}

fn skygrid(dark_count: usize) -> [[char; WIDTH]; HEIGHT] {
    let mut city = [[' '; WIDTH]; HEIGHT];
    for (y, row) in city.iter_mut().enumerate() {
        let band = (y / 4).min(2);
        for (x, cell) in row.iter_mut().enumerate() {
            let district = X_BOUNDS
                .windows(2)
                .position(|bounds| x >= bounds[0] && x < bounds[1])
                .expect("column inside viewport");
            if BLACKOUT[..dark_count].contains(&(band * 6 + district)) {
                continue;
            }

            let right_edge = x + 1 == X_BOUNDS[district + 1];
            let bottom_edge = y % 4 == 3 || y + 1 == HEIGHT;
            *cell = match (right_edge, bottom_edge) {
                (true, true) => '┼',
                (true, false) => '┆',
                (false, true) => '┄',
                (false, false) if (x + 2 * y + district) % 7 == 0 => '▪',
                (false, false) if (x + y + district) % 3 == 0 => '·',
                _ => ' ',
            };
        }
    }
    for (route_no, route) in ROUTES.iter().enumerate() {
        let left = 1 + route_no * 8;
        for (y, line) in route.iter().enumerate() {
            for (dx, path) in line.chars().enumerate() {
                if path != ' ' {
                    city[y + 2][left + dx] = if dark_count == PARCELS {
                        strong(path)
                    } else {
                        path
                    };
                }
            }
        }
    }
    city
}

fn panel(dark_count: usize) -> String {
    let visible = PARCELS - dark_count;
    let service = match dark_count {
        0 => "ALL BLOCKS ONLINE",
        PARCELS => "ROADWAY CIRCUIT ONLY",
        _ => "ROLLING BLACKOUT",
    };
    let header = "MUNICIPAL GRID";
    let header = format!("{:<52}03:17", header);
    let status = format!("BLOCKS {:02}/{:02}", visible, PARCELS);
    let footer = format!("{:<45}{}", service, status);
    let rule = "─".repeat(WIDTH);
    let mut panel = Vec::with_capacity(HEIGHT + 4);
    panel.push(format!("╭{}╮", rule));
    panel.push(format!("│{}│", header));
    panel.extend(skygrid(dark_count).iter().map(|row| {
        let content: String = row.iter().collect();
        format!("│{}│", content)
    }));
    panel.push(format!("│{}│", footer));
    panel.push(format!("╰{}╯", rule));
    panel.join(
        "
",
    )
}

pub(super) fn frames() -> Vec<(String, u64)> {
    (0..=PARCELS)
        .map(|dark_count| {
            let duration = match dark_count {
                0 => 390,
                PARCELS => 1_085,
                _ => 125,
            };
            (panel(dark_count), duration)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blackout_is_sequential_at_a_fixed_size() {
        let frames = frames();
        assert_eq!(frames.iter().map(|(_, time)| time).sum::<u64>(), 3_600);
        for (i, (frame, _)) in frames.iter().enumerate() {
            assert!(frame.contains(&format!("BLOCKS {:02}/18", PARCELS - i)));
            assert!(!frame.contains('\x1b'));
            assert!(!frame.contains("VAGABND"));
            assert_eq!(frame.lines().count(), HEIGHT + 4);
            assert!(frame.lines().all(|line| line.chars().count() == WIDTH + 2));
        }
    }

    #[test]
    fn surviving_roads_are_the_same_geometry_as_before_the_blackout() {
        let before = skygrid(0);
        let after = skygrid(PARCELS);
        for (i, route) in ROUTES.iter().enumerate() {
            for (y, row) in route.iter().enumerate() {
                for (x, path) in row.chars().enumerate() {
                    let col = 1 + i * 8 + x;
                    assert_eq!(after[y + 2][col], strong(path));
                    if path != ' ' {
                        assert_eq!(before[y + 2][col], path);
                    }
                }
            }
        }
        let count = |grid: &[[char; WIDTH]; HEIGHT]| {
            grid.iter()
                .flatten()
                .filter(|glyph| matches!(glyph, '▪' | '·' | '┼' | '┄' | '┆'))
                .count()
        };
        let mut visible = count(&before);
        for gone in 1..=PARCELS {
            let remaining = count(&skygrid(gone));
            assert!(remaining < visible);
            visible = remaining;
        }
        assert_eq!(visible, 0);
    }
}
