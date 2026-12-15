# Copperlid 0.1.0 — release review and draft notes

**Status: private candidate; not approved for redistribution.** This document records evidence, recommended decisions, and the remaining release gates. No Git tag, release or distribution is created by BM-013-R1.

## Proposed distribution scope

- Initial pre-release for Linux x86-64; tested reference Ubuntu 24.04.5. Other distributions and Windows are not promised.
- Two executables: `copperlid` (CLI/TUI) and `copperlid-gui` (desktop). Free, local, read-only, offline, no telemetry or automatic elevation. No system vulnerability scanner or remediation.
- The application's code is MIT. Third-party components, bundled fonts and any distributed runtime components retain their own applicable terms. A published package needs reviewed accompanying notices, not merely the application's MIT file.
- Use a clean, CI-green source revision, verify SHA-256, and record the exact release commit. The current private archive is not an approved public artifact. Do not rename it to bypass the gate.

## Existing evidence

BM-013 was integrated in [PR #18](https://github.com/devleo-m/copperlid/pull/18). Maintainer's local report: 35 PASS, 0 FAIL, 1 optional SKIP. Previous private candidate SHA-256 `ffd4cad3fbdc7e0378eca67bd907fafca6619a144e8a847a7a5236d95468951a`, built from base `fc8d3579f6a51a62337a3b5e460ef2dd1892f104` plus task changes. Both extracted binaries' version/help and summary-export checks passed. 195 selected external normal/build packages, 317 notice candidates, 10 gaps. [Post-merge BM-013 CI](https://github.com/devleo-m/copperlid/actions/runs/49467476389) completed successfully. The new recovery must be validated against the actual local dependency cache; these counts are historical, not predicted test results.

| Interface | Observation | Mean CPU (one logical CPU) | Median RSS | Sampled peak RSS | Last vs first RSS window |
|---|---:|---:|---:|---:|---:|
| CLI (BM-012-R2) | 45 s | 4.578% | 3.957 MiB | 4.035 MiB | +0.373 MiB |
| TUI (BM-013) | 120 s | 4.517% | 4.191 MiB | 4.191 MiB | -0.010 MiB |
| GUI (BM-013) | 120 s | 9.842% | 91.309 MiB | 91.434 MiB | +3.677 MiB |

The reference machine has 16 logical CPUs. These are separate observations under local conditions, not a performance guarantee. Both interface samples were unprivileged. TUI quit normally; the GUI test-owned process was stopped by the harness, so a normal window close and long-run stability remain unverified. No new Rust application code is changed in BM-013-R1.

## Notice recovery plan

| Packages | Exact upstream revision | Source files |
|---|---|---|
| ecolor, eframe, egui, egui-winit, egui_glow, emath, epaint 0.31.1 | [1669e52](https://github.com/emilk/egui/tree/1669e52a7ccfc3489c1b0999b9ed48894a0b3887) | LICENSE-MIT, LICENSE-APACHE |
| gl_generator 0.14.0 | [ea503e8](https://github.com/rust-windowing/gl-rs/tree/ea503e8d5fb6d73c6030e6191ce738cd3bf3433e) | LICENSE |
| khronos_api 3.1.0 | [f150967](https://github.com/rust-windowing/gl-rs/tree/f150967b1c44ae888e6676f93f639ebc82771bdc) | LICENSE |
| profiling 1.0.18 | [8271551](https://github.com/aclysma/profiling/tree/8271551172eb6fa4cba47369aedd93790c623df9) | LICENSE-MIT, LICENSE-APACHE |
| epaint_default_fonts 0.31.1 | [1669e52](https://github.com/emilk/egui/tree/1669e52a7ccfc3489c1b0999b9ed48894a0b3887/crates/epaint_default_fonts/fonts) | root MIT/Apache texts; Hack-Regular.txt, OFL.txt, UFL.txt, emoji-icon-font-mit-license.txt; extracted font name metadata |

The generic filename scan previously recognized OFL.txt but did not match the other three font notice filenames. The pinned recovery verifies these exact files and the four local bundled font binaries, and includes their copyright/name metadata. Do not relicense the fonts as MIT merely because the application is MIT. Review the font texts and copyright/name records together. Preserve their names and notices, and do not distribute the fonts separately or modify them for V1. The source tree also contains generated API bindings and Khronos registry data; review their applicable attribution, not just the top-level gl-rs license. Review applicable copyright notices, selected dual-license alternatives, any source-file-only notices, and Rust/toolchain runtime attribution. The conservative normal/build inventory includes packages that may not be embedded in the released binaries; it is not a binary SBOM. The recovery check closes known missing-file evidence only. Embedded copyright (TrueType name ID 0) may not be found by the bounded reader. Preserve the verified font and license evidence, report each missing embedded attribution separately as PENDING, and resolve attribution from the corresponding authoritative notices before public distribution. Missing metadata is not a hash mismatch, and verified recovery is not a license approval.

## Residual risk decision (proposed, not approved)

- [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436.html): `paste` 1.0.15 is unmaintained. The prior selected Linux normal/build reverse tree was empty. It remains in the all-target lockfile, so keep the warning visible; do not infer all-platform absence.
- [RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192.html): `ttf-parser` 0.25.1 is unmaintained, in the desktop font dependency chain. Recommend accepting the documented maintenance risk for an initial pre-release only if the fresh scan remains free of vulnerability and unsoundness findings and no new untrusted font ingestion is introduced. Reevaluate when the GUI stack is updated or an advisory changes.
- Last local audit reported zero vulnerability entries and two maintenance warnings, no unsoundness warnings. A scan is not a security certification. Do not add advisory suppressions. Review and explicitly record the maintainer's decision before public distribution.

## Native runtime and compatibility

The prior direct ELF NEEDED entries were `libgcc_s.so.1`, `libc.so.6`, `ld-linux-x86-64.so.2`, and GUI additionally `libm.so.6`. They are runtime dependencies supplied by the host, not copied into the archive. GUI rendering also needs compatible display and graphics libraries loaded at runtime; direct NEEDED entries are not a complete runtime closure. The new isolated Ubuntu container smoke tests CLI export and both executables' headless commands without a build environment or network. The actual native desktop is not tested by that headless check; do not claim portability to every distribution. Review applicable runtime/toolchain license obligations separately.

## Release approval checklist

- [ ] Local validation passed, pinned notice recovery PASS and zero missing texts; archive smoke passed.
- [ ] PR and post-merge Linux CI green, including isolated runtime smoke; record tested image and commit.
- [ ] Review actual recovered and local candidate texts, font attribution, generated bindings and runtime/toolchain obligations. Prepare reviewed distribution notices and retain attribution. Candidate files are evidence, not automatic compliance.
- [ ] Fresh unsuppressed RustSec audit; review all new findings and explicitly accept or remediate residual maintenance warnings.
- [ ] Verify a normal desktop close and document the supported reference environment. Longer-run stability and clean native desktop compatibility must either be validated or explicitly remain limitations of a clearly labeled pre-release.
- [ ] Review name/brand clearance before public distribution; approve exact clean revision, final package, checksums, and release notes. Publish manually only after approval.

## Draft GitHub release notes (not published)

**Copperlid v0.1.0 — initial Linux pre-release**

Understand your machine. An educational system monitor in Rust with CLI, interactive terminal dashboard and desktop GUI. Inspect CPU, RAM/swap, filesystem capacity, storage I/O, network interface counters, processes and parent relationships. Summary JSON/CSV exports minimize local identifiers. English, Brazilian Portuguese and Spanish are available. No accounts, telemetry, remote service, automatic elevation or remediation. Linux x86-64 only; Windows is a future goal. This is an educational pre-release, not a production security agent or a system vulnerability scanner. Review exported data before sharing. Supported environment, known limitations, verified checksums and third-party notices must accompany the final artifact.
