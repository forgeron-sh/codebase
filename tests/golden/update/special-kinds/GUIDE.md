<!-- codebase-update-guide/1 -->
# Update guide

An update of the layers of this repository stopped on conflicts. Read this guide to the end, resolve the conflicts with your own tools, then finish with `codebase update --continue`.

## Goal

Update the layers: `base 2.0.0 → 2.1.0`.

Keep the intent of the local changes and take the upstream changes that are needed. End with `codebase check` green: `codebase update --continue` runs it.

## Files to edit

These are the only files you may change, one path per line:

```text
CONTRIBUTING.md
NOTES.md
OLD.md
SUPPORT.md
logo.png
```

## Conflicts

5 conflicts, in the order of the paths. A file that no longer holds a conflict marker is already resolved.

### `CONTRIBUTING.md`

- Ownership: `managed` (Codebase owns the whole file, your edits are merged with the new version).
- Conflict: no base: the base could not be reproduced, `CBK-0412`.
- Layers: `base`.

#### Why upstream changed

Changelog of the layer `base`, 2.0.0 → 2.1.0:

```markdown
## 2.1.0

- The contributing guide is shorter.
- `OLD.md` is removed.
```

#### What your side changed

No diff: the base could not be reproduced (`CBK-0412`), so there is nothing to compare your file with. Compare `yours` with `upstream`.

#### Versions

- base (the old render): absent, the base could not be reproduced (`CBK-0412`)
- yours (your file before the update): `.codebase/update/conflicts/CONTRIBUTING.md/yours`
- upstream (the new render): `.codebase/update/conflicts/CONTRIBUTING.md/upstream`

#### To resolve

Compare `yours` with `upstream` by hand. Keep your customisations and take the upstream changes that are needed; the file is left as it was.

### `NOTES.md`

- Ownership: `managed` (Codebase owns the whole file, your edits are merged with the new version).
- Conflict: both sides created the file, with different content.
- Layers: `base`.
- Where: lines 1-7 of `NOTES.md`, between `<<<<<<< yours` (your text) and `>>>>>>> upstream <layer>@<version>` (the upstream text), with `=======` between the two.

#### Why upstream changed

Changelog of the layer `base`, 2.0.0 → 2.1.0:

```markdown
## 2.1.0

- The contributing guide is shorter.
- `OLD.md` is removed.
```

#### What your side changed

No diff: the file did not exist in the old render.

#### Versions

- base (the old render): absent, the file did not exist in the old render
- yours (your file before the update): `.codebase/update/conflicts/NOTES.md/yours`
- upstream (the new render): `.codebase/update/conflicts/NOTES.md/upstream`

#### To resolve

In each marked block keep what you want from both sides, then delete the marker lines of the block.

### `OLD.md`

- Ownership: `managed` (Codebase owns the whole file, your edits are merged with the new version).
- Conflict: edited here, removed upstream.
- Layers: `base`.

#### Why upstream changed

Changelog of the layer `base`, 2.0.0 → 2.1.0:

```markdown
## 2.1.0

- The contributing guide is shorter.
- `OLD.md` is removed.
```

#### What your side changed

From the old render to your file:

```diff
--- base/OLD.md
+++ yours/OLD.md
@@ -1 +1 @@
-Old text.
+Old text, with our notes.
```

#### Versions

- base (the old render): `.codebase/update/conflicts/OLD.md/base`
- yours (your file before the update): `.codebase/update/conflicts/OLD.md/yours`
- upstream (the new render): absent, upstream removed the file

#### To resolve

Upstream removed this file and you edited it. Keep your file, or delete it.

### `SUPPORT.md`

- Ownership: `managed` (Codebase owns the whole file, your edits are merged with the new version).
- Conflict: removed here, changed upstream.
- Layers: `base`.

#### Why upstream changed

Changelog of the layer `base`, 2.0.0 → 2.1.0:

```markdown
## 2.1.0

- The contributing guide is shorter.
- `OLD.md` is removed.
```

#### What your side changed

You removed this file before the update.

#### Versions

- base (the old render): `.codebase/update/conflicts/SUPPORT.md/base`
- yours (your file before the update): absent, you removed the file
- upstream (the new render): `.codebase/update/conflicts/SUPPORT.md/upstream`

#### To resolve

You removed this file and upstream changed it. Keep it removed, or take the upstream version.

### `logo.png`

- Ownership: `managed` (Codebase owns the whole file, your edits are merged with the new version).
- Conflict: binary file changed on both sides.
- Layers: `base`.
- Sidecars to delete: `logo.png.upstream`.

#### Why upstream changed

Changelog of the layer `base`, 2.0.0 → 2.1.0:

```markdown
## 2.1.0

- The contributing guide is shorter.
- `OLD.md` is removed.
```

#### What your side changed

Binary file: no text diff.

#### Versions

- base (the old render): `.codebase/update/conflicts/logo.png/base`
- yours (your file before the update): `.codebase/update/conflicts/logo.png/yours`
- upstream (the new render): `.codebase/update/conflicts/logo.png/upstream`

#### To resolve

A binary file cannot be merged. The file is as it was before the update. Keep it, or take the upstream one by copying `.codebase/update/conflicts/logo.png/upstream` over it.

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
