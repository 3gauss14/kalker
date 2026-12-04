use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

fn command() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_kalker"));
    c.arg("--no-config")
        .env_remove("KALKER_LANG")
        .env_remove("ANGLE_UNIT");
    c
}

#[test]
fn batch_has_a_reply_per_line_and_rolls_back_failed_requests() {
    let mut process = command()
        .arg("--batch")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    process
        .stdin
        .take()
        .unwrap()
        .write_all(b"a=1/3\na=2; 1+\na+1/3\n")
        .unwrap();
    let result = process.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(!result.status.success());
    assert_eq!(stdout.lines().count(), 3, "{}", stdout);
    assert!(
        stdout.contains("\"result\":null")
            && stdout.contains("\"code\":\"syntax_error\"")
            && stdout.contains("\"exact\":\"2/3\""),
        "{}",
        stdout
    );
}
#[test]
fn scripts_check_without_evaluation_and_import_only_inside_root() {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "kalker-foundation-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    let main = path.join("main.kalker");
    let helper = path.join("helper.kalker");
    fs::write(
        &main,
        "use \"helper.kalker\" # shared definitions\nassert(false);\nf(2)\n",
    )
    .unwrap();
    fs::write(&helper, "f(x)=x^2;\n").unwrap();
    assert!(command()
        .arg("check")
        .arg(&main)
        .output()
        .unwrap()
        .status
        .success());
    assert!(!command()
        .arg("--run")
        .arg(&main)
        .output()
        .unwrap()
        .status
        .success());
    fs::write(&main, "use \"helper.kalker\"\nf(2)\n").unwrap();
    let ok = command().arg("--run").arg(&main).output().unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    fs::write(&helper, "use \"main.kalker\"\n").unwrap();
    let cycle = command().arg("--check").arg(&main).output().unwrap();
    assert!(
        !cycle.status.success()
            && String::from_utf8_lossy(&cycle.stderr).contains("Circular module import")
    );
    fs::write(&main, "use \"../outside.kalker\"\n").unwrap();
    assert!(!command()
        .arg("--check")
        .arg(&main)
        .output()
        .unwrap()
        .status
        .success());
    fs::remove_dir_all(path).unwrap();
}
#[test]
fn display_digits_do_not_change_machine_output() {
    let preview = command()
        .args(["--display-digits", "4", "sqrt(2)"])
        .output()
        .unwrap();
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    assert!(String::from_utf8_lossy(&preview.stdout).contains("1.414"));
    let plain = command().args(["--json", "sqrt(2)"]).output().unwrap();
    let limited = command()
        .args(["--json", "--display-digits", "4", "sqrt(2)"])
        .output()
        .unwrap();
    assert_eq!(plain.stdout, limited.stdout);
}

#[test]
fn answer_comparison_keeps_multiprecision_magnitudes() {
    let tiny = command()
        .args(["--answer-check", "pi*1e-500", "e*1e-500"])
        .output()
        .unwrap();
    assert!(!tiny.status.success());
    let large = command()
        .args(["--answer-check", "gamma(2)*1e500", "gamma(2)*1e500"])
        .output()
        .unwrap();
    assert!(
        large.status.success(),
        "{}",
        String::from_utf8_lossy(&large.stderr)
    );
    let empty_csv = command().args(["--export-csv", "[]"]).output().unwrap();
    assert!(!empty_csv.status.success());
}

#[test]
fn symbolic_commands_validate_real_names_and_do_not_bypass_format() {
    let simple = command()
        .args(["--simplify-real", "x", "sqrt(x^2)"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&simple.stdout).trim(), "abs(x)");
    for args in [
        ["--simplify-real", "true", "sqrt(1)"],
        ["--simplify-real", "x1", "sqrt(x1^2)"],
        ["--answer-check", "1", "config show"],
    ] {
        assert!(!command().args(args).output().unwrap().status.success());
    }
    assert!(!command()
        .args(["--json", "--simplify-real", "x", "sqrt(x^2)"])
        .output()
        .unwrap()
        .status
        .success());
}
