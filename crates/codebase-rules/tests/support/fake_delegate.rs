//! A fake delegate tool for the tests of delegate rules: a small program that behaves like a
//! linter, so that the tests never depend on a tool being installed and run the same on every
//! operating system (no shell, no script).
//!
//! ```text
//! fake-delegate lint DIR      print `path:line: forbidden word on this line` for each line of
//!                             each file under DIR that contains FORBIDDEN; exit 1 if any
//! fake-delegate sarif DIR     the same findings as a SARIF 2.1.0 document; exit 1 if any
//! fake-delegate env           print the names of the environment variables, sorted; exit 1
//! fake-delegate show A B ...  print `A=value` for each variable that is set; exit 1
//! fake-delegate ls            print the files of the working directory, sorted; exit 1
//! fake-delegate args A B ...  print each argument on its own line; exit 1
//! fake-delegate print FILE    print a file; exit 0
//! fake-delegate say OUT ERR N print OUT on stdout and ERR on stderr; exit N
//! fake-delegate sleep MS      sleep, then exit 0
//! ```

use std::fs;
use std::io;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use serde_json::json;

/// The files under `dir`, as `/`-separated paths, sorted.
fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if entry.file_type()?.is_dir() {
            walk(&entry.path(), &path, out)?;
        } else {
            out.push(path);
        }
    }
    out.sort();
    Ok(())
}

/// `(path, line)` of every line that holds the forbidden word, in order.
fn hits(dir: &str) -> io::Result<Vec<(String, usize)>> {
    let mut files = Vec::new();
    walk(Path::new(dir), dir, &mut files)?;
    let mut found = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file)?;
        for (index, line) in text.lines().enumerate() {
            if line.contains("FORBIDDEN") {
                found.push((file.clone(), index + 1));
            }
        }
    }
    Ok(found)
}

fn status(failed: bool) -> ExitCode {
    ExitCode::from(u8::from(failed))
}

fn run(args: &[&str]) -> io::Result<ExitCode> {
    match args {
        ["lint", dir] => {
            let found = hits(dir)?;
            for (path, line) in &found {
                println!("{path}:{line}: forbidden word on this line");
            }
            Ok(status(!found.is_empty()))
        }
        ["sarif", dir] => {
            let found = hits(dir)?;
            let results: Vec<_> = found
                .iter()
                .map(|(path, line)| {
                    json!({
                        "ruleId": "no-forbidden-word",
                        "level": "error",
                        "message": { "text": "forbidden word" },
                        "locations": [{ "physicalLocation": {
                            "artifactLocation": { "uri": path },
                            "region": { "startLine": line },
                        } }],
                    })
                })
                .collect();
            let document = json!({
                "version": "2.1.0",
                "runs": [{
                    "tool": { "driver": { "name": "fake-lint" } },
                    "results": results,
                }],
            });
            println!("{document}");
            Ok(status(!found.is_empty()))
        }
        ["env"] => {
            let mut names: Vec<String> = std::env::vars_os()
                .map(|(name, _)| name.to_string_lossy().into_owned())
                .collect();
            names.sort();
            for name in names {
                println!("{name}");
            }
            Ok(status(true))
        }
        ["ls"] => {
            let mut files = Vec::new();
            walk(Path::new("."), "", &mut files)?;
            for file in files {
                println!("{file}");
            }
            Ok(status(true))
        }
        ["show", names @ ..] => {
            for name in names {
                if let Some(value) = std::env::var_os(name) {
                    println!("{name}={}", value.to_string_lossy());
                }
            }
            Ok(status(true))
        }
        ["args", rest @ ..] => {
            for arg in rest {
                println!("{arg}");
            }
            Ok(status(true))
        }
        ["print", file] => {
            print!("{}", fs::read_to_string(file)?);
            Ok(ExitCode::SUCCESS)
        }
        ["say", out, err, code] => {
            println!("{out}");
            eprintln!("{err}");
            Ok(ExitCode::from(code.parse::<u8>().unwrap_or(2)))
        }
        ["sleep", millis] => {
            std::thread::sleep(Duration::from_millis(millis.parse().unwrap_or(0)));
            Ok(ExitCode::SUCCESS)
        }
        _ => {
            eprintln!("fake-delegate: unknown arguments {args:?}");
            Ok(ExitCode::from(64))
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("fake-delegate: {error}");
            ExitCode::from(2)
        }
    }
}
