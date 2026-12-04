use crate::lexer::TokenKind;

/// Error that occured during parsing or evaluation.
#[derive(Debug, Clone, PartialEq)]
pub enum KalkError {
    CannotIndexByImaginary,
    CannotShiftByImaginary,
    CanOnlyIndexX,
    Expected(String),
    ExpectedDx,
    ExpectedIf,
    ExpectedReal,
    IncompatibleTypesForOperation(String, String, String),
    IncompatibleVectorsMatrixes,
    IncompatibleDimensions(String, String),
    IncorrectAmountOfArguments(usize, String, usize),
    IncorrectAmountOfIndexes(usize, usize),
    ItemOfIndexDoesNotExist(Vec<usize>),
    InconsistentColumnWidths,
    InvalidBase,
    InvalidComprehension(String),
    InvalidNumberLiteral(String),
    InvalidOperator,
    InvalidUnit,
    StackOverflow,
    TimedOut,
    Interrupted,
    VariableReferencesItself,
    PiecewiseConditionsAreFalse,
    EvaluationError(String),
    UnexpectedToken(TokenKind, Option<TokenKind>),
    UnexpectedType(String, Vec<String>),
    UndefinedFn(String),
    UndefinedVar(String),
    UnableToInvert(String),
    UnableToSolveEquation(String),
    UnableToOverrideConstant(String),
    UnableToParseExpression,
    UnrecognizedBase,
    Unknown,
    WasStmt(crate::ast::Stmt),
}

impl std::fmt::Display for KalkError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            KalkError::CannotIndexByImaginary => write!(f, "Cannot index by imaginary numbers."),
            KalkError::CannotShiftByImaginary => write!(f, "Cannot shift by imaginary"),
            KalkError::CanOnlyIndexX => write!(f, "Indexing (getting an item with a specific index) is only possible on vectors and matrices."),
            KalkError::Expected(description) => write!(f, "Expected: {}", description),
            KalkError::ExpectedDx => write!(f, "Expected eg. dx, to specify for which variable the operation is being done to. Example with integration: ∫(0, 1, x dx) or ∫(0, 1, x, dx). You may need to put parenthesis around the expression before dx/dy/du/etc."),
            KalkError::ExpectedIf => write!(f, "Expected 'if', with a condition after it."),
            KalkError::ExpectedReal => write!(f, "Expected a real value but got imaginary."),
            KalkError::IncompatibleTypesForOperation(operation, got1, got2) => write!(f, "Incompatible types for operation '{}': {} and {}.", operation, got1, got2),
            KalkError::IncompatibleDimensions(a, b) => write!(f, "Incompatible dimensions: {a} and {b}."),
            KalkError::IncompatibleVectorsMatrixes => write!(f, "Incompatible vectors/matrixes."),
            KalkError::IncorrectAmountOfArguments(expected, func, got) => write!(
                f,
                "Expected {} arguments for function {}, but got {}.",
                expected, func, got
            ),
            KalkError::IncorrectAmountOfIndexes(expected,  got) => write!(
                f,
                "Expected {} indexes but got {}.",
                expected, got
            ),
            KalkError::ItemOfIndexDoesNotExist(indices) => write!(f, "Item of index ⟦{}⟧ does not exist.", indices.iter().map(|x| x.to_string()).collect::<Vec<String>>().join(", ")),
            KalkError::InconsistentColumnWidths => write!(f, "Inconsistent column widths. Matrix columns must be the same size."),
            KalkError::InvalidBase => write!(f, "Invalid base."),
            KalkError::InvalidComprehension(x) => write!(f, "Invalid comprehension: {}", x),
            KalkError::InvalidNumberLiteral(x) => write!(f, "Invalid number literal: '{}'.", x),
            KalkError::InvalidOperator => write!(f, "Invalid operator."),
            KalkError::InvalidUnit => write!(f, "Invalid unit."),
            KalkError::StackOverflow => write!(f, "Operation recursed too deeply."),
            KalkError::Interrupted => write!(f, "Calculation cancelled."),
            KalkError::TimedOut => write!(f, "Operation took too long."),
            KalkError::VariableReferencesItself => write!(f, "Variable references itself."),
            KalkError::PiecewiseConditionsAreFalse => write!(f, "All the conditions in the piecewise are false."),
            KalkError::EvaluationError(msg) => write!(f, "Evaluation error: {}", msg),
            KalkError::UnexpectedToken(got, expected) => {
                if let Some(expected) = expected {
                    write!(f, "Unexpected token: '{:?}', expected '{:?}'.", got, expected)
                } else {
                    write!(f, "Unexpected token: '{:?}'.", got)
                }
            }
            KalkError::UnexpectedType(got, expected) => {
                write!(f, "Unexpected type. Got {:?} but expected: {:?}.", got, expected.join(", "))
            }
            KalkError::UnableToInvert(msg) => write!(f, "Unable to invert: {}", msg),
            KalkError::UndefinedFn(name) => write!(f, "Undefined function: '{}'.", name),
            KalkError::UndefinedVar(name) => write!(f, "Undefined variable: '{}'.", name),
            KalkError::UnableToParseExpression => write!(f, "Unable to parse expression."),
            KalkError::UnableToSolveEquation(msg) => write!(f, "Unable to solve equation: {}.", msg),
            KalkError::UnableToOverrideConstant(name) => write!(f, "Unable to override constant: '{}'.", name),
            KalkError::UnrecognizedBase => write!(f, "Unrecognized base."),
            KalkError::Unknown | KalkError::WasStmt(_) => write!(f, "Unknown error."),
        }
    }
}

