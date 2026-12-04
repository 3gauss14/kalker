//! Interactive, non-persistent practice. A row is committed only after the
//! learner states an elementary operation and supplies the exact new matrix.
use kalk::{ast::Stmt, locale::Locale, parser};
use std::fmt;
use std::io::{self, BufRead, Read, Write};

const INPUT_LIMIT: usize = 4096;
const RATIONAL_LIMIT: i128 = 1_000_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Q {
    n: i128,
    d: i128,
}

impl Q {
    const ZERO: Self = Self { n: 0, d: 1 };
    const ONE: Self = Self { n: 1, d: 1 };

    fn whole(n: i128) -> Self {
        Self { n, d: 1 }
    }

    fn new(n: i128, d: i128) -> Option<Self> {
        if d == 0 {
            return None;
        }
        let inverse_sign = if d < 0 { -1 } else { 1 };
        let (n, d) = (n.checked_mul(inverse_sign)?, d.checked_mul(inverse_sign)?);
        let divisor = gcd(n.checked_abs()?, d);
        let (n, d) = (n / divisor, d / divisor);
        (n.abs() <= RATIONAL_LIMIT && d <= RATIONAL_LIMIT).then_some(Self { n, d })
    }

    fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        if let Some((a, b)) = value.split_once('/') {
            Self::new(a.trim().parse().ok()?, b.trim().parse().ok()?)
        } else {
            Self::new(value.parse().ok()?, 1)
        }
    }

    fn mul(self, b: Self) -> Option<Self> {
        Self::new(self.n * b.n, self.d * b.d)
    }

    fn add(self, b: Self) -> Option<Self> {
        Self::new(self.n * b.d + b.n * self.d, self.d * b.d)
    }

    fn reciprocal(self) -> Option<Self> {
        Self::new(self.d, self.n)
    }

    fn neg(self) -> Self {
        Self {
            n: -self.n,
            d: self.d,
        }
    }
}

impl fmt::Display for Q {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.d == 1 {
            write!(out, "{}", self.n)
        } else {
            write!(out, "{}/{}", self.n, self.d)
        }
    }
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

type Matrix = [[Q; 3]; 2];

fn matrix(input: &str) -> Option<Matrix> {
    let source = input.strip_prefix('[')?.strip_suffix(']')?;
    let (a, b) = source.split_once(';')?;
    let parse_row = |row: &str| {
        let mut cells = row.split(',');
        let row = [
            Q::parse(cells.next()?)?,
            Q::parse(cells.next()?)?,
            Q::parse(cells.next()?)?,
        ];
        cells.next().is_none().then_some(row)
    };
    Some([parse_row(a)?, parse_row(b)?])
}

fn matrix_text(m: &Matrix) -> String {
    format!(
        "[{}, {}, {}; {}, {}, {}]",
        m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2]
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Operation {
    Swap(usize, usize),
    Scale(usize, Q),
    Add(usize, usize, Q),
}

impl Operation {
    fn parse(input: &str) -> Option<Self> {
        let args: Vec<_> = input.split_whitespace().collect();
        let row = |r: &str| {
            r.parse::<usize>()
                .ok()
                .filter(|n| (1..=2).contains(n))
                .map(|n| n - 1)
        };
        match args.as_slice() {
            ["swap", a, b] if a != b => {
                let (a, b) = (row(a)?, row(b)?);
                (a != b).then_some(Self::Swap(a, b))
            }
            ["scale", a, q] => {
                let q = Q::parse(q)?;
                (q != Q::ZERO).then_some(Self::Scale(row(a)?, q))
            }
            ["divide", a, q] => Some(Self::Scale(row(a)?, Q::parse(q)?.reciprocal()?)),
            ["add", a, b, q] => {
                let (a, b) = (row(a)?, row(b)?);
                (a != b).then_some(Self::Add(a, b, Q::parse(q)?))
            }
            _ => None,
        }
    }

    fn apply(self, matrix: Matrix) -> Option<Matrix> {
        let mut candidate = matrix;
        match self {
            Self::Swap(a, b) => candidate.swap(a, b),
            Self::Scale(a, q) => {
                for cell in &mut candidate[a] {
                    *cell = cell.mul(q)?;
                }
            }
            Self::Add(a, b, q) => {
                for (target, source) in candidate[a].iter_mut().zip(matrix[b]) {
                    *target = target.add(source.mul(q)?)?;
                }
            }
        }
        Some(candidate)
    }

    fn target(self) -> usize {
        match self {
            Self::Swap(a, _) | Self::Scale(a, _) | Self::Add(a, _, _) => a,
        }
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Swap(a, b) => write!(out, "swap {} {}", a + 1, b + 1),
            Self::Scale(a, q) => write!(out, "scale {} {q}", a + 1),
            Self::Add(a, b, q) => write!(out, "add {} {} {q}", a + 1, b + 1),
        }
    }
}

