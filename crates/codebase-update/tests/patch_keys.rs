//! MIS-0043: `codebase update` and a file patched under several keys. A new version of a layer
//! patches keys the old one did not (`ecosystems`, `tasks`, `workflows` of `codebase.toml`):
//! each key is merged three-way, and a table the owner wrote under a newly patched key, which
//! the old render did not have, is the owner's and is kept whole (no conflict, reported in
//! `kept_keys`). Every text below was written by hand.

use codebase_template::{Ownership, PatchFormat, PatchRecord};
use codebase_update::{
    ConflictStyle, Content, Entry, FileInputs, KeyConflict, Outcome, OutcomeKind, Reason,
    UpdateOptions, merge_file,
};

fn entry(ownership: Ownership, content: &str, keys: &[&str]) -> Entry {
    Entry {
        content: content.as_bytes().to_vec(),
        ownership,
        layers: vec!["base".to_owned()],
        patches: keys
            .iter()
            .map(|key| PatchRecord {
                layer: "rust".to_owned(),
                key: (*key).to_owned(),
                format: PatchFormat::Toml,
            })
            .collect(),
    }
}

fn merge(old: &Entry, new: &Entry, w: &str) -> Outcome {
    merge_file(
        &FileInputs {
            path: "codebase.toml",
            ownership: Ownership::Seeded,
            old: Some(old),
            new: Some(new),
            working: Some(w.as_bytes()),
            two_way: None,
            kept: &[],
        },
        &UpdateOptions {
            style: ConflictStyle::Markers,
            yours_label: "yours",
            upstream_label: "upstream",
        },
    )
}

fn written(outcome: &Outcome) -> Result<String, Box<dyn std::error::Error>> {
    match &outcome.content {
        Content::Write(bytes) => Ok(String::from_utf8(bytes.clone())?),
        Content::Leave => Err("the file was left as it is".into()),
        other => Err(format!("unexpected content {other:?}").into()),
    }
}

/// What rust 1.0.0 rendered: the seeded contract of `base` with the `kinds` of `rust`.
const O: &str = concat!(
    "schema = 1\nname = \"demo\"\n\n",
    "[kinds.repository]\npaths = [\".\"]\n\n",
    "[kinds.crate]\npaths = [\"crates/*\"]\n",
);

/// What rust 1.1.0 renders: the same, and three more keys.
const N: &str = concat!(
    "schema = 1\nname = \"demo\"\n\n",
    "[kinds.repository]\npaths = [\".\"]\n\n",
    "[kinds.crate]\npaths = [\"crates/*\"]\n\n",
    "[ecosystems.cargo]\nprojects = \"members\"\nexact_versions = \"all\"\n\n",
    "[tasks.fmt]\nfor = \"kind:crate\"\nrun = \"cargo fmt --check\"\n\n",
    "[workflows.check]\nsteps = [\"codebase:check\", \"fmt\"]\n",
);

const OLD_KEYS: &[&str] = &["kinds"];
const NEW_KEYS: &[&str] = &["kinds", "ecosystems", "tasks", "workflows"];

fn parsed(text: &str) -> Result<toml::Table, Box<dyn std::error::Error>> {
    Ok(text.parse::<toml::Table>()?)
}

fn at<'a>(table: &'a toml::Table, path: &[&str]) -> Option<&'a toml::Value> {
    let (first, rest) = path.split_first()?;
    let mut value = table.get(*first)?;
    for key in rest {
        value = value.get(*key)?;
    }
    Some(value)
}

#[test]
fn the_new_keys_of_a_patch_reach_a_file_the_owner_kept_apart_from_them()
-> Result<(), Box<dyn std::error::Error>> {
    let old = entry(Ownership::Seeded, O, OLD_KEYS);
    let new = entry(Ownership::Seeded, N, NEW_KEYS);
    let w = [
        O,
        "\n# Mine.\n[tasks.build]\nfor = \"kind:crate\"\nrun = \"cargo build\"\n",
    ]
    .concat();
    let outcome = merge(&old, &new, &w);
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert!(outcome.conflict.is_none(), "{:?}", outcome.conflict);
    assert!(outcome.kept_keys.is_empty(), "{:?}", outcome.kept_keys);
    let text = written(&outcome)?;
    assert!(
        text.contains("# Mine.\n[tasks.build]\nfor = \"kind:crate\"\nrun = \"cargo build\"\n"),
        "the owner's lines stay as written: {text}"
    );
    let table = parsed(&text)?;
    assert_eq!(
        at(&table, &["ecosystems", "cargo", "projects"]).and_then(toml::Value::as_str),
        Some("members")
    );
    assert_eq!(
        at(&table, &["ecosystems", "cargo", "exact_versions"]).and_then(toml::Value::as_str),
        Some("all")
    );
    assert_eq!(
        at(&table, &["tasks", "fmt", "run"]).and_then(toml::Value::as_str),
        Some("cargo fmt --check")
    );
    assert_eq!(
        at(&table, &["tasks", "build", "run"]).and_then(toml::Value::as_str),
        Some("cargo build")
    );
    assert!(at(&table, &["workflows", "check", "steps"]).is_some());
    Ok(())
}

