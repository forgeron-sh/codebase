//! Milestone J4 acceptance check: composition and ownership behave as design/04 section 4
//! says, one test per row of the table, plus the error for two `managed` producers, the
//! override, the structured patch, and the refusal of a moved tag (design/04 section 6).
//!
//! The layers are built in memory so that each test shows the whole case. The expected texts
//! were written by hand from the table of section 4.

use std::collections::BTreeMap;
use std::error::Error;

use codebase_model::MemorySource;
use codebase_template::{
    Answers, Layer, LockedLayer, Ownership, Pin, Region, Verdict, codes, merge_regions, render,
    verify_pin,
};

type Test = Result<(), Box<dyn Error>>;

/// A layer with the given `layer.toml` text (after `name`, `version` and `schema`) and files
/// under `files/`.
fn layer(name: &str, manifest: &str, files: &[(&str, &str)]) -> Result<Layer, Box<dyn Error>> {
    let mut source = MemorySource::new().with(
        "layer.toml",
        format!("name = \"{name}\"\nversion = \"1.0.0\"\nschema = 1\n{manifest}\n"),
    );
    for (path, content) in files {
        source.insert(format!("files/{path}"), *content);
    }
    Ok(Layer::load(&source)?)
}

fn render_all(layers: &[Layer]) -> Result<codebase_template::Rendered, Box<dyn Error>> {
    let answers = Answers::resolve(layers, &BTreeMap::new(), &BTreeMap::new())?;
    Ok(render(layers, &answers)?)
}

fn text(rendered: &codebase_template::Rendered, path: &str) -> Result<String, Box<dyn Error>> {
    let file = rendered
        .files
        .get(path)
        .ok_or("the file was not generated")?;
    Ok(String::from_utf8(file.content.clone())?)
}

// Row 1: path produced by one layer: rendered.
#[test]
fn a_path_produced_by_one_layer_is_rendered() -> Test {
    let a = layer(
        "a",
        "",
        &[
            ("docs/a.md.j2", "A {{ 1 + 2 }}\n"),
            ("raw.bin", "{{ not rendered }}\n"),
        ],
    )?;
    let rendered = render_all(&[a])?;
    assert_eq!(text(&rendered, "docs/a.md")?, "A 3\n");
    assert_eq!(text(&rendered, "raw.bin")?, "{{ not rendered }}\n");
    let file = rendered.files.get("docs/a.md").ok_or("docs/a.md")?;
    assert_eq!(file.ownership, Ownership::Managed);
    assert_eq!(file.layers, ["a"]);
    Ok(())
}

// Row 2: both managed: an error at layer resolution, unless the later declares `override`.
#[test]
fn two_managed_producers_are_an_error() -> Test {
    let a = layer("a", "", &[("x.txt", "from a\n")])?;
    let b = layer("b", "", &[("x.txt", "from b\n")])?;
    let error = render_all(&[a, b])
        .err()
        .ok_or("two managed producers must fail")?;
    let diagnostic = error.to_string();
    assert!(diagnostic.contains("x.txt"), "{diagnostic}");
    assert!(
        diagnostic.contains("`a`") && diagnostic.contains("`b`"),
        "{diagnostic}"
    );
    assert!(
        diagnostic.contains("override"),
        "the fix names `override`: {diagnostic}"
    );
    Ok(())
}

#[test]
fn the_error_of_two_managed_producers_has_its_code() -> Test {
    let a = layer("a", "", &[("x.txt", "from a\n")])?;
    let b = layer("b", "", &[("x.txt", "from b\n")])?;
    let answers = Answers::resolve(&[a.clone(), b.clone()], &BTreeMap::new(), &BTreeMap::new())?;
    let error = render(&[a, b], &answers).err().ok_or("must fail")?;
    assert_eq!(error.diagnostic.code, codes::MANAGED_CONFLICT);
    assert_eq!(codes::MANAGED_CONFLICT, "CBK-0404");
    Ok(())
}

#[test]
fn a_later_layer_with_override_wins_entirely() -> Test {
    let a = layer("a", "", &[("x.txt", "from a\n")])?;
    let b = layer(
        "b",
        "[files.\"x.txt\"]\noverride = true\n",
        &[("x.txt", "from b\n")],
    )?;
    let rendered = render_all(&[a, b])?;
    assert_eq!(text(&rendered, "x.txt")?, "from b\n");
    let file = rendered.files.get("x.txt").ok_or("x.txt")?;
    assert_eq!(file.layers, ["b"]);
    Ok(())
}

#[test]
fn override_on_the_earlier_layer_does_not_help() -> Test {
    let a = layer(
        "a",
        "[files.\"x.txt\"]\noverride = true\n",
        &[("x.txt", "from a\n")],
    )?;
    let b = layer("b", "", &[("x.txt", "from b\n")])?;
    assert!(render_all(&[a, b]).is_err());
    Ok(())
}

