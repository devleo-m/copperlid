<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/copperlid-horizontal-dark.svg">
    <img src="assets/brand/copperlid-horizontal-light.svg" width="360" alt="Copperlid">
  </picture>
</p>

# Copperlid

**Understand your machine.**

Copperlid is an open-source educational system monitoring tool being built in Rust. Its goal is to help people understand how operating systems expose information about their computers, how metrics are calculated, and what those metrics mean.

> **Early development (pre-alpha).** The first Linux command-line prototype was validated. The expanded Linux hardware inventory passed local validation; BM-002 still awaits pull request CI and integration into `development`. The project is not a finished monitoring application and has no installable release yet.

## Current progress

| Milestone | Status |
| --- | --- |
| BM-000 — Foundation | Repository, license, documentation and brand assets present; final checks pending |
| BM-001 — Rust workspace and CI | Completed; local checks and Linux/Windows CI passed; integrated into `development` |
| BM-002 — Hardware inventory | Expanded Linux inventory locally validated; pull request CI and integration pending |
| BM-003–BM-014 | Planned |

### What works today

- Rust workspace with a shared core, native collector, deterministic fake collector and CLI.
- `copperlid --help`, `copperlid --version` and `copperlid info` (native collection on Linux only).
- Compile-target operating system and architecture, available parallelism estimate, total usable physical memory and available physical memory.
- Read-only local collection from `/proc/meminfo`, without elevated privileges or network access at runtime.
- Missing measurements displayed as unavailable rather than zero.

### BM-002 inventory (locally validated)

- Linux distribution, kernel release, CPU vendor and model, reported logical CPUs, physical cores and packages.
- Driver-reported maximum CPU clock and deduplicated cache sizes, when available.
- Total and free swap; whole block-device capacity, rotational and removable flags.
- Missing optional inventory values are shown as unavailable. The snapshot is not live monitoring.
- Disk capacity is not filesystem free space. Filesystem usage and I/O metrics are planned for BM-004.

### Validation evidence

| Environment | Verified behavior |
| --- | --- |
| Ubuntu 24.04.5 LTS (x86-64) | 19 tests passed, formatting and Clippy passed, release build and CLI executed; inventory compared with `lscpu`, `lscpu -C`, `free -h`, `lsblk`, `uname -r` and `/etc/os-release` |
| Ubuntu 24.04 (BM-001 CI) | Formatting, Clippy, tests, release build and CLI version smoke test passed |
| Windows Server 2025 (BM-001 CI) | Formatting, Clippy, tests, release build and CLI version smoke test passed; native collection remains unsupported |

CI evidence for BM-001: [master, commit `c9ad818`](https://github.com/devleo-m/copperlid/actions/runs/49057570504) and [development, commit `ed733df`](https://github.com/devleo-m/copperlid/actions/runs/49059581640). BM-002 local validation was reported for the changes published in [commit `90d33ab`](https://github.com/devleo-m/copperlid/commit/90d33abcb88023e1160321ed1ffdc68815c927fb); its own CI and integration remain pending.

## Run the current prototype

Install [Rust with rustup](https://rustup.rs/) and the native linker for your platform. On Ubuntu, install `build-essential` if necessary. The repository pins Rust 1.100.1 and the required components.

```sh
git clone --branch development https://github.com/devleo-m/copperlid.git
cd copperlid
cargo run --locked -p copperlid-cli -- --help
cargo run --locked -p copperlid-cli -- --version
cargo run --locked -p copperlid-cli -- info
```

The `info` command currently requires Linux. On Windows, help and version are supported, but `info` reports that native collection is unsupported. Available parallelism is an estimate for the current process, not a count of physical CPU cores. Physical memory is the kernel's reported usable memory, not necessarily installed DIMM capacity.

### Understand the output

`SYSTEM`, `CPU`, `MEMORY` and `BLOCK DEVICES` describe a single observation. Reported topology may differ from CPUs available to the process or the underlying physical host, especially in virtual machines. The maximum CPU clock is a driver-reported limit, not a live frequency. Cache totals are grouped by level and type. Block devices may be virtual or overlap; their capacities must not be summed as physical storage. Loop and RAM disks are excluded; logical devices can be included. No serial numbers or hostnames are collected by design.

## Planned scope for V1.0

The following features are goals beyond the current one-shot Linux inventory:

- Live CPU, memory, storage and network metrics; further platform inventory.
- Process monitoring, process trees, bounded metric history, search and filters.
- Interactive terminal UI (TUI) and native desktop GUI sharing the same monitoring core.
- Explicit local JSON/CSV exports and educational explanations in English, Portuguese and Spanish.
- Native Linux and Windows x86-64 support.

Copperlid is intended to remain free, offline and read-only: no accounts, database, background server, telemetry, paid APIs or automatic privilege elevation. It is not an antivirus, EDR or SIEM and does not classify processes as malicious based on names or resource consumption.

## Architecture

Current workspace:

```text
crates/
├── core/        # Shared models and collector contract
├── collectors/  # Native Linux and fake collectors
└── cli/         # Command-line executable
```

The sampling engine, shared presentation layer, TUI and GUI will be added only as needed. No graphical dependencies are needed for the current CLI.

See [ARCHITECTURE.md](docs/ARCHITECTURE.md) for engineering decisions and [ROADMAP.md](ROADMAP.md) for the full milestone plan.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
```

New work starts from `development` and is integrated through reviewed pull requests. Public documentation, code identifiers and technical comments use English. Do not submit secrets, private machine identifiers or confidential logs. Use synthetic fixtures for tests.

## Next milestone

Finish BM-002 pull request CI and integration, then start BM-003: sampled CPU utilization and memory monitoring.

## License

[MIT](LICENSE), copyright (c) 2026 devleo-m. Brand artwork is stored in `assets/brand/`. Definitive trademark clearance is pending.