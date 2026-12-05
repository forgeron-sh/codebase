+++
id = "NB-0018"
title = "Provenance keys of sigstore, minisign and pgp-checksums are not defined"
status = "open"
+++

From the review of MIS-0018. Only `github-attestation` has keys (`repo`, `signer_workflow`). The three other kinds accept `kind` alone because `design/05` §3 gives no keys. MIS-0020 or the mission that verifies them must define the keys and extend the schema. Collisions of CBK codes across crates are still NB-0006.
