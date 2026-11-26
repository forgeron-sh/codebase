//! Prints the JSON Schema of `.codebase/update/state.json` (`state`) or of
//! `codebase update --status --json` (`status`). Regenerate the committed files with
//! `cargo run -p codebase-update --example generate-update-schemas state > schema/codebase-update-state-1.json`
//! and `... status > schema/codebase-update-status-1.json`.

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("state") => print!("{}", codebase_update::state_schema()),
        Some("status") => print!("{}", codebase_update::status_schema()),
        Some(_) | None => {
            eprintln!("usage: generate-update-schemas state|status");
            std::process::exit(2);
        }
    }
}
