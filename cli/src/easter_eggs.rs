use std::{
    env,
    io::{self, Write},
    thread,
    time::{Duration, Instant},
};

use unicode_width::UnicodeWidthStr;

mod scholars;
mod signal;

pub(super) fn run(input: &str, bare_vagabnd: bool) -> bool {
    let result = match input.trim() {
        ":ramanujan" => writeln!(io::stdout().lock(), "{}", scholars::RAMANUJAN),
        ":euler" => writeln!(io::stdout().lock(), "{}", scholars::EULER),
        ":vagabnd" => draw(signal::frames()),
        "vagabnd" if bare_vagabnd => draw(signal::frames()),
        _ => return false,
    };
    if let Err(error) = result {
        if error.kind() != io::ErrorKind::BrokenPipe {
            eprintln!("{error}");
        }
    }
    true
}

fn draw(frames: Vec<signal::Frame>) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let viewport = if atty::is(atty::Stream::Stdout) && env::var("TERM").as_deref() != Ok("dumb") {
        terminal_dimensions()
    } else {
        None
    };
    let fits = viewport.map_or(false, |size| fits_viewport(&frames, size));
    let interactive = fits && atty::is(atty::Stream::Stdin);
    #[cfg(windows)]
    let interactive = interactive && ansi_term::enable_ansi_support().is_ok();

    if !interactive {
        return draw_static(&mut out, &frames, viewport);
    }

    let colors = env::var_os("NO_COLOR").is_none();
    let mut previous = Vec::new();
    let mut deadline = Instant::now();
    let mut previous_quiet = false;
    for frame in &frames {
        if terminal_dimensions() != viewport {
            return draw_static(&mut out, &frames, terminal_dimensions());
        }
        let current: Vec<_> = frame.text.lines().map(str::trim_end).collect();
        let data = frame_patch(&previous, &current, colors, (previous_quiet, frame.quiet))?;
        if !data.is_empty() {
            out.write_all(&data)?;
            out.flush()?;
        }
        previous = current;
        previous_quiet = frame.quiet;
        deadline += Duration::from_millis(frame.millis);
        thread::sleep(deadline.saturating_duration_since(Instant::now()));
    }
    Ok(())
}

fn fits_viewport(frames: &[signal::Frame], (cols, rows): (usize, usize)) -> bool {
    let height = frames.first().map_or(0, |frame| frame.text.lines().count());
    height + 1 < rows
        && frames.iter().all(|frame| {
            frame.text.lines().count() == height
                && frame
                    .text
                    .lines()
                    .all(|line| line.trim_end().width() < cols)
        })
}

fn draw_static(
    out: &mut impl Write,
    frames: &[signal::Frame],
    viewport: Option<(usize, usize)>,
) -> io::Result<()> {
    if let Some(frame) = frames.last() {
        let text = frame.text.trim_end_matches('\n');
        if let Some((cols, _)) = viewport {
            if text.lines().any(|line| line.trim_end().width() >= cols) {
                let compact = "03:17 / VAGABND / CHANNEL CLOSED";
                let width = cols.saturating_sub(1).max(1);
                for line in compact.as_bytes().chunks(width) {
                    out.write_all(line)?;
                    writeln!(out)?;
                }
                return Ok(());
            }
        }
        for line in text.lines() {
            writeln!(out, "{}", line.trim_end())?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn terminal_dimensions() -> Option<(usize, usize)> {
    // TIOCGWINSZ writes a winsize to the provided address on success.
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    let status = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) };
    (status == 0 && size.ws_col > 0 && size.ws_row > 0)
        .then_some((usize::from(size.ws_col), usize::from(size.ws_row)))
}

#[cfg(windows)]
fn terminal_dimensions() -> Option<(usize, usize)> {
    use winapi::um::{
        processenv::GetStdHandle,
        winbase::STD_OUTPUT_HANDLE,
        wincon::{GetConsoleScreenBufferInfo, CONSOLE_SCREEN_BUFFER_INFO},
    };
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    let status = unsafe { GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &mut info) };
    if status == 0 {
        return None;
    }
    let area = info.srWindow;
    Some((
        (i32::from(area.Right) - i32::from(area.Left) + 1) as usize,
        (i32::from(area.Bottom) - i32::from(area.Top) + 1) as usize,
    ))
}

#[cfg(not(any(unix, windows)))]
fn terminal_dimensions() -> Option<(usize, usize)> {
    None
}

fn accent(line: &str, colors: bool) -> &'static str {
    if !colors {
        ""
    } else if line.contains("CHANNEL CLOSED") || line.contains("03:17") {
        "\x1b[38;5;214m"
    } else if line.contains("VAGABND")
        || line.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
    {
        "\x1b[96m"
    } else {
        ""
    }
}

fn write_row(out: &mut Vec<u8>, line: &str, colors: bool, quiet: bool) -> io::Result<()> {
    if colors && quiet {
        const DIM: &str = "\x1b[38;5;240m";
        for (highlight, color) in [("03:17", "\x1b[38;5;214m"), ("VAGABND", "\x1b[96m")] {
            if let Some((left, right)) = line.split_once(highlight) {
                return write!(
                    out,
                    "\r{DIM}{left}{color}{highlight}{DIM}{right}\x1b[0m\x1b[K"
                );
            }
        }
        return write!(out, "\r{DIM}{line}\x1b[0m\x1b[K");
    }
    if colors {
        if let Some((encoded, decoded)) = line.split_once(signal::READOUT_DIVIDER) {
            let letters = if decoded.bytes().any(|b| b.is_ascii_uppercase()) {
                "\x1b[96m"
            } else {
                "\x1b[38;5;240m"
            };
            return write!(
                out,
                "\r\x1b[38;5;110m{encoded}\x1b[0m{}{letters}{decoded}\x1b[0m\x1b[K",
                signal::READOUT_DIVIDER,
            );
        }
    }
    let accent = accent(line, colors);
    if accent.is_empty() {
        write!(out, "\r{}\x1b[K", line)
    } else {
        write!(out, "\r{}{}\x1b[0m\x1b[K", accent, line)
    }
}

