//! Prints the JSON Schema of the capability file: `cargo run -p codebase-contract --example generate-capability-schema > schema/codebase-capability-1.json`.

fn main() {
    print!("{}", codebase_contract::capability_json_schema());
}
