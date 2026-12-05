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

/// MIS-0055: `[cache]` has two keys, `enabled` (a bool) and `max_size` (a size in a string).
/// The same reader reads them, with the same rules: what it does not read is CBK-0537.
#[test]
fn the_cache_table_holds_enabled_and_max_size() -> Test {
    let config = Config::parse("", "/h/config.toml")?;
    assert_eq!(config.cache_enabled(), None);
    assert_eq!(config.cache_max_size(), None);
    let text = "[resources.class.heavy]\nmax_concurrent = 2\n\n[cache] # experimental\nenabled = true # on\nmax_size = \"20GiB\"\n";
    let config = Config::parse(text, "/h/config.toml")?;
    assert_eq!(config.cache_enabled(), Some(true));
    assert_eq!(config.cache_max_size(), Some(20 * 1024 * 1024 * 1024));
    assert_eq!(config.max_concurrent(&class("heavy")?), 2);
    let config = Config::parse("[cache]\nenabled = false\n", "/h/config.toml")?;
    assert_eq!(config.cache_enabled(), Some(false));
    assert_eq!(config.cache_max_size(), None);
    // The tables come in any order.
    let config = Config::parse(
        "[cache]\nmax_size = \"512MiB\"\n[resources.class.a]\nmax_concurrent = 3\n",
        "/h/config.toml",
    )?;
    assert_eq!(config.cache_max_size(), Some(512 * 1024 * 1024));
    assert_eq!(config.max_concurrent(&class("a")?), 3);
    Ok(())
}

#[test]
fn the_sizes_are_a_number_and_a_unit() -> Test {
    let size = |text: &str| -> Result<Option<u64>, Box<dyn Error>> {
        Ok(Config::parse(&format!("[cache]\nmax_size = \"{text}\"\n"), "/h/c")?.cache_max_size())
    };
    assert_eq!(size("1B")?, Some(1));
    assert_eq!(size("3KiB")?, Some(3 * 1024));
    assert_eq!(size("2MiB")?, Some(2 * 1024 * 1024));
    assert_eq!(size("10GiB")?, Some(10 * 1024 * 1024 * 1024));
    assert_eq!(size("1TiB")?, Some(1024 * 1024 * 1024 * 1024));
    assert_eq!(size("5KB")?, Some(5_000));
    assert_eq!(size("5MB")?, Some(5_000_000));
    assert_eq!(size("5GB")?, Some(5_000_000_000));
    assert_eq!(size("1TB")?, Some(1_000_000_000_000));
    Ok(())
}

#[test]
fn what_the_cache_table_does_not_read_is_an_error_with_its_key_and_line() -> Test {
    let cases: &[(&str, &str, usize)] = &[
        // A key the table does not have.
        ("[cache]\nenable = true\n", "cache.enable", 2),
        (
            "[cache]\nmax_size = \"1GiB\"\nroot = \"/x\"\n",
            "cache.root",
            3,
        ),
        // A bool is `true` or `false`, bare.
        ("[cache]\nenabled = \"true\"\n", "cache.enabled", 2),
        ("[cache]\nenabled = yes\n", "cache.enabled", 2),
        ("[cache]\nenabled = 1\n", "cache.enabled", 2),
        ("[cache]\nenabled =\n", "cache.enabled", 2),
        // A size is a string: a number and a unit.
        ("[cache]\nmax_size = 10\n", "cache.max_size", 2),
        ("[cache]\nmax_size = \"10\"\n", "cache.max_size", 2),
        ("[cache]\nmax_size = \"GiB\"\n", "cache.max_size", 2),
        ("[cache]\nmax_size = \"10 GiB\"\n", "cache.max_size", 2),
        ("[cache]\nmax_size = \"10gib\"\n", "cache.max_size", 2),
        ("[cache]\nmax_size = \"10XiB\"\n", "cache.max_size", 2),
        ("[cache]\nmax_size = \"0GiB\"\n", "cache.max_size", 2),
        ("[cache]\nmax_size = \"-1GiB\"\n", "cache.max_size", 2),
        ("[cache]\nmax_size = \"1.5GiB\"\n", "cache.max_size", 2),
        ("[cache]\nmax_size = \"010GiB\"\n", "cache.max_size", 2),
        ("[cache]\nmax_size = \"10GiB\n", "cache.max_size", 2),
        ("[cache]\nmax_size = '10GiB'\n", "cache.max_size", 2),
        // Over what a `u64` holds.
        (
            "[cache]\nmax_size = \"99999999999999999999B\"\n",
            "cache.max_size",
            2,
        ),
        ("[cache]\nmax_size = \"20000000TiB\"\n", "cache.max_size", 2),
        // Twice the same.
        ("[cache]\n[cache]\n", "cache", 2),
        (
            "[cache]\nenabled = true\nenabled = false\n",
            "cache.enabled",
            3,
        ),
        (
            "[cache]\nmax_size = \"1GiB\"\nmax_size = \"2GiB\"\n",
            "cache.max_size",
            3,
        ),
        // Sub-tables and arrays of tables.
        ("[cache.remote]\n", "cache.remote", 1),
        ("[[cache]]\n", "", 1),
    ];
    for (text, key, line) in cases {
        let error = refused(text)?;
        assert_eq!(error.code, codes::CONFIG, "{text:?}");
        assert_eq!(error.key, *key, "{text:?}");
        assert_eq!(error.line, Some(*line), "{text:?}");
        assert!(!error.what.is_empty() && !error.fix.is_empty(), "{text:?}");
    }
    Ok(())
}

