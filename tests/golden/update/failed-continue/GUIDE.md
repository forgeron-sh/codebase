<!-- codebase-update-guide/1 -->
# Update guide

An update of the layers of this repository stopped on conflicts. Read this guide to the end, resolve the conflicts with your own tools, then finish with `codebase update --continue`.

## Goal

Update the layers: `base 1.0.0 → 1.1.0`.

Keep the intent of the local changes and take the upstream changes that are needed. End with `codebase check` green: `codebase update --continue` runs it.

`codebase update --continue` already ran and stopped on findings: see "Findings to fix".

## Files to edit

These are the only files you may change, one path per line:

```text
POLICY.md
README.md
docs/ARCHITECTURE.md
```

## Conflicts

1 conflict, in the order of the paths. A file that no longer holds a conflict marker is already resolved.

### `POLICY.md`

- Ownership: `managed` (Codebase owns the whole file, your edits are merged with the new version).
- Conflict: both sides changed the same lines.
- Layers: `base`.
- Where: lines 5-9 of `POLICY.md`, between `<<<<<<< yours` (your text) and `>>>>>>> upstream <layer>@<version>` (the upstream text), with `=======` between the two.

#### Why upstream changed

Changelog of the layer `base`, 1.0.0 → 1.1.0:

```markdown
## 1.1.0

- `POLICY.md` asks for a second review.
```

#### What your side changed

From the old render to your file:

```diff
--- base/POLICY.md
+++ yours/POLICY.md
@@ -4,4 +4,4 @@ Strict mode: True
 
 Team: platform
 
-Review every change.
+Review all changes.
```

#### Versions

- base (the old render): `.codebase/update/conflicts/POLICY.md/base`
- yours (your file before the update): `.codebase/update/conflicts/POLICY.md/yours`
- upstream (the new render): `.codebase/update/conflicts/POLICY.md/upstream`

#### To resolve

In each marked block keep what you want from both sides, then delete the marker lines of the block.

## Findings to fix

`codebase update --continue` ran `codebase check` and it found errors. Fix them in the files listed under "Files to edit", then run `codebase update --continue` again.

- `POLICY.md:1` `policy-title` (CBK-0301): POLICY.md has no title that names the project
  Fix: start POLICY.md with `# Policy of <project>`
- `docs/ARCHITECTURE.md` `architecture-lists-projects` (CBK-0302): docs/ARCHITECTURE.md does not mention the project `tools/lint`
  Fix: add a line about `tools/lint` to docs/ARCHITECTURE.md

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
