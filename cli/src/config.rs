use crate::{language::tr, output::Style};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub(crate) struct Settings {
    pub(crate) language: Option<String>,
    pub(crate) base: Option<u8>,
    pub(crate) angle_unit: Option<String>,
    pub(crate) precision: Option<u32>,
    pub(crate) digits: Option<u32>,
    pub(crate) timeout_ms: Option<u32>,
    pub(crate) max_recursion_depth: Option<u32>,
    pub(crate) format: Option<String>,
    pub(crate) display_digits: Option<String>,
    pub(crate) scientific_mode: Option<String>,
    pub(crate) no_leading_equal: Option<bool>,
    pub(crate) history_size: Option<usize>,
    pub(crate) history_save: Option<bool>,
    pub(crate) autosave: Option<bool>,
    pub(crate) prompt: Option<String>,
}

impl Settings {
    pub(crate) fn overlay(&self, override_: &Self) -> Self {
        macro_rules! field {
            ($name:ident) => {
                override_.$name.clone().or_else(|| self.$name.clone())
            };
        }
        let no_precision_override = override_.precision.is_none() && override_.digits.is_none();
        Self {
            language: field!(language),
            base: field!(base),
            angle_unit: field!(angle_unit),
            precision: if no_precision_override {
                self.precision
            } else {
                override_.precision
            },
            digits: if no_precision_override {
                self.digits
            } else {
                override_.digits
            },
            timeout_ms: field!(timeout_ms),
            max_recursion_depth: field!(max_recursion_depth),
            format: field!(format),
            display_digits: field!(display_digits),
            scientific_mode: field!(scientific_mode),
            no_leading_equal: field!(no_leading_equal),
            history_size: field!(history_size),
            history_save: field!(history_save),
            autosave: field!(autosave),
            prompt: field!(prompt),
        }
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), &'static str> {
        fn invalid_integer(min: u32, max: u32, value: &str) -> Result<u32, &'static str> {
            let error = tr(
                "invalid or out-of-range integer",
                "целое число вне допустимого диапазона",
            );
            let unsigned = value.strip_prefix('+').unwrap_or(value);
            let groups: Vec<_> = unsigned.split('_').collect();
            if groups
                .iter()
                .any(|part| part.is_empty() || !part.bytes().all(|c| c.is_ascii_digit()))
                || unsigned.len() > 1 && unsigned.starts_with('0')
            {
                return Err(error);
            }
            groups
                .concat()
                .parse::<u32>()
                .ok()
                .filter(|n| (min..=max).contains(n))
                .ok_or(error)
        }
        fn boolean(value: &str) -> Result<bool, &'static str> {
            match value {
                "true" => Ok(true),
                "false" => Ok(false),
                _ => Err(tr("expected true or false", "ожидается true или false")),
            }
        }
        let invalid = || tr("invalid string value", "недопустимое текстовое значение");
        match key {
            "language" => {
                let value = string(value)?;
                if kalk::locale::Locale::from_tag(&value).is_none() {
                    return Err(invalid());
                }
                self.language = Some(value);
            }
            "angle_unit" => {
                let value = string(value)?;
                if !matches!(value.as_str(), "rad" | "deg") {
                    return Err(invalid());
                }
                self.angle_unit = Some(value);
            }
            "format" => {
                let value = string(value)?;
                if Style::parse(&value).is_none() {
                    return Err(invalid());
                }
                self.format = Some(value);
            }
            "display_digits" => {
                self.display_digits = Some(if value.starts_with(['"', '\'']) {
                    let value = string(value)?;
                    if value != "auto" {
                        return Err(invalid());
                    }
                    value
                } else {
                    invalid_integer(1, 100_000, value)?.to_string()
                })
            }
            "scientific_mode" => {
                let value = string(value)?;
                if !matches!(value.as_str(), "normal" | "eng") {
                    return Err(invalid());
                }
                self.scientific_mode = Some(value);
            }
            "prompt" => {
                let value = string(value)?;
                if value.chars().count() > 80 || value.chars().any(char::is_control) {
                    return Err(invalid());
                }
                self.prompt = Some(value);
            }
            "base" => self.base = Some(invalid_integer(2, 36, value)? as u8),
            "precision" => self.precision = Some(invalid_integer(1, 1_000_000, value)?),
            "digits" => self.digits = Some(invalid_integer(1, 301_029, value)?),
            "timeout_ms" => self.timeout_ms = Some(invalid_integer(0, u32::MAX, value)?),
            "max_recursion_depth" => {
                self.max_recursion_depth = Some(invalid_integer(1, 100_000, value)?)
            }
            "history_size" => self.history_size = Some(invalid_integer(0, 10_000, value)? as usize),
            "history_save" => self.history_save = Some(boolean(value)?),
            "autosave" => self.autosave = Some(boolean(value)?),
            "no_leading_equal" => self.no_leading_equal = Some(boolean(value)?),
            _ => {
                return Err(tr(
                    "unknown configuration key",
                    "неизвестный параметр настройки",
                ))
            }
        }
        if self.precision.is_some() && self.digits.is_some() {
            return Err(tr(
                "use precision or digits, not both",
                "укажи precision или digits, но не оба",
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct Config {
    pub(crate) defaults: Settings,
    pub(crate) profiles: BTreeMap<String, Settings>,
    pub(crate) default_profile: Option<String>,
    pub(crate) abbreviations: BTreeMap<String, String>,
}

impl Config {
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let source = crate::session::read_source(path)?;
        Self::parse(&source).map_err(|error| format!("{}: {error}", path.display()))
    }

    pub(crate) fn select(&self, name: Option<&str>) -> Result<Settings, String> {
        match name {
            None => Ok(self.defaults.clone()),
            Some(name) => self
                .profiles
                .get(name)
                .map(|p| self.defaults.overlay(p))
                .ok_or_else(|| {
                    format!("{} {name}", tr("Unknown profile:", "Неизвестный профиль:"))
                }),
        }
    }

    fn parse(source: &str) -> Result<Self, String> {
        let mut config = Self::default();
        let mut section: Option<String> = None;
        let mut keys = BTreeSet::new();
        for (index, line) in source.lines().enumerate() {
            let error =
                |message: &str| format!("{}:{}: {message}", tr("line", "строка"), index + 1);
            let line = before_comment(line).map_err(error)?.trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') {
                if line == "[abbreviations]" {
                    if section.as_deref() == Some(".abbreviations")
                        || !keys.insert((Some(".abbreviations".into()), ""))
                    {
                        return Err(error(tr(
                            "duplicate abbreviations table",
                            "повторная таблица сокращений",
                        )));
                    }
                    section = Some(".abbreviations".into());
                    continue;
                }
                let name = line
                    .strip_prefix("[profiles.")
                    .and_then(|line| line.strip_suffix(']'))
                    .filter(|name| profile_name(name))
                    .ok_or_else(|| {
                        error(tr("expected [profiles.NAME]", "ожидается [profiles.NAME]"))
                    })?;
                if config
                    .profiles
                    .insert(name.into(), Settings::default())
                    .is_some()
                {
                    return Err(error(tr(
                        "duplicate profile table",
                        "повторная таблица профиля",
                    )));
                }
                section = Some(name.into());
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| error(tr("expected key = value", "ожидается key = value")))?;
            let (key, value) = (key.trim(), value.trim());
            if !keys.insert((section.clone(), key)) {
                return Err(error(tr("duplicate key", "повторный параметр")));
            }
            if section.as_deref() == Some(".abbreviations") {
                let expansion = string(value).map_err(error)?;
                if !valid_abbreviation(key, &expansion) || config.abbreviations.len() >= 256 {
                    return Err(error(tr(
                        "invalid abbreviation, or more than 256 abbreviations",
                        "недопустимое сокращение или больше 256 сокращений",
                    )));
                }
                config.abbreviations.insert(key.into(), expansion);
            } else if section.is_none() && key == "default_profile" {
                let name = string(value).map_err(error)?;
                if !profile_name(&name) {
                    return Err(error(tr(
                        "invalid profile name",
                        "недопустимое имя профиля",
                    )));
                }
                config.default_profile = Some(name);
            } else {
                let settings = match &section {
                    Some(name) => config.profiles.get_mut(name).unwrap(),
                    None => &mut config.defaults,
                };
                settings
                    .set(key, value)
                    .map_err(|message| error(&format!("{key}: {message}")))?;
            }
        }
        if config
            .default_profile
            .as_ref()
            .is_some_and(|name| !config.profiles.contains_key(name))
        {
            return Err(tr(
                "default_profile names an undefined profile",
                "в default_profile указан неизвестный профиль",
            )
            .into());
        }
        Ok(config)
    }
}

pub(crate) fn profile_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

pub(crate) fn valid_abbreviation(name: &str, expansion: &str) -> bool {
    profile_name(name)
        && !name.contains('-')
        && name
            .as_bytes()
            .first()
            .is_some_and(|c| c.is_ascii_alphabetic())
        && (1..=1024).contains(&expansion.len())
        && !expansion.chars().any(char::is_control)
}

fn before_comment(line: &str) -> Result<&str, &'static str> {
    let (mut quote, mut escape) = (None, false);
    for (index, c) in line.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        match quote {
            Some('"') if c == '\\' => escape = true,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if matches!(c, '"' | '\'') => quote = Some(c),
            None if c == '#' => return Ok(&line[..index]),
            None => {}
        }
    }
    if quote.is_some() {
        Err(tr("unterminated string", "незакрытая кавычка"))
    } else {
        Ok(line)
    }
}

