#!/usr/bin/env python3
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

script = Path(__file__).with_name("release-artifact.py")


def run(*args, check=True):
    return subprocess.run([sys.executable, str(script), *map(str, args)], check=check, capture_output=True)


with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    source = root / "files"
    source.mkdir()
    (source / "b").write_bytes(b"second")
    (source / "a").write_bytes(b"first")
    run("zip", source, root / "first.zip")
    os.utime(source / "a", (1000000000, 1000000000))
    run("zip", source, root / "second.zip")
    assert (root / "first.zip").read_bytes() == (root / "second.zip").read_bytes()
    with zipfile.ZipFile(root / "first.zip") as archive:
        assert archive.namelist() == ["a", "b"]
    run("manifest", root, "second.zip", "first.zip")
    contents = (root / "SHA256SUMS").read_bytes()
    run("manifest", root, "first.zip", "second.zip")
    assert (root / "SHA256SUMS").read_bytes() == contents
    run("verify", root, "second.zip", "first.zip")
    (root / "second.zip").write_bytes(b"changed")
    assert run("verify", root, "second.zip", "first.zip", check=False).returncode != 0
print("Deterministic zip, sorted manifest, verification, and mismatch detection passed.")
