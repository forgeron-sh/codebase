//! MIS-0100 K1 and K3: the settings of a capability are rendered into the engine's own config
//! under `.codebase/engines/<engine>/<digest>/` when the task is made, `{config}` is the path of
//! the rendered file, and `rustfmt` is the first renderer (`rustfmt-toml`). The errors are found
//! when the task is made (`codebase plan`), before anything runs (CBK-0665 to CBK-0668), and the
//! file is written whole, once per digest, by a rename (K3).
//!
//! The official layers `base` and `rust` on crates whose files `rustfmt` would or would not
//! change. These tests need `rustup` with the pinned toolchain: they fail without it, they are
//! not skipped. A `{config}` in the template of an engine with no `[config] render` stays
//! CBK-0663: `engine_plan.rs` checks it with the fixture engine `fmt-config`.

mod support;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use support::engines::{codebase_in_home, write};
use support::rustfmt::{project, repository};
use support::{Scratch, code, codebase, err, out, repo_root, sha256};

type Test = Result<(), Box<dyn Error>>;

/// `(digest directory, text)` of every rendered file under `.codebase/engines/rustfmt/`.
fn rendered(dir: &Path) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let root = dir.join(".codebase/engines/rustfmt");
    let mut found = Vec::new();
    if !root.exists() {
        return Ok(found);
    }
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let text = fs::read_to_string(entry.path().join("rustfmt.toml"))?;
        found.push((entry.file_name().to_string_lossy().into_owned(), text));
    }
    found.sort();
    Ok(found)
}

fn both(output: &std::process::Output) -> String {
    format!("{}{}", out(output), err(output))
}

fn run(dir: &Path, home: &Path, target: &str) -> Result<std::process::Output, Box<dyn Error>> {
    codebase_in_home(dir, home, &["run", target, "--no-cache"])
}

/// `codebase plan format` of a repository whose only crate `a` has `body` as its settings.
fn plan_error(body: &str, files: &[(&str, &str)]) -> Result<String, Box<dyn Error>> {
    let repo = repository(&["a"], &project("a", body), files)?;
    let output = codebase(&repo.0, &["plan", "format"])?;
    assert_eq!(code(&output), 1, "{}{}", out(&output), err(&output));
    assert!(
        rendered(&repo.0)?.is_empty(),
        "a plan writes nothing: {:?}",
        rendered(&repo.0)?
    );
    Ok(err(&output))
}

#[test]
fn the_settings_are_rendered_and_rustfmt_reads_them() -> Test {
    let repo = repository(
        &["a", "b"],
        &format!(
            "{}{}",
            project(
                "a",
                "settings = { line_width = 80, indent = { style = \"space\", width = 2 } }"
            ),
            project(
                "b",
                "settings = { line_width = 100, indent = { style = \"space\", width = 2 } }"
            ),
        ),
        &[],
    )?;
    let home = Scratch::new("engine-config-home")?;
    // At 80, the line of 90 columns is reported; at 100 it is accepted.
    let narrow = run(&repo.0, &home.0, "crates/a#format")?;
    assert_eq!(code(&narrow), 1, "{}", both(&narrow));
    assert!(
        both(&narrow).contains("crates/a/src/lib.rs"),
        "{}",
        both(&narrow)
    );
    let wide = run(&repo.0, &home.0, "crates/b#format")?;
    assert_eq!(code(&wide), 0, "{}", both(&wide));
    let files = rendered(&repo.0)?;
    assert_eq!(files.len(), 2, "{files:?}");
    let narrow_file = files
        .iter()
        .find(|(_, text)| text.contains("max_width = 80\n"))
        .ok_or("no file with max_width = 80")?;
    assert!(
        narrow_file.1.contains("tab_spaces = 2\n"),
        "{}",
        narrow_file.1
    );
    assert!(
        narrow_file.1.contains("hard_tabs = false\n"),
        "{}",
        narrow_file.1
    );
    // The directory is the SHA-256 of the bytes of the file.
    for (digest, text) in &files {
        assert_eq!(*digest, sha256(text.as_bytes()), "{text}");
    }
    // The project's own rustfmt.toml is not what ran: a root file would have said otherwise.
    assert!(!repo.0.join("rustfmt.toml").exists());
    Ok(())
}