fn string(value: &str) -> Result<String, &'static str> {
    let invalid = || {
        tr(
            "expected a single-line quoted TOML string",
            "ожидается строка TOML в кавычках",
        )
    };
    let mut chars = value.chars();
    let quote = chars
        .next()
        .filter(|&c| matches!(c, '"' | '\''))
        .ok_or_else(invalid)?;
    let mut text = String::new();
    while let Some(c) = chars.next() {
        if c == quote {
            return if chars.next().is_none() {
                Ok(text)
            } else {
                Err(invalid())
            };
        }
        if c.is_control() && c != '\t' {
            return Err(invalid());
        }
        if c == '\\' && quote == '"' {
            text.push(match chars.next().ok_or_else(invalid)? {
                '"' => '"',
                '\\' => '\\',
                't' => '\t',
                'n' => '\n',
                'r' => '\r',
                'b' => '\u{8}',
                'f' => '\u{c}',
                kind @ ('u' | 'U') => {
                    let count = if kind == 'u' { 4 } else { 8 };
                    let hex: String = chars.by_ref().take(count).collect();
                    if hex.len() != count {
                        return Err(invalid());
                    }
                    u32::from_str_radix(&hex, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .ok_or_else(invalid)?
                }
                _ => return Err(invalid()),
            });
        } else {
            text.push(c);
        }
    }
    Err(invalid())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toml_profiles_override_only_specified_preferences() {
        let config = Config::parse(
            r#"
             precision = 128
             base = 10
             prompt = "calc # > "
             default_profile = 'science'
             [profiles.science]
             digits = 21
             timeout_ms = 9_000
             history_save = false
        "#,
        )
        .unwrap();
        let settings = config.select(config.default_profile.as_deref()).unwrap();
        assert_eq!(settings.precision, None);
        assert_eq!(settings.digits, Some(21));
        assert_eq!(settings.base, Some(10));
        assert_eq!(settings.timeout_ms, Some(9000));
        assert_eq!(settings.prompt.as_deref(), Some("calc # > "));
        assert_eq!(settings.history_save, Some(false));
        assert!(config.select(Some("missing")).is_err());
    }
    #[test]
    fn rejects_bad_values_duplicate_and_unknown_keys() {
        for source in [
            "digits = 0",
            "base = 37",
            "history_save = yes",
            "base = 10\nbase = 2",
            "unknown = 1",
            "precision = 64\ndigits = 20",
            "default_profile = 'missing'",
            "[profiles../a]",
            "timeout_ms = 1__0",
            "format = 'bad'",
        ] {
            assert!(Config::parse(source).is_err(), "{}", source);
        }
    }
}

