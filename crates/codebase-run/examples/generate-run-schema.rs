//! Prints the JSON Schema of `codebase run --json` (`codebase-run/1`). Regenerate the committed
//! file with `cargo run -p codebase-run --example generate-run-schema > schema/codebase-run-1.json`.

fn main() {
    print!("{}", codebase_run::document::run_json_schema());
}
