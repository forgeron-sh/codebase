+++
id = "TSK-0116"
title = "MIS-0062 leftovers: the dogfood job cannot tell its check runs from those of checks-report, the manual save, the default version"
status = "triage"
priority = ""
source = "NB-0116 (archive/notebook/NB-0116-mis-0062-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of the coder of MIS-0062 (`work/runs/MIS-0062/report.md`).

- N1. The job `action` of `ci.yml` and the job `checks-report` run the same workflow on the same commit, so both post check runs named `check / fan-a` and so on. The last step of `action` looks for that name on the commit: it proves that the check runs exist, not that this job's own posting succeeded (the other job may have posted them). A fixture whose workflow has another name, or a count of the runs, would tell them apart; it needs a second workflow in the fixture, which is outside the contract.
- N2. A composite action has no post step, so with `run` empty the cache is not saved and the user adds an `actions/cache/save` step by hand (`docs/ci.md`, "The Action"). A JavaScript or Docker action with a post step would remove that, at the price of code that runs in the job.
- N3. The default `version` (`v0.1.0`) is a release that holds no `action.yml` and a binary built before the action existed: the action at a tag installs the release named by its input, not itself. Bumping the default is a manual step of each release (`docs/release.md`).
- N4. The `sha256` input is validated after the downloads, not before: a bad value is refused with nothing on the `PATH`, but one download of the asset is made first. Moving the check before the loop is a two-line change.
- N5. `hashFiles('codebase.lock', 'tools/**')` is evaluated from the workspace root, whatever `working-directory` says: a repository whose `codebase.lock` is in a subdirectory gets a key that does not change when its lock does.
- N6 (review). If the install step fails, the `always()` save step still runs on a default-branch push with an empty `home` (path `/cache`). Guard it with `steps.install.outcome == 'success'`.
- N7 (review). The `run` input is read with `read -a`: a second line is ignored and whitespace alone gives `codebase run` with no target.
- N8 (review). The manual save snippet of `docs/ci.md` omits `id: setup` on the action step.
