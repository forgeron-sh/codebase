//! The readiness probes of a service (DEC-0080, MIS-0122): a line of its output that holds a
//! text, a TCP port that accepts a connection, an `http://` URL that answers with a status below
//! 400. Only `std` is used: a connection, and a hand-written HTTP/1.0 `GET` of which only the
//! status line is read, with a second to connect and a second to answer.
//!
//! A probe attempt may take a second, and the scheduler's thread must never wait for it: a
//! [`Prober`] runs the attempts in a thread of its own, about every 100 ms, and
//! [`Prober::ready`] only reads what that thread found. A probe that has held stays held (the
//! `log` text has been seen; the others are asked once more only until they answer), and the
//! service is ready when every probe given has held.
//!
//! `log` is a literal substring tested on each whole line the task prints, before the line is
//! escaped for the terminal; the readers of the task's output call [`LogWatch::line`].

#![allow(dead_code, reason = "wired by the next commit of MIS-0122")]

use std::sync::Arc;

use codebase_run::Millis;

/// What a service says it is ready with: every probe given must hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Spec {
    pub(super) port: Option<u16>,
    pub(super) log: Option<String>,
    pub(super) http: Option<String>,
}

/// A line of output that holds a text, seen by the readers of a task's output.
pub(super) struct LogWatch;

impl LogWatch {
    pub(super) fn new(_text: &str) -> Self {
        Self
    }

    /// One whole line of the task's output, as its bytes (not escaped).
    pub(super) fn line(&self, _line: &[u8]) {}

    /// Whether a line held the text.
    pub(super) fn seen(&self) -> bool {
        false
    }
}

/// Whether `127.0.0.1:port` or `[::1]:port` accepts a connection now.
pub(super) fn port_open(_port: u16) -> bool {
    false
}

/// Whether the `http://` URL answers a `GET` with a status below 400 now: no redirect is
/// followed, only the status line is read.
pub(super) fn http_ok(_url: &str) -> bool {
    false
}

/// The thread that asks the probes, and what it found.
pub(super) struct Prober;

impl Prober {
    /// Starts asking; `watch` is the text of a `log` probe, fed by the output readers.
    pub(super) fn start(_spec: &Spec, _watch: Option<Arc<LogWatch>>) -> Self {
        Self
    }

    /// Whether every probe has held. Never blocks.
    pub(super) fn ready(&self) -> bool {
        false
    }
}

/// The probes as the line `ready (...)` says them: `port 3000, log "listening"`.
pub(super) fn describe(_spec: &Spec) -> String {
    String::new()
}