fn next_operation(m: &Matrix) -> Option<Operation> {
    for column in 0..2 {
        let pivot = m[column][column];
        if pivot == Q::ZERO {
            return Some(Operation::Swap(column, 1 - column));
        }
        if pivot != Q::ONE {
            return Some(Operation::Scale(column, pivot.reciprocal()?));
        }
        let other = 1 - column;
        if m[other][column] != Q::ZERO {
            return Some(Operation::Add(other, column, m[other][column].neg()));
        }
    }
    None
}

struct Generator(u32);
impl Generator {
    fn draw(&mut self, lo: i128, hi: i128) -> i128 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        lo + i128::from(self.0) % (hi - lo + 1)
    }
}

fn initial_matrix(random: &mut Generator) -> Matrix {
    let a = random.draw(2, 5);
    let b = random.draw(-4, 4);
    let c = random.draw(1, 5);
    let mut d = random.draw(-4, 4);
    if a * d == b * c {
        d += 1;
    }
    let x = random.draw(-7, 7);
    let y = random.draw(-7, 7);
    [
        [Q::whole(a), Q::whole(b), Q::whole(a * x + b * y)],
        [Q::whole(c), Q::whole(d), Q::whole(c * x + d * y)],
    ]
}

fn line(reader: &mut impl BufRead, limit: usize, locale: Locale) -> Result<Option<String>, String> {
    let mut bytes = Vec::new();
    let size = reader
        .by_ref()
        .take((limit + 2) as u64)
        .read_until(b'\n', &mut bytes)
        .map_err(|error| error.to_string())?;
    if size == 0 {
        return Ok(None);
    }
    let input = String::from_utf8(bytes)
        .map_err(|_| locale.text("Tutor input must be UTF-8.", "Ввод должен быть в UTF-8."))?;
    let input = input.trim_end_matches(['\r', '\n']);
    if input.len() > limit {
        return Err(locale
            .text(
                "Tutor input exceeds its limit.",
                "Строка для урока слишком длинная.",
            )
            .into());
    }
    Ok(Some(input.trim().into()))
}

fn prompt(out: &mut impl Write) -> Result<(), String> {
    write!(out, "> ")
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())
}

