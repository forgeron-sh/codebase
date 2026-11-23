//! The `codebase` binary: command line and composition root. Nothing depends on it.

use clap::Command;

fn main() {
    let _matches = Command::new("codebase")
        .version(env!("CARGO_PKG_VERSION"))
        .about("The contract of a repository")
        .get_matches();
    println!("codebase {}", env!("CARGO_PKG_VERSION"));
}
