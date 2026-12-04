use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("kalker-next-test-{}-{id}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kalker"));
        for var in [
            "XDG_CONFIG_HOME",
            "XDG_CACHE_HOME",
            "HOME",
            "APPDATA",
            "LOCALAPPDATA",
            "USERPROFILE",
        ] {
            command.env(var, &self.0);
        }
        command.env("TERM", "dumb");
        command
    }

    fn invoke(&self, args: &[&str]) -> Output {
        self.command().args(args).output().unwrap()
    }

    fn repl(&self, input: &str) -> Output {
        let mut child = self
            .command()
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn help_is_useful_at_entry_point_and_source_errors_have_locations() {
    let dir = TestDir::new();
    let help = dir.invoke(&["help", "zeta"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("zeta(2)"));
    let search = dir.invoke(&["help", "solve"]);
    assert!(String::from_utf8_lossy(&search.stdout).contains("linsolve"));
    let typo = dir.invoke(&["ztea(2)"]);
    let error = String::from_utf8_lossy(&typo.stderr);
    assert!(!typo.status.success());
    assert!(
        error.contains("help zeta") && error.contains("^^^^"),
        "{}",
        error
    );
    let dimensions = dir.invoke(&["[1,2;3,4]*[1,2,3;4,5,6;7,8,9]"]);
    let error = String::from_utf8_lossy(&dimensions.stderr);
    assert!(error.contains("2×2") && error.contains("3×3"), "{}", error);
}

#[test]
fn scripts_assert_and_emit_typed_json() {
    let dir = TestDir::new();
    let script = dir.0.join("example.kalker");
    std::fs::write(&script, "# notebook\na = 4;\nassert(a=4);\n[1,2;3,4]\n").unwrap();
    let out = dir.invoke(&["--json", "--run", script.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.starts_with("{\"schema\":1,\"result\":{\"value\":{\"type\":\"matrix\""),
        "{}",
        stdout
    );
    std::fs::write(&script, "assert(false);\n1/3\n").unwrap();
    let out = dir.invoke(&["--run", script.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Assertion failed"));
    let out = dir.invoke(&["--json", "1/3"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"exact\":\"1/3\""));
}

#[test]
fn sessions_replay_successes_at_saved_precision_and_guard_existing_files() {
    let dir = TestDir::new();
    let out = dir.repl("a = 3\nf(x) = a+x\nf(2)\n:save notes\n:save notes\na = 99\n:load notes\nf(2)\n:format latex\n2sqrt(2)\n:why\n:save ../private\n");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{}", stderr);
    assert!(
        stdout.contains("Loaded session: notes"),
        "{}\n{}",
        stdout,
        stderr
    );
    assert_eq!(stdout.matches("5").count(), 2, "{}", stdout);
    assert!(stdout.contains("2\\sqrt{2}"), "{}", stdout);
    assert!(stdout.contains("Exact symbolic rules"), "{}", stdout);
    assert!(
        stderr.contains("choose a new name") && stderr.contains("Session names"),
        "{}",
        stderr
    );
}
