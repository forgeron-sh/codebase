//! Prints the JSON Schema of a diagnostic: `cargo run -p codebase-diagnostic --example generate-diagnostic-schema > schema/codebase-diagnostic-1.json`.

fn main() {
    print!("{}", codebase_diagnostic::json_schema());
}
