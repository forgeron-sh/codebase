<!-- codebase-update-guide/1 -->
# Update guide

An update of the layers of this repository stopped on conflicts. Read this guide to the end, resolve the conflicts with your own tools, then finish with `codebase update --continue`.

## Goal

Update the layers: `base 1.0.0 → 1.1.0`.

Keep the intent of the local changes and take the upstream changes that are needed. End with `codebase check` green: `codebase update --continue` runs it.

## Files to edit

These are the only files you may change, one path per line:

```text
POLICY.md
```

## Conflicts

1 conflict, in the order of the paths. A file that no longer holds a conflict marker is already resolved.

### `POLICY.md`

- Ownership: `managed` (Codebase owns the whole file, your edits are merged with the new version).
- Conflict: both sides changed the same lines.
- Layers: not recorded.
- Where: lines 5-9 of `POLICY.md`, between `<<<<<<< yours` (your text) and `>>>>>>> upstream <layer>@<version>` (the upstream text), with `=======` between the two.

#### Why upstream changed

The layers that produce this file are not recorded, so there is no changelog to show.

#### What your side changed

The versions of this file are not recorded in this state.

#### Versions

Not recorded in this state: no copy of this file is under `.codebase/update/conflicts/`.

#### To resolve

In each marked block keep what you want from both sides, then delete the marker lines of the block.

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