// The design speaks of `managed` only. Two `seeded` producers, or one of each, are refused too:
// the conservative reading, recorded in the Log of MIS-0006.
#[test]
fn two_seeded_producers_are_refused_as_well() -> Test {
    let manifest = "[files.\"x.txt\"]\nownership = \"seeded\"\n";
    let a = layer("a", manifest, &[("x.txt", "from a\n")])?;
    let b = layer("b", manifest, &[("x.txt", "from b\n")])?;
    let answers = Answers::resolve(&[a.clone(), b.clone()], &BTreeMap::new(), &BTreeMap::new())?;
    let error = render(&[a, b], &answers).err().ok_or("must fail")?;
    assert_eq!(error.diagnostic.code, codes::MANAGED_CONFLICT);
    Ok(())
}

// Row 3: `.gitignore`, `.gitattributes`, `.editorconfig`, `CODEOWNERS`: line-set merge.
#[test]
fn line_set_files_get_one_marked_block_per_layer_in_layer_order() -> Test {
    for path in [
        ".gitignore",
        ".gitattributes",
        ".editorconfig",
        "CODEOWNERS",
        ".github/CODEOWNERS",
    ] {
        let a = layer("a", "", &[(path, "one\ntwo\n")])?;
        let b = layer("b", "", &[(path, "three")])?;
        let rendered = render_all(&[a, b])?;
        assert_eq!(
            text(&rendered, path)?,
            "# >>> codebase:a\none\ntwo\n# <<< codebase:a\n\n# >>> codebase:b\nthree\n# <<< codebase:b\n",
            "{path}"
        );
        let file = rendered.files.get(path).ok_or("generated")?;
        assert_eq!(file.ownership, Ownership::Regions, "{path}");
        assert_eq!(file.layers, ["a", "b"], "{path}");
    }
    Ok(())
}

#[test]
fn the_blocks_follow_the_order_of_the_layers_not_their_names() -> Test {
    let z = layer("z", "", &[(".gitignore", "z\n")])?;
    let a = layer("a", "", &[(".gitignore", "a\n")])?;
    let rendered = render_all(&[z, a])?;
    assert_eq!(
        text(&rendered, ".gitignore")?,
        "# >>> codebase:z\nz\n# <<< codebase:z\n\n# >>> codebase:a\na\n# <<< codebase:a\n"
    );
    Ok(())
}

// Row 4: `AGENTS.md`: section merge, a marked region per layer.
#[test]
fn agents_md_gets_one_marked_region_per_layer() -> Test {
    let a = layer("a", "", &[("AGENTS.md", "## A\n\nrule a\n")])?;
    let b = layer("b", "", &[("AGENTS.md.j2", "## B\n\nrule {{ 1 + 1 }}\n")])?;
    let rendered = render_all(&[a, b])?;
    assert_eq!(
        text(&rendered, "AGENTS.md")?,
        "<!-- codebase:begin agents/a -->\n## A\n\nrule a\n<!-- codebase:end -->\n\n<!-- codebase:begin agents/b -->\n## B\n\nrule 2\n<!-- codebase:end -->\n"
    );
    let file = rendered.files.get("AGENTS.md").ok_or("AGENTS.md")?;
    assert_eq!(file.ownership, Ownership::Regions);
    Ok(())
}

#[test]
fn regions_written_by_other_tools_are_foreign_and_never_touched() {
    let existing = "# Notes\n\n<!-- other:begin x -->\nforeign text\n<!-- other:end -->\n\n<!-- codebase:begin agents/base -->\nold\n<!-- codebase:end -->\n";
    let regions = [
        Region::html("agents/base", "new base\n"),
        Region::html("agents/ts", "ts text\n"),
    ];
    assert_eq!(
        merge_regions(Some(existing), &regions),
        "# Notes\n\n<!-- other:begin x -->\nforeign text\n<!-- other:end -->\n\n<!-- codebase:begin agents/base -->\nnew base\n<!-- codebase:end -->\n\n<!-- codebase:begin agents/ts -->\nts text\n<!-- codebase:end -->\n"
    );
    // The same call twice changes nothing.
    let once = merge_regions(Some(existing), &regions);
    assert_eq!(merge_regions(Some(&once), &regions), once);
}

#[test]
fn line_set_blocks_merge_into_an_existing_file_the_same_way() {
    let existing = "target/\n\n# >>> codebase:a\nold\n# <<< codebase:a\n";
    let blocks = [Region::lineset("a", "new\n"), Region::lineset("b", "b\n")];
    assert_eq!(
        merge_regions(Some(existing), &blocks),
        "target/\n\n# >>> codebase:a\nnew\n# <<< codebase:a\n\n# >>> codebase:b\nb\n# <<< codebase:b\n"
    );
}

