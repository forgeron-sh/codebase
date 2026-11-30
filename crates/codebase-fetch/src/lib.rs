//! Fetch a tool: download the artifact a manifest names for a platform, check it against the
//! lock, extract it into a directory it is given, refusing every hostile archive
//! (design/05 section 5, design/07 section 6). It makes a lock entry from a download. It does
//! not install into a store, does not write `codebase.lock`, reads no repository and verifies
//! no signature or provenance.

mod download;
mod error;
mod extract;
mod limits;
mod transport;
mod url;
mod verify;

pub use download::{Downloaded, fetch, fetch_limited};
pub use error::{FetchError, codes};
pub use extract::{EXTRACTABLE, can_extract, extract};
pub use limits::{Limits, OFFLINE_VARIABLE, Options, offline_in_env};
pub use transport::{HttpTransport, Response, Transport, TransportError, UrlPolicy};
pub use verify::{NewEntry, create_entry, verify_against_lock};
