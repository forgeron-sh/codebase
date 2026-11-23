# 09. Service and fleet

The fleet view is the second half of the market gap: "how far is each repository from the standard" across an organisation (research §8). This file decides where fleet data lives, what the GitHub integration does, and where the paid line is.

## 1. Who has a fleet

| Fleet | Size | Owner of the standard | Notes |
| --- | --- | --- | --- |
| The owners' repos (Forgeron, Fonderie, Jig, Bench, Codebase) | 5 | the group | too small to justify a service; a CI-published JSON and `status --org` are enough |
| **Forgeron customers' tool repositories** | one per customer, growing | Forgeron (the platform layer) | each repo extends a `forgeron-tools` layer; every platform release is a layer update; the platform already opens PRs into customer repos (reframing D7 [I1]) |
| A platform team's org | 20–500 | the platform team | the generic product market |
| Open-source orgs | 10–200 | maintainers | free tier; Scorecard users |

The Forgeron row matters: the Forgeron platform already writes into customers' repositories by pull request [I1]. Codebase's update bot is the same mechanism generalised. Building the bot once, used by Forgeron for its customers, gives the service its first real fleet without a sales motion ([15](15-open-questions.md) Q3).

## 2. The fleet data model

```text
FleetReport (one per repo per commit on the default branch), schema "codebase-status/1"
  repo: {forge, owner, name, id, default_branch, commit, at}
  codebase: {version, schema}
  layers: [{source, version, commit, tree, behind: {minor, major}, latest}]
  conformance: {status: conform|nonconform|error, errors, warnings, rules_evaluated}
  findings: [{rule, severity, project?, count}]        # counts, not full messages
  waivers: [{rule, project?, expires, owner}]
  toolchains: [{name, version, tofu: bool}]
  projects: {count, by_kind: {app: 9, package: 25}, by_language: {...}}
  ci: {run_url}
```

Deliberately excluded: file contents, full finding messages, paths beyond project ids, people's names other than declared waiver owners (handles). A fleet report is safe to publish inside an org.

## 3. Where fleet data lives

| Option | How | Pros | Cons | Tier |
| --- | --- | --- | --- | --- |
| **A. CI-published JSON** | each repo's CI on `main` uploads `codebase-status.json` as an artifact; `codebase status --org bloomery-sh` lists repos via the GitHub API and downloads the latest artifact of each | no server; uses existing permissions; works today | artifacts expire (default retention), N API calls, no history | **v1 (tier 2)** |
| B. JSON committed to a branch of the policy repo | a scheduled workflow in the policy repo collects reports into `fleet/<repo>.json` on a `fleet` branch | history via git; a static dashboard (GitHub Pages) can read it | one workflow with a token able to read all repos | **v1.5** |
| C. GitHub App + hosted DB | App receives `check_suite`/`push` webhooks, stores reports, serves the dashboard | real-time, history, cross-org | a service to run, secure and pay for | **hosted tier** |
| D. Forgeron as host | the fleet dashboard is a Forgeron internal tool (Forgeron is an internal-tools platform) | dogfoods Forgeron; data model is simple | couples Codebase's product to Forgeron's maturity | **for the owners' own fleet, yes** |

Decision (DEC-0029): **A then B in open source; C as the paid service; D for the owners' own dashboard** (a Forgeron tool reading the fleet branch, which is also a good Forgeron pilot). Counter: GitHub App first gives a better product sooner. Answer: an App is a hosted service with a security surface (§6) that one developer should not run before the CLI has users.

## 4. `codebase status`

```text
$ codebase status --org bloomery-sh
repo        layer base     check      waivers  toolchain   last report
forgeron    3.2.0 (→3.3)   ✗ 3 err    4 (1 ≤7d) tofu: 0   2h ago  main@2ae12fa
fonderie    3.3.0          ✓           0         tofu: 0   1d ago  main@91c0e1d
jig         3.1.0 (→3.3)   ✓           0         tofu: 0   3d ago
bench       —              not enrolled
codebase    3.3.0          ✓           0         tofu: 0   5h ago

2 behind the latest base, 1 non-conformant, 1 not enrolled.
Open update PRs: codebase fleet update --to base@3.3.0 --repos forgeron,jig --dry-run
```

