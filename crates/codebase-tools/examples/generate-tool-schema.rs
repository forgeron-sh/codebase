//! Prints the JSON Schema of a tool manifest: `cargo run -p codebase-tools --example generate-tool-schema > schema/codebase-tool-manifest-1.json`.

fn main() {
    print!("{}", codebase_tools::json_schema());
}
