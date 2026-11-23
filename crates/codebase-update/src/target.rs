//! The target of an update: which version each layer goes to (design/04 section 6).

use codebase_template::{LayerSource, LockedLayer, Pin, TemplateError, Verdict, codes, verify_pin};

use crate::Result;
use crate::version::latest_tag;

/// A request `<layer>@<reference>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub layer: String,
    pub reference: String,
}

/// Reads `<layer>@<reference>`.
///
/// # Errors
///
/// The text has no layer or no reference (`CBK-0407`).
pub fn parse_request(text: &str) -> Result<Request> {
    match text.split_once('@') {
        Some((layer, reference)) if !layer.is_empty() && !reference.is_empty() => Ok(Request {
            layer: layer.to_owned(),
            reference: reference.to_owned(),
        }),
        _ => Err(TemplateError::new(
            codes::SOURCE,
            format!("`{text}` is not a request for a version"),
            "a request names a layer and the tag to update it to",
            "write `<layer>@<tag>`, for example `base@v1.1.0`",
        )),
    }
}

/// The tag a layer is updated to: the one requested for it, else its latest release.
/// `None` for a `path:` layer, which is taken as the directory is. `tags` are the tags of the
/// layer's repository.
///
/// # Errors
///
/// The requested tag does not exist, a version is requested for a `path:` layer, or the
/// repository has no release tag (`CBK-0407`).
pub fn target_reference(
    layer: &str,
    source: &LayerSource,
    requests: &[Request],
    tags: &[String],
) -> Result<Option<String>> {
    let request = requests.iter().find(|request| request.layer == layer);
    if matches!(source, LayerSource::Path(_)) {
        return match request {
            None => Ok(None),
            Some(request) => Err(TemplateError::new(
                codes::SOURCE,
                format!(
                    "`{}` asks for a version of layer `{layer}`, which is the local directory `{source}`",
                    request.reference
                ),
                "a `path:` layer has no versions: an update takes the directory as it is",
                "remove the request, or extend the layer from a git source",
            )),
        };
    }
    match request {
        Some(request) if tags.contains(&request.reference) => Ok(Some(request.reference.clone())),
        Some(request) => Err(TemplateError::new(
            codes::SOURCE,
            format!(
                "layer `{layer}` has no tag `{}` in `{source}`",
                request.reference
            ),
            "a request names a tag of the repository the layer comes from",
            "check the spelling of the tag, or leave the layer out to go to its latest version",
        )),
        None => latest_tag(source, tags).map(Some),
    }
}

/// Checks the target of a layer against what the lock recorded: when the target is the tag
/// that is locked, its tree must be the locked one (`CBK-0406` unless `accept_moved_tag`).
/// Any other target is a new version, not a moved tag.
///
/// # Errors
///
/// The tag moved and the caller does not accept it (`CBK-0406`).
pub fn check_target(locked: &LockedLayer, now: &Pin, accept_moved_tag: bool) -> Result<Verdict> {
    match (&locked.tag, &now.tag) {
        (Some(before), Some(after)) if before == after => verify_pin(locked, now, accept_moved_tag),
        _ => Ok(Verdict::Unchanged),
    }
}
