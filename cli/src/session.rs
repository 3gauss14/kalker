use crate::language::{russian, tr};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_SOURCE: usize = 1024 * 1024;
const HEADER: &str = "# kalker-session-v1\n";
const STEP: &str = "# kalker-step-v1 ";

/// Persist explicit successful input, never start-up files, terminal history or failed input.
#[derive(Default)]
pub struct Session {
    source: String,
    overflow: bool,
}

impl Session {
    pub fn remember(&mut self, input: &str, precision: u32) {
        if self.overflow || input.trim().is_empty() {
            return;
        }
        let input = uncomment(input);
        let prefix = format!("{STEP}{precision}\n");
        if self
            .source
            .len()
            .saturating_add(input.len())
            .saturating_add(prefix.len() + 1)
            > MAX_SOURCE - HEADER.len()
        {
            self.overflow = true;
            return;
        }
        self.source.push_str(&prefix);
        self.source.push_str(&input);
        self.source.push('\n');
    }

    pub fn save(&self, name: &str) -> Result<(), String> {
        if self.overflow {
            return Err(tr(
                "Session exceeds the 1 MiB replay limit.",
                "Размер сессии превышает предел в 1 МиБ.",
            )
            .into());
        }
        let path = session_path(name)?;
        fs::create_dir_all(path.parent().ok_or(tr(
            "Invalid session directory.",
            "Недопустимая папка для сессий.",
        ))?)
        .map_err(|error| error.to_string())?;
        // Never overwrite an existing session without an explicit new name.
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| {
                if russian() {
                    format!("{name}: {error} (для новой версии выбери другое имя)")
                } else {
                    format!("{name}: {error} (choose a new name to save a revision)")
                }
            })?;
        if let Err(error) = file
            .write_all(HEADER.as_bytes())
            .and_then(|_| file.write_all(self.source.as_bytes()))
            .and_then(|_| file.sync_all())
        {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(error.to_string());
        }
        Ok(())
    }

    pub fn read(name: &str) -> Result<Self, String> {
        let path = session_path(name)?;
        let source = read_source(&path)?;
        let source = source.strip_prefix(HEADER).ok_or(tr(
            "Not a saved Kalker session.",
            "Это не сохранённая сессия Kalker.",
        ))?;
        Ok(Self {
            source: source.into(),
            overflow: false,
        })
    }

    pub fn chunks(&self) -> impl Iterator<Item = Result<(u32, &str), &'static str>> {
        self.source
            .split(STEP)
            .filter(|chunk| !chunk.is_empty())
            .map(|chunk| {
                let (precision, input) = chunk.split_once('\n').ok_or(tr(
                    "Malformed saved session.",
                    "Некорректный формат сохранённой сессии.",
                ))?;
                let precision = precision
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..=1_000_000).contains(n))
                    .ok_or(tr(
                        "Invalid precision in saved session.",
                        "Недопустимая точность в сохранённой сессии.",
                    ))?;
                Ok((precision, input.trim_end()))
            })
    }
}

fn session_path(name: &str) -> Result<PathBuf, String> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        return Err(tr(
            "Session names may contain 1–64 letters, digits, hyphens or underscores.",
            "Имя сессии: от 1 до 64 латинских букв, цифр, дефисов или подчёркиваний.",
        )
        .into());
    }
    let dir = dirs::config_dir().ok_or(tr(
        "Cannot find the Kalker configuration directory.",
        "Не удалось найти папку настроек Kalker.",
    ))?;
    Ok(dir
        .join("kalker")
        .join("sessions")
        .join(format!("{name}.kalker")))
}

pub fn read_source(path: &Path) -> Result<String, String> {
    let mut source = String::new();
    File::open(path)
        .and_then(|f| f.take((MAX_SOURCE + 1) as u64).read_to_string(&mut source))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if source.len() > MAX_SOURCE {
        return Err(format!(
            "{}: {}",
            path.display(),
            tr("file exceeds 1 MiB", "файл больше 1 МиБ")
        ));
    }
    Ok(source)
}

pub fn uncomment(source: &str) -> String {
    source
        .lines()
        .map(|line| line.split_once('#').map_or(line, |(before, _)| before))
        .collect::<Vec<_>>()
        .join("\n")
}