#[derive(Default)]
pub(crate) struct Report {
    rows: BTreeMap<&'static str, (String, String)>,
    pub(crate) path: Option<std::path::PathBuf>,
    pub(crate) profile: Option<String>,
    pub(crate) profiles: Vec<String>,
}

impl Report {
    pub(crate) fn set(&mut self, field: &'static str, value: impl ToString, origin: impl ToString) {
        self.rows
            .insert(field, (value.to_string(), origin.to_string()));
    }

    pub(crate) fn current(&mut self, field: &'static str, value: impl ToString) {
        self.set(field, value, tr("REPL command", "команда REPL"));
    }

    pub(crate) fn render(&self) -> String {
        use std::fmt::Write;
        let mut out = format!(
            "{}: {}",
            tr("Config file", "Файл настроек"),
            self.path.as_deref().map_or_else(
                || tr("(not loaded)", "(не загружен)").into(),
                |p| p.display().to_string()
            )
        );
        let _ = write!(
            out,
            "\n{}: {}",
            tr("Profile", "Профиль"),
            self.profile.as_deref().unwrap_or(tr("(none)", "(нет)"))
        );
        for (field, (value, origin)) in &self.rows {
            let _ = write!(out, "\n{field} = {value} [{origin}]");
        }
        out
    }
}
