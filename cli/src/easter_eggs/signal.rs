const WIDTH: usize = 52;
const WAVE: usize = 46;
const STEPS: usize = 120;
const CALLSIGN: &str = "VAGABND";
const PEAKS: [usize; 7] = [28, 36, 44, 52, 60, 68, 76];
const CARRIER_LOSS: usize = 83;
const TRACE_FADE: usize = 88;
const FINAL_STILL: usize = 90;

fn pulse_strength(frame: usize) -> f64 {
    let distance = PEAKS.iter().map(|peak| peak.abs_diff(frame)).min().unwrap();
    (1.0 - distance as f64 / 4.0).max(0.0).powi(2)
}

fn decoded(frame: usize) -> usize {
    PEAKS.iter().take_while(|&&peak| peak <= frame).count()
}

fn scan(frame: usize) -> [String; 3] {
    if frame >= TRACE_FADE {
        return [String::new(), String::new(), String::new()];
    }
    if frame >= CARRIER_LOSS {
        return [String::new(), "┄".repeat(WAVE), String::new()];
    }

    const DOTS: [[u8; 2]; 4] = [[1, 8], [2, 16], [4, 32], [64, 128]];
    let mut dots = [[0_u8; WAVE]; 3];
    let pulse = pulse_strength(frame);
    for x in 0..WAVE * 2 {
        let phase = x as f64 * 0.39 - frame as f64 * 0.24;
        let noise = ((13 * x + 7 * frame) % 17) as f64 / 8.0 - 1.0;
        // A short central spike peaks on exactly the frame that decodes
        // the next letter; the low waveform wanders underneath it.
        let lobe = (1.0 - (x as f64 - WAVE as f64).abs() / 9.0).max(0.0);
        let y = (6.0 + phase.sin() + 0.3 * noise - 5.2 * pulse * lobe)
            .round()
            .clamp(0.0, 11.0) as usize;
        dots[y / 4][x / 2] |= DOTS[y % 4][x % 2];
        if pulse > 0.5 && lobe > 0.35 {
            let neighbor = (y + 1).min(11);
            dots[neighbor / 4][x / 2] |= DOTS[neighbor % 4][x % 2];
        }
    }

    dots.map(|row| {
        row.iter()
            .map(|&mask| {
                if mask == 0 {
                    ' '
                } else {
                    char::from_u32(0x2800 + u32::from(mask)).unwrap()
                }
            })
            .collect()
    })
}

fn callsign(count: usize) -> String {
    CALLSIGN
        .chars()
        .enumerate()
        .map(|(i, c)| if i < count { c } else { '·' })
        .collect()
}

fn panel(frame: usize) -> String {
    let [a, b, c] = scan(frame);
    let count = decoded(frame);
    let clock = if count == 0 { "--:--" } else { "03:17" };
    let chrome = frame < FINAL_STILL;
    let title = if chrome { "PASSIVE RECEIVER" } else { "" };
    let label = if chrome { "CALLSIGN" } else { "" };
    let status = if !chrome {
        ""
    } else if frame >= CARRIER_LOSS {
        "CARRIER LOST"
    } else if count == CALLSIGN.len() {
        "SIGNAL LOCKED"
    } else if count > 0 {
        "CARRIER FOUND"
    } else {
        "SCANNING"
    };
    let lines = [
        format!("{:<37}{}", title, clock),
        String::new(),
        format!("   {}", a),
        format!("   {}", b),
        format!("   {}", c),
        String::new(),
        format!("   {:<11}{}", label, callsign(count)),
        format!("   {}", status),
    ];
    let rule = if chrome { "─" } else { " " }.repeat(WIDTH + 2);
    let (ul, ur, ll, lr, edge) = if chrome {
        ('╭', '╮', '╰', '╯', '│')
    } else {
        (' ', ' ', ' ', ' ', ' ')
    };
    let mut panel = Vec::with_capacity(lines.len() + 2);
    panel.push(format!("{ul}{rule}{ur}"));
    panel.extend(
        lines
            .iter()
            .map(|line| format!("{edge} {:<WIDTH$} {edge}", line)),
    );
    panel.push(format!("{ll}{rule}{lr}"));
    panel.join("\n")
}

pub(super) fn frames() -> Vec<(String, u64)> {
    (0..=STEPS)
        .map(|frame| (panel(frame), if frame < STEPS { 30 } else { 0 }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_locks_and_each_letter_appears_at_an_actual_pulse_peak() {
        let frames = frames();
        assert!(frames[0].0.contains("SCANNING"));
        assert!(frames[PEAKS[0] - 1].0.contains("--:--"));
        assert!(frames[PEAKS[0]].0.contains("03:17"));
        for (i, &peak) in PEAKS.iter().enumerate() {
            assert_eq!(decoded(peak - 1), i);
            assert_eq!(decoded(peak), i + 1);
            assert_eq!(pulse_strength(peak), 1.0);
            assert!(pulse_strength(peak - 1) < 1.0 && pulse_strength(peak + 1) < 1.0);
            assert!(frames[peak]
                .0
                .contains(&format!("CALLSIGN   {}", callsign(i + 1))));
            assert_ne!(scan(peak)[0], scan(peak - 1)[0]);
        }
        assert!(frames[PEAKS[6]].0.contains("SIGNAL LOCKED"));
        assert!(frames[CARRIER_LOSS].0.contains("CARRIER LOST"));
    }

    #[test]
    fn final_still_keeps_only_the_time_and_callsign_without_moving_them() {
        let frames = frames();
        assert_eq!(frames.iter().map(|(_, ms)| ms).sum::<u64>(), 3_600);
        let final_frame = &frames[STEPS].0;
        assert_eq!(frames[FINAL_STILL].0, *final_frame);
        let content: Vec<_> = final_frame
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        assert_eq!(content, ["03:17", "VAGABND"]);
        for word in content {
            let column = |panel: &str| {
                let (row, line) = panel
                    .lines()
                    .enumerate()
                    .find(|(_, line)| line.contains(word))
                    .unwrap();
                (row, line.split_once(word).unwrap().0.chars().count())
            };
            assert_eq!(column(final_frame), column(&frames[CARRIER_LOSS].0));
        }
        for (frame, _) in frames {
            assert_eq!(frame.lines().count(), 10);
            assert!(frame.lines().all(|line| line.chars().count() == WIDTH + 4));
            assert!(!frame.contains('\x1b'));
        }
    }
}
