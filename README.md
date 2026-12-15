<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/copperlid-horizontal-dark.svg">
    <img src="assets/brand/copperlid-horizontal-light.svg" width="360" alt="Copperlid">
  </picture>
</p>

# Copperlid

**Understand your machine.**

Copperlid is an open-source educational system monitoring tool being built in Rust. Its goal is to help people understand how operating systems expose information about their computers, how metrics are calculated, and what those metrics mean.

> **Early development (pre-alpha).** The first Linux command-line prototype was validated. The Linux hardware inventory passed local and CI validation and is integrated into `development`. BM-003 finite CPU and memory sampling was validated and integrated into `development`. BM-004 storage and network measurements were integrated and passed CI and local functional checks. BM-005 process listing and tree are validated and integrated. BM-006 reusable sampling engine and shared presentation passed CI and are integrated. BM-007 terminal dashboard is functionally validated and integrated. BM-008 native desktop prototype passed automated validation and is integrated. BM-009-A summary exports and trilingual guide passed CI. BM-009-B desktop localization passed 94 local tests and post-merge CI on Linux and Windows. The desktop UX-R2 prototype is accepted for initial use; Linux local and post-merge CI passed. The project is not a finished monitoring application and has no installable release yet.

**Supported platform for V1: Linux x86-64.** Windows is planned for a future release, without a deadline.

## Current progress

| Milestone | Status |
| --- | --- |
| BM-000 — Foundation | Repository, license, documentation and brand assets present; final checks pending |
| BM-001 — Rust workspace and CI | Completed; local checks and Linux/Windows CI passed; integrated into `development` |
| BM-002 — Hardware inventory | Completed; 19 local tests, native-tool comparison, Linux/Windows CI and integration passed |
| BM-003 — CPU and memory | Completed; native smoke test, Linux/Windows PR and development CI passed |
| BM-004 — Storage and network | Integrated; local functional checks and Linux/Windows CI passed; independent disk-rate comparison pending |
| BM-005 — Processes | Completed; 60 local tests, native comparison, tree query and Linux/Windows CI passed |
| BM-006 — Engine and CLI | Completed; 68 tests per platform, Linux/Windows CI and integration passed |
| BM-007 — TUI | Functional prototype validated; additional visual refinement deferred until after release |
| BM-008 — GUI | Automated validation passed; prototype accepted; benchmarks pending |
| BM-009-A — Summary export and educational guide | CI validated |
| BM-009-B — Desktop localization | Integrated; 94 local tests; Linux/Windows post-merge CI passed |
| UX-001–007 — Desktop visual refinement | PR #13 integrated; R2 accepted as prototype; Linux CI passed, Windows educational-topic test failed |
| BM-009-C — CLI/TUI localization | Implementation prepared; validation pending |
| BM-010 / BM-011 — Windows | Deferred beyond V1 |
| BM-012–BM-014 | Linux quality, first release, educational material |

### What works today

- Rust workspace with a shared core, native collector, deterministic fake collector and CLI.
- `copperlid --help`, `copperlid --version` and `copperlid info` (native collection on Linux only).
- Compile-target operating system and architecture, available parallelism estimate, total usable physical memory and available physical memory.
- Read-only local collection from `/proc/meminfo`, without elevated privileges or network access at runtime.
- Missing measurements displayed as unavailable rather than zero.

### BM-002 inventory (validated)

- Linux distribution, kernel release, CPU vendor and model, reported logical CPUs, physical cores and packages.
- Driver-reported maximum CPU clock and deduplicated cache sizes, when available.
- Total and free swap; whole block-device capacity, rotational and removable flags.
- Missing optional inventory values are shown as unavailable. The snapshot is not live monitoring.
- Disk capacity is not filesystem free space. Filesystem usage and I/O rates are separate BM-004 measurements.

### BM-003 sampling (validated)

