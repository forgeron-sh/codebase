//! The error codes of `codebase exec`, of the toolchain identity and of `codebase doctor`
//! (MIS-0023), `CBK-0507` onwards, after those of the store. Every code is described once in
//! `docs/exec.md`. The store's own codes are in [`crate::codes`] and `docs/store.md`.

/// The tree installed for a tool is not the archive of its lock entry, or the lock has no
/// entry of the tool at its version for the platform.
pub const TREE_NOT_LOCKED: &str = "CBK-0507";
/// A file a toolchain entry is read `from` cannot be read, is not a file of the repository, or
/// holds no pin the identity can read.
pub const NATIVE_PIN: &str = "CBK-0508";
/// The command is not on the PATH `codebase exec` built.
pub const COMMAND_NOT_FOUND: &str = "CBK-0509";
/// The command was found and could not be started, or its PATH could not be built.
pub const COMMAND_NOT_STARTED: &str = "CBK-0510";
/// The command was stopped by a signal.
pub const SIGNAL: &str = "CBK-0511";
/// The home of the tool store cannot be used: not a directory, not writable, no free space.
pub const HOME_UNUSABLE: &str = "CBK-0512";
/// `cargo` is not on PATH, or is not the rustup proxy.
pub const CARGO_NOT_RUSTUP: &str = "CBK-0513";
/// `GOSUMDB=off`: Go toolchain downloads fail.
pub const GOSUMDB_OFF: &str = "CBK-0514";
/// The CPU has no SSE4.2, which Bun needs.
pub const NO_SSE42: &str = "CBK-0515";
/// A proxy variable is set to a value whose host cannot be read.
pub const PROXY_UNREADABLE: &str = "CBK-0516";

/// Every code of `docs/exec.md`, in order.
pub const ALL: [&str; 10] = [
    TREE_NOT_LOCKED,
    NATIVE_PIN,
    COMMAND_NOT_FOUND,
    COMMAND_NOT_STARTED,
    SIGNAL,
    HOME_UNUSABLE,
    CARGO_NOT_RUSTUP,
    GOSUMDB_OFF,
    NO_SSE42,
    PROXY_UNREADABLE,
];
