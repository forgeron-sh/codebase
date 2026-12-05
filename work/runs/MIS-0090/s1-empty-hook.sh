#!/bin/sh
# S1 of MIS-0090: the cost of an empty hook.
#
# usage: s1-empty-hook.sh BIN_DIR REPO [RUNS]
#   BIN_DIR  directory of a release `codebase`
#   REPO     a clean repository with a codebase.toml, nothing staged (this repository)
#   RUNS     runs per case, default 30
#
# Each case is run RUNS times, wall clock in milliseconds from `date +%s%N`; the median and
# the 95th percentile (nearest rank) are printed. Cases:
#   commit-msg, pre-commit        `codebase hook run <event> ...` directly
#   dispatched commit-msg/pre-commit   the same through the dispatcher `codebase hooks install`
#                                 writes (its text is taken from an install in a scratch repository)
#   process start                 `codebase --version`, no contract load
# PRELIM=1 is for a build with no `hooks` and `hook` commands yet: `codebase commit-msg FILE`
# and `codebase check --staged` stand for `hook run`, and the dispatcher is its own text
# written here (the same `command -v`, one `exec`-less call). The final numbers use PRELIM unset.
# The scratch directory is outside REPO; REPO is never written.
set -eu
bin_dir=$1
repo=$2
runs=${3:-30}
PATH=$bin_dir:$PATH
export PATH
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

printf 'feat: add a thing\n' > "$work/msg"

# The dispatcher: installed in a scratch repository, so the measured text is the real one.
git init -q "$work/scratch"
# Only the dispatcher text is taken from it: a contract with no `extends`.
printf 'schema = 1\n' > "$work/scratch/codebase.toml"
if [ -n "${PRELIM:-}" ]; then
    disp_dir=$work/prelim
    mkdir "$disp_dir"
    for name in commit-msg pre-commit; do
        case $name in commit-msg) run='commit-msg "$@"' ;; *) run='check --staged' ;; esac
        printf '#!/bin/sh\nif command -v codebase >/dev/null 2>&1; then bin=codebase; else exit 0; fi\n"$bin" %s || exit $?\n' "$run" > "$disp_dir/$name"
        chmod +x "$disp_dir/$name"
    done
else
    (cd "$work/scratch" && codebase hooks install >/dev/null)
    disp_dir=$(cd "$work/scratch" && git rev-parse --git-path hooks)
    case $disp_dir in /*) ;; *) disp_dir=$work/scratch/$disp_dir ;; esac
fi

now() { date +%s%N; }

# measure LABEL CMD...: prints "LABEL median_ms p95_ms"
measure() {
    label=$1
    shift
    : > "$work/times"
    i=0
    while [ "$i" -lt "$runs" ]; do
        start=$(now)
        "$@" >/dev/null 2>&1 || true
        end=$(now)
        echo $(( (end - start) / 1000 )) >> "$work/times"
        i=$((i + 1))
    done
    sort -n "$work/times" > "$work/sorted"
    med=$(sed -n "$(( (runs + 1) / 2 ))p" "$work/sorted")
    rank=$(( (95 * runs + 99) / 100 ))
    p95=$(sed -n "${rank}p" "$work/sorted")
    # microseconds to milliseconds with one decimal
    printf '%-34s median %6d.%d ms   p95 %6d.%d ms\n' "$label" \
        $((med / 1000)) $((med % 1000 / 100)) $((p95 / 1000)) $((p95 % 1000 / 100))
}

cd "$repo"
measure "process start (--version)" codebase --version
if [ -n "${PRELIM:-}" ]; then
    measure "commit-msg (commit-msg FILE)" codebase commit-msg "$work/msg"
    measure "pre-commit (check --staged)" codebase check --staged
else
    measure "commit-msg" codebase hook run commit-msg "$work/msg"
    measure "pre-commit" codebase hook run pre-commit
fi
measure "dispatched commit-msg" "$disp_dir/commit-msg" "$work/msg"
measure "dispatched pre-commit" "$disp_dir/pre-commit"
