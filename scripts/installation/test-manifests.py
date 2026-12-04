#!/usr/bin/env python3
import json
from pathlib import Path
import subprocess
import sys
import tempfile

script = Path(__file__).with_name("package-manifests.py")
with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    manifest = root / "SHA256SUMS"
    output = root / "drafts"
    hashes = {
        "kalker-windows.exe": "1" * 64, "kalker-windows.msi": "2" * 64,
        "kalker-macOS-arm64.zip": "3" * 64, "kalker-linux": "4" * 64,
    }
    manifest.write_text("".join(f"{digest}  {name}\n" for name, digest in hashes.items()))
    args = [sys.executable, str(script), "--winget-id", "Example.Kalker",
            "--trusted-sums", str(manifest), "--output", str(output)]
    assert subprocess.run(args + ["--version", "1.2.3-exp.1"], capture_output=True).returncode != 0
    assert not output.exists()
    subprocess.run(args + ["--version", "1.2.3"], check=True)
    scoop = json.loads((output / "kalker-scoop.json").read_text())
    assert scoop["architecture"]["64bit"]["hash"] == hashes["kalker-windows.exe"]
    assert hashes["kalker-windows.msi"].upper() in (output / "kalker-winget.yaml").read_text()
    assert hashes["kalker-linux"] in (output / "linux.txt").read_text()
    assert "#{bin}" in (output / "kalker-fork.rb").read_text()
print("Package draft generation and experimental-tag rejection passed.")
