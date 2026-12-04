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

## Windows x64 without Cargo or MSYS2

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

### Updates and rollback

For a managed Windows installation, install a current official GitHub CLI
and authenticate for github.com. Then explicitly run:

```powershell
kalker update
kalker update --channel stable
kalker update --channel experimental
kalker rollback
```

Bare update follows the running build's channel (development builds default to
stable). The updater only queries published GitHub releases in
`3gauss14/kalker` and finds the greatest matching version among the latest 100
entries. It will not downgrade implicitly; switching from a newer experimental
build to an older stable build requires a separately verified installation.
The checked files are downloaded into a temporary staging directory, never
executed there, and deleted when the updater finishes. Both the binary and
`SHA256SUMS` must have a valid GitHub build attestation from this repository's
release workflow, tied to the selected tag and its Git commit on GitHub-hosted
runners. The binary must also match the signed manifest. If the requirements
are not met, the installed executable is not replaced.
See [GitHub CLI attestation verification](https://cli.github.com/manual/gh_attestation_verify).

The explicit offline form remains available:
`kalker update .\new-kalker.exe <new-version> <trusted-sha256>`. It uses
the expected hash you provide, so verify your source before running it.
Offline versions use `X.Y.Z` or `X.Y.Z-exp.N` without a leading v. Updates
and rollback leave config and history intact. Close other Kalker instances
before replacing the active executable. The CLI starts the bundled updater
after it exits; its request message does not confirm success. Use
`kalker-install.ps1 -Action Update` with verified local files, or
`-Action Rollback`, for synchronous operation. Run
`kalker-install.ps1 -Action Doctor` to see the active revision and hash.

## Package managers

Generate **local draft manifests** with `package-manifests.py` after a stable
GitHub release is published and verified. Do not submit a draft to a registry
before selecting an available/approved package identifier and testing on the
target platform. There are no claimed third-party registrations:

- **WinGet**: validate the generated manifest locally with `winget validate --manifest <file>`; use the official registry review process if publishing later.
- **Scoop**: use the generated JSON as a local manifest, or add it to your own bucket after verification.
- **Homebrew**: place the generated Ruby formula in your own tap and test on Apple Silicon before publishing. The included macOS build targets arm64.
- **Debian / Ubuntu (amd64)**: create a local package from a verified `kalker-linux`:
  `bash scripts/installation/build-deb.sh ./kalker-linux 2.2.3 ./kalker-toolkit_2.2.3_amd64.deb`.
  Inspect it with `dpkg-deb --info ./kalker-toolkit_2.2.3_amd64.deb` and install with
  `sudo apt install ./kalker-toolkit_2.2.3_amd64.deb`. The command is
  `kalker-toolkit`, so it does not replace an existing `kalker`. The package
  declares the glibc version required by the supplied binary; no public APT
  repository or package signature is provided. For another Linux distribution,
  install the verified binary in a user-owned directory without replacing a
  package-manager-owned binary.
