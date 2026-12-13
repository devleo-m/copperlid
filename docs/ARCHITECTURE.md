# Copperlid — Architecture

Status: agreed direction; initial implementation prepared, validation pending. Initial decisions: 2026-12-12.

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

## Initial implementation (BM-001 / early BM-002)

`copperlid-cli` depends on `copperlid-core` and `copperlid-collectors`; collectors depend on core. `SystemCollector` provides a synchronous `collect()` contract returning `io::Result<SystemInfo>`. The initial CLI is a one-shot query, not a sampling loop. The fake collector returns deterministic snapshots. The `NativeCollector` selects Linux at compile time and returns an explicit unsupported error on other systems. Help and version do not require collection. Source is prepared; successful compilation and execution remain to be demonstrated.

| Metric | Source and unit | Meaning and limitations |
| --- | --- | --- |
| OS | `std::env::consts::OS`, string | Compile-target OS, not distribution or kernel version. |
| Architecture | `std::env::consts::ARCH`, string | Compile-target architecture, not full hardware identification. |
| Available parallelism | `std::thread::available_parallelism()`, count | Estimate available to this process; may reflect affinity or resource limits, not physical cores or guaranteed CPU topology. |
| Total physical memory | `/proc/meminfo` `MemTotal`, bytes | Usable memory reported by Linux; not necessarily installed RAM. Kernel values labeled `kB` are multiplied by 1024. |
| Available memory | `/proc/meminfo` `MemAvailable`, bytes | Kernel estimate of memory usable for new applications without swapping, not the same as `MemFree`. May be absent. |

All measurements are read on explicit invocation of `info`, without privilege elevation. The parser ignores unrelated fields, reports absent values as `None`, rejects malformed or duplicate relevant fields and uses checked arithmetic. An inaccessible procfs or invalid relevant field produces a collection error. Memory figures describe the procfs view and may differ from container memory limits. The CLI displays exact bytes and rounded GiB. These observations help establish a system baseline for defensive investigations; they are not evidence of compromise in isolation.

References: [Linux procfs documentation](https://docs.kernel.org/filesystems/proc.html), [Rust available_parallelism](https://doc.rust-lang.org/std/thread/fn.available_parallelism.html), [Rust 1.100.1 release](https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/).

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

Reference environments, detailed metric contracts, CI results and UI accessibility are pending validation. Security, testing and compatibility documents can be separated later when they contain real evidence.
