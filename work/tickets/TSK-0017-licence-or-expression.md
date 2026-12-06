+++
id = "TSK-0017"
title = "Licence rule: `A OR B` with one copyleft side is accepted"
status = "triage"
priority = ""
source = "NB-0017 (archive/notebook/NB-0017-licence-or-expression.md)"
closed_by = ""
+++

From the review of MIS-0018. `Apache-2.0 OR GPL-3.0-only` is accepted (one acceptable side is enough), `LicenseRef-GPL-3.0` and any alphanumeric token such as `Foo-Bar` are accepted because identifiers are not checked against the SPDX list. Decide whether "no GPL tool" means every side, and check identifiers against the list.
