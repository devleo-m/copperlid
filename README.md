<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/copperlid-horizontal-dark.svg">
    <img src="assets/brand/copperlid-horizontal-light.svg" width="360" alt="Copperlid">
  </picture>
</p>

# Copperlid

**Understand your machine.**

[Português](README.pt-BR.md)

Copperlid is a planned free, open-source system monitoring and learning tool for Linux and Windows. It aims to explain what your computer is doing, where its measurements come from, and what those measurements can and cannot tell you.

**Project status: documentation and architecture foundation (BM-000).** No working application, installable release, CI results or benchmark results are available yet. The public repository exists and uses the MIT license. The application is not yet released.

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

Start with the [documentation index](docs/INDEX.md), [architecture](docs/ARCHITECTURE.md), [decision records](docs/adr/README.md) and [roadmap](docs/ROADMAP.md). Detailed engineering documentation is initially in Brazilian Portuguese; reviewed English and Spanish guides are planned.

## Development and contributions

The initial Rust workspace and build instructions will be added in BM-001. See [contribution guidelines](CONTRIBUTING.md) and the [current state](docs/CONTEXT.md). Do not submit real machine identifiers, secrets or confidential logs.

## License and brand

This project is licensed under [MIT](LICENSE), copyright (c) 2026 devleo-m. The brand is documented in [BRAND.md](docs/BRAND.md); trademark clearance and third-party notices remain pending.
