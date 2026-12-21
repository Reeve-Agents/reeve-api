//! Small HTTP door for connectors (T-CN-929, F-CN-02, SEQ-CN-02, KEP-20).
//!
//! A connector builds an [`HttpRequest`] and hands it to an [`HttpTransport`]. There are two
//! transports in this repo and no others:
//!
//! - [`ScriptedHttp`]: answers from a list and records every request. No socket at all.
//! - [`LoopbackHttp`]: plain HTTP/1.1 over `std::net::TcpStream`, **loopback only**. Any other
//!   host, and any `https://` address, is refused as [`TransportError::LiveCallRefused`] before a
//!   socket is opened. This is the rule "no live call in a mock run": a real internet client
//!   (with TLS) is later work that Hans decides, behind this same trait
//!   `[AWAITING DECISION: live HTTPS client and who holds the token on a server (RQ-056)]`.
//!
//! [`FakeHttpServer`] (in [`crate::fake_server`]) is the local server the tests talk to.
//!
//! A request holds a bearer token while it is being sent. Its `Debug` output never shows the
//! `Authorization` header, so a log line or an assert message cannot leak it.

use std::fmt;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::Duration;

/// Most response bytes a transport reads. A provider body larger than this is cut off.
pub const MAX_RESPONSE_BYTES: u64 = 64 * 1024;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const IO_TIMEOUT: Duration = Duration::from_secs(5);

/// One request. Header names and values must not contain line breaks.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl HttpRequest {
    pub fn post_json(url: &str, body: String) -> Self {
        Self {
            method: "POST".to_string(),
            url: url.to_string(),
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body,
        }
    }

    pub fn with_bearer(mut self, token: &str) -> Self {
        self.headers
            .push(("Authorization".to_string(), format!("Bearer {token}")));
        self
    }
}

impl fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: Vec<(&str, &str)> = self
            .headers
            .iter()
            .map(|(k, v)| {
                let secret =
                    k.eq_ignore_ascii_case("authorization") || k.eq_ignore_ascii_case("x-api-key");
                (k.as_str(), if secret { "[redacted]" } else { v.as_str() })
            })
            .collect();
        f.debug_struct("HttpRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &headers)
            .field("body_len", &self.body.len())
            .finish()
    }
}

/// One answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// Why no answer came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportError {
    /// The address is not on this computer, or is not plain `http://`. Nothing was opened.
    LiveCallRefused,
    /// Nothing was written to the other side. Safe to try again later.
    NotSent,
    /// The request may have reached the other side but no usable answer came back.
    Unknown,
}

impl TransportError {
    pub fn code(self) -> &'static str {
        match self {
            TransportError::LiveCallRefused => "live_call_refused",
            TransportError::NotSent => "transport_not_sent",
            TransportError::Unknown => "transport_unknown",
        }
    }
}

/// The only door out for a connector that speaks HTTP.
pub trait HttpTransport {
    fn send(&mut self, request: &HttpRequest) -> Result<HttpResponse, TransportError>;
}

/// A request address that passed the loopback rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopbackTarget {
    pub addr: SocketAddr,
    pub host_header: String,
    pub path: String,
}

/// Accept only `http://` + a loopback host. `localhost` is mapped to `127.0.0.1` here, so no name
/// lookup can send the call anywhere else.
pub fn parse_loopback_url(url: &str) -> Result<LoopbackTarget, TransportError> {
    let rest = url
        .strip_prefix("http://")
        .ok_or(TransportError::LiveCallRefused)?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.contains('@') || path.contains(['\r', '\n', ' ']) {
        return Err(TransportError::LiveCallRefused);
    }
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let (h, tail) = stripped
            .split_once(']')
            .ok_or(TransportError::LiveCallRefused)?;
        let port = match tail.strip_prefix(':') {
            Some(p) => p
                .parse::<u16>()
                .map_err(|_| TransportError::LiveCallRefused)?,
            None if tail.is_empty() => 80,
            None => return Err(TransportError::LiveCallRefused),
        };
        (h, port)
    } else {
        match authority.split_once(':') {
            Some((h, p)) => (
                h,
                p.parse::<u16>()
                    .map_err(|_| TransportError::LiveCallRefused)?,
            ),
            None => (authority, 80),
        }
    };
    let ip = match host {
        "localhost" => IpAddr::V4(Ipv4Addr::LOCALHOST),
        "127.0.0.1" => IpAddr::V4(Ipv4Addr::LOCALHOST),
        "::1" => IpAddr::V6(Ipv6Addr::LOCALHOST),
        _ => return Err(TransportError::LiveCallRefused),
    };
    Ok(LoopbackTarget {
        addr: SocketAddr::new(ip, port),
        host_header: authority.to_string(),
        path: path.to_string(),
    })
}

