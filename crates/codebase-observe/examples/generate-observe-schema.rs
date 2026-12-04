//! Prints the JSON Schema of `codebase run --observe-report`. Regenerate the committed file with
//! `cargo run -p codebase-observe --example generate-observe-schema > schema/codebase-observe-1.json`.

fn main() {
    print!("{}", codebase_observe::json_schema());
}
