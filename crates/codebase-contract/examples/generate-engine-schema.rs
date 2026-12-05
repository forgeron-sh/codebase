//! Prints the JSON Schema of the engine file: `cargo run -p codebase-contract --example generate-engine-schema > schema/codebase-engine-1.json`.

fn main() {
    print!("{}", codebase_contract::engine_json_schema());
}
