//! Milestone J1 acceptance check (MIS-0042): the diff is right. On temporary trees: each change
//! (`created`, `modified`, `removed`, `type changed`) is found; a same-size rewrite right after
//! the first snapshot is `modified` on Unix; a FIFO is recorded and never opened; a link to a
//! directory outside the tree is one `link` entry and nothing beneath it is looked at; a path
//! under a component turned into a link is `under_link`; the outputs match as `docs/observe.md`
//! says (rooted, project-relative, `!`, the last match wins, a directory covers its files); an
//! unreadable pattern hides nothing and is named; the hard limits give `too_large`; the size a
//! snapshot accounts is at most 96 bytes per entry plus its text; the same input gives
//! byte-identical reports.

use std::cell::Cell;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_observe::{
    Change, ENTRY_BYTES, Excluded, INTERRUPT_EVERY, Kind, LIMITS, Limits, Listing, Outputs, Report,
    SCHEMA, Snapshot, Stats, Status, TooLarge, Written, diff, escape_path, task_report,
};

type Test = Result<(), Box<dyn Error>>;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A temporary directory with a short path, removed at the end.
struct Tree {
    root: PathBuf,
}

impl Tree {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let root = std::env::temp_dir().join(format!(
            "cbo-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if root.exists() {
            fs::remove_dir_all(&root)?;
        }
        fs::create_dir_all(root.join("repo"))?;
        Ok(Self { root })
    }

    fn repo(&self) -> PathBuf {
        self.root.join("repo")
    }

    fn write(&self, path: &str, text: &str) -> Test {
        let path = self.repo().join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)?;
        Ok(())
    }

    fn snapshot(&self, paths: &[&str]) -> Result<Snapshot, Box<dyn Error>> {
        Ok(Snapshot::take(&self.repo(), listing(paths)?, &|| false).map_err(|_| "interrupted")?)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

/// The listing of `paths`, as `git ls-files -z` gives them.
fn listing(paths: &[&str]) -> Result<Listing, Box<dyn Error>> {
    let text: Vec<u8> = paths
        .iter()
        .flat_map(|path| path.bytes().chain([0]))
        .collect();
    Ok(Listing::new(text, &LIMITS)?)
}

fn changes(written: &[Written]) -> Vec<(String, Change, Kind)> {
    written
        .iter()
        .map(|w| {
            (
                String::from_utf8_lossy(&w.path).into_owned(),
                w.change,
                w.kind,
            )
        })
        .collect()
}

fn owned(items: &[(&str, Change, Kind)]) -> Vec<(String, Change, Kind)> {
    items
        .iter()
        .map(|(path, change, kind)| ((*path).to_owned(), *change, *kind))
        .collect()
}

/// A link to the directory `target` at `link`: a symbolic link on Unix, a junction on Windows
/// (which needs no privilege).
fn link_dir(target: &Path, link: &Path) -> Test {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link)?;
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .status()?;
        if !status.success() {
            return Err("mklink /J failed".into());
        }
    }
    Ok(())
}

#[test]
fn each_change_is_found() -> Test {
    let tree = Tree::new("each")?;
    tree.write("keep.txt", "keep\n")?;
    tree.write("mod.txt", "before\n")?;
    tree.write("rm.txt", "removed\n")?;
    tree.write("ty", "a file\n")?;
    let paths = ["keep.txt", "mod.txt", "new.txt", "rm.txt", "ty"];
    let before = tree.snapshot(&paths)?;
    tree.write("mod.txt", "after, longer\n")?;
    tree.write("new.txt", "new\n")?;
    fs::remove_file(tree.repo().join("rm.txt"))?;
    fs::remove_file(tree.repo().join("ty"))?;
    fs::create_dir(tree.repo().join("ty"))?;
    let expected = owned(&[
        ("mod.txt", Change::Modified, Kind::File),
        ("new.txt", Change::Created, Kind::File),
        ("rm.txt", Change::Removed, Kind::File),
        ("ty", Change::TypeChanged, Kind::Other),
    ]);
    let after = tree.snapshot(&paths)?;
    assert_eq!(changes(&diff(&before, &after)), expected);
    // The streaming form gives the same, and its snapshot is the one after.
    let (next, written) = before
        .advance(&tree.repo(), listing(&paths)?, &|| false)
        .map_err(|_| "interrupted")?;
    assert_eq!(changes(&written), expected);
    assert_eq!(next.entries(), 5);
    assert_eq!(next.kind("ty"), Some(Kind::Other));
    assert_eq!(next.kind("rm.txt"), None);
    assert!(diff(&next, &after).is_empty());
    Ok(())
}