#[test]
fn the_other_vocabulary_of_format_is_translated() -> Test {
    let repo = repository(
        &["a"],
        &project(
            "a",
            "settings = { indent = { style = \"tab\", width = 4 }, line_endings = \"crlf\" }",
        ),
        &[],
    )?;
    let home = Scratch::new("engine-config-home")?;
    // The crate is not formatted this way: the run fails, and the config is what was asked.
    let output = run(&repo.0, &home.0, "crates/a#format")?;
    assert_eq!(code(&output), 1, "{}", both(&output));
    let files = rendered(&repo.0)?;
    let text = &files.first().ok_or("no rendered file")?.1;
    assert!(text.contains("hard_tabs = true\n"), "{text}");
    assert!(text.contains("tab_spaces = 4\n"), "{text}");
    assert!(text.contains("newline_style = \"Windows\"\n"), "{text}");
    assert!(!text.contains("max_width"), "{text}");
    Ok(())
}

#[test]
fn native_is_carried_into_the_file_untouched() -> Test {
    let repo = repository(
        &["a"],
        &project("a", "native = { use_small_heuristics = \"Max\" }"),
        &[],
    )?;
    let home = Scratch::new("engine-config-home")?;
    let output = run(&repo.0, &home.0, "crates/a#format")?;
    // The crate is formatted for 2 spaces, not 4: whatever the verdict, the file is there.
    assert!(code(&output) <= 1, "{}", both(&output));
    let files = rendered(&repo.0)?;
    let text = &files.first().ok_or("no rendered file")?.1;
    assert!(text.contains("use_small_heuristics = \"Max\"\n"), "{text}");
    Ok(())
}

#[test]
fn a_native_file_inside_the_repository_is_merged_after_the_settings_and_native() -> Test {
    let repo = repository(
        &["a"],
        &project(
            "a",
            "settings = { line_width = 90 }\nnative = { use_small_heuristics = \"Max\" }\nnative_file = \"tools/fmt.toml\"",
        ),
        &[("tools/fmt.toml", "reorder_imports = false\n")],
    )?;
    let home = Scratch::new("engine-config-home")?;
    let output = run(&repo.0, &home.0, "crates/a#format")?;
    assert!(code(&output) <= 1, "{}", both(&output));
    let files = rendered(&repo.0)?;
    let text = &files.first().ok_or("no rendered file")?.1;
    let at = |needle: &str| text.find(needle).ok_or(format!("`{needle}` in {text}"));
    let (settings, native, native_file) = (
        at("max_width = 90\n")?,
        at("use_small_heuristics = \"Max\"\n")?,
        at("reorder_imports = false\n")?,
    );
    assert!(settings < native && native < native_file, "{text}");
    Ok(())
}

#[test]
fn a_setting_outside_the_vocabulary_is_cbk_0665_with_the_closest_known_one() -> Test {
    let text = plan_error("settings = { line_widht = 80 }", &[])?;
    assert!(text.contains("CBK-0665"), "{text}");
    assert!(text.contains("line_widht"), "{text}");
    assert!(text.contains("line_width"), "{text}");
    // A key of `indent` the vocabulary does not have is the same error.
    let text = plan_error("settings = { indent = { stile = \"tab\" } }", &[])?;
    assert!(text.contains("CBK-0665"), "{text}");
    assert!(text.contains("style"), "{text}");
    // So is a value it does not accept.
    let text = plan_error("settings = { line_width = \"wide\" }", &[])?;
    assert!(text.contains("CBK-0665"), "{text}");
    assert!(text.contains("line_width"), "{text}");
    Ok(())
}

#[test]
fn a_setting_the_renderer_cannot_translate_is_cbk_0666() -> Test {
    let text = plan_error("settings = { quotes = \"double\" }", &[])?;
    assert!(text.contains("CBK-0666"), "{text}");
    assert!(text.contains("quotes"), "{text}");
    assert!(text.contains("rustfmt-toml"), "{text}");
    for translated in ["line_width", "indent", "line_endings"] {
        assert!(text.contains(translated), "{translated} in {text}");
    }
    Ok(())
}

