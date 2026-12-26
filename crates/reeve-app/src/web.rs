//! The web door (T-PL-953): the program's own screens and data, for this computer only.
//!
//! **The fact that makes it safe:** a call is answered only when it carries the key, and the key is
//! never in a cookie, an address or a log. Another website can make the browser call this address,
//! but it cannot know the key, cannot add the header without a question that is refused, and
//! cannot read an answer.
//!
//! Every check runs on the head of the call, before its body is read. One connection is one call
//! on its own thread, so a call that hangs stops nobody else.

use crate::api::{ErrorCode, Problem, Refusal, Tongue};
use serde::Serialize;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const KEY_HEADER: &str = "x-reeve-key";
/// The id of one press. Every change has one ([`crate::presses`]).
pub const PRESS_HEADER: &str = "x-reeve-press";
const MAX_HEAD: usize = 16 * 1024;
pub const MAX_BODY: usize = 64 * 1024;
/// For the whole call, not for one read.
const PATIENCE: Duration = Duration::from_secs(5);
const MAX_OPEN: usize = 64;
/// Only the program's own files, no inline script, never inside another page.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// One call that passed the door.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub method: Method,
    /// Without `/api/v1` and without the query, for example `/people/K01`.
    pub path: String,
    pub lang: Tongue,
    /// The id of the press. The door lets no change in without one.
    pub press: Option<String>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub kind: &'static str,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json<T: Serialize>(status: u16, value: &T) -> Reply {
        match serde_json::to_vec(value) {
            Ok(body) => Reply {
                status,
                kind: "application/json; charset=utf-8",
                body,
            },
            Err(_) => Reply {
                status: 500,
                kind: "application/json; charset=utf-8",
                body: b"{}".to_vec(),
            },
        }
    }

    pub fn refuse(lang: Tongue, code: ErrorCode, message: [&str; 2], next: [&str; 2]) -> Reply {
        let one = |[en, id]: [&str; 2]| match lang {
            Tongue::En => en.to_string(),
            Tongue::Id => id.to_string(),
        };
        let refusal = Refusal {
            error: Problem {
                code,
                message: one(message),
                next_step: one(next),
                reason: None,
                ask: None,
            },
        };
        Reply::json(status_of(code), &refusal)
    }
}

/// The one HTTP status for each refusal.
pub fn status_of(code: ErrorCode) -> u16 {
    match code {
        ErrorCode::BadRequest => 400,
        ErrorCode::NotYours => 401,
        ErrorCode::CodeWrong => 403,
        ErrorCode::NotFound => 404,
        ErrorCode::SetupFirst | ErrorCode::Changed => 409,
        ErrorCode::NotAccepted | ErrorCode::Asked => 422,
        ErrorCode::Locked => 423,
        ErrorCode::CodeLocked => 429,
        ErrorCode::Stopped => 503,
    }
}

/// What is behind the door.
pub trait Rooms: Send + Sync + 'static {
    fn answer(&self, call: &Call) -> Reply;
    /// One of the program's own files, by its exact address.
    fn screen(&self, path: &str) -> Option<Reply>;
}

/// The door of one start of the program.
pub struct Door {
    listener: TcpListener,
    port: u16,
    key: String,
}

