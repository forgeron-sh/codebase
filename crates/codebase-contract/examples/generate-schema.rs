//! Prints the JSON Schema of the contract: `cargo run -p codebase-contract --example generate-schema > schema/codebase-1.json`.

fn main() {
    print!("{}", codebase_contract::json_schema());
}
