# Installing and updating this fork

Use the release page for **3gauss14/kalker**. Releases built on the stable
channel have a tag such as `v2.3.0`; experimental drafts have a tag such as
`v2.4.0-exp.1` and are marked prereleases. Installing any release is an
explicit choice; nothing checks for, downloads, or runs newer binaries on startup.

## Verify the files first

Download the files you need and `SHA256SUMS`. Verify release artifacts against
their signed GitHub build attestations with:

```powershell
gh attestation verify SHA256SUMS --repo 3gauss14/kalker
gh attestation verify kalker-windows.exe --repo 3gauss14/kalker
gh attestation verify kalker-install.ps1 --repo 3gauss14/kalker
Get-FileHash -Algorithm SHA256 kalker-windows.exe
```

Check that the hash agrees with the matching line in the verified manifest.
A hash copied from an unverified download is **not** a trust anchor. Build
attestations are not Windows Authenticode signatures: Windows may still display
a publisher warning. Never disable a platform security control to run a download.
No publisher certificate is configured in this repository.

## Windows without Cargo or MSYS2

- **Portable**: verify/extract `kalker-windows-portable.zip` in a directory you can
  write to. Run `kalker.exe` from there. The included `kalker.portable` marker sends
  config and history to adjacent `kalker-data/config` and `kalker-data/cache`.
  It does not import, migrate, or modify your original profile. To override use
  `KALKER_PORTABLE=0`; `--portable` forces portable mode.
- **MSI (stable only)**: verify `kalker-windows.msi` and open it normally. It retains the existing
  installer identity. Use your existing package manager or the MSI to update an
  MSI installation.
- **Managed local installation**: use the verified PowerShell script and executable.
  It defaults to `%LOCALAPPDATA%\Programs\Kalker\bin\kalker.exe`. No admin
  privileges are needed. `-AddToPath` changes the user PATH only if you explicitly
  choose it; omit it if you already have another Kalker installed.

```powershell
.\kalker-install.ps1 -Action Install -Artifact .\kalker-windows.exe -Version <X.Y.Z> -ExpectedSha256 <trusted-sha256> -AddToPath
kalker doctor
kalker --version
kalker update .\new-kalker.exe <new-X.Y.Z> <trusted-sha256>
kalker rollback
```

The version parameter records the artifact's numeric version. The updater
accepts stable numeric versions; use a separate portable directory for
experimental builds instead of replacing a stable managed install.
Update and rollback copy or switch verified local files, leaving config and
history intact. The CLI starts the bundled updater after it exits; its
request message is not a success confirmation. Close other Kalker instances
before replacing the active executable. To wait for a synchronous result use
`kalker-install.ps1 -Action Update` or `-Action Rollback` directly. Check
`kalker-install.ps1 -Action Doctor` for current managed bytes and version.

## Package managers

Generate **local draft manifests** with `package-manifests.py` after a stable
GitHub release is published and verified. Do not submit a draft to a registry
before selecting an available/approved package identifier and testing on the
target platform. There are no claimed third-party registrations:

- **WinGet**: validate the generated manifest locally with `winget validate --manifest <file>`; use the official registry review process if publishing later.
- **Scoop**: use the generated JSON as a local manifest, or add it to your own bucket after verification.
- **Homebrew**: place the generated Ruby formula in your own tap and test on Apple Silicon before publishing. The included macOS build targets arm64.
- **Linux**: after verifying the release binary, use `install -m 755 kalker-linux ~/.local/bin/kalker` (create the directory first) or package the verified artifact for your existing distribution. Do not replace a package-manager-owned binary manually.
