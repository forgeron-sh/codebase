---
name: nf-review
description: Perform the targeted review of a mission whose contract names review triggers (Nanofactory method). Use when asked to review MIS-nnnn, or when nf-run hands a mission over for review. The reviewer never edits code or tests.
---

# Targeted review

Follow `.nanofactory/review.md` exactly. In short:

1. Read `mission.md`: its `review` triggers and its riskiest invariant. Then read the diff of the mission's branch against its base. Read the report only after forming your own view.
2. Try to break the invariant. Write the attempts as tests or commands in a temporary directory. Never touch files outside the repository and that directory, never system files.
3. Read the rest of the diff once against the triggers.
4. A finding blocks only with a concrete failing scenario: input or state → wrong result, and where.
5. Write `work/missions/MIS-nnnn-slug/review.md` with the format of `.nanofactory/review.md`. Round 2 checks only the fixes of round 1 and what they touch.

Do not edit code, tests or the contract. Do not change the mission's status: the author does. Non-blocking findings go under "Non-blocking"; the author turns them into tickets in `work/tickets/triage/`.
