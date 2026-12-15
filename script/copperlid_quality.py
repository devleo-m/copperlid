#!/usr/bin/env python3
"""Collect local BM-012 evidence. No installation, upload, or privilege elevation."""
import argparse
import csv
import io
import json
import math
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import tempfile
import time
import tomllib
from datetime import datetime, timezone

COLUMNS = (
    'schema_version sequence elapsed_seconds since_start_seconds cpu_percent '
    'logical_cpu_count ram_total_bytes ram_available_bytes ram_used_bytes ram_percent '
    'swap_total_bytes swap_free_bytes swap_used_bytes swap_percent disk_count '
    'network_interface_count process_count process_skipped metrics_error processes_error'
).split()
BOOLEAN = {'metrics_error', 'processes_error'}


def command(repo, *args, timeout=30):
    return subprocess.run(args, cwd=repo, capture_output=True, text=True,
                          encoding='utf-8', errors='replace', timeout=timeout,
                          env={**os.environ, 'CARGO_TERM_COLOR': 'never', 'GIT_PAGER': 'cat'})


def checked(repo, *args, timeout=30):
    result = command(repo, *args, timeout=timeout)
    if result.returncode:
        raise RuntimeError(f'{args[0]} exited {result.returncode}: {result.stderr[-1200:]}')
    return result.stdout


def parse_stat(text):
    # comm may contain whitespace and parentheses; fields after the final ')' start at 3.
    fields = text[text.rindex(')') + 1:].split()
    if len(fields) < 22:
        raise ValueError('truncated /proc stat')
    return int(fields[19]), int(fields[11]) + int(fields[12]), int(fields[21])


def observe(pid):
    base = Path('/proc') / str(pid)
    start, ticks, pages = parse_stat((base / 'stat').read_text())
    status = dict(line.split(':', 1) for line in (base / 'status').read_text().splitlines() if ':' in line)
    again, _, _ = parse_stat((base / 'stat').read_text())
    if start != again or pages < 0:
        raise ValueError('process identity or RSS changed unexpectedly')
    uids = tuple(map(int, status['Uid'].split()))
    caps = int(status['CapEff'].strip(), 16)
    return (time.monotonic(), start, ticks, pages * os.sysconf('SC_PAGE_SIZE'), uids, caps)


