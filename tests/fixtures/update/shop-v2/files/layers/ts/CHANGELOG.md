# Changelog of the layer ts

## 2.0.0

- `tsconfig.base.json` sets `verbatimModuleSyntax` and `noImplicitOverride`: the migrations `strict-imports` (before) and `strict-overrides` (after) set them in the repositories that already have the file.
- The kind templates `app` and `package` render a `CHANGELOG.md` in every project, `codebase update` creates it in the existing ones.
- `.gitignore` ignores `coverage/`.

## 1.0.0

First release.
