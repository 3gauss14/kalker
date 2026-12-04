use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn direct_failures_return_a_nonzero_status() {
    for args in [
        vec!["2+"],
        vec!["--input-file", "/kalker-test-input-does-not-exist", "2"],
        vec!["--precision", "0", "2"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_kalker"))
            .args(&args)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{:?}", args);
        assert!(output.stdout.is_empty(), "{:?}", args);
        assert!(!output.stderr.is_empty(), "{:?}", args);
    }
}

#[test]
fn precision_does_not_change_the_output_mode() {
    let output = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_kalker"))
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success());
        String::from_utf8(result.stdout).unwrap()
    };
    assert!(output(&["--precision", "128", "1/3"]).starts_with("= 1/3"));
    assert!(output(&["--precision", "128", "--no-leading-eq", "1/3"]).starts_with("1/3"));
    let raw = output(&["--precision", "128", "--raw", "1/3"]);
    let value: f64 = raw.trim().parse().expect("raw numeric result");
    assert!((value - 1.0 / 3.0).abs() < 1e-14);
}

#[test]
fn mode_prefixes_and_bound_egg_names_are_calculator_identifiers() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kalker"))
        .env("TERM", "dumb")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            b"modeled = 23\nmodeled\nmode eng extra\neuler = 314\neuler\nvagabnd = 917\nvagabnd\n",
        )
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(result.stdout).unwrap();
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert!(result.status.success());
    assert_eq!(stderr.matches("Invalid mode").count(), 1, "{}", stderr);
    for expected in ["= 23", "= 314", "= 917"] {
        assert!(stdout.contains(expected), "{}", stdout);
    }
    assert!(!stdout.contains("CHANNEL CLOSED"));
}