/// How long a probe attempt may take at most (connect, then the answer).
pub(super) const ATTEMPT: Millis = 2_000;

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    use super::*;

    /// Waits up to 5 s for `probe` to be true.
    fn eventually(probe: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if probe() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// A server that answers every connection with `answer` (read after the request line),
    /// or, with `None`, reads the request and never answers.
    fn serve(answer: Option<&'static str>) -> (u16, Arc<std::sync::atomic::AtomicBool>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = listener.local_addr().expect("an address").port();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        listener.set_nonblocking(true).expect("non-blocking");
        std::thread::spawn(move || {
            let mut held: Vec<TcpStream> = Vec::new();
            while !flag.load(std::sync::atomic::Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream.set_nonblocking(false).ok();
                        stream
                            .set_read_timeout(Some(Duration::from_secs(1)))
                            .ok();
                        let mut buffer = [0_u8; 1024];
                        let read = stream.read(&mut buffer).unwrap_or(0);
                        let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
                        assert!(request.starts_with("GET "), "{request}");
                        match answer {
                            Some(text) => {
                                stream.write_all(text.as_bytes()).ok();
                            }
                            None => held.push(stream),
                        }
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        (port, stop)
    }

    fn url(port: u16) -> String {
        format!("http://127.0.0.1:{port}/health?x=1")
    }

    #[test]
    fn a_port_is_ready_after_a_listener_appears_and_not_before() {
        // Find a free port, leave it closed, then open it.
        let port = {
            let probe = TcpListener::bind("127.0.0.1:0").expect("a free port");
            probe.local_addr().expect("an address").port()
        };
        assert!(!port_open(port));
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("the port again");
        assert!(port_open(port));
        drop(listener);
        assert!(!port_open(port));
    }

    #[test]
    fn a_port_that_listens_on_the_ipv6_loopback_only_is_open_too() {
        let Ok(listener) = TcpListener::bind("[::1]:0") else {
            return; // no IPv6 loopback on this machine
        };
        let port = listener.local_addr().expect("an address").port();
        assert!(port_open(port));
    }

    #[test]
    fn http_is_ready_on_200_and_on_302_and_follows_no_redirect() {
        for status in [
            "HTTP/1.0 200 OK\r\n\r\n",
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\n\r\n",
        ] {
            let (port, stop) = serve(Some(status));
            assert!(http_ok(&url(port)), "{status}");
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    #[test]
    fn http_is_not_ready_on_500_or_a_refused_connection_or_nonsense() {
        let (port, stop) = serve(Some("HTTP/1.1 500 Internal Server Error\r\n\r\n"));
        assert!(!http_ok(&url(port)));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let (port, stop) = serve(Some("HTTP/1.1 404 Not Found\r\n\r\n"));
        assert!(!http_ok(&url(port)));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let (port, stop) = serve(Some("not http at all\r\n\r\n"));
        assert!(!http_ok(&url(port)));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        // Closed: nothing listens there now.
        assert!(!http_ok(&url(port)));
        // Not a URL this probe reads.
        assert!(!http_ok("https://127.0.0.1:1/"));
        assert!(!http_ok("http://"));
    }

    #[test]
    fn a_slow_http_answer_is_bounded() {
        let (port, stop) = serve(None);
        let start = Instant::now();
        assert!(!http_ok(&url(port)));
        let took = start.elapsed();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(took >= Duration::from_millis(500), "{took:?}");
        assert!(took < Duration::from_millis(ATTEMPT), "{took:?}");
    }

    #[test]
    fn a_log_text_is_seen_on_a_whole_line_split_across_two_reads() {
        let watch = LogWatch::new("listening on");
        watch.line(b"starting");
        assert!(!watch.seen());
        // The reader hands a line once it is whole, whatever the reads were: the same text
        // as two halves of one line is one call with the whole line.
        let mut line = b"server is listen".to_vec();
        line.extend_from_slice(b"ing on 3000");
        watch.line(&line);
        assert!(watch.seen());
    }

    #[test]
    fn a_half_line_is_not_a_line() {
        let watch = LogWatch::new("listening on");
        watch.line(b"server is listen");
        watch.line(b"ing on 3000");
        assert!(!watch.seen());
    }

    #[test]
    fn a_log_text_is_matched_on_the_raw_line_not_on_the_escaped_one() {
        // The terminal sees `a\u{1b}[31mred`: the raw line holds an escape character.
        let watch = LogWatch::new("\\u{1b}");
        watch.line(b"a\x1b[31mred");
        assert!(!watch.seen());
        let raw = LogWatch::new("\u{1b}[31mred");
        raw.line(b"a\x1b[31mred");
        assert!(raw.seen());
        // Not UTF-8: still a line, matched on what is valid.
        let loose = LogWatch::new("ready");
        loose.line(b"\xff\xfe ready \xff");
        assert!(loose.seen());
    }

    #[test]
    fn the_probes_are_all_required() {
        let port = {
            let probe = TcpListener::bind("127.0.0.1:0").expect("a free port");
            probe.local_addr().expect("an address").port()
        };
        let watch = Arc::new(LogWatch::new("up"));
        let spec = Spec {
            port: Some(port),
            log: Some("up".to_owned()),
            http: None,
        };
        let prober = Prober::start(&spec, Some(Arc::clone(&watch)));
        // Neither: not ready.
        std::thread::sleep(Duration::from_millis(300));
        assert!(!prober.ready());
        // The log only: not ready.
        watch.line(b"it is up");
        std::thread::sleep(Duration::from_millis(300));
        assert!(!prober.ready());
        // Both: ready.
        let _listener = TcpListener::bind(("127.0.0.1", port)).expect("the port again");
        assert!(eventually(|| prober.ready()));
    }

    #[test]
    fn a_service_with_no_answer_is_never_ready_and_each_probe_is_polled_often() {
        let (port, stop) = serve(None);
        let spec = Spec {
            port: None,
            log: None,
            http: Some(url(port)),
        };
        let prober = Prober::start(&spec, None);
        std::thread::sleep(Duration::from_millis(1500));
        assert!(!prober.ready());
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        // A probe polled every 100 ms sees a listener within a second of its appearing.
        let port = {
            let probe = TcpListener::bind("127.0.0.1:0").expect("a free port");
            probe.local_addr().expect("an address").port()
        };
        let spec = Spec {
            port: Some(port),
            ..Spec::default()
        };
        let prober = Prober::start(&spec, None);
        std::thread::sleep(Duration::from_millis(250));
        assert!(!prober.ready());
        let _listener = TcpListener::bind(("127.0.0.1", port)).expect("the port again");
        let start = Instant::now();
        assert!(eventually(|| prober.ready()));
        assert!(start.elapsed() < Duration::from_millis(1000));
    }

    #[test]
    fn the_probes_are_described_for_the_ready_line() {
        let spec = Spec {
            port: Some(3000),
            log: Some("listening".to_owned()),
            http: Some("http://127.0.0.1:3000/".to_owned()),
        };
        assert_eq!(
            describe(&spec),
            "port 3000, log \"listening\", http http://127.0.0.1:3000/"
        );
        assert_eq!(
            describe(&Spec {
                log: Some("up".to_owned()),
                ..Spec::default()
            }),
            "log \"up\""
        );
    }
}
