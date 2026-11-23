//! `toolchain.pinned`: every toolchain of the contract is one exact version, and it agrees with
//! the native files that pin the same tool (design/02 section 3.6).
//!
//! A pin `from = "<file>"` is read from that file, never copied: `rust-toolchain.toml`
//! (`channel`), `go.mod` (`toolchain`, then `go`), `Cargo.lock:<package>` (the locked version),
//! and one-line version files (`.nvmrc`, `.node-version`, `.python-version`, `.bun-version`).
//! A pin written in the contract is compared with the native files of the same tool that the
//! repository has: `rust-toolchain.toml`, `.nvmrc`, `.node-version`, `.python-version`,
//! `go.mod` and the `packageManager` of the root `package.json` (`bun`, `pnpm`, `yarn`, `npm`).

use codebase_model::contract::{Severity, ToolSpec, ToolchainEntry};
use codebase_model::{Finding, line_at};
use serde_json::Value;
use toml::de::DeTable;

use crate::Failure;
use crate::codes;
use crate::index::Ctx;
use crate::meta::{Meta, Place};

/// A version a native file pins, and where.
struct Pin {
    version: String,
    file: String,
    line: Option<u32>,
}

/// `1`, `1.2`, `1.2.3`, with a pre-release or build part: a version, not a range or a channel.
fn is_exact(text: &str) -> bool {
    let (core, suffix) = match text.find(['-', '+']) {
        Some(at) => text.split_at(at),
        None => (text, ""),
    };
    let parts: Vec<&str> = core.split('.').collect();
    (1..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        && suffix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
}

fn strip_v(text: &str) -> &str {
    text.trim().trim_start_matches('v')
}

/// The first non-blank line of a one-line version file, and its line number.
fn one_line(text: &str) -> Option<(String, u32)> {
    text.lines()
        .enumerate()
        .find(|(_, line)| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .and_then(|(index, line)| Some((strip_v(line).to_owned(), u32::try_from(index + 1).ok()?)))
}

fn read_pin(ctx: &Ctx<'_>, from: &str) -> Result<Result<Option<Pin>, String>, Failure> {
    let (file, package) = from
        .split_once(':')
        .map_or((from, None), |(file, package)| (file, Some(package)));
    let Some(text) = ctx.read(file)? else {
        return Ok(Err(format!("`{file}` does not exist")));
    };
    let name = file.rsplit('/').next().unwrap_or(file);
    let pin = match (name, package) {
        ("rust-toolchain.toml", None) => toml_value(&text, &["toolchain", "channel"]),
        ("Cargo.lock", Some(package)) => lock_version(&text, package),
        ("go.mod", None) => go_mod(&text),
        (".nvmrc" | ".node-version" | ".python-version" | ".bun-version", None) => {
            one_line(&text).map(|(version, line)| (version, Some(line)))
        }
        _ => None,
    };
    Ok(Ok(pin.map(|(version, line)| Pin {
        version,
        file: file.to_owned(),
        line,
    })))
}

fn toml_value(text: &str, path: &[&str]) -> Option<(String, Option<u32>)> {
    let root = DeTable::parse(text).ok()?;
    let mut table = root.get_ref();
    let mut found = None;
    for (index, name) in path.iter().enumerate() {
        let (key, value) = table
            .iter()
            .find(|(key, _)| key.get_ref().as_ref() == *name)?;
        if index + 1 == path.len() {
            found = Some((
                value.get_ref().as_str()?.to_owned(),
                Some(line_at(text, key.span().start)),
            ));
        } else {
            table = value.get_ref().as_table()?;
        }
    }
    found
}

fn lock_version(text: &str, package: &str) -> Option<(String, Option<u32>)> {
    let root = DeTable::parse(text).ok()?;
    let packages = root
        .get_ref()
        .iter()
        .find(|(key, _)| key.get_ref().as_ref() == "package")?
        .1
        .get_ref()
        .as_array()?;
    packages.iter().find_map(|entry| {
        let table = entry.get_ref().as_table()?;
        let field = |name: &str| table.iter().find(|(key, _)| key.get_ref().as_ref() == name);
        if field("name")?.1.get_ref().as_str()? != package {
            return None;
        }
        let (key, version) = field("version")?;
        Some((
            version.get_ref().as_str()?.to_owned(),
            Some(line_at(text, key.span().start)),
        ))
    })
}

fn go_mod(text: &str) -> Option<(String, Option<u32>)> {
    let directive = |name: &str| {
        text.lines().enumerate().find_map(|(index, line)| {
            let rest = line.trim().strip_prefix(name)?.trim();
            let line = u32::try_from(index + 1).ok()?;
            (!rest.is_empty()).then(|| (rest.trim_start_matches("go").to_owned(), Some(line)))
        })
    };
    directive("toolchain ").or_else(|| directive("go "))
}

/// The native pins of the tool in the files the repository has.
fn native_pins(ctx: &Ctx<'_>, tool: &str) -> Result<Vec<Pin>, Failure> {
    let mut pins = Vec::new();
    let mut add = |pin: Result<Result<Option<Pin>, String>, Failure>| -> Result<(), Failure> {
        if let Ok(Some(pin)) = pin? {
            pins.push(pin);
        }
        Ok(())
    };
    let files: &[&str] = match tool {
        "rust" => &["rust-toolchain.toml"],
        "node" => &[".nvmrc", ".node-version"],
        "python" => &[".python-version"],
        "bun" => &[".bun-version"],
        "go" => &["go.mod"],
        _ => &[],
    };
    for file in files {
        if ctx.files.contains(file) {
            add(read_pin(ctx, file))?;
        }
    }
    if matches!(tool, "bun" | "pnpm" | "yarn" | "npm")
        && let Some(text) = ctx.read("package.json")?
        && let Ok(Value::Object(root)) = serde_json::from_str::<Value>(&text)
        && let Some(manager) = root.get("packageManager").and_then(Value::as_str)
        && let Some((name, version)) = manager.split_once('@')
        && name == tool
    {
        let version = version.split('+').next().unwrap_or(version);
        pins.push(Pin {
            version: version.to_owned(),
            file: "package.json".to_owned(),
            line: text.find("\"packageManager\"").map(|at| line_at(&text, at)),
        });
    }
    Ok(pins)
}

pub(crate) fn run(
    ctx: &Ctx<'_>,
    policy: Option<Severity>,
    out: &mut Vec<Finding>,
) -> Result<(), Failure> {
    let Some(toolchain) = &ctx.input.contract.toolchain else {
        return Ok(());
    };
    let meta = Meta::built_in("toolchain-pinned", policy, ctx.input.now);
    let named: Vec<(&str, &ToolchainEntry)> = [
        ("node", &toolchain.node),
        ("bun", &toolchain.bun),
        ("rust", &toolchain.rust),
        ("go", &toolchain.go),
        ("python", &toolchain.python),
    ]
    .into_iter()
    .filter_map(|(name, entry)| entry.as_ref().map(|entry| (name, entry)))
    .chain(
        toolchain
            .tools
            .iter()
            .map(|(name, entry)| (name.as_str(), entry)),
    )
    .collect();
    for (tool, entry) in named {
        let (version, from) = match entry {
            ToolchainEntry::Version(version) => (Some(version.as_str()), None),
            ToolchainEntry::Spec(ToolSpec { version, from, .. }) => {
                (version.as_deref(), from.as_deref())
            }
        };
        if let Some(from) = from {
            match read_pin(ctx, from)? {
                Err(reason) => out.push(meta.finding(
                    codes::TOOLCHAIN,
                    format!("the pin of `{tool}` is read from `{from}`, and {reason}"),
                    "a pin read from a native file needs that file",
                    format!("create `{from}` with the exact version of `{tool}`, or write the version in codebase.toml"),
                    Place::file(None, from.split(':').next().unwrap_or(from), None),
                )),
                Ok(Some(pin)) => {
                    if !is_exact(&pin.version) {
                        out.push(meta.finding(
                            codes::TOOLCHAIN,
                            format!(
                                "`{tool}` is pinned to `{}` in `{}`, which is not an exact version",
                                pin.version, pin.file
                            ),
                            "toolchains are pinned to one version, never a channel or a range",
                            format!("replace `{}` with the exact version of `{tool}` in `{}`", pin.version, pin.file),
                            Place::file(None, &pin.file, pin.line),
                        ));
                    } else if let Some(version) = version
                        && strip_v(version) != pin.version
                    {
                        out.push(disagreement(&meta, tool, version, &pin));
                    }
                }
                Ok(None) => {}
            }
        }
        if from.is_none()
            && let Some(version) = version
        {
            for pin in native_pins(ctx, tool)? {
                if strip_v(&pin.version) != strip_v(version) {
                    out.push(disagreement(&meta, tool, version, &pin));
                }
            }
        }
    }
    Ok(())
}

fn disagreement(meta: &Meta, tool: &str, version: &str, pin: &Pin) -> Finding {
    meta.finding(
        codes::TOOLCHAIN,
        format!(
            "`{tool}` is `{version}` in codebase.toml and `{}` in `{}`",
            pin.version, pin.file
        ),
        "a toolchain has one pin; the contract and the native files agree",
        format!(
            "set `{tool}` to the same exact version in codebase.toml and in `{}`",
            pin.file
        ),
        Place::file(None, &pin.file, pin.line),
    )
}
