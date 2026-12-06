+++
id = "TSK-0010"
title = "A changed line with a secret is copied into the guide, the state and conflicts/"
status = "triage"
priority = ""
source = "NB-0010 (archive/notebook/NB-0010-guide-carries-secrets-from-changed-lines.md)"
closed_by = ""
+++

From the review of MIS-0016. Every changed line is copied into `GUIDE.md`, `state.json` and `conflicts/*`, all under the git-ignored `.codebase/update/`, and the guide is meant to be handed to an agent. The content was already in the working tree, but the guide says nothing about it.
