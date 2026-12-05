# Changelog of the layer base

## 1.6.0

- The generated `.github/workflows/check.yml`, when the repository has the layer `rust`, gets a step `Install the Rust toolchain` that runs `rustup toolchain install`, after the checkout and `codebase check --strict` and before `codebase run check`. With no argument, rustup >= 1.28.0 installs the toolchain that `rust-toolchain.toml` names, with its components and targets; the version stays in that file, nothing is written in the workflow, no third-party action is used.
- It prevents a race: `codebase run check` runs `fmt`, `clippy` and `test` of each crate in parallel, and on a fresh runner each `cargo` goes through the rustup proxy, which installs the same toolchain in each task at the same moment; the installs race on `~/.rustup/downloads` and the tasks fail in the first second (`could not rename 'downloaded' file ... No such file or directory`). Without the layer `rust` the file is as in 1.5.0.
- `codebase update` from 1.5.0 updates the managed `check.yml`. A `check.yml` patched by hand with the same lines at the same place (between `codebase check --strict` and the comment `# The workflow `check` of the layer `rust` as checks`) is merged without a conflict and keeps the step once. A `check.yml` patched by hand with another step at that place (for instance `run: rustup show`) stops the update with a conflict (exit 1): the file holds both steps between the markers `<<<<<<< yours` and `>>>>>>> upstream` (followed by the layer and its version), and you keep what you want, remove the markers and run `codebase update --continue`, or run `codebase update --abort`. `codebase update` prints no warning about it (`docs/update.md`). No migration.

## 1.5.0

- Three rules for the files of every project, each a warning that becomes an error on 2027-03-01 like the other rules of the layer, each with a fix text and pass and fail fixtures: `max-file-size` (a file over 500 KiB, 512000 bytes; `*.lock`, `package-lock.json`, `pnpm-lock.yaml`, `Cargo.lock` and `*.snap` are left out), `no-conflict-markers` (a block that starts with a line `<<<<<<< `, has a line that is only `=======` and ends with a line that starts `>>>>>>> `; a lone `=======`, the underline of a Markdown or reStructuredText heading, is not a conflict) and `no-private-key` (the header of an RSA, EC, DSA, OpenSSH, PGP or encrypted private key, or a plain `PRIVATE KEY`). A finding names the file and, for the last two, the line; it never carries the text that matched.
- They use two new level 1 primitives, `max_size` and `forbids_content` (`docs/rules.md`), so `codebase check`, and a hook that runs `codebase check --staged`, report them.
- `codebase update` from 1.4.0 adds the three rules to the contract of the repository; the rules are warnings until 2027-03-01, so `codebase check` still exits 0 and `codebase check --strict` reports what they find. No migration.

## 1.4.0

- The generated `.github/workflows/check.yml` pins `actions/checkout` by its commit, with the tag as a comment: `actions/checkout@11bd71901bbe5b1630ceea73d27597364c9af683 # v4.2.2` (the commit of the tag `v4.2.2`, checked with `git ls-remote`).
- The step `Install codebase` (`release`) reads the checksum file as one line that is not empty, in either spelling of `sha256sum`: `<hex>  <asset>` or `<hex> *<asset>` (`sha256sum -b`). A file with more than one such line, or a line that names another file, is refused before anything goes on the `PATH`.
- When the layers are read at a tag the step cannot download (a character outside letters, digits and `._+-`, or a first character that is not a letter or a digit), the step fails with a message that names the tag and the rule, instead of saying that no layer is read from a release tag.
- `codebase update` to this version, as to 1.3.0, does not warn that the step `Install codebase` fails on a repository whose layers are not read from `gh:forgeron-sh/codebase…@<tag>` (a `path:` or `git:` policy) while `codebase_install` keeps its default `release`: its CI turns red until the layers are read from a release tag or `codebase_install` is answered (`none`, or the command that installs `codebase`). `docs/update.md` says it.
- `codebase update` from 1.3.0 updates the managed `check.yml`; a local change to it is merged, or conflicts as `docs/update.md` says. No migration.

## 1.3.0

- The generated `.github/workflows/check.yml` installs `codebase` before `codebase check --strict`, from a step named by the new question `codebase_install` (not asked, default `release`), instead of a comment asking the reader to do it.
- `release`: the step downloads the Linux binary `codebase-x86_64-unknown-linux-musl` of the release of forgeron-sh/codebase at the tag the layers are read at (the first source of `extends` written `gh:forgeron-sh/codebase//layers/<layer>@<tag>`), and its `.sha256`, over https only, checks the SHA-256, then puts the binary on the `PATH` (`docs/release.md`). When no layer is read from such a source (a `path:` or `git:` policy), no version can be pinned: the step fails and says what to answer.
- `none`: no step (the runner already has `codebase`). Any other answer, one line, is the command of the step.
- `codebase update` from 1.2.0 updates the managed `check.yml` (the version follows the tag of the layers); a local change to it is merged, or conflicts as `docs/update.md` says. No migration.

## 1.2.0

- The generated `.github/workflows/check.yml`, when the repository has the layer `rust` (the one that declares a workflow `check`), gets the job permission `checks: write` and a step after `codebase check --strict`: `codebase run check --report-md "$GITHUB_STEP_SUMMARY" --checks github`. The report of the workflow is the step summary of the job, and each of its steps shows as a check run of the commit. The step never passes `--cache`. Without the layer `rust` the file is as in 1.1.0.
- `codebase update` from 1.1.0 updates the managed `check.yml`; a local change to it is merged, or conflicts as `docs/update.md` says. Installing `codebase` on the runner stays yours. No migration.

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
