+++
id = "NB-0010"
title = "A changed line with a secret is copied into the guide, the state and conflicts/"
status = "open"
+++

From the review of MIS-0016. Every changed line is copied into `GUIDE.md`, `state.json` and `conflicts/*`, all under the git-ignored `.codebase/update/`, and the guide is meant to be handed to an agent. The content was already in the working tree, but the guide says nothing about it.
