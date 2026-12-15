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
import urllib.request
from datetime import datetime, timezone

import copperlid_quality as quality

LABEL = 'PRIVATE RELEASE CANDIDATE — NOT APPROVED FOR REDISTRIBUTION'
LIMIT = 512 * 1024

# Exact Git tree entries from the package VCS revisions, not moving branches.
# Only these text files may be fetched. Git blob IDs and sizes were checked
# against the upstream trees; SHA-256 of the received bytes is also inventoried.
EGUI_REV = '1669e52a7ccfc3489c1b0999b9ed48894a0b3887'
EGUI_ROOT = (
    ('LICENSE-MIT', 1092, '673ea5f0505d6fa65c6a2b6a753c93b8e19d11b9'),
    ('LICENSE-APACHE', 10850, '11069edd79019f7dafbe3138841cf289209270dd'),
)
FONT_PREFIX = 'crates/epaint_default_fonts/fonts/'
FONT_TEXTS = tuple((FONT_PREFIX + name, size, sha) for name, size, sha in (
    ('Hack-Regular.txt', 3734, 'b0ec74488ab8a68acc95060414c7790a44a27172'),
    ('OFL.txt', 4301, 'd952d62c065f3f35fb83a173496e90b21525aef3'),
    ('UFL.txt', 4673, 'ae78a8f94eae372cb1ca4e14b67244342fce604e'),
    ('emoji-icon-font-mit-license.txt', 1069, '99016e120b21a6c77e3388d415968eaf6b504b4a'),
))
FONT_BINARIES = (
    ('Hack-Regular.ttf', 309408, '92a90cb06e0535afa79f6cba26ceece15a7f7959'),
    ('NotoEmoji-Regular.ttf', 418804, '19b7badf4afe64dae28cd64fc506b95291bb8b03'),
    ('Ubuntu-Light.ttf', 361676, '0e9f90d7cb13b3c816150ceae52bce1c91375e11'),
    ('emoji-icon-font.ttf', 317864, '806408328a74c59c8e728eeb0d4fa9ed4c84bd2f'),
)
UPSTREAM = {
    (name, '0.31.1'): ('emilk/egui', EGUI_REV, EGUI_ROOT)
    for name in ('ecolor', 'eframe', 'egui', 'egui-winit', 'egui_glow', 'emath', 'epaint')
}
UPSTREAM.update({
    ('epaint_default_fonts', '0.31.1'): ('emilk/egui', EGUI_REV, EGUI_ROOT + FONT_TEXTS),
    ('gl_generator', '0.14.0'): ('rust-windowing/gl-rs', 'ea503e8d5fb6d73c6030e6191ce738cd3bf3433e',
                                (('LICENSE', 11358, 'd645695673349e3947e8e5ae42332d0ac3164cd7'),)),
    ('khronos_api', '3.1.0'): ('rust-windowing/gl-rs', 'f150967b1c44ae888e6676f93f639ebc82771bdc',
                               (('LICENSE', 11358, 'd645695673349e3947e8e5ae42332d0ac3164cd7'),)),
    ('profiling', '1.0.18'): ('aclysma/profiling', '8271551172eb6fa4cba47369aedd93790c623df9', (
        ('LICENSE-MIT', 1093, '6a84e059ad8b43e03c2b06bc2af4dc1d8442808d'),
        ('LICENSE-APACHE', 10818, '139dce95d473c201a8561ef17536314d8b8cda65'),
    )),
})


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        raise ValueError('redirect rejected for pinned upstream text')


def check_blob(data, size, blob):
    # SHA-1 is Git's upstream object identity, not a standalone security claim.
    actual = hashlib.sha1(f'blob {len(data)}\0'.encode() + data, usedforsecurity=False).hexdigest()
    if len(data) != size or actual != blob:
        raise ValueError('pinned upstream blob does not match size and Git identity')
    return data


