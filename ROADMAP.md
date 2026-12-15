# Copperlid — Roadmap

## Current state

Copperlid is in early development (pre-alpha). The repository, MIT license, three main documents and brand SVGs are present. Rust 1.100.1 and Git were exercised on Ubuntu 24.04.5 x86-64. The first Linux CLI is functional: local formatting, Clippy, all 11 tests and the release build passed; memory measurements were checked against `/proc/meminfo`. Native CI passed on Ubuntu 24.04 and Windows Server 2025 at commit `c9ad818` ([run 49057570504](https://github.com/devleo-m/copperlid/actions/runs/49057570504)). Windows CI validates compilation, tests and CLI version, not native Windows monitoring. BM-001 is complete: PR #1 was merged into development at `ed733df`, with [successful CI](https://github.com/devleo-m/copperlid/actions/runs/49059581640). BM-002 expanded Linux inventory passed local formatting, Clippy, 19 tests and release build. The native CLI output matched `lscpu`, `lscpu -C`, `lsblk`, `uname -r` and `/etc/os-release`; RAM and swap were consistent with `free -h` across separate observations. Code is published in [commit `90d33ab`](https://github.com/devleo-m/copperlid/commit/90d33abcb88023e1160321ed1ffdc68815c927fb). BM-002 is complete: [PR #2](https://github.com/devleo-m/copperlid/pull/2), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49062543208) and [development CI, `18299c9`](https://github.com/devleo-m/copperlid/actions/runs/49062632552). BM-003 finite CPU and memory sampling was exercised locally against vmstat and free, and completed three intervals. [PR #3](https://github.com/devleo-m/copperlid/pull/3) was merged; [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49063903822) and [development CI, `e608d2e`](https://github.com/devleo-m/copperlid/actions/runs/49064297591) passed on Linux and Windows. BM-004 was functionally exercised on Ubuntu: filesystem capacities matched `df -B1 -l` within one 4096-byte allocation change, interface inventory and byte counters were consistent with `ip -s link`, and three disk/network samples completed. [PR #4](https://github.com/devleo-m/copperlid/pull/4), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49065830453) and [development CI, `49ef7f5`](https://github.com/devleo-m/copperlid/actions/runs/49065903437) passed on Linux and Windows. Independent disk-rate comparison and formal dependency/license notice review remain open. BM-005 passed 60 local tests, formatting, Clippy, release build, process comparisons against `ps` and a finite tree query. PID/PPID/UID/state matched; RSS and age were consistent across separate observations. [PR #5](https://github.com/devleo-m/copperlid/pull/5), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49067620312) and [development CI, `e94a2eb`](https://github.com/devleo-m/copperlid/actions/runs/49067696787) passed on Linux and Windows. BM-006 passed 68 tests on each of Linux and Windows in PR and development CI; local validation was reported successful. [PR #6](https://github.com/devleo-m/copperlid/pull/6), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49070096193) and [development CI, `46b44e0`](https://github.com/devleo-m/copperlid/actions/runs/49070199885). BM-007 passed 74 tests on each platform in PR CI, with successful post-merge Linux/Windows CI; the maintainer reported successful local tests and accepted the functional terminal prototype. [PR #7](https://github.com/devleo-m/copperlid/pull/7), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49073931187), [development CI, `48c05b1`](https://github.com/devleo-m/copperlid/actions/runs/49074145285). Further visual refinement is deferred until after release (proposed BM-007-R1). BM-008 passed 83 local automated tests after correcting three explicit f32 stroke widths. [PR #8](https://github.com/devleo-m/copperlid/pull/8), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49077864611), [development CI, `33c755e`](https://github.com/devleo-m/copperlid/actions/runs/49078393258) and [master CI, `6619005`](https://github.com/devleo-m/copperlid/actions/runs/49079195669) completed successfully. The desktop has been observed running locally; full interaction, visual acceptance and benchmarks remain open. BM-009-A validated in Linux/Windows CI and integrated. BM-009-B desktop localization was integrated and validated. BM-000 brand review, reference-environment confirmation and name clearance remain open. No installable release or performance benchmark has been validated.

## V1.0

The goal is a free, offline, read-only system monitor and learning tool, with CLI, TUI and GUI on Linux x86-64 (Windows deferred). Implementation follows the Blue Team study topics when relevant; learning takes priority over feature count.

- [ ] **BM-000 — Foundation:** review documentation and brand assets, check name availability, select a Linux reference environment, validate Rust and Git.
- [x] **BM-001 — Rust workspace and CI:** minimum core, collector contract, fake collector, CLI help/version; fmt, Clippy, tests and native Linux/Windows builds. Implementation and CI validated on master (`c9ad818`) and development (`ed733df`).
- [x] **BM-002 — Hardware inventory:** Linux system, CPU topology, RAM and storage; compare with native tools. Study 01.01–01.02. Initial Linux collection validated: OS/architecture, available parallelism and physical memory. Expanded Linux distribution/kernel, CPU topology, maximum clock, cache, swap and whole block-device inventory: local validation, PR CI and development CI passed. Filesystem free space is part of BM-004.
- [x] **BM-003 — CPU and memory:** native counters, sampling, calculations and fixtures. Study 01.02. Finite CLI sampling, aggregate/per-CPU delta calculations, RAM and swap usage validated locally and in PR/development CI. Continuous engine and bounded history remain BM-006.
- [x] **BM-004 — Storage and network:** volumes, filesystem capacity and free space, I/O and interface traffic rates; distinguish capacity from activity. Finite per-device I/O and per-interface traffic sampling plus one-shot local filesystem capacities functionally exercised and integrated; CI passed. Independent disk-rate comparison and formal license notice review remain open. Study 01.02–01.03, 02.01.
- [x] **BM-005 — Processes:** PID, parent, start time, CPU, resident memory, user/state where available; search and process tree. Finite list and tree validated with 60 local tests, native comparisons, Linux/Windows CI and integration. Study 01.05, 03.07.
- [x] **BM-006 — Engine and CLI:** bounded history, snapshot publication, cancellation, text/JSON output and shared presentation logic. 68 tests per platform; Linux/Windows PR and development CI passed.
- [x] **BM-007 — TUI:** overview, CPU, memory, processes, tree, disk I/O and network; functional prototype accepted and CI passed. Filesystem capacity stays in the finite CLI command.
  - [ ] Proposed **BM-007-R1 — TUI visual refinement:** improve hierarchy, spacing, navigation, chart readability and visual consistency with the desktop after the first release. Preserve the validated collectors and engine; visual acceptance remains open.
- [x] **BM-008 — GUI:** desktop functional prototype; 83 local tests, strict quality gate and PR/development/master CI passed. Full manual interaction, aesthetics and performance review remain open; Windows native collection is deferred to BM-010/011 after V1.
- [x] **BM-009 — Export and localization:** explicit JSON/CSV export, privacy redaction, PT-BR/EN/ES interface and educational help.
  - [x] **BM-009-A:** strict-allowlist numeric summary export and trilingual educational guide. 91 tests passed in Linux/Windows CI; integrated.
  - [x] **BM-009-B:** desktop language control, translated pages and guide, explicit summary clipboard export, branch Markdown validation report. 94 local tests and post-merge Linux/Windows CI passed; integrated. Visual refinements remain open.
  - [x] **BM-009-C:** CLI/TUI locale flag, session language cycle and translated human-readable labels. PR #14 passed 102 Linux Rust tests and post-merge CI; maintainer confirmed languages manually. Machine-readable schemas and privacy defaults retained.
- [ ] **Desktop UX revision (UX-001–007):** PR #12 failed Clippy and visual review; PR #13 corrected Clippy and delivered R2. Local Linux: 98 tests and 30 checks passed; post-merge Linux CI passed; Windows failed educational-topic parsing. Maintainer accepted the functional prototype; further aesthetic polish is deferred. Remaining UX IDs track future refinement, not a release blocker.
  - [ ] **UX-001:** approved logo and window icon, original line icons, typography and button styles.
  - [ ] **UX-002:** grouped collapsible navigation and session Settings.
  - [ ] **UX-003:** overview cards and time/percentage chart axes; actual observation hover.
  - [ ] **UX-004:** CPU, RAM, swap, storage and network readability; further per-page design review.
  - [ ] **UX-005:** labeled process table, metric help and process tree interpretation; further layout review.
  - [ ] **UX-006:** trilingual hover help and separate activation window; review language and coverage.
  - [ ] **UX-007:** prominent summary export, explicit save without overwrite, keyboard and contrast review; native file chooser and comprehensive accessibility verification remain open.
- [ ] **BM-012 — Quality and security:** regression tests, dependency/license review, privacy checks, performance measurements and QA. Local evidence tooling delivered for review; real baseline, RustSec findings, license/notice decisions, interactive measurements and long-run stability remain pending. Resolve blocking findings before BM-013.
- [ ] **BM-013 — Release:** native portable Linux packages, SHA-256 checksums, clean-machine testing and GitHub Releases.
- [ ] **BM-014 — Education and maintenance:** reviewed guides, reproducible exercises and release documentation; blog publication only if available.

## Definition of done

A task is complete only when its acceptance criteria, relevant tests and documentation have been reviewed. Record actual evidence and limitations in the commit or pull request; never claim tests that were not executed. Keep IDs stable. V1.0 requires native validation on Linux, portable releases and no known blocking defects.

## Later, not V1.0

Windows native collectors, Windows UI parity, Windows CI and Windows release packages (BM-010/011) are postponed without a deadline. Additional aesthetic redesign is deferred until after the initial Linux release.

- [ ] **BM-010 — Windows collector (deferred beyond V1):** native inventory and metrics; document platform differences and validate on Windows.
- [ ] **BM-011 — Windows interface parity (deferred beyond V1):** CLI/TUI/GUI smoke tests, standard accounts, Unicode, paths and display scaling.

GPU/temperature/SMART, local connections and logs, file integrity and explainable defensive indicators may be evaluated after the foundation is stable. Optional integration with the user's local AI may consume explicit, minimized exports. No AI runtime, MCP server, remote monitoring, paid service or automatic remediation is required now.

BM-009-A passed 91 tests on Linux and Windows in post-merge CI ([PR #10](https://github.com/devleo-m/copperlid/pull/10), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49443236875), [development CI](https://github.com/devleo-m/copperlid/actions/runs/49443255173)). The previous local report was not retained.

BM-009-B: [PR #11](https://github.com/devleo-m/copperlid/pull/11), [development CI](https://github.com/devleo-m/copperlid/actions/runs/49449713582) passed on both platforms. Local validation: 94 tests, 30 checks, no failures.

BM-009-C: [PR #14](https://github.com/devleo-m/copperlid/pull/14), [PR CI](https://github.com/devleo-m/copperlid/actions/runs/49458061658) and [development CI](https://github.com/devleo-m/copperlid/actions/runs/49458191143) passed on Linux. Windows is deferred; the previous Windows CI failure is retained as historical evidence, not a successful Windows validation.

### BM-012-R1 — Targeted dependency review

- [ ] Resolve and validate the Rustix/Ratatui update candidate, including the actual patched `lru` lockfile resolution.
- [ ] Review a fresh RustSec report, Linux dependency paths and remaining unmaintained-package warnings without suppressing advisories.
- [ ] Retest interactive TUI behavior. BM-012-R2 remains responsible for performance and redistribution evidence; BM-013 remains blocked by unresolved release risks.

### BM-012-R2 — Release readiness evidence

BM-012-R1 was merged in PR #16 after the local 102 Rust tests, 12 Python tests and 35 automated checks passed. The maintainer's fresh audit reported zero vulnerability entries, zero unsoundness warnings and two maintenance warnings. The lockfile contains 379 packages across targets; the Linux-filtered metadata reported 257 (not a runtime-only count). Local CLI baseline: 2.583% of one logical CPU and 3.512 MiB median RSS over 12 seconds. These are observations, not a sustained benchmark.

- [ ] Verify post-merge CI and repeat fresh RustSec audit without suppressions; review `paste` and `ttf-parser` selected Linux reverse trees and document a release risk decision.
- [ ] Collect 45-second finite CLI baseline and 120-second live GUI/TUI samples, including idle and interaction. Review RSS change, CPU and exit behavior; repeat longer runs as needed. No leak-freedom claim.
- [ ] Collect actual candidate license/notice texts, review embedded font licenses and direct/native runtime libraries. Decide applicable redistribution notices and include them in BM-013 before publishing binaries.
- [ ] Review read-only native collection, privilege behavior and explicit export paths. Record evidence and any residual limitations. Resolve release blockers before publishing. BM-012-R2 tooling is a candidate until tested locally; BM-013 and BM-014 remain next. No Windows implementation or redesign in scope.

### BM-013 — Private Linux release candidate

PR #16 passed Linux CI and resolved the three reported unsoundness warnings. PR #17 integrated the BM-012-R2 review tooling after the trailing-newline correction. The local report before that correction passed 102 Rust and 18 Python tests; Git whitespace was the only reported automated failure. The 45-second CLI observation was 4.578% of one logical CPU, 3.957 MiB median RSS and 4.035 MiB sampled peak. The audit listed zero vulnerability entries and two maintenance warnings. The local Linux normal/build review selected 195 external packages; ten lacked candidate notice texts. The `paste` reverse tree was empty for that selection and `ttf-parser` remained in the desktop font chain; this is not proof of exploitability or absence. GUI/TUI samples and manual review were not completed in BM-012-R2.

- [ ] Build and verify a private archive of both Linux x86-64 binaries, original project license, candidate third-party notices and SHA-256. Test extracted CLI/GUI headless commands and minimized exports; measure test-owned GUI and TUI without manual PIDs. Record failures and pending review honestly.
- [ ] Resolve missing license texts from exact upstream package revisions, applicable notices/fonts and native library obligations. Record acceptance or remediation of residual maintenance warnings; retain fresh unsuppressed audit and review normal exit, longer stability, and clean-machine compatibility.
- [ ] After the preceding gates pass, prepare a separately approved public artifact and GitHub release. No public release in this candidate task. BM-014 follows release preparation; no new application features or Windows support.

### BM-013-R1 — Close missing notice evidence and prepare release review

PR #18 integrated the private candidate tooling. The maintainer reported 35 automated checks passed, zero failed and one optional APT skip; the candidate archive, extracted smoke and two idle interface measurements passed. The TUI observed 4.517% of one logical CPU and 4.191 MiB median RSS; GUI observed 9.842% and 91.309 MiB over 120 seconds each, without elevated privileges. Normal GUI close and long-run leak freedom were not verified. Ten of 195 selected external packages lacked candidate notices. See [release review](docs/RELEASE-0.1.0.md) for the remaining release decision.

- [ ] Verify pinned upstream text recovery for the ten packages and the embedded fonts; retain byte hashes and upstream provenance. Do not conflate recovered texts with final legal review.
- [ ] Verify normal quality gate and isolated Ubuntu headless CI smoke; retain the prior idle evidence and document remaining GUI/long-run limitations.
- [ ] Review the completed notice inventory and residual RustSec warnings; explicitly approve the release artifact and source revision before distributing it. BM-014 educational work may proceed without expanding application scope.

### BM-014 — Embedded educational exercises and maintenance

PR #19 integrated pinned notice recovery; local evidence reported 32 Python tests passing, 11/11 pinned packages verified, 195 selected packages with zero missing notice candidates, and archive/smoke PASS. Post-merge Linux CI [49469965896](https://github.com/devleo-m/copperlid/actions/runs/49469965896) passed. Font attribution and broader redistribution review remain separate release gates; no public release is authorized.

- [ ] Validate nine trilingual staged investigation cases embedded in the existing Guide page and CLI `guide`, preserving all seven metric topics, privacy guidance and machine-readable schemas.
- [ ] Validate stable lab IDs, staged evidence and debrief structure, desktop collapse behavior and existing native/headless tests. The original introductory format was rejected in manual educational review; do not close BM-014 until the revised cases are accepted. Record maintainer content and desktop acceptance before closing BM-014.
- [ ] Maintain the [learning index](docs/EDUCATION.md), curriculum mapping, answer rubric and safe authorized local practice. No new dependencies, collectors, database, telemetry, automatic command execution or blog work.
- [ ] Keep BM-013 public-release approval separate. The educational milestone can be integrated while redistribution remains pending.
