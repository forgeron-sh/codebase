+++
id = "NB-0114"
title = "MIS-0060 leftovers: the revisit of DEC-0049, debug stacks, in-flight requests, the order of string checks"
status = "open"
+++

# NB-0114 MIS-0060 leftovers

Non-blocking findings of the coder of MIS-0060 (`work/runs/MIS-0060/report.md`).

- N1. For DEC-0049's revisit: the per-evaluation deadline does not bound one allocation; the length and depth bounds of MIS-0060 (8192 bytes, 32 levels, `codebase_rules::bounded`) are what does. DEC-0049 was not edited during the mission.
- N2. Within the bounds, an expression can still grow a value by a large factor (nested `map` calls over a string sum, measured about 7000 times its input at the bound, 1.92 ms in release). The bound stops the allocation bomb, not every large value; a size budget on values would close it.
- N3. The `cel` 0.16.0 parser recurses deeply in debug builds: about 12 nested parentheses overflow a 2 MB thread stack, about 48 an 8 MB one. The depth bound runs before the parser, but a debug build on Windows (1 MB main stack) was not measured. A parse on a thread with a known stack would make the bound independent of the host.
- N4. A GitHub request already in flight is stopped only by its own timeout (the remaining time to the 60 s deadline), not between bytes; an interrupt is seen between requests and in the waits before a retry (every 100 ms).
- N5. The write-only `--report-md` test passes on the old code too when the tests run as root (the session did); its "fails before" was not observed.
- N6. In a run with both graph and string workflows, the checks and the Markdown rows of string steps come after those of graph steps, not in the order of the contract.
- N7. The J2 total-deadline test (`crates/codebase-plan/tests/when_total.rs`, `plan_with_deadline`) and the J5 docs test were committed with their code, since they name API that did not exist before.
- N8 (review). The depth rule does not count chained `!` or `-`: safe with today's parser, a parser change could break it.
- N9 (review). A right-nested ternary gets the parser's error before the depth bound's, with a less clear message.
