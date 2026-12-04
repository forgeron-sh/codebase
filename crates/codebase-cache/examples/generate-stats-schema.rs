//! Prints the JSON Schema of `codebase cache stats --format json`. Regenerate the committed file with
//! `cargo run -p codebase-cache --example generate-stats-schema > schema/codebase-cache-stats-1.json`.

fn main() {
    print!("{}", codebase_cache::store::stats::json_schema());
}
