+++
id = "DEC-0093"
title = "Linux is the only platform Codebase tests and supports for now; macOS and Windows are out of scope until the owner reopens them"
status = "accepted"
kind = "product"
gain = "Missions are judged on one platform, the one development environments and agents run on. No mission spends time on a Windows form of a command, a macOS runner or a cross-platform acceptance line, and the exit criteria that ask for three systems stop being unreachable."
risk = "Code that is portable today drifts: a `sh` command, a path or a signal that only Linux handles goes in unnoticed, and macOS or Windows support later costs more than it would now. A user on a Mac meets bugs nobody saw."
size = "S"
size_means = "This decision, the platform line of design/11, the exit criteria that name three systems (DLV-0015 criterion 6) and the acceptance lines of ready missions; no code is removed."
review_if = "A user or a team asks to run Codebase on macOS or Windows, a release is planned that ships macOS or Windows binaries, or a portable piece of code is about to be rewritten for Linux only."
from = "human"
superseded_by = ""
amended_by = []
+++

## Context

The owner accepted this decision on 2026-12-07.

DEC-0035 (accepted 2026-11-23, from the design study) made `check`, `new` and `update` tier 1 on macOS, Linux and Windows from day one, with engines and tools tier 2 on Windows; design/11 §10 lists the tier 1 targets as darwin-arm64, linux-x64-gnu, linux-x64-musl, linux-arm64-gnu and windows-x64.

Practice has moved away from it. Since 2026-12-03 the CI runs on `ubuntu-24.04` only: the owner turned the macOS and Windows runners off for cost (the comment in `.github/workflows/ci.yml`, `nightly.yml` and `tools-real.yml`). The engines of DLV-0015 run their commands through `sh` (MIS-0101, MIS-0103), so they cannot run on Windows, and DLV-0015 exit criterion 6 still asks for fixtures run against the real tool "on the three systems".

The owner said on 2026-12-07: for now only Linux is tested, not even macOS, because development environments, and the agents that run missions, run on Linux. This decision records that and replaces DEC-0035.

## Decision

1. **Linux is the one supported platform.** linux-x64 with glibc, as the CI's `ubuntu-24.04` runner provides, is tested in CI and blocking. Other Linux targets (musl, arm64) are not tested until a release asks for them.
2. **macOS and Windows are out of scope.** No CI job runs on them, no acceptance line of a mission or exit criterion of a delivery asks for them, and no mission spends work to make something run on them.
3. **Nothing portable is removed.** Code, tests and job definitions that already handle macOS or Windows stay as they are (the commented runners stay commented). A mission may write Linux-only code (`sh`, `/proc`, Unix signals) where the portable form costs more, and says so in its report.
4. **Exit criteria and contracts follow.** A criterion or acceptance line that names three systems, macOS or Windows reads as Linux. `nf-plan` rewrites DLV-0015 criterion 6 to "on Linux" when this decision is accepted.
5. **Reopening is a new decision.** Support for macOS (first) or Windows comes back through a decision of the owner, with the platform's runners turned on in CI.

## Options set aside

- **Keep DEC-0035 (three systems tier 1).** The CI does not test it since 2026-12-03, the engines already break it, and every mission would carry acceptance lines nobody checks.
- **Linux tier 1, macOS tier 2 (tested when possible, not blocking).** Proposed on 2026-12-07; the owner chose not to test macOS at all for now. A non-blocking platform that no runner tests is support in name only.
- **Linux only, and remove the macOS and Windows code paths.** Smaller code, but irreversible work for no gain today, and it makes reopening a platform dearer.

## Consequences

- DLV-0015 criterion 6 becomes reachable: the engines' real-tool fixtures run on Linux in `tools-real.yml`.
- Reports stop listing "not run on macOS or Windows" as a gap; a mission notes only Linux-only code it adds on purpose.
- design/11 §10's platform line is out of date with this decision; it is a design document, so it gains a note pointing here rather than a rewrite.
- A release (DLV-0023 and later) ships Linux binaries only, unless a new decision says otherwise.
- DEC-0035 gets `superseded_by = "DEC-0093"` when the owner accepts this decision.

## Delta

Entries of `work/architecture.md`, applied by hand in the same pull request when the decision is accepted:

- `+ CNV-0013` Linux (x64, glibc) is the only platform tested and supported; macOS and Windows are out of scope, and portable code already there is kept — Why: development environments and agents run on Linux (DEC-0093)
