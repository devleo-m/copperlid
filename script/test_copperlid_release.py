"""Deterministic release packaging tests; no Cargo or graphical display required."""
import hashlib
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import copperlid_release as release


class ReleaseTests(unittest.TestCase):
    def test_safe_paths(self):
        for path in ('../bad', '/absolute', 'x/../bad', './bad', 'x//bad', 'x\\bad', ''):
            with self.subTest(path=path), self.assertRaises(ValueError):
                release.safe_name(path)
        self.assertEqual(release.safe_name('bin/copperlid'), 'bin/copperlid')

    def test_archive_repeatable_and_verified(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            files = {'bin/copperlid': (b'example', 0o755), 'LICENSE': (b'license\n', 0o644)}
            a, b = root / 'a.tar.gz', root / 'b.tar.gz'
            release.write_archive(a, files)
            release.write_archive(b, dict(reversed(list(files.items()))))
            self.assertEqual(a.read_bytes(), b.read_bytes())
            extracted = root / 'extract'
            extracted.mkdir()
            release.verify_extract(a, files, extracted)
            self.assertEqual((extracted / 'bin/copperlid').read_bytes(), b'example')
            self.assertEqual((extracted / 'bin/copperlid').stat().st_mode & 0o777, 0o755)
            with self.assertRaises(FileExistsError):
                release.write_archive(a, files)

    def test_archive_rejects_unexpected_member(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            archive = root / 'test.tar.gz'
            release.write_archive(archive, {'unexpected': (b'bad', 0o644)})
            with self.assertRaises(ValueError):
                release.verify_extract(archive, {}, root)

    def test_archive_rejects_link(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            archive = root / 'test.tar.gz'
            with tarfile.open(archive, 'w:gz') as tar:
                info = tarfile.TarInfo('bin/copperlid')
                info.type, info.linkname = tarfile.SYMTYPE, '/etc/passwd'
                tar.addfile(info)
            with self.assertRaises(ValueError):
                release.verify_extract(archive, {'bin/copperlid': (b'', 0o755)}, root)

    def test_regular_rejects_symlink_and_limit(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            real = root / 'real'
            real.write_bytes(b'abc')
            link = root / 'link'
            link.symlink_to(real)
            with self.assertRaises(ValueError):
                release.regular(link, 10)
            with self.assertRaises(ValueError):
                release.regular(real, 2)
            self.assertEqual(release.regular(real, 3), b'abc')

    def test_notice_exact_bytes_and_missing_provenance(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            packages = []
            for name in ('present', 'missing'):
                directory = root / name
                directory.mkdir()
                (directory / 'Cargo.toml').write_text('')
                (directory / '.cargo_vcs_info.json').write_text('{"git":{"sha1":"abc"}}')
                packages.append({'name': name, 'version': '1.0.0', 'source': 'registry+example',
                                 'manifest_path': str(directory / 'Cargo.toml'), 'license': 'MIT',
                                 'repository': 'https://example.invalid/project'})
            data = b'Copyright\r\nLicense\r\n'
            (root / 'present' / 'LICENSE').write_bytes(data)
            files, rows, missing = release.notice_files(packages)
            key = 'THIRD-PARTY-CANDIDATES/present-1.0.0/LICENSE'
            self.assertEqual(files[key], (data, 0o644))
            self.assertEqual(rows[0]['files'][0]['sha256'], hashlib.sha256(data).hexdigest())
            self.assertEqual(rows[1]['vcs']['git']['sha1'], 'abc')
            self.assertEqual(len(missing), 1)

    def test_smoke_rejects_wrong_version(self):
        with patch.object(release.quality, 'checked', return_value='wrong'):
            with self.assertRaises(ValueError):
                release.smoke(Path('/tmp'), '0.1.0')

    def test_smoke_uses_packaged_binaries(self):
        def fake_checked(directory, executable, *args):
            self.assertTrue(executable.startswith('/tmp/bin/'))
            if args == ('--version',):
                return Path(executable).name + ' 0.1.0'
            return '--lang'
        with patch.object(release.quality, 'checked', side_effect=fake_checked), patch.object(release.quality, 'verify_exports', return_value='export PASS'):
            self.assertIn('export PASS', release.smoke(Path('/tmp'), '0.1.0'))


if __name__ == '__main__':
    unittest.main()
