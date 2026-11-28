//! A transport that serves a fixed table of URLs from memory, and remembers the requests.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;

use codebase_fetch::{Limits, Response, Transport, TransportError, UrlPolicy};

pub enum Reply {
    Ok(Vec<u8>),
    Redirect(String),
    /// A 302 without a `Location`.
    RedirectWithoutTarget,
}

#[derive(Default)]
pub struct Memory {
    routes: HashMap<String, Reply>,
    log: Mutex<Vec<String>>,
}

impl Memory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn route(mut self, url: &str, reply: Reply) -> Self {
        self.routes.insert(url.to_owned(), reply);
        self
    }

    pub fn requests(&self) -> Vec<String> {
        self.log.lock().map(|log| log.clone()).unwrap_or_default()
    }
}

impl Transport for Memory {
    fn policy(&self) -> UrlPolicy {
        UrlPolicy::HttpsOnly
    }

    fn get(&self, url: &str, _limits: &Limits) -> Result<Response, TransportError> {
        if let Ok(mut log) = self.log.lock() {
            log.push(url.to_owned());
        }
        let (status, location, bytes) = match self.routes.get(url) {
            Some(Reply::Ok(bytes)) => (200, None, bytes.clone()),
            Some(Reply::Redirect(to)) => (302, Some(to.clone()), Vec::new()),
            Some(Reply::RedirectWithoutTarget) => (302, None, Vec::new()),
            None => (404, None, Vec::new()),
        };
        Ok(Response {
            status,
            location,
            content_length: u64::try_from(bytes.len()).ok(),
            body: Box::new(Cursor::new(bytes)),
        })
    }
}