`--json` for scripts; `--rule <id>` to see one rule across the fleet (rule adoption view); `--stale 7d` for repos without a recent report.

## 5. The update bot

Mode 1 (open source): `codebase fleet update` run from a workstation or a scheduled workflow in the policy repo, using a GitHub App installation token or a fine-grained PAT:

```text
for repo in fleet (filtered):
  clone (partial) → codebase update --to <target> --conflict=markers --no-interactive
  if no change: continue
  push branch codebase/update-base-3.3.0
  open or update PR (title: "chore: update base to 3.3.0" — Conventional Commits)
     body: changelog of the layer between versions, list of files, migrations run,
           conflicts checklist (PR is draft if any conflict), `codebase check` result
  label: codebase-update
```

- **Idempotent**: one PR per (repo, layer, major) at a time; a newer version updates the existing PR branch (force-push with lease) instead of opening a second.
- **Batching**: minor and patch updates of all layers combined into one PR per repo per week (configurable), to limit update fatigue ([13](13-forgotten-and-wrong.md) §B5).
- **Respect**: no auto-merge by default; `automerge = "patch"` opt-in; honours branch protection and merge queues (never pushes to the default branch).
- **Renovate coexistence**: the bot's PRs touch managed files only; Renovate touches versions. A Renovate custom manager for `codebase.toml`'s `[codebase] version` and `[toolchain]` pins is a doc recipe.

Mode 2 (hosted): the same logic as a service triggered by policy repo releases, with a dashboard of PR states.

### 5.1 Which repositories the bot updates

Membership of the fleet is a GitHub **custom property** `codebase` on the repository, set by an organisation admin (or by Forgeron when the platform creates a customer repository). It is the single source of truth, shared with the gates (§7).

| Property value | In `status` | Bot |
| --- | --- | --- |
| `enrolled` | listed with its report | updated |
| `paused` | listed, marked paused | skipped (an incident, a freeze, a customer who asked to wait) |
| absent | listed as "not enrolled" | never touched |

The bot then selects, among the enrolled repositories, the ones that need work:

1. The default branch has a `codebase.lock`. Without it the repo is reported as "enrolled, not initialised: run `codebase init`" and skipped.
2. The lock is behind the target for at least one layer (the same test as `check-update`, exit 10 or 11). Up-to-date repos are skipped silently.
3. Archived repositories and forks are skipped.

The operator narrows a run, never widens it: `--repos a,b`, `--exclude c`, `--layer base`, `--to base@3.3.0`, `--dry-run`. A run lists its selection first and, in `--dry-run`, stops there.

No list of repositories is kept in the policy repo. A second list would drift from the property and from the GitHub App's installation scope. Counter: a list in git is reviewable and versioned. Answer: property changes are in the organisation's audit log, and the dry-run output is the reviewable plan of each run. Without GitHub custom properties (a personal account, another forge) there is no fleet in v1 (DEC-0036); whether the property is available on every plan is to verify.

## 6. GitHub App: permissions and tokens

Least privilege, per feature:

| Feature | Permission |
| --- | --- |
| read reports, list repos | Metadata: read; Actions: read (artifacts) |
| post check runs | Checks: write |
| open update PRs | Contents: write; Pull requests: write |
| sync rulesets (gates, Enterprise) | Administration: write (org rulesets) — separate App, opt-in |
| custom properties for targeting | Custom properties: read (org) |

- Installation tokens are short-lived and scoped to repositories; rate limit 5,000/h plus 50/h per repo and per user beyond 20, capped at 12,500, flat 15,000 on Enterprise Cloud [X51]. A 500-repo org status sweep costs ~1–3 requests per repo: fine.
- **Two Apps**, not one: "Codebase" (checks, PRs) and "Codebase Gates" (rulesets, administration). An org can install the first without granting admin. A single App that asks for Administration is refused by many security teams (background knowledge, **unverified** as a statistic, but consistent with least-privilege practice).
- Private key storage: KMS or Cloudflare secret; the key never reaches a worker that runs customer code. The bot never executes repository code: `codebase update` renders templates and runs data migrations only (04 §8). Layers declaring `trust = "exec"` are refused by the hosted bot.

