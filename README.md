<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/copperlid-horizontal-dark.svg">
    <img src="assets/brand/copperlid-horizontal-light.svg" width="360" alt="Copperlid">
  </picture>
</p>

# Copperlid

**Understand your machine.**

Copperlid is a free, open-source system monitoring and learning tool under development for Linux and Windows. It aims to explain what your computer is doing, where its measurements come from, and what those measurements can and cannot tell you.

**Project status:** initial Rust workspace and Linux CLI source prepared (BM-001, early BM-002). Build, tests and CI require validation. No installable release or benchmark results are available yet. Native Windows collection is not implemented.

## Quick start

Install [Rust via rustup](https://rustup.rs/) and the platform's native linker (on Ubuntu, the `build-essential` package if needed). The repository pins the Rust toolchain and its components.

```sh
cargo run --locked -p copperlid-cli -- --help
cargo run --locked -p copperlid-cli -- --version
cargo run --locked -p copperlid-cli -- info
```

`info` is currently Linux-only. It reads physical memory from `/proc/meminfo` and displays the compile-target OS and architecture and Rust's available-parallelism estimate. No elevated privileges, network access or machine identifiers are required. Available parallelism is not physical CPU topology. Missing memory values are reported as unavailable, not zero. Physical memory refers to the kernel's reported usable memory, not necessarily the installed DIMM capacity.

## Planned V1.0

- Native Rust core with platform-specific collectors.
- Command-line queries, interactive terminal and desktop dashboard.
- CPU, memory, storage, network and process metrics, with educational explanations.
- Offline, read-only operation; no account, telemetry, cloud service or required paid API.
- Local, explicit JSON/CSV export; Linux and Windows x86-64.

## How it is designed

```mermaid
flowchart LR
    OS[Linux / Windows] --> C[Collectors]
    C --> E[Core and engine]
    E --> P[Shared presentation]
    P --> CLI[CLI / TUI]
    P --> GUI[Desktop GUI]
```

See [architecture](docs/ARCHITECTURE.md) and [roadmap](ROADMAP.md). Engine, TUI, GUI and Windows native collection remain planned.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
```

Do not submit real machine identifiers, secrets or confidential logs. Public documentation and code use English.

## License and brand

This project is licensed under [MIT](LICENSE), copyright (c) 2026 devleo-m. Official brand artwork is stored in `assets/brand/`. Trademark clearance remains pending.
