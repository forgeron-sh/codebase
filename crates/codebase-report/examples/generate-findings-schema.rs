//! Prints the JSON Schema of `codebase check --format json`. Regenerate the committed file with
//! `cargo run -p codebase-report --example generate-findings-schema > schema/codebase-findings-1.json`.

fn main() {
    print!("{}", codebase_report::json_schema());
}