## 7. Policy gates and org rulesets

- GitHub rulesets can require status checks, deployments, code scanning results (blocking on severity, running analysis or missing configuration) and more; rulesets can target repositories by custom property (string, single/multi select, boolean; names and values ≤ 75 chars), and properties appear in OIDC tokens as `repo_property_*` claims [X52][X53]. I did not find a "require workflows" rule on the current rules page [X52] (**unverified** whether it still exists).
- Codebase's gate feature is therefore thin: **sync a ruleset that requires the `check` status** (and optionally code scanning results from Codebase's SARIF) on every repo with custom property `codebase = enrolled`. Codebase does not enforce merges itself; GitHub does. This avoids "duplicating GitHub's own enforcement" (research tier 7 risk).
- "Certifies but never blocks a repo that does not use it": consistent only if gates apply to enrolled repos. The ruleset targets the custom property, so unenrolled repos are untouched. Making a repo enrolled is the org admin's decision, visible in properties.

## 8. Pricing hypotheses and the open-core line

Hypotheses, to be tested, not decided:

| Tier | Price hypothesis | Includes |
| --- | --- | --- |
| Free | €0 | CLI, Action, self-hosted cache, `status` from CI artifacts, fleet branch + static dashboard |
| Team | €8–15 per active repository per month, min 10 | hosted fleet dashboard with history, update bot as a service, flaky/test analytics, hosted cache at fair use |
| Enterprise | quote | Gates App, SSO/SAML, audit log, EU data residency guarantee, on-prem service |
| Forgeron bundle | included in Forgeron plans | the Forgeron layer, customer repo updates |

Why per active repository and not per seat: the value scales with repos kept conformant; seats invite sharing one account; "active" = received a report in the last 30 days. Counter: per-seat is what buyers budget for (Nx Team is per-plan with credits [N9]). Test both with the first three paying orgs.

Comparable anchors: Nx Cloud Team from $29/month with credits [N9]; BuildBuddy free personal tier, Team pay-as-you-go [BB1]. Cost floor (hosted cache ≈ $10/month per 20-dev team, 08 §3.2) is negligible; the cost is support and the developer's time.

## 9. Multi-tenant concerns

- Tenant = GitHub installation (org). All data keyed by installation id and repo id (never names, which change).
- EU hosting by default (Cloudflare with jurisdiction restrictions or an EU region; **unverified** which Cloudflare products offer EU-only storage guarantees in Nov 2026).
- Data retention: reports 13 months by default, deletable per repo on uninstall (webhook `installation.deleted` → purge within 30 days).
- No customer code stored, ever; reports contain counts and ids (§2).
- GDPR: the service processes handles of waiver owners and PR authors: a DPA and a processing register are required before the first EU customer ([13](13-forgotten-and-wrong.md) §L).

## 10. Forge scope

GitHub only in v1 (DEC-0036). GitLab has merge request APIs and a CI artifact model that would map, but each forge doubles the bot and App work. The `Forge` trait appears when the second forge is implemented, not before (Fonderie rule 9 [I2]).

## 11. Decisions of this file

1. **Fleet data: CI artifacts, then a fleet branch in the policy repo; hosted DB only for the paid service; the owners' dashboard is a Forgeron tool** (DEC-0029).
2. **The update bot is a CLI command first, a service second; it never runs repository code.**
3. **Two GitHub Apps: checks/PRs and gates/admin.**
4. **Gates = ruleset sync targeting a custom property; GitHub enforces.**
5. **Price per active repository (hypothesis); test against per-seat.**
6. **Forgeron customer repositories are the first external fleet.**
7. **Fleet membership is the `codebase` custom property (`enrolled`, `paused`); the bot updates enrolled repos whose lock is behind the target, and the operator can only narrow a run** (DEC-0045). Counter: a list in the policy repo is versioned in git. Answer: it would drift from the property and the App scope; the audit log and `--dry-run` give the review.
