//! Local fake HTTP server for connector tests (T-CN-929). Test helper, not a product feature.
//!
//! It binds `127.0.0.1` on a free port, answers each request from a list of [`Reply`] values,
//! and keeps what it received. It never connects out. Dropping it stops the listener thread.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// What the fake server does for one connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// Answer with this status and body.
    Status(u16, String),
    /// Read the whole request, then close the socket without any answer.
    CloseWithoutAnswer,
}

/// One request the server received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Recorded {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// A fake HTTP server on this computer.
pub struct FakeHttpServer {
    addr: SocketAddr,
    seen: Arc<Mutex<Vec<Recorded>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FakeHttpServer {
    /// Start on a free loopback port. Replies are used oldest first; when they run out, the
    /// server answers `500`.
    pub fn start(replies: Vec<Reply>) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        let seen: Arc<Mutex<Vec<Recorded>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (seen_t, stop_t) = (seen.clone(), stop.clone());
        let mut replies: std::collections::VecDeque<Reply> = replies.into();
        let thread = std::thread::spawn(move || {
            for conn in listener.incoming() {
                if stop_t.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(mut stream) = conn else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                if let Some(rec) = read_request(&mut stream) {
                    seen_t.lock().unwrap().push(rec);
                }
                let reply = replies
                    .pop_front()
                    .unwrap_or(Reply::Status(500, "{}".to_string()));
                if let Reply::Status(code, body) = reply {
                    let msg = format!(
                        "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(msg.as_bytes());
                }
            }
        });
        Ok(Self {
            addr,
            seen,
            stop,
            thread: Some(thread),
        })
    }

    /// `http://127.0.0.1:<port>`, no trailing slash.
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Every request received so far.
    pub fn requests(&self) -> Vec<Recorded> {
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for FakeHttpServer {
    fn drop(&mut self) {
        end(self.addr, &self.stop, self.thread.take());
    }
}

/// Ends the thread of a fake server. It waits for a connection, so one is made to wake it up. That
/// connection can fail when the computer is busy, so it is tried again; after two seconds the thread
/// is left alone, because a test that waits for ever stops every other test run on this computer.
pub(crate) fn end(addr: SocketAddr, stop: &AtomicBool, thread: Option<JoinHandle<()>>) {
    stop.store(true, Ordering::SeqCst);
    let Some(thread) = thread else { return };
    for _ in 0..200 {
        let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(100));
        if thread.is_finished() {
            let _ = thread.join();
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Recorded> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    let head_end = loop {
        if let Some(i) = find(&buf, b"\r\n\r\n") {
            break i;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 || buf.len() > 128 * 1024 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let path = first.next()?.to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    let length: usize = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    Some(Recorded {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body).to_string(),
    })
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_cannot_be_woken_does_not_stop_the_tests() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let nobody = listener.local_addr().unwrap();
        drop(listener);
        let stop = AtomicBool::new(false);
        let stuck = std::thread::spawn(|| std::thread::park_timeout(Duration::from_secs(60)));
        let start = std::time::Instant::now();
        end(nobody, &stop, Some(stuck));
        assert!(start.elapsed() < Duration::from_secs(30));
        assert!(stop.load(Ordering::SeqCst));
    }

    #[test]
    fn a_server_ends_with_its_thread() {
        let start = std::time::Instant::now();
        for _ in 0..20 {
            drop(FakeHttpServer::start(vec![]).unwrap());
        }
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
