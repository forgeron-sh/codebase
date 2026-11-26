<!-- codebase-update-guide/1 -->
# Update guide

An update of the layers of this repository stopped on conflicts. Read this guide to the end, resolve the conflicts with your own tools, then finish with `codebase update --continue`.

## Goal

Update the layers: `base 1.0.0 → 1.1.0`.

Keep the intent of the local changes and take the upstream changes that are needed. End with `codebase check` green: `codebase update --continue` runs it.

## Files to edit

These are the only files you may change, one path per line:

```text
LIST.md
```

## Conflicts

1 conflict, in the order of the paths. A file that no longer holds a conflict marker is already resolved.

### `LIST.md`

- Ownership: `managed` (Codebase owns the whole file, your edits are merged with the new version).
- Conflict: both sides changed the same lines.
- Layers: `base`.
- Where: lines 1-3, 148-152 of `LIST.md`, between `<<<<<<< yours` (your text) and `>>>>>>> upstream <layer>@<version>` (the upstream text), with `=======` between the two.

#### Why upstream changed

Changelog of the layer `base`, 1.0.0 → 1.1.0:

```markdown
## 1.1.0

- The last line of `LIST.md` changes.
```

#### What your side changed

From the old render to your file:

```diff
--- base/LIST.md
+++ yours/LIST.md
@@ -1,150 +1,150 @@
-line 1
-line 2
-line 3
-line 4
-line 5
-line 6
-line 7
-line 8
-line 9
-line 10
-line 11
-line 12
-line 13
-line 14
-line 15
-line 16
-line 17
-line 18
-line 19
-line 20
-line 21
-line 22
-line 23
-line 24
-line 25
-line 26
-line 27
-line 28
-line 29
-line 30
-line 31
-line 32
-line 33
-line 34
-line 35
-line 36
-line 37
-line 38
-line 39
-line 40
-line 41
-line 42
-line 43
-line 44
-line 45
-line 46
-line 47
-line 48
-line 49
-line 50
-line 51
-line 52
-line 53
-line 54
-line 55
-line 56
-line 57
-line 58
-line 59
-line 60
-line 61
-line 62
-line 63
-line 64
-line 65
-line 66
-line 67
-line 68
-line 69
-line 70
-line 71
-line 72
-line 73
-line 74
-line 75
-line 76
-line 77
-line 78
-line 79
-line 80
-line 81
-line 82
-line 83
-line 84
-line 85
-line 86
-line 87
-line 88
-line 89
-line 90
-line 91
-line 92
-line 93
-line 94
-line 95
-line 96
-line 97
-line 98
-line 99
-line 100
-line 101
-line 102
-line 103
-line 104
-line 105
-line 106
-line 107
-line 108
-line 109
-line 110
-line 111
-line 112
-line 113
-line 114
-line 115
-line 116
-line 117
-line 118
-line 119
-line 120
-line 121
-line 122
-line 123
-line 124
-line 125
-line 126
-line 127
-line 128
-line 129
-line 130
-line 131
-line 132
-line 133
-line 134
-line 135
-line 136
-line 137
-line 138
-line 139
-line 140
-line 141
-line 142
-line 143
-line 144
-line 145
-line 146
-line 147
-line 148
-line 149
-line 150
+mine 1
+mine 2
+mine 3
+mine 4
+mine 5
+mine 6
+mine 7
+mine 8
+mine 9
+mine 10
+mine 11
+mine 12
+mine 13
+mine 14
+mine 15
+mine 16
+mine 17
+mine 18
+mine 19
+mine 20
+mine 21
+mine 22
+mine 23
+mine 24
+mine 25
+mine 26
+mine 27
+mine 28
+mine 29
+mine 30
+mine 31
+mine 32
+mine 33
+mine 34
+mine 35
+mine 36
+mine 37
+mine 38
+mine 39
+mine 40
+mine 41
+mine 42
+mine 43
+mine 44
+mine 45
+mine 46
+mine 47
```

(103 more lines: the whole files are in the versions below.)

#### Versions

- base (the old render): `.codebase/update/conflicts/LIST.md/base`
- yours (your file before the update): `.codebase/update/conflicts/LIST.md/yours`
- upstream (the new render): `.codebase/update/conflicts/LIST.md/upstream`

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
