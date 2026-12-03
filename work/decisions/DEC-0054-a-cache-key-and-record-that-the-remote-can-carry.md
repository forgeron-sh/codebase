+++
id = "DEC-0054"
title = "The local cache key and record are built so that the remote cache carries them unchanged"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["INI-0004", "INI-0006", "DEC-0022", "DEC-0026"]
+++

## Context

`design/08` builds a REAPI `Command` and `Action` with an input-root Merkle tree, while `design/06` §4 keys the local action cache by a canonical SHA-256 key and §4 leaves the record format open ("protobuf or canonical CBOR"). Two keys would be two correctness surfaces, and INI-0004's eight-week soak would cover only the local one (D1, D2 of the preparation study).

## Choice

Accepted by the owner's delegation on 2026-12-03 ("tranche D1, D2"). It binds the contracts of INI-0004; it is revisited if the first INI-0004 mission's encoding check (spike S7 of the study) fails.

1. **One key.** The REAPI action digest is a pure function of the Codebase key: the Action's input root carries one blob `.codebase/key` holding the `design/06` §4 key. A remote hit means the same Codebase key, so the local soak is evidence for the remote.
2. **One record.** The local action record is a REAPI `ActionResult` protobuf, with `ExecutedActionMetadata` carrying durations (reused by sharding). `prost` enters at INI-0004; tonic and tokio do not.
3. `key_schema = 1` fixes both encodings; changing either is a new schema version, never an edit.

## Consequences

- INI-0004's first cache mission writes goldens for the key encoding and a round-trip test record to `ActionResult`.
- DEC-0022 and DEC-0024 remain `proposed` until INI-0004's first mission accepts them as `work/README.md` allows.
