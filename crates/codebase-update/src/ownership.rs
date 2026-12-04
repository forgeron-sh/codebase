//! The merge per ownership mode (design/04 sections 5.2, 5.4 and 7, DEC-0014, DEC-0048).
//!
//! [`merge_file`] decides what happens to one path from the three versions and the ownership,
//! [`merge_update`] does it for every path of a [`Plan`]. Both are pure: nothing is written,
//! the caller applies the [`Outcome`]s (MIS-0012).
//!
//! - `managed`: the three-way text merge of the whole file.
//! - `regions`: the text outside the regions is the working tree's, each region is merged on
//!   its own body.
//! - `seeded`: created once, then the user's; only the keys that layers patch into it are
//!   merged.
//! - `patch`: the keys that layers patch are merged one by one, the rest of the file is the
//!   working tree's.

use codebase_model::contract::Diagnostic;
use codebase_template::{
    AnswersFile, Ownership, PatchFormat, TemplateError, codes, merge_keys_kept, sha256_hex,
};

use crate::Result;
use crate::merge::{ConflictStyle, FileMerge, MergeOptions, three_way};
use crate::outcome::{Conflict, ConflictKind, Content, Outcome, OutcomeKind, Reason, Side, Sides};
use crate::plan::{Action, Plan, WorkingTree, classify};
use crate::regions;
use crate::render::{Base, Entry, Rendering};

/// How to merge, and what to call the sides.
#[derive(Clone, Copy, Debug)]
pub struct UpdateOptions<'a> {
    pub style: ConflictStyle,
    /// The label after `<<<<<<<`.
    pub yours_label: &'a str,
    /// The label after `>>>>>>>`.
    pub upstream_label: &'a str,
}

/// A base that was not reproduced (`CBK-0412`): the file is compared with its recorded hash.
#[derive(Clone, Copy, Debug)]
pub struct TwoWay<'a> {
    /// The hash recorded when the repository was made or last updated.
    pub recorded: Option<&'a str>,
    pub diagnostic: Option<&'a Diagnostic>,
}

/// One path: the old and the new render, the working tree.
#[derive(Clone, Copy, Debug)]
pub struct FileInputs<'a> {
    pub path: &'a str,
    /// The ownership the plan gives the path.
    pub ownership: Ownership,
    pub old: Option<&'a Entry>,
    pub new: Option<&'a Entry>,
    pub working: Option<&'a [u8]>,
    /// Set when the old version cannot be trusted as a base.
    pub two_way: Option<TwoWay<'a>>,
    /// The tables under a patched key that an earlier update kept as the owner's
    /// (`.codebase/answers.toml`, MIS-0047).
    pub kept: &'a [String],
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(bytes))
}

/// `Leave` when the file already holds these bytes.
fn write_or_leave(bytes: &[u8], working: Option<&[u8]>) -> Content {
    if working == Some(bytes) {
        Content::Leave
    } else {
        Content::Write(bytes.to_vec())
    }
}

struct Context<'a> {
    inputs: &'a FileInputs<'a>,
    options: &'a UpdateOptions<'a>,
    o: Option<&'a [u8]>,
    w: Option<&'a [u8]>,
    n: Option<&'a [u8]>,
}

