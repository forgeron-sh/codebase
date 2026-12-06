+++
id = "TSK-0043"
title = "The resource broker: what the contract and the design still say differently"
status = "triage"
priority = ""
source = "NB-0043 (archive/notebook/NB-0043-the-resource-broker-what-the-contract-an.md)"
closed_by = ""
+++

From MIS-0027. Class names: the contract says letters, the code and docs accept lowercase letters, digits, `-` and `_` only, not Windows reserved names. The configuration is read from `$CODEBASE_HOME/config.toml` while `design/06` section 10 says `~/.config/codebase/config.toml`: the owner may move it. Declared memory (`resources.memory`) and the machine-level `memory` and `cpus` of `design/06` section 10 are not enforced (the second step of DEC-0023). The J3 check line of the contract runs only the nine `broker_run` tests because `-p codebase-run --test ...` filters `codebase-run` out; the fake-executor tests of `codebase-run/tests/waiting.rs` run in the workspace run. A waiter may be passed by a newer one (no fairness). A killed holder frees its slot but its children may still run (the slot then protects less than it promises). The waiting message names the first slot whose holder file is readable and the elapsed time is how long the holder has held it. `tests/support/live.rs` carries `#![allow(dead_code)]` like the other support modules, against the never-allow rule of `AGENTS.md`.
