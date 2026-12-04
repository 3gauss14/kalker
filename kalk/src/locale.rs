//! Locales affect only human-readable text. Evaluator syntax is shared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locale {
    #[default]
    English,
    Russian,
}

impl Locale {
    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag
            .trim()
            .split(['-', '_', '.', '@'])
            .next()?
            .to_ascii_lowercase()
            .as_str()
        {
            "en" | "c" | "posix" => Some(Self::English),
            "ru" => Some(Self::Russian),
            _ => None,
        }
    }

    pub fn text<'a>(self, en: &'a str, ru: &'a str) -> &'a str {
        match self {
            Self::English => en,
            Self::Russian => ru,
        }
    }

    pub fn tag(self) -> &'static str {
        self.text("en", "ru")
    }
}

/// Some algorithm diagnostics still carry English detail text. Translate known
/// details; preserve an unknown detail rather than hiding information.
pub fn detail_ru(message: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    lazy_static::lazy_static! {
        static ref DETAILS: std::collections::HashMap<&'static str, &'static str> =
            include_str!("help/diagnostics.ru.tsv").lines()
                .filter_map(|line| line.split_once('\t')).collect();
    }
    if let Some(localized) = DETAILS.get(message) {
        return Cow::Borrowed(localized);
    }
    if let Some(n) = message.strip_prefix("vector of length ") {
        return Cow::Owned(format!("вектор длины {n}"));
    }
    if let Some(n) = message.strip_suffix(" matrix") {
        if n.contains('×') {
            return Cow::Owned(format!("матрица {n}"));
        }
    }
    for (en, ru) in [
        (
            "expected an integer between 1 and ",
            "Требуется целое число от 1 до ",
        ),
        (
            "a quadrature order from 1 to ",
            "порядок квадратуры от 1 до ",
        ),
        (
            "contourint expects 4 or 5 arguments, got ",
            "Для contourint требуется 4 или 5 аргументов. Передано: ",
        ),
    ] {
        if let Some(n) = message
            .strip_prefix(en)
            .filter(|n| n.parse::<u32>().is_ok())
        {
            return Cow::Owned(format!("{ru}{n}"));
        }
    }
    for (en, ru) in [
        ("right-hand side ", "Правая часть"),
        ("candidate solution ", "Проверяемое решение"),
    ] {
        if let Some(rest) = message.strip_prefix(en) {
            if rest == "must be a vector or one-column matrix" {
                return Cow::Owned(format!("{ru}: требуется вектор или матрица-столбец."));
            }
            if let Some(size) = rest
                .strip_prefix("length must equal ")
                .and_then(|r| r.strip_suffix(" for this matrix"))
                .filter(|n| n.parse::<usize>().is_ok())
            {
                return Cow::Owned(format!(
                    "{ru}: для этой матрицы длина должна равняться {size}."
                ));
            }
        }
    }
    Cow::Borrowed(message)
}

pub fn suggestion(locale: Locale, name: &str) -> String {
    if locale == Locale::Russian {
        format!("Возможно, имелось в виду `{name}`. Попробуй `help {name}`.")
    } else {
        format!("Did you mean `{name}`? Try `help {name}`.")
    }
}
