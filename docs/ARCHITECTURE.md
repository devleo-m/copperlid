# Copperlid — Architecture

Status: BM-001 and BM-002 validated locally and in Linux/Windows CI and integrated into development. BM-003 validated functionally and in Linux/Windows PR and development CI. BM-004 integrated with local functional checks and Linux/Windows CI passed; independent disk-rate comparison pending. BM-005 validated locally and in Linux/Windows CI. BM-006 validated in Linux/Windows CI and integrated. BM-007 functional prototype validated and integrated. BM-008 desktop automated validation passed and integrated; visual acceptance pending. BM-009-A validated in Linux/Windows CI and integrated. BM-009-B desktop localization integrated; 94 local tests and Linux/Windows post-merge CI passed. Desktop UX revision prepared; acceptance pending. Initial decisions: 2026-12-12.

## Design

Rust workspace with one shared monitoring core, OS-specific collectors and separate terminal and desktop executables. The aim is readable code and reproducible measurements, not unnecessary abstraction.

```mermaid
flowchart TD
    L[Linux procfs / sysfs] --> C[Linux collector]
    W[Future Windows native APIs] -.-> D[Future Windows collector]
    F[Fixture data] --> T[Fake collector]
    C --> M[Shared core]
    D -.-> M
    T --> M
    M --> E[Sampling engine]
    E --> H[Bounded history]
    E --> P[Shared presentation]
    H --> P
    P --> CLI[CLI / TUI]
    P --> GUI[Desktop GUI]
    E --> X[Explicit local export]
```

The diagram shows target data flow, not Cargo dependency direction. The core does not depend on collectors, the OS or UI. Collectors implement a shared contract. Interfaces do not read OS counters directly. Each application instance has its own collector; no daemon or IPC is planned.

## Planned workspace

| Module | Responsibility |
| --- | --- |
| `crates/core` | Models, collector contract, metric calculations and validation |
| `crates/collectors` | Linux and deterministic fake adapters; future Windows adapter |
| `crates/engine` | Sampling, immutable snapshots, cancellation and bounded history |
| `crates/presentation` | Shared filters, sorting, formatting and translations |
| `crates/cli` | `copperlid` command-line and terminal UI |
| `crates/gui` | `copperlid-gui` desktop interface |

Create modules only as they become necessary. CLI must not require graphical dependencies.

## Technical decisions

| ID | Decision and rationale |
| --- | --- |
| ADR-0001 | Rust and Cargo workspace for native performance, memory safety and a shared core. Use native APIs for educational collection where justified; `sysinfo` for comparison or portable collection. Candidate libraries: Clap, Ratatui/Crossterm, egui/eframe, Serde/CSV. Versions and compatibility must be validated before adoption. |
| ADR-0002 | Local, offline, read-only, free and without accounts, telemetry, database, server or automatic privilege elevation. Avoid collecting credentials, process memory, environment variables or full command lines by default. |
| ADR-0003 | Superseded platform scope: Linux x86-64 only for V1.0; Windows deferred beyond V1. GitHub Actions for native CI and GitHub Releases for portable archives. No paid services without explicit approval. |
| ADR-0004 | Copperlid and the approved asymmetric symbol. Preserve SVG geometry, lowercase horizontal wordmark and transparent assets. Palette: graphite `#101418` (60%), slate `#242C34` (30%), mint `#65D6A3` (10%), soft white `#E9EDF2` for text. The ratio guides UI composition; semantic colors remain separate. Name clearance is pending. |
| ADR-0005 | Future optional local AI integration through explicitly authorized, minimized, versioned JSON. No automatic transmission, execution or AI dependency in V1.0. |
| ADR-0006 | Initial slice: Rust 1.100.1 (2026-11-27 stable release), edition 2024, three crates and no third-party Rust dependencies. Use a small standard-library CLI until command complexity justifies Clap. Include a read-only Linux memory query ahead of the remaining BM-002 inventory to validate the end-to-end contract. |

Add dated decisions here as needed, including alternatives, reason and consequences. If superseded, retain the original ID and record its replacement. Split into separate ADR files only when this section becomes hard to maintain.

## Current implementation (BM-001 / BM-002)