fn row_lesson(
    reader: &mut impl BufRead,
    out: &mut impl Write,
    initial: Matrix,
    loc: Locale,
) -> Result<(), String> {
    let mut current = initial;
    let mut pending = None;
    let mut stage = 0;
    writeln!(out, "{}", loc.text(
        "Matrix lesson: reduce the augmented matrix to RREF. Rows are numbered 1 and 2. State an operation, then type the resulting matrix with integer or fractional entries.",
        "Урок по матрицам: приведи расширенную матрицу к приведённому ступенчатому виду. Номера строк: 1 и 2. Укажи операцию, затем введи получившуюся матрицу с целыми числами или дробями.",
    )).map_err(|e| e.to_string())?;
    writeln!(out, "{}", loc.text(
        "Operations: swap A B; scale ROW FACTOR; divide ROW DIVISOR; add TARGET SOURCE FACTOR (target += factor × source). Commands: show, hint, cancel, solution, quit.",
        "Операции: swap A B; scale СТРОКА МНОЖИТЕЛЬ; divide СТРОКА ДЕЛИТЕЛЬ; add ЦЕЛЬ ИСТОЧНИК МНОЖИТЕЛЬ (цель += множитель × источник). Команды: show, hint, cancel, solution, quit.",
    )).map_err(|e| e.to_string())?;
    writeln!(out, "{}", matrix_text(&current)).map_err(|e| e.to_string())?;
    loop {
        prompt(out)?;
        let Some(input) = line(reader, INPUT_LIMIT, loc)? else {
            return Ok(());
        };
        let input = input.strip_prefix(':').unwrap_or(&input);
        let message = match input {
            "" => continue,
            "quit" | "exit" => return Ok(()),
            "show" => matrix_text(&current),
            "cancel" => {
                pending = None;
                stage = 0;
                loc.text("Pending step cleared.", "Незавершённый шаг отменён.")
                    .into()
            }
            "solution" => {
                let mut m = initial;
                for _ in 0..8 {
                    if let Some(op) = next_operation(&m) {
                        m = op.apply(m).ok_or("Unexpected matrix in lesson.")?;
                    } else {
                        break;
                    }
                }
                writeln!(
                    out,
                    "{} {}",
                    loc.text("Solution:", "Решение:"),
                    matrix_text(&m)
                )
                .map_err(|e| e.to_string())?;
                return Ok(());
            }
            "hint" => {
                let operation = pending.or_else(|| next_operation(&current));
                match (stage, operation) {
                    (_, None) => loc
                        .text("The matrix is already reduced.", "Матрица уже приведена.")
                        .into(),
                    (0, Some(op)) => {
                        stage += 1;
                        format!(
                            "{} {}",
                            loc.text("Hint 1: look at row", "Подсказка 1: посмотри на строку"),
                            op.target() + 1
                        )
                    }
                    (1, Some(op)) => {
                        stage += 1;
                        format!(
                            "{} {op}",
                            loc.text("Hint 2: consider", "Подсказка 2: попробуй")
                        )
                    }
                    (2, Some(op)) => {
                        stage += 1;
                        let row = op.apply(current).ok_or_else(|| {
                            loc.text(
                                "Row exceeds the exercise fraction bounds.",
                                "Дроби в строке вне пределов урока.",
                            )
                        })?[op.target()];
                        format!(
                            "{} {}: {}, {}, {}",
                            loc.text("Hint 3: check row", "Подсказка 3: проверь строку"),
                            op.target() + 1,
                            row[0],
                            row[1],
                            row[2]
                        )
                    }
                    _ => loc
                        .text(
                            "No further hint for this step.",
                            "Для этого шага больше нет подсказок.",
                        )
                        .into(),
                }
            }
            candidate if candidate.starts_with('[') => match (pending, matrix(candidate)) {
                (Some(operation), Some(candidate)) => {
                    let verified = operation
                        .apply(current)
                        .is_some_and(|expected| expected == candidate);
                    if !verified {
                        loc.text("Not this matrix. The current matrix is unchanged; check the stated operation.", "Матрица не совпала. Текущая матрица не изменилась; проверь указанную операцию.").into()
                    } else {
                        current = candidate;
                        pending = None;
                        stage = 0;
                        if next_operation(&current).is_none() {
                            writeln!(
                                out,
                                "{} {}",
                                loc.text("Step accepted. Solved:", "Шаг верен. Задача решена:"),
                                matrix_text(&current)
                            )
                            .map_err(|e| e.to_string())?;
                            return Ok(());
                        }
                        format!(
                            "{} {}",
                            loc.text("Step accepted:", "Шаг верен:"),
                            matrix_text(&current)
                        )
                    }
                }
                (None, _) => loc
                    .text(
                        "State a valid row operation first.",
                        "Сначала укажи допустимую операцию со строками.",
                    )
                    .into(),
                (_, None) => loc
                    .text(
                        "Use [a,b,c;d,e,f] with integers or fractions.",
                        "Введи [a,b,c;d,e,f] с целыми числами или дробями.",
                    )
                    .into(),
            },
            operation => {
                if let Some(operation) =
                    Operation::parse(operation).filter(|op| op.apply(current).is_some())
                {
                    pending = Some(operation);
                    stage = 0;
                    loc.text(
                        "Now enter your resulting matrix.",
                        "Теперь введи свою получившуюся матрицу.",
                    )
                    .into()
                } else {
                    loc.text("Invalid row operation. Use swap, scale, divide, add, show, hint, solution or quit.",
                        "Недопустимая операция. Используй swap, scale, divide, add, show, hint, solution или quit.").into()
                }
            }
        };
        writeln!(out, "{message}").map_err(|e| e.to_string())?;
    }
}

