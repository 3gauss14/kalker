use std::{
    io::Write,
    process::{Command, Stdio},
};

fn invoke(args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kalker"))
        .env_remove("KALKER_LANG")
        .args(args)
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
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

#[test]
fn matrix_tutor_checks_manual_steps_all_the_way_to_rref() {
    let text = invoke(
        &["tutor", "matrix", "42"],
        concat!(
            "hint\nscale 1 1/3\n[1,2,-1;3,2,-3]\n",
            "[1,1,-1;3,2,-3]\nadd 2 1 -3\n[1,1,-1;0,-1,0]\n",
            "scale 2 -1\n[1,1,-1;0,1,0]\nadd 1 2 -1\n[1,0,-1;0,1,0]\n",
        ),
    );
    assert!(text.contains("Hint 1: look at row 1"), "{}", text);
    assert!(!text.contains("Hint 2:") && !text.contains("Solution:"));
    assert!(text.contains("current matrix is unchanged"));
    assert_eq!(text.matches("Step accepted").count(), 4);
    assert!(text.contains("Solved: [1, 0, -1; 0, 1, 0]"));
}

#[test]
fn scalar_tutor_does_not_spoil_a_retry_or_reveal_a_second_hint() {
    let text = invoke(
        &["--lang", "ru", "tutor", "calculus", "42"],
        "hint\n4\n10/2\n",
    );
    assert!(
        text.contains("Подсказка 1:") && text.contains("Верно."),
        "{}",
        text
    );
    assert!(!text.contains("Подсказка 2:") && !text.contains("Решение:"));
    assert!(text.contains("Ответ не подтверждён"));
}

#[test]
fn cli_examples_flag_shows_three_function_specific_examples() {
    let text = invoke(&["--no-config", "help", "--examples", "gcd"], "");
    for example in ["gcd(84,30)", "gcd(36,60)", "gcd(gcd(84,126),210)"] {
        assert!(text.contains(example), "missing {} in {}", example, text);
    }
}
