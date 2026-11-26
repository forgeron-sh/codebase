<!-- codebase-update-guide/1 -->
# Update guide

An update of the layers of this repository stopped on conflicts. Read this guide to the end, resolve the conflicts with your own tools, then finish with `codebase update --continue`.

## Goal

Update the layers: `base 1.0.0 → 1.2.0`, `kit 1.0.0 → 1.1.0`, `ts 1.0.0 (unchanged)`.

Keep the intent of the local changes and take the upstream changes that are needed. End with `codebase check` green: `codebase update --continue` runs it.

## Files to edit

These are the only files you may change, one path per line:

```text
AGENTS.md
tools.toml
```

## Conflicts

2 conflicts, in the order of the paths. A file that no longer holds a conflict marker is already resolved.

### `AGENTS.md`

- Ownership: `regions` (Codebase owns the marked regions of the file, the text outside them is yours).
- Conflict: both sides changed the same lines.
- Layers: `base`, `kit`.
- Regions: `agents/kit`.
- Where: lines 6-10 of `AGENTS.md`, between `<<<<<<< yours` (your text) and `>>>>>>> upstream <layer>@<version>` (the upstream text), with `=======` between the two.

#### Why upstream changed

Changelog of the layer `base`, 1.0.0 → 1.2.0:

```markdown
## [1.2.0] - 2026-03-01

- The licence file is generated again.

## [1.1.0]

- `POLICY.md` asks for a second review.
```

The layer `kit` has no changelog.

#### What your side changed

From the old render to your file:

```diff
--- base/AGENTS.md
+++ yours/AGENTS.md
@@ -3,5 +3,5 @@
 <!-- codebase:begin agents/kit -->
 ## Kit
 
-- Run `kit fmt` before every commit.
+- Run `kit fmt --check` before every commit.
 <!-- codebase:end -->
```

#### Versions

- base (the old render): `.codebase/update/conflicts/AGENTS.md/base`
- yours (your file before the update): `.codebase/update/conflicts/AGENTS.md/yours`
- upstream (the new render): `.codebase/update/conflicts/AGENTS.md/upstream`

#### To resolve

In each marked block keep what you want from both sides, then delete the marker lines of the block.

### `tools.toml`

- Ownership: `patch` (Codebase owns some keys of the file, the rest of the file is yours).
- Conflict: both sides changed the same key.
- Layers: `kit`.
- Keys changed on both sides:
  - `tools.fmt.indent`: yours `3`, upstream `4`

#### Why upstream changed

The layer `kit` has no changelog.

#### What your side changed

From the old render to your file:

```diff
--- base/tools.toml
+++ yours/tools.toml
@@ -1,5 +1,5 @@
 [tools.fmt]
-indent = 2
+indent = 3
 
 [tools.lint]
 level = "warn"
```

#### Versions

- base (the old render): `.codebase/update/conflicts/tools.toml/base`
- yours (your file before the update): `.codebase/update/conflicts/tools.toml/yours`
- upstream (the new render): `.codebase/update/conflicts/tools.toml/upstream`

#### To resolve

The file holds no marker: it keeps your value for each key. Set each key to the value you want (yours, upstream's or a mix).

## Rules of resolution

- Edit only the files listed under "Files to edit".
- Never touch a `seeded` file that is not listed: it is yours, the update does not change it.
- Keep the local customisation, unless the upstream change is a required fix (the changelog says so, or `codebase check` fails without it).
- Do not edit `codebase.lock`, `.codebase/answers.toml`, the `extends` of `codebase.toml` or anything under `.codebase/update/`: `codebase update --continue` writes the first three.
- Remove every conflict marker (`<<<<<<< yours`, the `=======` between the sides, `>>>>>>> upstream ...`) and delete every `.rej` and `.upstream` file next to a conflicted file.

## How to finish

1. Edit the files listed under "Files to edit" with your own tools.
2. Run `codebase update --continue`. It checks that no marker and no sidecar is left and that nothing outside those files changed, moves the repository to the new versions, then runs `codebase check`.
3. If it prints findings, the update is not finished: fix them in the files it then allows, run `codebase update --handoff` again to get a guide that lists them, then run `codebase update --continue` again.
4. `codebase update --status --json` says what is left to resolve and which files are allowed.
5. `codebase update --abort` undoes everything and puts the repository back as it was.
