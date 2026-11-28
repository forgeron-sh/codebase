//! A loopback HTTP server written with `std::net` that serves fixed files and counts the
//! requests of each path.

use std::collections::BTreeMap;
use std::error::Error;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

type Counts = Arc<Mutex<BTreeMap<String, usize>>>;

pub struct Server {
    port: u16,
    counts: Counts,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl Server {
    /// Serves `files` (`/name` to bytes) after waiting `delay` before each answer; any other
    /// path is a `404`.
    pub fn start(files: Vec<(String, Vec<u8>)>, delay: Duration) -> Result<Self, Box<dyn Error>> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let counts: Counts = Arc::new(Mutex::new(BTreeMap::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let files: Arc<BTreeMap<String, Vec<u8>>> = Arc::new(files.into_iter().collect());
        let accept = {
            let (counts, stop) = (counts.clone(), stop.clone());
            thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let (counts, files) = (counts.clone(), files.clone());
                            thread::spawn(move || answer(stream, &files, &counts, delay));
                        }
                        Err(_) => thread::sleep(Duration::from_millis(5)),
                    }
                }
            })
        };
        Ok(Self {
            port,
            counts,
            stop,
            accept: Some(accept),
        })
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    /// The requests of `path` so far.
    pub fn count(&self, path: &str) -> usize {
        self.counts
            .lock()
            .map(|counts| counts.get(path).copied().unwrap_or(0))
            .unwrap_or(usize::MAX)
    }
}

fn answer(
    mut stream: TcpStream,
    files: &BTreeMap<String, Vec<u8>>,
    counts: &Counts,
    delay: Duration,
) {
    drop(stream.set_nonblocking(false));
    drop(stream.set_read_timeout(Some(Duration::from_secs(10))));
    let mut request = Vec::new();
    let mut buffer = [0_u8; 1024];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(read) => request.extend_from_slice(buffer.get(..read).unwrap_or_default()),
        }
    }
    let text = String::from_utf8_lossy(&request);
    let path = text.split(' ').nth(1).unwrap_or("").to_owned();
    if let Ok(mut counts) = counts.lock() {
        *counts.entry(path.clone()).or_insert(0) += 1;
    }
    thread::sleep(delay);
    let reply = match files.get(&path) {
        Some(body) => {
            let mut reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .into_bytes();
            reply.extend_from_slice(body);
            reply
        }
        None => {
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
        }
    };
    drop(stream.write_all(&reply));
    drop(stream.flush());
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(accept) = self.accept.take() {
            drop(accept.join());
        }
    }
}
