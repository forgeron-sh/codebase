//! A shape: a named composition of layers and a directory skeleton (design/04 section 1).

use serde::Deserialize;

use crate::error::{Result, TemplateError, codes};
use crate::layer::Ownership;
use crate::render::{GeneratedFile, Rendered};

/// `shapes/<name>.toml` of a policy repository.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    pub name: String,
    /// The layers in the order they apply: names under the policy's `layers/`, or sources.
    pub layers: Vec<String>,
    /// Directories the repository starts with.
    #[serde(default)]
    pub skeleton: Vec<String>,
}

impl Shape {
    /// Reads a shape.
    ///
    /// # Errors
    ///
    /// The text is not a valid shape (`CBK-0409`).
    pub fn parse(text: &str) -> Result<Self> {
        toml::from_str(text).map_err(|error| {
            let line = error
                .span()
                .map(|span| text.get(..span.start).unwrap_or("").matches('\n').count() + 1);
            TemplateError::new(
                codes::UNKNOWN_KIND,
                format!("the shape is not valid: {}", error.message()),
                "a shape has a `name`, the `layers` it applies in order and an optional `skeleton`",
                "write `name = \"simple\"`, `layers = [\"base\"]`, `skeleton = [\"docs\"]`",
            )
            .at("shape", text, line)
        })
    }

    /// Adds `<dir>/.gitkeep` for each directory of the skeleton that no generated file is in,
    /// so that git keeps the directory.
    pub fn apply_skeleton(&self, rendered: &mut Rendered) {
        for dir in &self.skeleton {
            let dir = dir.trim_matches('/');
            let prefix = format!("{dir}/");
            if dir.is_empty() || rendered.files.keys().any(|path| path.starts_with(&prefix)) {
                continue;
            }
            rendered.files.insert(
                format!("{prefix}.gitkeep"),
                GeneratedFile {
                    content: Vec::new(),
                    ownership: Ownership::Seeded,
                    layers: vec!["shape".to_owned()],
                    patches: Vec::new(),
                    regions: Vec::new(),
                },
            );
        }
    }
}
