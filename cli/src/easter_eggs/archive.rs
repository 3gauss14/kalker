const WIDTH: usize = 48;
const ROWS: &[&str] = &[
    "CITY ARCHIVE / NIGHT INDEX",
    "",
    "RECORD:    N07-0419",
    "DISTRICT:  LOWER VIADUCT",
    "ALIAS: VAGABND",
    "ENTRY:     03:17 / SHIFT 09",
    "STATUS:    IN TRANSIT",
    "SOURCE:    MUNICIPAL GRID",
    "",
];

// Bottom to top. The alias's row is deliberately not in the wipe sequence.
const ERASE_ORDER: &[usize] = &[7, 6, 5, 3, 2, 0];

fn render(erased: &[usize], fading: Option<usize>) -> String {
    let edge = "─".repeat(WIDTH);
    let mut card = format!("┌{}┐", edge);
    for (index, &row) in ROWS.iter().enumerate() {
        let faded;
        let text: &str = if erased.contains(&index) {
            ""
        } else if fading == Some(index) {
            faded = "░".repeat(row.chars().count());
            &faded
        } else {
            row
        };
        card.push_str("\n│  ");
        card.push_str(text);
        card.push_str(&" ".repeat(WIDTH - 2 - text.chars().count()));
        card.push('│');
    }
    card.push_str("\n└");
    card.push_str(&edge);
    card.push('┘');
    card
}

/// Each frame has 11 rows of 50 columns, with no trailing newline.
pub(super) fn frames() -> Vec<(String, u64)> {
    let mut frames = vec![(render(&[], None), 750)];
    for (step, &row) in ERASE_ORDER.iter().enumerate() {
        frames.push((render(&ERASE_ORDER[..step], Some(row)), 125));
        let delay = if step + 1 == ERASE_ORDER.len() {
            1
        } else {
            420
        };
        frames.push((render(&ERASE_ORDER[..=step], None), delay));
    }
    frames
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_erases_everything_except_alias() {
        let frames = frames();
        let initial = &frames.first().unwrap().0;
        let final_card = &frames.last().unwrap().0;
        assert!(initial.contains("CITY ARCHIVE"));
        assert!(initial.contains("N07-0419"));
        assert!(frames.iter().any(|(frame, _)| frame.contains('░')));
        assert_eq!(frames.iter().map(|(_, ms)| ms).sum::<u64>(), 3601);

        let height = initial.lines().count();
        let width = initial.lines().next().unwrap().chars().count();
        assert!(height <= 16 && width <= 60);
        let mut previous_fields = usize::MAX;
        for (frame, duration) in &frames {
            assert!(*duration > 0);
            assert!(!frame.ends_with('\n'));
            assert_eq!(frame.matches("ALIAS: VAGABND").count(), 1);
            let rows: Vec<_> = frame.lines().collect();
            assert_eq!(rows.len(), height);
            assert!(rows.iter().all(|row| row.chars().count() == width));
            let fields = readable_rows(frame).len();
            assert!(previous_fields >= fields);
            previous_fields = fields;
        }
        assert_eq!(readable_rows(final_card), vec!["ALIAS: VAGABND"]);
        assert!(!final_card.contains('░'));
    }

    fn readable_rows(card: &str) -> Vec<&str> {
        card.lines()
            .filter_map(|row| {
                let body = row.strip_prefix('│')?.strip_suffix('│')?.trim();
                (!body.is_empty() && !body.contains('░')).then_some(body)
            })
            .collect()
    }
}
