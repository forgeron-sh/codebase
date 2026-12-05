+++
id = "DEC-0069"
title = "Secret scanning runs behind a swappable `secrets` tool slot; DEC-0033 stands for the choice of engine today"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["DEC-0033", "INI-0013", "design/17"]
+++

## Context

DEC-0033 delegates to gitleaks (MIT) and refuses trufflehog (AGPL). On 2026-12-05 gitleaks's README says it is feature complete with security patches only and that its author moved to Betterleaks, a Go scanner that claims to be a drop-in for gitleaks flags and configuration. Its licence and its staged mode were not confirmed. DEC-0033's own revisit trigger is "gitleaks unmaintained".

## Choice

1. The base layer declares `secrets` as a tool slot with its three command lines as data (staged files, pushed range, tree), pinned in `registry/tools` and `codebase.lock`. The engine today is gitleaks, as DEC-0033 says. This does not supersede DEC-0033.
2. The spike of the secrets mission checks Betterleaks (licence, staged mode, config compatibility, speed) and the owner accepts or rejects it as the default then.
3. Waivers and the baseline are the contract's (DEC-0017), inline allow comments are off unless the contract turns them on, findings are redacted, and the scanner is not built.

## Consequences

Changing the engine is a layer release and a lock change. Revisit when the spike result is in.

Accepted 2026-12-05 with the recommended option of its open questions (`design/17`, `design/18`, `design/19`), by the owner's explicit delegation in the project chat (2026-12-05, 16:10 to 16:15 UTC). The owner may reopen it.

Amended 2026-12-05 by DEC-0071: the tool slot of point 1 is the capability `secrets` with a gitleaks engine; the slot mechanism is the engine adapter of DEC-0071.
