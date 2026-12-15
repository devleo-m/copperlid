#!/usr/bin/env bash
# Copperlid — local validation and complete diagnostic report.
# Usage: bash copperlid-validate.sh [--install-deps] [--repo PATH]
set -u
set -o pipefail

install_deps=0
repo="$PWD"
while (($#)); do
    case "$1" in
        --install-deps) install_deps=1; shift ;;
        --repo) if (($# < 2)); then echo 'Missing path after --repo.' >&2; exit 2; fi
                repo="$2"; shift 2 ;;
        -h|--help) printf '%s\n' 'Usage: bash copperlid-validate.sh [--install-deps] [--repo PATH]' 'Run from the Copperlid repository root, or provide --repo.' 'Use --install-deps on Ubuntu to install native GUI build prerequisites.'; exit 0 ;;
        *) printf 'Unknown argument: %s\n' "$1" >&2; exit 2 ;;
    esac
done
if ! cd -- "$repo" || [[ ! -f Cargo.toml || ! -d crates/cli ]] || ! git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    echo 'Run this script from the Copperlid repository root (or use --repo PATH).' >&2
    exit 2
fi
repo_root=$(git rev-parse --show-toplevel) || exit 2
cd -- "$repo_root" || exit 2
if [[ ! -f Cargo.toml || ! -d crates/cli ]]; then
    echo 'Copperlid workspace not found.' >&2; exit 2
fi
# Outside the repository, so reports cannot accidentally be committed.
report_dir="${HOME}/copperlid-reports"
mkdir -p -- "$report_dir" || exit 2
report=$(mktemp "$report_dir/copperlid-validation-$(date +%Y%m%d-%H%M%S)-XXXXXX.txt") || exit 2
# Preserve console streams for the final log-writing error message.
export CARGO_TERM_COLOR=never NO_COLOR=1 GIT_PAGER=cat PAGER=cat
branch=$(git branch --show-current) || exit 2
branch=${branch:-detached}
# Replace slashes and other unsuitable filename characters, without interpreting them.
branch_name=$(printf '%s' "$branch" | LC_ALL=C sed 's/[^A-Za-z0-9._-]/-/g') || exit 2
report_md_dir="$repo_root/document"
if [[ -L "$report_md_dir" || ( -e "$report_md_dir" && ! -d "$report_md_dir" ) ]]; then
    echo 'Unsafe report directory; expected a real document/ directory.' >&2
    exit 2
fi
mkdir -p -- "$report_md_dir" || exit 2
report_md="$report_md_dir/report-$branch_name.md"
if [[ -L "$report_md" || ( -e "$report_md" && ! -f "$report_md" ) ]]; then
    echo 'Unsafe Markdown report destination.' >&2
    exit 2
fi
if ! git check-ignore -q -- "$report_md"; then
    echo 'Markdown report must be ignored by Git before validation.' >&2
    exit 2
fi

