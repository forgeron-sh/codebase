+++
id = "TSK-0130"
title = "MIS-0122 leftovers: held is derived from the target text, the probe thread, transitive needs"
status = "triage"
priority = ""
source = "NB-0130 (archive/notebook/NB-0130-mis-0122-leftovers.md)"
closed_by = ""
+++

- N1. `held` (`crates/codebase/src/run/services.rs`) re-implements how a target selects a task (bare name, `project#name`, `selector#name`). If the plan grows a new target form, this must follow; a cleaner fix is a `selected` flag on the plan's task, which needs a change to `codebase-plan` and its schema.
- N2. A task that needs a task that needs a service is cached: only a direct `needs` makes a task `uncacheable`, as the contract says. Its key does not see the service either.
- N3. CBK-0687 counts direct services only. A held service that is unrelated to the task still takes slots; the scheduler's guard (`every slot is held by the services it needs`) covers what is left.
- N4. The `Prober` thread is detached and stops within a probe attempt (2 s at most) after its handle is dropped.
- N5. A service with no `ready_when` prints `ready (started)`; no task may need it (CBK-0682), so the line only says it is up.
