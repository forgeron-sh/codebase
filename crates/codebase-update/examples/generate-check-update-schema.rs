//! Prints the JSON Schema of `codebase check-update --json`. Regenerate the committed file with
//! `cargo run -p codebase-update --example generate-check-update-schema > schema/codebase-check-update-1.json`.

fn main() {
    print!("{}", codebase_update::check_update_schema());
}
