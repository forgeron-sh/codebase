//! The task key, schema 1, the record of a task's result and the local store (MIS-0054,
//! MIS-0055, DEC-0054, DEC-0060, DEC-0061).
//!
//! Three modules; the first two are pure: no file, no process, no clock.
//!
//! - [`key`]: the components of DEC-0060 4 as typed values, their canonical encoding, the
//!   preimage and the SHA-256 digest, and the `codebase-key/1` report of `codebase explain hash`.
//! - [`record`]: the REAPI v2 messages of DEC-0054, `ActionResult` and what it holds, and the
//!   `Action`, `Command` and `Directory` whose digest is a pure function of the key.
//!
//! - [`stat`]: the stat cache, the digests of the files of a worktree kept under the home while
//!   their stat is the same (MIS-0067); pure but for the one file it is given.
//! - [`store`]: the machine-wide store under `$CODEBASE_HOME/cache`: content-addressed blobs and
//!   records written atomically and read verified, the store lock, the keys of the last records.
//!   It reads and writes files under that directory and nothing else; what a hit restores, and
//!   what a run captures, is the binary's.

pub mod key;
pub mod record;
pub mod size;
pub mod stat;
pub mod store;
pub mod verify;