#[test]
fn a_key_set_by_two_sources_is_cbk_0667_and_names_both() -> Test {
    let text = plan_error(
        "settings = { line_width = 80 }\nnative = { max_width = 90 }",
        &[],
    )?;
    assert!(text.contains("CBK-0667"), "{text}");
    assert!(text.contains("max_width"), "{text}");
    assert!(text.contains("line_width"), "{text}");
    assert!(text.contains("native"), "{text}");
    // `native` and `native_file` set the same key.
    let text = plan_error(
        "native = { reorder_imports = true }\nnative_file = \"fmt.toml\"",
        &[("fmt.toml", "reorder_imports = false\n")],
    )?;
    assert!(text.contains("CBK-0667"), "{text}");
    assert!(text.contains("reorder_imports"), "{text}");
    assert!(text.contains("native_file"), "{text}");
    Ok(())
}

#[test]
fn a_native_file_that_cannot_be_used_is_cbk_0668() -> Test {
    // Missing.
    let text = plan_error("native_file = \"missing.toml\"", &[])?;
    assert!(text.contains("CBK-0668"), "{text}");
    assert!(text.contains("missing.toml"), "{text}");
    // Not readable: a directory.
    let text = plan_error("native_file = \"tools\"", &[("tools/x.toml", "a = 1\n")])?;
    assert!(text.contains("CBK-0668"), "{text}");
    // Not in the syntax of the renderer (TOML).
    let text = plan_error(
        "native_file = \"fmt.toml\"",
        &[("fmt.toml", "{ \"json\": 1 }\n")],
    )?;
    assert!(text.contains("CBK-0668"), "{text}");
    assert!(text.contains("TOML") || text.contains("toml"), "{text}");
    // Outside the repository: a parent, an absolute path.
    let text = plan_error("native_file = \"../fmt.toml\"", &[])?;
    assert!(text.contains("CBK-0668"), "{text}");
    let outside = Scratch::new("engine-config-outside")?;
    write(&outside.0, "fmt.toml", "reorder_imports = false\n")?;
    let absolute = outside.0.join("fmt.toml");
    let text = plan_error(
        &format!("native_file = '{}'", absolute.to_string_lossy()),
        &[],
    )?;
    assert!(text.contains("CBK-0668"), "{text}");
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_native_file_that_is_a_link_leaving_the_root_is_cbk_0668() -> Test {
    let outside = Scratch::new("engine-config-outside")?;
    write(&outside.0, "fmt.toml", "reorder_imports = false\n")?;
    let repo = repository(&["a"], &project("a", "native_file = \"leak.toml\""), &[])?;
    std::os::unix::fs::symlink(outside.0.join("fmt.toml"), repo.0.join("leak.toml"))?;
    let output = codebase(&repo.0, &["plan", "format"])?;
    assert_eq!(code(&output), 1, "{}{}", out(&output), err(&output));
    assert!(err(&output).contains("CBK-0668"), "{}", err(&output));
    // A link that stays inside is a file like another.
    write(&repo.0, "tools/fmt.toml", "reorder_imports = false\n")?;
    fs::remove_file(repo.0.join("leak.toml"))?;
    std::os::unix::fs::symlink("tools/fmt.toml", repo.0.join("leak.toml"))?;
    let output = codebase(&repo.0, &["plan", "format"])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    Ok(())
}

// ------------------------------------------------------------------------- K3: files

fn engines_files(dir: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    fn walk(at: &Path, found: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
        if !at.exists() {
            return Ok(());
        }
        for entry in fs::read_dir(at)? {
            let path = entry?.path();
            if path.is_dir() {
                walk(&path, found)?;
            } else {
                found.push(path);
            }
        }
        Ok(())
    }
    let mut found = Vec::new();
    walk(&dir.join(".codebase/engines"), &mut found)?;
    found.sort();
    Ok(found)
}

#[test]
fn two_runs_at_once_leave_one_file_per_digest_and_no_temporary_file() -> Test {
    let repo = repository(
        &["a"],
        &project(
            "a",
            "settings = { line_width = 100, indent = { style = \"space\", width = 2 } }",
        ),
        &[],
    )?;
    let home = Scratch::new("engine-config-home")?;
    let outputs: Vec<(i32, String)> = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    run(&repo.0, &home.0, "crates/a#format")
                        .map(|output| (code(&output), both(&output)))
                        .map_err(|error| error.to_string())
                })
            })
            .collect();
        runs.into_iter()
            .map(|run| run.join().map_err(|_| "a run panicked".to_owned())?)
            .collect::<Result<Vec<_>, String>>()
    })?;
    for (status, text) in outputs {
        assert_eq!(status, 0, "{text}");
    }
    let files = engines_files(&repo.0)?;
    assert_eq!(files.len(), 1, "{files:?}");
    let name = files[0].to_string_lossy().into_owned();
    assert!(name.ends_with("/rustfmt.toml"), "{name}");
    assert!(!name.contains(".tmp"), "{name}");
    // It is at `.codebase/engines/rustfmt/<digest>/rustfmt.toml`, the digest of its bytes.
    let digest = files[0]
        .parent()
        .and_then(Path::file_name)
        .ok_or("no digest directory")?
        .to_string_lossy()
        .into_owned();
    assert_eq!(digest, sha256(&fs::read(&files[0])?));
    Ok(())
}

