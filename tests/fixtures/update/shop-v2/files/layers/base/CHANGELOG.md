# Changelog of the layer base

## 1.2.0

- The check job of the CI has a time limit: the new question `ci_timeout` (default 15 minutes), and the workflow runs on `ubuntu-24.04`.
- New file `.github/dependabot.yml`, kept up to date by the owner of the repository.
- The root `package.json` gets the script `check`, which runs `codebase check --strict`.
- `.gitignore` ignores `.idea/`.

## 1.1.0

- `README.md` is a front door: a centred logo and name, the description in one sentence, a row of badges (the CI workflow on GitHub, the Rust version with the `rust` layer, the licence; static images, nothing reads the repository), three links, a layout table, a status line and the licence.
- `docs/assets/logo.svg`, a simple mark with the initials of the project for the owner to replace, is seeded.
- New questions: `description` (asked, one sentence shown in the README), `github_org` (asked, default `your-org`, used by the badges, the links and the proprietary licence) and `logo` (not asked, default `docs/assets/logo.svg`, empty for no logo).
- `licence` gains `Proprietary`: a short "All rights reserved" `LICENSE` that names `github_org` and the year.
- `SECURITY.md`: the answer `github` to `security_contact` sends reports to the private vulnerability reporting of `github.com/<github_org>/<project_name>`. `CONTRIBUTING.md` is shorter.
- `owner` is no longer asked: its default is `@<github_org>/maintainers`. A repository made from 1.0.0 keeps the answer it recorded in `.codebase/answers.toml`, and `.github/CODEOWNERS` keeps naming it; the update does not ask it again and refuses a second answer in `--answers` (CBK-0402).
- `AGENTS.md` says to read `.codebase/update/GUIDE.md` first while an update of the layers is in progress (a change made after the first release of 1.0.0, released here).
- `codebase update` from 1.0.0 asks the new questions (`--defaults` takes their defaults, `--answers` gives them) and creates the logo. `README.md`, `LICENSE`, `SECURITY.md` and `CONTRIBUTING.md` are seeded: they stay as you have them, and the update lists the ones whose render changed upstream as `kept`. To see the new README with your answers, run `codebase new` in a scratch directory and copy what you want. No migration.

## 1.0.0

First release.
