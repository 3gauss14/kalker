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
        .write_all(b"ramanujan\neuler\nvagabnd\nvagabnd train\nvagabnd archive\nvagabnd pixels\nvagabnd rain\nvagabnd receipt\nvagabnd map\nvagabnd replay\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let _ = std::fs::remove_dir_all(&app_dirs);
    let out = String::from_utf8_lossy(&result.stdout);
    let err = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success());
    assert!(!err.contains("Undefined"), "{}", err);
    assert!(out.contains("1729 = 1^3 + 12^3 = 9^3 + 10^3"), "{}", out);
    assert!(out.contains("exp(i*pi) + 1 = 0"), "{}", out);
    assert!(out.contains("CARRIER LOST"), "{}", out);
    assert!(out.contains("SERVICE ENDS HERE"), "{}", out);
    assert!(out.contains("ALIAS: VAGABND"), "{}", out);
    for detail in [
        "7 characters stuck on",
        "FARE: 0.00",
        "DESTINATION: UNSPECIFIED",
        "PASSENGER: VAGABND",
        "03:17:09",
    ] {
        assert!(out.contains(detail), "missing {} in {}", detail, out);
    }
    assert!(out.matches("03:17").count() >= 5, "{}", out);
    assert!(out.matches("VAGABND").count() >= 6, "{}", out);
    assert!(!out.contains("Fourier"), "{}", out);
    assert!(!out.contains("\x1b[38;5;"), "{}", out);
}
