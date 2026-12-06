+++
id = "TSK-0133"
title = "MIS-0099 leftovers: fix text, the date constant, the layer requirements, unknown engine"
status = "triage"
priority = ""
source = "NB-0127 (archive/notebook/NB-0127-mis-0099-leftovers.md)"
closed_by = ""
+++

From `work/runs/MIS-0099/review.md` (candidates, none blocking) and the report.

- **N1.** The fix text of `capability-missing` names two ways out (an `engine`, a waiver), not the third, `engine = "recommended"`: no official capability has a `recommended_engine` yet. MIS-0100 adds it with the first engines.
- **N2.** The `why` of the finding gets " This becomes an error on 2027-03-01." appended without a full stop when the default text has none. Cosmetic: give the default `why` a final full stop in `capability.rs`.
- **N3.** The date 2027-03-01 is a constant of `codebase-rules`, since the rule is built in and not a `[[rule]]` of the base layer (a layer rule's self-test has no model). If the date must change per repository, add `[policy]` or a contract key later.
- **N4.** The `rust` layer's `requires_capabilities` and this repository's are not set (no engine exists; `examples/shop-rust` must stay strict-clean). MIS-0100 adds them with the engines; `this_repository_is_strict_clean_and_requires_nothing_yet` then changes meaning.
- **N5.** NB-0124 N6 stays: an engine named that no layer defines is shown as `engine does not provide it`, so the finding says "does not provide" for an unknown name too.
- **N6.** Two parallel missions (MIS-0091, MIS-0099) bumped the base layer; the second paid for the fixture `shop-v2`, `docs/update.md`, the goldens. A fixture whose version is derived from the tree would stop that churn.
