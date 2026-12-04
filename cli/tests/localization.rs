use std::{
    io::Write,
    process::{Command, Stdio},
};

fn cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_kalker"))
        .env_remove("KALKER_LANG")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn russian_help_errors_and_machine_output_are_separate() {
    let help = cli(&["--lang=ru", "help", "zeta"]);
    assert!(
        help.status.success(),
        "{}",
        String::from_utf8_lossy(&help.stderr)
    );
    let out = String::from_utf8(help.stdout).unwrap();
    assert!(
        out.contains("Дзета-функция Римана") && out.contains("Пример: zeta(2)"),
        "{}",
        out
    );
    let flags = cli(&["--lang", "ru", "--help"]);
    assert!(String::from_utf8(flags.stdout)
        .unwrap()
        .contains("Параметры:"));
    let typo = cli(&["--lang", "ru", "ztea(2)"]);
    let err = String::from_utf8(typo.stderr).unwrap();
    assert!(
        !typo.status.success() && err.contains("Возможно, имелось в виду `zeta`"),
        "{}",
        err
    );
    let malformed = cli(&["--lang", "ru", "1+"]);
    assert!(String::from_utf8(malformed.stderr)
        .unwrap()
        .contains("конец ввода"));
    let bad = cli(&["--lang", "es", "2"]);
    assert!(!bad.status.success());
    let en = cli(&["--lang", "en", "--json", "1/3"]);
    let ru = cli(&["--lang", "ru", "--json", "1/3"]);
    assert!(en.status.success() && ru.status.success());
    assert_eq!(en.stdout, ru.stdout);
}

#[test]
fn repl_can_switch_without_resetting_bindings() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kalker"))
        .env("KALKER_LANG", "ru-RU")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all("help zeta\na=1/3\na+1/3\n:why\n:lang en\nhelp zeta\na+1/3\nexit\n".as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(
        result.status.success() && result.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        stdout.contains("Дзета-функция Римана") && stdout.contains("Riemann zeta"),
        "{}",
        stdout
    );
    assert!(
        stdout.contains("Вычисление выполнено точно") && stdout.matches("= 2/3").count() == 2,
        "{}",
        stdout
    );
}
