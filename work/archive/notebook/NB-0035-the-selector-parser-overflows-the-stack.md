+++
id = "NB-0035"
title = "The selector parser overflows the stack on deeply nested negations"
status = "fixed"
+++

From the review of MIS-0025. `Parser::not` in `crates/codebase-rules/src/selector.rs` is recursive and overflows the stack on 50 000 `!` (the process aborts, exit 134; 10 000 is fine). A selector in `[tasks.t] for`, in `[[rule]] for` or in a layer reaches it: `codebase check` aborts on a `[[rule]]` with 50 000 `!`, and `codebase plan` on a `for` of the same kind. A depth limit with a diagnostic (and the same for nested parentheses) closes it; it is a change to `codebase-rules`.

Fixed by MIS-0028 (2026-11-29): the parser counts open levels of `!` and `(` against a limit of 64 and gives a SelectorError.