impl Context<'_> {
    fn outcome(&self, kind: OutcomeKind, reason: Reason, content: Content) -> Outcome {
        Outcome {
            path: self.inputs.path.to_owned(),
            ownership: self.inputs.ownership,
            kind,
            reason,
            content,
            conflict: None,
            kept_keys: Vec::new(),
            owned_tables: None,
            diagnostics: Vec::new(),
        }
    }

    fn resolved(&self) -> Option<Side> {
        match self.options.style {
            ConflictStyle::Ours => Some(Side::Ours),
            ConflictStyle::Theirs => Some(Side::Theirs),
            ConflictStyle::Markers | ConflictStyle::Rej => None,
        }
    }

    fn sides(&self) -> Sides {
        Sides {
            yours: self.w.map(<[u8]>::to_vec),
            theirs: self.n.map(<[u8]>::to_vec),
        }
    }

    fn conflict(&self, kind: ConflictKind, content: Content) -> Outcome {
        let mut outcome = self.outcome(OutcomeKind::Conflict, Reason::Conflict, content);
        outcome.conflict = Some(Conflict {
            kind,
            lines: Vec::new(),
            keys: Vec::new(),
            regions: Vec::new(),
            resolved: self.resolved(),
            sides: None,
            rejected: None,
        });
        outcome
    }

    /// A conflict of a whole file: `ours` and `theirs` take a side, the other styles leave the
    /// file as it is and hand both versions to the caller.
    fn file_conflict(&self, kind: ConflictKind) -> Outcome {
        let content = match self.options.style {
            ConflictStyle::Markers | ConflictStyle::Rej | ConflictStyle::Ours => Content::Leave,
            ConflictStyle::Theirs => match (self.n, self.w) {
                (Some(theirs), working) => write_or_leave(theirs, working),
                (None, Some(_)) => Content::Remove,
                (None, None) => Content::Leave,
            },
        };
        let mut outcome = self.conflict(kind, content);
        if let Some(conflict) = outcome.conflict.as_mut() {
            conflict.sides = Some(self.sides());
        }
        outcome
    }

    fn merge_options(&self) -> MergeOptions<'_> {
        MergeOptions {
            style: self.options.style,
            yours_label: self.options.yours_label,
            upstream_label: self.options.upstream_label,
            path: self.inputs.path,
        }
    }

    /// The three-way text merge of the whole file.
    fn text(&self, base: Option<&[u8]>, add: bool) -> Outcome {
        match three_way(base, self.w, self.n, &self.merge_options()) {
            FileMerge::Clean(Some(bytes)) => {
                if Some(bytes.as_slice()) == self.w {
                    self.outcome(OutcomeKind::Unchanged, Reason::SameChange, Content::Leave)
                } else {
                    self.outcome(
                        OutcomeKind::Merged,
                        Reason::LocalAndUpstream,
                        Content::Write(bytes),
                    )
                }
            }
            FileMerge::Clean(None) => self.outcome(
                OutcomeKind::Deleted,
                Reason::NoLocalChanges,
                Content::Remove,
            ),
            FileMerge::Conflicted(merged) => {
                let kind = if add {
                    ConflictKind::Add
                } else {
                    ConflictKind::Lines
                };
                let content = write_or_leave(merged.text.as_bytes(), self.w);
                let mut outcome = self.conflict(kind, content);
                if let Some(conflict) = outcome.conflict.as_mut() {
                    conflict.lines = merged.conflicts;
                    conflict.rejected = merged.rejected;
                    conflict.sides = Some(self.sides());
                }
                outcome
            }
            FileMerge::Binary => self.file_conflict(ConflictKind::Binary),
            FileMerge::DeletedUpstream => self.file_conflict(ConflictKind::DeletedUpstream),
            FileMerge::DeletedLocally => self.file_conflict(ConflictKind::DeletedLocally),
        }
    }

    /// The merge of a `regions` file.
    fn regions(&self, base: Option<&[u8]>) -> Outcome {
        let texts = (
            base.map_or(Some(""), |bytes| text_of(bytes)),
            self.w.and_then(text_of),
            self.n.and_then(text_of),
        );
        let (Some(o), Some(w), Some(n)) = texts else {
            return self.file_conflict(ConflictKind::Binary);
        };
        let merged = regions::merge(self.inputs.path, o, w, n, self.options);
        let content = write_or_leave(merged.text.as_bytes(), self.w);
        let Some((kind, _)) = merged.problems.first().cloned() else {
            return if content == Content::Leave {
                self.outcome(OutcomeKind::Kept, Reason::UpstreamUnchanged, content)
            } else {
                self.outcome(OutcomeKind::Merged, Reason::LocalAndUpstream, content)
            };
        };
        let mut outcome = self.conflict(kind, content);
        if let Some(conflict) = outcome.conflict.as_mut() {
            conflict.lines = merged.lines;
            conflict.rejected = merged.rejected;
            for (_, id) in &merged.problems {
                if !conflict.regions.contains(id) {
                    conflict.regions.push(id.clone());
                }
            }
        }
        outcome
    }

    /// The per key merge of the patches of a `patch` or a `seeded` file.
    fn patches(&self) -> Outcome {
        let mut keys: Vec<String> = Vec::new();
        let mut format = PatchFormat::Toml;
        let mut found = false;
        for entry in [self.inputs.new, self.inputs.old].into_iter().flatten() {
            for patch in &entry.patches {
                if !found {
                    format = patch.format;
                    found = true;
                }
                if !keys.contains(&patch.key) {
                    keys.push(patch.key.clone());
                }
            }
        }
        let texts = (
            self.o.map_or(Some(None), |bytes| text_of(bytes).map(Some)),
            self.w.and_then(text_of),
            self.n.map_or(Some(None), |bytes| text_of(bytes).map(Some)),
        );
        let (Some(o), Some(w), Some(n)) = texts else {
            return self.file_conflict(ConflictKind::Unreadable);
        };
        let take_theirs = self.options.style == ConflictStyle::Theirs;
        let Ok(merged) = merge_keys_kept(
            self.inputs.path,
            format,
            &keys,
            (o, w, n),
            self.inputs.kept,
            take_theirs,
        ) else {
            return self.file_conflict(ConflictKind::Unreadable);
        };
        let content = write_or_leave(merged.text.as_bytes(), self.w);
        let mut outcome = if merged.conflicts.is_empty() {
            if content == Content::Leave {
                // Upstream did change the file when the only thing left out is a table kept
                // as the owner's: that is not `unchanged upstream` (F2 of the MIS-0047 review).
                let reason = if self.o != self.n && !merged.kept.is_empty() {
                    Reason::KeptTables
                } else {
                    Reason::UpstreamUnchanged
                };
                self.outcome(OutcomeKind::Kept, reason, content)
            } else {
                self.outcome(OutcomeKind::Merged, Reason::LocalAndUpstream, content)
            }
        } else {
            let mut outcome = self.conflict(ConflictKind::Keys, content);
            if let Some(conflict) = outcome.conflict.as_mut() {
                conflict.keys = merged.conflicts;
            }
            outcome
        };
        outcome.kept_keys = merged.kept;
        outcome.owned_tables = Some(merged.owned);
        outcome
    }

    /// Tables are recorded as the owner's in this file, and both the working tree and the new
    /// version have it: the keys are merged even when upstream did not change the file, so
    /// that a table the owner deleted gets the layer's back (MIS-0047).
    fn has_kept_tables(&self) -> bool {
        !self.inputs.kept.is_empty() && self.w.is_some() && self.n.is_some() && self.has_patches()
    }

    fn has_patches(&self) -> bool {
        [self.inputs.old, self.inputs.new]
            .into_iter()
            .flatten()
            .any(|entry| !entry.patches.is_empty())
    }

    fn seeded(&self) -> Outcome {
        if self.o.is_none()
            && self.w.is_none()
            && let Some(n) = self.n
        {
            return self.outcome(
                OutcomeKind::Created,
                Reason::Seeded,
                Content::Write(n.to_vec()),
            );
        }
        if (self.has_patches() && self.w.is_some() && self.n.is_some() && self.o != self.n)
            || self.has_kept_tables()
        {
            return self.patches();
        }
        self.outcome(OutcomeKind::Kept, Reason::Seeded, Content::Leave)
    }

    /// The base was not reproduced: the file is compared with the hash recorded for it.
    fn two_way(&self, two_way: &TwoWay<'_>) -> Outcome {
        let mut outcome = if self.w == self.n {
            let reason = if self.w == self.o {
                Reason::UpToDate
            } else {
                Reason::SameChange
            };
            self.outcome(OutcomeKind::Unchanged, reason, Content::Leave)
        } else if self.w.is_none() && two_way.recorded.is_none() {
            let content = self
                .n
                .map_or(Content::Leave, |n| Content::Write(n.to_vec()));
            self.outcome(OutcomeKind::Created, Reason::NewUpstream, content)
        } else if self
            .w
            .is_some_and(|w| two_way.recorded == Some(sha(w).as_str()))
        {
            match self.n {
                Some(n) => self.outcome(
                    OutcomeKind::Updated,
                    Reason::TwoWay,
                    Content::Write(n.to_vec()),
                ),
                None => self.outcome(OutcomeKind::Deleted, Reason::TwoWay, Content::Remove),
            }
        } else {
            self.file_conflict(ConflictKind::NoBase)
        };
        outcome.diagnostics.extend(two_way.diagnostic.cloned());
        outcome
    }

    fn by_action(&self, action: Action) -> Outcome {
        let ownership = self.inputs.ownership;
        match action {
            Action::Unchanged | Action::TwoWay => {
                self.outcome(OutcomeKind::Unchanged, Reason::UpToDate, Content::Leave)
            }
            Action::Create => self.outcome(
                OutcomeKind::Created,
                Reason::NewUpstream,
                self.n
                    .map_or(Content::Leave, |n| Content::Write(n.to_vec())),
            ),
            Action::Update => self.outcome(
                OutcomeKind::Updated,
                Reason::NoLocalChanges,
                self.n
                    .map_or(Content::Leave, |n| Content::Write(n.to_vec())),
            ),
            Action::Keep => {
                let reason = if self.w.is_none() {
                    Reason::DeletedLocally
                } else if self.o.is_none() {
                    Reason::NotGenerated
                } else {
                    Reason::UpstreamUnchanged
                };
                self.outcome(OutcomeKind::Kept, reason, Content::Leave)
            }
            Action::Same => {
                self.outcome(OutcomeKind::Unchanged, Reason::SameChange, Content::Leave)
            }
            Action::Delete => self.outcome(
                OutcomeKind::Deleted,
                Reason::NoLocalChanges,
                Content::Remove,
            ),
            Action::Merge => match ownership {
                Ownership::Managed | Ownership::Seeded => self.text(self.o, false),
                Ownership::Regions => self.regions(self.o),
                Ownership::Patch => self.patches(),
            },
            Action::ConflictAdd => match ownership {
                Ownership::Patch => self.patches(),
                Ownership::Managed | Ownership::Regions | Ownership::Seeded => {
                    self.text(None, true)
                }
            },
            Action::ConflictDelete => match ownership {
                Ownership::Patch => self.patches(),
                Ownership::Managed | Ownership::Regions | Ownership::Seeded => {
                    self.file_conflict(ConflictKind::DeletedUpstream)
                }
            },
            Action::ConflictModifyDeleted => self.file_conflict(ConflictKind::DeletedLocally),
        }
    }
}

