const WIDTH: usize = 48;
const HEIGHT: usize = 13;
const KIOSK: (usize, usize) = (3, 44);
const PAPER: (usize, usize) = (8, 39);

const INK: &[&str] = &[
    "TRANSIT / RECEIPT",
    "····························",
    "FARE: 0.00",
    "DESTINATION: UNSPECIFIED",
    "PASSENGER: VAGABND",
    "ARRIVAL:",
];

fn write(row: &mut [char; WIDTH], column: usize, text: &str) {
    for (offset, ch) in text.chars().enumerate() {
        row[column + offset] = ch;
    }
}

fn edge(row: &mut [char; WIDTH], (left, right): (usize, usize), ends: (char, char), stroke: char) {
    row[left] = ends.0;
    for cell in &mut row[left + 1..right] {
        *cell = stroke;
    }
    row[right] = ends.1;
}

fn render(printed: usize, exposed: usize, trying: bool) -> String {
    let (left, right) = PAPER;
    let mut scene = [[' '; WIDTH]; HEIGHT];
    edge(&mut scene[0], KIOSK, ('┌', '┐'), '─');
    edge(&mut scene[1], KIOSK, ('│', '│'), ' ');
    write(&mut scene[1], KIOSK.0 + 2, "TRANSIT KIOSK");
    write(&mut scene[1], KIOSK.1 - 7, "03:17");

    edge(&mut scene[2], KIOSK, ('│', '│'), ' ');
    edge(&mut scene[2], PAPER, ('╓', '╖'), '═');
    edge(&mut scene[3], KIOSK, ('└', '┘'), '─');
    edge(
        &mut scene[3],
        PAPER,
        if exposed == 0 {
            ('╙', '╜')
        } else {
            ('│', '│')
        },
        ' ',
    );

    if exposed != 0 {
        for (index, row) in scene.iter_mut().skip(4).take(exposed).enumerate() {
            edge(row, PAPER, ('│', '│'), ' ');
            if let Some(line) = INK.get(index).filter(|_| index < printed) {
                write(row, left + 2, line);
                if trying && *line == "ARRIVAL:" {
                    // Inkless print head hesitates within the still-empty field.
                    write(row, left + 2 + line.len() + 1, "░░░░░");
                }
            }
        }
        edge(&mut scene[4 + exposed], (left, right), ('└', '┘'), '┄');
    }

    scene
        .iter()
        .map(|row| row.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// 13 rows of 48 columns, with no trailing newline.
pub(super) fn frames() -> Vec<(String, u64)> {
    let sequence = [
        (0, 0, false, 620),
        (0, 1, false, 230),
        (2, 2, false, 220),
        (3, 3, false, 350),
        (4, 4, false, 350),
        (5, 5, false, 740),
        (6, 6, false, 250),
        (6, 6, true, 210),
        (6, 6, false, 470),
        (6, 6, true, 160),
        (6, 6, false, 1),
    ];
    sequence
        .iter()
        .map(|&(printed, exposed, trying, delay)| (render(printed, exposed, trying), delay))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipt_prints_in_order_and_leaves_arrival_blank() {
        let frames = frames();
        let initial = &frames.first().unwrap().0;
        assert!(initial.contains("03:17"));
        assert!(!initial.contains("FARE"));
        let find = |text| {
            frames
                .iter()
                .position(|(frame, _)| frame.contains(text))
                .unwrap()
        };
        assert!(find("FARE: 0.00") < find("DESTINATION: UNSPECIFIED"));
        assert!(find("DESTINATION: UNSPECIFIED") < find("PASSENGER: VAGABND"));
        assert!(find("PASSENGER: VAGABND") < find("ARRIVAL:"));
        assert!(frames.iter().any(|(frame, _)| frame.contains('░')));
        let final_frame = &frames.last().unwrap().0;
        assert!(!final_frame.contains('░'));
        assert!(final_frame
            .lines()
            .any(|line| { line.split('│').nth(1).map(str::trim) == Some("ARRIVAL:") }));
        assert_eq!(frames.iter().map(|(_, time)| time).sum::<u64>(), 3601);

        for (frame, time) in frames {
            assert!(time > 0);
            assert!(!frame.ends_with('\n'));
            assert_eq!(frame.lines().count(), 13);
            assert!(frame.lines().all(|line| line.chars().count() == 48));
        }
    }
}
