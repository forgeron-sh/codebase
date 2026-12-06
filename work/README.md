# Work in this repository

Work is planned and recorded here with the Nanofactory method: `.nanofactory/METHOD.md`, the checklists and the skills `nf-*`. This file only says how this repository applies it.

## Local conventions

- **Check**: the repository's check is CI (`.github/workflows/ci.yml`); locally `cargo nextest run --workspace` and `codebase check` (`cargo run -q -p codebase -- check`). `python3 .nanofactory/check.py` verifies `work/`.
- **CI scope**: a commit that changes only `work/`, `design/` or `research/` gets the reduced CI (`.github/workflows/scope.sh`); a mission's bookkeeping does not cost a full run.
- **Decisions**: the files before DEC-0081 keep their own front matter (`withdrawn`, `kind = "tech"`, `supersedes`, `affects`); `design/14-decisions-log.md` is the readable table, kept in step with the files.
- **Missions before the migration** keep their own fields (`risk`, `needs_owner`) and their reports without front matter; the former run files (`review.md`, `review-2.md`, `fix-round-1.md`...) are in each mission's folder.

## What the migration of 2026-12 did

- `work/missions/MIS-nnnn-slug.md` and `work/runs/MIS-nnnn/` → `work/missions/MIS-nnnn-slug/` (`mission.md` and the run files).
- `work/initiatives/INI-nnnn` → `work/deliveries/DLV-nnnn`, same number. Prose that names INI-nnnn is not rewritten.
- The notes `open` of `work/notebook/` → one ticket file each in `work/tickets/`, type `TSK`, status `triage`, numbered with the note's number, with the note's body. Duplicated numbers: NB-0116-mis-0067-leftovers.md → TSK-0132, NB-0127-mis-0099-leftovers.md → TSK-0133. The types (DEF, RSK, DBT) are set when the tickets are sorted.
- `work/notebook/`, `work/FLOW.md`, `work/prompts/` and `work/flow-log.md` → `work/archive/`, unchanged. The flow log is the telemetry of the former flow; new missions carry theirs in the front matter of `report.md`.
- `work/vision.md` → the Identity of `work/product.md`.

Missions in `review` at the migration: the owner closed on 2026-12-06 the five whose review was `valid` and already on `main` (MIS-0064, MIS-0091, MIS-0092, MIS-0093, MIS-0094). MIS-0098 stays in `review`: its review was `not valid`, a fix round followed (`fix-round-1.md`) and no second review checked it.
