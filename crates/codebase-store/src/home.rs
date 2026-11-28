//! Where the store is, and whether the network is off: the only reads of the environment in
//! this crate.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::error::{StoreError, codes};

/// The variable that moves the home of the store.
pub const HOME_VARIABLE: &str = "CODEBASE_HOME";

/// The variable of the default home's base: the user's home on Unix, the local application
/// data on Windows.
#[cfg(not(windows))]
const BASE_VARIABLE: &str = "HOME";
#[cfg(windows)]
const BASE_VARIABLE: &str = "LOCALAPPDATA";

/// The default home under its base (design/05 section 7).
#[cfg(not(windows))]
const UNDER_BASE: &[&str] = &[".local", "share", "codebase"];
#[cfg(windows)]
const UNDER_BASE: &[&str] = &["codebase"];

/// The home of the store: `argument` when given, else `CODEBASE_HOME`, else
/// `~/.local/share/codebase` (`%LOCALAPPDATA%\codebase` on Windows). An empty variable counts
/// as unset.
///
/// # Errors
///
/// The home chosen is not an absolute path, or there is no base for the default one
/// ([`codes::HOME`]).
pub fn home_from_env(argument: Option<&Path>) -> Result<PathBuf, StoreError> {
    resolve(
        argument,
        std::env::var_os(HOME_VARIABLE),
        std::env::var_os(BASE_VARIABLE),
    )
}

/// True when `CODEBASE_OFFLINE` is `1`: the value of `Options::offline` a command gives when
/// it has no `--offline` flag of its own.
#[must_use]
pub fn offline_from_env() -> bool {
    codebase_fetch::offline_in_env()
}

/// Refuses a home that is not an absolute path, as [`home_from_env`] does: every function of
/// the store that is given a home checks it before it reads or writes anything.
pub(crate) fn check_home(home: &Path) -> Result<(), StoreError> {
    if home.is_absolute() {
        return Ok(());
    }
    Err(StoreError::new(
        codes::HOME,
        "the home of the tool store given is not an absolute path",
        "a relative home would move with the current directory, and two runs would use two stores",
        format!(
            "pass an absolute path, such as the one `home_from_env` returns, or set `{HOME_VARIABLE}` to one"
        ),
        "home",
        "",
    ))
}

fn resolve(
    argument: Option<&Path>,
    variable: Option<OsString>,
    base: Option<OsString>,
) -> Result<PathBuf, StoreError> {
    let non_empty = |value: Option<OsString>| value.filter(|text| !text.is_empty());
    let (home, from) = if let Some(path) = argument {
        (path.to_path_buf(), "the argument")
    } else if let Some(value) = non_empty(variable) {
        (PathBuf::from(value), HOME_VARIABLE)
    } else if let Some(value) = non_empty(base) {
        let mut path = PathBuf::from(value);
        path.extend(UNDER_BASE);
        (path, BASE_VARIABLE)
    } else {
        return Err(StoreError::new(
            codes::HOME,
            format!(
                "the home of the tool store cannot be found: neither `{HOME_VARIABLE}` nor `{BASE_VARIABLE}` is set"
            ),
            "the store is under one directory per user, named by the environment",
            format!("set `{HOME_VARIABLE}` to an absolute path"),
            HOME_VARIABLE,
            "",
        ));
    };
    if home.is_absolute() {
        Ok(home)
    } else {
        Err(StoreError::new(
            codes::HOME,
            format!("the home of the tool store given by {from} is not an absolute path"),
            "a relative home would move with the current directory, and two runs would use two stores",
            format!("set `{HOME_VARIABLE}` to an absolute path"),
            from,
            "",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn absolute(path: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!("C:\\{path}"))
        } else {
            PathBuf::from(format!("/{path}"))
        }
    }

    #[test]
    fn the_argument_wins_then_the_variable_then_the_default() {
        let arg = absolute("arg");
        let var = absolute("var");
        let base = absolute("base");
        let got = resolve(
            Some(&arg),
            Some(var.clone().into()),
            Some(base.clone().into()),
        );
        assert_eq!(got, Ok(arg));
        let got = resolve(None, Some(var.clone().into()), Some(base.clone().into()));
        assert_eq!(got, Ok(var));
        let got = resolve(None, Some(OsString::new()), Some(base.clone().into()));
        let mut expected = base;
        expected.extend(UNDER_BASE);
        assert_eq!(got, Ok(expected));
    }

    #[test]
    fn a_relative_or_missing_home_is_refused() {
        let got = resolve(None, Some("relative".into()), None);
        assert_eq!(got.map_err(|e| e.code()), Err(codes::HOME));
        let got = resolve(None, None, None);
        assert_eq!(got.map_err(|e| e.code()), Err(codes::HOME));
    }
}
