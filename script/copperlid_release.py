#!/usr/bin/env python3
"""Prepare a private Linux x86-64 release candidate; never publish or install it."""
import argparse
import fcntl
import gzip
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import platform
import pty
import re
import select
import shutil
import stat
import struct
import subprocess
import tarfile
import tempfile
import termios
import threading
from datetime import datetime, timezone

import copperlid_quality as quality

LABEL = 'PRIVATE RELEASE CANDIDATE — NOT APPROVED FOR REDISTRIBUTION'
LIMIT = 512 * 1024


def digest(data):
    return hashlib.sha256(data).hexdigest()


def regular(path, limit):
    path = Path(path)
    if path.is_symlink() or not path.is_file():
        raise ValueError(f'not a regular file: {path.name}')
    if path.stat().st_size > limit:
        raise ValueError(f'file too large: {path.name}')
    data = path.read_bytes()
    if len(data) > limit:
        raise ValueError(f'file too large: {path.name}')
    return data


def safe_name(name):
    path = PurePosixPath(name)
    if path.is_absolute() or not path.parts or any(p in ('.', '..') for p in path.parts) or str(path) != name or '\\' in name:
        raise ValueError('unsafe archive path')
    return name


def notice_files(packages):
    files, missing, rows = {}, [], []
    total = 0
    for package in packages:
        if not package.get('source'):
            continue
        name, version = package['name'], package['version']
        if not re.fullmatch(r'[A-Za-z0-9_-]+', name) or not re.fullmatch(r'[A-Za-z0-9.+-]+', version):
            raise ValueError('unexpected package identity')
        key = f'{name}-{version}'
        row = {'package': name, 'version': version, 'license': package.get('license'),
               'repository': package.get('repository'), 'source': package.get('source'), 'files': []}
        try:
            root, paths = quality.license_candidates(package)
            vcs = root / '.cargo_vcs_info.json'
            if vcs.exists():
                row['vcs'] = json.loads(regular(vcs, 65536))
            if not paths:
                raise ValueError('no candidate text found')
            for path in paths:
                if not path.resolve().is_relative_to(root):
                    raise ValueError('notice escapes package')
                data = regular(path, LIMIT)
                total += len(data)
                if total > 24 * 1024 * 1024:
                    raise ValueError('notice collection exceeds limit')
                rel = safe_name(f'THIRD-PARTY-CANDIDATES/{key}/{path.relative_to(root).as_posix()}')
                if rel in files:
                    raise ValueError('duplicate notice path')
                files[rel] = (data, 0o644)
                row['files'].append({'path': rel, 'sha256': digest(data)})
        except (OSError, ValueError, TypeError) as error:
            missing.append(f'{key}: {error}')
        rows.append(row)
    if not rows:
        raise ValueError('no external packages selected')
    return files, rows, missing


def write_archive(path, files):
    # Fixed ownership, mtime and ordering; reproducible for identical input bytes.
    with path.open('xb') as raw, gzip.GzipFile(filename='', fileobj=raw, mode='wb', mtime=0) as zipped:
        with tarfile.open(fileobj=zipped, mode='w', format=tarfile.PAX_FORMAT) as tar:
            for name, (data, mode) in sorted(files.items()):
                safe_name(name)
                if mode not in (0o644, 0o755):
                    raise ValueError('unexpected archive mode')
                info = tarfile.TarInfo(name)
                info.size, info.mode, info.mtime = len(data), mode, 0
                tar.addfile(info, io.BytesIO(data))


def verify_extract(path, files, directory):
    # Do not use extractall; only materialize known regular members with verified bytes.
    seen = set()
    with tarfile.open(path, 'r:gz') as tar:
        for info in tar:
            name = safe_name(info.name)
            if name not in files or name in seen or not info.isfile():
                raise ValueError('unexpected archive member')
            data, mode = files[name]
            if info.size != len(data) or info.mode != mode or tar.extractfile(info).read() != data:
                raise ValueError('archive verification failed')
            destination = directory / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            with destination.open('xb') as out:
                out.write(data)
            destination.chmod(mode)
            seen.add(name)
    if seen != set(files):
        raise ValueError('incomplete archive')