def summarize(samples, hz):
    if len(samples) < 3:
        raise ValueError('at least three observations are required')
    if any(s[1] != samples[0][1] for s in samples):
        raise ValueError('process identity changed')
    rates = []
    for a, b in zip(samples, samples[1:]):
        if b[0] <= a[0] or b[2] < a[2]:
            raise ValueError('invalid elapsed time or CPU counter regression')
        rates.append(100 * (b[2] - a[2]) / hz / (b[0] - a[0]))
    elapsed = samples[-1][0] - samples[0][0]
    cpu = 100 * (samples[-1][2] - samples[0][2]) / hz / elapsed
    rss = [s[3] / 1048576 for s in samples]
    window = max(1, len(rss) // 3)
    return {'observations': len(samples), 'seconds': round(elapsed, 2),
            'cpu_mean_one_logical_percent': round(cpu, 3),
            'cpu_peak_interval_one_logical_percent': round(max(rates), 3),
            'rss_median_mib': round(statistics.median(rss), 3),
            'rss_peak_sampled_mib': round(max(rss), 3),
            'rss_last_minus_first_window_mib': round(statistics.mean(rss[-window:]) - statistics.mean(rss[:window]), 3),
            'all_observations_unprivileged': all(s[4] == (os.getuid(),) * 4 and s[5] == 0 for s in samples)}


def measure(pid, duration, child=None, expected_start=None):
    samples = []
    deadline = time.monotonic() + duration
    while True:
        if child is not None and child.poll() is not None:
            break
        try:
            current = observe(pid)
        except (FileNotFoundError, ProcessLookupError):
            break
        if expected_start is not None and current[1] != expected_start:
            raise ValueError('PID reused before or during measurement')
        if samples and current[1] != samples[0][1]:
            raise ValueError('PID reused during measurement')
        samples.append(current)
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        time.sleep(min(1, remaining))
    result = summarize(samples, os.sysconf('SC_CLK_TCK'))
    if result['seconds'] < duration - 1.5:
        raise ValueError('measurement ended early; rerun with process alive for full duration')
    if not result['all_observations_unprivileged']:
        raise ValueError('unexpected UID or effective capabilities')
    return result


def valid_number(value):
    return type(value) in (int, float) and math.isfinite(value) and value >= 0


def check_records(records):
    if len(records) != 2:
        raise ValueError('expected two summary records')
    for index, row in enumerate(records, 1):
        if set(row) != set(COLUMNS):
            raise ValueError('summary schema differs from strict allowlist')
        if type(row['schema_version']) is not int or row['schema_version'] != 1 or type(row['sequence']) is not int or row['sequence'] != index:
            raise ValueError('wrong schema version or sequence')
        for key, val in row.items():
            if key in BOOLEAN:
                if type(val) is not bool and not (key == 'processes_error' and val is None):
                    raise ValueError(f'invalid error flag: {key}')
            elif val is not None and not valid_number(val):
                raise ValueError(f'unexpected summary value: {key}')
        if row['metrics_error'] is not False or row['processes_error'] is not False:
            raise ValueError('native collection signaled a failure or was not requested')
        if not row['elapsed_seconds'] or not row['since_start_seconds']:
            raise ValueError('missing positive sample time')
        for prefix, available in [('ram', 'available'), ('swap', 'free')]:
            total, free, used, percent = (row[f'{prefix}_{key}'] for key in ('total_bytes', available + '_bytes', 'used_bytes', 'percent'))
            if total is not None and free is not None:
                if free > total or used != total - free:
                    raise ValueError(f'inconsistent {prefix} capacity')
                if total and (percent is None or not math.isclose(percent, 100 * used / total, abs_tol=1e-7)):
                    raise ValueError(f'inconsistent {prefix} percentage')
        if row['cpu_percent'] is not None and row['cpu_percent'] > 100:
            raise ValueError('aggregate CPU above 100%')


def parse_csv(text):
    rows = list(csv.reader(io.StringIO(text)))
    if not rows or rows[0] != COLUMNS:
        raise ValueError('unexpected CSV header')
    result = []
    for cells in rows[1:]:
        if len(cells) != len(COLUMNS):
            raise ValueError('unexpected CSV width')
        row = {}
        for key, cell in zip(COLUMNS, cells):
            if cell == '':
                row[key] = None
            elif key in BOOLEAN:
                if cell not in ('true', 'false'):
                    raise ValueError('invalid CSV boolean')
                row[key] = cell == 'true'
            else:
                row[key] = int(cell) if cell.isdecimal() else float(cell)
        result.append(row)
    return result


def verify_exports(repo, cli):
    for lang, fmt in [('en', 'json'), ('pt-BR', 'csv'), ('es', 'json')]:
        output = checked(repo, str(cli), '--lang', lang, 'export', fmt, '2', timeout=25)
        rows = [json.loads(line) for line in output.splitlines()] if fmt == 'json' else parse_csv(output)
        check_records(rows)
    return 'Three locale/format combinations; two samples each; strict fields, types, sequence and capacity checks passed. Raw samples not retained.'


def inventory(repo):
    with (repo / 'Cargo.lock').open('rb') as stream:
        lock = tomllib.load(stream)
    entries = lock['package']
    if not entries:
        raise ValueError('empty Cargo.lock')
    metadata = json.loads(checked(repo, 'cargo', 'metadata', '--locked', '--offline', '--format-version', '1',
                                  '--filter-platform', 'x86_64-unknown-linux-gnu', timeout=90))
    packages = metadata['packages']
    lines = ['Lockfile packages (all platforms): ' + str(len(entries)),
             'Metadata packages returned (Linux-filtered resolution; may include other targets): ' + str(len(packages)),
             'Name | Version | Declared license | License-file declared']
    missing = 0
    for p in sorted(packages, key=lambda p: (p['name'], p['version'])):
        license = p.get('license') or 'UNDECLARED'
        file = bool(p.get('license_file'))
        if license == 'UNDECLARED' and not file:
            missing += 1
        lines.append(f"{p['name']} | {p['version']} | {license} | {file}")
    lines += [f'Packages without declared license expression or file: {missing}',
              'Inventory only: review actual license texts, notices, native system libraries and redistribution obligations before release.']
    return '\n'.join(lines)


def advisory(repo):
    if shutil.which('cargo-audit') is None:
        return 'PENDING', 'cargo-audit not installed; no advisory scan executed.'
    result = command(repo, 'cargo', 'audit', '--json', timeout=240)
    data = json.loads(result.stdout)
    vulns = data['vulnerabilities']
    count = vulns['count']
    warnings = data.get('warnings', {})
    if type(count) is not int or count < 0 or not isinstance(warnings, dict):
        raise ValueError('unrecognized advisory response')
    version = checked(repo, 'cargo', 'audit', '--version').strip()
    details = [version, f'Known vulnerability entries: {count}', f'Warning groups: {len(warnings)}', f'Exit: {result.returncode}']
    for item in vulns.get('list', []):
        details.append(f"{item.get('advisory', {}).get('id', '?')} | {item.get('package', {}).get('name', '?')} | {item.get('package', {}).get('version', '?')}")
    for group, items in warnings.items():
        details.append(f'{group}: {len(items)}')
        for item in items:
            details.append(f"  {item.get('advisory', {}).get('id', '?') if item.get('advisory') else '?'} | {item.get('package', {}).get('name', '?')} | {item.get('package', {}).get('version', '?')}")
    details.append('RustSec findings cover known advisories, not all vulnerabilities. Review warnings and database freshness; system libraries are separate.')
    return ('FAIL' if count else 'PENDING' if warnings or result.returncode else 'PASS'), '\n'.join(details)


def report_path(repo, suffix):
    branch = checked(repo, 'git', 'branch', '--show-current').strip() or 'detached'
    branch = re.sub(r'[^A-Za-z0-9._-]', '-', branch)
    directory = repo / 'document'
    if directory.is_symlink() or (directory.exists() and not directory.is_dir()):
        raise ValueError('unsafe document directory')
    directory.mkdir(exist_ok=True)
    path = directory / f'report-{branch}-{suffix}.md'
    if path.is_symlink() or (path.exists() and not path.is_file()):
        raise ValueError('unsafe report destination')
    if command(repo, 'git', 'check-ignore', '-q', '--', str(path)).returncode != 0:
        raise ValueError('report must be ignored and untracked')
    return path


def save_report(path, lines):
    fd, temp = tempfile.mkstemp(prefix='.report-', dir=path.parent)
    try:
        with os.fdopen(fd, 'w', encoding='utf-8') as out:
            out.write('\n'.join(lines) + '\n')
        os.replace(temp, path)
    finally:
        Path(temp).unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--duration', type=int, choices=range(5, 46), default=12, metavar='5-45')
    parser.add_argument('--audit', action='store_true', help='Explicitly allow cargo-audit to update/query RustSec (network may be used).')
    parser.add_argument('--pid', type=int, help='Observe an already running Copperlid release CLI/TUI/GUI; never terminate it.')
    args = parser.parse_args()
    if args.pid is not None and (args.pid <= 0 or args.audit):
        parser.error('--pid requires a positive PID and cannot be combined with --audit')
    if os.getuid() == 0 or os.getuid() != os.geteuid():
        parser.error('run as an ordinary Linux user, not root or setuid')
    os.umask(0o077)
    repo = Path(checked(Path.cwd(), 'git', 'rev-parse', '--show-toplevel').strip()).resolve()
    path = report_path(repo, f'quality-pid-{args.pid}' if args.pid is not None else 'quality')
    lines = ['# Copperlid BM-012 — local evidence', '', 'Local report; review before sharing.', '',
             'UTC: ' + datetime.now(timezone.utc).isoformat(), '',
             'Commit: ' + checked(repo, 'git', 'rev-parse', 'HEAD').strip(), '',
             'Includes uncommitted changes if present. Short-run measurements are observations, not leak proof or security certification.', '']
    results = []

    def record(label, status, detail):
        results.append(status)
        lines.extend([f'## {label} — {status}', '', *['    ' + line for line in str(detail).splitlines()], ''])
        print(f'[{status}] {label}', flush=True)
        save_report(path, lines)

    def check(label, fn, optional=False):
        try:
            record(label, 'PASS', fn())
        except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError) as e:
            record(label, 'PENDING' if optional else 'FAIL', str(e))

    def binaries():
        meta = json.loads(checked(repo, 'cargo', 'metadata', '--no-deps', '--locked', '--offline', '--format-version', '1'))
        target = Path(meta['target_directory']) / 'release'
        found = [target / 'copperlid', target / 'copperlid-gui']
        for binary in found:
            if not binary.is_file() or not os.access(binary, os.X_OK) or binary.stat().st_mode & 0o6000:
                raise ValueError('missing release executable or unexpected setuid/setgid mode; run normal validation first')
        return found

    try:
        cli, gui = binaries()
        if args.pid is not None:
            def attach():
                start = observe(args.pid)[1]
                executable = Path(f'/proc/{args.pid}/exe')
                if not any(os.path.samefile(executable, binary) for binary in (cli, gui)):
                    raise ValueError('PID is not one of the current release executables')
                return json.dumps(measure(args.pid, args.duration, expected_start=start), indent=2)
            check('Attached process (no termination)', attach)
        else:
            check('Native summary export privacy and consistency', lambda: verify_exports(repo, cli))
            def baseline():
                with subprocess.Popen([str(cli), 'monitor', str(args.duration + 2), '--json'], cwd=repo,
                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as child:
                    try:
                        result = measure(child.pid, args.duration, child)
                        if child.wait(timeout=15) != 0:
                            raise ValueError('finite monitor exited with failure')
                        return json.dumps(result, indent=2)
                    finally:
                        if child.poll() is None:
                            child.terminate()
                            try:
                                child.wait(timeout=3)
                            except subprocess.TimeoutExpired:
                                child.kill()
                                child.wait(timeout=3)
            check('Finite CLI baseline, ordinary user', baseline)
            check('Dependency and license inventory (offline)', lambda: inventory(repo), optional=True)
            if args.audit:
                try:
                    status, detail = advisory(repo)
                    record('RustSec advisory review', status, detail)
                except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError) as e:
                    record('RustSec advisory review', 'PENDING', f'Scan incomplete: {e}')
            else:
                record('RustSec advisory review', 'PENDING', 'Not requested; run with --audit after installing cargo-audit. No vulnerability clearance claimed.')
    except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError) as e:
        record('Prerequisites', 'FAIL', str(e))
    record('Remaining manual review', 'PENDING', 'GUI and TUI idle/interaction measurements; repeat a longer run for stability; review native collection, export paths and redistribution notices. No proof of leak freedom.')
    failed = results.count('FAIL')
    pending = results.count('PENDING')
    lines.extend(['## Summary', '', f'PASS: {results.count("PASS")} | FAIL: {failed} | PENDING: {pending}', '',
                  'Baseline failed; investigate before committing.' if failed else 'Baseline completed; pending security, license and manual reviews are not passes.'])
    save_report(path, lines)
    print(f'Saved Markdown: {path}', flush=True)
    if failed:
        return 1
    if args.audit and '## RustSec advisory review — PASS' not in lines:
        return 2
    return 0


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        print(f'ERROR: {error}')
        raise SystemExit(2) from error
