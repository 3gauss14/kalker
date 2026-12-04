use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "kalker-preferences-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn cli(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kalker"));
        command
            .env("HOME", &self.0)
            .env("APPDATA", &self.0)
            .env("LOCALAPPDATA", &self.0)
            .env("XDG_CONFIG_HOME", &self.0)
            .env("XDG_CACHE_HOME", &self.0)
            .env_remove("KALKER_LANG")
            .env_remove("KALKER_PROFILE")
            .env_remove("KALKER_PORTABLE")
            .env_remove("ANGLE_UNIT");
        command
    }

    fn config(&self, source: &str) -> PathBuf {
        let path = self.0.join("config.toml");
        fs::write(&path, source).unwrap();
        path
    }

    fn repl(&self, config: &std::path::Path, input: &str) -> (String, String) {
        let mut child = self
            .cli()
            .args(["--config", config.to_str().unwrap()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stdout(out: Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn config_profile_environment_and_cli_have_observable_precedence() {
    let home = Home::new();
    let config = home.config(
        "language = 'ru'\nprecision = 90\ndisplay_digits = 3\nangle_unit = 'rad'\ndefault_profile = 'science'\n\
         [profiles.science]\ndigits = 20\nbase = 16\nformat = 'raw'\n",
    );
    let path = config.to_str().unwrap();
    let report = stdout(
        home.cli()
            .env("ANGLE_UNIT", "deg")
            .args([
                "--config", path, "--lang", "en", "--base", "8", "config", "show",
            ])
            .output()
            .unwrap(),
    );
    for expected in [
        "Profile: science",
        "angle_unit = deg [ANGLE_UNIT]",
        "language = en [--lang]",
        "base = 8 [--base]",
        "precision_bits = 67 [profile:science]",
        "format = raw [profile:science]",
        "display_digits = 3 [config.toml]",
    ] {
        assert!(
            report.contains(expected),
            "missing {} in {}",
            expected,
            report
        );
    }
    let value = stdout(
        home.cli()
            .args(["--config", path, "sin(90)"])
            .env("ANGLE_UNIT", "deg")
            .output()
            .unwrap(),
    );
    assert_eq!(value.trim(), "1");
    let displayed = stdout(
        home.cli()
            .args([
                "--config",
                path,
                "--base",
                "10",
                "--format",
                "pretty",
                "--display-digits",
                "5",
                "1/3",
            ])
            .output()
            .unwrap(),
    );
    assert!(
        displayed.contains("≈ 3.3333e-1") || displayed.contains("≈ 0.33333"),
        "{}",
        displayed
    );

    assert!(!home
        .cli()
        .args(["--config", path, "--profile", "unknown", "1"])
        .output()
        .unwrap()
        .status
        .success());
}

#[cfg(target_os = "linux")]
#[test]
fn undo_ignores_queries_and_sessions_can_be_managed() {
    let home = Home::new();
    let path = home.config("history_save = true\n");
    let (out, err) = home.repl(&path,
        "x=3\nx=7\nx\n:undo\nx\n:redo\nx\nf(t)=t+1\n:vars\n:functions\n\
         :save sample\n:sessions\n:session rename sample renamed\n:sessions\n:unset x\n:vars\n:undo\nx\n\
         :reset\n:load renamed\nx\n:history 3\n:session delete renamed\n:sessions\nexit\n");
    assert!(err.is_empty(), "{}", err);
    assert!(
        out.starts_with("= 7\nUndone.\n= 3\nRedone.\n= 7\n"),
        "{}",
        out
    );
    assert!(out.contains("\nx\nf\n"));
    assert!(out.contains("sample  ") && out.contains("renamed  ") && out.contains(" UTC"));
    assert!(out.contains("x  →  = 7"));
    let (next, err) = home.repl(&path, ":history 40\nexit\n");
    assert!(err.is_empty());
    assert!(next.contains("x  →  = 7") && next.contains("x=3  →  definition"));
}

#[cfg(target_os = "linux")]
#[test]
fn atomic_autosave_survives_a_killed_repl_and_requires_explicit_recovery() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let home = Home::new();
    let config = home.config("autosave = true\nhistory_save = false\n");
    let mut child = home
        .cli()
        .args(["--config", config.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.as_mut().unwrap().write_all(b"m=42\n").unwrap();
    let recovery = home.0.join("kalker/sessions/.recovery.kalker");
    let start = Instant::now();
    while !recovery.is_file() && start.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(20));
    }
    let found = recovery.is_file();
    let _ = child.kill();
    child.wait().unwrap();
    assert!(found, "autosave wasn't written before exit");
    let (out, err) = home.repl(&config, ":vars\n:recover\nm\n:discard-recovery\nexit\n");
    assert!(err.is_empty(), "{}", err);
    assert!(
        out.starts_with("Autosaved session restored.\n= 42\n"),
        "{}",
        out
    );
    assert!(!recovery.exists());
}