impl KalkError {
    /// Localize a diagnostic without changing the machine-facing Display representation.
    pub fn localized(&self, locale: crate::locale::Locale) -> String {
        if locale == crate::locale::Locale::English {
            return self.to_string();
        }
        let detail = crate::locale::detail_ru;
        match self {
            Self::CannotIndexByImaginary => "Индекс не может быть мнимым числом.".into(),
            Self::CannotShiftByImaginary => "Сдвиг не может быть мнимым числом.".into(),
            Self::CanOnlyIndexX => "По индексу можно обращаться только к векторам и матрицам.".into(),
            Self::Expected(s) => format!("Ожидается: {}.", detail(s)),
            Self::ExpectedDx => "Укажи переменную дифференциалом: например, integrate(0, 1, x, dx). Если нужно, заключи выражение перед dx в скобки.".into(),
            Self::ExpectedIf => "Ожидается if, затем условие.".into(),
            Self::ExpectedReal => "Ожидается действительное число без мнимой части.".into(),
            Self::IncompatibleTypesForOperation(op,a,b) => format!("Несовместимые типы для операции «{}»: {} и {}.", detail(op), detail(a), detail(b)),
            Self::IncompatibleVectorsMatrixes => "Несовместимые размеры векторов или матриц.".into(),
            Self::IncompatibleDimensions(a,b) => format!("Несовместимые размеры: {} и {}.", detail(a), detail(b)),
            Self::IncorrectAmountOfArguments(expected, name, got) => format!("Число аргументов функции {name}: ожидается {expected}, передано {got}."),
            Self::IncorrectAmountOfIndexes(expected, got) => format!("Число индексов: ожидается {expected}, передано {got}."),
            Self::ItemOfIndexDoesNotExist(i) => format!("Элемента с индексом ⟦{}⟧ нет.", i.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")),
            Self::InconsistentColumnWidths => "Все строки матрицы должны иметь одинаковую длину.".into(),
            Self::InvalidBase | Self::UnrecognizedBase => "Недопустимое основание системы счисления.".into(),
            Self::InvalidComprehension(s) => format!("Ошибка генератора вектора: {}.", detail(s)),
            Self::InvalidNumberLiteral(s) => format!("Неверная запись числа: «{s}»."),
            Self::InvalidOperator => "Недопустимый оператор.".into(),
            Self::InvalidUnit => "Недопустимая или несовместимая единица измерения.".into(),
            Self::StackOverflow => "Превышена допустимая глубина рекурсии.".into(),
            Self::TimedOut => "Превышен лимит времени вычисления.".into(),
            Self::Interrupted => "Вычисление отменено.".into(),
            Self::VariableReferencesItself => "Переменная ссылается на саму себя.".into(),
            Self::PiecewiseConditionsAreFalse => "Ни одно условие кусочной функции не выполнено.".into(),
            Self::EvaluationError(s) => format!("Ошибка вычисления: {}", detail(s)),
            Self::UnexpectedToken(got, expected) => {
                let name = |kind: &TokenKind| match kind {
                    TokenKind::Eof => "конец ввода".to_owned(),
                    TokenKind::Newline => "конец строки".to_owned(),
                    TokenKind::Unknown => "неизвестный символ".to_owned(),
                    TokenKind::OpenParenthesis => "(".to_owned(), TokenKind::ClosedParenthesis => ")".to_owned(),
                    TokenKind::OpenBracket => "[".to_owned(), TokenKind::ClosedBracket => "]".to_owned(),
                    TokenKind::OpenBrace => "{".to_owned(), TokenKind::ClosedBrace => "}".to_owned(),
                    TokenKind::Comma => ",".to_owned(), TokenKind::Semicolon => ";".to_owned(),
                    TokenKind::Identifier => "имя".to_owned(), TokenKind::Literal => "число".to_owned(),
                    _ => format!("{kind:?}"),
                };
                match expected {
                    Some(wanted) => format!("Получено «{}», ожидалось «{}».", name(got), name(wanted)),
                    None => format!("Неожиданный токен: «{}».", name(got)),
                }
            }
            Self::UnexpectedType(got,wanted) => format!("Получен тип «{}», ожидалось: {}.", detail(got), wanted.iter().map(|t| detail(t)).collect::<Vec<_>>().join(", ")),
            Self::UndefinedFn(n) => format!("Неизвестная функция: «{n}»."),
            Self::UndefinedVar(n) => format!("Неизвестная переменная: «{n}»."),
            Self::UnableToInvert(s) => format!("Не удалось обратить выражение: {}.", detail(s)),
            Self::UnableToSolveEquation(s) => format!("Не удалось решить уравнение: {}.", detail(s)),
            Self::UnableToOverrideConstant(n) => format!("Нельзя переопределить константу «{n}»."),
            Self::UnableToParseExpression => "Не удалось разобрать выражение.".into(),
            Self::Unknown | Self::WasStmt(_) => "Неизвестная ошибка.".into(),
        }
    }
}

impl KalkError {
    /// Stable error identifier. Human-readable messages, including translations,
    /// are deliberately not the identifier.
    pub fn code(&self) -> &'static str {
        match self {
            Self::CannotIndexByImaginary
            | Self::CanOnlyIndexX
            | Self::IncorrectAmountOfIndexes(..)
            | Self::ItemOfIndexDoesNotExist(_) => "invalid_index",
            Self::CannotShiftByImaginary | Self::InvalidOperator => "invalid_operation",
            Self::Expected(_)
            | Self::ExpectedDx
            | Self::ExpectedIf
            | Self::UnexpectedToken(..)
            | Self::UnableToParseExpression
            | Self::InvalidComprehension(_) => "syntax_error",
            Self::ExpectedReal
            | Self::IncompatibleTypesForOperation(..)
            | Self::UnexpectedType(..) => "type_mismatch",
            Self::IncompatibleDimensions(..)
            | Self::IncompatibleVectorsMatrixes
            | Self::InconsistentColumnWidths => "dimensions_mismatch",
            Self::IncorrectAmountOfArguments(..) => "argument_count",
            Self::InvalidBase | Self::UnrecognizedBase => "invalid_radix",
            Self::InvalidNumberLiteral(_) => "invalid_number",
            Self::InvalidUnit => "invalid_unit",
            Self::StackOverflow => "recursion_limit",
            Self::TimedOut => "timed_out",
            Self::Interrupted => "cancelled",
            Self::VariableReferencesItself => "recursive_definition",
            Self::PiecewiseConditionsAreFalse => "no_matching_piece",
            Self::EvaluationError(_) => "evaluation_error",
            Self::UndefinedFn(_) => "undefined_function",
            Self::UndefinedVar(_) => "undefined_variable",
            Self::UnableToInvert(_) => "inversion_failed",
            Self::UnableToSolveEquation(_) => "solve_failed",
            Self::UnableToOverrideConstant(_) => "reserved_name",
            Self::Unknown | Self::WasStmt(_) => "unknown_error",
        }
    }
}