`copperlid-cli` depends on `copperlid-core`, `copperlid-collectors`, `copperlid-engine` and `copperlid-presentation` as of BM-006. Collectors and engine depend on core; presentation depends on core and engine. `SystemCollector` provides a synchronous `collect()` contract returning `io::Result<SystemInfo>`. The `info` command remains a one-shot inventory query. BM-003 adds a separate finite `sample` command. The fake collector returns deterministic snapshots. The `NativeCollector` selects Linux at compile time and returns an explicit unsupported error on other systems. Help and version do not require collection. BM-001 was validated on Ubuntu and in CI on Linux and Windows. BM-002 adds optional inventory fields to `SystemInfo`; local validation passed with 19 tests and native-tool comparisons. Its integration and Linux/Windows CI passed: [PR #2](https://github.com/devleo-m/copperlid/pull/2), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49062543208) and [development CI, `18299c9`](https://github.com/devleo-m/copperlid/actions/runs/49062632552).

| Metric | Source and unit | Meaning and limitations |
| --- | --- | --- |
| OS | `std::env::consts::OS`, string | Compile-target OS, not distribution or kernel version. |
| Architecture | `std::env::consts::ARCH`, string | Compile-target architecture, not full hardware identification. |
| Available parallelism | `std::thread::available_parallelism()`, count | Estimate available to this process; may reflect affinity or resource limits, not physical cores or guaranteed CPU topology. |
| Total physical memory | `/proc/meminfo` `MemTotal`, bytes | Usable memory reported by Linux; not necessarily installed RAM. Kernel values labeled `kB` are multiplied by 1024. |
| Available memory | `/proc/meminfo` `MemAvailable`, bytes | Kernel estimate of memory usable for new applications without swapping, not the same as `MemFree`. May be absent. |

Inventory measurements are read on explicit invocation of `info`, without privilege elevation. The parser ignores unrelated fields, reports absent values as `None`, rejects malformed or duplicate relevant fields and uses checked arithmetic. An inaccessible procfs or invalid relevant field produces a collection error. Memory figures describe the procfs view and may differ from container memory limits. The CLI displays exact bytes and rounded GiB. These observations help establish a system baseline for defensive investigations; they are not evidence of compromise in isolation.

References: [Linux procfs documentation](https://docs.kernel.org/filesystems/proc.html), [Rust available_parallelism](https://doc.rust-lang.org/std/thread/fn.available_parallelism.html), [Rust 1.100.1 release](https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/).

## BM-002 inventory sources (validated)

| Metric | Source and unit | Meaning and limitations |
| --- | --- | --- |
| Distribution | `PRETTY_NAME` from `/etc/os-release`, fallback `/usr/lib/os-release` only if absent | Distribution of the current filesystem view; not executed as shell code. |
| Kernel | `/proc/sys/kernel/osrelease`, text | Kernel release exposed by procfs. |
| Vendor/model and logical CPUs | x86 `/proc/cpuinfo` processor records | Distinct reported model/vendor names; one logical CPU per unique processor ID. May reflect VM or restricted views. |
| Physical cores and packages | `physical id` and `core id` in `/proc/cpuinfo`, counts | Deduplicate package/core pairs; never infer from SMT ratios. Missing topology yields unavailable. |
| Maximum clock | sysfs `cpu*/cpufreq/cpuinfo_max_freq`, kHz | Highest driver-reported hardware maximum among listed CPUs; unavailable if any value is missing. Not current frequency or guaranteed boost. |
| Caches | sysfs `cpu*/cache/index*/{level,type,size,shared_cpu_list}` | Deduplicate shared instances by level, type and CPU list; sum bytes by level/type. Missing or conflicting data yields unavailable. K/M sizes use powers of 1024. |
| Swap | `/proc/meminfo` `SwapTotal` and `SwapFree`, bytes | Total configured and currently free swap; zero is valid. |
| Block devices | `/sys/block/*/{size,queue/rotational,removable}` | Kernel sector count times 512 bytes, independent of logical sector size. Exclude loop and ram devices; include logical devices. No partition enumeration, serial numbers, filesystem capacity or I/O rate. Do not sum overlapping devices. |

No runtime dependencies, shell commands or privileges are required. `/proc/meminfo` remains the required source; its access or relevant parse errors fail the snapshot. Other sources are best effort; optional fields and inventories report unavailable rather than fabricated zeros. Inventory is not an atomic system-wide snapshot, and CPU/device hotplug may affect it. OS strings are sanitized at terminal presentation. Source data are never transmitted automatically.

References: [Linux procfs](https://docs.kernel.org/filesystems/proc.html), [Linux CPU frequency scaling](https://docs.kernel.org/admin-guide/pm/cpufreq.html), [Linux sysfs ABI](https://docs.kernel.org/admin-guide/abi-stable.html), [os-release](https://www.freedesktop.org/software/systemd/man/latest/os-release.html).

## BM-003 sampling contract (validated)

`copperlid-core::metrics` defines `MetricsCollector`, `MetricsSnapshot`, `CpuCounters`, `CpuTimes` and `CapacityUsage`. `NativeCollector` implements the lightweight contract separately from `SystemCollector`. For CPU and memory, the Linux adapter reads `/proc/stat` and reuses the `/proc/meminfo` parser. BM-003 originally used a temporary finite CLI loop. BM-006 replaces that loop with the reusable sampling worker and publishes a previous/current observation pair.

| Metric | Source and formula | Limitations |
| --- | --- | --- |
| CPU counters | `/proc/stat`: aggregate `cpu` and individual `cpuN`; first eight counters in common USER_HZ units | IDs are not assumed contiguous. Guest and guest_nice are already accounted for in user and nice, so are excluded from the sum. Eight fields are required for the supported modern Linux target. |
| CPU non-idle percentage | `100 * (delta_total - delta_idle - delta_iowait) / delta_total` | Includes steal, so it is not strictly execution time in a VM. Iowait is an approximate kernel counter and can decrease. Aggregate uses the kernel aggregate row, not an arithmetic average of logical CPU percentages. |
| RAM use | `MemTotal - MemAvailable`; percentage relative to `MemTotal` | Estimated memory not readily available; not a sum of process RSS. |
| Swap use | `SwapTotal - SwapFree`; percentage relative to `SwapTotal` | Zero configured swap is valid; percentage is undefined when total is zero. |
| Interval | `std::time::Instant` at start of each observation; nominal one-second sleep | Display actual elapsed time; scheduling, reads and output can extend it. CPU ratios use counter deltas, not wall-clock seconds. |

Checked subtraction and addition reject decreasing counters (including iowait), overflow and zero-progress intervals. Changed logical CPU ID sets invalidate aggregate comparisons for that interval; a new logical CPU needs a baseline. A malformed or duplicate CPU row invalidates the CPU source; memory may still be reported. The two sources are independent and may be unavailable separately. If an observation loses a source, the next valid CPU observation starts a new baseline instead of bridging the gap. Memory with invalid or missing totals/available values yields unavailable derived values. No fabricated zero or clamped counter reset. CPU IDs disappearing and reappearing between observations cannot always be detected.

`sample [N]` accepts 1–60 intervals (default 1), prints plain text, flushes each report and exits automatically. No screen redraw, pager, input prompt or continuous background activity. The OS can interrupt the process normally. On Windows the native collector returns `Unsupported` before sleeping. No third-party crate was added in BM-003. Tests use synthetic fixtures; the native CLI smoke test is finite. BM-003 functional comparison and both CI runs passed ([PR #3](https://github.com/devleo-m/copperlid/pull/3), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49063903822), [development CI](https://github.com/devleo-m/copperlid/actions/runs/49064297591)).

References: [Linux procfs](https://docs.kernel.org/filesystems/proc.html), [proc_stat(5)](https://man7.org/linux/man-pages/man5/proc_stat.5.html), [Rust Instant](https://doc.rust-lang.org/std/time/struct.Instant.html).

## BM-004 storage and network (functionally validated)

The lightweight metrics snapshot extends the existing collector with independent optional maps keyed by kernel device/interface names. `VolumeCollector` is a separate one-shot contract, never part of the sampling loop. `info` remains the inventory command. The CLI presents sanitized text and avoids aggregating overlapping logical devices or interfaces.

| Metric | Source and formula | Limitations |
| --- | --- | --- |
| Disk throughput | `/sys/block/*/stat`: sectors read/written delta times 512 / elapsed seconds | Kernel sector units are 512 bytes, independent of physical/logical block size; excludes loop and RAM disks. Includes logical devices and can double count across layers if summed. |
| Disk IOPS | Completed reads/writes delta / elapsed seconds | Not application operations, merged operations, discard or flush rates. |
| Disk identity | `/sys/block/*/diskseq` before/after read | Missing sequence prevents rates; change or negative delta invalidates interval. |
| Network inventory and counters | `/sys/class/net/*/{ifindex,operstate,carrier_changes,statistics/rx_bytes,statistics/tx_bytes}` | Includes loopback and virtual interfaces. No packet payloads, addresses or MACs. |
| Network throughput | RX/TX byte deltas / monotonic elapsed seconds | Requires same name and index, unchanged observed link state/carrier changes, nondecreasing counters. Ifindex reuse and unobserved changes cannot be eliminated entirely. |
| Mounted filesystem list | `/proc/self/mountinfo`, decoded byte paths | Selected types: ext2/3/4, xfs, btrfs, f2fs, vfat, exfat, ntfs3, tmpfs, squashfs, erofs. Remote/FUSE/overlay types and duplicate mount paths excluded. Bind mounts may overlap. |
| Filesystem total/used/free/available | `statvfs`: blocks, blocks minus free, free, available multiplied by fragment size | Used excludes reserved free blocks. Available is unprivileged free capacity; used percentage is used / (used + available). Checked arithmetic; missing/invalid capacity unavailable. |

All rates are computed with the existing monotonic interval between snapshot starts; independent sysfs reads are sequential, so this is an approximation, not a simultaneous observation. Individual unreadable entries are omitted (an empty map means no readable matching entries); unavailable source maps are `None`. A disappeared entry is not carried forward. A newly observed or incompatible entry has no valid rate. No packet capture, device writes or active network probing occur.

Volume paths are decoded without executing shell code and raw bytes are preserved for the system call. Output uses lossy UTF-8 only for display and sanitizes control characters. Mount changes can race with queries; the filesystem allowlist reduces exposure to remote or userspace filesystem stalls but cannot guarantee a kernel call will return promptly on unhealthy storage. The volume query is explicitly requested and is separate from finite sampling. Paths may contain personal identifiers; review before sharing.

**ADR-0007 (BM-004):** Use Linux-only `rustix = 1.1.5` with `fs` for safe `statvfs` access instead of handwritten unsafe FFI or a shell subprocess. This supersedes the dependency-free initial slice only where needed. Generate and commit `Cargo.lock` with Cargo; keep the application `forbid(unsafe_code)`. Build-time dependency downloads are permitted; no runtime network service is required. Preliminary compatibility review found permissive licenses; formal redistribution notice review remains open for BM-012.

References: [Linux I/O statistics](https://docs.kernel.org/admin-guide/iostats.html), [network statistics](https://docs.kernel.org/networking/statistics.html), [mountinfo](https://man7.org/linux/man-pages/man5/proc_pid_mountinfo.5.html), [rustix statvfs](https://docs.rs/rustix/latest/rustix/fs/fn.statvfs.html).

## BM-005 process collection (validated)

The separate `ProcessCollector` contract returns a snapshot keyed by visible PID. It is invoked by the finite `processes` and `tree` commands, not by the system-wide `sample` loop. This keeps the current periodic metrics lightweight. BM-006 introduces a combined sampling mode with an optional process scan on each interval; independent per-source cadences remain future optimization.

| Metric | Source and formula | Limitations |
| --- | --- | --- |
| PID, parent PID, state, name | `/proc/<pid>/stat` fields 1–4 | `comm` may be truncated and may contain spaces, parentheses or non-UTF-8 bytes; parse the last closing parenthesis and sanitize display. Not executable identity. |
| Identity | PID and `stat` field 22 (start ticks since boot) | Detects ordinary PID reuse; cannot eliminate all races or equal-tick collisions. |
| CPU | `stat` fields 14 + 15 (own user/system ticks); delta / clock ticks per second / elapsed monotonic seconds × 100 | 100% = one logical CPU; can exceed 100%; no waited-for child CPU added. Reused PID, invalid delta, changed clock scale and missing baseline invalidate percentage. |
| Resident memory | `stat` field 24 (RSS pages) × page size | Approximate; shared pages can be counted in multiple processes. Negative, invalid or overflowing values are unavailable. |
| Real UID | First value of `Uid:` in `/proc/<pid>/status` | Numeric UID only, not effective UID or account name; no NSS lookup. |
| Age | `/proc/uptime` seconds minus start ticks / clock ticks per second | Approximate, includes elapsed time since start; not CPU time. Uptime read before scan; negative or unavailable result is not fabricated. |

Read `stat` before and after `status` and reject a changed identity. Record the per-process monotonic timestamp immediately before the second stat read; snapshots are not atomic and the UID may change between reads. Restricted/unreadable or vanished entries are skipped and counted when visible to the directory scan; hidden entries cannot be counted. No elevated access, executable path, full arguments, environment variables or process memory are collected. No signals or remediation are issued. Names and PIDs can still be sensitive; review before publishing logs.

`processes [cpu|memory|pid] [QUERY]` uses two snapshots with a nominal one-second sleep, then sorts descending by CPU or RSS (unknown last), or ascending by PID, with PID as tie-breaker. Numeric query matches PID exactly; other queries match a case-insensitive name substring. Output shows at most 30 matching rows and reports the total matching count. `tree` takes one snapshot and traverses parent relationships iteratively, showing orphans and preventing cycles from looping; parents observed to start later than children are not linked. Indentation is capped at 32 levels. No pager, prompt or continuous loop.

**ADR-0008 (BM-005):** Enable `rustix` feature `param` on the existing Linux-only dependency to query clock ticks per second and page size without hardcoded constants or handwritten unsafe code. No new direct dependency. Preserve the generated lockfile; use Cargo to update it only if needed.

References: [proc_pid_stat(5)](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html), [Linux procfs](https://docs.kernel.org/filesystems/proc.html), [rustix param](https://docs.rs/rustix/1.1.5/rustix/param/index.html).

## BM-006 reusable sampling engine (validated)

**ADR-0009 (BM-006):** Introduce `copperlid-engine` with a single standard-library worker thread and `copperlid-presentation` with shared formatting, process ordering and JSON output. Use `Arc`, `Mutex`, `Condvar` and `JoinHandle` instead of a runtime or unbounded channels. Pin `serde_json = 1.0.157` for JSON encoding rather than handwritten escaping; retain the application-level unsafe prohibition. Verify dependency resolution, compatibility and licenses during the quality gate and formal notice review.

- The engine accepts owned `MetricsCollector + ProcessCollector + Send + 'static` adapters and a validated `Config` (10 ms–60 s interval, default 1 s; 1–120 history points, default 120; optional finite sample count; process collection configurable). Native adapters remain in collectors; fake fixtures are deterministic.
- The worker reads a baseline and publishes subsequent `Frame` values with monotonic `elapsed` and `since_start`, sequence number, and previous/current immutable `Arc<Observation>`. No native collection or rendering occurs while holding publication state. Collection is sequential, not atomic; when collection exceeds the interval, the worker does not queue missed ticks. A consumer may hold older frames temporarily, but should not accumulate them.
- `latest()` clones the newest frame reference, `history()` returns a bounded copy of global CPU/RAM/swap percentages, `wait_after()` waits for a newer frame or timeout, `is_finished()` reports worker completion. History deliberately does not retain full process lists or summed device/interface rates, which could double count overlapping devices. Sequence gaps are observable; slow CLI consumers fail explicitly rather than fabricate or silently skip requested samples.
- Missing maps remain unavailable; a source-level I/O error produces an empty fresh observation with an error kind. A missing process snapshot does not suppress metrics; missing baselines are not bridged. Unsupported metric collection terminates the worker and propagates the error. Worker panics become terminal errors; no automatic restart. `request_stop()` wakes a condition-variable wait, `stop()` joins, and `Drop` stops and joins. Native reads cannot be forcibly interrupted by this contract; a stuck read can delay shutdown. No detached daemon, unbounded queue, persisted history or automatic privilege elevation.
- `sample [N]` uses the worker with processes disabled. `monitor [N] [--json]` includes processes on the same schedule; both accept 1–60 intervals and default to one. `info`, `volumes`, `processes`, `tree` remain explicit queries; volume queries stay off the periodic path. Text output is moved into presentation with prior regression tests; `process_view::rows` is a reusable ordered/filtered view. Rendering and sorting remain consumer responsibilities. At BM-006 there was no TUI or GUI dependency.
- JSON Lines schema version 1 emits exactly one object per successfully delivered frame. Includes sequence, monotonic seconds, nullable CPU and per-CPU percentages, capacity quantities, per-device and interface rates, interface counters, process rows with identity/state/RSS/age/CPU, and coarse source errors. Missing values are `null`, empty readable collections `[]`, zero stays numeric. Process names, UIDs, command lines, environment, mount paths, addresses and raw OS error strings are omitted. Device/interface names and process identifiers can still identify local resources; JSON is not guaranteed anonymous. No automatic file or network export. BM-009-A adds a separate strict-allowlist summary export without changing this detailed schema.

References: [Rust Condvar](https://doc.rust-lang.org/std/sync/struct.Condvar.html), [serde_json 1.0.157](https://docs.rs/crate/serde_json/1.0.157).

## BM-007 terminal dashboard (functional prototype validated)

**ADR-0010 (BM-007):** Keep TUI code in `copperlid-cli` and consume the existing engine and presentation contracts. Pin [Ratatui 0.29.0](https://docs.rs/crate/ratatui/0.29.0) with its Crossterm backend and [Crossterm 0.28.1](https://docs.rs/crate/crossterm/0.28.1), a matching dependency pair. These are intentional fixed versions, not a claim of latest releases. Resolve and commit the lockfile; review transitive dependencies and licenses. No new collector or GUI framework.

- The interactive `tui` command is separate from finite CLI commands. Reject non-TTY input/output and unsupported platforms before terminal changes. The UI owns raw mode and alternate screen via a restoration guard. Restore cursor, screen and raw mode before joining the engine on ordinary exit. A forced kill, abort or failed terminal I/O can prevent restoration. Native reads can still delay worker shutdown.
- One engine worker with default one-second intervals collects metrics and process snapshots. The render loop polls input every 100 ms and redraws on new frames, resize or user input, not on every poll. It never reads native files or waits for a fresh sample on the render thread. A paused display keeps one immutable frame and bounded history, while the worker continues collecting. Resuming jumps to the latest observation without replaying missed frames.
- Seven tabs: overview, aggregate/per-logical CPU, RAM/swap, whole-device I/O, per-interface network, process list and best-effort process tree. Shared metric calculations and process ordering are reused; formatting uses compact binary units and terminal-safe strings. Missing history is a dot, not a zero bar. Process details include PID, PPID, real UID, age and start ticks; selection follows current visible rank, not a fixed process. No process action is offered. Filtering and sorting are local. The tree does not imply a verified historical parent event.
- Disk and network rate baselines are validated by core contracts. Disk capacity remains a separate explicit `volumes` query to avoid blocking the UI on filesystem calls. No global sums of overlapping devices. No background daemon, persistence, telemetry or mouse capture. A small terminal displays a resize prompt. Palette uses the brand graphite, slate, mint and white; color is not the sole status indicator.
- Tests use Ratatui `TestBackend`, synthetic observations and deterministic key events, plus a non-interactive command regression. Manual interactive validation must check tab/scroll/search/sort/pause behavior, resize, q/Esc/Ctrl+C, and recovery of terminal settings. Native Windows collection remains unsupported until BM-010; actual Windows UI parity remains BM-011. Performance budgets remain unmeasured.

## BM-008 native desktop (automated validation passed)

**ADR-0011 (BM-008):** Add `copperlid-gui`, depending on core, collectors, engine and presentation. Pin [eframe 0.31.1](https://docs.rs/crate/eframe/0.31.1/features), with default features disabled and `default_fonts`, `glow`, `x11`, `wayland` enabled. Use Glow for the first native prototype; no WGPU backend, persistence or web server. This is a fixed API baseline, not a claim of latest releases. Cargo resolves and records the dependency graph; compatibility and license notices remain subject to quality review. Native desktop validation is Linux-first. Windows builds/test fixtures do not establish native Windows monitoring.

- Desktop state owns the existing engine and a display frame (`Arc<Frame>`), plus bounded global history. Poll at 250 ms, collection nominally 1 s. No native collection or waits for fresh frames on the render thread. A zero-timeout wait is used to expose terminal worker failures. A delayed sample is labeled after three seconds. Display pause freezes frame/history only. Latest/history are read separately; filter history by the displayed sequence to avoid showing future points.
- Seven pages reuse core rate math and shared process ordering. Charts use monotonic timestamps and do not connect missing or nonconsecutive observations. Missing data has no gauge; zero remains a valid value. Compact units avoid presenting small values as zero GiB. Process list pages contain at most 40 displayed rows, with identity-stable selection via PID/start ticks; a disappeared or reused PID is explicitly unavailable. Tree pagination preserves best-effort parent depth. No execution, termination or privilege changes.
- Volume queries run only on explicit refresh on a single separate joinable worker. A pending refresh cannot spawn another. Results are polled with `is_finished`; no disk I/O from drawing. Refresh is independent of the display pause and does not claim atomic capacity across mounts. Read-only image types (squashfs/erofs) and tmpfs are hidden by default; users may reveal them. Do not sum overlapping mounts. Shutdown requests sampling cancellation and joins both workers; a native read that does not return can delay shutdown. No detached daemon.
- Graphite/slate/mint/white brand palette, light theme with darker mint for contrast, sidebar, metric panels and scrollable pages. Theme state is transient. Minimum requested window size 760x480; overview stacks cards on narrow content. Use standard focusable widgets and text labels; full assistive-technology and display-scaling tests remain pending. This is a prototype, not proof of visual acceptance or resource budgets. Proposed BM-007-R1 remains a pre-release TUI design task.
- Automated tests run egui with synthetic data and without graphics context; `--help`/`--version`/invalid arguments are headless. CI adds Linux system development packages for the desktop and a desktop version smoke test. Manual Linux validation must cover launch, resize, theme, chart gaps, process filter/selection, pause/resume, refresh, window close and absence of leftover process. Windows UI parity is BM-011. Formal dependency/security/license and performance tests remain BM-012.

## BM-009-A privacy-minimized summary export (CI validated)

**ADR-0012 (BM-009-A):** Add a separate summary schema in presentation, shared by future visual export actions. Keep the existing detailed JSON Lines schema unchanged. Do not serialize raw observations into the summary. Use the existing serde_json dependency; the CSV schema is deliberately restricted to numeric, boolean and empty cells, so a general text CSV writer is not needed. Any future text column requires explicit quoting, escaping and spreadsheet-injection protection.

- `export json|csv [N]` requests a fresh finite engine run (1–60 intervals, default 1; no automatic export). It writes stdout only, with a header for CSV after the first successful observation, and propagates collection/consumer/output errors. If a later observation fails, previously emitted rows may remain; consumers must check process exit status. File permissions, naming and overwrite behavior are controlled by the caller when redirecting output.
- The version-1 summary allowlist contains exactly 20 keys: sequence/version, elapsed and since-start seconds, global CPU percent, logical CPU count, RAM/swap quantities and percentages, disk/network counts, visible/skipped process counts, and source error booleans. Null/empty means unavailable; zero remains numeric. No raw names, process IDs, user IDs, paths, command lines, environment, addresses, raw errors or wall-clock timestamps. Aggregate measurements are not guaranteed anonymous.
- `locale::Language` supports en, pt-BR and es; embedded UTF-8 educational guides require neither collection nor network. Command names and machine-readable column names remain English and stable. Unknown explicit locales return an error. BM-009-B owns full interface translation, language selection, desktop export controls and real visual validation. No automatic translation service, database or persistence.

## Measurement rules

- Store explicit units and timestamps. Use a monotonic clock for rates and distinguish unavailable, denied, unsupported, stale and warming-up values from zero.
- Linux sources include `/proc/stat`, `/proc/meminfo`, `/proc/diskstats`, `/proc/net/dev` and process metadata. Future Windows work should use documented native APIs or validated portable collectors. Document each metric's source, formula, permissions and limitations alongside implementation.
- CPU and traffic rates need valid sample deltas. RAM used is an estimate based on available physical memory; do not conflate Windows commit, working set and pagefile. Disk capacity is not I/O rate. CPU per process may exceed 100% when 100% represents one logical processor.
- Track process identity by PID and start time where available. Handle process disappearance, counter resets and partial errors without crashing. No malware verdict based only on a process name or resource usage.
- Sample off the render thread, initially around 1 second; keep bounded history (initial target 120 global samples) and no unbounded queue. Export only on explicit request; redact sensitive data by default, sanitize terminal output and protect CSV consumers.

## Engineering and quality

Use clear English identifiers and comments. `//` explains why and OS-specific details, `///` documents public contracts, `//!` explains modules. Prefer safe Rust; isolate and justify necessary `unsafe` code. Add small focused tests for calculations, parsers, missing data, failure cases and regressions. Use fake collectors and synthetic fixtures instead of publishing private machine data.

BM-001 initially used Linux and Windows CI. From BM-009-C, required CI runs on Linux only:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
```

Version the toolchain and lockfile. Validate native desktop behavior manually where CI cannot cover it. Review dependencies and licenses, measure resource usage and test release archives in clean environments before publishing. Initial reference targets are CPU average up to 3% TUI / 5% GUI of total machine capacity, and resident memory up to 50 MiB / 200 MiB respectively; these are unmeasured budgets, not guarantees.

## Working agreement

Study the related system concept, specify a small task, implement, test, review and update the roadmap. Keep documentation close to the code and evidence. Contributors and coding agents must not expand scope, redesign the brand, change architectural decisions, add costs or claim unexecuted tests without explicit approval. No feature is complete merely because it compiles.

Ubuntu 24.04.5 x86-64 is the exercised local development environment. Linux and Windows CI passed for BM-001; native Windows collection and UI validation remain pending. BM-002 local verification passed on Ubuntu 24.04.5 x86-64, with successful PR and development CI. BM-003 functional comparison and both CI runs passed ([PR #3](https://github.com/devleo-m/copperlid/pull/3), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49063903822), [development CI](https://github.com/devleo-m/copperlid/actions/runs/49064297591)). BM-004 was functionally exercised on Ubuntu: filesystem capacities matched `df -B1 -l` within one 4096-byte allocation change, interface inventory and byte counters were consistent with `ip -s link`, and three disk/network samples completed. [PR #4](https://github.com/devleo-m/copperlid/pull/4), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49065830453) and [development CI, `49ef7f5`](https://github.com/devleo-m/copperlid/actions/runs/49065903437) passed on Linux and Windows. Independent disk-rate comparison and formal dependency/license notice review remain open. BM-005 passed 60 local tests, formatting, Clippy, release build, process comparisons against `ps` and a finite tree query. PID/PPID/UID/state matched; RSS and age were consistent across separate observations. [PR #5](https://github.com/devleo-m/copperlid/pull/5), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49067620312) and [development CI, `e94a2eb`](https://github.com/devleo-m/copperlid/actions/runs/49067696787) passed on Linux and Windows. BM-006 passed 68 tests on each of Linux and Windows in PR and development CI; local validation was reported successful. [PR #6](https://github.com/devleo-m/copperlid/pull/6), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49070096193) and [development CI, `46b44e0`](https://github.com/devleo-m/copperlid/actions/runs/49070199885). BM-007 passed 74 tests on each platform in PR CI, with successful post-merge Linux/Windows CI; the maintainer reported successful local tests and accepted the functional terminal prototype. [PR #7](https://github.com/devleo-m/copperlid/pull/7), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49073931187), [development CI, `48c05b1`](https://github.com/devleo-m/copperlid/actions/runs/49074145285). Visual refinement remains open before release (proposed BM-007-R1). BM-008 passed 83 local automated tests after correcting three explicit f32 stroke widths. [PR #8](https://github.com/devleo-m/copperlid/pull/8), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49077864611), [development CI, `33c755e`](https://github.com/devleo-m/copperlid/actions/runs/49078393258) and [master CI, `6619005`](https://github.com/devleo-m/copperlid/actions/runs/49079195669) completed successfully. The desktop has been observed running locally; full interaction, visual acceptance and benchmarks remain open. BM-009-A validated in Linux/Windows CI and integrated. BM-009-B desktop localization integrated; 94 local tests and Linux/Windows post-merge CI passed. Desktop UX revision prepared; acceptance pending. Security, testing and compatibility documents can be separated later when they contain real evidence.

## BM-009-B desktop localization (integrated)

The desktop stores a session-only `Language` and scopes presentation helpers to the render thread with a panic-safe restore guard. Static phrases and compile-time checked format variants are embedded; OS-provided identifiers, units, error codes, command syntax and export fields are never translated. The guide page is independent of measurements. The selected displayed frame is serialized via the BM-009-A summary allowlist on an explicit clipboard request; no automatic disk writes, collection changes, or new dependency. CLI/TUI translation remains BM-009-C. The developer validation script retains timestamped TXT outside the repository and atomically writes a branch-named Markdown report to ignored `document/` files, preserving failure status. Manual desktop verification is still required.

BM-009-A passed 91 tests on Linux and Windows in post-merge CI ([PR #10](https://github.com/devleo-m/copperlid/pull/10), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49443236875), [development CI](https://github.com/devleo-m/copperlid/actions/runs/49443255173)). The previous local report was not retained.

## Desktop UX revision (UX-001–007, R2 prepared)

**ADR-0013:** Preserve the collectors, engine, metric definitions, summary allowlist and locale mechanism. Improve the desktop presentation in place using egui; do not add runtime dependencies or web assets. The four source SVGs in `assets/brand/` remain authoritative. Derived RGBA textures in `crates/gui/assets/` use 540×160 horizontal marks, 96×96 symbols and a 9-cell line-icon atlas (48×48 per icon, consecutive RGBA cells). Each texture is cached for the lifetime of the desktop view. The source SVG geometry and colors are preserved in the derivatives; no font loading or SVG parsing at runtime. Window icon uses the dark symbol; actual window-manager behavior varies. Asset dimensions are tested.

The menu groups monitoring, education and settings; collapse state and settings are in memory only. Settings retain the existing session theme and locale. Educational help uses drawn information symbols on native buttons; hover shows the explanation, activation opens one separate help window. No inline layout expansion. The existing history segments still reject gaps and invalid measurements; axes use 0–100% and actual monotonic span. Hover selects the nearest retained observation, not an interpolated sample. Display pause preserves the existing frame/history. Overview process headings distinguish PID, CPU and RSS. OS identifiers remain literal and sanitized.

Export controls in Overview use the existing summary serializer for the displayed frame. A user may request clipboard delivery or enter an absolute path and choose CSV or JSON Lines. A single explicit worker creates a new file with `create_new` (no overwrite, refuses existing final symlinks), requests mode 0600 on Unix, writes and syncs contents, and reports a coarse error kind. No automatic file output. Failed writes can leave a partial new file; directory selection is explicit. Closing the desktop joins an outstanding save worker, so slow filesystem operations may delay shutdown. A native file chooser is deferred. Exported values retain locale-independent schema and numeric conventions.

Test plan: prior 94 Rust tests plus two new tests for asset dimensions and non-overwriting file export (96 expected per platform); existing headless page rendering expands to nine pages, three locales, both themes and two menu widths. This is not evidence of actual rendering quality or keyboard accessibility. Manual review must exercise logo, settings, all pages, axes/hover, information controls, export copy/save/duplicate rejection, pause/resume, compact navigation, resizing and close. Full accessibility review and more extensive per-page visual refinements remain open. No native Windows collection is added.

**R2 review:** [PR #12](https://github.com/devleo-m/copperlid/pull/12) was merged at `bddbe5d`; the first visual revision was rejected by the maintainer and the [development CI](https://github.com/devleo-m/copperlid/actions/runs/49453629921) failed on `chunks_exact_to_as_chunks` in `brand.rs` on both platforms. The proposed correction uses `as_chunks::<CELL>().0.iter()`. R2 keeps raw collectors and summary schemas unchanged. Navigation is less visually dense, settings use explicit choices, and help appears in its owning column or heading. The guide splits the existing reviewed text into topics and privacy/export instructions. Storage starts its first volume query from the desktop poll path, never from headless draw; subsequent refresh remains explicit. Network defaults to interfaces reporting `up`, not guessed hardware classes, with all other states available via a filter. No state is fabricated. CPU logical cards use a responsive grid and RAM/swap are arranged side by side when width permits. Existing tests are retained, with two new checks for the filter and guide section format (98 planned per platform). Compilation, pixel-level review, keyboard and assistive technology behavior remain unverified.

## BM-009-C — Terminal localization and V1 platform scope

**Decision:** V1 targets Linux x86-64 exclusively; BM-010 and BM-011 are deferred beyond V1. Preserve existing unsupported-platform handling and OS-independent core contracts. No Windows package, monitoring support or mandatory Windows CI is promised. Further aesthetics are deferred; learning, correctness, performance and privacy remain priorities.

A thread-local presentation locale defaults to English and is scoped with a restoration guard. CLI accepts a leading `--lang en|pt-BR|es`; `guide` with an explicit code overrides it. TUI retains its current locale in session state and scopes it for each render; `l` cycles language without resetting selection, filters, or pause. Translated format strings are compiler-checked. Native strings are sanitized but not translated; units and numeric notation are stable. Structured export code and data schema remain unchanged. No new dependencies or collectors. GUI guide normalizes CRLF before parsing blank-line-separated sections.

UX-R2 local Linux (98 tests, 30 checks) and post-merge Linux CI passed; Windows failed the educational-topic parsing test. Maintainer accepted the prototype. BM-009-C passed Linux PR CI (102 tests) and post-merge CI; the maintainer confirmed the languages manually. Windows CI is deferred.


## BM-012 — Evidence-based quality review

**Decision:** keep diagnostic tooling separate from the runtime. The Python 3.11+ standard-library developer script reads the existing Cargo metadata and only `/proc` records for its own CLI child or an explicitly selected matching Copperlid release process. It checks process start ticks to reject PID reuse, observed UIDs and effective capabilities, monotonic interval CPU deltas and sampled RSS. The finite child is reaped (terminated only on cleanup if needed); attached processes are never signaled. No privilege elevation, new runtime dependency, remote telemetry, automatic remediation or upload. Reports are ignored and atomically replaced with private permissions. Explicit audit mode may contact RustSec using the separately installed cargo-audit developer tool.

Strict summary output tests independently validate the allowlisted field set, primitive types, sample sequence and memory arithmetic, without printing raw exports. Detailed monitor output is discarded during the baseline. Cargo metadata inventory is an input to license/notice review, not a legal determination or a complete binary SBOM. Advisory results must be interpreted and database freshness reviewed; system libraries are out of scope of Cargo.lock. Missing/failed scans are never reported as clean. Native OS counters, snapshots, engine and interfaces are unchanged in this delivery.

CI executes deterministic tooling tests; native measurements are local and workload-dependent. Short-run RSS changes are not proof of leaks or leak freedom. For release review, collect idle and interactive GUI/TUI samples, repeat longer sessions, verify normal exit and privacy, review prior regression fixtures (missing sources, process reuse, counter regression, bounded history), inspect dependency advisories and actual license notices, then resolve release-blocking findings. Record real evidence, not predicted results. BM-012 stays open until review is complete.


### Dependency security review (BM-012-R1)

The initial local RustSec scan reported zero vulnerability entries, two unmaintained-package warnings and three unsoundness warnings. This is not security clearance. The remediation candidate pins Linux `rustix` 1.1.6 and Ratatui 0.30.2, retaining Crossterm 0.28.1 with the explicit compatible backend and layout cache. Cargo must resolve the lockfile locally; every resolved `lru` must be at least 0.18.2 in the 0.18 series, with no older affected copy. A clean build, existing regression tests, manual TUI interaction and a fresh advisory scan are required before accepting the candidate.

- [RUSTSEC-2026-0486](https://rustsec.org/advisories/RUSTSEC-2026-0486.html): `rustix` 1.1.5 affected; fixed from 1.1.6. Copperlid directly uses filesystem capacity and system-parameter APIs, not the affected extended-attribute APIs; transitive reachability has not been exhaustively established.
- [RUSTSEC-2026-0002](https://rustsec.org/advisories/RUSTSEC-2026-0002.html) and [RUSTSEC-2026-0253](https://rustsec.org/advisories/RUSTSEC-2026-0253.html): `lru` 0.12.5 affected; a version at least 0.18.2 covers both published fixes. Ratatui 0.30.2 uses the 0.18-compatible core dependency chain. Verify actual resolution and reject older copies; no direct unused dependency or advisory suppression.
- [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436.html): `paste` is unmaintained; no patched version. The old lockfile included it through Ratatui and an Apple Metal dependency. The updated Linux dependency tree and full lockfile must be checked separately; do not claim removal solely because one parent changed.
- [RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192.html): `ttf-parser` is unmaintained; no patched version. It is reached through the GUI font-rendering chain (`ab_glyph` / `owned_ttf_parser`). Keep the GUI unchanged for this narrow review; assess the remaining warning and upstream migration options before release. No claim of exploitability or non-exploitability.

Do not ignore RustSec warnings, edit checksums manually, use unofficial forks, or run a blanket dependency update. Preserve the Linux-only V1 scope. Remaining unmaintained warnings require a documented risk decision, not an automatic pass. GUI/TUI resource measurements, license notices, system libraries, and release review remain open.

### Release readiness review (BM-012-R2)

The maintainer's BM-012-R1 local reports confirmed the resolved Rustix 1.1.6, Ratatui 0.30.2 and LRU 0.18.5, with 102 Rust tests, 12 Python tests and 35 automated checks passing. The RustSec report no longer listed the three previous unsoundness warnings. Two informational maintenance warnings remain: [paste](https://rustsec.org/advisories/RUSTSEC-2024-0436.html) and [ttf-parser](https://rustsec.org/advisories/RUSTSEC-2026-0192.html); neither advisory lists a patched version. The proposed V1 approach is to retain the pinned GUI stack and review the selected Linux reverse dependency trees, not suppress the advisories or introduce unofficial forks. The maintenance risk requires an explicit release decision; no reachability or non-exploitability conclusion follows from a reverse tree. Fresh scans may identify additional risks.

The existing Python developer tool retains the finite CLI baseline (5–45 seconds), and extends attached measurement to 5–1800 seconds. Optional `--kind gui|tui` checks the corresponding release executable and, for TUI, the command argument without logging the command line. The process identity and executable are rechecked after measurement. The target is not signaled. Reports identify the selected interface, with CPU relative to one logical CPU and sampled RSS, and remain private and local. A 120-second observation during idle/interaction is a preliminary benchmark; longer repeated sessions and normal exit require maintainer evidence.

Explicit `--release-review` uses Cargo's locked offline Linux normal/build tree for the two deliverable binaries, maps name/version to metadata, and collects candidate license/copyright/notice files from package directories (including nested font notices). Original-byte hashes are recorded; text is decoded and indented for private review. Symlink notice files and escaping declared paths are rejected; missing, oversized or unreadable texts require manual review. Direct ELF NEEDED entries via readelf are supplementary, not the entire runtime closure. This report is intentionally PENDING, returning 2; it never certifies redistribution rights, chooses a dual license, or automatically packages notices. Existing CI and local validation execute deterministic tests of the tool. No application Rust code or Cargo.lock change. Before BM-013, review actual applicable licenses and notices, native library obligations, residual advisories, normal close and performance evidence; no security certification or leak-freedom claim.

### Private release candidate assembly (BM-013)

The developer-only Python standard-library tool `script/copperlid_release.py` consumes the already validated locked build and the existing Linux normal/build tree selection. It checks ordinary-user Linux x86-64 execution, ELF identity and executable modes, collects exact local notice bytes using the existing candidate discovery, stores package/repository/VCS metadata and missing-notice entries, and writes a private tar.gz and SHA-256 outside the repository. Fixed archive metadata and ordering make archive assembly deterministic for identical input bytes, not the Rust build reproducible. The archive contains candidate notices, not final license compliance evidence. It verifies member paths, types, modes and bytes, extracts only its own expected regular files into a temporary directory and exercises the extracted executables and summary schema. No installation or upload is performed.

The preliminary TUI measurement uses a drained pseudo-terminal and sends the normal quit key; GUI sampling requires a live desktop and stops only the child launched for the test. No attached existing process is terminated. GUI normal close, interaction, longer stability and clean-system compatibility remain separate evidence. Explicit `--audit` allows a RustSec refresh. The concise local report is ignored by Git, and exit 2 preserves the pending review status even if candidate packaging passes. Missing notice metadata is not a license selection or legal clearance. Distribution of binaries remains blocked pending review and a separate maintainer-approved release action. Public source version and MIT project license are unchanged; no Rust or Cargo.lock change.

### Pinned notice evidence and isolated runtime smoke (BM-013-R1)

The explicit `--recover-notices` developer command uses a fixed package/version, upstream commit, path, Git blob identity and byte-size mapping. Local package VCS identity and registry source must match. Downloads are HTTPS, redirect-free, bounded text only, never executed; repeated identical URLs are cached in memory. Original bytes and SHA-256 are preserved in the private candidate. The default-font package additionally checks the upstream font license filenames missed by the generic scanner and extracts copyright/name metadata from the four local font binaries after verifying their pinned identities. A failed recovery is a failed check; no Rust dependency or application runtime change. `--skip-interface-measurements` retains previously collected evidence without claiming new measurements. CI exercises packaged-equivalent release executables in a separate minimal Ubuntu 24.04 container using a read-only bind mount, ordinary UID, no capabilities and no network; record the tested image identity. This verifies a narrow headless runtime path, not the full desktop or every distribution. See [the release review](RELEASE-0.1.0.md) for manual approval gates. No auto-publication or redistribution clearance.