- `copperlid sample` collects a baseline and one measured interval; `copperlid sample 3` reports three intervals and exits automatically.
- Nominal interval: one second. Each report includes actual elapsed monotonic time, aggregate and per-logical-CPU non-idle percentages, estimated RAM use and swap use.
- CPU and memory use `/proc/stat` and `/proc/meminfo`; no repeated hardware inventory scan, background service or terminal full-screen mode.
- Missing sources, invalid counter deltas and newly observed CPUs are not reported as zero. No swap configured means zero bytes used, but an undefined percentage.
- Native Linux only; Windows still reports unsupported for collection.

### BM-004 storage and network (functionally validated)

- `sample [N]` adds per-device read/write bytes per second and completed I/O operations per second; per-interface received/transmitted bytes and rates.
- `volumes` queries selected mounted local filesystem types using `statvfs`; displays total, used, free and available space separately. Not all mounts are supported; remote, FUSE, overlay and ambiguous mounts are excluded from this first implementation.
- Interface names, mount paths and link state are local output; no MAC/IP addresses or packet content are collected. Do not publish real mount paths without review.
- Disk sequence numbers and interface identity/link state help invalidate incompatible intervals. A reset or missing baseline is unavailable, not zero. Interfaces and logical devices may overlap, so no machine-wide traffic or disk total is inferred.
- `rustix` is the first direct third-party Rust dependency, Linux-only, for safe filesystem metadata queries. A build may download dependencies; the running binary remains offline. No service or subscription is required.

### BM-005 processes (validated)

- `processes [cpu|memory|pid] [QUERY]` takes two process snapshots approximately one second apart and displays up to 30 matching rows. The default sort is CPU; numeric queries match PID, other queries match names case-insensitively.
- `tree` displays visible parent relationships in one finite scan. It includes orphaned processes and avoids recursive traversal.
- PID plus start time identifies observations. CPU percentage uses actual elapsed monotonic time per process; 100% is one logical CPU. RSS is approximate resident memory, not exclusive memory. UID is numeric real UID, and age is approximate seconds since start.
- Restricted, disappearing and malformed entries may be omitted; missing or incompatible measurements remain unavailable. The tool reads no process memory, command lines or environment variables and never stops or modifies processes.
- No new crate is introduced; the existing Linux-only `rustix` enables its `param` feature for system clock ticks and page size.

### BM-006 engine and CLI (validated)

- `sample [N]` now uses a reusable worker thread without collecting processes; `monitor [N]` uses the same worker and includes processes. Both are finite, default to one interval and accept 1–60 intervals.
- Shared engine publishes immutable frames containing previous/current observations. History retains at most 120 small global CPU/RAM/swap points. Consumers can see sequence gaps; no unbounded delivery queue or persistent history.
- `monitor [N] --json` explicitly emits one versioned JSON object per line, with measured intervals and nullable values. Process names and UIDs are omitted; PID, device and interface identifiers remain potentially sensitive. Review before sharing. No automatic export, telemetry or network transmission.
- Filesystem capacity remains an explicit `volumes` query, not part of the periodic worker. Process list sorting and text formatting are reusable in the presentation crate. Worker cancellation wakes interval waits; an in-progress native read must return before shutdown completes.
- `serde_json` is pinned for standards-compliant JSON encoding; Cargo updates the lockfile. No desktop GUI dependency or runtime service.

### BM-007 TUI (functional prototype validated)

