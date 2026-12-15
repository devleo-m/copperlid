"""Deterministic tests for BM-012 developer tooling (no Rust binaries required)."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import copperlid_quality as q


def record(sequence):
    row = dict.fromkeys(q.COLUMNS)
    row.update(schema_version=1, sequence=sequence, elapsed_seconds=1.0,
               since_start_seconds=float(sequence), cpu_percent=5.0,
               logical_cpu_count=4, ram_total_bytes=100, ram_available_bytes=25,
               ram_used_bytes=75, ram_percent=75.0, swap_total_bytes=10,
               swap_free_bytes=10, swap_used_bytes=0, swap_percent=0.0,
               disk_count=1, network_interface_count=2, process_count=5,
               process_skipped=0, metrics_error=False, processes_error=False)
    return row


class QualityTests(unittest.TestCase):
    def test_proc_stat_parentheses_and_offsets(self):
        fields = ['0'] * 22
        fields[0] = 'S'
        fields[11], fields[12], fields[19], fields[21] = '42', '8', '901', '99'
        self.assertEqual(q.parse_stat('7 (a tricky ) name) ' + ' '.join(fields)), (901, 50, 99))

    def test_proc_stat_truncated(self):
        with self.assertRaises(ValueError):
            q.parse_stat('7 (name) S 0')

    def test_current_process_is_readable(self):
        observed = q.observe(os.getpid())
        self.assertGreater(observed[1], 0)
        self.assertGreater(observed[3], 0)
        self.assertEqual(observed[4][0], os.getuid())

    def test_summary_elapsed_cpu_and_rss(self):
        samples = [(0, 42, 10, 2 * 1048576, (os.getuid(),) * 4, 0),
                   (1, 42, 20, 3 * 1048576, (os.getuid(),) * 4, 0),
                   (2, 42, 40, 4 * 1048576, (os.getuid(),) * 4, 0)]
        stats = q.summarize(samples, 100)
        self.assertEqual(stats['cpu_mean_one_logical_percent'], 15)
        self.assertEqual(stats['cpu_peak_interval_one_logical_percent'], 20)
        self.assertEqual(stats['rss_median_mib'], 3)
        self.assertEqual(stats['rss_last_minus_first_window_mib'], 2)
        self.assertTrue(stats['all_observations_unprivileged'])
        with self.assertRaises(ValueError):
            q.summarize(samples[:2], 100)
        with self.assertRaises(ValueError):
            q.summarize([*samples[:2], (2, 43, 40, 0, (), 0)], 100)
        with self.assertRaises(ValueError):
            q.summarize([*samples[:2], (2, 42, 1, 0, (), 0)], 100)

    def test_permission_flag(self):
        samples = [(i, 42, i, 0, (os.getuid(),) * 4, 1) for i in range(3)]
        self.assertFalse(q.summarize(samples, 100)['all_observations_unprivileged'])

    def test_valid_export(self):
        q.check_records([record(1), record(2)])
        row = record(2)
        row['cpu_percent'] = None
        q.check_records([record(1), row])

    def test_export_rejects_identifiers_strings_and_nonfinite(self):
        for key, value in [('pid', 12), ('cpu_percent', '12'), ('cpu_percent', float('nan')), ('cpu_percent', True), ('ram_used_bytes', 5), ('metrics_error', True), ('sequence', 4)]:
            with self.subTest(key=key, value=value):
                row = record(2)
                row[key] = value
                with self.assertRaises(ValueError):
                    q.check_records([record(1), row])

    def test_csv_schema_and_null(self):
        rows = [record(1), record(2)]
        rows[1]['cpu_percent'] = None
        def cell(v):
            return '' if v is None else str(v).lower() if isinstance(v, bool) else str(v)
        text = ','.join(q.COLUMNS) + '\n' + '\n'.join(','.join(cell(row[k]) for k in q.COLUMNS) for row in rows)
        q.check_records(q.parse_csv(text))
        with self.assertRaises(ValueError):
            q.parse_csv('pid,cpu\n1,2\n')
        with self.assertRaises(ValueError):
            q.parse_csv(','.join(q.COLUMNS) + '\n1\n')

    def test_advisory_missing_is_pending(self):
        with patch.object(q.shutil, 'which', return_value=None):
            self.assertEqual(q.advisory(Path('.'))[0], 'PENDING')

    def test_advisory_findings_are_not_passes(self):
        for count, warnings, code, expected in [(0, {}, 0, 'PASS'), (1, {}, 1, 'FAIL'), (0, {'unmaintained': []}, 0, 'PENDING'), (0, {}, 2, 'PENDING')]:
            with self.subTest(count=count, warnings=warnings, code=code):
                response = subprocess.CompletedProcess([], code, json.dumps({'vulnerabilities': {'count': count, 'list': []}, 'warnings': warnings}), '')
                with patch.object(q.shutil, 'which', return_value='/fake/cargo-audit'), patch.object(q, 'command', return_value=response), patch.object(q, 'checked', return_value='cargo-audit fixture'):
                    self.assertEqual(q.advisory(Path('.'))[0], expected)

    def test_report_is_atomic_and_private(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / 'report-fixture.md'
            q.save_report(path, ['first'])
            q.save_report(path, ['second'])
            self.assertEqual(path.read_text(), 'second\n')
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)
            self.assertEqual(list(Path(temp).iterdir()), [path])

    def test_report_rejects_symlink_directory(self):
        with tempfile.TemporaryDirectory() as temp:
            repo = Path(temp)
            (repo / 'elsewhere').mkdir()
            (repo / 'document').symlink_to(repo / 'elsewhere', target_is_directory=True)
            with patch.object(q, 'checked', return_value='fixture'):
                with self.assertRaises(ValueError):
                    q.report_path(repo, 'quality')


    def test_release_duration_bounds(self):
        self.assertTrue(q.duration_valid(45, False))
        self.assertFalse(q.duration_valid(46, False))
        self.assertTrue(q.duration_valid(120, True))
        self.assertTrue(q.duration_valid(1800, True))
        self.assertFalse(q.duration_valid(1801, True))
        self.assertFalse(q.duration_valid(4, True))

    def test_linux_tree_selects_versions_and_deduplicates(self):
        packages = [dict(name='a', version='1.0.0', source='registry'),
                    dict(name='a', version='2.0.0', source='registry'),
                    dict(name='b', version='1.0.0', source='registry')]
        tree = 'a v1.0.0\n[build-dependencies]\na v1.0.0 (*)\na v2.0.0\n'
        self.assertEqual(q.linux_packages(tree, packages), packages[:2])
        with self.assertRaises(ValueError):
            q.linux_packages('a v3.0.0', packages)
        with self.assertRaises(ValueError):
            q.linux_packages('a v1.0.0', [*packages, packages[0]])

    def test_notice_candidates_include_nested_fonts(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'fonts').mkdir()
            (root / 'LICENSE-MIT').write_text('fixture')
            (root / 'fonts' / 'OFL.txt').write_text('fixture font')
            (root / 'fonts' / 'font.ttf').write_bytes(b'not a notice')
            (root / 'custom.txt').write_text('declared fixture')
            package = dict(name='fixture', manifest_path=str(root / 'Cargo.toml'), license_file='custom.txt')
            actual, paths = q.license_candidates(package)
            self.assertEqual(actual, root.resolve())
            self.assertEqual({str(p.relative_to(root)) for p in paths}, {'LICENSE-MIT', 'fonts/OFL.txt', 'custom.txt'})

    def test_notice_rejects_external_symlink_and_declared_escape(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / 'package'
            root.mkdir()
            outside = root.parent / 'private.txt'
            outside.write_text('not for report')
            package = dict(name='fixture', manifest_path=str(root / 'Cargo.toml'), license_file='../private.txt')
            with self.assertRaises(ValueError):
                q.license_candidates(package)
            package['license_file'] = None
            (root / 'LICENSE').symlink_to(outside)
            with self.assertRaises(ValueError):
                q.license_candidates(package)

    def test_redistribution_collection_is_not_approval(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'LICENSE').write_text('fixture license')
            metadata = {'packages': [dict(name='fixture', version='1.0.0', source='registry',
                                          manifest_path=str(root / 'Cargo.toml'), license='MIT')]}
            with patch.object(q, 'checked', side_effect=['fixture v1.0.0\n', json.dumps(metadata)]):
                status, detail = q.redistribution_evidence(root)
            self.assertEqual(status, 'PENDING')
            self.assertIn('fixture license', detail)
            self.assertIn('SHA256', detail)
            self.assertIn('No redistribution approval', detail)

    def test_residual_empty_tree_is_not_lockfile_removal(self):
        result = subprocess.CompletedProcess([], 0, '', 'warning: nothing to print')
        with patch.object(q, 'command', return_value=result):
            detail = q.residual_paths(Path('.'))
        self.assertIn('not proof of absence from the lockfile', detail)
        self.assertIn('RUSTSEC-2024-0436', detail)


if __name__ == '__main__':
    unittest.main()
