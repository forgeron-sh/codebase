//! Prints the JSON Schema of `codebase plan --format json`. Regenerate the committed file with
//! `cargo run -p codebase-plan --example generate-plan-schema > schema/codebase-plan-1.json`.

fn main() {
    print!("{}", codebase_plan::json_schema());
}