// The check that guards the change: on the code before MIS-0043 the owner's
// `[ecosystems.cargo]` and `[tasks.fmt]` get `exact_versions` added and conflict on
// `projects` and `run`.
#[test]
fn a_table_the_owner_wrote_under_a_newly_patched_key_is_kept_whole()
-> Result<(), Box<dyn std::error::Error>> {
    let old = entry(Ownership::Seeded, O, OLD_KEYS);
    let new = entry(Ownership::Seeded, N, NEW_KEYS);
    let w = [
        O,
        "\n[ecosystems.cargo]\nprojects = \"workspace\"\n\n",
        "[tasks.fmt]\nfor = \"kind:crate\"\nrun = \"cargo fmt\"\n",
    ]
    .concat();
    let outcome = merge(&old, &new, &w);
    assert!(outcome.conflict.is_none(), "{:?}", outcome.conflict);
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert_eq!(
        outcome.kept_keys,
        ["ecosystems.cargo".to_owned(), "tasks.fmt".to_owned()]
    );
    let text = written(&outcome)?;
    assert!(text.starts_with(&w), "the owner's file is a prefix: {text}");
    let table = parsed(&text)?;
    assert_eq!(
        at(&table, &["ecosystems", "cargo"]),
        Some(&toml::Value::Table(parsed("projects = \"workspace\"\n")?)),
        "nothing is added to the owner's table"
    );
    assert_eq!(
        at(&table, &["tasks", "fmt", "run"]).and_then(toml::Value::as_str),
        Some("cargo fmt")
    );
    assert!(
        at(&table, &["workflows", "check", "steps"]).is_some(),
        "the key the owner did not write still comes"
    );
    Ok(())
}

#[test]
fn a_table_the_owner_wrote_as_the_layer_does_is_not_reported()
-> Result<(), Box<dyn std::error::Error>> {
    let old = entry(Ownership::Seeded, O, OLD_KEYS);
    let new = entry(Ownership::Seeded, N, NEW_KEYS);
    let w = [
        O,
        "\n[ecosystems.cargo]\nprojects = \"members\"\nexact_versions = \"all\"\n",
    ]
    .concat();
    let outcome = merge(&old, &new, &w);
    assert!(outcome.conflict.is_none(), "{:?}", outcome.conflict);
    assert!(outcome.kept_keys.is_empty(), "{:?}", outcome.kept_keys);
    Ok(())
}

#[test]
fn a_value_both_sides_created_differently_is_still_a_conflict()
-> Result<(), Box<dyn std::error::Error>> {
    let o = "[tools.fmt]\nindent = 2\n";
    let w = "[tools.fmt]\nindent = 2\nwidth = 120\n";
    let n = "[tools.fmt]\nindent = 2\nwidth = 100\n";
    let old = entry(Ownership::Patch, o, &["tools"]);
    let new = entry(Ownership::Patch, n, &["tools"]);
    let outcome = merge_file(
        &FileInputs {
            path: "f.toml",
            ownership: Ownership::Patch,
            old: Some(&old),
            new: Some(&new),
            working: Some(w.as_bytes()),
            two_way: None,
            kept: &[],
        },
        &UpdateOptions {
            style: ConflictStyle::Markers,
            yours_label: "yours",
            upstream_label: "upstream",
        },
    );
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(
        outcome.conflict.map(|c| c.keys),
        Some(vec![KeyConflict {
            key: "tools.fmt.width".to_owned(),
            yours: Some("120".to_owned()),
            theirs: Some("100".to_owned()),
        }])
    );
    Ok(())
}

// ----- MIS-0047: a table kept as the owner's is remembered -----

fn merge_kept(
    ownership: Ownership,
    (old, new): (&Entry, &Entry),
    w: &str,
    kept: &[String],
) -> Outcome {
    merge_file(
        &FileInputs {
            path: "codebase.toml",
            ownership,
            old: Some(old),
            new: Some(new),
            working: Some(w.as_bytes()),
            two_way: None,
            kept,
        },
        &UpdateOptions {
            style: ConflictStyle::Markers,
            yours_label: "yours",
            upstream_label: "upstream",
        },
    )
}

/// The owner's fmt, as the first update left it.
const OWN_FMT: &str = "[tasks.fmt]\nfor = \"kind:crate\"\nrun = \"cargo fmt\"\n";

/// The working tree after the update to rust 1.1.0 that kept the owner's `[tasks.fmt]`.
fn kept_tree() -> String {
    N.replace(
        "[tasks.fmt]\nfor = \"kind:crate\"\nrun = \"cargo fmt --check\"\n",
        OWN_FMT,
    )
}

