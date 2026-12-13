# Copperlid — Roadmap

## Current state

The public [repository](https://github.com/devleo-m/Copperlid), MIT license, three main documents and brand SVGs are present. BM-000 awaits local Rust/Git and reference-environment validation, and confirmation of the approved artwork and name clearance (clearance may be deferred by an explicit decision). Initial BM-001 source and a narrow Linux collection slice of BM-002 are prepared for review. Build, test and CI results are pending; no release has been validated.

## V1.0

The goal is a free, offline, read-only system monitor and learning tool, with CLI, TUI and GUI on Linux and Windows x86-64. Implementation follows the Blue Team study topics when relevant; learning takes priority over feature count.

- [ ] **BM-000 — Foundation:** review documentation and brand assets, check name availability, select Linux/Windows reference environments, validate Rust and Git.
- [ ] **BM-001 — Rust workspace and CI:** minimum core, collector contract, fake collector, CLI help/version; fmt, Clippy, tests and native Linux/Windows builds. Source prepared; validation pending.
- [ ] **BM-002 — Hardware inventory:** Linux system, CPU topology, RAM and storage; compare with native tools. Study 01.01–01.02. Early slice prepared: OS/architecture, available parallelism and physical memory. Topology and storage remain pending.
- [ ] **BM-003 — CPU and memory:** native counters, sampling, calculations and fixtures. Study 01.02.
- [ ] **BM-004 — Storage and network:** volumes, I/O and interface traffic rates; distinguish capacity from activity. Study 01.02–01.03, 02.01.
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
