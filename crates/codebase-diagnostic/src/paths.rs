//! Paths as a diagnostic holds them: relative to the root, `/` separators.

/// `raw` as a relative path with `/`: a `file://` URI is decoded, a `root` prefix is stripped,
/// `./` is dropped. `Err` says why a path cannot be one.
pub(crate) fn relative(raw: &str, root: Option<&str>) -> Result<String, String> {
    let mut text = raw.trim().to_owned();
    if let Some(rest) = text.strip_prefix("file://") {
        text = percent_decode(rest.strip_prefix("localhost").unwrap_or(rest));
    } else if text.contains('%') {
        text = percent_decode(&text);
    }
    text = text.replace('\\', "/");
    if let Some(root) = root {
        let root = root.replace('\\', "/");
        let root = root.trim_end_matches('/');
        if let Some(rest) = text.strip_prefix(root).and_then(|r| r.strip_prefix('/')) {
            text = rest.to_owned();
        }
    }
    while let Some(rest) = text.strip_prefix("./") {
        text = rest.to_owned();
    }
    if text.is_empty() {
        return Err("empty path".to_owned());
    }
    let drive = text.as_bytes().get(1) == Some(&b':')
        && text.as_bytes().first().is_some_and(u8::is_ascii_alphabetic);
    if text.starts_with('/') || drive {
        return Err(format!(
            "`{text}` is absolute and not under the root; give the root in the options"
        ));
    }
    if text.split('/').any(|part| part == "..") {
        return Err(format!("`{text}` goes above the root"));
    }
    Ok(text)
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (byte, hex) {
            (b'%', Some(value)) => {
                out.push(value);
                at += 3;
            }
            _ => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether `path` is a relative path with `/` separators that stays under the root.
pub(crate) fn check_relative(path: &str) -> Result<(), String> {
    let bytes = path.as_bytes();
    if path.is_empty() {
        return Err("the path is empty".to_owned());
    }
    if path.contains('\\') {
        return Err(format!(
            "`{path}` has a backslash: paths are written with `/`"
        ));
    }
    if path.starts_with('/')
        || (bytes.get(1) == Some(&b':') && bytes.first().is_some_and(u8::is_ascii_alphabetic))
    {
        return Err(format!("`{path}` is absolute"));
    }
    if path.split('/').any(|part| part == "..") {
        return Err(format!("`{path}` goes above the root"));
    }
    Ok(())
}
