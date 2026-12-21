//! Small SMTP door for the owner email connector (T-CN-930, F-CN-03, SEQ-CN-03, KEP-20).
//!
//! A connector builds an [`EmailMessage`], turns it into mail text with [`EmailMessage::to_data`],
//! and hands an [`SmtpRequest`] to an [`SmtpTransport`]. There are two transports in this repo
//! and no others:
//!
//! - [`ScriptedSmtp`]: answers from a list and records every request. No socket at all.
//! - [`LoopbackSmtp`]: plain SMTP over `std::net::TcpStream`, **loopback only**. Any other host,
//!   and any `smtps://` address, is refused as [`SmtpError::LiveCallRefused`] before a socket is
//!   opened. This is the rule "no live send in a mock run". A real internet client (with TLS)
//!   is later work that Hans decides, behind this same trait
//!   `[AWAITING DECISION: live SMTP client with TLS and who holds the mailbox password on a server (RQ-056)]`.
//!
//! [`crate::fake_smtp::FakeSmtpServer`] is the local server the tests talk to.
//!
//! **Why mail text cannot be steered by the message text.** Recipient, sender and subject must be
//! one plain line (no CR, LF or NUL, no `<`, `>`, `,`, `;`, quotes or spaces in an address). The
//! body is always sent base64 encoded, so a line in the body such as `Bcc: x` or a lone `.` can
//! never become a header or an SMTP command. Dot-stuffing is still applied on the whole mail as
//! a second guard.
//!
//! The password is held only while a request is being sent. `Debug` on a request never shows it.

use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::Duration;

/// Longest mail text this client sends. A larger message is refused before any socket opens.
pub const MAX_MAIL_BYTES: usize = 256 * 1024;
/// Longest subject, in characters.
pub const MAX_SUBJECT_CHARS: usize = 200;
/// Longest address, in bytes (RFC 5321).
pub const MAX_ADDRESS_BYTES: usize = 254;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_REPLY_LINES: usize = 64;

/// Why a value could not be put on the wire. The text names the field, never the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailError {
    BadAddress,
    BadSubject,
    TooLarge,
    BadEndpoint,
}

impl MailError {
    pub fn code(self) -> &'static str {
        match self {
            MailError::BadAddress => "bad_email_address",
            MailError::BadSubject => "bad_email_subject",
            MailError::TooLarge => "email_too_large",
            MailError::BadEndpoint => "bad_endpoint",
        }
    }
}

/// A checked email address: `local@domain`, one line, plain characters only.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EmailAddress(String);

impl EmailAddress {
    pub fn parse(s: &str) -> Result<Self, MailError> {
        let s = s.trim();
        if s.is_empty() || s.len() > MAX_ADDRESS_BYTES {
            return Err(MailError::BadAddress);
        }
        let (local, domain) = s.split_once('@').ok_or(MailError::BadAddress)?;
        let local_ok = !local.is_empty()
            && local.len() <= 64
            && !local.starts_with('.')
            && !local.ends_with('.')
            && !local.contains("..")
            && local
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b));
        let domain_ok = domain.contains('.')
            && !domain.starts_with(['.', '-'])
            && !domain.ends_with(['.', '-'])
            && !domain.contains("..")
            && domain
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
        if local_ok && domain_ok {
            Ok(Self(s.to_ascii_lowercase()))
        } else {
            Err(MailError::BadAddress)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One plain-text message to one recipient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailMessage {
    pub from: EmailAddress,
    pub to: EmailAddress,
    pub subject: String,
    pub body: String,
    /// Stable id from the caller's idempotency key. Becomes the `Message-ID` host-free part.
    pub message_id: String,
}

impl EmailMessage {
    /// Build the mail text. The body is base64 encoded; the subject is a single plain line, and
    /// is sent as an RFC 2047 word when it is not plain ASCII.
    pub fn to_data(&self) -> Result<String, MailError> {
        if self.subject.is_empty()
            || self.subject.chars().count() > MAX_SUBJECT_CHARS
            || self.subject.chars().any(|c| c.is_control())
        {
            return Err(MailError::BadSubject);
        }
        if self.message_id.is_empty()
            || !self
                .message_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(MailError::BadSubject);
        }
        let subject = if self.subject.is_ascii() {
            self.subject.clone()
        } else {
            format!("=?UTF-8?B?{}?=", base64(self.subject.as_bytes()))
        };
        let mut out = String::new();
        out.push_str(&format!("From: <{}>\r\n", self.from.as_str()));
        out.push_str(&format!("To: <{}>\r\n", self.to.as_str()));
        out.push_str(&format!("Subject: {subject}\r\n"));
        out.push_str(&format!(
            "Message-ID: <{}@reeve.invalid>\r\n",
            self.message_id
        ));
        out.push_str("MIME-Version: 1.0\r\n");
        out.push_str("Content-Type: text/plain; charset=utf-8\r\n");
        out.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
        let encoded = base64(self.body.as_bytes());
        for chunk in encoded.as_bytes().chunks(76) {
            out.push_str(std::str::from_utf8(chunk).unwrap_or_default());
            out.push_str("\r\n");
        }
        if out.len() > MAX_MAIL_BYTES {
            return Err(MailError::TooLarge);
        }
        Ok(out)
    }
}