def fetch_text(repo, revision, pin, cache):
    path, size, blob = pin
    url = f'https://raw.githubusercontent.com/{repo}/{revision}/{path}'
    if url not in cache:
        request = urllib.request.Request(url, headers={'User-Agent': 'Copperlid-notice-review/0.1', 'Accept-Encoding': 'identity'})
        with urllib.request.build_opener(NoRedirect()).open(request, timeout=25) as response:
            if response.geturl() != url:
                raise ValueError('unexpected upstream URL')
            data = check_blob(response.read(size + 1), size, blob)
        data.decode('utf-8', errors='strict')
        cache[url] = data
    return check_blob(cache[url], size, blob), url


def font_names(data):
    # Read only the bounded TrueType name table, never execute or render fonts.
    if len(data) < 12 or data[:4] != b'\x00\x01\x00\x00':
        raise ValueError('unexpected TrueType header')
    count = struct.unpack_from('>H', data, 4)[0]
    if count > 128 or 12 + count * 16 > len(data):
        raise ValueError('invalid TrueType directory')
    names = None
    for i in range(count):
        tag, _, offset, length = struct.unpack_from('>4sIII', data, 12 + i * 16)
        if tag == b'name':
            if names is not None or length < 6 or offset + length > len(data):
                raise ValueError('invalid TrueType name table')
            names = data[offset:offset + length]
    if names is None:
        raise ValueError('font name table missing')
    fmt, count, start = struct.unpack_from('>HHH', names)
    if fmt not in (0, 1) or count > 4096 or 6 + count * 12 > start or start > len(names):
        raise ValueError('invalid TrueType name records')
    fields = {0: 'copyright', 1: 'family', 6: 'postscript_name', 13: 'license_description', 14: 'license_url'}
    result = {}
    for i in range(count):
        platform_id, encoding, _, name_id, length, offset = struct.unpack_from('>HHHHHH', names, 6 + i * 12)
        if name_id not in fields:
            continue
        if start + offset + length > len(names):
            raise ValueError('TrueType string outside name table')
        if platform_id == 0 or (platform_id == 3 and encoding in (0, 1, 10)):
            codec = 'utf-16-be'
        elif platform_id == 1 and encoding == 0:
            codec = 'mac_roman'
        else:
            continue
        value = names[start + offset:start + offset + length].decode(codec, errors='strict').strip('\x00 \r\n')
        if value:
            result.setdefault(fields[name_id], set()).add(value)
    # Name ID 0 is optional for recovery purposes. Missing or unsupported
    # embedded attribution is reported separately, never invented.
    return {key: sorted(values) for key, values in sorted(result.items())}


def recover_notices(package, root, row, cache):
    identity = (package['name'], package['version'])
    upstream_repo, revision, pins = UPSTREAM[identity]
    if package.get('source') != 'registry+https://github.com/rust-lang/crates.io-index':
        raise ValueError('unexpected package registry for pinned recovery')
    if row.get('vcs', {}).get('git', {}).get('sha1') != revision:
        raise ValueError('package VCS identity differs from pinned upstream revision')
    recovered = []
    for pin in pins:
        path, size, blob = pin
        # Reuse verified font notice bytes from the local crate when present.
        local = root / 'fonts' / Path(path).name if path.startswith(FONT_PREFIX) else None
        url = f'https://raw.githubusercontent.com/{upstream_repo}/{revision}/{path}'
        if local is not None and local.is_file():
            if not local.resolve().is_relative_to(root):
                raise ValueError('font notice escapes crate')
            data = check_blob(regular(local, LIMIT), size, blob)
            data.decode('utf-8', errors='strict')
        else:
            data, url = fetch_text(upstream_repo, revision, pin, cache)
        recovered.append((path, data, {'upstream_url': url, 'git_blob': blob, 'upstream_revision': revision}))
    if identity[0] == 'epaint_default_fonts':
        metadata = []
        for name, size, blob in FONT_BINARIES:
            local = root / 'fonts' / name
            if not local.resolve().is_relative_to(root):
                raise ValueError('font binary escapes crate')
            try:
                data = check_blob(regular(local, LIMIT), size, blob)
                names = font_names(data)
            except (OSError, ValueError, struct.error) as error:
                raise ValueError(f'{name}: {error}') from error
            metadata.append({'font': name, 'git_blob': blob, 'sha256': digest(data), 'names': names,
                             'embedded_copyright': 'found' if names.get('copyright') else 'not found by reader'})
        text = (json.dumps(metadata, indent=2, ensure_ascii=True) + '\n').encode()
        recovered.append(('font-name-metadata.json', text, {
            'derived_from_verified_font_name_tables': True, 'upstream_revision': revision,
            'font_attribution': [{'font': item['font'], 'embedded_copyright': item['embedded_copyright']}
                                 for item in metadata],
        }))
    return recovered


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