fn text_of(bytes: &[u8]) -> Option<&str> {
    if bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// What happens to one path, and the new content (design/04 section 5.2).
#[must_use]
pub fn merge_file(inputs: &FileInputs<'_>, options: &UpdateOptions<'_>) -> Outcome {
    let context = Context {
        inputs,
        options,
        o: inputs.old.map(|entry| entry.content.as_slice()),
        w: inputs.working,
        n: inputs.new.map(|entry| entry.content.as_slice()),
    };
    if let (Some(old), Some(new)) = (inputs.old, inputs.new)
        && old.ownership != new.ownership
    {
        return context.file_conflict(ConflictKind::OwnershipChanged);
    }
    match inputs.ownership {
        Ownership::Seeded => context.seeded(),
        Ownership::Managed | Ownership::Regions | Ownership::Patch => {
            if let Some(two_way) = &inputs.two_way {
                return context.two_way(two_way);
            }
            if inputs.ownership == Ownership::Patch && context.has_kept_tables() {
                return context.patches();
            }
            let action = classify(inputs.ownership, context.o, context.w, context.n, true);
            context.by_action(action)
        }
    }
}

/// What [`merge_update`] works from.
pub struct MergeInputs<'a> {
    pub plan: &'a Plan,
    pub old: &'a Base,
    pub new: &'a Rendering,
    /// `.codebase/answers.toml`: the recorded hashes of the files.
    pub record: &'a AnswersFile,
    pub tree: &'a dyn WorkingTree,
    pub options: UpdateOptions<'a>,
}