// Row 5: co-owned JSON and TOML: structured patch, never a text template of a native manifest.
const CARGO_BASE: &str = "# The workspace.\n[workspace]\nmembers = [\"crates/*\"] # all crates\n\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n";

#[test]
fn a_toml_patch_adds_keys_and_keeps_comments_and_order() -> Test {
    let base = layer("base", "", &[("Cargo.toml", CARGO_BASE)])?;
    let rust = layer(
        "rust",
        "[files.\"Cargo.toml\"]\nownership = \"patch\"\npatch = { toml_path = \"workspace.lints.clippy\", merge = \"deep\" }\n",
        &[(
            "Cargo.toml.j2",
            "[workspace.lints.clippy]\nunwrap_used = \"{{ 'deny' }}\"\n",
        )],
    )?;
    let rendered = render_all(&[base, rust])?;
    assert_eq!(
        text(&rendered, "Cargo.toml")?,
        "# The workspace.\n[workspace]\nmembers = [\"crates/*\"] # all crates\n\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n\n[workspace.lints.clippy]\nunwrap_used = \"deny\"\n"
    );
    let file = rendered.files.get("Cargo.toml").ok_or("Cargo.toml")?;
    assert_eq!(
        file.ownership,
        Ownership::Managed,
        "the producer's ownership stays"
    );
    assert_eq!(file.patches.len(), 1);
    assert_eq!(file.patches.first().map(|p| p.layer.as_str()), Some("rust"));
    assert_eq!(
        file.patches.first().map(|p| p.key.as_str()),
        Some("workspace.lints.clippy")
    );
    Ok(())
}

#[test]
fn a_deep_toml_patch_merges_into_an_existing_table_and_replaces_scalars() -> Test {
    let base = layer(
        "base",
        "",
        &[(
            "Cargo.toml",
            "[workspace.lints.clippy]\nunwrap_used = \"warn\" # relaxed\nexpect_used = \"warn\"\n",
        )],
    )?;
    let rust = layer(
        "rust",
        "[files.\"Cargo.toml\"]\nownership = \"patch\"\npatch = { toml_path = \"workspace.lints.clippy\" }\n",
        &[(
            "Cargo.toml",
            "[workspace.lints.clippy]\nunwrap_used = \"deny\"\npanic = \"deny\"\n",
        )],
    )?;
    let rendered = render_all(&[base, rust])?;
    assert_eq!(
        text(&rendered, "Cargo.toml")?,
        "[workspace.lints.clippy]\nunwrap_used = \"deny\" # relaxed\nexpect_used = \"warn\"\npanic = \"deny\"\n"
    );
    Ok(())
}

#[test]
fn a_replace_patch_replaces_the_whole_subtree() -> Test {
    let base = layer(
        "base",
        "",
        &[(
            "Cargo.toml",
            "[workspace.lints.clippy]\nexpect_used = \"warn\"\nunwrap_used = \"warn\"\n",
        )],
    )?;
    let rust = layer(
        "rust",
        "[files.\"Cargo.toml\"]\nownership = \"patch\"\npatch = { toml_path = \"workspace.lints.clippy\", merge = \"replace\" }\n",
        &[(
            "Cargo.toml",
            "[workspace.lints.clippy]\nunwrap_used = \"deny\"\n",
        )],
    )?;
    let rendered = render_all(&[base, rust])?;
    assert_eq!(
        text(&rendered, "Cargo.toml")?,
        "[workspace.lints.clippy]\nunwrap_used = \"deny\"\n"
    );
    Ok(())
}

#[test]
fn a_json_patch_merges_into_package_json() -> Test {
    let base = layer(
        "base",
        "",
        &[(
            "package.json",
            "{\n  \"name\": \"demo\",\n  \"scripts\": {\n    \"build\": \"tsc\"\n  }\n}\n",
        )],
    )?;
    let ts = layer(
        "ts",
        "[files.\"package.json\"]\nownership = \"patch\"\npatch = { json_path = \"scripts\", merge = \"deep\" }\n",
        &[(
            "package.json",
            "{ \"scripts\": { \"check\": \"codebase check\" } }\n",
        )],
    )?;
    let rendered = render_all(&[base, ts])?;
    assert_eq!(
        text(&rendered, "package.json")?,
        "{\n  \"name\": \"demo\",\n  \"scripts\": {\n    \"build\": \"tsc\",\n    \"check\": \"codebase check\"\n  }\n}\n"
    );
    Ok(())
}

