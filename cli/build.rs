use std::{env, process::Command};

fn main() {
    println!("cargo:rerun-if-env-changed=KALKER_RELEASE_TAG");
    println!("cargo:rerun-if-env-changed=KALKER_RELEASE_CHANNEL");
    println!("cargo:rerun-if-env-changed=KALKER_BUILD_COMMIT");
    println!("cargo:rerun-if-changed=src/distribution/kalker-install.ps1");
    println!(
        "cargo:rustc-env=KALKER_BUILD_PROFILE={}",
        env::var("PROFILE").unwrap_or_else(|_| "unknown".into())
    );

    // Resolve the current revision when available; release CI supplies the
    // checkout commit explicitly. No git command modifies or contacts a repo.
    let commit = env::var("KALKER_BUILD_COMMIT").ok().or_else(|| {
        let output = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    });
    if let Some(commit) =
        commit.filter(|commit| commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        println!("cargo:rustc-env=KALKER_BUILD_COMMIT={commit}");
    }
    // Allow ordinary git checkouts to refresh version metadata on commits.
    if let Ok(output) = Command::new("git")
        .args(["rev-parse", "--git-path", "HEAD"])
        .output()
    {
        if output.status.success() {
            println!(
                "cargo:rerun-if-changed={}",
                String::from_utf8_lossy(&output.stdout).trim()
            );
        }
    }
    if let Ok(output) = Command::new("git")
        .args(["symbolic-ref", "-q", "HEAD"])
        .output()
    {
        if output.status.success() {
            let reference = String::from_utf8_lossy(&output.stdout);
            if let Ok(path) = Command::new("git")
                .args(["rev-parse", "--git-path", reference.trim()])
                .output()
            {
                if path.status.success() {
                    println!(
                        "cargo:rerun-if-changed={}",
                        String::from_utf8_lossy(&path.stdout).trim()
                    );
                }
            }
        }
    }

    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("kalker.ico");
        res.compile().unwrap();
    }
}
