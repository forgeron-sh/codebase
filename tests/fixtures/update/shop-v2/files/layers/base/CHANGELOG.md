# Changelog of the layer base

## 1.1.0

- The check job of the CI has a time limit: the new question `ci_timeout` (default 15 minutes), and the workflow runs on `ubuntu-24.04`.
- New file `.github/dependabot.yml`, kept up to date by the owner of the repository.
- The root `package.json` gets the script `check`, which runs `codebase check --strict`.
- `.gitignore` ignores `.idea/`.

## 1.0.0

First release.
