//! Prints the JSON Schema of `codebase capabilities --json`: `cargo run -p codebase-contract --example generate-capabilities-schema > schema/codebase-capabilities-1.json`.

fn main() {
    print!("{}", codebase_contract::capabilities_json_schema());
}