#[test]
fn a_file_with_the_same_digest_is_not_rewritten() -> Test {
    let repo = repository(
        &["a"],
        &project(
            "a",
            "settings = { line_width = 100, indent = { style = \"space\", width = 2 } }",
        ),
        &[],
    )?;
    let home = Scratch::new("engine-config-home")?;
    let first = run(&repo.0, &home.0, "crates/a#format")?;
    assert_eq!(code(&first), 0, "{}", both(&first));
    let files = engines_files(&repo.0)?;
    let file = files.first().ok_or("no rendered file")?;
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400);
    fs::OpenOptions::new()
        .write(true)
        .open(file)?
        .set_modified(old)?;
    let second = run(&repo.0, &home.0, "crates/a#format")?;
    assert_eq!(code(&second), 0, "{}", both(&second));
    assert_eq!(
        fs::metadata(file)?.modified()?,
        old,
        "the file was rewritten"
    );
    Ok(())
}

#[test]
fn a_file_with_the_digest_of_another_content_is_replaced_not_trusted() -> Test {
    let repo = repository(
        &["a"],
        &project(
            "a",
            "settings = { line_width = 100, indent = { style = \"space\", width = 2 } }",
        ),
        &[],
    )?;
    let home = Scratch::new("engine-config-home")?;
    let first = run(&repo.0, &home.0, "crates/a#format")?;
    assert_eq!(code(&first), 0, "{}", both(&first));
    let files = engines_files(&repo.0)?;
    let file = files.first().ok_or("no rendered file")?;
    let good = fs::read(file)?;
    fs::write(file, "max_width = 10\n")?;
    let second = run(&repo.0, &home.0, "crates/a#format")?;
    assert_eq!(code(&second), 0, "{}", both(&second));
    assert_eq!(fs::read(file)?, good);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_engines_directory_is_refused_and_nothing_is_written_through_it() -> Test {
    let repo = repository(
        &["a"],
        &project(
            "a",
            "settings = { line_width = 100, indent = { style = \"space\", width = 2 } }",
        ),
        &[],
    )?;
    let outside = Scratch::new("engine-config-outside")?;
    fs::create_dir_all(repo.0.join(".codebase"))?;
    std::os::unix::fs::symlink(&outside.0, repo.0.join(".codebase/engines"))?;
    let home = Scratch::new("engine-config-home")?;
    let output = run(&repo.0, &home.0, "crates/a#format")?;
    assert_ne!(code(&output), 0, "{}", both(&output));
    assert_eq!(
        fs::read_dir(&outside.0)?.count(),
        0,
        "written through a link"
    );
    Ok(())
}

#[test]
fn the_engines_directory_is_ignored_by_git() -> Test {
    // This repository, and the `.gitignore` the layer base seeds.
    let probe = ".codebase/engines/rustfmt/0000/rustfmt.toml";
    let ignored = std::process::Command::new("git")
        .args(["check-ignore", "-q", probe])
        .current_dir(repo_root())
        .status()?;
    assert!(ignored.success(), "this repository's .gitignore");
    let seeded = fs::read_to_string(repo_root().join("layers/base/files/.gitignore"))?;
    assert!(
        seeded
            .lines()
            .any(|line| line.trim() == ".codebase/engines/"),
        "{seeded}"
    );
    Ok(())
}
