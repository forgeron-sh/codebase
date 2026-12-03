//! MIS-0040 stub.

use std::fmt;
use std::time::Duration;

pub const DEFAULT_API_URL: &str = "https://api.github.com";
pub const API_VERSION: &str = "2026-03-10";
pub const MESSAGE_MAX_CHARS: usize = 200;

pub mod codes {
    pub const MISSING_INPUT: &str = "CBK-0542";
    pub const NOT_PERMITTED: &str = "CBK-0543";
    pub const API_FAILED: &str = "CBK-0544";
    pub const PARTIAL: &str = "CBK-0545";
    pub const BASE_URL: &str = "CBK-0546";
}

#[derive(PartialEq, Eq)]
pub struct Token(String);

impl Token {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Option<Self> {
        Some(Self(value.into()))
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub trait Sleeper {
    fn sleep(&self, duration: Duration);
}

#[derive(Debug)]
pub struct ClientError {
    pub code: &'static str,
    pub message: String,
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ClientError {}

pub struct Client {
    token: Token,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.token)
    }
}

pub struct Bodies<'a> {
    pub create: &'a str,
    pub updates: &'a [String],
    pub complete: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fallback {
    pub code: &'static str,
    pub reason: String,
    pub sent_updates: usize,
    pub created: bool,
    pub completed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Posting {
    Posted { id: u64 },
    Fallback(Fallback),
}

impl Client {
    /// Stub.
    ///
    /// # Errors
    ///
    /// Never yet.
    pub fn new(
        _base_url: &str,
        token: Token,
        _sleeper: Box<dyn Sleeper>,
    ) -> Result<Self, ClientError> {
        Ok(Self { token })
    }

    /// Stub.
    ///
    /// # Errors
    ///
    /// Never yet.
    pub fn loopback_for_tests(
        _base_url: &str,
        token: Token,
        _sleeper: Box<dyn Sleeper>,
        _port: u16,
    ) -> Result<Self, ClientError> {
        Ok(Self { token })
    }

    /// Stub.
    #[must_use]
    pub fn post_check_run(&self, _repository: &str, _bodies: &Bodies<'_>) -> Posting {
        Posting::Posted { id: 0 }
    }
}
