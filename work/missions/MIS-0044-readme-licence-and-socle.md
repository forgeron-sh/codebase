+++
id = "MIS-0044"
title = "The `base` layer gives a README with a centred logo and badges, a proprietary licence option, and a socle fit for a private repository"
initiative = "INI-0011"
status = "done"
depends_on = []
decided = ["DEC-0030"]
touches = ["layers/base/", "layers/rust/", "examples/", "xtask/", "tests/", "docs/", "work/notebook/"]
risk = "T1"
needs_owner = ["the real security contact of the organisation (a question's default stays a placeholder until the owner answers)"]
+++

## Objective

1. **README.** `README.md` of the `base` layer is a short front door: a centred block (logo, name, one-sentence description, badge row), three links (documentation, contributing, security), a small table of the layout, a status line and the licence. The text stays short and says only what the layer knows.
2. **Logo.** The layer seeds `docs/assets/logo.svg`, a simple generated mark (the project's initials on a rounded square, readable in light and dark), which the owner replaces. The README never points to a missing file.
3. **Badges** that work in a private repository: the CI badge of GitHub Actions, the Rust version read from `rust-toolchain.toml` (rust layer only), and the licence written in the badge text. No badge that needs a public service to read a private repository.
4. **Questions** added to `base`: `description` (one sentence), `github_org` (for the badge and links; default placeholder), `logo` (default `docs/assets/logo.svg`). `licence` gains the choice `Proprietary`, with a short `LICENSE` text ("All rights reserved", the holder named by `github_org`) and the contract's licence policy updated so `Proprietary` is allowed for the project's own code (dependencies keep the no-GPL rule).
5. **Socle for a private repository.** `SECURITY.md` asks for the contact and, if the answer is a GitHub organisation, mentions private vulnerability reporting; `CONTRIBUTING.md` is shorter (setup, branch and commit conventions, how to run `codebase run check`); `SUPPORT.md` and the templates keep their content.

## Why

The first real target, the Ward repository, is private and proprietary, has a four-line README, and needs a socle that looks the same on every repository of the organisation.

## Constraints

- Every file is `seeded` as today: an existing repository keeps its own files (`--into-existing`), and `codebase update` does not overwrite an edited README.
- The README renders on GitHub in light and dark (centred HTML kept to `<p align="center">`, `<img>` with `width`, no script).
- No real address or secret in any default. Everything in English.
- The `rust` layer adds only what is Rust: the toolchain badge.
- Regenerate the examples (`cargo xtask shop`) and commit the diff. Never edit a decision.

## Acceptance checks

1. `codebase new demo --shape rust-workspace --policy path:<this repo> --defaults`: the README has the centred block, the badges and the logo file exists; `codebase check` passes.
2. With `--answers` giving `licence = "Proprietary"`: `LICENSE` is the proprietary text, `codebase check` passes, and no Apache or MIT text remains.
3. `--into-existing` on a directory that already has a README, a LICENSE and a CI: they are kept byte for byte, the missing socle files are created.
4. The README is checked in a browser render (screenshot at both themes) and attached to the report.

## Out of scope

A logo designer, badges for public services, translating the socle, a fleet-wide rollout (the migration of the real repositories).

## Log

- 2026-12-03 created from the hand test of `demo-rust` and the request for a README in the style of a centred logo with badges.
- 2026-12-03 coder: started (light lane). No spike. The acceptance checks are in `xtask/tests/socle.rs`.
- 2026-12-03 coder: done, set to `review`. Tests `aa74e48`, layers `daa7b16`. Outside `touches`: the root `codebase.lock` (tree hash of the layers) and one swap in `crates/codebase/tests/layers_new.rs` (the initials of the logo). The fix of `cargo deny` for `Proprietary` in `layers/rust/files/deny.toml` is left open (NB-0080). The security contact stays a placeholder until the owner answers.
- 2026-12-03 review: valid, no blocking finding (`work/runs/MIS-0044/review.md`, CI run 47154811962 green on 4ddbbbf). Done. Findings in NB-0082; the symlink escape of `--into-existing` is MIS-0046.
