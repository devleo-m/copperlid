# Copperlid — Investigation labs and maintenance

Nine staged cases, in English, Brazilian Portuguese and Spanish. The original metric guide and privacy section remain intact. Open the desktop Guide or run `copperlid guide pt-BR` (also `en` or `es`). The desktop case, follow-up evidence and model resolution are individually collapsible. The terminal prints the entire guide; stop before `[EVIDENCE-B]` and `[DEBRIEF]` until ready. The app does not execute commands or grade automatically.

## Workflow

1. Read only the case context and initial evidence A. Record a UTC timeline, observations with units, two or more plausible hypotheses, uncertainty, impact, and an evidence request. Perform calculations and optional authorized local practice. Use a private note; never post actual machine data.
2. Reveal evidence B. Identify which hypothesis gains or loses support. Record updated classification, confidence and escalation decision. A benign explanation does not erase a demonstrated operational incident.
3. Reveal the model resolution. Compare your reasoning, not merely the conclusion. Correct unsupported statements and distinguish simulated evidence from real measurements. In LAB-09, the historical project results are adapted for study, not a fresh audit.

| ID | Investigation | Required deliverable |
|---|---|---|
| LAB-01 | Inventory drift | Asset discrepancy analysis and change correlation |
| LAB-02 | CPU spike | Normalized CPU calculation, baseline comparison and alternate hypotheses |
| LAB-03 | Disk pressure | Throughput, IOPS and capacity calculations; escalation |
| LAB-04 | Outbound traffic | Counter deltas, baseline multiplier and attribution limits |
| LAB-05 | PID reuse | Instance timeline and independent process observation |
| LAB-06 | Telemetry gaps | Data validity classification and monitoring rule |
| LAB-07 | Evidence custody | Original/derivative hash record, approximate timeline and privacy limits |
| LAB-08 | Incident triage | Analyst ticket, evidence-based severity and N2 handoff |
| LAB-09 | Dependency risk | Before/after SCA decision, residual risk owner and verification |

## Analyst worksheet (private)

```text
Case ID / asset / UTC window:
Evidence A: source, values, calculations, limitations:
Hypotheses (at least two), confidence, disconfirming evidence:
Requested evidence and why:
Initial classification / priority / owner:
Evidence B: new facts and source reliability:
Updated classification / confidence / impact:
Actions or escalation under authorized runbook:
Outstanding gaps and follow-up:
Debrief corrections and repeatability notes:
```

Score manually, 0–2 each for evidence accuracy, quantitative reasoning, alternative hypotheses, revision after B, and actionable handoff (10 total). 0 absent or incorrect, 1 partial, 2 correct and supported. Record any unsupported allegation as a correction regardless of score. A high score is not professional certification. Do not score real incidents using this exercise rubric.

## Boundaries

Use only owned or authorized Linux environments, ordinary user permissions, and bounded non-destructive commands. The live observations are separate from the synthetic incidents. LAB-04 optionally runs a bounded loopback-only HTTP transfer of fictional bytes from a new temporary directory; stop only your own server and do not expose other files. LAB-05 starts only your own shell/sleep process tree; allow it to finish. LAB-07 creates a private evidence file in a new directory; never overwrite an existing artifact. If tools are unavailable, record the limitation. No simulated malware, scanning third-party systems, resource exhaustion, automated action or service modification. Copperlid cannot attribute network flows to a process or diagnose malware from utilization alone. Evidence labels are fictional; documentation IP addresses are used. No claims of SOC certification or forensic completeness.

## Maintainer acceptance

The four original guide sections must remain compatible with the desktop renderer. Section five is instructions; sections six to fourteen use stable LAB-01 through LAB-09 headings and exactly one `[EVIDENCE-B]` and `[DEBRIEF]` delimiter per case, in that order. Preserve identical datasets, IDs, units, command semantics and conclusions across locales. Render lab panels and follow-up/resolution closed by default. Run the locked quality gate and manually verify case navigation, delayed reveal and content quality. The original introductory labs passed automated checks but were rejected in human review. BM-014 is not accepted until the revised material is approved. Public binary distribution remains a separate gate.