#[test]
fn a_key_before_any_table_is_still_refused() -> Test {
    let error = refused("enabled = true\n")?;
    assert_eq!(error.key, "enabled");
    assert_eq!(error.line, Some(1));
    Ok(())
}

/// MIS-0070: the `[remote]` table, its defaults and each of its errors.
#[test]
fn the_remote_table_has_defaults_and_is_strict() -> Test {
    use codebase_broker::{DEFAULT_TRUSTED_REF, RemoteWrite};
    assert_eq!(Config::parse("", "/h/config.toml")?.remote(), None);
    let config = Config::parse(
        "[remote]\nendpoint = \"grpcs://cache.example.com:443\"\n",
        "/h/config.toml",
    )?;
    let remote = config.remote().ok_or("no remote")?;
    assert_eq!(remote.endpoint, "grpcs://cache.example.com:443");
    assert_eq!(remote.instance, "");
    assert_eq!(remote.authorization_env, None);
    assert_eq!(remote.write, RemoteWrite::Trusted);
    assert_eq!(remote.trusted_refs, vec![DEFAULT_TRUSTED_REF.to_owned()]);
    let text = "[cache]\nenabled = true\n[remote] # shared\nendpoint = \"grpc://10.0.0.5:9092\"\ninstance = \"main\"\nauthorization_env = \"CODEBASE_REMOTE_AUTH\"\nwrite = \"never\"\ntrusted_refs = [\"refs/heads/main\", \"refs/heads/release\"]\n";
    let config = Config::parse(text, "/h/config.toml")?;
    let remote = config.remote().ok_or("no remote")?;
    assert_eq!(remote.instance, "main");
    assert_eq!(
        remote.authorization_env.as_deref(),
        Some("CODEBASE_REMOTE_AUTH")
    );
    assert_eq!(remote.write, RemoteWrite::Never);
    assert_eq!(remote.trusted_refs.len(), 2);
    let bad = [
        ("[remote]\n", "no `endpoint`"),
        ("[remote]\nendpoint = \"http://a:1\"\n", "remote.endpoint"),
        ("[remote]\nendpoint = \"grpc://a\"\n", "remote.endpoint"),
        ("[remote]\nendpoint = \"grpc://a:1/x\"\n", "remote.endpoint"),
        (
            "[remote]\nendpoint = \"grpc://a:1\"\nendpoint = \"grpc://a:1\"\n",
            "written twice",
        ),
        (
            "[remote]\nendpoint = \"grpc://a:1\"\n[remote]\n",
            "written twice",
        ),
        (
            "[remote]\nendpoint = \"grpc://a:1\"\nwrite = \"always\"\n",
            "remote.write",
        ),
        (
            "[remote]\nendpoint = \"grpc://a:1\"\nauthorization_env = \"a b\"\n",
            "remote.authorization_env",
        ),
        (
            "[remote]\nendpoint = \"grpc://a:1\"\nauthorization = \"secret\"\n",
            "not read by this version",
        ),
        (
            "[remote]\nendpoint = \"grpc://a:1\"\ntrusted_refs = [\"main\"]\n",
            "remote.trusted_refs",
        ),
        (
            "[remote]\nendpoint = \"grpc://a:1\"\ntrusted_refs = \"refs/heads/main\"\n",
            "remote.trusted_refs",
        ),
    ];
    for (text, expected) in bad {
        let error = Config::parse(text, "/h/config.toml").err().ok_or(text)?;
        assert_eq!(error.code, "CBK-0537", "{text}");
        let shown = format!("{} {}", error.what, error.key);
        assert!(shown.contains(expected), "{text}: {shown}");
    }
    Ok(())
}
