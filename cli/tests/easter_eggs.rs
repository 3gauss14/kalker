use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn hidden_commands_work_in_the_repl_without_ansi_animation() {
    let app_dirs = std::env::temp_dir().join(format!("kalker-test-eggs-{}", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_kalker"))
        .env("TERM", "dumb")
        .env("XDG_CACHE_HOME", &app_dirs)
        .env("XDG_CONFIG_HOME", &app_dirs)
        .env("LOCALAPPDATA", &app_dirs)
        .env("APPDATA", &app_dirs)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"ramanujan\neuler\nvagabnd\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let _ = std::fs::remove_dir_all(&app_dirs);
    let out = String::from_utf8_lossy(&result.stdout);
    let err = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success());
    assert!(!err.contains("Undefined"), "{}", err);
    assert!(out.contains("1729 = 1^3 + 12^3 = 9^3 + 10^3"), "{}", out);
    assert!(out.contains("exp(i*pi) + 1 = 0"), "{}", out);
    assert!(
        out.lines()
            .any(|line| line.trim_matches(|c| c == ' ' || c == '│') == "03:17"),
        "{}",
        out
    );
    assert!(
        out.lines()
            .any(|line| line.trim_matches(|c| c == ' ' || c == '│') == "VAGABND"),
        "{}",
        out
    );
    assert_eq!(out.matches("VAGABND").count(), 1, "{}", out);
    assert_eq!(out.matches('┼').count(), 7, "{}", out);
    assert!(
        !out.contains("CARRIER LOST") && !out.contains("CALLSIGN"),
        "{}",
        out
    );
    assert!(!out.contains("\x1b[38;5;"), "{}", out);
}