#[test]
fn a_patch_with_no_earlier_producer_creates_the_file_with_its_keys_only() -> Test {
    let ts = layer(
        "ts",
        "[files.\"package.json\"]\nownership = \"patch\"\npatch = { json_path = \"scripts\", merge = \"deep\" }\n",
        &[(
            "package.json",
            "{ \"name\": \"not owned\", \"scripts\": { \"check\": \"codebase check\" } }\n",
        )],
    )?;
    let rendered = render_all(&[ts])?;
    let file = rendered.files.get("package.json").ok_or("package.json")?;
    assert_eq!(file.ownership, Ownership::Patch);
    let content = text(&rendered, "package.json")?;
    assert!(content.contains("codebase check"), "{content}");
    assert!(
        !content.contains("not owned"),
        "only the patched key is taken: {content}"
    );
    Ok(())
}

#[test]
fn a_patch_declaration_without_a_path_is_refused() -> Test {
    let result = layer(
        "ts",
        "[files.\"x.json\"]\nownership = \"patch\"\n",
        &[("x.json", "{}\n")],
    );
    let error = result.err().ok_or("a patch needs its path")?;
    assert!(error.to_string().contains("patch"), "{error}");
    Ok(())
}

// Row 6: directories are a union.
#[test]
fn directories_are_the_union_of_what_the_layers_put_in_them() -> Test {
    let a = layer("a", "", &[("docs/a.md", "a\n"), ("docs/deep/x.md", "x\n")])?;
    let b = layer("b", "", &[("docs/b.md", "b\n"), ("docs/deep/y.md", "y\n")])?;
    let rendered = render_all(&[a, b])?;
    let paths: Vec<&str> = rendered.files.keys().map(String::as_str).collect();
    assert_eq!(
        paths,
        ["docs/a.md", "docs/b.md", "docs/deep/x.md", "docs/deep/y.md"]
    );
    Ok(())
}

// `when` and the other declarations.
#[test]
fn a_file_whose_when_is_false_is_not_generated() -> Test {
    let a = layer(
        "a",
        "[[question]]\nid = \"ci\"\ntype = \"choice\"\nchoices = [\"github\", \"none\"]\ndefault = \"none\"\n\n[files.\"ci.yml\"]\nwhen = \"ci == 'github'\"\n",
        &[("ci.yml", "on: push\n"), ("always.txt", "x\n")],
    )?;
    let none = render_all(std::slice::from_ref(&a))?;
    assert!(!none.files.contains_key("ci.yml"));
    assert!(none.files.contains_key("always.txt"));
    let answers = Answers::resolve(
        std::slice::from_ref(&a),
        &BTreeMap::from([("ci".to_owned(), "github".to_owned())]),
        &BTreeMap::new(),
    )?;
    let github = render(&[a], &answers)?;
    assert!(github.files.contains_key("ci.yml"));
    Ok(())
}

#[test]
fn a_file_that_is_declared_but_not_in_the_layer_is_refused() {
    let result = layer(
        "a",
        "[files.\"ghost.txt\"]\nownership = \"seeded\"\n",
        &[("x.txt", "x\n")],
    );
    assert!(result.is_err());
}

// Layer pinning (design/04 section 6, DEC-0015): the tree hash decides, a moved tag is refused.
fn locked() -> LockedLayer {
    LockedLayer {
        name: "base".to_owned(),
        version: "1.0.0".to_owned(),
        source: "gh:acme/policy//layers/base@v1".to_owned(),
        tag: Some("v1".to_owned()),
        commit: Some("c1".to_owned()),
        tree: "t1".to_owned(),
    }
}

fn pin(commit: &str, tree: &str) -> Pin {
    Pin {
        tag: Some("v1".to_owned()),
        commit: Some(commit.to_owned()),
        tree: tree.to_owned(),
    }
}

#[test]
fn a_tag_that_still_points_at_the_same_tree_is_fine() -> Test {
    assert_eq!(
        verify_pin(&locked(), &pin("c1", "t1"), false)?,
        Verdict::Unchanged
    );
    // The tag moved to another commit, but the tree of the layer did not change.
    assert_eq!(
        verify_pin(&locked(), &pin("c2", "t1"), false)?,
        Verdict::Unchanged
    );
    Ok(())
}

#[test]
fn a_moved_tag_is_refused_unless_it_is_accepted() -> Test {
    let error = verify_pin(&locked(), &pin("c2", "t2"), false)
        .err()
        .ok_or("a moved tag must be refused")?;
    assert_eq!(error.diagnostic.code, codes::MOVED_TAG);
    assert_eq!(codes::MOVED_TAG, "CBK-0406");
    let text = error.to_string();
    assert!(text.contains("v1") && text.contains("base"), "{text}");
    assert!(
        error.diagnostic.fix.contains("--accept-moved-tag"),
        "{}",
        error.diagnostic.fix
    );
    assert_eq!(
        verify_pin(&locked(), &pin("c2", "t2"), true)?,
        Verdict::Moved
    );
    Ok(())
}
