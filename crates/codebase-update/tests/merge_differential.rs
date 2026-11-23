//! Milestone J3 acceptance check: the merge agrees with git. A generator with a fixed seed
//! produces 1,000 merge cases (texts of 20 to 400 lines: insertions, deletions, edits, moves
//! of blocks, adjacent and overlapping edits on both sides, identical edits, empty files,
//! a missing final newline). Each is merged here and by `git merge-file -p -L yours -L base
//! -L upstream`, run with no user or system configuration. The gate (TC-04, DEC-0051):
//! the same conflict or no conflict on 100 % of the cases, byte-identical output on at least
//! 95 %, and git's marker format on every case. CI runs it on Linux, macOS and Windows:
//! `cargo nextest run -p codebase-update --test merge_differential --run-ignored only`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use codebase_update::{ConflictStyle, MergeOptions, diff3_merge};

type Test = Result<(), Box<dyn Error>>;

const SEED: u64 = 20_261_123;
const CASES: usize = 1000;

/// SplitMix64: the same numbers on every system.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            usize::try_from(self.next() % (n as u64)).unwrap_or(0)
        }
    }
    fn range(&mut self, low: usize, high: usize) -> usize {
        low + self.below(high - low + 1)
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

#[derive(Clone)]
struct Text {
    lines: Vec<String>,
    final_newline: bool,
}

impl Text {
    fn render(&self) -> String {
        let mut out = String::new();
        let count = self.lines.len();
        for (index, line) in self.lines.iter().enumerate() {
            out.push_str(line);
            if index + 1 < count || self.final_newline {
                out.push('\n');
            }
        }
        out
    }
}

struct Case {
    id: usize,
    kind: &'static str,
    base: String,
    yours: String,
    upstream: String,
}

const WORDS: &[&str] = &[
    "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa",
    "lambda", "mu", "nu", "xi", "omicron", "pi", "rho", "sigma", "tau", "upsilon",
];
const COMMON: &[&str] = &["}", "", "end", "    return value;", "# ---", "  }", "fi"];

fn pick(list: &[&str], rng: &mut Rng) -> String {
    list.get(rng.below(list.len()))
        .copied()
        .unwrap_or_default()
        .to_owned()
}

fn base_text(rng: &mut Rng, count: usize) -> Text {
    let mut lines: Vec<String> = Vec::new();
    for number in 0..count {
        if rng.chance(14) {
            lines.push(pick(COMMON, rng));
        } else if rng.chance(3) && !lines.is_empty() {
            let copy = lines
                .get(rng.below(lines.len()))
                .cloned()
                .unwrap_or_default();
            lines.push(copy);
        } else {
            let first = pick(WORDS, rng);
            let second = pick(WORDS, rng);
            lines.push(format!("{first} {second} {number}"));
        }
    }
    Text {
        lines,
        final_newline: true,
    }
}

struct Fresh(usize);

impl Fresh {
    fn line(&mut self, tag: &str) -> String {
        self.0 += 1;
        format!("{tag} new line {}", self.0)
    }
}

/// One edit at line `pos`: 0 inserts `len` lines, 1 deletes, 2 rewrites, 3 moves a block.
fn edit(
    text: &mut Text,
    rng: &mut Rng,
    fresh: &mut Fresh,
    tag: &str,
    pos: usize,
    op: usize,
    len: usize,
) {
    let count = text.lines.len();
    let pos = pos.min(count);
    let end = (pos + len).min(count);
    match op {
        0 => {
            for offset in 0..len {
                let line = fresh.line(tag);
                text.lines.insert(pos + offset, line);
            }
        }
        1 => {
            text.lines.drain(pos..end);
        }
        2 => {
            for index in pos..end {
                let other = fresh.line("x");
                if let Some(line) = text.lines.get_mut(index) {
                    *line = format!("{tag} edited {other}");
                }
            }
        }
        _ => {
            let block: Vec<String> = text.lines.drain(pos..end).collect();
            let at = rng.below(text.lines.len() + 1);
            for (offset, line) in block.into_iter().enumerate() {
                text.lines.insert(at + offset, line);
            }
        }
    }
}

fn some_edits(text: &mut Text, rng: &mut Rng, fresh: &mut Fresh, tag: &str, count: usize) {
    for _ in 0..count {
        let pos = rng.below(text.lines.len() + 1);
        let op = rng.below(4);
        let len = rng.range(1, 5);
        edit(text, rng, fresh, tag, pos, op, len);
    }
}

fn corpus() -> Vec<Case> {
    let mut rng = Rng(SEED);
    let mut fresh = Fresh(0);
    let mut out = Vec::new();
    for id in 0..CASES {
        let size = rng.range(20, 400);
        let mut base = base_text(&mut rng, size);
        let mut yours = base.clone();
        let mut upstream = base.clone();
        let high = size.saturating_sub(12).max(3);
        let kind = match id % 10 {
            0..=3 => {
                let a = rng.range(1, 4);
                let b = rng.range(1, 4);
                some_edits(&mut yours, &mut rng, &mut fresh, "yours", a);
                some_edits(&mut upstream, &mut rng, &mut fresh, "upstream", b);
                "independent"
            }
            4 => {
                let pos = rng.range(2, high);
                let first = rng.range(1, 4);
                let second = rng.range(1, 4);
                let op1 = rng.below(3);
                let op2 = rng.below(3);
                edit(&mut yours, &mut rng, &mut fresh, "yours", pos, op1, first);
                let gap = rng.below(3);
                edit(
                    &mut upstream,
                    &mut rng,
                    &mut fresh,
                    "upstream",
                    pos + first + gap,
                    op2,
                    second,
                );
                "adjacent"
            }
            5 => {
                let pos = rng.range(2, high);
                let first = rng.range(1, 6);
                let second = rng.range(1, 6);
                let op1 = rng.below(3);
                let op2 = rng.below(3);
                edit(&mut yours, &mut rng, &mut fresh, "yours", pos, op1, first);
                let shift = rng.below(first + 1);
                edit(
                    &mut upstream,
                    &mut rng,
                    &mut fresh,
                    "upstream",
                    pos + shift,
                    op2,
                    second,
                );
                "overlapping"
            }
            6 => {
                let pos = rng.below(size);
                let op = rng.below(3);
                let len = rng.range(1, 5);
                let mut other = Fresh(fresh.0);
                edit(&mut yours, &mut rng, &mut fresh, "same", pos, op, len);
                let mut unused = Rng(0);
                edit(&mut upstream, &mut unused, &mut other, "same", pos, op, len);
                fresh.0 = other.0.max(fresh.0);
                if rng.chance(50) {
                    some_edits(&mut yours, &mut rng, &mut fresh, "yours", 1);
                }
                "identical"
            }
            7 => {
                let a = rng.range(1, 3);
                for _ in 0..a {
                    let pos = rng.below(size);
                    let len = rng.range(3, 12);
                    edit(&mut yours, &mut rng, &mut fresh, "yours", pos, 3, len);
                }
                let b = rng.range(1, 3);
                some_edits(&mut upstream, &mut rng, &mut fresh, "upstream", b);
                "moves"
            }
            8 => {
                match rng.below(6) {
                    0 => {
                        base.lines.clear();
                        yours.lines.clear();
                        upstream.lines.clear();
                        some_edits(&mut yours, &mut rng, &mut fresh, "yours", 1);
                        yours.lines.push(fresh.line("yours"));
                        upstream.lines.push(fresh.line("upstream"));
                    }
                    1 => {
                        base.lines.clear();
                        yours.lines.clear();
                        upstream.lines = vec![fresh.line("upstream")];
                    }
                    2 => {
                        yours.lines.clear();
                        some_edits(&mut upstream, &mut rng, &mut fresh, "upstream", 1);
                    }
                    3 => {
                        upstream.lines.clear();
                        some_edits(&mut yours, &mut rng, &mut fresh, "yours", 1);
                    }
                    4 => {
                        yours.lines.clear();
                        upstream.lines.clear();
                    }
                    _ => {
                        base.lines.clear();
                        yours.lines = vec![fresh.line("same")];
                        upstream.lines.clone_from(&yours.lines);
                    }
                }
                "empty"
            }
            _ => {
                let a = rng.range(1, 2);
                let b = rng.range(1, 2);
                some_edits(&mut yours, &mut rng, &mut fresh, "yours", a);
                some_edits(&mut upstream, &mut rng, &mut fresh, "upstream", b);
                match rng.below(4) {
                    0 => yours.final_newline = false,
                    1 => upstream.final_newline = false,
                    2 => {
                        yours.final_newline = false;
                        upstream.final_newline = false;
                    }
                    _ => {
                        base.final_newline = false;
                        yours.final_newline = false;
                        if rng.chance(50) {
                            upstream.final_newline = false;
                        }
                    }
                }
                if rng.chance(50) {
                    let mine = rng.chance(50);
                    let (tag, side) = if mine {
                        ("yours", &mut yours)
                    } else {
                        ("upstream", &mut upstream)
                    };
                    let last = side.lines.len().saturating_sub(1);
                    edit(side, &mut rng, &mut fresh, tag, last, 2, 1);
                }
                "final-newline"
            }
        };
        out.push(Case {
            id,
            kind,
            base: base.render(),
            yours: yours.render(),
            upstream: upstream.render(),
        });
    }
    out
}

/// A scratch directory with an empty file standing for the git configuration of the user.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, Box<dyn Error>> {
        let dir = std::env::temp_dir().join(format!(
            "codebase-merge-differential-{}",
            std::process::id()
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("gitconfig"), b"")?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// `git merge-file -p`: the merged text and the number of conflicts.
fn git_merge(
    dir: &Path,
    case: &Case,
    favor: Option<&str>,
) -> Result<(String, i32), Box<dyn Error>> {
    fs::write(dir.join("yours"), &case.yours)?;
    fs::write(dir.join("base"), &case.base)?;
    fs::write(dir.join("upstream"), &case.upstream)?;
    let mut command = Command::new("git");
    command
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join("gitconfig"))
        .args(["-c", "merge.conflictstyle=merge", "merge-file", "-p"]);
    if let Some(favor) = favor {
        command.arg(format!("--{favor}"));
    }
    let output = command
        .args([
            "-L", "yours", "-L", "base", "-L", "upstream", "yours", "base", "upstream",
        ])
        .stdin(Stdio::null())
        .output()?;
    let code = output.status.code().unwrap_or(-1);
    if !(0..=127).contains(&code) {
        return Err(format!(
            "git merge-file failed on case {}: {}",
            case.id,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok((String::from_utf8(output.stdout)?, code))
}

fn ours(case: &Case, style: ConflictStyle) -> (String, bool) {
    let options = MergeOptions {
        style,
        yours_label: "yours",
        upstream_label: "upstream",
        path: "file",
    };
    let merged = diff3_merge(&case.base, &case.yours, &case.upstream, &options);
    (merged.text, !merged.conflicts.is_empty())
}

/// Git's format: every marker at the start of a line, in the order opening, separator,
/// closing, never nested, the closing one followed by a newline.
fn markers_are_git_shaped(text: &str, conflict: bool) -> bool {
    let mut state = 0;
    let mut seen = false;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches('\n');
        match state {
            0 => {
                if bare == "<<<<<<< yours" {
                    state = 1;
                    seen = true;
                } else if bare.starts_with("=======") || bare.starts_with(">>>>>>>") {
                    return false;
                }
            }
            1 => {
                if bare == "=======" {
                    state = 2;
                } else if bare.starts_with("<<<<<<<") {
                    return false;
                }
            }
            _ => {
                if bare == ">>>>>>> upstream" {
                    state = 0;
                    if !line.ends_with('\n') {
                        return false;
                    }
                } else if bare.starts_with("<<<<<<<") {
                    return false;
                }
            }
        }
    }
    state == 0 && seen == conflict
}

#[test]
fn the_corpus_is_deterministic_and_varied() {
    let first = corpus();
    let second = corpus();
    assert_eq!(first.len(), CASES);
    assert!(
        first
            .iter()
            .zip(&second)
            .all(|(a, b)| a.base == b.base && a.yours == b.yours && a.upstream == b.upstream)
    );
    for kind in [
        "independent",
        "adjacent",
        "overlapping",
        "identical",
        "moves",
        "empty",
        "final-newline",
    ] {
        assert!(first.iter().any(|case| case.kind == kind), "{kind}");
    }
}

#[test]
#[ignore = "differential test against the installed git, run with --run-ignored only"]
fn the_merge_agrees_with_git_merge_file() -> Test {
    let scratch = Scratch::new()?;
    let cases = corpus();
    let mut conflict_disagreements = Vec::new();
    let mut byte_differences = Vec::new();
    let mut bad_markers = Vec::new();
    let mut conflicts = 0;
    for case in &cases {
        let (git_text, git_code) = git_merge(&scratch.0, case, None)?;
        let git_conflict = git_code > 0;
        if git_conflict {
            conflicts += 1;
        }
        let (text, conflict) = ours(case, ConflictStyle::Markers);
        if conflict != git_conflict {
            conflict_disagreements.push(case.id);
            continue;
        }
        if !markers_are_git_shaped(&text, conflict) {
            bad_markers.push(case.id);
        }
        if text != git_text {
            byte_differences.push(case.id);
        }
        // The two favours, on every fifth case.
        if case.id % 5 == 0 {
            for (name, style) in [
                ("ours", ConflictStyle::Ours),
                ("theirs", ConflictStyle::Theirs),
            ] {
                let (git_favoured, _) = git_merge(&scratch.0, case, Some(name))?;
                let (favoured, _) = ours(case, style);
                if favoured != git_favoured {
                    byte_differences.push(case.id);
                }
            }
        }
    }
    assert!(
        conflicts > 100,
        "the corpus must conflict often: {conflicts}"
    );
    assert!(
        conflict_disagreements.is_empty(),
        "conflict or not differs from git on cases {conflict_disagreements:?}"
    );
    assert!(
        bad_markers.is_empty(),
        "markers not in git's format on cases {bad_markers:?}"
    );
    assert!(
        byte_differences.len() * 100 <= CASES * 5,
        "{} cases differ from git by bytes (at most 5 % allowed): {byte_differences:?}",
        byte_differences.len()
    );
    Ok(())
}