struct Exercise {
    question: String,
    answer: String,
    hints: [&'static str; 3],
}

fn exercise(topic: &str, random: &mut Generator, loc: Locale) -> Option<Exercise> {
    Some(match topic {
        "calculus" => {
            let a = random.draw(-9, 9);
            let b = random.draw(-9, 9);
            Exercise {
                question: format!(
                    "{} ({a})x+({b}) {} 0 {} 1.",
                    loc.text("Integrate", "Проинтегрируй"),
                    loc.text("from", "от"),
                    loc.text("to", "до")
                ),
                answer: Q::new(a + 2 * b, 2)?.to_string(),
                hints: [
                    loc.text(
                        "Split the integral using linearity.",
                        "Раздели интеграл по линейности.",
                    ),
                    loc.text(
                        "Use x²/2 and x as the primitives.",
                        "Первообразные для x и 1: x²/2 и x.",
                    ),
                    loc.text(
                        "The upper endpoint gives a/2+b; the lower contributes zero.",
                        "Верхний предел даёт a/2+b, нижний даёт ноль.",
                    ),
                ],
            }
        }
        "number-theory" => {
            let a = random.draw(2, 999);
            let b = random.draw(2, 999);
            Exercise {
                question: format!(
                    "{} {a} {} {b}.",
                    loc.text(
                        "Find the greatest common divisor of",
                        "Найди наибольший общий делитель чисел"
                    ),
                    loc.text("and", "и")
                ),
                answer: gcd(a, b).to_string(),
                hints: [
                    loc.text("Use Euclid’s algorithm.", "Используй алгоритм Евклида."),
                    loc.text(
                        "Replace the larger number by its remainder modulo the smaller.",
                        "Замени большее число остатком от деления на меньшее.",
                    ),
                    loc.text(
                        "The last nonzero remainder before a zero step is the GCD.",
                        "Последний ненулевой остаток перед нулём равен НОД.",
                    ),
                ],
            }
        }
        "combinatorics" => {
            let n = random.draw(3, 12);
            let k = random.draw(1, n - 1);
            let mut answer = 1;
            for i in 1..=k {
                answer = answer * (n - i + 1) / i;
            }
            Exercise {
                question: format!(
                    "{} {k} {} {n} {}.",
                    loc.text(
                        "How many ways to choose",
                        "Сколькими способами можно выбрать"
                    ),
                    loc.text("objects from", "предметов из"),
                    loc.text("without regard to order", "без учёта порядка")
                ),
                answer: answer.to_string(),
                hints: [
                    loc.text(
                        "First count ordered choices without repetition.",
                        "Сначала посчитай упорядоченные выборы без повторений.",
                    ),
                    loc.text(
                        "Every unordered group is counted k! times.",
                        "Каждая неупорядоченная группа посчитана k! раз.",
                    ),
                    loc.text(
                        "Divide n(n−1)…(n−k+1) by k!.",
                        "Раздели n(n−1)…(n−k+1) на k!.",
                    ),
                ],
            }
        }
        _ => return None,
    })
}

fn scalar_matches(input: &str, expected: &str) -> bool {
    if input.is_empty() || input.len() > INPUT_LIMIT {
        return false;
    }
    let mut check = parser::Context::new().set_timeout(Some(250));
    if !matches!(
        parser::parse(&mut check, input).as_deref(),
        Ok([Stmt::Expr(_)])
    ) {
        return false;
    }
    let mut context = parser::Context::new().set_timeout(Some(250));
    let (Ok(Some(actual)), Ok(Some(expected))) = (
        parser::eval(&mut context, input, 128),
        parser::eval(&mut context, expected, 128),
    ) else {
        return false;
    };
    match (actual.exact_form(), expected.exact_form()) {
        (Some(actual), Some(expected)) => actual == expected,
        _ => false,
    }
}

fn scalar_lesson(
    reader: &mut impl BufRead,
    out: &mut impl Write,
    exercise: Exercise,
    loc: Locale,
) -> Result<(), String> {
    let mut hints = 0;
    writeln!(out, "{}", exercise.question).map_err(|e| e.to_string())?;
    writeln!(
        out,
        "{}",
        loc.text(
            "Enter a number or exact expression. Commands: hint, solution, quit.",
            "Введи число или точное выражение. Команды: hint, solution, quit."
        )
    )
    .map_err(|e| e.to_string())?;
    loop {
        prompt(out)?;
        let Some(input) = line(reader, INPUT_LIMIT, loc)? else {
            return Ok(());
        };
        let input = input.strip_prefix(':').unwrap_or(&input);
        let message = match input {
            "" => continue,
            "quit" | "exit" => return Ok(()),
            "solution" => {
                writeln!(
                    out,
                    "{} {}",
                    loc.text("Solution:", "Решение:"),
                    exercise.answer
                )
                .map_err(|e| e.to_string())?;
                return Ok(());
            }
            "hint" => {
                if let Some(hint) = exercise.hints.get(hints) {
                    hints += 1;
                    format!("{} {hints}: {hint}", loc.text("Hint", "Подсказка"))
                } else {
                    loc.text(
                        "No further hints. Keep trying, or ask for solution.",
                        "Подсказки закончились. Попробуй ещё или введи solution.",
                    )
                    .into()
                }
            }
            answer if scalar_matches(answer, &exercise.answer) => {
                writeln!(out, "{}", loc.text("Correct.", "Верно.")).map_err(|e| e.to_string())?;
                return Ok(());
            }
            _ => loc
                .text(
                    "Not verified. Try again, or ask for a hint.",
                    "Ответ не подтверждён. Попробуй ещё раз или запроси подсказку.",
                )
                .into(),
        };
        writeln!(out, "{message}").map_err(|e| e.to_string())?;
    }
}

pub(crate) fn run(args: &[String], loc: Locale) -> Result<(), String> {
    if args.len() > 2 {
        return Err(
            "Usage: kalker tutor [matrix|calculus|number-theory|combinatorics] [u32 seed]".into(),
        );
    }
    let topic = args.first().map_or("matrix", String::as_str);
    let seed = args
        .get(1)
        .map(|s| s.parse::<u32>())
        .transpose()
        .map_err(|_| {
            loc.text(
                "Expected an unsigned 32-bit seed.",
                "Ожидается беззнаковое 32-битное число.",
            )
        })?
        .unwrap_or(42);
    let mut random = Generator(seed);
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    match topic {
        "matrix" | "linear" => row_lesson(&mut input, &mut out, initial_matrix(&mut random), loc),
        _ => {
            let exercise = exercise(topic, &mut random, loc).ok_or_else(|| {
                loc.text(
                    "Tutor topics: matrix, calculus, number-theory, combinatorics.",
                    "Темы уроков: matrix, calculus, number-theory, combinatorics.",
                )
            })?;
            scalar_lesson(&mut input, &mut out, exercise, loc)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrong_steps_do_not_move_the_matrix_and_hints_are_requested() {
        let initial = matrix("[2,1,5; 1,1,3]").unwrap();
        let mut out = Vec::new();
        let script = b"hint\nscale 1 1/2\n[1,0,2;1,1,3]\nshow\n[1,1/2,5/2;1,1,3]\nquit\n";
        row_lesson(&mut &script[..], &mut out, initial, Locale::English).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert_eq!(out.matches("[2, 1, 5; 1, 1, 3]").count(), 2);
        assert!(out.contains("Hint 1:"));
        assert!(!out.contains("Hint 2:"));
        assert!(!out.contains("Solution:"));
        assert!(out.contains("Step accepted: [1, 1/2, 5/2; 1, 1, 3]"));
    }

    #[test]
    fn reduction_succeeds_for_generated_systems() {
        for seed in 0..128 {
            let mut m = initial_matrix(&mut Generator(seed));
            for _ in 0..8 {
                let Some(operation) = next_operation(&m) else {
                    break;
                };
                m = operation.apply(m).unwrap();
            }
            assert!(next_operation(&m).is_none());
            assert_eq!(m[0][0], Q::ONE);
            assert_eq!(m[0][1], Q::ZERO);
            assert_eq!(m[1][0], Q::ZERO);
            assert_eq!(m[1][1], Q::ONE);
        }
    }

    #[test]
    fn scalar_hints_and_answers_stay_hidden_until_requested() {
        assert!(scalar_matches("2/6", "1/3"));
        assert!(!scalar_matches("0.33333", "1/3"));
        assert!(!scalar_matches("x=1;1/3", "1/3"));
        let mut out = Vec::new();
        scalar_lesson(
            &mut &b"hint\nhint\nquit\n"[..],
            &mut out,
            exercise("calculus", &mut Generator(42), Locale::English).unwrap(),
            Locale::English,
        )
        .unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("Hint 1:") && out.contains("Hint 2:"));
        assert!(!out.contains("Hint 3:") && !out.contains("Solution:"));
    }
}
