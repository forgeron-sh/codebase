//! The tool store (design/05 section 7): installs a tool that the lock describes into
//! `$CODEBASE_HOME/tools/<name>/<version>/<platform>/`, once per machine, and says where its
//! binaries are. An install is atomic (a tree is complete under its final name or absent), two
//! processes installing the same tool coordinate through a per-tool file lock, and the verified
//! archives are kept in `tools/.downloads/` for offline installs. Downloading, verifying and
//! extracting are `codebase-fetch`'s; this crate runs no process and adds no command.

mod clean;
mod error;
pub mod exec_codes;
mod home;
mod identity;
mod install;
mod latest;
mod layout;
mod lock;
mod releases;
mod tree;

pub use clean::clean_temporary;
pub use error::{StoreError, codes};
pub use home::{HOME_VARIABLE, home_from_env, offline_from_env};
pub use identity::{IDENTITY_FORMAT, Identity, IdentityTool, NativeFile, identity};
pub use install::{
    BinPath, Installed, Options, Outcome, Sha256, Stage, gc_downloads, install, installed_archive,
    locate,
};
pub use latest::{
    IndexAnswer, MAX_INDEX_BYTES, latest_in_index, latest_in_index_cached, latest_in_tags,
    latest_in_tags_cached, newest_release,
};
pub use layout::MARKER;
pub use releases::{
    DEFAULT_GITHUB_API, GITHUB_API_VARIABLE, RELEASE_CACHE_AGE, Release, escape_control,
    github_api_from_env, is_plain_version, latest_release, latest_release_cached,
};
