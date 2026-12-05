# MIS-0044 review (reviewer, light lane)

Commit reviewed: `4ddbbbf46c83d8cfa9e120679c396edb2dbf0857` (feature `daa7b16`, tests `aa74e48`, base `102a6b0`).

## Verdict: valid

No blocking finding. Every acceptance check has a test that can fail, the new tests and the touched tests pass, the full CI run on this sha is green. The most important non-blocking finding is a pre-existing escape of `--into-existing` through symlinks, which the new `docs/assets/logo.svg` path makes easier to reach (see "Attacks", B to E).

## Command results

- CI: run `47154811962` (workflow `ci`, pull_request) on `4ddbbbf`. The `scope` job decided `verdict full` ("a tested path changed since B"). Jobs `gate`, `scope`, `check (blacksmith-4vcpu-ubuntu-2404)` all success. `check`: 1,392 tests run, 1,392 passed, 10 skipped; differential tests 4 of 4 passed. `gate`: `codebase check` 0 errors, 0 warnings; strict with delegate rules 0 errors, 0 warnings.
- Run by the reviewer, `CARGO_TARGET_DIR` inside the worktree:
  - `cargo nextest run -p xtask --test socle`: 8 tests run, 8 passed.
  - `cargo nextest run -p codebase --test layers_new --test update_shop --test dogfood --test lock_keeps_tools`: 30 tests run, 30 passed.
  - `cargo xtask shop`: regenerated `examples/shop` and `examples/shop-rust`, `git status` clean afterwards (the committed examples are exactly the generator's output).

## Milestones

| Milestone | Covering check | Can it fail? |
| --- | --- | --- |
| AC1: `--defaults` rust-workspace gets the centred block, badges, the logo file, `codebase check` passes | `xtask/tests/socle.rs` `a_rust_workspace_gets_the_front_door_and_passes_check` (centred blocks, logo `<img>` with width, centred h1, CI, Rust and licence badges, three links, layout table, status, licence, no `<script>`, `docs/assets/logo.svg` with `>DR</text>` and `<title>`, then `codebase check --strict`) | yes |
| AC2: `licence = "Proprietary"`: proprietary LICENSE, check passes, no Apache or MIT text | `a_proprietary_licence_has_its_own_text_and_passes_check` (text, holder, year, badge, Cargo.toml and contract value, scan of every file but `deny.toml` for Apache and MIT words, `check --strict`) | yes |
| AC3: `--into-existing` keeps README, LICENSE and CI byte for byte, creates the missing socle | `into_existing_keeps_the_owner_files_and_adds_the_missing_socle` (a LICENSE with a CR, compared as bytes; seven created files) | yes |
| AC4: browser render, both themes, attached | `work/runs/MIS-0044/readme-light.png`, `readme-dark.png` (manual; read by the reviewer, see below) | manual |
| Objective 2, "never points to a missing file" | default path covered by AC1; empty answer by `an_empty_logo_answer_leaves_no_image_in_the_readme` | partly, see finding 2 |
| Objective 3, Rust badge only with the rust layer, equal to the toolchain | `a_shape_without_the_rust_layer_has_no_rust_badge`, `the_rust_toolchain_answer_is_the_channel_of_rust_toolchain_toml` | yes |
| Objective 5, SECURITY and CONTRIBUTING | `security_md_gives_the_contact_or_private_vulnerability_reporting`, `contributing_is_short_and_names_codebase_run_check`; SUPPORT.md, CODE_OF_CONDUCT.md and `.github/` templates are absent from the diff | yes |
| Constraint: seeded, update keeps an edited README | `[files."docs/assets/logo.svg"] ownership = "seeded"`; README ownership unchanged, covered by the existing `update_*` suites (green in CI) | yes |

## Attacks (outside the repository, with the binary built from `4ddbbbf`)

A. Injection through the answers (`--answers`, rust-workspace).

- `description` with `<script>`, `"><img onerror=...>`, `</p><h1>`, a newline, or 5,000 characters: refused with CBK-0402 (`^[^<>\r\n]{1,160}$`). Accepted and written verbatim, harmless: `ok" onmouseover="alert(1)` (text content, not an attribute), `&lt;script&gt;` (renders as text), Markdown and `{{ 7*7 }}` and `{% raw %}` (not re-rendered, and Markdown is not parsed inside the `<p>` HTML block). Accepted and written: a NUL and U+2028 (`"A B\u0000C"`); `codebase check --strict` still passes on that repository. See finding 3.
- `github_org` with `"><script>`, `acme/../../evil`, `-acme`: refused (`^[A-Za-z0-9][A-Za-z0-9-]{0,38}$`).
- `logo` with `x.svg" onerror="...` or a URL: refused. `../../../etc/passwd.svg` and `docs/brand.png` (no such file) accepted; the README then points outside the repository or to a missing file. See finding 2.
- SVG: the initials come from `project_name`, validated `^[a-z][a-z0-9-]{1,40}$`; a directory named `Foo<x>` or `a"b` gives `foo-x` and `a-b`. Five generated logos parsed as well-formed XML. The SVG cannot be broken from the answers.

B to E. `--into-existing` with symlinks (pre-existing writer, `crates/codebase/src/scaffold.rs:251` tests `full.exists()`, which follows links).

- README.md symlinked to an existing file outside: kept, target untouched. Correct.
- README.md a dangling symlink to `../outside/NEW-README.md`: the README is written through the link, outside the target directory.
- `docs/assets` a symlink to an outside directory: `logo.svg` is written there.
- `docs` a symlink to an outside directory: `assets/logo.svg` is created there.
- `docs/assets/logo.svg` a dangling symlink to `../../../outside/pwn.svg`: the logo is written to `outside/pwn.svg`.

The owner's links are kept, so AC3 and the "seeded" constraint hold; but `codebase new` writes outside the repository. The code is not changed by this mission (B already happened with README before), so it does not block; `docs/assets/` is a new path that this mission adds. See finding 1.

Screenshots. Both themes look right: the logo mark reads well on white and on the dark background, the name, the description, the badge row and the three links are centred, the layout table and the licence follow. The broken `check` image is the CI badge of a repository that does not exist (`acme/demo-rust`), as the report says. The render is marked with github-markdown-css, not github.com, so GitHub's HTML sanitiser (which keeps `align`, `width`, `height`) was not exercised; acceptable for AC4.

## Process checks

- Tests first: `aa74e48` (tests) precedes `daa7b16` (feature). Tests changed after their commit, both named in the report: `xtask/tests/socle.rs` link check `(docs/)` to `href="docs/"` (same strength); `crates/codebase/tests/layers_new.rs` adds an assertion and one swap (stronger, not weaker).
- Outside `touches` (named in the report): root `codebase.lock` (tree hash of the layers) and `crates/codebase/tests/layers_new.rs`. Both are forced by any change to `layers/base`. Non-blocking (finding 4).
- No decision or mission contract edited: the MIS-0044 file changes only `status` and `Log`. `MIS-0043`, `NB-0070` and `work/runs/MIS-0043/` changed in `c4acef5` and `131dc02`, the owner's commits between, not the coder's.
- No dependency added (`Cargo.toml`, `Cargo.lock` untouched). No secret: placeholders only (`your-org`, `security@example.invalid`).
- `examples/` matches `cargo xtask shop` exactly.

## Findings

No blocking finding.

## Notebook candidates

1. `crates/codebase/src/scaffold.rs:251`: `--into-existing` writes through a dangling symlink and through a symlinked parent directory, outside the target (attacks B to E). Use `symlink_metadata` on the path and its parents, and refuse or skip with a message. Worth a mission; the new `docs/assets/logo.svg` makes the case more likely, since `docs/` is often a link in monorepos.
2. `layers/base/layer.toml` question `logo`: the regex allows `..` segments and any path, and the layer seeds the mark only at the default path. A non-default answer makes the README point outside the repository or to a missing file (Objective 2 holds for the default and the empty answer only). Forbid `..` in the regex, and either check that the file exists or seed the mark at the answered path.
3. `layers/base/layer.toml` question `description`: `^[^<>\r\n]{1,160}$` lets NUL and other control or separator characters (U+2028) into README.md. `^[^<>\p{Cc}  ]{1,160}$`, or a printable class, would close it.
4. A layer mission's `touches` should list the root `codebase.lock` and the determinism test of `layers_new.rs` (already in NB-0081).
5. NB-0080 confirmed by reading: `Proprietary` passes `codebase check` (rust, simple and polyglot-monorepo shapes, tried) but is not SPDX; the rust layer's `deny.toml` will reject the workspace crates once MIS-0043's `deny` task runs. Objective 4's "contract's licence policy" holds for `[licences]` only.
6. `security_contact` (pre-existing, unvalidated): `<script>alert(1)</script>` lands in SECURITY.md as written. GitHub sanitises it, but a `validate` like the other questions would keep the file clean.
