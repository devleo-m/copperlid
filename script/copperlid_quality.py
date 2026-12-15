#!/usr/bin/env python3
"""Collect local BM-012 evidence. No installation, upload, or privilege elevation."""
import argparse
import csv
import hashlib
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


# Cargo's selected Linux build/runtime tree is narrower than the all-target lockfile.
TARGET = 'x86_64-unknown-linux-gnu'


def linux_packages(tree, packages):
    by_key = {}
    for package in packages:
        key = (package['name'], package['version'])
        by_key.setdefault(key, []).append(package)
    selected = {}
    for line in tree.splitlines():
        if not line.strip() or line.strip() == '[build-dependencies]':
            continue
        match = re.match(r'^([A-Za-z0-9_-]+) v([^\s]+)(?:\s.*)?$', line.strip())
        if not match or len(by_key.get(match.groups(), [])) != 1:
            raise ValueError('unrecognized or ambiguous Cargo tree entry: ' + line[:200])
        package = by_key[match.groups()][0]
        selected[match.groups()] = package
    if not selected or not any(p.get('source') for p in selected.values()):
        raise ValueError('empty external Linux package selection')
    return [selected[key] for key in sorted(selected)]


def notice_name(name):
    upper = name.upper()
    return any(upper == prefix or upper.startswith((prefix + '.', prefix + '-', prefix + '_'))
               for prefix in ('LICENSE', 'LICENCE', 'COPYING', 'NOTICE', 'COPYRIGHT', 'OFL', 'UNLICENSE', 'FONT-LICENSE'))


def license_candidates(package):
    root = Path(package['manifest_path']).parent.resolve(strict=True)
    found = set()
    declared = package.get('license_file')
    if declared:
        path = root / declared
        if not path.resolve().is_relative_to(root) or path.is_symlink() or not path.is_file():
            raise ValueError('invalid or unavailable declared license file: ' + package['name'])
        found.add(path)
    # Include nested bundled font/asset notices. These are candidates, not a proof
    # that every applicable copyright or native-library obligation is covered.
    for directory, dirs, files in os.walk(root, followlinks=False):
        dirs[:] = sorted(d for d in dirs if d not in ('.git', 'target') and not (Path(directory) / d).is_symlink())
        for filename in sorted(files):
            if notice_name(filename):
                path = Path(directory) / filename
                if path.is_symlink():
                    raise ValueError('symlink notice requires manual review: ' + package['name'])
                if path.is_file():
                    found.add(path)
    return root, sorted(found)


def redistribution_evidence(repo):
    tree = checked(repo, 'cargo', 'tree', '--locked', '--offline', '--target', TARGET,
                   '-p', 'copperlid-cli', '-p', 'copperlid-gui', '--edges', 'normal,build',
                   '--prefix', 'none', '--format', '{p}', timeout=90)
    metadata = json.loads(checked(repo, 'cargo', 'metadata', '--locked', '--offline',
                                  '--format-version', '1', '--filter-platform', TARGET, timeout=90))
    packages = [p for p in linux_packages(tree, metadata['packages']) if p.get('source')]
    lines = [f'Selected external Linux build/runtime packages: {len(packages)}',
             'Review candidates only; includes build-only dependencies, not a binary SBOM.',
             'Candidate texts are decoded as UTF-8, with report indentation and normalized line endings; hashes refer to original bytes. No license choice is made.', '']
    missing = []
    size = 0
    for package in packages:
        name = f"{package['name']} {package['version']}"
        lines.append(f"{name} | {package.get('license') or 'UNDECLARED'}")
        try:
            root, paths = license_candidates(package)
            if not paths:
                missing.append(name + ': no candidate text found')
            for path in paths:
                data = path.read_bytes() if path.stat().st_size <= 512 * 1024 else None
                if data is None or len(data) > 512 * 1024 or size + len(data) > 24 * 1024 * 1024:
                    raise ValueError('notice exceeds review size budget')
                size += len(data)
                content = data.decode('utf-8-sig')
                lines.extend([f'  FILE {path.relative_to(root)} | SHA256 {hashlib.sha256(data).hexdigest()}',
                              *['    ' + line for line in content.splitlines()], ''])
        except (OSError, ValueError) as error:
            missing.append(name + ': ' + str(error))
        lines.append('')
    lines.extend(['Packages requiring extra notice review: ' + str(len(missing)), *missing,
                  'Review actual applicable license texts, attribution, embedded fonts/assets, native libraries and packaging obligations. No redistribution approval.'])
    return ('PENDING', '\n'.join(lines))


