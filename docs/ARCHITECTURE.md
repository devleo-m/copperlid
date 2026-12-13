# Copperlid — Architecture

Status: BM-001 and BM-002 validated locally and in Linux/Windows CI and integrated into development. BM-003 validated functionally and in Linux/Windows PR and development CI. BM-004 implementation prepared; validation pending. Initial decisions: 2026-12-12.

## Design

Rust workspace with one shared monitoring core, OS-specific collectors and separate terminal and desktop executables. The aim is readable code and reproducible measurements, not unnecessary abstraction.

```mermaid
flowchart TD
    L[Linux procfs / sysfs] --> C[Linux collector]
    W[Windows native APIs] --> D[Windows collector]
    F[Fixture data] --> T[Fake collector]
    C --> M[Shared core]
    D --> M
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
| `crates/collectors` | Linux, Windows and deterministic fake adapters |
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
| ADR-0003 | Linux first; native Linux and Windows x86-64 support for V1.0. GitHub Actions for native CI and GitHub Releases for portable archives. No paid services without explicit approval. |
| ADR-0004 | Copperlid and the approved asymmetric symbol. Preserve SVG geometry, lowercase horizontal wordmark and transparent assets. Palette: graphite `#101418` (60%), slate `#242C34` (30%), mint `#65D6A3` (10%), soft white `#E9EDF2` for text. The ratio guides UI composition; semantic colors remain separate. Name clearance is pending. |
| ADR-0005 | Future optional local AI integration through explicitly authorized, minimized, versioned JSON. No automatic transmission, execution or AI dependency in V1.0. |
| ADR-0006 | Initial slice: Rust 1.100.1 (2026-11-27 stable release), edition 2024, three crates and no third-party Rust dependencies. Use a small standard-library CLI until command complexity justifies Clap. Include a read-only Linux memory query ahead of the remaining BM-002 inventory to validate the end-to-end contract. |

Add dated decisions here as needed, including alternatives, reason and consequences. If superseded, retain the original ID and record its replacement. Split into separate ADR files only when this section becomes hard to maintain.

## Current implementation (BM-001 / BM-002)

`copperlid-cli` depends on `copperlid-core` and `copperlid-collectors`; collectors depend on core. `SystemCollector` provides a synchronous `collect()` contract returning `io::Result<SystemInfo>`. The `info` command remains a one-shot inventory query. BM-003 adds a separate finite `sample` command. The fake collector returns deterministic snapshots. The `NativeCollector` selects Linux at compile time and returns an explicit unsupported error on other systems. Help and version do not require collection. BM-001 was validated on Ubuntu and in CI on Linux and Windows. BM-002 adds optional inventory fields to `SystemInfo`; local validation passed with 19 tests and native-tool comparisons. Its integration and Linux/Windows CI passed: [PR #2](https://github.com/devleo-m/copperlid/pull/2), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49062543208) and [development CI, `18299c9`](https://github.com/devleo-m/copperlid/actions/runs/49062632552).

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

`copperlid-core::metrics` defines `MetricsCollector`, `MetricsSnapshot`, `CpuCounters`, `CpuTimes` and `CapacityUsage`. `NativeCollector` implements the lightweight contract separately from `SystemCollector`. For CPU and memory, the Linux adapter reads `/proc/stat` and reuses the `/proc/meminfo` parser. The CLI owns the temporary finite loop, retaining only the previous and current observation. The future reusable sampling engine and history belong to BM-006.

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

## BM-004 storage and network (implementation prepared)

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

**ADR-0007 (BM-004):** Use Linux-only `rustix = 1.1.5` with `fs` for safe `statvfs` access instead of handwritten unsafe FFI or a shell subprocess. This supersedes the dependency-free initial slice only where needed. Generate and commit `Cargo.lock` with Cargo; keep the application `forbid(unsafe_code)`. Build-time dependency downloads are permitted; no runtime network service is required. Review the resolved dependencies and licenses before acceptance.

References: [Linux I/O statistics](https://docs.kernel.org/admin-guide/iostats.html), [network statistics](https://docs.kernel.org/networking/statistics.html), [mountinfo](https://man7.org/linux/man-pages/man5/proc_pid_mountinfo.5.html), [rustix statvfs](https://docs.rs/rustix/latest/rustix/fs/fn.statvfs.html).

## Measurement rules

- Store explicit units and timestamps. Use a monotonic clock for rates and distinguish unavailable, denied, unsupported, stale and warming-up values from zero.
- Linux sources include `/proc/stat`, `/proc/meminfo`, `/proc/diskstats`, `/proc/net/dev` and process metadata. Windows uses documented native APIs or validated portable collectors. Document each metric's source, formula, permissions and limitations alongside implementation.
- CPU and traffic rates need valid sample deltas. RAM used is an estimate based on available physical memory; do not conflate Windows commit, working set and pagefile. Disk capacity is not I/O rate. CPU per process may exceed 100% when 100% represents one logical processor.
- Track process identity by PID and start time where available. Handle process disappearance, counter resets and partial errors without crashing. No malware verdict based only on a process name or resource usage.
- Sample off the render thread, initially around 1 second; keep bounded history (initial target 120 global samples) and no unbounded queue. Export only on explicit request; redact sensitive data by default, sanitize terminal output and protect CSV consumers.

## Engineering and quality

Use clear English identifiers and comments. `//` explains why and OS-specific details, `///` documents public contracts, `//!` explains modules. Prefer safe Rust; isolate and justify necessary `unsafe` code. Add small focused tests for calculations, parsers, missing data, failure cases and regressions. Use fake collectors and synthetic fixtures instead of publishing private machine data.

From BM-001, CI should run on Linux and Windows:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
```

Version the toolchain and lockfile. Validate native desktop behavior manually where CI cannot cover it. Review dependencies and licenses, measure resource usage and test release archives in clean environments before publishing. Initial reference targets are CPU average up to 3% TUI / 5% GUI of total machine capacity, and resident memory up to 50 MiB / 200 MiB respectively; these are unmeasured budgets, not guarantees.

## Working agreement

Study the related system concept, specify a small task, implement, test, review and update the roadmap. Keep documentation close to the code and evidence. Contributors and coding agents must not expand scope, redesign the brand, change architectural decisions, add costs or claim unexecuted tests without explicit approval. No feature is complete merely because it compiles.

Ubuntu 24.04.5 x86-64 is the exercised local development environment. Linux and Windows CI passed for BM-001; native Windows collection and UI validation remain pending. BM-002 local verification passed on Ubuntu 24.04.5 x86-64, with successful PR and development CI. BM-003 functional comparison and both CI runs passed ([PR #3](https://github.com/devleo-m/copperlid/pull/3), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49063903822), [development CI](https://github.com/devleo-m/copperlid/actions/runs/49064297591)). Security, testing and compatibility documents can be separated later when they contain real evidence.