def smoke(directory, version):
    results = []
    for binary in ('copperlid', 'copperlid-gui'):
        executable = str(directory / 'bin' / binary)
        output = quality.checked(directory, executable, '--version').strip()
        if output != f'{binary} {version}':
            raise ValueError('unexpected packaged version: ' + output)
        for lang in ('en', 'pt-BR', 'es'):
            text = quality.checked(directory, executable, '--lang', lang, '--help')
            if '--lang' not in text:
                raise ValueError('packaged help missing language option')
        results.append(output + ': version and three help languages passed')
    results.append(quality.verify_exports(directory, directory / 'bin/copperlid'))
    return '\n'.join(results)


def drain_terminal(fd, stop):
    while not stop.is_set():
        try:
            if select.select([fd], [], [], 0.1)[0] and not os.read(fd, 65536):
                break
        except OSError:
            break


def stop_child(child):
    if child.poll() is None:
        child.terminate()
        try:
            child.wait(timeout=5)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait(timeout=5)


def interface_sample(directory, kind, duration):
    child = None
    master = slave = None
    reader = None
    stop = threading.Event()
    try:
        if kind == 'tui':
            master, slave = pty.openpty()
            fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 30, 100, 0, 0))
            child = subprocess.Popen([str(directory / 'bin/copperlid'), '--lang', 'pt-BR', 'tui'],
                                     cwd=directory, stdin=slave, stdout=slave, stderr=slave,
                                     env={**os.environ, 'TERM': 'xterm-256color'})
            os.close(slave)
            slave = None
            reader = threading.Thread(target=drain_terminal, args=(master, stop), daemon=True)
            reader.start()
        elif kind == 'gui':
            if not (os.environ.get('DISPLAY') or os.environ.get('WAYLAND_DISPLAY')):
                raise ValueError('desktop display unavailable')
            child = subprocess.Popen([str(directory / 'bin/copperlid-gui'), '--lang', 'pt-BR'],
                                     cwd=directory, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                     stderr=subprocess.DEVNULL)
        else:
            raise ValueError('unknown interface')
        result = quality.measure(child.pid, duration, child)
        if kind == 'tui':
            os.write(master, b'q')
            if child.wait(timeout=5) != 0:
                raise ValueError('TUI quit failed')
            result['normal_exit'] = True
        else:
            # This test owns the spawned child. No pre-existing process is signaled.
            # A controlled termination is not a normal window-close test.
            stop_child(child)
            result['normal_exit'] = 'not tested; test-owned process stopped'
        return json.dumps(result, indent=2)
    finally:
        if child is not None:
            stop_child(child)
        stop.set()
        if reader is not None:
            reader.join(timeout=1)
        for fd in (master, slave):
            if fd is not None:
                os.close(fd)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--audit', action='store_true', help='Allow RustSec database network refresh')
    parser.add_argument('--duration', type=int, default=120, help='Seconds per interface, 5–1800')
    args = parser.parse_args()
    if not 5 <= args.duration <= 1800:
        parser.error('duration must be 5–1800 seconds')
    if platform.system() != 'Linux' or platform.machine() != 'x86_64' or os.getuid() == 0 or os.getuid() != os.geteuid():
        parser.error('requires an ordinary Linux x86-64 user')
    os.umask(0o077)
    repo = Path(quality.checked(Path.cwd(), 'git', 'rev-parse', '--show-toplevel').strip()).resolve()
    report = quality.report_path(repo, 'release-candidate')
    lines = ['# Copperlid BM-013 — private release candidate', '', LABEL, '',
             'UTC: ' + datetime.now(timezone.utc).isoformat(), '',
             'Commit: ' + quality.checked(repo, 'git', 'rev-parse', 'HEAD').strip(), '',
             'Local build may include uncommitted changes. No publication or installation performed.', '']
    statuses = []

    def record(label, status, detail):
        statuses.append(status)
        lines.extend([f'## {label} — {status}', '', *['    ' + line for line in str(detail).splitlines()], ''])
        quality.save_report(report, lines)
        print(f'[{status}] {label}', flush=True)

    try:
        metadata = json.loads(quality.checked(repo, 'cargo', 'metadata', '--locked', '--offline', '--format-version', '1', '--filter-platform', quality.TARGET, timeout=90))
        version = next((p['version'] for p in metadata['packages'] if p['name'] == 'copperlid-cli' and not p.get('source')), '')
        if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', version):
            raise ValueError('unexpected workspace version')
        target = Path(metadata['target_directory']) / 'release'
        files = {}
        for name in ('copperlid', 'copperlid-gui'):
            binary = target / name
            if not os.access(binary, os.X_OK) or binary.stat().st_mode & 0o6000:
                raise ValueError('missing executable or elevated mode; run validation first')
            data = regular(binary, 128 * 1024 * 1024)
            if data[:6] != b'\x7fELF\x02\x01' or data[18:20] != b'\x3e\x00':
                raise ValueError('expected Linux x86-64 ELF')
            files['bin/' + name] = (data, 0o755)
        for name in ('README.md', 'LICENSE'):
            files[name] = (regular(repo / name, LIMIT), 0o644)
        tree = quality.checked(repo, 'cargo', 'tree', '--locked', '--offline', '--target', quality.TARGET,
                               '-p', 'copperlid-cli', '-p', 'copperlid-gui', '--edges', 'normal,build',
                               '--prefix', 'none', '--format', '{p}', timeout=90)
        packages = quality.linux_packages(tree, metadata['packages'])
        notices, rows, missing = notice_files(packages)
        files.update(notices)
        files['NOTICE-INVENTORY.json'] = ((json.dumps({'packages': rows, 'missing': missing}, indent=2) + '\n').encode(), 0o644)
        files['PRIVATE-CANDIDATE.txt'] = ((LABEL + '\nIncludes unreviewed license candidates, not final redistribution notices.\nDo not upload or distribute.\n').encode(), 0o644)
        record('Redistribution candidates', 'PENDING', f'{len(rows)} selected external packages; {len(notices)} candidate files; {len(missing)} require extra review.\n' + '\n'.join(missing))
        # Keep exact upstream repository and package VCS provenance outside the giant text report.
        provenance = [{'package': r['package'], 'version': r['version'], 'repository': r['repository'], 'vcs': r.get('vcs')} for r in rows if not r['files']]
        record('Missing notice provenance', 'PENDING', json.dumps(provenance, indent=2))
        destination = Path.home() / 'copperlid-reports' / 'release-candidates'
        if destination.resolve().is_relative_to(repo):
            raise ValueError('candidate output must be outside the repository')
        destination.mkdir(parents=True, exist_ok=True)
        output = Path(tempfile.mkdtemp(prefix=f'copperlid-{version}-', dir=destination))
        archive = output / f'copperlid-{version}-linux-x86_64-PRIVATE.tar.gz'
        write_archive(archive, files)
        sha = digest(archive.read_bytes())
        (output / 'SHA256SUMS').write_text(f'{sha}  {archive.name}\n', encoding='utf-8')
        record('Private candidate archive', 'PASS', f'{archive}\nSHA256: {sha}\nRegular files: {len(files)}')
        with tempfile.TemporaryDirectory(prefix='verify-', dir=output) as tmp:
            extracted = Path(tmp)
            verify_extract(archive, files, extracted)
            record('Extracted package smoke', 'PASS', smoke(extracted, version))
            record('Native ELF review', 'PENDING', quality.native_links(repo, (extracted / 'bin/copperlid', extracted / 'bin/copperlid-gui')))
            for kind in ('tui', 'gui'):
                print(f'Measuring test-owned {kind.upper()} for {args.duration} seconds; no manual PID needed.', flush=True)
                try:
                    record(kind.upper() + ' idle sample', 'PASS', interface_sample(extracted, kind, args.duration))
                except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
                    record(kind.upper() + ' idle sample', 'PENDING', str(error))
        if args.audit:
            try:
                status, detail = quality.advisory(repo)
                record('RustSec advisory review', status, detail)
            except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError) as error:
                record('RustSec advisory review', 'PENDING', str(error))
        else:
            record('RustSec advisory review', 'PENDING', 'Not requested.')
        record('Public release gate', 'PENDING', 'Review candidate notices and missing texts, native libraries, residual advisories, normal GUI close, longer stability and clean-machine compatibility. No public release or security certification.')
    except (OSError, ValueError, KeyError, TypeError, RuntimeError, tarfile.TarError, subprocess.SubprocessError) as error:
        record('Candidate preparation', 'FAIL', str(error))
    lines.extend(['## Summary', '', f'PASS: {statuses.count("PASS")} | FAIL: {statuses.count("FAIL")} | PENDING: {statuses.count("PENDING")}', '', LABEL])
    quality.save_report(report, lines)
    print(f'Saved Markdown: {report}', flush=True)
    return 1 if 'FAIL' in statuses else 2


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        print(f'ERROR: {error}')
        raise SystemExit(1) from error
