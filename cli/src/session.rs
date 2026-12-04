use crate::language::{russian, tr};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAX_SOURCE: usize = 1024 * 1024;
const HEADER: &str = "# kalker-session-v1\n";
const STEP: &str = "# kalker-step-v1 ";

/// Persist explicit successful input, never start-up files, terminal history or failed input.
#[derive(Clone, Default)]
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
        let mut file = create_private(&path).map_err(|error| {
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
        Self::read_path(&session_path(name)?)
    }

    fn read_path(path: &Path) -> Result<Self, String> {
        ensure_regular(path)?;
        let source = read_source(path)?;
        let source = source.strip_prefix(HEADER).ok_or(tr(
            "Not a saved Kalker session.",
            "Это не сохранённая сессия Kalker.",
        ))?;
        Ok(Self {
            source: source.into(),
            overflow: false,
        })
    }

    pub(crate) fn autosave(&self, profile: Option<&str>) -> Result<(), String> {
        if self.overflow {
            return Err(tr(
                "Session exceeds the 1 MiB replay limit.",
                "Размер сессии превышает предел в 1 МиБ.",
            )
            .into());
        }
        let path = recovery_path(profile)?;
        atomic_write(&path, format!("{HEADER}{}", self.source).as_bytes())
    }

    pub(crate) fn recover(profile: Option<&str>) -> Result<Self, String> {
        Self::read_path(&recovery_path(profile)?)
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
    let dir = crate::distribution::config_dir().ok_or(tr(
        "Cannot find the Kalker configuration directory.",
        "Не удалось найти папку настроек Kalker.",
    ))?;
    Ok(dir.join("sessions").join(format!("{name}.kalker")))
}

fn sessions_dir() -> Result<PathBuf, String> {
    Ok(crate::distribution::config_dir()
        .ok_or(tr(
            "Cannot find the Kalker configuration directory.",
            "Не удалось найти папку настроек Kalker.",
        ))?
        .join("sessions"))
}

fn recovery_path(profile: Option<&str>) -> Result<PathBuf, String> {
    let name = match profile {
        Some(name) if crate::config::profile_name(name) => {
            format!(".recovery-profile-{name}.kalker")
        }
        Some(_) => return Err(tr("Invalid profile name.", "Недопустимое имя профиля.").into()),
        None => ".recovery.kalker".into(),
    };
    Ok(sessions_dir()?.join(name))
}

pub(crate) fn has_recovery(profile: Option<&str>) -> bool {
    recovery_path(profile).is_ok_and(|path| {
        path.symlink_metadata()
            .is_ok_and(|metadata| metadata.is_file())
    })
}

pub(crate) fn discard_recovery(profile: Option<&str>) -> Result<(), String> {
    let path = recovery_path(profile)?;
    ensure_regular(&path)?;
    fs::remove_file(path).map_err(|error| error.to_string())
}

fn ensure_regular(path: &Path) -> Result<(), String> {
    let metadata = path
        .symlink_metadata()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!(
            "{}: {}",
            path.display(),
            tr("not a regular file", "не обычный файл")
        ));
    }
    Ok(())
}

pub(crate) fn list() -> Result<Vec<(String, String)>, String> {
    let directory = sessions_dir()?;
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let mut list = Vec::new();
    for entry in entries.take(10_001) {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("kalker") {
            continue;
        }
        let Some(name) = path
            .file_stem()
            .and_then(|name| name.to_str())
            .filter(|name| crate::config::profile_name(name))
        else {
            continue;
        };
        if !entry
            .file_type()
            .map_err(|error| error.to_string())?
            .is_file()
        {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok();
        list.push((name.to_owned(), modified));
        if list.len() >= 10_000 {
            break;
        }
    }
    list.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(list
        .into_iter()
        .map(|(name, time)| (name, time.map_or_else(|| "-".into(), utc_label)))
        .collect())
}

pub(crate) fn rename(from: &str, to: &str) -> Result<(), String> {
    let from = session_path(from)?;
    let to = session_path(to)?;
    ensure_regular(&from)?;
    // A hard link is atomic and keeps the original modification time. On
    // portable filesystems without links, reserve a new name before copying.
    if let Err(error) = fs::hard_link(&from, &to) {
        if error.kind() == io::ErrorKind::AlreadyExists {
            return Err(format!("{}: {error}", to.display()));
        }
        let source = read_source(&from)?;
        let mut destination =
            create_private(&to).map_err(|error| format!("{}: {error}", to.display()))?;
        if let Err(error) = destination
            .write_all(source.as_bytes())
            .and_then(|_| destination.sync_all())
        {
            drop(destination);
            let _ = fs::remove_file(&to);
            return Err(format!("{}: {error}", to.display()));
        }
    }
    if let Err(error) = fs::remove_file(&from) {
        let _ = fs::remove_file(&to);
        return Err(format!("{}: {error}", from.display()));
    }
    Ok(())
}

pub(crate) fn delete(name: &str) -> Result<(), String> {
    let path = session_path(name)?;
    ensure_regular(&path)?;
    fs::remove_file(path).map_err(|error| error.to_string())
}

fn create_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .ok_or(tr("Missing directory.", "Не указана папка."))?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    for _ in 0..16 {
        let token = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".kalker-write-{}-{token}", std::process::id()));
        let mut file = match create_private(&temp) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.to_string()),
        };
        let persisted = file.write_all(bytes).and_then(|_| file.sync_all());
        drop(file);
        if let Err(error) = persisted.and_then(|_| fs::rename(&temp, path)) {
            let _ = fs::remove_file(&temp);
            return Err(format!("{}: {error}", path.display()));
        }
        #[cfg(unix)]
        {
            // The replacement is visible atomically; persist directory metadata
            // when the filesystem supports syncing a directory.
            let _ = File::open(parent).and_then(|directory| directory.sync_all());
        }
        return Ok(());
    }
    Err(tr(
        "Could not allocate a temporary file.",
        "Не удалось создать временный файл.",
    )
    .into())
}

fn utc_label(time: std::time::SystemTime) -> String {
    use std::time::UNIX_EPOCH;
    let seconds = match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_secs() as i128,
        Err(error) => {
            -(error.duration().as_secs() as i128) - i128::from(error.duration().subsec_nanos() != 0)
        }
    };
    let day = seconds.div_euclid(86400) + 719468;
    let era = day.div_euclid(146097);
    let doe = day.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let date = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i128::from(month <= 2);
    let hour = seconds.rem_euclid(86400) / 3600;
    let minute = seconds.rem_euclid(3600) / 60;
    format!("{year:04}-{month:02}-{date:02} {hour:02}:{minute:02} UTC")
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
