use std::{
    env,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

static FORCE_PORTABLE: AtomicBool = AtomicBool::new(false);

#[derive(Debug, PartialEq, Eq)]
enum Portable {
    Normal,
    Enabled,
}

fn select_mode(flag: bool, value: Option<&str>, marker: bool) -> Result<Portable, &'static str> {
    if flag {
        return Ok(Portable::Enabled);
    }
    match value {
        Some("1" | "true") => Ok(Portable::Enabled),
        Some("0" | "false") => Ok(Portable::Normal),
        None if marker => Ok(Portable::Enabled),
        None => Ok(Portable::Normal),
        Some(_) => Err("KALKER_PORTABLE must be 1, 0, true, or false."),
    }
}

fn executable_dir() -> Option<PathBuf> {
    env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(ToOwned::to_owned))
}

pub(crate) fn configure_portable(flag: bool) -> Result<(), String> {
    let value = match env::var("KALKER_PORTABLE") {
        Ok(value) => Some(value),
        Err(env::VarError::NotPresent) => None,
        Err(_) => return Err("KALKER_PORTABLE must be valid text.".into()),
    };
    let marker = executable_dir().is_some_and(|path| path.join("kalker.portable").is_file());
    let portable = select_mode(flag, value.as_deref(), marker).map_err(str::to_owned)?;
    if portable == Portable::Enabled && executable_dir().is_none() {
        return Err(
            "Unable to find the calculator executable's directory for portable mode.".into(),
        );
    }
    FORCE_PORTABLE.store(portable == Portable::Enabled, Ordering::Relaxed);
    Ok(())
}

pub(crate) fn config_dir() -> Option<PathBuf> {
    if FORCE_PORTABLE.load(Ordering::Relaxed) {
        executable_dir().map(|path| path.join("kalker-data").join("config"))
    } else {
        dirs::config_dir().map(|path| path.join("kalker"))
    }
}

pub(crate) fn history_dir() -> Option<PathBuf> {
    if FORCE_PORTABLE.load(Ordering::Relaxed) {
        executable_dir().map(|path| path.join("kalker-data").join("cache"))
    } else {
        dirs::cache_dir().map(|path| path.join("kalker"))
    }
}

