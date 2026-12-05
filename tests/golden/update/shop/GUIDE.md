<!-- codebase-update-guide/1 -->
# Update guide

An update of the layers of this repository stopped on conflicts. Read this guide to the end, resolve the conflicts with your own tools, then finish with `codebase update --continue`.

## Goal

Update the layers: `base 1.6.0 → 1.7.0`, `ts 1.0.0 → 2.0.0`, `rust 1.3.0 (unchanged)`.

Keep the intent of the local changes and take the upstream changes that are needed. End with `codebase check` green: `codebase update --continue` runs it.

## Files to edit

These are the only files you may change, one path per line:

```text
.github/workflows/check.yml
package.json
tsconfig.base.json
```

## Conflicts

2 conflicts, in the order of the paths. A file that no longer holds a conflict marker is already resolved.

### `.github/workflows/check.yml`

- Ownership: `managed` (Codebase owns the whole file, your edits are merged with the new version).
- Conflict: both sides changed the same lines.
- Layers: `base`.
- Where: lines 10-15 of `.github/workflows/check.yml`, between `<<<<<<< yours` (your text) and `>>>>>>> upstream <layer>@<version>` (the upstream text), with `=======` between the two.

#### Why upstream changed

Changelog of the layer `base`, 1.6.0 → 1.7.0:

```markdown
## 1.7.0

- The check job of the CI has a time limit: the new question `ci_timeout` (default 15 minutes), and the workflow runs on `ubuntu-24.04`.
- New file `.github/dependabot.yml`, kept up to date by the owner of the repository.
- The root `package.json` gets the script `check`, which runs `codebase check --strict`.
- `.gitignore` ignores `.idea/`.
```

#### What your side changed

From the old render to your file:

```diff
--- base/.github/workflows/check.yml
+++ yours/.github/workflows/check.yml
@@ -7,7 +7,7 @@ permissions:
   contents: read
 jobs:
   check:
-    runs-on: ubuntu-latest
+    runs-on: [self-hosted, linux]
     # `checks: write` lets `codebase run check --checks github` post one check run per step
     # (a pull request from a fork has a read-only token: the report stays in the step summary).
     permissions:
```

#### Versions

- base (the old render): `.codebase/update/conflicts/.github/workflows/check.yml/base`
- yours (your file before the update): `.codebase/update/conflicts/.github/workflows/check.yml/yours`
- upstream (the new render): `.codebase/update/conflicts/.github/workflows/check.yml/upstream`

#### To resolve

In each marked block keep what you want from both sides, then delete the marker lines of the block.

### `package.json`

- Ownership: `seeded` (created once and then yours, only the keys that layers patch into it are merged).
- Conflict: both sides changed the same key.
- Layers: `ts`, `base`.
- Keys changed on both sides:
  - `scripts.check`: yours `"codebase check"`, upstream `"codebase check --strict"`

#### Why upstream changed

Changelog of the layer `ts`, 1.0.0 → 2.0.0:

```markdown
## 2.0.0

- `tsconfig.base.json` sets `verbatimModuleSyntax` and `noImplicitOverride`: the migrations `strict-imports` (before) and `strict-overrides` (after) set them in the repositories that already have the file.
- The kind templates `app` and `package` render a `CHANGELOG.md` in every project, `codebase update` creates it in the existing ones.
- `.gitignore` ignores `coverage/`.
```

Changelog of the layer `base`, 1.6.0 → 1.7.0:

```markdown
## 1.7.0

- The check job of the CI has a time limit: the new question `ci_timeout` (default 15 minutes), and the workflow runs on `ubuntu-24.04`.
- New file `.github/dependabot.yml`, kept up to date by the owner of the repository.
- The root `package.json` gets the script `check`, which runs `codebase check --strict`.
- `.gitignore` ignores `.idea/`.
```

#### What your side changed

From the old render to your file:

```diff
--- base/package.json
+++ yours/package.json
@@ -2,5 +2,8 @@
   "name": "shop",
   "private": true,
   "license": "Apache-2.0",
-  "workspaces": ["apps/*", "packages/*"]
+  "workspaces": ["apps/*", "packages/*"],
+  "scripts": {
+    "check": "codebase check"
+  }
 }
```

#### Versions

- base (the old render): `.codebase/update/conflicts/package.json/base`
- yours (your file before the update): `.codebase/update/conflicts/package.json/yours`
- upstream (the new render): `.codebase/update/conflicts/package.json/upstream`

#### To resolve

The file holds no marker: it keeps your value for each key. Set each key to the value you want (yours, upstream's or a mix).

## Migrations that ran

These steps of the layers' migrations already changed files. Leave those files as they are unless a conflict or a finding asks otherwise.

- `tsconfig.base.json set compilerOptions.verbatimModuleSyntax` (migration `ts/2.0.0/strict-imports`)
- `tsconfig.base.json set compilerOptions.noImplicitOverride` (migration `ts/2.0.0/strict-overrides`)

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
