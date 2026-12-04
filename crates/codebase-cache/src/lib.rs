//! The task key, schema 1, and the record of a task's result (MIS-0054, DEC-0054, DEC-0060).
//!
//! Two modules, both pure: no file, no process, no clock.
//!
//! - [`key`]: the components of DEC-0060 4 as typed values, their canonical encoding, the
//!   preimage and the SHA-256 digest, and the `codebase-key/1` report of `codebase explain hash`.
//! - [`record`]: the REAPI v2 messages of DEC-0054, `ActionResult` and what it holds, and the
//!   `Action`, `Command` and `Directory` whose digest is a pure function of the key.
//!
//! The store, hits and restores are MIS-0055's.

pub mod key;
pub mod record;
pub mod store;
