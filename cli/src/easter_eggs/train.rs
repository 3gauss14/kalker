const LAST_FRAME: i32 = 15;
const TOP: &str = "╔════════════════════════════════════════════════════╗";
const HEAD_RULE: &str = "╟────────┬──────────────────────────────┬────────────╢";
const TABLE_RULE: &str = "╟────────┼──────────────────────────────┼────────────╢";
const FOOT_RULE: &str = "╟────────┴──────────────────────────────┴────────────╢";
const BOTTOM: &str = "╚════════════════════════════════════════════════════╝";

pub(super) fn frames() -> Vec<(String, u64)> {
    (0..=LAST_FRAME)
        .map(|step| {
            let duration = match step {
                0 => 350,
                LAST_FRAME => 1_290,
                _ => 140,
            };
            (board(step), duration)
        })
        .collect()
}

fn board(step: i32) -> String {
    let next = flip_field("CENTRAL", "VAGABND", step - 1, 2);
    let north = flip_field("NORTH QUAY", "", step - 3, 3);
    let airport = flip_field("AIRPORT", "", step - 6, 3);
    let status = flip_field("", "SERVICE ENDS HERE", step - 8, 4);
    let north_fields = if north.trim().is_empty() {
        ("--:--", "--")
    } else {
        ("02:31", "01")
    };
    let airport_fields = if airport.trim().is_empty() {
        ("--:--", "--")
    } else {
        ("02:52", "02")
    };

    [
        TOP.to_owned(),
        format!("║ {:<44} {:>5} ║", "DEPARTURES", "02:17"),
        HEAD_RULE.to_owned(),
        row("TIME", "DESTINATION", "PLATFORM"),
        TABLE_RULE.to_owned(),
        row("02:18", &next, "03"),
        row(north_fields.0, &north, north_fields.1),
        row(airport_fields.0, &airport, airport_fields.1),
        FOOT_RULE.to_owned(),
        format!("║{:^52}║", status),
        BOTTOM.to_owned(),
    ]
    .join("\n")
}

fn row(time: &str, destination: &str, platform: &str) -> String {
    format!("║ {:<6} │ {:<28} │ {:<10} ║", time, destination, platform)
}

fn flip_field(before: &str, after: &str, time: i32, columns_per_tick: usize) -> String {
    // All stored labels are ASCII; the temporary shutters are full terminal cells.
    // Offset adjacent segments slightly so the letters settle in a visible wave.
    (0..before.len().max(after.len()))
        .map(|column| {
            let old = before.as_bytes().get(column).copied().unwrap_or(b' ');
            let new = after.as_bytes().get(column).copied().unwrap_or(b' ');
            if old == new {
                return old as char;
            }
            match time - (column / columns_per_tick) as i32 {
                i32::MIN..=-1 => old as char,
                0 => '▀',
                1 => '▒',
                2 => '▄',
                _ => new as char,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_is_stationary_and_final_text_is_complete() {
        let frames = frames();
        assert_eq!(frames.iter().map(|(_, time)| time).sum::<u64>(), 3_600);
        let first = &frames.first().unwrap().0;
        let last = &frames.last().unwrap().0;
        assert!(first.contains("CENTRAL"));
        assert!(!first.contains("VAGABND"));
        assert!(last.contains("VAGABND"));
        assert!(last.contains("SERVICE ENDS HERE"));
        assert!(!last.contains("CENTRAL"));
        assert!(!last.contains(['▀', '▒', '▄']));

        for (frame, duration) in &frames {
            assert!(*duration > 0);
            assert!(!frame.ends_with('\n'));
            assert!(!frame.contains('\x1b'));
            assert_eq!(frame.lines().count(), 11);
            assert!(frame.lines().all(|line| line.chars().count() == 54));
            for line in [0, 1, 2, 3, 4, 8, 10] {
                assert_eq!(frame.lines().nth(line), first.lines().nth(line));
            }
        }
        assert!(frames
            .iter()
            .skip(1)
            .any(|(frame, _)| frame.contains(['▀', '▒', '▄'])));
    }
}
