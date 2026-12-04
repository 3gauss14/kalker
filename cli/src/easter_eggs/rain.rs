const WIDTH: usize = 55;
const HEIGHT: usize = 16;
const WORD: &str = "VAGABND";
const WORD_Y: usize = 12;
const WORD_X: usize = (WIDTH - WORD.len()) / 2;
const CAR_Y: usize = 7;

type Screen = [[char; WIDTH]; HEIGHT];

fn stamp(screen: &mut Screen, x: usize, y: usize, text: &str) {
    for (offset, ch) in text.chars().enumerate() {
        if x + offset < WIDTH - 1 {
            screen[y][x + offset] = ch;
        }
    }
}

fn frame_line(screen: &mut Screen, y: usize, corners: (char, char), label: &str) {
    screen[y].fill('─');
    screen[y][0] = corners.0;
    screen[y][WIDTH - 1] = corners.1;
    let x = (WIDTH - label.chars().count()) / 2;
    stamp(screen, x, y, label);
}

fn noise(x: usize, y: usize, phase: usize) -> u32 {
    let n = (x as u32)
        .wrapping_mul(0x9e37_79b9)
        .wrapping_add((y as u32).wrapping_mul(0x85eb_ca6b))
        .wrapping_add((phase as u32).wrapping_mul(0xc2b2_ae35));
    (n ^ (n >> 15)).wrapping_mul(0x27d4_eb2d) ^ (n >> 11)
}

fn architecture(screen: &mut Screen, x: usize, y: usize, width: usize) {
    for j in 0..width {
        screen[y][x + j] = '▄';
        for dy in 1..=5 - y {
            let frame = j == 0 || j == width - 1;
            let window = j % 3 == 2 && dy % 2 == 1;
            screen[y + dy][x + j] = if frame {
                '▌'
            } else if window {
                if noise(x + j, y, dy) % 4 == 0 {
                    '▪'
                } else {
                    '▫'
                }
            } else if noise(x + j, y + dy, 0) % 4 == 0 {
                '░'
            } else {
                ' '
            };
        }
    }
}

fn pavement(screen: &mut Screen) {
    architecture(screen, 3, 3, 9);
    architecture(screen, 11, 2, 8);
    architecture(screen, 38, 2, 9);
    architecture(screen, 46, 3, 6);
    stamp(screen, 18, 3, "╭─○");
    stamp(screen, 33, 3, "○─╮");
    screen[4][18] = '│';
    screen[5][18] = '│';
    screen[4][35] = '│';
    screen[5][35] = '│';

    // Horizontal avenue intersects a side street opening toward the camera.
    for x in 1..WIDTH - 1 {
        if x < 23 || x > 31 {
            screen[6][x] = '─';
            screen[9][x] = '─';
        }
        if (x < 19 || x > 35) && x % 9 < 4 {
            screen[8][x] = '┄';
        }
    }
    stamp(screen, 21, 6, "╮");
    stamp(screen, 33, 6, "╭");
    stamp(screen, 21, 9, "╮  ▪ ▪ ▪  ╭");
    stamp(screen, 23, 8, "╷ ╷ ╷ ╷ ╷");
    for y in 10..=14 {
        let inset = 21 - 3 * (y - 10);
        screen[y][inset] = '╱';
        screen[y][WIDTH - 1 - inset] = '╲';
        screen[y][WIDTH / 2] = if y % 2 == 0 { '┆' } else { ' ' };
        for x in inset + 1..WIDTH - 1 - inset {
            if screen[y][x] == ' ' && noise(x, y, 0) % 8 == 0 {
                screen[y][x] = '·';
            }
        }
    }
}

fn rain_on_glass(screen: &mut Screen, phase: usize) {
    for drop in 0..24 {
        let seed = noise(drop, 0, 3) as usize;
        let y = 1 + ((seed / 11 + phase * (1 + drop % 2)) % (HEIGHT - 2));
        let x = 1 + ((seed % (WIDTH - 2) + (phase + drop) / 5) % (WIDTH - 2));
        for (lag, ch) in ['╵', '│', '·'].iter().enumerate() {
            if y > lag && matches!(screen[y - lag][x], ' ' | '·') {
                screen[y - lag][x] = *ch;
            }
        }
    }
}

