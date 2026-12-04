use std::{
    env,
    io::{self, Write},
    thread,
    time::{Duration, Instant},
};

mod scholars;
mod signature;

pub(super) fn run(input: &str) -> bool {
    let result = match input.trim() {
        "ramanujan" => writeln!(io::stdout().lock(), "{}", scholars::RAMANUJAN),
        "euler" => writeln!(io::stdout().lock(), "{}", scholars::EULER),
        "vagabnd" => draw(signature::frames()),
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

    let mut previous = Vec::new();
    let mut deadline = Instant::now();
    for (frame, millis) in &frames {
        let current: Vec<_> = frame.lines().map(str::trim_end).collect();
        let data = frame_patch(&previous, &current)?;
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
fn frame_patch(previous: &[&str], current: &[&str]) -> io::Result<Vec<u8>> {
    let mut patch = Vec::new();
    if previous.is_empty() {
        for line in current {
            write!(patch, "\r{}\x1b[K\r\n", line)?;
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
        write!(patch, "\r{}\x1b[K", new)?;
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
            frame_patch(&[], &frame).unwrap(),
            b"\rheader\x1b[K\r\n\rink\x1b[K\r\n"
        );
        assert!(frame_patch(&frame, &frame).unwrap().is_empty());
    }

    #[test]
    fn repaint_skips_unchanged_rows_clears_old_tails_and_restores_cursor() {
        let from = ["header", "long trace", "unchanged", "old footer"];
        let to = ["header", "ink", "unchanged", ""];
        assert_eq!(
            frame_patch(&from, &to).unwrap(),
            b"\x1b[3A\rink\x1b[K\x1b[2B\r\x1b[K\x1b[1B\r"
        );
    }
}