def notice_files(packages, recover=False):
    files, missing, rows = {}, [], []
    cache = {}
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
            if recover and (name, version) in UPSTREAM:
                for path, data, source in recover_notices(package, root, row, cache):
                    total += len(data)
                    if total > 24 * 1024 * 1024:
                        raise ValueError('notice collection exceeds limit')
                    rel = safe_name(f'THIRD-PARTY-CANDIDATES/{key}/upstream/{path}')
                    if rel in files:
                        raise ValueError('duplicate upstream notice path')
                    files[rel] = (data, 0o644)
                    row['files'].append({'path': rel, 'sha256': digest(data), **source})
                row['pinned_recovery_complete'] = True
            if not row['files']:
                raise ValueError('no candidate text found')
        except (OSError, ValueError, TypeError, KeyError, struct.error) as error:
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
    parser.add_argument('--recover-notices', action='store_true', help='Fetch only pinned upstream license texts and verify embedded font notices')
    parser.add_argument('--skip-interface-measurements', action='store_true', help='Do not repeat interface measurements; retain earlier evidence separately')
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
        notices, rows, missing = notice_files(packages, recover=args.recover_notices)
        files.update(notices)
        files['NOTICE-INVENTORY.json'] = ((json.dumps({'packages': rows, 'missing': missing}, indent=2) + '\n').encode(), 0o644)
        if (repo / 'docs/RELEASE-0.1.0.md').is_file():
            files['RELEASE-REVIEW.md'] = (regular(repo / 'docs/RELEASE-0.1.0.md', LIMIT), 0o644)
        files['PRIVATE-CANDIDATE.txt'] = ((LABEL + '\nIncludes unreviewed license candidates, not final redistribution notices.\nDo not upload or distribute.\n').encode(), 0o644)
        record('Redistribution candidates', 'PENDING', f'{len(rows)} selected external packages; {len(notices)} candidate files; {len(missing)} require extra review.\n' + '\n'.join(missing))
        if args.recover_notices:
            completed = {(r['package'], r['version']) for r in rows if r.get('pinned_recovery_complete')}
            unresolved = sorted(set(UPSTREAM) - completed)
            record('Pinned upstream notice recovery', 'FAIL' if missing or unresolved else 'PASS',
                   f'{len(completed)}/{len(UPSTREAM)} pinned packages verified.\n' +
                   '\n'.join(f'{name} {version}: verified' for name, version in sorted(completed)) +
                   ('\nUnresolved: ' + str(unresolved) if unresolved else '') +
                   '\nThis is text recovery, not a license compliance determination.')
        if args.recover_notices:
            font_review = [item for row in rows for entry in row['files']
                           for item in entry.get('font_attribution', [])]
            record('Font attribution review', 'PENDING',
                   ('\n'.join(f"{item['font']}: embedded copyright {item['embedded_copyright']}"
                              for item in font_review) if font_review else 'Verified font metadata unavailable.') +
                   '\nRecovery of verified bytes is separate from attribution approval. Review accompanying '
                   'license texts and resolve missing copyright notices from authoritative sources before distribution.')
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
            if args.skip_interface_measurements:
                record('Interface measurements', 'PENDING', 'Not repeated: see BM-013 evidence for previous idle samples; normal GUI exit and longer stability remain unverified.')
            else:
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
