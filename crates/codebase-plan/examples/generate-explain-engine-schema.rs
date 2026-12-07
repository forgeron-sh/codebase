//! Prints the JSON Schema of `codebase explain engine --format json`. Regenerate the committed
//! file with `cargo run -p codebase-plan --example generate-explain-engine-schema >
//! schema/codebase-explain-engine-1.json`.

fn main() {
    print!("{}", codebase_plan::explain_engine_json_schema());
}
