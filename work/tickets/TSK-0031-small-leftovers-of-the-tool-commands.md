+++
id = "TSK-0031"
title = "Small leftovers of the tool commands"
status = "triage"
priority = ""
source = "NB-0031 (archive/notebook/NB-0031-small-leftovers-of-the-tool-commands.md)"
closed_by = ""
+++

From the review of MIS-0022. A CRLF `codebase.toml` becomes LF throughout after `tool add` (behaviour of `set_toml_key`, comments kept). `frozen_ci::the_contract_and_the_lock_are_unchanged_after_setup_outdated_and_failed_adds` asserts no exit code and passes before the commands exist. The CBK-0453 hint says `codebase tool add acme` without the `@<version>` the command needs (text asserted by MIS-0019 tests in `codebase-tools`). `is_exact_version` of MIS-0019 accepts `1.2.0.` and `1..2` (the new commands use `is_plain_version`).
