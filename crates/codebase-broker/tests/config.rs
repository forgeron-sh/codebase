//! Milestone J1 acceptance check (MIS-0027): the configuration of the classes,
//! `$CODEBASE_HOME/config.toml`. A missing file is the defaults (1 slot for any class); what
//! this version does not read is an error with its code, file, key and line, never a guess.

use std::error::Error;
use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_broker::{BrokerError, ClassName, Config, DEFAULT_MAX, codes};

type Test = Result<(), Box<dyn Error>>;

fn class(name: &str) -> Result<ClassName, Box<dyn Error>> {
    ClassName::new(name).map_err(|e| format!("`{name}`: {e}").into())
}

fn refused(text: &str) -> Result<BrokerError, Box<dyn Error>> {
    match Config::parse(text, "/h/config.toml") {
        Ok(config) => Err(format!("accepted: {text:?} as {config:?}").into()),
        Err(error) => Ok(error),
    }
}

#[test]
fn a_class_not_named_has_one_slot() -> Test {
    assert_eq!(DEFAULT_MAX, 1);
    let config = Config::parse("", "/h/config.toml")?;
    assert_eq!(config.max_concurrent(&class("heavy")?), 1);
    assert_eq!(config.max_concurrent(&class("anything")?), 1);
    Ok(())
}

#[test]
fn max_concurrent_is_read_per_class() -> Test {
    let text = "# the machine's classes\n\n[resources.class.heavy]\nmax_concurrent = 2 # two at once\n\n[resources.class.db_1]\n  max_concurrent=1\r\n";
    let config = Config::parse(text, "/h/config.toml")?;
    assert_eq!(config.max_concurrent(&class("heavy")?), 2);
    assert_eq!(config.max_concurrent(&class("db_1")?), 1);
    assert_eq!(config.max_concurrent(&class("other")?), 1);
    Ok(())
}

#[test]
fn each_error_has_its_code_file_key_and_line() -> Test {
    let cases: &[(&str, &str, usize)] = &[
        // A bad value.
        (
            "[resources.class.heavy]\nmax_concurrent = 0\n",
            "resources.class.heavy.max_concurrent",
            2,
        ),
        (
            "[resources.class.heavy]\nmax_concurrent = -1\n",
            "resources.class.heavy.max_concurrent",
            2,
        ),
        (
            "[resources.class.heavy]\nmax_concurrent = \"2\"\n",
            "resources.class.heavy.max_concurrent",
            2,
        ),
        (
            "[resources.class.heavy]\nmax_concurrent = 2.5\n",
            "resources.class.heavy.max_concurrent",
            2,
        ),
        (
            "[resources.class.heavy]\nmax_concurrent = 99999999999\n",
            "resources.class.heavy.max_concurrent",
            2,
        ),
        (
            "[resources.class.heavy]\nmax_concurrent =\n",
            "resources.class.heavy.max_concurrent",
            2,
        ),
        // An unknown key.
        (
            "[resources.class.heavy]\nmax_concurent = 2\n",
            "resources.class.heavy.max_concurent",
            2,
        ),
        ("\n\nmemory = \"24GiB\"\n", "memory", 3),
        // A table this version does not read (the machine-level resources are not part of it).
        ("[resources]\ncpus = 10\n", "resources", 1),
        ("[mirrors]\n", "mirrors", 1),
        // A class name that is not valid.
        (
            "[resources.class.\"../x\"]\n",
            "resources.class.\"../x\"",
            1,
        ),
        (
            "[resources.class.-a]\nmax_concurrent = 1\n",
            "resources.class.-a",
            1,
        ),
        // Twice the same.
        (
            "[resources.class.heavy]\n[resources.class.heavy]\n",
            "resources.class.heavy",
            2,
        ),
        (
            "[resources.class.heavy]\nmax_concurrent = 1\nmax_concurrent = 2\n",
            "resources.class.heavy.max_concurrent",
            3,
        ),
        // Leading zeros, as TOML refuses them.
        (
            "[resources.class.heavy]\nmax_concurrent = 02\n",
            "resources.class.heavy.max_concurrent",
            2,
        ),
        // Class tables written inside `[resources.class]`.
        (
            "[resources.class]\nheavy = { max_concurrent = 2 }\n",
            "resources.class",
            1,
        ),
        // A byte order mark.
        ("\u{feff}[resources.class.heavy]\n", "", 1),
        // Not a line this version reads.
        ("[resources.class.heavy\n", "", 1),
        ("[[resources.class.heavy]]\n", "", 1),
    ];
    for (text, key, line) in cases {
        let error = refused(text)?;
        assert_eq!(error.code, codes::CONFIG, "{text:?}");
        assert_eq!(error.file, "/h/config.toml", "{text:?}");
        assert_eq!(error.key, *key, "{text:?}");
        assert_eq!(error.line, Some(*line), "{text:?}");
        assert!(!error.what.is_empty() && !error.fix.is_empty(), "{text:?}");
    }
    Ok(())
}

#[test]
fn the_file_is_read_from_the_home_and_a_missing_one_is_the_defaults() -> Test {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let home = std::env::temp_dir().join(format!(
        "cbk-config-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&home)?;
    let result = (|| -> Test {
        assert_eq!(Config::load(&home)?, Config::default());
        fs::write(
            home.join("config.toml"),
            "[resources.class.heavy]\nmax_concurrent = 3\n",
        )?;
        assert_eq!(Config::load(&home)?.max_concurrent(&class("heavy")?), 3);
        fs::write(
            home.join("config.toml"),
            "[resources.class.heavy]\nmax_concurrent = 0\n",
        )?;
        let error = Config::load(&home).err().ok_or("a bad value is accepted")?;
        assert_eq!(error.code, codes::CONFIG);
        assert!(error.file.ends_with("config.toml"), "{}", error.file);
        assert_eq!(error.line, Some(2));
        // Not UTF-8.
        fs::write(home.join("config.toml"), [0xff, 0xfe, b'\n'])?;
        assert_eq!(
            Config::load(&home).err().map(|e| e.code),
            Some(codes::CONFIG)
        );
        Ok(())
    })();
    fs::remove_dir_all(&home).ok();
    result
}

#[test]
fn the_messages_are_clear_and_escaped() -> Test {
    let error = refused("\u{feff}[resources.class.heavy]\n")?;
    assert!(!error.what.contains('\u{feff}'), "{}", error.what);
    assert!(error.what.contains("byte order mark"), "{}", error.what);
    let error = refused("[resources.class]\nheavy = { max_concurrent = 2 }\n")?;
    assert!(
        error.what.contains("[resources.class.<name>]"),
        "{}",
        error.what
    );
    assert!(!error.what.contains("``"), "{}", error.what);
    Ok(())
}
