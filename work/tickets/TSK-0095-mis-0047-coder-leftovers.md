+++
id = "TSK-0095"
title = "MIS-0047 coder leftovers: kept tables, the Next line of new, the package name of the rust tasks"
status = "triage"
priority = ""
source = "NB-0095 (archive/notebook/NB-0095-mis-0047-coder-leftovers.md)"
closed_by = ""
+++

From the coder of MIS-0047 (`work/runs/MIS-0047/report.md`). None blocks the mission.

- Closed in the mission (kept here for the record): `update --status [--json]` lists the kept tables (`kept`, a list of `{path, key}`, in `schema/codebase-update-status-1.json`).
- `--status` reads `[kept]` from `.codebase/answers.toml` (no update pending) or from `pending.answers` of the state (update pending). An answers file that does not parse gives an empty list, with no error: `--status` only reports, and `update` itself refuses that file with CBK-0411.
- The README of a `rust-workspace` repository does not say to add a crate first. It is seeded from `layers/base/files/README.md.j2`, and the orchestrator dropped it from MIS-0047 (MIS-0044 owns that file). The rust layer's `AGENTS.md` and the `Next:` line of `codebase new` say it instead. A sentence in the base README conditioned on `rust_toolchain is defined`, the variable the badge already uses, would do it.
- The `Next:` line names the first kind, in the order of the layers, that a task of the rendered `codebase.toml` targets (`for = "kind:<k>"`). In `polyglot-monorepo` that is `crate`; the kinds of `ts` have no task, so they are not named. With `--into-existing` the old line is kept, since the directory may already hold projects.
- Each rust task now starts cargo three times (`locate-project`, `metadata --no-deps`, then the task). `metadata --no-deps` loads the whole workspace, so a broken `Cargo.toml` in a sibling crate fails the name lookup of every crate. That was already true of the cargo command that followed.
- The name lookup parses JSON with `awk`. It finds the package object that comes before `"manifest_path":<the path cargo locate-project prints>`; a package object starts `{"name":"...","version":"...`, which a dependency entry or a target never does. Both paths are written with cargo's own JSON escaping. The lookup depends on cargo keeping `name` then `version` as the first two keys of a package in `cargo metadata` format 1 (true since the format exists). It uses POSIX awk only and is tested under original-awk (the BWK awk that macOS ships), mawk, busybox awk and `gawk --posix` (`rust_layer_tasks.rs::the_awk_program_of_the_lookup_finds_the_package_under_every_awk` and `..._with_real_cargo_under_every_awk`). Those tests pick up whichever of these binaries are installed. The CI image may have only mawk; installing `original-awk` and `busybox` in the Linux job would keep the BSD case covered there, and a macOS runner would cover the real thing.
- `owner_tables` still applies to every patched key, not only to a key the old version did not patch (NB-0084), and a table found that way is now also recorded under `[kept]`. A table recorded once stays recorded while it exists, even if the owner later makes it equal to the layer's; it is forgotten only when deleted.
- Owner decisions left open by the MIS-0047 review (`work/runs/MIS-0047/review.md`), not changed by the mission:
  - **D1. Where the record lives.** Today it is `[kept]` in `.codebase/answers.toml`, under `version = 1`. A binary from before MIS-0047 refuses such a file with "restore it from git, or run `codebase new` again" (F3). The alternatives are a version bump, so that the old binary says `upgrade codebase`, or recording it in the lock.
  - **D2. When a table stops being kept.** Only deleting it releases it. A recorded table stays the owner's even when it equals the layer's, so it never gets the layer's later changes. It also stays recorded after a rename, or when the key is no longer patched. The alternatives are to release it when it equals the old render, or to say so in the line.
  - **D3. Repositories updated before MIS-0047** have no record, so they still conflict at the next release that changes a kept table (O4). The options are to accept that, to ship a one-time migration, or to add a note in the CHANGELOG.
  - **D4. Wording.**
    - The update line: `kept tasks.fmt of codebase.toml: your table, the layer's was not applied`.
    - The status line: `recorded in` / `will be recorded in .codebase/answers.toml` (fix round 1 gave the pending case its own wording).
    - The file line when upstream changed only kept tables: since fix round 1 there is none, only the `kept` key lines.
    - The `Next:` line: since fix round 1 it reads `codebase add crate <name> && git add -A && codebase run check`.
- A kept table is named by joining its path with `.` (`tasks.fmt`), as `kept_keys` already was. A TOML key that holds a dot (`[tasks."a.b"]`) is recorded as `tasks.a.b` and would not be found again. Quoting the segments would fix it.
