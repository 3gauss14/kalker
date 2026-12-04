#!/usr/bin/env python3
"""Generate the metadata consumed by the Android build and F-Droid."""
import json
from pathlib import Path
import re


def version_code(version):
    if not re.fullmatch(r'(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]{0,2})\.(?:0|[1-9][0-9]{0,2})', version):
        raise ValueError(f'Invalid Android release version: {version}')
    major, minor, patch = map(int, version.split('.'))
    # The offset keeps these codes above all previously shipped padded codes.
    code = 1_000_000 + major * 1_000_000 + minor * 1_000 + patch
    if code > 2_100_000_000:
        raise ValueError('Android versionCode exceeds the Google Play limit')
    return code


def release_metadata(root):
    version = json.loads((root / 'package.json').read_text(encoding='utf-8'))['version']
    return f'version: {version}\nversionCode: {version_code(version)}\n'


if __name__ == '__main__':
    root = Path(__file__).resolve().parent
    (root / 'version.txt').write_text(release_metadata(root), encoding='utf-8')
