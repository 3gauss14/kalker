const WIDTH: usize = 52;
const WAVE: usize = 46;
const STEPS: usize = 120;

fn scan(frame: usize) -> [String; 3] {
    if frame >= 90 {
        return [String::new(), "┄".repeat(WAVE), String::new()];
    }

    const DOTS: [[u8; 2]; 4] = [[1, 8], [2, 16], [4, 32], [64, 128]];
    let mut dots = [[0_u8; WAVE]; 3];
    let strength = if frame < 20 {
        0.9
    } else {
        ((frame - 20) as f64 / 35.0).clamp(0.13, 1.0) * 4.6
    };
    let fade = (90 - frame).min(12) as f64 / 12.0;
    for x in 0..WAVE * 2 {
        let phase = x as f64 * 0.37 - frame as f64 * 0.29;
        let envelope = 0.25 + 0.75 * (x as f64 * 0.069).sin().powi(2);
        let noise = ((13 * x + 7 * frame) % 17) as f64 / 8.0 - 1.0;
        let y = (5.5 + fade * (strength * envelope * phase.sin() + 0.3 * noise)).round() as usize;
        dots[y / 4][x / 2] |= DOTS[y % 4][x % 2];
        if frame > 28 && phase.cos().abs() > 0.82 {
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

fn callsign(frame: usize) -> String {
    let count = frame.saturating_sub(30) / 5;
    let noise = b"_-//.:?";
    "VAGABND"
        .chars()
        .enumerate()
        .map(|(i, c)| {
            if i < count {
                c
            } else if frame < 28 {
                '·'
            } else {
                char::from(noise[(frame / 3 + i * 5) % noise.len()])
            }
        })
        .collect()
}

fn panel(frame: usize) -> String {
    let [a, b, c] = scan(frame);
    let status = match frame {
        0..=19 => "SCANNING",
        20..=64 => "CARRIER FOUND",
        65..=89 => "SIGNAL LOCKED",
        _ => "CARRIER LOST",
    };
    let lines = [
        format!("{:<37}{}", "PASSIVE RECEIVER", "SECTOR 09"),
        String::new(),
        format!("   {}", a),
        format!("   {}", b),
        format!("   {}", c),
        String::new(),
        format!("   CALLSIGN   {}", callsign(frame)),
        format!("   {}", status),
    ];
    let rule = "─".repeat(WIDTH + 2);
    let mut panel = Vec::with_capacity(lines.len() + 2);
    panel.push(format!("╭{}╮", rule));
    panel.extend(lines.iter().map(|line| format!("│ {:<WIDTH$} │", line)));
    panel.push(format!("╰{}╯", rule));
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
    fn receiver_reveals_callsign_then_holds_it_after_carrier_loss() {
        let frames = frames();
        assert_eq!(frames.iter().map(|(_, ms)| ms).sum::<u64>(), 3_600);
        assert!(frames[0].0.contains("SCANNING"));
        assert!(!frames[0].0.contains("VAGABND"));
        assert!(frames[65].0.contains("VAGABND") && frames[65].0.contains("SIGNAL LOCKED"));
        assert!(frames[90].0.contains("CARRIER LOST"));
        assert_eq!(frames[90].0, frames[STEPS].0);
        for (frame, _) in frames {
            assert_eq!(frame.lines().count(), 10);
            assert!(frame.lines().all(|line| line.chars().count() == WIDTH + 4));
            assert!(!frame.contains('\x1b'));
        }
    }
}