/// Standard base64 with padding.
pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Put a dot in front of every line that starts with a dot, as SMTP requires.
pub fn dot_stuff(data: &str) -> String {
    let mut out = String::with_capacity(data.len() + 8);
    for line in data.split_inclusive("\r\n") {
        if line.starts_with('.') {
            out.push('.');
        }
        out.push_str(line);
    }
    out
}

/// A login for the mailbox. The password is held only while a request is sent.
#[derive(Clone, PartialEq, Eq)]
pub struct SmtpLogin {
    pub username: String,
    pub password: String,
}

impl fmt::Debug for SmtpLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmtpLogin")
            .field("username", &self.username)
            .field("password", &"[redacted]")
            .finish()
    }
}

/// One mail to hand to the server.
#[derive(Clone, PartialEq, Eq)]
pub struct SmtpRequest {
    /// `smtp://127.0.0.1:<port>` in this repo.
    pub server: String,
    pub from: EmailAddress,
    pub to: EmailAddress,
    /// The full mail text from [`EmailMessage::to_data`].
    pub data: String,
    pub login: Option<SmtpLogin>,
}

impl fmt::Debug for SmtpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmtpRequest")
            .field("server", &self.server)
            .field("from", &self.from)
            .field("to", &self.to)
            .field("data_len", &self.data.len())
            .field("login", &self.login)
            .finish()
    }
}

/// What the server said at the end of a session that reached the mail step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpAnswer {
    /// The server took the mail (`250` after the final dot).
    Accepted,
    /// The server refused the login.
    AuthRejected,
    /// The server refused before taking any mail. `permanent` is a 5xx answer; a 4xx is a
    /// "try later" answer. Nothing was queued either way.
    Refused { permanent: bool },
}

/// Why no usable answer came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpError {
    /// The address is not on this computer, or is not plain `smtp://`. Nothing was opened.
    LiveCallRefused,
    /// Nothing reached the server's mail step. Safe to try again later.
    NotSent,
    /// The mail may have been taken but no clear answer came back.
    Unknown,
}

impl SmtpError {
    pub fn code(self) -> &'static str {
        match self {
            SmtpError::LiveCallRefused => "live_call_refused",
            SmtpError::NotSent => "transport_not_sent",
            SmtpError::Unknown => "transport_unknown",
        }
    }
}

/// The only door out for a connector that speaks SMTP.
pub trait SmtpTransport {
    fn send_mail(&mut self, request: &SmtpRequest) -> Result<SmtpAnswer, SmtpError>;
}

/// A server address that passed the loopback rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtpTarget {
    pub addr: SocketAddr,
}

/// Accept only `smtp://` + a loopback host + a port. `localhost` is mapped to `127.0.0.1` here,
/// so no name lookup can send the mail anywhere else.
pub fn parse_loopback_server(url: &str) -> Result<SmtpTarget, SmtpError> {
    let rest = url
        .strip_prefix("smtp://")
        .ok_or(SmtpError::LiveCallRefused)?;
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if authority.contains(['@', '/', ' ', '\r', '\n']) {
        return Err(SmtpError::LiveCallRefused);
    }
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let (h, tail) = stripped
            .split_once("]:")
            .ok_or(SmtpError::LiveCallRefused)?;
        (h, tail)
    } else {
        authority
            .split_once(':')
            .ok_or(SmtpError::LiveCallRefused)?
    };
    let port: u16 = port.parse().map_err(|_| SmtpError::LiveCallRefused)?;
    let ip = match host {
        "localhost" | "127.0.0.1" => IpAddr::V4(Ipv4Addr::LOCALHOST),
        "::1" => IpAddr::V6(Ipv6Addr::LOCALHOST),
        _ => return Err(SmtpError::LiveCallRefused),
    };
    Ok(SmtpTarget {
        addr: SocketAddr::new(ip, port),
    })
}

/// Plain SMTP to this computer only. See the module docs.
#[derive(Debug, Default, Clone, Copy)]
pub struct LoopbackSmtp;

struct Session {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Session {
    /// Read one reply (possibly several lines). Returns its three-digit code.
    fn reply(&mut self) -> Result<u16, SmtpError> {
        let mut code = 0u16;
        for _ in 0..MAX_REPLY_LINES {
            let mut line = String::new();
            let n = (&mut self.reader)
                .take(1024)
                .read_line(&mut line)
                .map_err(|_| SmtpError::Unknown)?;
            if n == 0 || line.len() < 4 {
                return Err(SmtpError::Unknown);
            }
            code = line[..3].parse().map_err(|_| SmtpError::Unknown)?;
            match line.as_bytes()[3] {
                b' ' => return Ok(code),
                b'-' => continue,
                _ => return Err(SmtpError::Unknown),
            }
        }
        let _ = code;
        Err(SmtpError::Unknown)
    }

