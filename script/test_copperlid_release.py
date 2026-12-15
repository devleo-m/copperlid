"""Deterministic release packaging tests; no Cargo or graphical display required."""
import hashlib
import json
import struct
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

    def test_pinned_blob_rejects_changed_bytes_and_size(self):
        data = b'license text\n'
        blob = hashlib.sha1(f'blob {len(data)}\0'.encode() + data).hexdigest()
        self.assertEqual(release.check_blob(data, len(data), blob), data)
        with self.assertRaises(ValueError):
            release.check_blob(data + b'x', len(data), blob)
        with self.assertRaises(ValueError):
            release.check_blob(data, len(data), '0' * 40)

    def test_pinned_fetch_uses_exact_url_and_cache(self):
        data = b'license text\n'
        pin = ('LICENSE', len(data), hashlib.sha1(f'blob {len(data)}\0'.encode() + data).hexdigest())
        repo, revision = 'owner/project', 'a' * 40
        url = f'https://raw.githubusercontent.com/{repo}/{revision}/LICENSE'
        cache = {}
        with patch.object(release.urllib.request, 'build_opener') as opener:
            response = opener.return_value.open.return_value.__enter__.return_value
            response.geturl.return_value = url
            response.read.return_value = data
            self.assertEqual(release.fetch_text(repo, revision, pin, cache), (data, url))
            self.assertEqual(release.fetch_text(repo, revision, pin, cache), (data, url))
            opener.return_value.open.assert_called_once()
            request = opener.return_value.open.call_args.args[0]
            self.assertEqual(request.full_url, url)
            response.read.assert_called_once_with(len(data) + 1)
            response.geturl.return_value = 'https://example.invalid/other'
            with self.assertRaises(ValueError):
                release.fetch_text(repo, revision, pin, {})

    def test_recovery_requires_exact_vcs_and_registry(self):
        p = {'name': 'ecolor', 'version': '0.31.1', 'source': 'registry+https://github.com/rust-lang/crates.io-index'}
        with patch.object(release, 'fetch_text') as fetch:
            with self.assertRaises(ValueError):
                release.recover_notices(p, Path('/tmp'), {'vcs': {'git': {'sha1': 'wrong'}}}, {})
            with self.assertRaises(ValueError):
                release.recover_notices({**p, 'source': 'registry+unknown'}, Path('/tmp'), {'vcs': {'git': {'sha1': release.EGUI_REV}}}, {})
            fetch.assert_not_called()

    def test_recovery_records_provenance_and_partial_failure(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'Cargo.toml').write_text('')
            (root / '.cargo_vcs_info.json').write_text(json.dumps({'git': {'sha1': release.EGUI_REV}}))
            p = {'name': 'ecolor', 'version': '0.31.1', 'source': 'registry+https://github.com/rust-lang/crates.io-index',
                 'manifest_path': str(root / 'Cargo.toml'), 'license': 'MIT OR Apache-2.0'}
            with patch.object(release, 'fetch_text', side_effect=lambda repo, rev, pin, cache: (b'test license', f'https://raw.githubusercontent.com/{repo}/{rev}/{pin[0]}')):
                files, rows, missing = release.notice_files([p], recover=True)
                self.assertEqual(missing, [])
                self.assertEqual(len(files), 2)
                self.assertTrue(rows[0]['pinned_recovery_complete'])
                self.assertEqual(rows[0]['files'][0]['git_blob'], release.EGUI_ROOT[0][2])
                self.assertEqual(rows[0]['files'][0]['upstream_revision'], release.EGUI_REV)
            with patch.object(release, 'fetch_text', side_effect=OSError('network unavailable')):
                files, rows, missing = release.notice_files([p], recover=True)
                self.assertEqual(len(missing), 1)
                self.assertFalse(rows[0].get('pinned_recovery_complete', False))
            with patch.object(release, 'fetch_text') as fetch:
                _, _, missing = release.notice_files([p])
                self.assertEqual(len(missing), 1)
                fetch.assert_not_called()

    def test_font_name_metadata_and_bounds(self):
        copyright = 'Example font copyright'.encode('utf-16-be')
        table = struct.pack('>HHH', 0, 1, 18) + struct.pack('>HHHHHH', 3, 1, 0x409, 0, len(copyright), 0) + copyright
        font = struct.pack('>4sHHHH', b'\x00\x01\x00\x00', 1, 0, 0, 0) + struct.pack('>4sIII', b'name', 0, 28, len(table)) + table
        self.assertEqual(release.font_names(font), {'copyright': ['Example font copyright']})
        with self.assertRaises(ValueError):
            release.font_names(font[:-1])
        with self.assertRaises(ValueError):
            release.font_names(b'invalid')

        with patch.object(release.quality, 'checked', return_value='wrong'):
            with self.assertRaises(ValueError):
                release.smoke(Path('/tmp'), '0.1.0')

    def test_font_recovery_preserves_notices_without_embedded_copyright(self):
        family = 'Example family'.encode('utf-16-be')
        table = struct.pack('>HHH', 0, 1, 18) + struct.pack('>HHHHHH', 3, 1, 0x409, 1, len(family), 0) + family
        font = struct.pack('>4sHHHH', b'\x00\x01\x00\x00', 1, 0, 0, 0) + struct.pack('>4sIII', b'name', 0, 28, len(table)) + table
        blob = hashlib.sha1(f'blob {len(font)}\0'.encode() + font).hexdigest()
        self.assertEqual(release.font_names(font), {'family': ['Example family']})
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'fonts').mkdir()
            (root / 'Cargo.toml').write_text('')
            (root / '.cargo_vcs_info.json').write_text(json.dumps({'git': {'sha1': release.EGUI_REV}}))
            (root / 'fonts' / 'example.ttf').write_bytes(font)
            p = {'name': 'epaint_default_fonts', 'version': '0.31.1',
                 'source': 'registry+https://github.com/rust-lang/crates.io-index',
                 'manifest_path': str(root / 'Cargo.toml'), 'license': 'MIT OR Apache-2.0'}
            with patch.object(release, 'FONT_BINARIES', (('example.ttf', len(font), blob),)), patch.object(
                release, 'fetch_text', side_effect=lambda repo, rev, pin, cache: (b'fixture notice', f'https://raw.githubusercontent.com/{repo}/{rev}/{pin[0]}')
            ):
                files, rows, missing = release.notice_files([p], recover=True)
                self.assertEqual(missing, [])
                self.assertTrue(rows[0]['pinned_recovery_complete'])
                key = 'THIRD-PARTY-CANDIDATES/epaint_default_fonts-0.31.1/upstream/font-name-metadata.json'
                self.assertEqual(len(files), len(release.EGUI_ROOT + release.FONT_TEXTS) + 1)
                meta = json.loads(files[key][0])[0]
                self.assertEqual(meta['embedded_copyright'], 'not found by reader')
                self.assertNotIn('copyright', meta['names'])
                self.assertEqual(rows[0]['files'][-1]['font_attribution'], [
                    {'font': 'example.ttf', 'embedded_copyright': 'not found by reader'}])
                (root / 'fonts' / 'example.ttf').write_bytes(font + b'x')
                _, rows, missing = release.notice_files([p], recover=True)
                self.assertIn('example.ttf: pinned upstream blob', missing[0])
                self.assertFalse(rows[0].get('pinned_recovery_complete', False))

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
