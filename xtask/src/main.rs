//! Repository tasks: `cargo xtask check`, `lint-selftest`, `shop` and `corpus`.

mod corpus;
mod selftest;
mod shop;

use std::process::{Command, ExitCode};

fn run(program: &str, args: &[&str]) -> bool {
    eprintln!("+ {program} {}", args.join(" "));
    match Command::new(program).args(args).status() {
        Ok(status) => status.success(),
        Err(error) => {
            eprintln!("cannot run {program}: {error}");
            false
        }
    }
}

fn check() -> bool {
    run("cargo", &["fmt", "--check"])
        && run(
            "cargo",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--locked",
                "--",
                "-D",
                "warnings",
            ],
        )
        && run("cargo", &["nextest", "run", "--workspace", "--locked"])
        && run("cargo", &["deny", "check"])
}

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("corpus") {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        return ExitCode::from(corpus::run(&rest));
    }
    let ok = match std::env::args().nth(1).as_deref() {
        Some("check") => check(),
        Some("lint-selftest") => match selftest::run() {
            Ok(()) => true,
            Err(error) => {
                eprintln!("lint-selftest failed: {error}");
                false
            }
        },
        Some("shop") => {
            let rest: Vec<String> = std::env::args().skip(2).collect();
            match shop::run_shop(&rest) {
                Ok(()) => true,
                Err(error) => {
                    eprintln!("shop failed: {error}");
                    false
                }
            }
        }
        Some(other) => {
            eprintln!("unknown task: {other}");
            false
        }
        None => {
            eprintln!(
                "usage: cargo xtask check | lint-selftest | shop [--check] | corpus [--help]"
            );
            false
        }
    };
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