/// A later release that changes the layer's fmt.
fn next_release() -> String {
    N.replace(
        "run = \"cargo fmt --check\"",
        "run = \"cargo fmt --check --all\"",
    )
}

#[test]
fn the_first_update_says_which_tables_to_remember() {
    let old = entry(Ownership::Seeded, O, OLD_KEYS);
    let new = entry(Ownership::Seeded, N, NEW_KEYS);
    let w = [O, "\n", OWN_FMT, "\n[tasks.lint]\nrun = \"x\"\n"].concat();
    let outcome = merge_kept(Ownership::Seeded, (&old, &new), &w, &[]);
    assert_eq!(outcome.kept_keys, ["tasks.fmt".to_owned()]);
    // `tasks.lint` is the owner's too, but no layer writes it: nothing to remember.
    assert_eq!(outcome.owned_tables, Some(vec!["tasks.fmt".to_owned()]));
}

// The check that guards O4 of the MIS-0043 review: without the record, the next release that
// changes the layer's fmt is a conflict on a key the owner never wrote.
#[test]
fn without_the_record_the_next_release_conflicts_on_the_kept_table() {
    let old = entry(Ownership::Seeded, N, NEW_KEYS);
    let new = entry(Ownership::Seeded, &next_release(), NEW_KEYS);
    let outcome = merge_kept(Ownership::Seeded, (&old, &new), &kept_tree(), &[]);
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
}

#[test]
fn a_recorded_table_stays_the_owners_at_the_next_release_and_is_said_again() {
    let kept = ["tasks.fmt".to_owned()];
    for ownership in [Ownership::Seeded, Ownership::Patch] {
        let old = entry(ownership, N, NEW_KEYS);
        let new = entry(ownership, &next_release(), NEW_KEYS);
        let outcome = merge_kept(ownership, (&old, &new), &kept_tree(), &kept);
        assert!(outcome.conflict.is_none(), "{:?}", outcome.conflict);
        assert_eq!(outcome.kind, OutcomeKind::Kept, "{ownership:?}");
        // Upstream changed the file (only under the kept table): not `unchanged upstream` (F2).
        assert_ne!(outcome.reason, Reason::UpstreamUnchanged, "{ownership:?}");
        assert_eq!(outcome.reason, Reason::KeptTables, "{ownership:?}");
        assert_eq!(outcome.content, Content::Leave);
        assert_eq!(outcome.kept_keys, kept);
        assert_eq!(outcome.owned_tables, Some(kept.to_vec()));
    }
}

#[test]
fn a_recorded_table_the_owner_deleted_gets_the_layers_back_even_when_upstream_is_unchanged()
-> Result<(), Box<dyn std::error::Error>> {
    let release = next_release();
    let w = kept_tree().replace(OWN_FMT, "");
    let kept = ["tasks.fmt".to_owned()];
    for ownership in [Ownership::Seeded, Ownership::Patch] {
        let old = entry(ownership, &release, NEW_KEYS);
        let new = entry(ownership, &release, NEW_KEYS);
        let outcome = merge_kept(ownership, (&old, &new), &w, &kept);
        assert!(outcome.conflict.is_none(), "{:?}", outcome.conflict);
        assert_eq!(outcome.kind, OutcomeKind::Merged, "{ownership:?}");
        assert!(outcome.kept_keys.is_empty(), "{:?}", outcome.kept_keys);
        assert_eq!(outcome.owned_tables, Some(Vec::new()), "forgotten");
        let table = parsed(&written(&outcome)?)?;
        assert_eq!(
            at(&table, &["tasks", "fmt", "run"]).and_then(toml::Value::as_str),
            Some("cargo fmt --check --all")
        );
    }
    // Without the record, the deletion is the owner's and stays, as for any key the layers
    // wrote.
    let old = entry(Ownership::Patch, &release, NEW_KEYS);
    let new = entry(Ownership::Patch, &release, NEW_KEYS);
    let outcome = merge_kept(Ownership::Patch, (&old, &new), &w, &[]);
    assert_eq!(outcome.kind, OutcomeKind::Kept);
    assert_eq!(outcome.owned_tables, None);
    Ok(())
}

#[test]
fn a_recorded_table_the_owner_made_equal_to_the_layers_stays_recorded() {
    let old = entry(Ownership::Seeded, N, NEW_KEYS);
    let new = entry(Ownership::Seeded, N, NEW_KEYS);
    let kept = ["tasks.fmt".to_owned()];
    let outcome = merge_kept(Ownership::Seeded, (&old, &new), N, &kept);
    assert!(outcome.conflict.is_none(), "{:?}", outcome.conflict);
    assert!(outcome.kept_keys.is_empty(), "{:?}", outcome.kept_keys);
    assert_eq!(outcome.owned_tables, Some(kept.to_vec()));
}