impl Door {
    /// Opens on 127.0.0.1. Port 0 takes a free one.
    pub fn open(port: u16) -> std::io::Result<Door> {
        let mut secret = [0u8; 32];
        getrandom::getrandom(&mut secret).map_err(|e| std::io::Error::other(e.to_string()))?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port();
        let key = secret.iter().map(|b| format!("{b:02x}")).collect();
        Ok(Door {
            listener,
            port,
            key,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Where the owner's browser starts. The key is behind the `#`, so no server ever sees it.
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}/#key={}", self.port, self.key)
    }

    /// Serves until the program ends.
    pub fn serve<R: Rooms>(self, rooms: Arc<R>) {
        let guard = Arc::new(Guard {
            hosts: [
                format!("127.0.0.1:{}", self.port),
                format!("localhost:{}", self.port),
            ],
            key: self.key,
        });
        let open = Arc::new(AtomicUsize::new(0));
        for stream in self.listener.incoming() {
            let Ok(stream) = stream else {
                // For example no file handles left: wait for some to come back, do not spin.
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            if open.fetch_add(1, Ordering::SeqCst) >= MAX_OPEN {
                open.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let (guard, rooms, seat) = (guard.clone(), rooms.clone(), Seat(open.clone()));
            let _ = std::thread::Builder::new().spawn(move || {
                let _seat = seat;
                attend(stream, &guard, rooms.as_ref());
            });
        }
    }
}

/// Gives the place back when the thread ends, also when it panics.
struct Seat(Arc<AtomicUsize>);

impl Drop for Seat {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

struct Guard {
    hosts: [String; 2],
    key: String,
}

fn attend<R: Rooms>(mut stream: TcpStream, guard: &Guard, rooms: &R) {
    let end = Instant::now() + PATIENCE;
    let reply = match read_head(&mut stream, end) {
        Some((head, early)) => handle(&mut stream, end, &head, early, guard, rooms),
        None => bad(Tongue::En),
    };
    let _ = stream.set_write_timeout(Some(PATIENCE));
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: {POLICY}\r\nConnection: close\r\n\r\n",
        reply.status,
        if reply.status == 200 { "OK" } else { "No" },
        reply.kind,
        reply.body.len(),
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&reply.body);
    let _ = stream.flush();
    // What was not read of a refused call is taken in and dropped. Closing on it would throw the
    // answer away before the browser has read it.
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut rest = [0u8; 4096];
    let mut left = 4 * MAX_BODY;
    while left > 0 {
        match read_some(&mut stream, end, &mut rest) {
            Some(n) if n > 0 => left = left.saturating_sub(n),
            _ => break,
        }
    }
}

struct Head {
    method: String,
    path: String,
    query: String,
    /// Names in small letters.
    fields: Vec<(String, String)>,
}

impl Head {
    /// The one value of a field. `Err` when it is there twice: then nobody can say which counts.
    fn one(&self, name: &str) -> Result<Option<&str>, ()> {
        let mut found = self.fields.iter().filter(|(n, _)| n == name);
        let first = found.next().map(|(_, v)| v.as_str());
        if found.next().is_some() {
            return Err(());
        }
        Ok(first)
    }
}

fn read_some(stream: &mut TcpStream, end: Instant, into: &mut [u8]) -> Option<usize> {
    loop {
        let left = end.checked_duration_since(Instant::now())?;
        if left.is_zero() {
            return None;
        }
        stream.set_read_timeout(Some(left)).ok()?;
        match stream.read(into) {
            Ok(n) => return Some(n),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

/// The head of the call, and what came of the body with it.
fn read_head(stream: &mut TcpStream, end: Instant) -> Option<(Head, Vec<u8>)> {
    let mut got = Vec::new();
    let mut part = [0u8; 2048];
    let split = loop {
        if let Some(at) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        if got.len() > MAX_HEAD {
            return None;
        }
        match read_some(stream, end, &mut part)? {
            0 => return None,
            n => got.extend_from_slice(&part[..n]),
        }
    };
    let body = got.split_off(split + 4);
    got.truncate(split);
    let text = String::from_utf8(got).ok()?;
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target, version) = (first.next()?, first.next()?, first.next()?);
    if first.next().is_some() || !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return None;
    }
    let mut fields = Vec::new();
    for line in lines {
        let (name, value) = line.split_once(':')?;
        // A name with a space in it is how one call is made to look like two.
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return None;
        }
        fields.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let head = Head {
        method: method.to_string(),
        path: path.to_string(),
        query: query.to_string(),
        fields,
    };
    Some((head, body))
}

fn bad(lang: Tongue) -> Reply {
    Reply::refuse(
        lang,
        ErrorCode::BadRequest,
        [
            "Reeve could not read this call.",
            "Reeve tidak bisa membaca permintaan ini.",
        ],
        ["Reload the page.", "Muat ulang halaman."],
    )
}

fn stranger(lang: Tongue) -> Reply {
    Reply::refuse(
        lang,
        ErrorCode::NotYours,
        [
            "This page is not connected to Reeve.",
            "Halaman ini tidak terhubung ke Reeve.",
        ],
        [
            "Open Reeve again from the program.",
            "Buka Reeve lagi dari programnya.",
        ],
    )
}

/// Takes the same time wherever the two differ.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

fn handle<R: Rooms>(
    stream: &mut TcpStream,
    end: Instant,
    head: &Head,
    mut body: Vec<u8>,
    guard: &Guard,
    rooms: &R,
) -> Reply {
    let lang = match head.query.split('&').find_map(|q| q.strip_prefix("lang=")) {
        Some("id") => Tongue::Id,
        _ => Tongue::En,
    };
    // A foreign name can be made to point at this computer. Its page would then be "same origin".
    let host = head.one("host").ok().flatten();
    if !host.is_some_and(|h| guard.hosts.iter().any(|ours| ours == h)) {
        return stranger(lang);
    }
    let method = match head.method.as_str() {
        "GET" => Method::Get,
        "POST" => Method::Post,
        _ => return bad(lang),
    };
    let Some(path) = head.path.strip_prefix("/api/v1") else {
        return match method {
            Method::Get => rooms.screen(&head.path).unwrap_or_else(|| not_here(lang)),
            Method::Post => bad(lang),
        };
    };
    let ours = |origin: &str| {
        origin
            .strip_prefix("http://")
            .is_some_and(|o| guard.hosts.iter().any(|h| h == o))
    };
    if !matches!(head.one("origin"), Ok(o) if o.is_none_or(ours))
        || !matches!(head.one("sec-fetch-site"), Ok(None | Some("same-origin")))
        || !matches!(head.one(KEY_HEADER), Ok(Some(k)) if same(k, &guard.key))
    {
        return stranger(lang);
    }
    let press = head.one(PRESS_HEADER).ok().flatten();
    let press = press.filter(|id| crate::presses::is_press(id));
    if method == Method::Post {
        if press.is_none() {
            return bad(lang);
        }
        // A file is sent as it is; every other call is JSON and small.
        let (form, most) = match path.starts_with("/file/") {
            true => ("application/octet-stream", crate::file_drop::MAX_FILE),
            false => ("application/json", MAX_BODY),
        };
        let typed = matches!(head.one("content-type"), Ok(Some(t))
            if t.split(';').next().is_some_and(|t| t.trim().eq_ignore_ascii_case(form)));
        let length = match head.one("content-length") {
            Ok(Some(n)) if n.bytes().all(|b| b.is_ascii_digit()) => n.parse::<usize>().ok(),
            _ => None,
        };
        let Some(length) = length.filter(|n| *n <= most) else {
            return bad(lang);
        };
        if !typed || head.one("transfer-encoding") != Ok(None) {
            return bad(lang);
        }
        let mut part = vec![0u8; if most > MAX_BODY { MAX_BODY } else { 4096 }];
        while body.len() < length {
            match read_some(stream, end, &mut part) {
                Some(n) if n > 0 => body.extend_from_slice(&part[..n]),
                _ => return bad(lang),
            }
        }
        if body.len() != length {
            return bad(lang);
        }
    } else {
        body.clear();
    }
    rooms.answer(&Call {
        method,
        path: path.to_string(),
        lang,
        press: press.map(String::from),
        body,
    })
}

pub fn not_here(lang: Tongue) -> Reply {
    Reply::refuse(
        lang,
        ErrorCode::NotFound,
        ["This is not here.", "Ini tidak ada di sini."],
        ["Go back to your day.", "Kembali ke hari Anda."],
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_other_computer_can_reach_the_door() {
        let door = super::Door::open(0).unwrap();
        assert!(door.listener.local_addr().unwrap().ip().is_loopback());
    }
}