fn illuminate(screen: &mut Screen, car_x: Option<usize>) -> bool {
    let Some(car_x) = car_x else {
        return false;
    };
    for y in 8..=14 {
        let depth = (y - CAR_Y) as isize;
        let center = car_x as isize + 4 + depth * 2;
        let radius = 3 + depth;
        for x in 1..WIDTH - 1 {
            let distance = (x as isize - center).abs();
            let underlying = screen[y][x];
            if distance < radius && matches!(underlying, ' ' | '·' | '┄' | '┆' | '╷') {
                screen[y][x] = if distance < radius / 2 && noise(x, y, 2) % 3 != 0 {
                    '▒'
                } else {
                    '░'
                };
            }
        }
    }
    stamp(screen, car_x, CAR_Y - 1, " ▗▂▖ ");
    stamp(screen, car_x, CAR_Y, "▂█▆█●");
    let glare_center = car_x as isize + 4 + (WORD_Y - CAR_Y) as isize * 2;
    (glare_center - (WIDTH / 2) as isize).abs() <= 4
}

fn shot(phase: usize, car_x: Option<usize>) -> String {
    let mut screen = [[' '; WIDTH]; HEIGHT];
    for row in &mut screen[1..HEIGHT - 1] {
        row[0] = '│';
        row[WIDTH - 1] = '│';
    }
    frame_line(&mut screen, 0, ('╭', '╮'), "  CCTV 03  /  03:17  ");
    frame_line(&mut screen, HEIGHT - 1, ('╰', '╯'), "");
    pavement(&mut screen);
    rain_on_glass(&mut screen, phase);
    let highlighted = illuminate(&mut screen, car_x);
    if highlighted {
        stamp(&mut screen, WORD_X - 1, WORD_Y, "▓VAGABND▓");
        stamp(&mut screen, WORD_X - 1, WORD_Y + 1, "░▒▒▒▒▒▒▒░");
        stamp(&mut screen, WORD_X, WORD_Y + 2, "·░··░··");
    } else if phase >= 6 {
        // The glancing beam has passed. A much weaker impression remains in
        // the puddle, without a bright background or a second visible car.
        stamp(&mut screen, WORD_X, WORD_Y, WORD);
        stamp(&mut screen, WORD_X, WORD_Y + 1, "·:··:··");
    }

    screen
        .iter()
        .map(|row| row.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Fixed camera grid, with an unlit afterimage in the final frame.
pub(super) fn frames() -> Vec<(String, u64)> {
    let positions = [
        None,
        None,
        None,
        Some(1),
        Some(5),
        Some(9),
        Some(13),
        Some(17),
        Some(21),
        Some(25),
        Some(29),
        Some(33),
        Some(37),
        Some(42),
        Some(47),
        None,
        None,
        None,
    ];
    positions
        .iter()
        .enumerate()
        .map(|(phase, &position)| (shot(phase, position), 200))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_viewport_rain_and_headlight_reveal() {
        let shots = frames();
        assert_eq!(
            shots.iter().map(|(_, duration)| duration).sum::<u64>(),
            3600
        );
        assert!(shots.iter().all(|(shot, _)| {
            shot.lines().count() == HEIGHT
                && shot.lines().all(|row| row.chars().count() == WIDTH)
                && !shot.ends_with('\n')
                && !shot.contains('\x1b')
                && shot.lines().next().unwrap().contains("03:17")
        }));
        assert!(!shots[0].0.contains("VAGABND"));
        assert_ne!(shots[0].0, shots[1].0);
        let lit = shots
            .iter()
            .find(|(shot, _)| shot.contains("▓VAGABND▓"))
            .expect("the headlights should light the name on the road");
        let last = &shots.last().unwrap().0;
        assert!(last.lines().nth(WORD_Y).unwrap().contains("VAGABND"));
        assert!(!last.contains("▓VAGABND▓"));
        assert!(lit.0.contains('●'));
        assert!(!last.contains('●'));
    }
}
