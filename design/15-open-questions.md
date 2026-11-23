# 15. Open questions for the owners

Ordered by how much they block. Each has my default if unanswered. Once answered they become decisions (DEC-…). Answers given so far are marked **Answered**.

| # | Question | Blocks | Default if unanswered |
| --- | --- | --- | --- |
| Q1 | **Portfolio sequencing**: in which order do Forgeron's milestones, Fonderie and Codebase get developer time over the next 6 months? | everything | **Answered 2026-11-23**: Jig and Bench are not dependencies; Codebase INI-0001 first, with the internal process in `work/`. Engine work waits for the INI-0001 checkpoint |
| Q2 | **Who owns local task execution across the group**: Codebase's engine, Fonderie's Assay, or a shared crate? (13 I1, DEC-0043) | INI-0003 | Codebase owns local running; Assay owns sandboxed evidence; one shared format/key spec document, written in Fonderie's repo as the format owner |
| Q3 | **Is the Forgeron customer repo the first external fleet?** Should `forgeron init` and the platform's PRs use Codebase layers? | INI-0002 design, INI-0007 | yes: design the bot and layer format against the Forgeron customer repo; Forgeron decides in its own log |
| Q4 | **Licence of the service and open-core line** (DEC-0030) | INI-0007 | CLI, layers, cache server, Action Apache-2.0; service AGPL-3.0 |
| Q5 | **Name**: rename now (DEC-0005)? Budget for a trademark clearance? | public release | **Answered 2026-11-23**: the name is Codebase (DEC-0001). Still to do before the first public release: availability, trademark and search checks |
| Q6 | **Product or internal tool**: is there a commitment to support external users (issues, docs, releases), and by whom? | INI-0005 | internal until a second maintainer exists |
| Q7 | **Exact-pinning rule**: accept per-ecosystem pinning (DEC-0032) and amend Codebase's AGENTS.md? | layers content | per-ecosystem |
| Q8 | **INI-0001 exit criterion 2**: accept "reproduced *or certified through a delegate rule*" for Forgeron's import rules? | INI-0001 missions | **Answered 2026-11-23**: yes, INI-0001 is amended |
| Q9 | **Windows**: Tier 1 for check/new/update from day one? (DEC-0035) | CI matrix, MIS-0006 | yes |
| Q10 | **Telemetry opt-in** acceptable even though it yields little data? | INI-0005 | yes |
| Q11 | **Forges**: GitHub only until a customer asks? | INI-0007 | yes |
| Q12 | **Python and Go layers**: wait for an external request? | INI-0005 scope | yes |
| Q13 | **Fleet dashboard for the group as a Forgeron tool?** | INI-0002 | yes, as a Forgeron pilot tool reading the policy repo's fleet branch |
| Q14 | **Where does the org policy repo live** (`bloomery-sh/policy`?) and who reviews changes to locked rules? | INI-0002 | `bloomery-sh/policy`, locked-rule changes need the owner's approval |
| Q15 | **CLAUDE.md as a file** across the group (DEC-0031)? | base layer | yes, with an autofix converting symlinks |
| Q16 | **Hosted cache**: offered at all, or only self-host documentation? | INI-0006 scope | self-host only until INI-0007 |
| Q17 | **Jig integration depth** | MIS-0007 | **Answered 2026-11-23**: none. No `jig` layer; Jig (to be renamed "mini factory") is not a dependency |
| Q18 | **Technology checks**: which spikes run now? | tech decisions | **Answered 2026-11-23**: each spike runs at the start of the mission that needs it (TC-01 in MIS-0005, TC-03 and TC-07 in MIS-0006, TC-05 in MIS-0002); the rest when their tier starts |
| Q19 | **Security contact and advisory process** for a tool that downloads toolchains: who receives reports? | public release | a role address on the final domain, GitHub private advisories enabled |
| Q20 | **Money**: is a revenue target expected from Codebase at all, or is it a Forgeron enabler? | INI-0007 | Forgeron enabler first; revenue only if the 6-month post-beta checkpoint passes (12 §6) |