    fn send(&mut self, line: &str) -> Result<(), SmtpError> {
        self.writer
            .write_all(line.as_bytes())
            .and_then(|_| self.writer.flush())
            .map_err(|_| SmtpError::NotSent)
    }
}

fn refused(code: u16) -> SmtpAnswer {
    SmtpAnswer::Refused {
        permanent: code >= 500,
    }
}

impl SmtpTransport for LoopbackSmtp {
    fn send_mail(&mut self, request: &SmtpRequest) -> Result<SmtpAnswer, SmtpError> {
        let target = parse_loopback_server(&request.server)?;
        if request.data.len() > MAX_MAIL_BYTES {
            return Err(SmtpError::NotSent);
        }
        let stream = TcpStream::connect_timeout(&target.addr, CONNECT_TIMEOUT)
            .map_err(|_| SmtpError::NotSent)?;
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        let reader = BufReader::new(stream.try_clone().map_err(|_| SmtpError::NotSent)?);
        let mut s = Session {
            reader,
            writer: stream,
        };
        // Before the mail text is sent, every failure leaves nothing queued (`NotSent` or a
        // refusal). After the final dot, a missing answer is `Unknown`.
        let pre = |r: Result<u16, SmtpError>| r.map_err(|_| SmtpError::NotSent);
        if pre(s.reply())? != 220 {
            return Ok(SmtpAnswer::Refused { permanent: false });
        }
        s.send("EHLO reeve.invalid\r\n")?;
        let code = pre(s.reply())?;
        if code != 250 {
            return Ok(refused(code));
        }
        if let Some(login) = &request.login {
            if login.username.contains(['\r', '\n', '\0'])
                || login.password.contains(['\r', '\n', '\0'])
            {
                return Err(SmtpError::NotSent);
            }
            let token = base64(format!("\0{}\0{}", login.username, login.password).as_bytes());
            s.send(&format!("AUTH PLAIN {token}\r\n"))?;
            let code = pre(s.reply())?;
            if code == 535 || code == 534 || code == 530 {
                let _ = s.send("QUIT\r\n");
                return Ok(SmtpAnswer::AuthRejected);
            }
            if code != 235 {
                return Ok(refused(code));
            }
        }
        s.send(&format!("MAIL FROM:<{}>\r\n", request.from.as_str()))?;
        let code = pre(s.reply())?;
        if code != 250 {
            let _ = s.send("QUIT\r\n");
            return Ok(refused(code));
        }
        s.send(&format!("RCPT TO:<{}>\r\n", request.to.as_str()))?;
        let code = pre(s.reply())?;
        if code != 250 && code != 251 {
            let _ = s.send("QUIT\r\n");
            return Ok(refused(code));
        }
        s.send("DATA\r\n")?;
        let code = pre(s.reply())?;
        if code != 354 {
            let _ = s.send("QUIT\r\n");
            return Ok(refused(code));
        }
        let mut data = dot_stuff(&request.data);
        if !data.ends_with("\r\n") {
            data.push_str("\r\n");
        }
        data.push_str(".\r\n");
        // From here on the server may have the mail.
        s.send(&data).map_err(|_| SmtpError::Unknown)?;
        let code = s.reply()?;
        let _ = s.send("QUIT\r\n");
        if code == 250 {
            Ok(SmtpAnswer::Accepted)
        } else {
            Ok(refused(code))
        }
    }
}

/// A transport with no socket. It answers from a list, oldest first, and keeps every request.
/// When the list is empty it answers [`SmtpError::NotSent`].
#[derive(Debug, Default)]
pub struct ScriptedSmtp {
    script: std::collections::VecDeque<Result<SmtpAnswer, SmtpError>>,
    requests: Vec<SmtpRequest>,
}

impl ScriptedSmtp {
    pub fn new(script: Vec<Result<SmtpAnswer, SmtpError>>) -> Self {
        Self {
            script: script.into(),
            requests: Vec::new(),
        }
    }

    pub fn requests(&self) -> &[SmtpRequest] {
        &self.requests
    }
}

impl SmtpTransport for ScriptedSmtp {
    fn send_mail(&mut self, request: &SmtpRequest) -> Result<SmtpAnswer, SmtpError> {
        // Keep a copy for the tests, but never keep the password, even in a test double.
        let mut kept = request.clone();
        if let Some(login) = kept.login.as_mut() {
            login.password = "[redacted]".to_string();
        }
        self.requests.push(kept);
        self.script.pop_front().unwrap_or(Err(SmtpError::NotSent))
    }
}
