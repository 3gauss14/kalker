use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kalker"));
    command
        .env_remove("ANGLE_UNIT")
        .env_remove("KALKER_LANG")
        .env_remove("KALKER_PROFILE");
    command
}
fn directory() -> std::path::PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "kalker-roadmap-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn namespaced_imports_preserve_binding_scope_and_can_share_local_dependencies() {
    let dir = directory();
    let main = dir.join("main.kalker");
    fs::write(dir.join("constants.kalker"), "p=2;\n").unwrap();
    fs::write(
        dir.join("first.kalker"),
        "use \"constants.kalker\"\nf(t)=p*t;\nvalues=[4,5,6];\nsecond=values_2;\n",
    )
    .unwrap();
    fs::write(
        dir.join("second.kalker"),
        "use \"constants.kalker\"\nf(t)=p+t;\n",
    )
    .unwrap();
    fs::write(&main,"use \"first.kalker\" as lin\nuse \"second.kalker\" as ar\np=17;\nassert(lin::f(4)=8 and ar::f(4)=6 and p=17 and lin::values_2=5 and lin::second=5);\nlin::f(5)+ar::f(5)\n").unwrap();
    let out = command()
        .arg("--no-config")
        .arg("--run")
        .arg(&main)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("17"),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    fs::write(&main, "use \"first.kalker\" as lin\nlin::missing(4)\n").unwrap();
    let bad = command()
        .arg("--no-config")
        .arg("--run")
        .arg(&main)
        .output()
        .unwrap();
    assert!(
        !bad.status.success() && String::from_utf8_lossy(&bad.stderr).contains("has no member")
    );
    fs::write(
        &main,
        "use \"first.kalker\" as lin\nuse \"constants.kalker\" as lin\nlin::p\n",
    )
    .unwrap();
    let duplicate = command()
        .args(["--no-config", "--check"])
        .arg(&main)
        .output()
        .unwrap();
    assert!(
        !duplicate.status.success()
            && String::from_utf8_lossy(&duplicate.stderr)
                .contains("Duplicate or invalid module alias")
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn editor_protocol_is_parse_only_and_emits_structured_diagnostics() {
    for (input, expected) in [
        ("x=2;\nassert(false);", "\"diagnostics\":[]"),
        ("x=2;\nπ+\n", "\"diagnostics\":[{"),
        (
            "use \"math.kalker\" as math\nmath::f(1)",
            "\"diagnostics\":[]",
        ),
        ("use math.kalker as math", "\"diagnostics\":[{"),
    ] {
        let mut child = command()
            .arg("--editor-check")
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
        let response = child.wait_with_output().unwrap();
        assert!(
            response.status.success(),
            "{}",
            String::from_utf8_lossy(&response.stderr)
        );
        assert!(
            String::from_utf8_lossy(&response.stdout).contains(expected),
            "{}",
            String::from_utf8_lossy(&response.stdout)
        );
    }
}

#[test]
fn answer_check_handles_exact_arrays_and_approximate_matrices() {
    for (a, b, ok, proven) in [
        ("[1/3,2/4]", "[2/6,1/2]", true, true),
        ("[1/3,2/4]", "[2/6,2/5]", false, false),
        ("[sqrt(2),0;0,2]", "[1.4142135623730951,0;0,2]", true, false),
        ("[1,2]", "[1,2;3,4]", false, false),
    ] {
        let out = command()
            .args(["--no-config", "--answer-check", a, b])
            .output()
            .unwrap();
        assert_eq!(
            out.status.success(),
            ok,
            "{} and {}: {}",
            a,
            b,
            String::from_utf8_lossy(&out.stderr)
        );
        if ok {
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).contains("exactly equal"),
                proven
            );
        }
    }
}