fn clean_header(s: &str) -> bool {
    !s.contains(['\r', '\n', '\0'])
}

/// Plain HTTP/1.1 to this computer only. See the module docs.
#[derive(Debug, Default, Clone, Copy)]
pub struct LoopbackHttp;

impl HttpTransport for LoopbackHttp {
    fn send(&mut self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let target = parse_loopback_url(&request.url)?;
        if !request.method.bytes().all(|b| b.is_ascii_uppercase())
            || request.method.is_empty()
            || request
                .headers
                .iter()
                .any(|(k, v)| !clean_header(k) || !clean_header(v) || k.contains(':'))
        {
            return Err(TransportError::NotSent);
        }
        let mut stream = TcpStream::connect_timeout(&target.addr, CONNECT_TIMEOUT)
            .map_err(|_| TransportError::NotSent)?;
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        let mut head = format!(
            "{} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Length: {}\r\n",
            request.method,
            target.path,
            target.host_header,
            request.body.len()
        );
        for (k, v) in &request.headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        stream
            .write_all(head.as_bytes())
            .and_then(|_| stream.write_all(request.body.as_bytes()))
            .and_then(|_| stream.flush())
            .map_err(|_| TransportError::Unknown)?;
        let mut raw = Vec::new();
        let _ = (&mut stream).take(MAX_RESPONSE_BYTES).read_to_end(&mut raw);
        parse_response(&raw)
    }
}

fn parse_response(raw: &[u8]) -> Result<HttpResponse, TransportError> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text.split_once("\r\n\r\n").ok_or(TransportError::Unknown)?;
    let mut lines = head.split("\r\n");
    let status_line = lines.next().ok_or(TransportError::Unknown)?;
    let mut parts = status_line.split(' ');
    if !parts.next().is_some_and(|v| v.starts_with("HTTP/1.")) {
        return Err(TransportError::Unknown);
    }
    let status: u16 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or(TransportError::Unknown)?;
    let mut length: Option<usize> = None;
    for line in lines {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("transfer-encoding:") && lower.contains("chunked") {
            // Chunked bodies are not decoded here. The answer is not trusted.
            return Err(TransportError::Unknown);
        }
        if let Some(v) = lower.strip_prefix("content-length:") {
            length = v.trim().parse().ok();
        }
    }
    let body = match length {
        Some(n) if n <= body.len() => body[..n].to_string(),
        Some(_) => return Err(TransportError::Unknown),
        None => body.to_string(),
    };
    Ok(HttpResponse { status, body })
}

/// A transport with no socket. It answers from a list, oldest first, and keeps every request.
/// When the list is empty it answers [`TransportError::NotSent`].
#[derive(Debug, Default)]
pub struct ScriptedHttp {
    script: std::collections::VecDeque<Result<HttpResponse, TransportError>>,
    requests: Vec<HttpRequest>,
}

impl ScriptedHttp {
    pub fn new(script: Vec<Result<HttpResponse, TransportError>>) -> Self {
        Self {
            script: script.into(),
            requests: Vec::new(),
        }
    }

    pub fn requests(&self) -> &[HttpRequest] {
        &self.requests
    }
}

impl HttpTransport for ScriptedHttp {
    fn send(&mut self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        self.requests.push(request.clone());
        self.script
            .pop_front()
            .unwrap_or(Err(TransportError::NotSent))
    }
}
