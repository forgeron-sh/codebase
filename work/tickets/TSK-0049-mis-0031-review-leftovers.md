+++
id = "TSK-0049"
title = "MIS-0031 review leftovers: Bun's old v0.1.1 tag, index memory, versions above u64"
status = "triage"
priority = ""
source = "NB-0049 (archive/notebook/NB-0049-mis-0031-review-leftovers.md)"
closed_by = ""
+++

From the review of MIS-0031 (`work/runs/MIS-0031/review.md`).

- Against the real `https://github.com/oven-sh/bun.git`, a `git-tags` source without a template answers `latest` = `0.1.1`, from an old `v0.1.1` tag, with no error: Bun's releases are tagged `bun-v<version>` and only the template (NB-0048) tells them apart. The Bun mission adds the template key to the manifest schema first, and tests a repository that mixes `v*` and `bun-v*` tags.
- The `json-index` parse (`crates/codebase-store/src/latest.rs`) loads the whole document: an 8 MiB index peaked at about 730 MB of memory. Parsing only the `path` field of each entry would keep memory near the document size.
- A version number above `u64::MAX` (`99999999999999999999.0.0`) is dropped silently instead of ranked highest; compare by length then bytes, or state the bound in `docs/tools.md`.
- Build metadata outside semver's characters (`2.0.0+a+b`) is accepted.
- The doc comment of `codebase_vcs::list_tag_names` says "sorted, each once"; the code keeps git's order and does not remove duplicates.
- An index that starts with a byte-order mark is CBK-0501: say so in the docs or accept it.