validate() {
    local failures=0 passes=0 skips=0 rc=0 build_ok=0
    local -a failed_steps=()
    run() {
        local name="$1" result
        shift
        printf '\n========== %s ==========\n' "$name"
        printf '$'; printf ' %q' "$@"; printf '\n'
        "$@"
        result=$?
        if ((result == 0)); then
            printf '[PASS] %s\n' "$name"
            passes=$((passes + 1))
        else
            printf '[FAIL] %s (exit %d)\n' "$name" "$result"
            failures=$((failures + 1))
            failed_steps+=("$name (exit $result)")
        fi
        return "$result"
    }
    skip() {
        printf '\n[SKIP] %s — %s\n' "$1" "$2"
        skips=$((skips + 1))
    }
    printf 'COPPERLID — VALIDATION REPORT\nDate: %s\nRepository: %s\nReport: %s\n' "$(date -Is)" "$PWD" "$report"
    run 'System' uname -srmo
    run 'Rust version' rustc --version
    run 'Cargo version' cargo --version
    run 'Branch' git --no-pager branch --show-current
    run 'Current commit' git --no-pager log -1 --format='%h %s'
    run 'Initial Git status' git --no-pager status --short

    if ((install_deps)); then
        if command -v apt-get >/dev/null 2>&1 && command -v sudo >/dev/null 2>&1; then
            if run 'APT update' sudo apt-get update; then
                run 'GUI system dependencies' sudo apt-get install -y build-essential pkg-config libgl1-mesa-dev libegl1-mesa-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev
            else
                skip 'GUI system dependencies' 'APT update failed'
            fi
        else
            printf '\n[FAIL] APT prerequisites: apt-get or sudo unavailable\n'
            failures=$((failures + 1)); failed_steps+=('APT prerequisites')
        fi
    else
        skip 'APT update and installation' 'optional; use --install-deps if needed'
    fi

    run 'Cargo check (locked)' cargo check --workspace --locked
    if [[ -f crates/gui/Cargo.toml ]]; then
        run 'GUI dependency tree' cargo tree --locked -p copperlid-gui
    else
        skip 'GUI dependency tree' 'GUI crate not present'
    fi
    run 'Format source' cargo fmt --all
    run 'Format check' cargo fmt --all -- --check
    run 'Clippy' cargo clippy --workspace --all-targets --locked -- -D warnings
    run 'Workspace tests' cargo test --workspace --locked
    run 'Python quality and release tooling tests' python3 -B -m unittest discover -s script -p 'test_copperlid_*.py'
    if run 'Release build' cargo build --workspace --release --locked; then build_ok=1; fi
    run 'Git diff check' git --no-pager diff --check
    run 'Staged diff check' git --no-pager diff --cached --check

    if ((build_ok)); then
        # cargo run uses the configured target directory and avoids stale executables.
        run 'BM-012 local baseline (advisory scan separate)' python3 -B script/copperlid_quality.py
        run 'CLI version' cargo run --release --locked -p copperlid-cli -- --version
        run 'CLI help' cargo run --release --locked -p copperlid-cli -- --help
        run 'CLI Portuguese help' cargo run --release --locked -p copperlid-cli -- --lang pt-BR --help
        run 'CLI Spanish help' cargo run --release --locked -p copperlid-cli -- --lang es --help
        run 'CLI Portuguese inventory' cargo run --release --locked -p copperlid-cli -- --lang pt-BR info
        run 'CLI monitor (one finite sample)' cargo run --release --locked -p copperlid-cli -- monitor 1
        run 'Summary JSON Lines export' cargo run --release --locked -p copperlid-cli -- export json 2
        run 'Summary CSV export' cargo run --release --locked -p copperlid-cli -- export csv 2
        run 'Educational guide (English)' cargo run --release --locked -p copperlid-cli -- guide en
        run 'Educational guide (Portuguese)' cargo run --release --locked -p copperlid-cli -- guide pt-BR
        run 'Educational guide (Spanish)' cargo run --release --locked -p copperlid-cli -- guide es
        if [[ -f crates/gui/Cargo.toml ]]; then
            run 'GUI help (no window)' cargo run --release --locked -p copperlid-gui -- --help
            run 'GUI version (no window)' cargo run --release --locked -p copperlid-gui -- --version
            run 'GUI Portuguese help' cargo run --release --locked -p copperlid-gui -- --lang pt-BR --help
            run 'GUI Spanish help' cargo run --release --locked -p copperlid-gui -- --lang es --help
        else
            skip 'GUI smoke tests' 'GUI crate not present'
        fi
    else
        skip 'CLI and GUI smoke tests' 'release build failed; avoid stale binaries'
    fi
    run 'Final Git status' git --no-pager status --short
    run 'Diff summary' git --no-pager diff --stat
    run 'Staged diff summary' git --no-pager diff --cached --stat
    printf '\n========== SUMMARY ==========\nPASS: %d\nFAIL: %d\nSKIP: %d\n' "$passes" "$failures" "$skips"
    if ((failures)); then
        printf 'Failed steps:\n'; printf ' - %s\n' "${failed_steps[@]}"
        printf 'RESULT: FAILED\n'; rc=1
    else
        printf 'RESULT: PASSED (automated checks only)\n'
    fi
    printf 'Manual GUI/TUI interaction is not tested by this script.\nReport: %s\n' "$report"
    return "$rc"
}

# Capture stdout AND stderr while keeping live output. Preserve the status of
# validation separately from tee, including failure to write the report.
validate 2>&1 | tee -- "$report"
statuses=("${PIPESTATUS[@]}")
if ((statuses[1] != 0)); then
    printf '\nERROR: could not save the complete report: %s\n' "$report" >&2
    exit 2
fi
# Indented Markdown code block preserves raw stdout/stderr without interpreting log text.
md_tmp=$(mktemp "$report_md_dir/.report-XXXXXX") || exit 2
if ! { printf '# Copperlid validation — %s\n\n' "$branch"; printf 'Local diagnostic report. Review before sharing.\n\n'; sed 's/^/    /' "$report"; } > "$md_tmp"; then
    rm -f -- "$md_tmp"
    printf 'ERROR: could not write Markdown report; TXT retained: %s\n' "$report" >&2
    exit 2
fi
if ! mv -T -- "$md_tmp" "$report_md"; then
    rm -f -- "$md_tmp"
    printf 'ERROR: could not publish Markdown report; TXT retained: %s\n' "$report" >&2
    exit 2
fi
printf '\nSaved TXT: %s\nSaved Markdown: %s\n' "$report" "$report_md"
exit "${statuses[0]}"
