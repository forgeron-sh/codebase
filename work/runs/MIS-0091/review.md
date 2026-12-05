# MIS-0091 review (reviewer)

Verdict: valid. No blocking finding.

Reviewed sha: f46bef3.

## CI

`ci` run 47545652152 on f46bef3 was still `queued` when this review was written, so the Linux `check` job is not cited. The merge rule (verdict `valid` and `check` green on the head) still has to be met by the thread.

## New tests, by name

- `cargo test -p codebase-contract --test json_schema --test rules_primitives`: 7 passed.
- `cargo test -p codebase-rules --test content_rules`: 18 passed.
- `codebase rules test --skip-missing-tools layers/base/rules`: 10 rules, 0 failed (`max-file-size`, `no-conflict-markers`, `no-private-key` ok; `no-secrets` skipped, no gitleaks).
- `cargo test -p codebase --test rules_selftest`: 9 passed.
- `codebase check --strict` on this repository: exit 0 (0 warnings, 1 info).
- Not run, as instructed: `base_layer_update`, `dogfood`, `cargo xtask shop --check` and the workspace (the gate's).

## Milestones

| Line | Covering check | Verdict |
| --- | --- | --- |
| J1 | `rules_primitives` (valid and invalid forms, unknown key, exactly one primitive) and `json_schema` (`the_committed_schema_describes_both_primitives`); the non-compiling regex is in `content_rules` (CBK-0301), the reason is in the report | true |
| J2 | `content_rules`: at and over the limit, `paths` and `!` exclusions, first, middle and last line, no match, binary skipped, non-UTF-8 matched, 1-based line, no matched text | true |
| J3 | rule self-test of the three rules, with the heading-underline pass fixture `no-conflict-markers/pass/heading.rst` and `unfinished.txt` | true |
| J4 | `codebase check --strict` exits 0 (run here); `base_layer_update`, `dogfood` and `shop --check` are left to CI | true for the line run here, rest cited to CI |

Process: tests precede code in the commits of J1 and J2 (cd640a3 before 93d60c1, 81fe4a5 before 0e06188). J3 and J4 are reversed, as the report admits. Every touched file is inside `touches` (`codebase.toml` added by the owner, see the mission Log). No dependency added. No decision edited. The mission file changed only in status and Log.

## Attempt to break the invariant

In a scratch git repository (outside this one) extending `layers/base`:

- a 3 MB file made of 60000 unterminated `<<<<<<<` blocks: `check` finished in 0.17 s in total, with no conflict finding (no backtracking blow-up; the `regex` crate is linear) and a correct size finding;
- a file with `-----BEGIN RSA PRIVATE KEY-----` on line 2 followed by `SECRETMATERIALXYZ`: finding at `key.txt:2`; the text and JSON output hold no occurrence of the key material;
- a Markdown heading underline `=======`: no finding;
- a symlink to a file outside the project holding a key header: not reported, not followed.

Nothing broke.

## Notebook candidates

- `crates/codebase-rules/tests/content_rules.rs`: the CRLF conflict case is a unit test only (`.gitattributes` rewrites a fixture); fine, but a conflict inside a file of more than a few MB could be added as a perf guard.
- The conflict regex accepts diff3 `|||||||` lines between the markers; document it in `docs/rules.md` if not there.
- `max_size` overrides in `codebase.toml` repeat the layer's rule text; a future override-by-id that only changes `for` and `paths` would avoid the copy.
- `cargo xtask shop --check` was not run by the coder (`shop` was run and committed); CI covers it.