// The cursor begins and ends just below the frame. Updating only changed
// rows and clearing after writing text avoids blanking the whole picture.
fn frame_patch(
    previous: &[&str],
    current: &[&str],
    colors: bool,
    (was_quiet, quiet): (bool, bool),
) -> io::Result<Vec<u8>> {
    let mut patch = Vec::new();
    if previous.is_empty() {
        for line in current {
            write_row(&mut patch, line, colors, quiet)?;
            patch.extend_from_slice(b"\r\n");
        }
        return Ok(patch);
    }

    debug_assert_eq!(previous.len(), current.len());
    let mut at = current.len();
    for (i, (&old, &new)) in previous.iter().zip(current).enumerate() {
        if old == new && (!colors || was_quiet == quiet) {
            continue;
        }
        if i < at {
            write!(patch, "\x1b[{}A", at - i)?;
        } else if i > at {
            write!(patch, "\x1b[{}B", i - at)?;
        }
        write_row(&mut patch, new, colors, quiet)?;
        at = i;
    }
    if at < current.len() {
        write!(patch, "\x1b[{}B\r", current.len() - at)?;
    }
    Ok(patch)
}

#[cfg(test)]
mod tests {
    use super::{draw_static, fits_viewport, frame_patch, run, signal};

    #[test]
    fn narrow_terminal_gets_readable_static_text() {
        let frames = signal::frames();
        assert!(fits_viewport(&frames, (80, 24)));
        assert!(!fits_viewport(&frames, (40, 24)));
        assert!(!fits_viewport(&frames, (80, 8)));
        let mut fallback = Vec::new();
        draw_static(&mut fallback, &frames, Some((40, 24))).unwrap();
        let fallback = String::from_utf8(fallback).unwrap();
        assert!(fallback.contains("03:17 / VAGABND / CHANNEL CLOSED"));
        assert!(!fallback.contains('\x1b'));
    }

    #[test]
    fn initial_frame_allocates_rows_and_untouched_frames_do_not_repaint() {
        let frame = ["header", "ink"];
        assert_eq!(
            frame_patch(&[], &frame, false, (false, false)).unwrap(),
            b"\rheader\x1b[K\r\n\rink\x1b[K\r\n"
        );
        assert!(frame_patch(&frame, &frame, false, (false, false))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn repaint_skips_unchanged_rows_clears_old_tails_and_restores_cursor() {
        let from = ["header", "long trace", "unchanged", "old footer"];
        let to = ["header", "ink", "unchanged", ""];
        assert_eq!(
            frame_patch(&from, &to, false, (false, false)).unwrap(),
            b"\x1b[3A\rink\x1b[K\x1b[2B\r\x1b[K\x1b[1B\r"
        );
    }

    #[test]
    fn scene_colors_reset_without_affecting_uncolored_frames() {
        let lines = ["CALLSIGN   VAGABND", "CHANNEL CLOSED"];
        let color = frame_patch(&[], &lines, true, (false, false)).unwrap();
        assert_eq!(
            color,
            b"\r\x1b[96mCALLSIGN   VAGABND\x1b[0m\x1b[K\r\n\r\x1b[38;5;214mCHANNEL CLOSED\x1b[0m\x1b[K\r\n"
        );
        let plain = frame_patch(&[], &lines, false, (false, false)).unwrap();
        assert_eq!(
            plain,
            b"\rCALLSIGN   VAGABND\x1b[K\r\n\rCHANNEL CLOSED\x1b[K\r\n"
        );
    }

    #[test]
    fn only_the_bare_vagabnd_command_is_reserved() {
        for suffix in [
            "signal", "train", "archive", "pixels", "rain", "receipt", "map", "replay",
        ] {
            assert!(!run(&format!("vagabnd {}", suffix), false));
        }
    }

    #[test]
    fn fading_repaints_fixed_glyphs_and_keeps_time_and_callsign_bright() {
        let lines = ["╭────╮", "│    03:17 │", "│ VAGABND  │"];
        let patch = frame_patch(&lines, &lines, true, (false, true)).unwrap();
        let patch = String::from_utf8(patch).unwrap();
        assert!(patch.contains("\x1b[38;5;240m╭────╮"));
        assert!(patch.contains("\x1b[38;5;214m03:17\x1b[38;5;240m"));
        assert!(patch.contains("\x1b[96mVAGABND\x1b[38;5;240m"));
        assert!(frame_patch(&lines, &lines, false, (false, true))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn live_readout_colors_bytes_and_decoded_letters_separately() {
        let line = [" 56 41 ··  │  VA·····"];
        let patch = frame_patch(&[], &line, true, (false, false)).unwrap();
        let patch = String::from_utf8(patch).unwrap();
        assert!(patch.contains("\x1b[38;5;110m 56 41 ··\x1b[0m"));
        assert!(patch.contains("\x1b[96mVA·····\x1b[0m"));
    }
}
