import itertools
from pathlib import Path
import runpy
import unittest

VERSION_SCRIPT = runpy.run_path(str(Path(__file__).resolve().parents[1] / 'extract-version.py'))
version_code = VERSION_SCRIPT['version_code']


class VersionTest(unittest.TestCase):
    def test_is_increasing_and_keeps_drop_in_compatibility(self):
        versions = itertools.product(range(3), [0, 1, 9, 10, 99, 999], [0, 1, 9, 10, 99, 999])
        codes = [version_code('.'.join(map(str, version))) for version in versions]
        self.assertEqual(codes, sorted(set(codes)))
        self.assertGreater(version_code('2.2.1'), 202010)

    def test_rejects_malformed_and_oversized_components(self):
        for version in ('1.2', '1.2.3-beta', '1.1000.0', '1.0.1000', '2100.0.0'):
            with self.subTest(version=version), self.assertRaises(ValueError):
                version_code(version)

    def test_checked_in_release_metadata_is_in_sync(self):
        root = Path(__file__).resolve().parents[1]
        generated = VERSION_SCRIPT['release_metadata'](root)
        self.assertEqual((root / 'version.txt').read_text(encoding='utf-8'), generated)
