#!/usr/bin/env python3
"""Package release assets and produce a stable SHA-256 manifest."""

import argparse
import hashlib
from pathlib import Path
import stat
import zipfile


def package(source, output, executable=False):
    """Fixed member ordering/metadata for repeatable packaging of identical bytes."""
    source = source.resolve()
    paths = sorted(path for path in source.rglob("*") if path.is_file()) if source.is_dir() else [source]
    if not paths or any(path.is_symlink() for path in paths):
        raise ValueError(f"No regular inputs or found a symlink: {source}")
    output.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_STORED) as archive:
        for path in paths:
            name = path.relative_to(source).as_posix() if source.is_dir() else path.name
            info = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            info.create_system = 3
            info.external_attr = (stat.S_IFREG | (0o755 if executable else 0o644)) << 16
            archive.writestr(info, path.read_bytes())


def manifest(directory, paths):
    entries = []
    for name in sorted(set(paths)):
        if not name or Path(name).name != name or not name.isascii() or any(ch.isspace() for ch in name):
            raise ValueError(f"Invalid asset filename: {name!r}")
        path = directory / name
        if not path.is_file() or path.is_symlink():
            raise ValueError(f"Missing regular asset: {path}")
        with path.open("rb") as asset:
            digest = hashlib.file_digest(asset, "sha256").hexdigest()
        entries.append(f"{digest}  {name}\n")
    return "".join(entries).encode("ascii")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    zip_cmd = commands.add_parser("zip")
    zip_cmd.add_argument("source", type=Path)
    zip_cmd.add_argument("output", type=Path)
    zip_cmd.add_argument("--executable", action="store_true")
    for action in ("manifest", "verify"):
        command = commands.add_parser(action)
        command.add_argument("directory", type=Path)
        command.add_argument("assets", nargs="+")
    args = parser.parse_args()
    if args.command == "zip":
        package(args.source, args.output, args.executable)
    else:
        expected = manifest(args.directory, args.assets)
        sums = args.directory / "SHA256SUMS"
        if args.command == "manifest":
            sums.write_bytes(expected)
        elif sums.read_bytes() != expected:
            parser.error("checksums or expected asset list do not match")


if __name__ == "__main__":
    main()