- Run `copperlid tui` in an interactive Linux terminal (minimum 60 columns by 16 rows). It continues until explicitly closed; other commands remain finite.
- Seven views: overview, CPU, memory, storage I/O, network, processes and process tree. Overview includes up to 120 historical CPU/RAM/swap points; a dot represents unavailable data, not zero. Process CPU is 100% per logical CPU.
- `1`–`7`, Tab or left/right select a view; up/down, Page Up/Down, Home/End select rows. `/` opens process search; Enter/Esc finishes editing, `x` clears, `s` cycles CPU/memory/PID ordering. Selected row details follow the current ranked row, not a persistent process identity. Space freezes the displayed frame and history while collection continues. `q`, Esc outside search or Ctrl+C exits. Ctrl+C also exits while editing search.
- No native reads on the render thread. Disk I/O is per device and network traffic is per interface; overlapping devices/interfaces are not summed. Filesystem capacity remains an explicit `volumes` command outside the dashboard. Mount filtering and volume display improvements remain open for later visual work.
- Ratatui 0.30.2 and Crossterm 0.28.1 are pinned for a matching terminal backend. No mouse capture, process modification, network service or persisted history. The terminal guard attempts to restore raw mode, the alternate screen and cursor on ordinary exits, errors and unwinding. Forced termination or a broken terminal cannot guarantee restoration.

### BM-008 desktop GUI (automated validation passed)

- Run `copperlid-gui` on a Linux desktop; `--help` and `--version` require no display. Separate GUI binary using eframe/egui 0.31.1 and the Glow (OpenGL) backend; no browser or web server. Windows is a future platform; Linux is the only V1 target.
- Seven pages, sidebar navigation, light/dark themes, compact byte units, time-scaled CPU/RAM/swap charts with missing-data gaps, per-device I/O, per-interface traffic and process search/sort/pagination. Selection uses PID and start ticks; no process modification. Standard keyboard-focusable controls are provided; screen-reader support and comprehensive accessibility evaluation are not yet validated.
- Display pause freezes the frame/history, not the worker. Storage offers an explicit on-demand volume refresh on a second worker, with read-only images and memory filesystems hidden by default. Refresh age is the time since the UI received the result, not an atomic timestamp for every mount. No aggregate disk or network totals are inferred.
- The desktop uses a 250 ms UI polling interval and nominal one-second sampling. Slow reads may delay shutdown; the sampling and volume threads are joined, not abandoned. The volume view remains independent of display pause. No theme persistence, automated export, telemetry, paid services or new collector. Performance and appearance must be reviewed on a real display.

### BM-009-A summary export and educational guide (CI validated)

- `copperlid export json [N]` emits JSON Lines, and `copperlid export csv [N]` emits a CSV header followed by N rows (1–60, default 1). Both use the same versioned, flat summary fields. Redirect stdout to a local file explicitly. Numeric values and booleans only, with JSON null or empty CSV fields for unavailable values. No free-text cells, so formula injection through OS labels is excluded by construction.
- Summary includes global CPU/RAM/swap, counts of logical CPUs, devices, interfaces and visible/skipped processes, timing and source-error flags. No process names, PIDs, UIDs, mount paths, device/interface names or raw errors. No aggregate disk/network traffic inferred. Aggregate data can still reveal workload patterns. Existing `monitor --json` stays unchanged and contains local identifiers.
- `copperlid guide en`, `copperlid guide pt-BR`, `copperlid guide es` work without native collection or graphics. English is the default; unknown language codes are errors. Desktop localization and export actions are BM-009-B; CLI/TUI localization is BM-009-C.

### Validation evidence

| Environment | Verified behavior |
| --- | --- |
| Ubuntu 24.04.5 LTS (x86-64) | 19 tests passed, formatting and Clippy passed, release build and CLI executed; inventory compared with `lscpu`, `lscpu -C`, `free -h`, `lsblk`, `uname -r` and `/etc/os-release` |
| Ubuntu 24.04 (BM-001–BM-008 CI) | Formatting, Clippy, tests, release build and CLI version smoke test passed |
| Windows Server 2025 (BM-001–BM-008 CI) | Formatting, Clippy, tests, release build and CLI version smoke test passed; native collection remains unsupported |