pub(crate) fn print_doctor() {
    fn show(label: &str, path: Option<PathBuf>) {
        match path {
            Some(path) => println!("{label}: {}", path.display()),
            None => println!("{label}: unavailable"),
        }
    }

    print_version();
    println!("Platform: {} ({})", env::consts::OS, env::consts::ARCH);
    println!("Precision: MPFR; some specialized functions use double precision");
    println!(
        "Portable: {}",
        if FORCE_PORTABLE.load(Ordering::Relaxed) {
            "yes"
        } else {
            "no"
        }
    );
    show("Executable", env::current_exe().ok());
    show("Config directory", config_dir());
    show("History directory", history_dir());
    let candidates: Vec<_> = env::var_os("PATH")
        .map(|path| {
            env::split_paths(&path)
                .filter_map(|directory| {
                    let candidate = directory.join(if cfg!(windows) {
                        "kalker.exe"
                    } else {
                        "kalker"
                    });
                    candidate.is_file().then_some(candidate)
                })
                .collect()
        })
        .unwrap_or_default();
    if candidates.is_empty() {
        println!("PATH: no Kalker executable found.");
    } else {
        for (index, candidate) in candidates.iter().enumerate() {
            println!("PATH [{}]: {}", index + 1, candidate.display());
        }
        if candidates.len() > 1 {
            println!("PATH warning: multiple matches; the first listed takes precedence.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{select_mode, Portable::*};

    #[test]
    fn portable_precedence_and_validation() {
        assert_eq!(select_mode(true, Some("0"), false), Ok(Enabled));
        assert_eq!(select_mode(false, Some("0"), true), Ok(Normal));
        assert_eq!(select_mode(false, None, true), Ok(Enabled));
        assert_eq!(select_mode(false, None, false), Ok(Normal));
        assert!(select_mode(false, Some("random"), false).is_err());
    }
}

fn print_version() {
    println!(
        "kalker {} (commit: {}; build: {}; channel: {})",
        option_env!("KALKER_RELEASE_TAG")
            .filter(|tag| !tag.is_empty())
            .unwrap_or(env!("CARGO_PKG_VERSION")),
        option_env!("KALKER_BUILD_COMMIT").unwrap_or("unknown"),
        env!("KALKER_BUILD_PROFILE"),
        option_env!("KALKER_RELEASE_CHANNEL").unwrap_or("development"),
    );
}

/// Exact management commands; normal calculator input remains with the parser.
pub(crate) fn command(args: &[String]) -> Option<Result<(), String>> {
    let args = if args
        .first()
        .is_some_and(|argument| argument == "--portable")
    {
        &args[1..]
    } else {
        args
    };
    match args.first().map(String::as_str) {
        Some("--version" | "-V" | "-v") if args.len() == 1 => {
            print_version();
            Some(Ok(()))
        }
        Some("doctor") if args.len() == 1 => {
            print_doctor();
            Some(Ok(()))
        }
        Some("update") if args.len() == 1 => Some(stage_maintenance("Update", &[])),
        Some("update") if args.get(1).is_some_and(|argument| argument == "--channel") => {
            if args.len() == 3 && matches!(args[2].as_str(), "stable" | "experimental") {
                Some(stage_maintenance("Update", &args[1..]))
            } else {
                Some(Err("Use kalker update --channel stable or --channel experimental.".into()))
            }
        }
        Some("update") if args.len() == 4 => Some(stage_maintenance("Update", &args[1..])),
        Some("update") => Some(Err("Usage: kalker update [--channel stable|experimental], or kalker update <local-artifact.exe> <version> <trusted-sha256>.".into())),
        Some("rollback") if args.len() == 1 => Some(stage_maintenance("Rollback", &[])),
        _ => None,
    }
}

#[cfg(not(windows))]
fn stage_maintenance(_: &str, _: &[String]) -> Result<(), String> {
    Err("This is not a Windows managed installation. Update or roll back with the package manager used to install Kalker.".into())
}

#[cfg(windows)]
fn encode_powershell(script: &str) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<_> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut encoded = String::new();
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        encoded.push(ALPHABET[(first >> 2) as usize] as char);
        encoded.push(ALPHABET[(((first & 3) << 4) | (second >> 4)) as usize] as char);
        encoded.push(if chunk.len() > 1 {
            ALPHABET[(((second & 15) << 2) | (third >> 6)) as usize] as char
        } else {
            '='
        });
        encoded.push(if chunk.len() > 2 {
            ALPHABET[(third & 63) as usize] as char
        } else {
            '='
        });
    }
    encoded
}

#[cfg(windows)]
fn stage_maintenance(action: &str, args: &[String]) -> Result<(), String> {
    use std::process::Command;

    let dir = executable_dir().ok_or("Could not locate current executable.")?;
    let root = dir
        .parent()
        .ok_or("Could not locate managed installation.")?;
    if dir.file_name().and_then(|name| name.to_str()) != Some("bin")
        || !root.join("revisions").is_dir()
    {
        return Err("Not a managed installation. Use the supported PowerShell installer or your original package manager.".into());
    }
    // Script source is compiled into this binary. User values enter exclusively
    // through environment variables, never interpolated into script source.
    let script = r#"$ErrorActionPreference = 'Stop'
try {
  $owner = [int]$env:KALKER_MAINTENANCE_PID
  $running = Get-Process -Id $owner -ErrorAction SilentlyContinue
  if ($running -and -not $running.WaitForExit(45000)) {
    throw 'The calculator did not exit; no executable was replaced.'
  }
  $options = @{Action = $env:KALKER_MAINTENANCE_ACTION; InstallDir = $env:KALKER_MAINTENANCE_ROOT}
  if ($options.Action -eq 'Update') {
    if ($env:KALKER_MAINTENANCE_CHANNEL) {
      $options.Channel = $env:KALKER_MAINTENANCE_CHANNEL
      $options.VerifiedReleaseFetcher = [ScriptBlock]::Create($env:KALKER_BUNDLED_FETCHER)
    } else {
      $options.Artifact = $env:KALKER_MAINTENANCE_ARTIFACT
      $options.Version = $env:KALKER_MAINTENANCE_VERSION
      $options.ExpectedSha256 = $env:KALKER_MAINTENANCE_SHA256
    }
  }
  $installer = [ScriptBlock]::Create($env:KALKER_BUNDLED_INSTALLER)
  & $installer @options
} catch {
  [Console]::Error.WriteLine($_.Exception.Message)
  exit 1
}"#;
    let windows = env::var_os("SystemRoot").ok_or("SystemRoot is not set.")?;
    let powershell = PathBuf::from(windows).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut process = Command::new(powershell);
    process
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
        ])
        .arg(encode_powershell(script))
        .env(
            "KALKER_BUNDLED_INSTALLER",
            include_str!("distribution/kalker-install.ps1"),
        )
        .env_remove("KALKER_MAINTENANCE_CHANNEL")
        .env("KALKER_MAINTENANCE_PID", std::process::id().to_string())
        .env("KALKER_MAINTENANCE_ACTION", action)
        .env("KALKER_MAINTENANCE_ROOT", root);
    if action == "Update" && (args.is_empty() || args[0] == "--channel") {
        let channel = args.get(1).map(String::as_str).unwrap_or_else(|| {
            if option_env!("KALKER_RELEASE_CHANNEL") == Some("experimental") {
                "experimental"
            } else {
                "stable"
            }
        });
        process.env("KALKER_MAINTENANCE_CHANNEL", channel).env(
            "KALKER_BUNDLED_FETCHER",
            include_str!("distribution/fetch-release.ps1"),
        );
    } else if action == "Update" {
        let artifact = std::path::absolute(&args[0])
            .map_err(|error| format!("Cannot read local artifact: {error}"))?;
        if args[2].len() != 64 || !args[2].bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("Expected a 64-digit trusted SHA-256.".into());
        }
        process
            .env("KALKER_MAINTENANCE_ARTIFACT", artifact)
            .env("KALKER_MAINTENANCE_VERSION", &args[1])
            .env("KALKER_MAINTENANCE_SHA256", &args[2]);
    }
    process
        .spawn()
        .map_err(|error| format!("Cannot launch the bundled updater: {error}"))?;
    println!("{action} requested. The updater runs after this executable exits; this message is not a success confirmation.");
    Ok(())
}
