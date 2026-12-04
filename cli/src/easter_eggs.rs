use std::{
    env,
    io::{self, Write},
    thread,
    time::Duration,
};

mod fractal;
mod scholars;
mod signature;
mod stars;
mod train;

pub(super) fn run(input: &str) -> bool {
    let result = match input.trim() {
        "ramanujan" => writeln!(io::stdout().lock(), "{}", scholars::RAMANUJAN),
        "euler" => writeln!(io::stdout().lock(), "{}", scholars::EULER),
        "vagabnd" => draw(signature::frames()),
        "vagabnd fractal" => draw(fractal::frames()),
        "vagabnd stars" => draw(stars::frames()),
        "vagabnd train" => draw(train::frames()),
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
    let fits = frames.iter().all(|(frame, _)| {
        frame.lines().count() + 1 < rows && frame.lines().all(|line| line.chars().count() < cols)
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

    let mut previous_height = 0;
    for (frame, millis) in frames {
        if previous_height != 0 {
            write!(out, "\x1b[{previous_height}A\r")?;
        }
        previous_height = frame.lines().count();
        for line in frame.lines() {
            writeln!(out, "\x1b[2K{}", line.trim_end())?;
        }
        out.flush()?;
        thread::sleep(Duration::from_millis(millis));
    }
    Ok(())
}
