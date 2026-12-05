#!/usr/bin/env bash
# The `scope` job of `ci.yml` (MIS-0037, rule L2 of its contract): decides whether this run
# tests the code on the three systems (`full`) or not (`reduced`).
#
# A run is `reduced` only when a commit B is found such that:
#   1. B is the commit under test or one of its ancestors;
#   2. a `ci` run on B (its head_sha) concluded `success` with every `check (...)` job and
#      the `checks-report` job (when the run has one) `success` (a reduced run, whose `check`
#      jobs are skipped, never counts);
#   3. `git diff --name-only B <commit under test>` lists only ignored paths (none included);
#   4. for a `pull_request` event, the base of B's run equals the current base, or differs
#      from it only in ignored paths. B's run states its base in the name of a step of each
#      `check` job ("Base of the run: <sha>"); a run that does not is not a B here.
# Everything else is `full`: an error, a timeout, a missing commit, an unreadable answer.
#
# The ignored paths (L1) are exactly `work/**`, `design/**` and `research/**`.
#
# Inputs, from the environment:
#   SCOPE_EVENT     `pull_request` or `push` (any other value: full)
#   SCOPE_HEAD      the commit under test: the head of the pull request, or the pushed commit
#   SCOPE_REPO      owner/name, for the API
#   SCOPE_WORKFLOW  the file name of the workflow whose runs count (ci.yml)
#   SCOPE_RUN_ID    the id of this run, never a B of itself (optional)
#   GITHUB_OUTPUT   where `mode=` and `base=` are written (optional: printed only)
# The working directory is a git clone with the full history, `HEAD` checked out as the
# workflow checks it out: for a pull request, the merge commit of the head into its base.
# `gh` (with GH_TOKEN) and `jq` are on the runners.
#
# Always exits 0 once it has written its verdict; a crash before that leaves no output, and
# `ci.yml` reads an empty `mode` as `full`.

set -uo pipefail

mode=full
base=none
api_timeout="${SCOPE_API_TIMEOUT:-60}"

# Called by the trap only.
# shellcheck disable=SC2317
finish() {
    echo "scope: verdict ${mode}"
    if [ -n "${GITHUB_OUTPUT:-}" ]; then
        printf 'mode=%s\nbase=%s\n' "$mode" "$base" >> "$GITHUB_OUTPUT"
    fi
}
trap finish EXIT

full() {
    echo "scope: full: $*"
    mode=full
    exit 0
}

