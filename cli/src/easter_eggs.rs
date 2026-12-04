use std::{
    env,
    io::{self, Write},
    thread,
    time::{Duration, Instant},
};

mod archive;
mod scholars;
mod signal;
mod train;

pub(super) fn run(input: &str) -> bool {
    let result = match input.trim() {
        "ramanujan" => writeln!(io::stdout().lock(), "{}", scholars::RAMANUJAN),
        "euler" => writeln!(io::stdout().lock(), "{}", scholars::EULER),
        "vagabnd" | "vagabnd signal" => draw(signal::frames()),
        "vagabnd train" => draw(train::frames()),
        "vagabnd archive" => draw(archive::frames()),
        _ => return false,
    };
    if let Err(error) = result {
        if error.kind() != io::ErrorKind::BrokenPipe {
            eprintln!("{error}");
        }
    }
    true
}

fn draw(frames: Vec<(String, u64)>) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let terminal_setting = |key| {
        env::var(key)
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
    };
    // If the terminal dimensions are unknown, assume a typical 80×24 viewport.
    let cols = terminal_setting("COLUMNS").unwrap_or(80);
    let rows = terminal_setting("LINES").unwrap_or(24);
    let height = frames.first().map_or(0, |(frame, _)| frame.lines().count());
    let fits = height + 1 < rows
        && frames.iter().all(|(frame, _)| {
            frame.lines().count() == height && frame.lines().all(|line| line.chars().count() < cols)
        });
    let interactive =
        atty::is(atty::Stream::Stdout) && env::var("TERM").as_deref() != Ok("dumb") && fits;
    #[cfg(windows)]
    let interactive = interactive && ansi_term::enable_ansi_support().is_ok();

    if !interactive {
        if let Some((frame, _)) = frames.last() {
            writeln!(out, "{}", frame.trim_end_matches('\n'))?;
        }
        return Ok(());
    }

    let colors = env::var_os("NO_COLOR").is_none();
    let mut previous = Vec::new();
    let mut deadline = Instant::now();
    for (frame, millis) in &frames {
        let current: Vec<_> = frame.lines().map(str::trim_end).collect();
        let data = frame_patch(&previous, &current, colors)?;
        if !data.is_empty() {
            out.write_all(&data)?;
            out.flush()?;
        }
        previous = current;
        deadline += Duration::from_millis(*millis);
        thread::sleep(deadline.saturating_duration_since(Instant::now()));
    }
    Ok(())
}

// The cursor begins and ends just below the frame. Updating only changed
// rows and clearing after writing text avoids blanking the whole picture.
fn write_row(out: &mut Vec<u8>, line: &str, colors: bool) -> io::Result<()> {
    let accent = colors
        .then(|| {
            if [
                "CARRIER LOST",
                "SERVICE ENDS HERE",
                "REDACTION FAILED",
                "ALIAS LOCKED",
            ]
            .iter()
            .any(|label| line.contains(label))
            {
                "\x1b[38;5;214m"
            } else if line.contains("VAGABND")
                || line.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
            {
                "\x1b[96m"
            } else {
                ""
            }
        })
        .unwrap_or("");
    if accent.is_empty() {
        write!(out, "\r{}\x1b[K", line)
    } else {
        write!(out, "\r{}{}\x1b[0m\x1b[K", accent, line)
    }
}

fn frame_patch(previous: &[&str], current: &[&str], colors: bool) -> io::Result<Vec<u8>> {
    let mut patch = Vec::new();
    if previous.is_empty() {
        for line in current {
            write_row(&mut patch, line, colors)?;
            patch.extend_from_slice(b"\r\n");
        }
        return Ok(patch);
    }

    debug_assert_eq!(previous.len(), current.len());
    let mut at = current.len();
    for (i, (&old, &new)) in previous.iter().zip(current).enumerate() {
        if old == new {
            continue;
        }
        if i < at {
            write!(patch, "\x1b[{}A", at - i)?;
        } else if i > at {
            write!(patch, "\x1b[{}B", i - at)?;
        }
        write_row(&mut patch, new, colors)?;
        at = i;
    }
    if at < current.len() {
        write!(patch, "\x1b[{}B\r", current.len() - at)?;
    }
    Ok(patch)
}

#[cfg(test)]
mod tests {
    use super::frame_patch;

    #[test]
    fn initial_frame_allocates_rows_and_untouched_frames_do_not_repaint() {
        let frame = ["header", "ink"];
        assert_eq!(
            frame_patch(&[], &frame, false).unwrap(),
            b"\rheader\x1b[K\r\n\rink\x1b[K\r\n"
        );
        assert!(frame_patch(&frame, &frame, false).unwrap().is_empty());
    }

    #[test]
    fn repaint_skips_unchanged_rows_clears_old_tails_and_restores_cursor() {
        let from = ["header", "long trace", "unchanged", "old footer"];
        let to = ["header", "ink", "unchanged", ""];
        assert_eq!(
            frame_patch(&from, &to, false).unwrap(),
            b"\x1b[3A\rink\x1b[K\x1b[2B\r\x1b[K\x1b[1B\r"
        );
    }

    #[test]
    fn scene_colors_reset_without_affecting_uncolored_frames() {
        let lines = ["ALIAS: VAGABND", "CARRIER LOST"];
        let color = frame_patch(&[], &lines, true).unwrap();
        assert_eq!(
            color,
            b"\r\x1b[96mALIAS: VAGABND\x1b[0m\x1b[K\r\n\r\x1b[38;5;214mCARRIER LOST\x1b[0m\x1b[K\r\n"
        );
        let plain = frame_patch(&[], &lines, false).unwrap();
        assert_eq!(plain, b"\rALIAS: VAGABND\x1b[K\r\n\rCARRIER LOST\x1b[K\r\n");
    }
}
