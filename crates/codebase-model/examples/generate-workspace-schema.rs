//! Prints the JSON Schema of `codebase workspace --json`. Regenerate the committed file with
//! `cargo run -p codebase-model --example generate-workspace-schema > schema/codebase-workspace-1.json`.

fn main() {
    print!("{}", codebase_model::json_schema());
}