# True when the path is under one of the ignored trees (L1), and nothing else. A path with an
# empty, `.` or `..` segment (`work/../x`, which git can store but not check out) is not.
ignored() {
    case "/$1/" in
        */./* | */../* | *//*) return 1 ;;
    esac
    case "$1" in
        work/?* | design/?* | research/?*) return 0 ;;
        *) return 1 ;;
    esac
}

# Prints the paths that differ between two commits, one per line, both sides of a rename,
# without quoting. Fails if git does.
changed() {
    git -c core.quotepath=off diff --no-renames --name-only "$1" "$2" --
}

# True when every path that differs between the two commits is ignored. Prints them.
only_ignored() {
    local list path ok=0
    list="$(changed "$1" "$2")" || {
        echo "scope:   git diff $1 $2 failed"
        return 1
    }
    if [ -z "$list" ]; then
        echo "scope:   no path changed"
        return 0
    fi
    while IFS= read -r path; do
        if ignored "$path"; then
            echo "scope:   ignored  $path"
        else
            echo "scope:   tested   $path"
            ok=1
        fi
    done <<< "$list"
    return "$ok"
}

is_sha() {
    [[ "$1" =~ ^[0-9a-f]{40}$ ]]
}

api() {
    timeout "$api_timeout" gh api -H "Accept: application/vnd.github+json" "$1"
}

event="${SCOPE_EVENT:-}"
head="${SCOPE_HEAD:-}"
repo="${SCOPE_REPO:-}"
workflow="${SCOPE_WORKFLOW:-}"
run_id="${SCOPE_RUN_ID:-}"

is_sha "$head" || full "the commit under test is not a full sha: '${head}'"
git cat-file -e "${head}^{commit}" 2> /dev/null || full "the commit under test ${head} is not in the clone"
echo "scope: event ${event}, commit under test ${head}"

case "$event" in
    pull_request)
        # The merge commit of the pull request: first parent the base, second the head.
        parent1="$(git rev-parse --verify --quiet 'HEAD^1')" || parent1=""
        parent2="$(git rev-parse --verify --quiet 'HEAD^2')" || parent2=""
        if is_sha "$parent1" && [ "$parent2" = "$head" ]; then
            base="$parent1"
            echo "scope: base ${base}"
        else
            full "HEAD is not the merge of ${head} into a base, the base of this run is unknown"
        fi
        ;;
    push) ;;
    *) full "event '${event}' is neither pull_request nor push" ;;
esac

if [ -z "$repo" ] || [ -z "$workflow" ]; then
    full "SCOPE_REPO or SCOPE_WORKFLOW is not set"
fi
command -v gh > /dev/null || full "gh is not installed"
command -v jq > /dev/null || full "jq is not installed"

runs="$(api "repos/${repo}/actions/workflows/${workflow}/runs?status=success&per_page=100")" \
    || full "the runs of ${workflow} cannot be read"
candidates="$(jq -r '.workflow_runs[] | "\(.id) \(.head_sha) \(.conclusion)"' <<< "$runs")" \
    || full "the runs of ${workflow} are not the expected JSON"

while read -r id sha conclusion; do
    [ -n "${id:-}" ] || continue
    [ "$id" != "$run_id" ] || continue
    [ "$conclusion" = "success" ] || continue
    is_sha "$sha" || continue
    git cat-file -e "${sha}^{commit}" 2> /dev/null || continue
    git merge-base --is-ancestor "$sha" "$head" 2> /dev/null || continue

    echo "scope: candidate B ${sha}, run ${id}"
    if ! only_ignored "$sha" "$head"; then
        echo "scope:   rejected: a tested path changed since B"
        continue
    fi

    jobs="$(api "repos/${repo}/actions/runs/${id}/jobs?per_page=100")" || {
        echo "scope:   rejected: the jobs of run ${id} cannot be read"
        continue
    }
    # Every `check (...)` job and the `checks-report` job (absent from older runs) must be
    # `success`, and at least one `check (...)` job must exist.
    checks="$(jq -r '[.jobs[] | select(.name | startswith("check ("))] as $c
        | [.jobs[] | select(.name == "checks-report" or (.name | startswith("check (")))] as $all
        | if ($c | length) == 0 then "none"
          elif ($all | all(.conclusion == "success")) then "success"
          else "not-success (" + ([$all[] | select(.conclusion != "success")
              | "\(.name): \(.conclusion)"] | join(", ")) + ")" end' <<< "$jobs")" \
        || checks="unreadable"
    if [ "$checks" != "success" ]; then
        echo "scope:   rejected: the check and checks-report jobs of run ${id} are ${checks}"
        continue
    fi

    if [ "$event" = "pull_request" ]; then
        bases="$(jq -r '[.jobs[] | select(.name | startswith("check ("))
            | ([.steps[]? | .name | select(startswith("Base of the run: "))
                | ltrimstr("Base of the run: ")] | first // "none")] | unique | join(" ")' \
            <<< "$jobs")" || bases="unreadable"
        if ! is_sha "$bases"; then
            echo "scope:   rejected: the base of run ${id} cannot be read (${bases})"
            continue
        fi
        if ! git cat-file -e "${bases}^{commit}" 2> /dev/null; then
            echo "scope:   rejected: the base ${bases} of run ${id} is not in the clone"
            continue
        fi
        echo "scope:   base of run ${id}: ${bases}"
        if ! only_ignored "$bases" "$base"; then
            echo "scope:   rejected: the base changed in a tested path since run ${id}"
            continue
        fi
    fi

    echo "scope: B ${sha}, run ${id}: success, every check job and checks-report success"
    mode=reduced
    exit 0
done <<< "$candidates"

full "no successful full run on an ancestor differs from this commit only in ignored paths"