CI evidence for BM-001: [master, commit `c9ad818`](https://github.com/devleo-m/copperlid/actions/runs/49057570504) and [development, commit `ed733df`](https://github.com/devleo-m/copperlid/actions/runs/49059581640). BM-002 local validation was reported for the changes published in [commit `90d33ab`](https://github.com/devleo-m/copperlid/commit/90d33abcb88023e1160321ed1ffdc68815c927fb). BM-002 integration and both CI runs passed: [PR #2](https://github.com/devleo-m/copperlid/pull/2), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49062543208) and [development CI, `18299c9`](https://github.com/devleo-m/copperlid/actions/runs/49062632552). BM-003 native output was consistent with `vmstat 1 4` and `free -b` across different observation times; three samples completed and the command exited. [PR #3](https://github.com/devleo-m/copperlid/pull/3), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49063903822) and [development CI, `e608d2e`](https://github.com/devleo-m/copperlid/actions/runs/49064297591) passed on both platforms. BM-004 was functionally exercised on Ubuntu: filesystem capacities matched `df -B1 -l` within one 4096-byte allocation change, interface inventory and byte counters were consistent with `ip -s link`, and three disk/network samples completed. [PR #4](https://github.com/devleo-m/copperlid/pull/4), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49065830453) and [development CI, `49ef7f5`](https://github.com/devleo-m/copperlid/actions/runs/49065903437) passed on Linux and Windows. Independent disk-rate comparison and formal dependency/license notice review remain open. BM-005 passed 60 local tests, formatting, Clippy, release build, process comparisons against `ps` and a finite tree query. PID/PPID/UID/state matched; RSS and age were consistent across separate observations. [PR #5](https://github.com/devleo-m/copperlid/pull/5), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49067620312) and [development CI, `e94a2eb`](https://github.com/devleo-m/copperlid/actions/runs/49067696787) passed on Linux and Windows. BM-006 passed 68 tests on each of Linux and Windows in PR and development CI; local validation was reported successful. [PR #6](https://github.com/devleo-m/copperlid/pull/6), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49070096193) and [development CI, `46b44e0`](https://github.com/devleo-m/copperlid/actions/runs/49070199885). BM-007 passed 74 tests on each platform in PR CI, with successful post-merge Linux/Windows CI; the maintainer reported successful local tests and accepted the functional terminal prototype. [PR #7](https://github.com/devleo-m/copperlid/pull/7), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49073931187), [development CI, `48c05b1`](https://github.com/devleo-m/copperlid/actions/runs/49074145285). Further visual refinement is deferred until after release (proposed BM-007-R1). BM-008 passed 83 local automated tests after correcting three explicit f32 stroke widths. [PR #8](https://github.com/devleo-m/copperlid/pull/8), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49077864611), [development CI, `33c755e`](https://github.com/devleo-m/copperlid/actions/runs/49078393258) and [master CI, `6619005`](https://github.com/devleo-m/copperlid/actions/runs/49079195669) completed successfully. The desktop has been observed running locally; full interaction, visual acceptance and benchmarks remain open. BM-009-A validated in Linux/Windows CI and integrated. BM-009-B desktop localization was integrated and validated.

## Run the current prototype

Install [Rust with rustup](https://rustup.rs/) and the native linker for your platform. On Ubuntu, install `build-essential`, `pkg-config`, `libgl1-mesa-dev`, `libegl1-mesa-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libxcursor-dev`, `libxi-dev` and `libxrandr-dev` for desktop builds. A working Wayland or X11 session and OpenGL driver are required for the GUI. The repository pins Rust 1.100.1 and the required components.

```sh
git clone --branch development https://github.com/devleo-m/copperlid.git
cd copperlid
cargo run --locked -p copperlid-cli -- --help
cargo run --locked -p copperlid-cli -- --version
cargo run --locked -p copperlid-cli -- info
cargo run --locked -p copperlid-cli -- sample 3
cargo run --locked -p copperlid-cli -- volumes
cargo run --locked -p copperlid-cli -- processes memory
cargo run --locked -p copperlid-cli -- tree
cargo run --locked -p copperlid-cli -- monitor 2 --json
cargo run --locked -p copperlid-cli -- export json 2 > summary.jsonl
cargo run --locked -p copperlid-cli -- export csv 2 > summary.csv
cargo run --locked -p copperlid-cli -- guide pt-BR
cargo run --locked -p copperlid-cli -- tui
cargo run --locked -p copperlid-gui --release
```

The `info`, `sample`, `volumes`, `processes`, `tree`, `monitor`, `export` and `tui` commands currently require Linux. The TUI requires a real interactive terminal; press `q` or Ctrl+C to exit. The workspace includes a separate desktop binary; graphical collection remains Linux-only. On unsupported platforms, native collection is rejected; Windows is not a supported V1 platform. Available parallelism is an estimate for the current process, not a count of physical CPU cores. Physical memory is the kernel's reported usable memory, not necessarily installed DIMM capacity.

### Understand the output

`SYSTEM`, `CPU`, `MEMORY` and `BLOCK DEVICES` describe a single observation. Reported topology may differ from CPUs available to the process or the underlying physical host, especially in virtual machines. The maximum CPU clock is a driver-reported limit, not a live frequency. Cache totals are grouped by level and type. Block devices may be virtual or overlap; their capacities must not be summed as physical storage. Loop and RAM disks are excluded; logical devices can be included. No serial numbers or hostnames are collected by design. Sampling percentages use counter deltas, not the current CPU clock. CPU non-idle time excludes idle and iowait and includes steal (time unavailable to a virtual CPU). RAM used is total minus available, not the total of process resident memory. Sampling reads are sequential, not an atomic snapshot.

## Planned scope for V1.0

The following features remain goals beyond the Linux inventory and initial sampling prototype:

- Further improvements to interactive monitoring, broader storage/network support and further platform inventory.
- Richer process search, filters, views and history visualization.
- Native desktop GUI polish, accessibility evaluation and platform parity, sharing the same monitoring core as the TUI.
- Explicit local JSON/CSV exports and educational explanations in English, Portuguese and Spanish.
- Native Linux x86-64 support; Windows is deferred beyond V1.

Copperlid is intended to remain free, offline and read-only: no accounts, database, background server, telemetry, paid APIs or automatic privilege elevation. It is not an antivirus, EDR or SIEM and does not classify processes as malicious based on names or resource consumption.

## Architecture

Current workspace:

```text
crates/
├── core/        # Shared models and collector contract
├── collectors/  # Native Linux and fake collectors
├── engine/      # Sampling worker, immutable frames, bounded history
├── presentation/# Shared text, process ordering and JSON Lines
├── cli/         # CLI and TUI
└── gui/         # Native desktop executable
```

The engine and presentation crates were introduced in BM-006. The BM-007 terminal dashboard lives in the CLI crate; BM-008 introduces the separate desktop GUI.

See [ARCHITECTURE.md](docs/ARCHITECTURE.md) for engineering decisions and [ROADMAP.md](ROADMAP.md) for the full milestone plan.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
```

New work starts from `development` and is integrated through reviewed pull requests. Public documentation, code identifiers and technical comments use English. Do not submit secrets, private machine identifiers or confidential logs. Use synthetic fixtures for tests.

### BM-009-B desktop localization and report workflow (integrated)

Start `copperlid-gui --lang pt-BR`, `--lang es`, or `--lang en`; switch the session language in Settings without restarting. The guide is available in its own page. The export panel offers explicit Copy JSON/CSV of the displayed privacy-minimized sample (including a paused sample). Clipboard delivery is requested, not verified; no file or network write is automatic. CLI/TUI locale selection is available in the BM-009-C implementation. Run `bash script/copperlid-validate.sh` for a timestamped TXT and latest branch Markdown at `document/report-<branch-with-slashes-replaced>.md`; report files are ignored by Git.

BM-009-A passed 91 tests on Linux and Windows in post-merge CI ([PR #10](https://github.com/devleo-m/copperlid/pull/10), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49443236875), [development CI](https://github.com/devleo-m/copperlid/actions/runs/49443255173)). The previous local report was not retained.


### Desktop UX refinement (R2 prepared)

- Uses raster derivatives of the approved brand SVGs for light/dark navigation and the native window icon. Original SVGs remain unchanged. Nine original line icons are embedded and loaded once per desktop view.
- Collapsible navigation, grouped pages, a dedicated Settings page and larger typography with clearer interactive states. Settings remain session-only.
- Educational information buttons on key metrics and process fields: hover for help; activate to open a separate help window without expanding the layout. All new explanatory text is available in English, Portuguese and Spanish.
- CPU, RAM and swap charts have percentage axes, measured elapsed time, distinct colors and nearest-observation hover inspection. Missing samples remain gaps; chart time is relative to the latest retained observation, including while paused.
- Overview process activity uses labeled columns. Storage and network pages distinguish capacity, operations and throughput. The same process identity and collectors are retained.
- Export is accessible near the Overview header. Choose CSV (spreadsheet) or JSON Lines (structured data), copy or type an absolute path in an existing folder and save. File creation is explicit, runs on a worker, and never overwrites an existing destination. A failed write may leave a partial new file; no automatic upload. Review exports before sharing.
- No new Cargo dependencies. Full visual quality, keyboard/focus behavior, layout at different scales, native icon behavior and file export need manual acceptance. A native file chooser, complete accessibility verification, animation and TUI redesign are follow-ups, not claims of completion.

BM-009-B evidence: [PR #11](https://github.com/devleo-m/copperlid/pull/11), [post-merge CI](https://github.com/devleo-m/copperlid/actions/runs/49449713582) passed on Linux and Windows; 94 local tests and 30 local automated checks passed. Maintainer review of four desktop screenshots identified the UI redesign priorities.

The first UX pass was merged in [PR #12](https://github.com/devleo-m/copperlid/pull/12). The maintainer rejected the design after reviewing seven screenshots; [post-merge CI](https://github.com/devleo-m/copperlid/actions/runs/49453629921) failed on both platforms because of the `chunks_exact_to_as_chunks` lint. R2 changes the icon controls to drawn symbols, moves field help into table headers, reduces repeated controls, organizes the educational guide by expandable topic, groups settings, queries volume capacity on entry to Storage, uses a compact CPU grid and presents active network interfaces in a table with an explicit all-states filter. Device/interface counts and identifiers are never inferred. No new dependencies. This revision has not yet been compiled or reviewed visually.

Design references: [GNOME HIG](https://developer.gnome.org/hig/), [Plasma System Monitor](https://apps.kde.org/plasma-systemmonitor/), [Microsoft Task Manager documentation](https://learn.microsoft.com/en-us/troubleshoot/windows-server/support-tools/support-tools-task-manager). Patterns inform layout; no external assets or code are imported.

## Next milestone

The maintainer accepted UX-R2 as an early prototype. Further visual refinements are deferred until after the first release. BM-009-C is integrated and validated. BM-012 collects local quality/security evidence before Linux release and educational tasks.

## License

[MIT](LICENSE), copyright (c) 2026 devleo-m. Brand artwork is stored in `assets/brand/`. Definitive trademark clearance is pending.

## V1 platform scope and terminal languages

**Linux x86-64 only for V1.** Windows native monitoring, interface parity, release packages and required CI are future work, without a deadline. Historical Windows build/test evidence is retained; it is not a support claim. Keep the portable architecture and unsupported-platform handling. Learning and functional correctness take priority over aesthetics.

Use `copperlid --lang pt-BR info`, `copperlid --lang es tui` or `copperlid --lang en --help`. English remains the default. The flag precedes the command. In TUI, press `l` to cycle English, Brazilian Portuguese and Spanish for the current session. `guide` uses the selected language unless an explicit guide code is provided. Command names, units, decimal-point formatting, native identifiers, OS-provided errors and machine-readable JSON/CSV fields remain stable.

UX-R2: [PR #13](https://github.com/devleo-m/copperlid/pull/13), [post-merge CI](https://github.com/devleo-m/copperlid/actions/runs/49455815288): Linux passed; Windows failed the educational-topic test (blank-line parsing). Local Linux: 98 tests, 30 checks, zero failures. BM-009-C normalizes CRLF and narrows required CI to Linux. BM-009-C: [PR #14](https://github.com/devleo-m/copperlid/pull/14), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49458061658) passed 102 Rust tests on Linux; [post-merge CI](https://github.com/devleo-m/copperlid/actions/runs/49458191143) succeeded. The maintainer confirmed the terminal languages manually.

## Local quality and security evidence (BM-012)

Development tools only: Python 3.11+ standard library on Linux, no new application dependency. Run `bash script/copperlid-validate.sh` as your normal user. This builds locked release binaries, runs Rust and Python tests, then collects a short local baseline with `script/copperlid_quality.py`. It writes a separate ignored `document/report-<branch>-quality.md` (slashes in branch names become hyphens). Review it alongside the standard validation report before sharing.

- The baseline checks summary JSON/CSV fields, types and capacity arithmetic across the three supported locales, samples the finite CLI monitor through `/proc`, checks its observed UIDs and effective capabilities, and inventories Cargo dependency/license declarations offline where available. Native identifiers are not included in summary-export evidence. A successful baseline is not security clearance.
- For an explicit RustSec scan, install a reviewed version of [cargo-audit](https://rustsec.org/) as a developer tool (`cargo install cargo-audit --locked`, which does not itself pin the tool version), then run `python3 -B script/copperlid_quality.py --audit`. This may access the network; the script never installs tools. Missing tools, unavailable metadata, scan errors and warnings remain pending; known vulnerability entries fail the check. An explicitly requested but incomplete advisory scan exits 2. Review the advisory database freshness, relevance, dependency updates and native system libraries separately.
- To measure a running release GUI or TUI without terminating it, start the application normally, find its PID with `pgrep -x copperlid-gui` or `pgrep -x copperlid`, then run `python3 -B script/copperlid_quality.py --pid PID --duration 30` from a second terminal, substituting the actual PID. The binary identity and observed UID/capabilities are checked. The report is named `report-<branch>-quality-pid-<PID>.md`.
- CPU percent uses one logical processor as 100%; sampled RSS is approximate, is not exclusive memory and is not a heap-leak detector. Compare idle and interaction runs, note workload/display environment, repeat measurements and close the app normally. A short baseline cannot prove long-run stability. Performance limits and final redistribution notices require maintainer review before release.

The tool uses the already built release binaries from Cargo's configured target directory. Rebuild after edits. Native measurements, vulnerability findings, license decisions, and manual UI/long-run evidence are still pending until actual reports are collected. CI runs the deterministic tooling tests, not machine-specific performance gates.

### BM-012-R1 dependency review

Targeted dependency remediation candidate: `rustix` 1.1.6 and Ratatui 0.30.2, retaining the compatible Crossterm backend. See [the architecture review](docs/ARCHITECTURE.md#dependency-security-review-bm-012-r1) for advisory IDs, residual risks and acceptance criteria. Re-run the normal quality gate and the explicit RustSec scan before release; remaining warnings are not a clean audit.

## Release readiness (BM-012-R2)

Linux x86-64 remains the only V1 target. The BM-012-R1 maintainer report recorded 102 Rust tests, 12 Python tests, 35 successful automated checks, Rustix 1.1.6, Ratatui 0.30.2 and LRU 0.18.5. Its RustSec scan reported no vulnerability entries or unsoundness warnings, but retained two unmaintained advisories. This is not a security certification.

For local release review, run the normal validation first, then `python3 -B script/copperlid_quality.py --audit --duration 45`. The CLI finite baseline supports 5–45 seconds. Open the release GUI or TUI in another terminal and measure its exact PID using `python3 -B script/copperlid_quality.py --pid PID --kind gui --duration 120` (use `--kind tui` for the TUI). Replace PID with the selected process ID. Leave it running until measurement completes; exercise navigation and interactions, then close normally. Attached mode supports 5–1800 seconds, never terminates the target, and writes a separate report for each labeled interface. Repeat a longer session if growth or performance needs investigation.

Run `python3 -B script/copperlid_quality.py --release-review` to capture Linux build/runtime dependency paths, candidate notice texts and their hashes, and direct ELF NEEDED entries if readelf is available. The command intentionally returns 2 for pending review; it is not a failed build or release approval. All reports are private, local and ignored by Git; review before sharing. The inventory is not a complete binary SBOM or a substitute for applicable license/notice review. No redistribution package is generated yet. No new Rust runtime dependencies, automatic remediation or upload are introduced.

## Private Linux release candidate (BM-013)

After the normal local validation (`bash script/copperlid-validate.sh`), run `python3 -B script/copperlid_release.py --audit`. This developer-only command prepares the two release executables in a private tar.gz archive under `~/copperlid-reports/release-candidates/`, with SHA-256, exact local candidate notice files, and a provenance inventory. It verifies archive members, executes both extracted binaries' headless smoke tests, checks the summary export, and observes test-owned TUI and GUI processes for 120 seconds each (a desktop display is needed for GUI). No manual PID or installation is required. The TUI runs in a pseudo-terminal; the GUI may open a window. Leave test processes running until sampling ends; the tool stops only its own children, and GUI termination is not a normal-close test. A shorter preliminary sample is possible with `--duration 30`.

The concise local candidate report is `document/report-<branch>-release-candidate.md` (slashes in the branch become hyphens). Exit 1 indicates a candidate preparation failure; exit 2 means review remains pending, even after successful packaging. Archive content is explicitly private: ten packages were missing candidate notice files in the maintainer's prior review; upstream provenance is collected but redistribution obligations are not automatically satisfied. Do not upload the archive, create a public GitHub release, or label the project production-ready until missing notices, embedded fonts, native-library obligations, residual risks and clean-machine checks are resolved. No Windows packages, new Rust dependencies, installation or automatic publication are introduced. The existing public code license remains unchanged.

### Pinned notice recovery (BM-013-R1)

Run `python3 -B script/copperlid_release.py --audit --recover-notices --skip-interface-measurements` after the normal validation. The explicit network option recovers license texts for ten previously missing packages and verifies the embedded default-font notices from pinned upstream Git revisions and blob identities. The archive retains exact text bytes, SHA-256 hashes, source URLs, and copyright/name metadata extracted from the four verified local font files. A changed revision, mismatched blob, missing text, or unexpected package gap is a failed recovery, not a clean compliance result. Prior BM-013 idle measurements need not be repeated for this tooling-only change. The candidate remains private; see [release review and draft notes](docs/RELEASE-0.1.0.md) for the pending approval and compatibility checks. Linux CI additionally exercises the release executables in a separate minimal Ubuntu 24.04 container without network, administrative privileges, or a GUI display. This does not test a native desktop session or all Linux distributions.

## Learning with Copperlid (BM-014)

The built-in educational guide now includes nine staged, offline Linux and Blue Team investigation cases in English, Brazilian Portuguese and Spanish. Open the desktop Guide page or run `copperlid guide en`, `copperlid guide pt-BR` or `copperlid guide es`. From a built repository use `./target/release/copperlid guide pt-BR`. Each case supplies initial evidence, calculations and an analyst deliverable, follow-up evidence and a reasoned debrief. The desktop hides follow-up and resolution in collapsed sections; the CLI prints the full text. Data are synthetic except for the adapted historical SCA case. See [learning index and maintenance](docs/EDUCATION.md) for the curriculum mapping, evidence rubric and boundaries. Commands are never executed by the guide. No sudo, new services, network traffic generation or attacks are required. No claim of SOC qualification or security detection is made. BM-014 is a content candidate until the native build and guide tests pass. Public distribution remains a separate gate; see [release review](docs/RELEASE-0.1.0.md).
