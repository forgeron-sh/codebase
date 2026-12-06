+++
id = "TSK-0048"
title = "Version sources: what MIS-0031 left open (a git-tags template, no git timeout, the registry README)"
status = "triage"
priority = ""
source = "NB-0048 (archive/notebook/NB-0048-version-sources-what-mis-0031-left-open.md)"
closed_by = ""
+++

From MIS-0031 (the coder, `crates/codebase/src/tool_common.rs`, `crates/codebase-store/src/latest.rs`, 895a511).

- The manifest format has no tag template for `git-tags`: `Versions::GitTags` has `url` only, the parser closes the table to `source` and `url`, and `schema/codebase-tool-manifest-1.json` (generated, kept in step by `crates/codebase-tools/tests/schema.rs`) says the same. V3 of MIS-0031 names one (`tag = "bun-v{version}"`), but adding it changes the committed schema, outside the mission's paths. `codebase_store::newest_release` and `latest_in_tags` take a template and are tested with `bun-v{version}`; `tool_common::latest` passes `None`, so a tag is taken whole and `bun-v1.2.0` is not a version. The Bun manifest needs the key: an optional `tag` in `[versions]` of `git-tags` (model, parser with the checks of the `github-releases` tag, schema regenerated), passed through. A test: `tool add acme-git@latest` against a bare repository with `bun-v*` tags and a manifest with `tag = "bun-v{version}"` pins the newest `bun-v` version.
- `git ls-remote` runs without a timeout of Codebase's own: the helper of DEC-0046 (`codebase-vcs`, `run_bytes`) applies none, and V3 asked for "the timeout that helper already applies". A server that accepts the connection and never answers holds `tool add` and `tool outdated` until `git` gives up (git's HTTP has no default overall deadline). `-c http.lowSpeedLimit=1 -c http.lowSpeedTime=<s>` on the `ls-remote` call, or a deadline in the helper for every caller, would bound it; it changes the helper's behaviour, so it is a decision of its own.
- `registry/tools/README.md` (outside the paths of MIS-0031) still says that `latest` cannot be resolved from `index.json` ("not supported: `tool add` needs an exact version for a `json-index` source"). Since MIS-0031 `tool add node@latest` resolves the newest release of `https://nodejs.org/dist/index.json` (not the newest LTS). The README should say so the next time `registry/` is touched.
- The count of index entries without a string version is said by `tool add` only; `tool outdated` keeps the name of the answer, not the count, in its cache (the cache format was not to change).
- The tests serve a `git-tags` repository from a local bare repository through `CODEBASE_TEST_GIT_ROOT`, read by debug builds only and only together with `CODEBASE_TEST_LOOPBACK` (`https://<host>/<path>` becomes `file://<root>/<host>/<path>`). On Windows that URL is `file:///C:/...`; CI is what checks git accepts it there.