def residual_paths(repo):
    lines = ['Selected Linux normal/build reverse trees (not a reachability proof).',
             'Both RustSec entries are informational maintenance warnings with no patched version.',
             'https://rustsec.org/advisories/RUSTSEC-2024-0436.html',
             'https://rustsec.org/advisories/RUSTSEC-2026-0192.html']
    for spec in ('paste@1.0.15', 'ttf-parser@0.25.1'):
        result = command(repo, 'cargo', 'tree', '--locked', '--offline', '--target', TARGET,
                         '--edges', 'normal,build', '-i', spec, timeout=90)
        lines.append(f'--- {spec} (exit {result.returncode}) ---')
        if result.returncode:
            lines.append('Tree query not resolved; review required: ' + result.stderr[-1500:])
        elif result.stdout.strip():
            lines.append(result.stdout.strip())
        else:
            lines.append('No reverse tree printed for this target; not proof of absence from the lockfile.')
            if result.stderr.strip():
                lines.append(result.stderr[-1500:])
    lines.append('Keep advisories visible. Document acceptance or remediation before release; rerun fresh audit separately.')
    return '\n'.join(lines)


def native_links(repo, binaries):
    if not shutil.which('readelf'):
        return 'readelf unavailable; native library review pending (binutils).'
    lines = ['Direct ELF NEEDED entries only; not a complete runtime dependency or license inventory.']
    for binary in binaries:
        output = checked(repo, 'readelf', '-d', str(binary))
        lines.append(binary.name + ':')
        lines.extend(line.strip() for line in output.splitlines() if '(NEEDED)' in line)
    return '\n'.join(lines)


def duration_valid(duration, attached):
    return 5 <= duration <= (1800 if attached else 45)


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
    parser.add_argument('--duration', type=int, default=12, metavar='SECONDS', help='5-45 for finite CLI; 5-1800 for attached process.')
    parser.add_argument('--kind', choices=('gui', 'tui'), help='Label and verify an attached GUI or TUI executable; stable report name.')
    parser.add_argument('--release-review', action='store_true', help='Collect private redistribution candidates and dependency paths; no approval implied.')
    parser.add_argument('--audit', action='store_true', help='Explicitly allow cargo-audit to update/query RustSec (network may be used).')
    parser.add_argument('--pid', type=int, help='Observe an already running Copperlid release CLI/TUI/GUI; never terminate it.')
    args = parser.parse_args()
    if args.pid is not None and (args.pid <= 0 or args.audit or args.release_review):
        parser.error('--pid requires a positive PID and cannot be combined with --audit or --release-review')
    if args.kind and args.pid is None:
        parser.error('--kind requires --pid')
    if args.release_review and args.audit:
        parser.error('run --audit separately to retain its own report')
    if not duration_valid(args.duration, args.pid is not None):
        parser.error('duration must be 5-45 seconds for CLI or 5-1800 for attached processes')
    if os.getuid() == 0 or os.getuid() != os.geteuid():
        parser.error('run as an ordinary Linux user, not root or setuid')
    os.umask(0o077)
    repo = Path(checked(Path.cwd(), 'git', 'rev-parse', '--show-toplevel').strip()).resolve()
    suffix = 'release-review' if args.release_review else 'quality-' + args.kind if args.kind else f'quality-pid-{args.pid}' if args.pid is not None else 'quality'
    path = report_path(repo, suffix)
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
        if args.release_review:
            for label, fn in [('Residual dependency paths', lambda: residual_paths(repo)),
                              ('Native ELF dependencies', lambda: native_links(repo, (cli, gui)))]:
                try:
                    record(label, 'PENDING', fn())
                except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError) as error:
                    record(label, 'PENDING', str(error))
            try:
                status, detail = redistribution_evidence(repo)
                record('Redistribution notice candidates', status, detail)
            except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError) as error:
                record('Redistribution notice candidates', 'PENDING', str(error))
        elif args.pid is not None:
            def attach():
                start = observe(args.pid)[1]
                executable = Path(f'/proc/{args.pid}/exe')
                allowed = (gui,) if args.kind == 'gui' else (cli,) if args.kind == 'tui' else (cli, gui)
                if not any(os.path.samefile(executable, binary) for binary in allowed):
                    raise ValueError('PID is not a matching current release executable')
                if args.kind == 'tui':
                    argv = (Path('/proc') / str(args.pid) / 'cmdline').read_bytes().split(b'\0')
                    if b'tui' not in argv[1:]:
                        raise ValueError('selected CLI is not running the tui command')
                result = measure(args.pid, args.duration, expected_start=start)
                if observe(args.pid)[1] != start or not any(os.path.samefile(executable, binary) for binary in allowed):
                    raise ValueError('process identity or executable changed')
                return json.dumps(result, indent=2)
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
    if args.release_review or (args.audit and '## RustSec advisory review — PASS' not in lines):
        return 2
    return 0


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        print(f'ERROR: {error}')
        raise SystemExit(2) from error
