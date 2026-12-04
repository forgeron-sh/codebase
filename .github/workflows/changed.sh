#!/usr/bin/env bash
# Decides whether a nightly workflow has anything to test: `run=true` or `run=false` on
# $GITHUB_OUTPUT. It is `false` only for a scheduled run when
#   - the last successful scheduled run of the same workflow tested this very commit, or
#   - everything that changed since that run is in work/, design/ or research/.
# Any other event (a manual dispatch, a pull request) and any doubt (no earlier run, the
# earlier commit unreachable, the API failing) is `true`: a night is never skipped by mistake.
# Needs the full history (`fetch-depth: 0`) and `actions: read`.
set -euo pipefail

out="${GITHUB_OUTPUT:-/dev/stdout}"
say() { echo "run=$1" >> "$out"; echo "changed.sh: run=$1 ($2)"; }

if [ "${CHANGED_EVENT:-}" != "schedule" ]; then
  say true "event ${CHANGED_EVENT:-unknown} always runs"
  exit 0
fi

last="$(gh api "repos/${CHANGED_REPO}/actions/workflows/${CHANGED_WORKFLOW}/runs?event=schedule&status=success&per_page=1" \
  --jq '.workflow_runs[0].head_sha // ""' 2>/dev/null || true)"

if [ -z "$last" ]; then
  say true "no earlier successful scheduled run"
  exit 0
fi
if [ "$last" = "${CHANGED_HEAD}" ]; then
  say false "the last successful run tested this commit, ${last}"
  exit 0
fi
if ! git cat-file -e "${last}^{commit}" 2>/dev/null; then
  say true "the commit of the last run, ${last}, is not in the history"
  exit 0
fi

other="$(git diff --name-only "$last" "${CHANGED_HEAD}" | grep -v -E '^(work|design|research)/' || true)"
if [ -z "$other" ]; then
  say false "since ${last} only work/, design/ or research/ changed"
else
  say true "since ${last}: $(echo "$other" | wc -l | tr -d ' ') file(s) outside work/, design/, research/"
fi
