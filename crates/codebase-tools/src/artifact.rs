//! Which artifact a platform downloads, and where the binary is in it.

use crate::diagnostic::{Diagnostic, codes};
use crate::model::{Artifact, Manifest, Platform, ResolvedArtifact};
use crate::template::{self, ExpandError, SyntaxError};

impl Platform {
    /// The "either libc" id of a Linux platform with a libc, and of nothing else.
    fn either_libc(self) -> Option<Self> {
        match self {
            Self::LinuxX64Gnu | Self::LinuxX64Musl => Some(Self::LinuxX64),
            Self::LinuxArm64Gnu | Self::LinuxArm64Musl => Some(Self::LinuxArm64),
            Self::DarwinArm64
            | Self::DarwinX64
            | Self::WindowsX64
            | Self::WindowsArm64
            | Self::LinuxX64
            | Self::LinuxArm64 => None,
        }
    }

    /// The platforms an "either libc" id stands for, `gnu` first; none for the others.
    fn libc_variants(self) -> &'static [Self] {
        match self {
            Self::LinuxX64 => &[Self::LinuxX64Gnu, Self::LinuxX64Musl],
            Self::LinuxArm64 => &[Self::LinuxArm64Gnu, Self::LinuxArm64Musl],
            Self::DarwinArm64
            | Self::DarwinX64
            | Self::LinuxX64Gnu
            | Self::LinuxX64Musl
            | Self::LinuxArm64Gnu
            | Self::LinuxArm64Musl
            | Self::WindowsX64
            | Self::WindowsArm64 => &[],
        }
    }
}

impl Manifest {
    /// The artifact `platform` downloads for `version`, or `None` when the manifest lists
    /// none for it (the caller says so; it is not an error).
    ///
    /// The artifact is looked up in this order: the platform itself; for `linux-x64` and
    /// `linux-arm64`, the `-gnu` then the `-musl` platform; for a platform with a libc, the
    /// "either libc" id. The placeholders are filled in for the platform that was found.
    ///
    /// The manifest is not checked again: one built in code resolves as it is.
    ///
    /// # Errors
    ///
    /// The version is not a plain version, or a template cannot be filled in for the
    /// platform (a manifest that [`crate::parse`] did not check).
    pub fn artifact(
        &self,
        platform: Platform,
        version: &str,
    ) -> Result<Option<ResolvedArtifact>, Box<Diagnostic>> {
        self.check_version(version)?;
        let Some((index, artifact, effective)) = self.find(platform) else {
            return Ok(None);
        };
        let fill = |text: &str, key: &str| {
            template::expand(text, artifact, effective, version).map_err(|error| {
                self.template_error(error, effective, &format!("artifact[{index}].{key}"))
            })
        };
        Ok(Some(ResolvedArtifact {
            url: fill(&artifact.url, "url")?,
            archive: artifact.archive,
            bin_path: fill(&artifact.bin_path, "bin_path")?,
        }))
    }

    fn find(&self, platform: Platform) -> Option<(usize, &Artifact, Platform)> {
        let listing = |wanted: Platform| {
            self.artifact
                .iter()
                .enumerate()
                .find(|(_, artifact)| artifact.platforms.contains(&wanted))
        };
        if let Some((index, artifact)) = listing(platform) {
            return Some((index, artifact, platform));
        }
        for variant in platform.libc_variants() {
            if let Some((index, artifact)) = listing(*variant) {
                return Some((index, artifact, *variant));
            }
        }
        let (index, artifact) = platform.either_libc().and_then(listing)?;
        Some((index, artifact, platform))
    }

    /// A version is a token, never a path: it ends up in URLs and in paths.
    fn check_version(&self, version: &str) -> Result<(), Box<Diagnostic>> {
        let mut chars = version.chars();
        let ok = chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
            && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '_' | '-'));
        if ok {
            return Ok(());
        }
        Err(Box::new(Diagnostic::new(
            codes::INVALID_VALUE,
            format!("version `{version}` is not a plain version"),
            "a version starts with a letter or a digit and has only letters, digits, `.`, `+`, `_` and `-`: it is put in URLs and paths",
            "pass the exact version, such as `1.2.3`",
            self.name.as_str(),
            "version",
            None,
        )))
    }

    fn template_error(&self, error: ExpandError, platform: Platform, key: &str) -> Box<Diagnostic> {
        let what = match error {
            ExpandError::Syntax(SyntaxError::Unclosed(at)) => {
                format!("`{key}` has a `{{` at character {at} that is not closed")
            }
            ExpandError::Syntax(SyntaxError::Stray(at)) => {
                format!("`{key}` has a `}}` at character {at} without a `{{`")
            }
            ExpandError::Syntax(SyntaxError::Unknown(name)) => {
                format!("`{key}` uses `{{{name}}}`, which is not a placeholder")
            }
            ExpandError::NoValue(var) => format!(
                "`{{{}}}` has no value for `{}` in `{key}`",
                var.name(),
                platform.id()
            ),
        };
        Box::new(Diagnostic::new(
            codes::TEMPLATE,
            what,
            "templates have five placeholders, each with a value on the platforms it applies to",
            "check the manifest with `parse`, which says what to change",
            self.name.as_str(),
            key,
            None,
        ))
    }
}