fn recorded<'a>(record: &'a AnswersFile, path: &str) -> Option<&'a str> {
    record
        .files
        .get(path)
        .or_else(|| {
            record
                .projects
                .values()
                .find_map(|project| project.files.get(path))
        })
        .map(String::as_str)
}

/// The outcome of every path of the plan, sorted by path.
///
/// # Errors
///
/// A file of the working tree cannot be read (`CBK-0401`).
pub fn merge_update(inputs: &MergeInputs<'_>) -> Result<Vec<Outcome>> {
    merge_update_labelled(inputs, &|_| inputs.options.upstream_label.to_owned())
}

/// Like [`merge_update`], with a label for the upstream side of each path (the text after
/// `>>>>>>>`): a path made by one layer is labelled with that layer's name and version.
///
/// # Errors
///
/// A file of the working tree cannot be read (`CBK-0401`).
pub fn merge_update_labelled(
    inputs: &MergeInputs<'_>,
    upstream_label: &dyn Fn(&str) -> String,
) -> Result<Vec<Outcome>> {
    let mut outcomes = Vec::new();
    for entry in &inputs.plan.entries {
        let path = entry.path.as_str();
        let working = inputs.tree.read(path).map_err(|message| {
            TemplateError::new(
                codes::UNREADABLE,
                format!("cannot read `{path}` of the working tree: {message}"),
                "an update compares the working tree with both renders",
                "check the permissions of the file, then run the update again",
            )
        })?;
        let diagnostic = inputs
            .old
            .two_way
            .iter()
            .zip(&inputs.old.diagnostics)
            .find(|(name, _)| name.as_str() == path)
            .map(|(_, diagnostic)| diagnostic);
        let two_way = inputs.old.two_way.contains(path).then(|| TwoWay {
            recorded: recorded(inputs.record, path),
            diagnostic,
        });
        let label = upstream_label(path);
        let options = UpdateOptions {
            upstream_label: &label,
            ..inputs.options
        };
        outcomes.push(merge_file(
            &FileInputs {
                path,
                ownership: entry.ownership,
                old: inputs.old.rendering.files.get(path),
                new: inputs.new.files.get(path),
                working: working.as_deref(),
                two_way,
                kept: inputs.record.kept.get(path).map_or(&[], Vec::as_slice),
            },
            &options,
        ));
    }
    outcomes.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(outcomes)
}
