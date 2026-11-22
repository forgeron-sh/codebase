# 15. Open questions for the owners

Ordered by how much they block. Each has my default if unanswered. In Jig terms these are questions for a human; once answered they become decisions (DEC-…) or are promoted from questions as Jig's model describes [I3].

| # | Question | Blocks | Default if unanswered |
| --- | --- | --- | --- |
| Q1 | **Portfolio sequencing**: in which order do Forgeron's milestones, Fonderie, Jig's CLI, Bench and Hallmark get developer time over the next 6 months? | everything | Hallmark INI-0001 only, part-time, with hand-kept `.jig/`; no engine work until Jig's CLI exists |
| Q2 | **Who owns local task execution across the group**: Hallmark's engine, Fonderie's Assay, or a shared crate? (13 I1, DEC-0043) | INI-0003 | Hallmark owns local running; Assay owns sandboxed evidence; one shared format/key spec document, written in Fonderie's repo as the format owner |
| Q3 | **Is the Forgeron customer repo the first external fleet?** Should `forgeron init` and the platform's PRs use Hallmark layers? | INI-0002 design, INI-0007 | yes: design the bot and layer format against the Forgeron customer repo; Forgeron decides in its own log |
| Q4 | **Licence of the service and open-core line** (DEC-0030) | INI-0007 | CLI, layers, cache server, Action Apache-2.0; service AGPL-3.0 |
| Q5 | **Name**: rename now (DEC-0005)? Budget for a trademark clearance? | public release | keep codename; pick from a shortlist after EUIPO/USPTO/INPI search before INI-0005 |
| Q6 | **Product or internal tool**: is there a commitment to support external users (issues, docs, releases), and by whom? | INI-0005 | internal until a second maintainer exists |
| Q7 | **Exact-pinning rule**: accept per-ecosystem pinning (DEC-0032) and amend Hallmark's AGENTS.md? | layers content | per-ecosystem |
| Q8 | **INI-0001 exit criterion 2**: accept "reproduced *or certified through a delegate rule*" for Forgeron's import rules? | INI-0001 missions | yes |
| Q9 | **Windows**: Tier 1 for check/new/update from day one? (DEC-0035) | CI matrix, MIS-0006 | yes |
| Q10 | **Telemetry opt-in** acceptable even though it yields little data? | INI-0005 | yes |
| Q11 | **Forges**: GitHub only until a customer asks? | INI-0007 | yes |
| Q12 | **Python and Go layers**: wait for an external request? | INI-0005 scope | yes |
| Q13 | **Fleet dashboard for the group as a Forgeron tool?** | INI-0002 | yes, as a Forgeron pilot tool reading the policy repo's fleet branch |
| Q14 | **Where does the org policy repo live** (`bloomery-sh/policy`?) and who reviews changes to locked rules? | INI-0002 | `bloomery-sh/policy`, locked-rule changes are T2 in Jig terms (human approval) |
| Q15 | **CLAUDE.md as a file** across the group (DEC-0031)? | base layer | yes, with an autofix converting symlinks |
| Q16 | **Hosted cache**: offered at all, or only self-host documentation? | INI-0006 scope | self-host only until INI-0007 |
| Q17 | **Jig integration depth**: should Hallmark install a Jig-ready repo (`jig` layer) before Jig's CLI exists? | MIS-0007 | yes, the layer writes the same files Jig and Bench keep by hand today |
| Q18 | **Bench**: do the 22 needs in [11](11-architecture-and-codebase.md) §12 get filed in Bench now (by hand), or only the blocking ones (BN-01, BN-03, BN-04, BN-05)? | tech decisions | only the four blocking ones; the rest when their tier starts |
| Q19 | **Security contact and advisory process** for a tool that downloads toolchains: who receives reports? | public release | a role address on the final domain, GitHub private advisories enabled |
| Q20 | **Money**: is a revenue target expected from Hallmark at all, or is it a Forgeron enabler? | INI-0007 | Forgeron enabler first; revenue only if the 6-month post-beta checkpoint passes (12 §6) |
