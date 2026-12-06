+++
id = "TSK-0050"
title = "MIS-0032 leftovers: Bun's linked LGPL libraries, the tag rule of github-releases, a stale help text"
status = "triage"
priority = ""
source = "NB-0050 (archive/notebook/NB-0050-mis-0032-bun-leftovers.md)"
closed_by = ""
+++

From MIS-0032 (the coder, `registry/tools/bun.toml`, `crates/codebase-tools/src/parse.rs`).

- Licence. `LICENSE.md` of `bun-v1.4.5` says "Bun itself is MIT-licensed", and that the binary statically links JavaScriptCore and WebKit (LGPL-2) and tinycc (LGPL v2.1), and zstd ("BSD License or GPLv2"). The manifest says `licence = "MIT"`, Bun's own licence, as `node.toml` names Node's. The rule of `docs/tools.md` ("a GPL, AGPL or LGPL tool is refused") was written for the dependencies of this repository; whether it should reach the libraries a runtime links, and how a manifest would say so (an SPDX `AND` expression would be refused today), is for the owner. DEC-0018 names Bun as owned.
- `tag` of `github-releases` accepts two `{version}` (`v{version}-{version}`), and its version is read back through the template (`version_of` in `crates/codebase-store/src/releases.rs`) by its first `{version}`, so such a tag never matches. MIS-0032 refuses two for `git-tags` only, to change nothing for `github-releases`; the same check there would make the two sources agree (a manifest valid today would then be refused, so it needs its own decision or mission).
- `crates/codebase/src/main.rs` (outside the paths of MIS-0032) still says, in the help of `tool add`, "`latest` for a tool whose versions come from GitHub releases"; since MIS-0031 it is any source.
- Codebase's HTTPS trusts the built-in Web PKI roots only (`ureq` with `rustls`), with no custom CA bundle (`docs/fetch.md`). Behind a proxy that re-signs TLS (the agents' environment re-signs `github.com` and `release-assets.githubusercontent.com`, not `nodejs.org`), `tool add bun@<version>` fails with "invalid peer certificate: UnknownIssuer" (CBK-0460), while `git ls-remote` (which reads git's CA settings) works. `design/05` section 8 plans `SSL_CERT_FILE`; until then, `bun_real` runs its downloads in CI only.
- From the review of MIS-0032 (N-1): with `tag = "bun-v{version}"`, a tag `bun-vv9.9.9` is read as `9.9.9` (and would win over `bun-v1.4.5`), because the leading `v` is removed after the template is applied (`crates/codebase-store/src/latest.rs`, `candidate`), as the MIS-0031 rule of `docs/tools.md` says. `tool add` would pin `9.9.9` and then fail on its download; `tool outdated` would report it. With a template, the template already says where the version starts, so the extra `v` could be removed only for sources without one. A change of the rule, not done in MIS-0032.
