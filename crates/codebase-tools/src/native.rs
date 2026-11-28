//! The pin a native file holds, for a toolchain entry read `from` it (design/02 section 3.6):
//! `rust-toolchain.toml` (`channel`), `go.mod` (`toolchain`, then `go`), `Cargo.lock:<package>`
//! (the locked version) and the one-line version files. Read from text: no file, no process.

/// The value a native file pins, and the key it was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativePin {
    /// `channel`, `toolchain`, `go` or `version`.
    pub key: &'static str,
    pub value: String,
}

/// The file of a `from` value: `Cargo.lock:<package>` names `Cargo.lock`.
#[must_use]
pub fn native_file(from: &str) -> &str {
    from.split_once(':').map_or(from, |(file, _)| file)
}

/// The pin `text`, the content of the file of `from`, holds; `None` when the file is not one
/// whose pin is known, or holds none. A value is one word: no space and no control character.
#[must_use]
pub fn native_pin(from: &str, text: &str) -> Option<NativePin> {
    let (file, package) = from
        .split_once(':')
        .map_or((from, None), |(file, package)| (file, Some(package)));
    let name = file.rsplit('/').next().unwrap_or(file);
    let pin = match (name, package) {
        ("rust-toolchain.toml", None) => channel(text).map(|value| ("channel", value)),
        ("go.mod", None) => go_mod(text),
        ("Cargo.lock", Some(package)) => locked(text, package).map(|value| ("version", value)),
        (".nvmrc" | ".node-version" | ".python-version" | ".bun-version", None) => {
            one_line(text).map(|value| ("version", value))
        }
        _ => None,
    }?;
    let (key, value) = pin;
    let word = !value.is_empty() && !value.chars().any(|c| c.is_whitespace() || c.is_control());
    word.then_some(NativePin { key, value })
}

fn channel(text: &str) -> Option<String> {
    let table: toml::Table = text.parse().ok()?;
    table
        .get("toolchain")?
        .as_table()?
        .get("channel")?
        .as_str()
        .map(str::to_owned)
}

fn go_mod(text: &str) -> Option<(&'static str, String)> {
    // `go 1.22`, `toolchain\tgo1.23.4 // comment`: words separated by spaces or tabs.
    let directive = |name: &str| {
        text.lines().find_map(|line| {
            let code = line.split("//").next().unwrap_or_default();
            let mut words = code.split_whitespace();
            if words.next()? != name {
                return None;
            }
            let value = words.next()?;
            words
                .next()
                .is_none()
                .then(|| value.trim_start_matches("go").to_owned())
        })
    };
    directive("toolchain")
        .map(|value| ("toolchain", value))
        .or_else(|| directive("go").map(|value| ("go", value)))
}

fn locked(text: &str, package: &str) -> Option<String> {
    let table: toml::Table = text.parse().ok()?;
    table.get("package")?.as_array()?.iter().find_map(|entry| {
        let entry = entry.as_table()?;
        (entry.get("name")?.as_str()? == package)
            .then(|| entry.get("version")?.as_str().map(str::to_owned))
            .flatten()
    })
}

fn one_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.trim_start_matches('v').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(key: &'static str, value: &str) -> Option<NativePin> {
        Some(NativePin {
            key,
            value: value.to_owned(),
        })
    }

    #[test]
    fn each_native_file_gives_its_pin() {
        let rust = "[toolchain]\nchannel = \"1.93.0\"\n";
        assert_eq!(
            native_pin("rust-toolchain.toml", rust),
            pin("channel", "1.93.0")
        );
        assert_eq!(
            native_pin("sub/rust-toolchain.toml", rust),
            pin("channel", "1.93.0")
        );
        let go = "module m\n\ngo 1.23.0\n\ntoolchain go1.23.4\n";
        assert_eq!(native_pin("go.mod", go), pin("toolchain", "1.23.4"));
        assert_eq!(
            native_pin("go.mod", "module m\ngo 1.22\n"),
            pin("go", "1.22")
        );
        // Tabs, and a comment after the version.
        assert_eq!(
            native_pin("go.mod", "module m\ngo\t1.22\n"),
            pin("go", "1.22")
        );
        assert_eq!(
            native_pin(
                "go.mod",
                "module m\ngo 1.23.0\ntoolchain\tgo1.23.4 // pinned\n"
            ),
            pin("toolchain", "1.23.4")
        );
        assert_eq!(
            native_pin("go.mod", "module m\ngo 1.22// x\n"),
            pin("go", "1.22")
        );
        let lock = "[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"b\"\nversion = \"2.0.0\"\n";
        assert_eq!(native_pin("Cargo.lock:b", lock), pin("version", "2.0.0"));
        assert_eq!(
            native_pin(".nvmrc", "# lts\nv22.12.0\n"),
            pin("version", "22.12.0")
        );
        assert_eq!(native_file("Cargo.lock:b"), "Cargo.lock");
    }

    #[test]
    fn no_pin_is_none() {
        assert_eq!(native_pin("go.mod", "module m\n"), None);
        assert_eq!(native_pin("rust-toolchain.toml", "[toolchain]\n"), None);
        assert_eq!(
            native_pin("rust-toolchain.toml", "[toolchain]\nchannel = \"a b\"\n"),
            None
        );
        assert_eq!(
            native_pin(
                "Cargo.lock:none",
                "[[package]]\nname = \"a\"\nversion = \"1\"\n"
            ),
            None
        );
        assert_eq!(native_pin("package.json", "{}"), None);
    }
}