#[test]
fn a_tracked_file_absent_from_the_disk_is_recorded_as_absent() -> Test {
    let tree = Tree::new("absent")?;
    tree.write("here.txt", "here\n")?;
    let paths = ["gone.txt", "here.txt", "missing/dir/file.txt"];
    let before = tree.snapshot(&paths)?;
    assert_eq!(before.kind("gone.txt"), None);
    assert_eq!(before.kind("missing/dir/file.txt"), None);
    assert_eq!(before.kind("here.txt"), Some(Kind::File));
    let after = tree.snapshot(&paths)?;
    assert!(diff(&before, &after).is_empty());
    Ok(())
}

#[test]
fn a_same_size_rewrite_right_after_the_snapshot_is_modified() -> Test {
    let tree = Tree::new("same")?;
    tree.write("same.txt", "aaaa\n")?;
    // The file exists before the task: its last write is older than the coarse clock tick of
    // the kernel (`docs/observe.md`, limits).
    std::thread::sleep(std::time::Duration::from_millis(50));
    let before = tree.snapshot(&["same.txt"])?;
    tree.write("same.txt", "bbbb\n")?;
    let after = tree.snapshot(&["same.txt"])?;
    let found = changes(&diff(&before, &after));
    if cfg!(windows) {
        // Windows: what the runner shows goes in the report; the limit is in docs/observe.md.
        eprintln!("windows: a same-size rewrite gives {found:?}");
    } else {
        assert_eq!(found, owned(&[("same.txt", Change::Modified, Kind::File)]));
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_fifo_is_recorded_and_never_opened() -> Test {
    let tree = Tree::new("fifo")?;
    let status = std::process::Command::new("mkfifo")
        .arg(tree.repo().join("pipe"))
        .status()?;
    assert!(status.success(), "mkfifo failed");
    tree.write("file.txt", "x\n")?;
    // Opening the FIFO for reading would block this test for ever: nobody writes to it.
    let snapshot = tree.snapshot(&["file.txt", "pipe"])?;
    assert_eq!(snapshot.kind("pipe"), Some(Kind::Other));
    assert_eq!(snapshot.kind("file.txt"), Some(Kind::File));
    Ok(())
}

#[test]
fn a_link_out_of_the_tree_is_one_entry_and_nothing_beneath_it_is_looked_at() -> Test {
    let tree = Tree::new("link")?;
    let outside = tree.root.join("outside");
    fs::create_dir_all(&outside)?;
    let decoys: Vec<String> = (0..10).map(|n| format!("out/decoy{n}.txt")).collect();
    for decoy in &decoys {
        fs::write(outside.join(decoy.trim_start_matches("out/")), "decoy\n")?;
    }
    link_dir(&outside, &tree.repo().join("out"))?;
    let alone = tree.snapshot(&["out"])?;
    assert_eq!(alone.kind("out"), Some(Kind::Link));
    let mut paths = vec!["out"];
    paths.extend(decoys.iter().map(String::as_str));
    let beneath = tree.snapshot(&paths)?;
    assert_eq!(beneath.kind("out"), Some(Kind::Link));
    for decoy in &decoys {
        assert_eq!(beneath.kind(decoy), Some(Kind::UnderLink), "{decoy}");
    }
    // Ten paths below the link cost one look, at the link as a directory component: none of
    // the decoys is looked at.
    assert_eq!(beneath.looked_at(), alone.looked_at() + 1);
    Ok(())
}

#[test]
fn a_directory_replaced_by_a_link_is_type_changed_and_its_files_under_link() -> Test {
    let tree = Tree::new("swap")?;
    tree.write("src/a.rs", "a\n")?;
    tree.write("src/b.rs", "b\n")?;
    tree.write("top.txt", "top\n")?;
    let outside = tree.root.join("outside");
    fs::create_dir_all(&outside)?;
    fs::write(outside.join("a.rs"), "decoy\n")?;
    let before = tree.snapshot(&["src/a.rs", "src/b.rs", "top.txt"])?;
    fs::rename(tree.repo().join("src"), tree.root.join("old-src"))?;
    link_dir(&outside, &tree.repo().join("src"))?;
    // git lists the link as an untracked path, and the tracked files below it still.
    let after = tree.snapshot(&["src", "src/a.rs", "src/b.rs", "top.txt"])?;
    assert_eq!(
        changes(&diff(&before, &after)),
        owned(&[
            ("src", Change::TypeChanged, Kind::Link),
            ("src/a.rs", Change::Removed, Kind::UnderLink),
            ("src/b.rs", Change::Removed, Kind::UnderLink),
        ])
    );
    // And back: the link replaced by a directory again.
    fs::remove_dir_all(tree.repo().join("src"))
        .or_else(|_| fs::remove_file(tree.repo().join("src")))?;
    fs::rename(tree.root.join("old-src"), tree.repo().join("src"))?;
    let back = tree.snapshot(&["src/a.rs", "src/b.rs", "top.txt"])?;
    assert_eq!(
        changes(&diff(&after, &back)),
        owned(&[
            ("src", Change::TypeChanged, Kind::Link),
            ("src/a.rs", Change::Created, Kind::File),
            ("src/b.rs", Change::Created, Kind::File),
        ])
    );
    assert!(outside.join("a.rs").exists());
    Ok(())
}

#[test]
fn the_listing_is_sorted_by_bytes_each_path_once() -> Test {
    let tree = Tree::new("sorted")?;
    for path in ["b", "a/z", "a.txt", "a-b", "A"] {
        tree.write(path, "x\n")?;
    }
    let before = tree.snapshot(&["b", "a/z", "a.txt", "a/z", "a-b", "A"])?;
    assert_eq!(before.entries(), 5);
    for path in ["b", "a/z", "a.txt", "a-b", "A"] {
        fs::write(tree.repo().join(path), "longer\n")?;
    }
    let after = tree.snapshot(&["A", "a-b", "a.txt", "a/z", "b"])?;
    let paths: Vec<String> = changes(&diff(&before, &after))
        .into_iter()
        .map(|(path, _, _)| path)
        .collect();
    assert_eq!(paths, ["A", "a-b", "a.txt", "a/z", "b"]);
    Ok(())
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn outputs_rooted_relative_negated_last_match_wins_and_directories() {
    let outputs = Outputs::new(
        "packages/a",
        &strings(&[
            "dist/**",
            "/out/x",
            "build",
            "!dist/keep/**",
            "dist/keep/again.js",
        ]),
    );
    assert!(outputs.unreadable().is_empty());
    // Relative to the project directory.
    assert!(outputs.covers("packages/a/dist/a.js"));
    assert!(outputs.covers("packages/a/dist/deep/b.js"));
    assert!(!outputs.covers("dist/a.js"));
    // Rooted at the repository.
    assert!(outputs.covers("out/x"));
    assert!(!outputs.covers("packages/a/out/x"));
    // A directory pattern covers its files.
    assert!(outputs.covers("out/x/y/z.txt"));
    assert!(outputs.covers("packages/a/build/z/q.o"));
    assert!(!outputs.covers("packages/a/builder.txt"));
    // `!` removes, and the last pattern that matches wins.
    assert!(!outputs.covers("packages/a/dist/keep/k.js"));
    assert!(outputs.covers("packages/a/dist/keep/again.js"));
    // `dist` and `dist/**` both cover `dist/a.js`.
    for pattern in ["dist", "dist/**", "dist/"] {
        assert!(
            Outputs::new(".", &strings(&[pattern])).covers("dist/a.js"),
            "{pattern}"
        );
    }
    // The root project.
    let root = Outputs::new(".", &strings(&["/target/**", "*.log"]));
    assert!(root.covers("target/debug/x"));
    assert!(root.covers("a.log"));
    assert!(!root.covers("src/a.log"));
    let gen_rules = Outputs::new(".", &strings(&["gen/**", "!gen/**", "gen/x.rs"]));
    assert!(gen_rules.covers("gen/x.rs"));
    assert!(!gen_rules.covers("gen/y.rs"));
}

fn written(path: &str, change: Change, kind: Kind) -> Written {
    Written {
        path: path.as_bytes().to_vec(),
        change,
        kind,
    }
}

#[test]
fn an_unreadable_pattern_hides_nothing_and_is_named() {
    let unreadable = [
        "{a,b}/**",
        "[ab].js",
        "^:outputs",
        "@file:list.txt",
        "{{ out }}",
    ];
    let mut patterns = vec!["dist/**"];
    patterns.extend(unreadable);
    let outputs = Outputs::new("packages/a", &strings(&patterns));
    assert_eq!(outputs.unreadable(), strings(&unreadable));
    assert!(!outputs.covers("packages/a/dist/a.js"));
    let report = task_report(
        "packages/a#build",
        &outputs,
        vec![
            written("packages/a/a/x.js", Change::Created, Kind::File),
            written("packages/a/dist/a.js", Change::Created, Kind::File),
        ],
        &Excluded::default(),
    );
    assert_eq!(report.unreadable_outputs, strings(&unreadable));
    assert_eq!(report.total_writes, 2);
    assert_eq!(report.writes.len(), 2);
    assert_eq!(report.outputs, strings(&patterns));
}

#[test]
fn outputs_the_home_and_the_report_file_are_excluded() {
    let outputs = Outputs::new("packages/a", &strings(&["dist/**"]));
    let excluded = Excluded {
        dirs: strings(&[".codebase-home"]),
        files: strings(&["observe.json"]),
    };
    let report = task_report(
        "packages/a#build",
        &outputs,
        vec![
            written(".codebase-home/locks/x", Change::Created, Kind::File),
            written(".codebase-homeless", Change::Created, Kind::File),
            written("observe.json", Change::Created, Kind::File),
            written("packages/a/dist/a.js", Change::Created, Kind::File),
            written("packages/a/src/lib.rs", Change::Modified, Kind::File),
        ],
        &excluded,
    );
    let paths: Vec<&str> = report.writes.iter().map(|w| w.path.as_str()).collect();
    assert_eq!(paths, [".codebase-homeless", "packages/a/src/lib.rs"]);
    assert_eq!(report.total_writes, 2);
    assert!(!report.truncated);
}

#[test]
fn past_ten_thousand_writes_the_report_is_truncated() {
    let writes: Vec<Written> = (0..10_005)
        .map(|n| written(&format!("f{n:05}"), Change::Created, Kind::File))
        .collect();
    let report = task_report("a#t", &Outputs::default(), writes, &Excluded::default());
    assert_eq!(report.writes.len(), 10_000);
    assert_eq!(report.total_writes, 10_005);
    assert!(report.truncated);
}

#[test]
fn the_hard_limits_give_too_large() {
    let three = b"a\0b\0c\0".to_vec();
    let entries = Limits {
        max_entries: 2,
        max_path_bytes: 1_000,
    };
    assert!(matches!(
        Listing::new(three.clone(), &entries),
        Err(TooLarge::Entries { count: 3, limit: 2 })
    ));
    let bytes = Limits {
        max_entries: 10,
        max_path_bytes: 5,
    };
    assert!(matches!(
        Listing::new(three.clone(), &bytes),
        Err(TooLarge::PathBytes { limit: 5, .. })
    ));
    assert!(Listing::new(three, &LIMITS).is_ok_and(|listing| listing.len() == 3));
    assert_eq!(LIMITS.max_entries, 1_000_000);
    assert_eq!(LIMITS.max_path_bytes, 64 * 1024 * 1024);
}

#[test]
fn a_snapshot_accounts_at_most_96_bytes_per_entry_plus_its_text() -> Test {
    let tree = Tree::new("size")?;
    let paths: Vec<String> = (0..5_000)
        .map(|n| format!("d{}/file-{n}.txt", n / 100))
        .collect();
    for path in &paths {
        tree.write(path, "x")?;
    }
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let snapshot = tree.snapshot(&refs)?;
    let text: usize = paths.iter().map(|p| p.len() + 1).sum();
    assert_eq!(snapshot.entries(), 5_000);
    assert_eq!(snapshot.path_bytes(), text);
    // Checked when the test compiles: an entry takes at most 96 bytes.
    const { assert!(ENTRY_BYTES <= 96) };
    let accounted = snapshot.approx_bytes();
    // The real layout: every entry and the text are counted...
    assert!(accounted >= 5_000 * ENTRY_BYTES + text, "{accounted}");
    // ...and the whole stays within the bound.
    assert!(accounted <= 5_000 * 96 + text, "{accounted}");
    Ok(())
}

#[test]
fn a_snapshot_asks_for_an_interrupt_every_thousand_paths() -> Test {
    let tree = Tree::new("interrupt")?;
    let paths: Vec<String> = (0..2_500).map(|n| format!("f{n}")).collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let asked = Cell::new(0_u32);
    let never = Snapshot::take(&tree.repo(), listing(&refs)?, &|| {
        asked.set(asked.get() + 1);
        false
    });
    assert!(never.is_ok());
    assert!(
        asked.get() >= u32::try_from(2_500 / INTERRUPT_EVERY)?,
        "asked {} times",
        asked.get()
    );
    let calls = Cell::new(0_u32);
    let stopped = Snapshot::take(&tree.repo(), listing(&refs)?, &|| {
        calls.set(calls.get() + 1);
        calls.get() >= 2
    });
    assert!(stopped.is_err());
    assert_eq!(calls.get(), 2);
    Ok(())
}

fn sample_report() -> Report {
    let outputs = Outputs::new("crates/x", &strings(&["dist/**"]));
    let first = task_report(
        "crates/x#test",
        &outputs,
        vec![
            written("crates/x/src/generated.rs", Change::Created, Kind::File),
            written("crates/x/src/lib.rs", Change::Modified, Kind::File),
            written("crates/x/dist/a.js", Change::Created, Kind::File),
        ],
        &Excluded::default(),
    );
    let quiet = task_report(
        "crates/y#test",
        &Outputs::default(),
        Vec::new(),
        &Excluded::default(),
    );
    let many = task_report(
        "crates/z#gen",
        &Outputs::default(),
        (0..25)
            .map(|n| {
                written(
                    &format!("crates/z/out{n:02}.txt"),
                    Change::Created,
                    Kind::File,
                )
            })
            .collect(),
        &Excluded::default(),
    );
    let skipped = codebase_observe::TaskReport::not_observed("crates/w#late", &Outputs::default());
    Report {
        schema: SCHEMA.to_owned(),
        status: Status::Complete,
        reason: None,
        limits: LIMITS,
        tasks: vec![first, quiet, many, skipped],
        stats: Stats::default(),
    }
}

#[test]
fn the_text_lines() {
    let text = sample_report().text();
    let mut expected = String::from(
        "observe: crates/x#test wrote 2 files outside its outputs\n  \
         created   crates/x/src/generated.rs\n  \
         modified  crates/x/src/lib.rs\n\
         observe: crates/z#gen wrote 25 files outside its outputs\n",
    );
    for n in 0..20 {
        expected.push_str(&format!("  created   crates/z/out{n:02}.txt\n"));
    }
    expected.push_str("  ... and 5 more (see the report)\n");
    expected.push_str("observe: 3 tasks observed, 2 wrote outside their outputs (27 files)\n");
    assert_eq!(text, expected);
}

#[test]
fn paths_are_escaped_in_the_text_and_marked_lossy_in_the_json() {
    let report = task_report(
        "a#t",
        &Outputs::default(),
        vec![
            Written {
                path: b"bad\xffname".to_vec(),
                change: Change::Created,
                kind: Kind::File,
            },
            written("esc\u{1b}[31m", Change::Removed, Kind::Link),
        ],
        &Excluded::default(),
    );
    assert_eq!(
        escape_path(b"bad\xffname"),
        ("bad\\xffname".to_owned(), true)
    );
    assert_eq!(escape_path(b"plain/path"), ("plain/path".to_owned(), false));
    let first = report.writes.first().map(|w| (w.path.clone(), w.lossy));
    assert_eq!(first, Some(("bad\\xffname".to_owned(), true)));
    let text = Report {
        schema: SCHEMA.to_owned(),
        status: Status::Complete,
        reason: None,
        limits: LIMITS,
        tasks: vec![report],
        stats: Stats::default(),
    }
    .text();
    assert!(text.contains("  created   bad\\xffname\n"), "{text}");
    assert!(text.contains("  removed   esc\\u{1b}[31m\n"), "{text}");
}

#[test]
fn the_same_input_gives_byte_identical_reports() -> Test {
    let tree = Tree::new("same-input")?;
    tree.write("a/one.txt", "1\n")?;
    let run = || -> Result<(String, String), Box<dyn Error>> {
        let before = tree.snapshot(&["a/one.txt", "a/two.txt"])?;
        let after = tree.snapshot(&["a/one.txt", "a/two.txt"])?;
        let task = task_report(
            "a#t",
            &Outputs::new("a", &strings(&["out/**"])),
            diff(&before, &after),
            &Excluded::default(),
        );
        let mut report = sample_report();
        report.tasks.push(task);
        Ok((report.to_json(), report.text()))
    };
    let first = run()?;
    let second = run()?;
    assert_eq!(first, second);
    assert!(first.0.ends_with("}\n"));
    assert!(first.0.contains("\"schema\": \"codebase-observe/1\""));
    Ok(())
}
