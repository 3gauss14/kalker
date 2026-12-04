const WIDTH: usize = 52;
const WAVE: usize = 46;
const STEPS: usize = 120;
const CALLSIGN: &str = "VAGABND";
pub(super) const READOUT_DIVIDER: &str = "  │  ";
const PEAKS: [usize; 7] = [28, 35, 42, 49, 56, 63, 70];
const CARRIER_LOSS: usize = 88;
const FINAL_STILL: usize = 92;

pub(super) struct Frame {
    pub text: String,
    pub millis: u64,
    pub quiet: bool,
}

fn pulse_strength(frame: usize) -> f64 {
    let distance = PEAKS.iter().map(|peak| peak.abs_diff(frame)).min().unwrap();
    (1.0 - distance as f64 / 4.0).max(0.0).powi(2)
}

fn decoded(frame: usize) -> usize {
    PEAKS.iter().take_while(|&&peak| peak <= frame).count()
}

fn scan(frame: usize) -> [String; 3] {
    if frame >= CARRIER_LOSS {
        let mut line = ['┄'; WAVE];
        for i in 0..decoded(frame) {
            line[(i + 1) * WAVE / (PEAKS.len() + 1)] = '┼';
        }
        return [String::new(), line.iter().collect(), String::new()];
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

fn hex_bytes(visible: usize, pending: &str) -> String {
    CALLSIGN
        .bytes()
        .enumerate()
        .map(|(i, byte)| {
            if i < visible {
                format!("{byte:02X}")
            } else {
                pending.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn panel(frame: usize) -> String {
    let [a, b, c] = scan(frame);
    let count = decoded(frame);
    let clock = if count == 0 { "--:--" } else { "03:17" };
    let labels = frame < FINAL_STILL;
    let title = match frame {
        _ if !labels => "",
        _ if frame >= CARRIER_LOSS => "CH.09 / CLOSED",
        _ if count == 0 => "CH.09 / LOCKED",
        _ => "CH.09 / INTERCEPT",
    };
    let status = if !labels {
        ""
    } else if frame >= CARRIER_LOSS {
        "CHANNEL CLOSED"
    } else if count == CALLSIGN.len() {
        "PAYLOAD CAPTURED"
    } else if count > 0 {
        "READ WINDOW"
    } else {
        "WAITING FOR PULSE"
    };
    let (visible, pending) = if frame < CARRIER_LOSS {
        (count, "··")
    } else {
        (count.saturating_sub((frame - CARRIER_LOSS + 1) * 2), "  ")
    };
    let divider = if labels { READOUT_DIVIDER } else { "     " };
    let readout = format!(
        "   {}{}{}",
        hex_bytes(visible, pending),
        divider,
        callsign(count)
    );
    let lines = [
        format!("{:<37}{}", title, clock),
        String::new(),
        format!("   {}", a),
        format!("   {}", b),
        format!("   {}", c),
        String::new(),
        readout,
        format!("   {}", status),
    ];
    let rule = "─".repeat(WIDTH + 2);
    let mut panel = Vec::with_capacity(lines.len() + 2);
    panel.push(format!("╭{rule}╮"));
    panel.extend(lines.iter().map(|line| format!("│ {:<WIDTH$} │", line)));
    panel.push(format!("╰{rule}╯"));
    panel.join("\n")
}

pub(super) fn frames() -> Vec<Frame> {
    (0..=STEPS)
        .map(|frame| Frame {
            text: panel(frame),
            millis: if frame < STEPS { 30 } else { 0 },
            quiet: frame >= FINAL_STILL,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_locks_and_each_letter_appears_at_an_actual_pulse_peak() {
        let frames = frames();
        assert!(frames[0].text.contains("CH.09 / LOCKED"));
        assert!(frames[PEAKS[6]].text.contains("56 41 47 41 42 4E 44"));
        assert!(frames[PEAKS[0] - 1].text.contains("--:--"));
        assert!(frames[PEAKS[0]].text.contains("03:17"));
        for (i, &peak) in PEAKS.iter().enumerate() {
            assert_eq!(decoded(peak - 1), i);
            assert_eq!(decoded(peak), i + 1);
            assert_eq!(pulse_strength(peak), 1.0);
            assert!(pulse_strength(peak - 1) < 1.0 && pulse_strength(peak + 1) < 1.0);
            assert!(frames[peak].text.contains(&format!(
                "{}{}{}",
                hex_bytes(i + 1, "··"),
                READOUT_DIVIDER,
                callsign(i + 1)
            )));
            assert_ne!(scan(peak)[0], scan(peak - 1)[0]);
        }
        assert!(frames[PEAKS[6]].text.contains("PAYLOAD CAPTURED"));
        assert!(frames[CARRIER_LOSS].text.contains("CHANNEL CLOSED"));
    }

    #[test]
    fn completed_callsign_gets_a_pause_before_the_carrier_drops() {
        let frames = frames();
        assert_eq!(frames.iter().map(|f| f.millis).sum::<u64>(), 3_600);
        let pause = &frames[PEAKS[6]..CARRIER_LOSS];
        assert_eq!(pause.iter().map(|f| f.millis).sum::<u64>(), 540);
        assert!(pause.iter().all(|f| f.text.contains("PAYLOAD CAPTURED")));
        assert!(pause.iter().all(|f| !f.text.contains('┼')));
    }

    #[test]
    fn bytes_fade_right_to_left_without_removing_decoded_letters() {
        let frames = frames();
        let byte_count = |frame: usize| {
            let frame = &frames[frame].text;
            let row = frame
                .lines()
                .find(|line| line.contains(READOUT_DIVIDER))
                .unwrap();
            let (left, right) = row.split_once(READOUT_DIVIDER).unwrap();
            assert!(right.starts_with(CALLSIGN));
            left.split_whitespace()
                .filter(|word| word.len() == 2 && word.bytes().all(|b| b.is_ascii_hexdigit()))
                .count()
        };
        assert_eq!(byte_count(CARRIER_LOSS - 1), 7);
        for (frame, remaining) in (CARRIER_LOSS..FINAL_STILL).zip([5, 3, 1, 0]) {
            assert_eq!(byte_count(frame), remaining);
        }
    }

    #[test]
    fn final_still_keeps_the_frame_and_exactly_seven_quiet_marks() {
        let frames = frames();
        let final_frame = &frames[STEPS].text;
        assert_eq!(frames[FINAL_STILL].text, *final_frame);
        assert!(!frames[FINAL_STILL - 1].quiet);
        assert!(frames[FINAL_STILL].quiet);
        assert!(final_frame.starts_with('╭'));
        assert!(final_frame.lines().last().unwrap().starts_with('╰'));
        assert_eq!(final_frame.matches('┼').count(), 7);
        assert!(!final_frame.contains("CH.09"));
        assert!(!final_frame.contains("56 41") && !final_frame.contains(READOUT_DIVIDER));
        assert!(!final_frame.contains("CHANNEL CLOSED"));
        for word in ["03:17", "VAGABND"] {
            let column = |panel: &str| {
                let (row, line) = panel
                    .lines()
                    .enumerate()
                    .find(|(_, line)| line.contains(word))
                    .unwrap();
                (row, line.split_once(word).unwrap().0.chars().count())
            };
            assert_eq!(column(final_frame), column(&frames[CARRIER_LOSS].text));
        }
        for frame in frames {
            assert_eq!(frame.text.lines().count(), 10);
            assert!(frame
                .text
                .lines()
                .all(|line| line.chars().count() == WIDTH + 4));
            assert!(!frame.text.contains('\x1b'));
        }
    }
}
