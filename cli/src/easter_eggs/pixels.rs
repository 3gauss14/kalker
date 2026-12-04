const WIDTH: usize = 50;
const SCREEN: usize = 44;

// 5x7 pixel shapes. The failed OFF state renders them from individual
// display cells rather than printing the alias as a text label.
const LETTERS: [[u8; 7]; 7] = [
    [17, 17, 17, 17, 10, 10, 4],  // V
    [14, 17, 17, 31, 17, 17, 17], // A
    [14, 17, 16, 23, 17, 17, 14], // G
    [14, 17, 17, 31, 17, 17, 17], // A
    [30, 17, 17, 30, 17, 17, 30], // B
    [17, 25, 21, 21, 19, 17, 17], // N
    [30, 17, 17, 17, 17, 17, 30], // D
];

#[derive(Clone, Copy)]
enum State {
    Idle,
    Red,
    Green,
    Blue,
    Off,
}

fn stuck(row: usize) -> String {
    let pixel =
        |x: usize, y: usize| y < 7 && x % 6 < 5 && LETTERS[x / 6][y] & (1 << (4 - x % 6)) != 0;
    (0..41)
        .map(|x| match (pixel(x, row * 2), pixel(x, row * 2 + 1)) {
            (true, true) => '█',
            (true, false) => '▀',
            (false, true) => '▄',
            (false, false) => ' ',
        })
        .collect()
}

fn panel(state: State) -> String {
    let label = match state {
        State::Idle => "DISPLAY / SELF TEST",
        State::Red => "DISPLAY / TEST RED",
        State::Green => "DISPLAY / TEST GREEN",
        State::Blue => "DISPLAY / TEST BLUE",
        State::Off => "DISPLAY / OFF",
    };
    let rule = "─".repeat(WIDTH + 2);
    let mut lines = vec![
        format!("╭{}╮", rule),
        format!("│ {:<WIDTH$} │", format!("{:<44}03:17", label)),
        format!("│ {:<WIDTH$} │", ""),
    ];
    for row in 0..4 {
        let raster = match state {
            State::Idle => "·".repeat(SCREEN),
            State::Red | State::Green | State::Blue => "█".repeat(SCREEN),
            State::Off => format!(" {}", stuck(row)),
        };
        lines.push(format!("│   {:<width$} │", raster, width = WIDTH - 2));
    }
    lines.push(format!("│ {:<WIDTH$} │", ""));
    let footer = if matches!(state, State::Off) {
        "7 characters stuck on"
    } else {
        ""
    };
    lines.push(format!("│ {:<WIDTH$} │", footer));
    lines.push(format!("╰{}╯", rule));
    lines.join("\n")
}

pub(super) fn frames() -> Vec<(String, u64)> {
    [
        (State::Idle, 480),
        (State::Red, 610),
        (State::Green, 610),
        (State::Blue, 610),
        (State::Off, 1_290),
    ]
    .iter()
    .map(|&(state, ms)| (panel(state), ms))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_rgb_in_order_then_keeps_only_the_seven_pixel_shapes() {
        let frames = frames();
        assert_eq!(frames.iter().map(|(_, ms)| ms).sum::<u64>(), 3_600);
        for (frame, phase) in frames
            .iter()
            .zip(["SELF TEST", "RED", "GREEN", "BLUE", "OFF"])
        {
            assert!(frame.0.contains(phase) && frame.0.contains("03:17"));
            assert!(frame.0.lines().all(|l| l.chars().count() == WIDTH + 4));
            assert_eq!(frame.0.lines().count(), 10);
        }
        let off = &frames.last().unwrap().0;
        assert!(off.contains("7 characters stuck on"));
        assert!(!off.contains(&"█".repeat(SCREEN)));
        assert_eq!(LETTERS.len(), 7);
        assert!(stuck(0).chars().any(|c| matches!(c, '█' | '▀' | '▄')));
    }
}
