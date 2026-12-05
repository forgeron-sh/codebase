//! The resource broker of `codebase run` (design/06 section 10, DEC-0023, MIS-0027): a task
//! whose `resources.class` is named takes a slot of that class, shared by every Codebase
//! process of the machine. A slot is a file, `$CODEBASE_HOME/locks/slots/<class>.<n>.lock`,
//! locked with the advisory lock of `std` (`flock` on Unix, `LockFileEx` on Windows) for as
//! long as the task runs; the operating system releases it when the process ends, however it
//! ends. There is no daemon.
//!
//! This crate owns the slot files, the holder files beside them and the configuration of the
//! classes, and nothing else: it starts no process and schedules nothing.

mod class;
pub mod codes;
mod config;
mod error;
mod slot;

pub use class::{ClassName, InvalidClass};
pub use config::{
    CONFIG_FILE, Config, DEFAULT_MAX, DEFAULT_TRUSTED_REF, RemoteConfig, RemoteWrite,
};
pub use error::{BrokerError, Detail};
pub use slot::{
    Holder, Slot, Taken, elapsed_text, holder, holder_path, slot_path, slots_dir, try_take,
    worktree_label,
};
