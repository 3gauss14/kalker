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

#[test]
fn mathematical_function_glyphs_match_ascii_names() {
    fn output(expression: &str) -> String {
        let result = Command::new(env!("CARGO_BIN_EXE_kalker"))
            .arg(expression)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{expression}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    }
    for (ascii, symbol) in [
        ("zeta(2)", "ζ(2)"),
        ("beta_dirichlet(2)", "β(2)"),
        ("lambertw(-0.1,-1)", "W(-0.1,-1)"),
        ("polylog(2,0.5)", "Li(2,0.5)"),
        ("Re(3+4i)", "ℜ(3+4i)"),
        ("Im(3+4i)", "ℑ(3+4i)"),
        ("contourint(1/z,exp(i*t),0,2*pi)", "∮(1/z,exp(i*t),0,2*pi)"),
    ] {
        assert_eq!(output(symbol), output(ascii), "{symbol}");
    }
    assert_eq!(output("ζ=7; ζ(2)"), output("14"));
    assert_eq!(output("myfn(β)=β(2); myfn(3)"), output("myfn(q)=q(2); myfn(3)"));
    assert_eq!(output("ζ(x)=x+1; ζ(2)"), output("myfn(x)=x+1; myfn(2)"));
    assert!(output("help ζ").contains("zeta(s)"));
}
