# Copperlid — Roadmap

## Current state

Copperlid is in early development (pre-alpha). The repository, MIT license, three main documents and brand SVGs are present. Rust 1.100.1 and Git were exercised on Ubuntu 24.04.5 x86-64. The first Linux CLI is functional: local formatting, Clippy, all 11 tests and the release build passed; memory measurements were checked against `/proc/meminfo`. Native CI passed on Ubuntu 24.04 and Windows Server 2025 at commit `c9ad818` ([run 49057570504](https://github.com/devleo-m/copperlid/actions/runs/49057570504)). Windows CI validates compilation, tests and CLI version, not native Windows monitoring. BM-001 is complete: PR #1 was merged into development at `ed733df`, with [successful CI](https://github.com/devleo-m/copperlid/actions/runs/49059581640). BM-002 expanded Linux inventory passed local formatting, Clippy, 19 tests and release build. The native CLI output matched `lscpu`, `lscpu -C`, `lsblk`, `uname -r` and `/etc/os-release`; RAM and swap were consistent with `free -h` across separate observations. Code is published in [commit `90d33ab`](https://github.com/devleo-m/copperlid/commit/90d33abcb88023e1160321ed1ffdc68815c927fb). BM-002 is complete: [PR #2](https://github.com/devleo-m/copperlid/pull/2), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49062543208) and [development CI, `18299c9`](https://github.com/devleo-m/copperlid/actions/runs/49062632552). BM-003 finite CPU and memory sampling was exercised locally against vmstat and free, and completed three intervals. [PR #3](https://github.com/devleo-m/copperlid/pull/3) was merged; [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49063903822) and [development CI, `e608d2e`](https://github.com/devleo-m/copperlid/actions/runs/49064297591) passed on Linux and Windows. BM-004 storage and network implementation is prepared; validation is pending. BM-000 brand review, reference-environment confirmation and name clearance remain open. No installable release or performance benchmark has been validated.

## V1.0

The goal is a free, offline, read-only system monitor and learning tool, with CLI, TUI and GUI on Linux and Windows x86-64. Implementation follows the Blue Team study topics when relevant; learning takes priority over feature count.

- [ ] **BM-000 — Foundation:** review documentation and brand assets, check name availability, select Linux/Windows reference environments, validate Rust and Git.
- [x] **BM-001 — Rust workspace and CI:** minimum core, collector contract, fake collector, CLI help/version; fmt, Clippy, tests and native Linux/Windows builds. Implementation and CI validated on master (`c9ad818`) and development (`ed733df`).
- [x] **BM-002 — Hardware inventory:** Linux system, CPU topology, RAM and storage; compare with native tools. Study 01.01–01.02. Initial Linux collection validated: OS/architecture, available parallelism and physical memory. Expanded Linux distribution/kernel, CPU topology, maximum clock, cache, swap and whole block-device inventory: local validation, PR CI and development CI passed. Filesystem free space is part of BM-004.
- [x] **BM-003 — CPU and memory:** native counters, sampling, calculations and fixtures. Study 01.02. Finite CLI sampling, aggregate/per-CPU delta calculations, RAM and swap usage validated locally and in PR/development CI. Continuous engine and bounded history remain BM-006.
- [ ] **BM-004 — Storage and network:** volumes, filesystem capacity and free space, I/O and interface traffic rates; distinguish capacity from activity. Finite per-device I/O and per-interface traffic sampling plus one-shot local filesystem capacities implemented; validation pending. Study 01.02–01.03, 02.01.
- [ ] **BM-005 — Processes:** PID, parent, start time, CPU, resident memory, user/state where available; search and process tree. Study 01.05, 03.07.
- [ ] **BM-006 — Engine and CLI:** bounded history, snapshot publication, cancellation, text/JSON output and shared presentation logic.
- [ ] **BM-007 — TUI:** overview, processes, disks and network; keyboard navigation, filters, details, graphs, pause and terminal restoration.
- [ ] **BM-008 — GUI:** native desktop dashboard, equivalent metrics, themes, accessible controls and responsive rendering.
- [ ] **BM-009 — Export and localization:** explicit JSON/CSV export, privacy redaction, PT-BR/EN/ES interface and educational help.
- [ ] **BM-010 — Windows collector:** native inventory and metrics; document platform differences and validate on Windows.
- [ ] **BM-011 — Windows interface parity:** CLI/TUI/GUI smoke tests, standard accounts, Unicode, paths and display scaling.
- [ ] **BM-012 — Quality and security:** regression tests, dependency/license review, privacy checks, performance measurements and QA.
- [ ] **BM-013 — Release:** native portable Linux and Windows packages, SHA-256 checksums, clean-machine testing and GitHub Releases.
- [ ] **BM-014 — Education and maintenance:** reviewed guides, reproducible exercises and release documentation; blog publication only if available.

## Definition of done

A task is complete only when its acceptance criteria, relevant tests and documentation have been reviewed. Record actual evidence and limitations in the commit or pull request; never claim tests that were not executed. Keep IDs stable. V1.0 requires native validation on both systems, portable releases and no known blocking defects.

## Later, not V1.0

GPU/temperature/SMART, local connections and logs, file integrity and explainable defensive indicators may be evaluated after the foundation is stable. Optional integration with the user's local AI may consume explicit, minimized exports. No AI runtime, MCP server, remote monitoring, paid service or automatic remediation is required now.