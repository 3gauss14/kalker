#!/usr/bin/env python3
"""Generate local packaging drafts from an independently verified release manifest."""
import argparse
import json
from pathlib import Path
import re

REPOSITORY = "https://github.com/3gauss14/kalker"


def load_hashes(path):
    result = {}
    for line in path.read_text(encoding="ascii").splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  ([A-Za-z0-9._-]+)", line)
        if not match or match[2] in result:
            raise ValueError(f"Unrecognized or duplicate SHA256SUMS entry: {line!r}")
        result[match[2]] = match[1]
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True, help="published stable numeric tag without the v")
    parser.add_argument("--winget-id", required=True, help="your chosen, verified WinGet identifier")
    parser.add_argument("--trusted-sums", type=Path, required=True, help="SHA256SUMS after checking its attestation")
    parser.add_argument("--output", type=Path, required=True, help="new directory for drafts")
    args = parser.parse_args()
    version = args.version
    package_id = args.winget_id
    if not re.fullmatch(r"(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)", version):
        parser.error("--version must be a stable numeric release version")
    if not re.fullmatch(r"[a-zA-Z0-9_-]+(?:\.[a-zA-Z0-9_-]+)+", package_id):
        parser.error("--winget-id must be a dotted package identifier")
    try:
        hashes = load_hashes(args.trusted_sums)
        windows = hashes["kalker-windows.msi"]
        scoop = hashes["kalker-windows.exe"]
        macos = hashes["kalker-macOS-arm64.zip"]
        hashes["kalker-linux"]
    except (ValueError, KeyError) as error:
        parser.error(str(error))
    base = f"{REPOSITORY}/releases/download/v{version}"
    args.output.mkdir()
    (args.output / "kalker-winget.yaml").write_text(f"""# yaml-language-server: $schema=https://aka.ms/winget-manifest.singleton.1.6.0.schema.json
PackageIdentifier: {package_id}
PackageVersion: {version}
PackageLocale: en-US
Publisher: 3gauss14
PackageName: Kalker
PackageUrl: {REPOSITORY}
License: MIT
ShortDescription: A command-line calculator with user-defined functions and complex arithmetic.
InstallerType: wix
Commands:
- kalker
Installers:
- Architecture: x64
  InstallerUrl: {base}/kalker-windows.msi
  InstallerSha256: {windows.upper()}
ManifestType: singleton
ManifestVersion: 1.6.0
""", encoding="utf-8")
    (args.output / "kalker-scoop.json").write_text(json.dumps({
        "version": version,
        "description": "Kalker command-line calculator (3gauss14 fork)",
        "homepage": REPOSITORY, "license": "MIT",
        "architecture": {"64bit": {
            "url": f"{base}/kalker-windows.exe#/kalker.exe", "hash": scoop}},
        "bin": "kalker.exe",
    }, indent=2) + "\n", encoding="utf-8")
    (args.output / "kalker-fork.rb").write_text(f"""class KalkerFork < Formula
  desc "Kalker command-line calculator (3gauss14 fork)"
  homepage "{REPOSITORY}"
  url "{base}/kalker-macOS-arm64.zip"
  version "{version}"
  sha256 "{macos}"
  license "MIT"
  depends_on :macos
  depends_on arch: :arm64

  def install
    bin.install "kalker"
  end

  test do
    assert_match "= 4", shell_output("#{{bin}}/kalker 2+2")
  end
end
""", encoding="utf-8")
    (args.output / "linux.txt").write_text(f"{base}/kalker-linux\nSHA-256: {hashes['kalker-linux']}\n", encoding="utf-8")


if __name__ == "__main__":
    main()
