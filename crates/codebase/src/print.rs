//! Writes to the standard output and error that never panic: a closed pipe (`| head -1`) or a
//! full disk is not an error of the command, whose exit code stays its own. `print!` would
//! panic there.

use std::io::Write;

/// Writes `text` to the standard output, ignoring a failure.
pub(crate) fn stdout(text: &str) {
    let mut out = std::io::stdout().lock();
    out.write_all(text.as_bytes()).ok();
    out.flush().ok();
}

/// Writes `text` to the standard error, ignoring a failure.
pub(crate) fn stderr(text: &str) {
    std::io::stderr().lock().write_all(text.as_bytes()).ok();
}
