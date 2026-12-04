//! Prints the JSON Schema of `codebase explain hash --format json`. Regenerate the committed file with
//! `cargo run -p codebase-cache --example generate-key-schema > schema/codebase-key-1.json`.

fn main() {
    print!("{}", codebase_cache::key::report::json_schema());
}
