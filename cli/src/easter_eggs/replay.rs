const VIEW: usize = 60;
const INTERIOR: usize = 27;
const TIMESTAMP: &str = "03:17:09";
const INSCRIPTION_ROW: usize = 5;

const STREET: [&str; 11] = [
    "   .     )        .",
    "          .     ╱──────────",
    "  ┌──┐          │",
    "┌─┤··│    ╭─o   │",
    "│·│· │    │     │",
    "│·│  │    │     │  ",
    "┴─┴──┴────┴─────└──────────",
    "       ╱    ·   ╲",
    "     ╱      ·     ╲",
    "   ╱                 ╲",
    " ╱          ·           ╲",
];

pub(super) fn frames() -> Vec<(String, u64)> {
    let before = recording(false);
    let after = recording(true);
    let align = |panel: &[String]| {
        panel
            .iter()
            .map(|line| format!("{:^VIEW$}", line))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let a = align(&before);
    let b = align(&after);
    let comparison = before
        .iter()
        .zip(&after)
        .map(|(left, right)| format!("{left}  {right}"))
        .collect::<Vec<_>>()
        .join("\n");

    let mut frames = (0..7)
        .map(|step| (if step % 2 == 0 { a.clone() } else { b.clone() }, 340))
        .collect::<Vec<_>>();
    frames.push((comparison, 1_220));
    frames
}

fn recording(marked: bool) -> Vec<String> {
    let edge = "─".repeat(INTERIOR);
    let mut panel = vec![
        format!("┌{edge}┐"),
        format!("│{:^INTERIOR$}│", TIMESTAMP),
        format!("├{edge}┤"),
    ];
    for (row, &street) in STREET.iter().enumerate() {
        let scene = if marked && row == INSCRIPTION_ROW {
            format!("{street}VAGABND")
        } else {
            street.to_owned()
        };
        panel.push(format!("│{scene:<INTERIOR$}│"));
    }
    panel.push(format!("└{edge}┘"));
    panel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_wall_inscription_differs_between_recordings() {
        let before = recording(false);
        let after = recording(true);
        assert!(after[3 + INSCRIPTION_ROW].contains("VAGABND"));
        for (a, b) in before.iter().zip(&after) {
            assert_eq!(a, &b.replace("VAGABND", "       "));
        }
    }

    #[test]
    fn replay_keeps_a_fixed_viewport_then_freezes_both_recordings() {
        let frames = frames();
        assert_eq!(frames.iter().map(|(_, time)| time).sum::<u64>(), 3_600);
        let (comparison, _) = frames.last().unwrap();
        assert_eq!(comparison.matches(TIMESTAMP).count(), 2);
        assert_eq!(comparison.matches("VAGABND").count(), 1);
        for (index, (frame, time)) in frames.iter().enumerate() {
            assert!(*time > 0);
            assert!(!frame.ends_with('\n'));
            assert!(!frame.contains('\x1b'));
            assert_eq!(frame.lines().count(), 15);
            assert!(frame.lines().all(|line| line.chars().count() == VIEW));
            if index < 7 {
                assert_eq!(frame.matches(TIMESTAMP).count(), 1);
                assert_eq!(frame.contains("VAGABND"), index % 2 == 1);
                assert_eq!(frame, &frames[index % 2].0);
            }
        }
        let before = recording(false);
        let after = recording(true);
        for ((left, right), row) in before.iter().zip(&after).zip(comparison.lines()) {
            assert_eq!(row, format!("{left}  {right}"));
        }
    }
}
