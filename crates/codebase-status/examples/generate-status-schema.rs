//! Prints the JSON Schema of `codebase status --json`. Regenerate the committed file with
//! `cargo run -p codebase-status --example generate-status-schema > schema/codebase-status-1.json`.

fn main() {
    print!("{}", codebase_status::json_schema());
}
