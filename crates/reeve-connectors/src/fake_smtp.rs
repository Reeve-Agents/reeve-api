//! Local fake SMTP server for connector tests (T-CN-930). Test helper, not a product feature.
//!
//! It binds `127.0.0.1` on a free port, plays one scripted [`SmtpBehavior`] per connection and
//! keeps what each session said. It never connects out. Dropping it stops the listener thread.
//! When the script runs out it answers `421` (service not available).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// What the fake server does for one connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmtpBehavior {
    /// Take the mail (`250` after the final dot). Needs login only if `require_login` is set.
    Accept,
    /// Take the mail, but only when the login matches. Otherwise answer `535` to `AUTH`.
    AcceptWithLogin { username: String, password: String },
    /// Answer `RCPT TO` with this code (for example `550` or `451`).
    RejectRecipient(u16),
    /// Answer the end of data with this code (for example `552` or `451`).
    RejectData(u16),
    /// Take the whole mail, then close the socket without any answer.
    DropAfterData,
    /// Greet with a code that is not `220`.
    BadGreeting(u16),
}

/// What one session received.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SmtpSession {
    /// Every command line received before DATA, in order (the `AUTH` line included).
    pub commands: Vec<String>,
    pub mail_from: Option<String>,
    pub rcpt_to: Vec<String>,
    /// The mail text as received, with dot-stuffing removed and no final dot line.
    pub data: Option<String>,
    /// User name and password decoded from `AUTH PLAIN`, if the client sent them.
    pub auth: Option<(String, String)>,
    pub finished_normally: bool,
}

/// A fake SMTP server on this computer.
pub struct FakeSmtpServer {
    addr: SocketAddr,
    seen: Arc<Mutex<Vec<SmtpSession>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FakeSmtpServer {
    pub fn start(script: Vec<SmtpBehavior>) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        let seen: Arc<Mutex<Vec<SmtpSession>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (seen_t, stop_t) = (seen.clone(), stop.clone());
        let mut script: std::collections::VecDeque<SmtpBehavior> = script.into();
        let thread = std::thread::spawn(move || {
            for conn in listener.incoming() {
                if stop_t.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = conn else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let behavior = script.pop_front();
                let session = play(stream, behavior);
                seen_t.lock().unwrap().push(session);
            }
        });
        Ok(Self {
            addr,
            seen,
            stop,
            thread: Some(thread),
        })
    }

    /// `smtp://127.0.0.1:<port>`.
    pub fn url(&self) -> String {
        format!("smtp://{}", self.addr)
    }

    /// Every finished session so far.
    pub fn sessions(&self) -> Vec<SmtpSession> {
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for FakeSmtpServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn decode_base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0;
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn play(stream: TcpStream, behavior: Option<SmtpBehavior>) -> SmtpSession {
    let mut session = SmtpSession::default();
    let Ok(clone) = stream.try_clone() else {
        return session;
    };
    let mut reader = BufReader::new(clone);
    let mut w = stream;
    let say = |w: &mut TcpStream, s: &str| {
        let _ = w.write_all(s.as_bytes());
        let _ = w.flush();
    };
    let Some(behavior) = behavior else {
        say(&mut w, "421 service not available\r\n");
        return session;
    };
    if let SmtpBehavior::BadGreeting(code) = behavior {
        say(&mut w, &format!("{code} not ready\r\n"));
        return session;
    }
    say(&mut w, "220 fake.example.test ready\r\n");
    let mut line = String::new();
    let mut authed = false;
    loop {
        line.clear();
        let n = (&mut reader).take(2048).read_line(&mut line).unwrap_or(0);
        if n == 0 {
            return session;
        }
        let cmd = line.trim_end().to_string();
        let upper = cmd.to_ascii_uppercase();
        session.commands.push(cmd.clone());
        if upper.starts_with("EHLO") {
            say(&mut w, "250-fake.example.test\r\n250 AUTH PLAIN\r\n");
        } else if upper.starts_with("AUTH PLAIN ") {
            let decoded = decode_base64(cmd[11..].trim()).unwrap_or_default();
            let parts: Vec<String> = decoded
                .split(|b| *b == 0)
                .map(|p| String::from_utf8_lossy(p).to_string())
                .collect();
            let creds = if parts.len() == 3 {
                Some((parts[1].clone(), parts[2].clone()))
            } else {
                None
            };
            session.auth = creds.clone();
            let ok = match (&behavior, &creds) {
                (SmtpBehavior::AcceptWithLogin { username, password }, Some((u, p))) => {
                    u == username && p == password
                }
                (SmtpBehavior::AcceptWithLogin { .. }, None) => false,
                _ => true,
            };
            authed = ok;
            if ok {
                say(&mut w, "235 ok\r\n");
            } else {
                say(&mut w, "535 login refused\r\n");
            }
        } else if upper.starts_with("MAIL FROM:")
            && matches!(behavior, SmtpBehavior::AcceptWithLogin { .. })
            && !authed
        {
            say(&mut w, "530 login first\r\n");
        } else if upper.starts_with("MAIL FROM:") {
            session.mail_from = Some(cmd[10..].trim().trim_matches(['<', '>']).to_string());
            say(&mut w, "250 ok\r\n");
        } else if upper.starts_with("RCPT TO:") {
            if let SmtpBehavior::RejectRecipient(code) = behavior {
                say(&mut w, &format!("{code} no\r\n"));
            } else {
                session
                    .rcpt_to
                    .push(cmd[8..].trim().trim_matches(['<', '>']).to_string());
                say(&mut w, "250 ok\r\n");
            }
        } else if upper == "DATA" {
            if session.rcpt_to.is_empty() {
                say(&mut w, "503 need recipient\r\n");
                continue;
            }
            say(&mut w, "354 go ahead\r\n");
            let mut data = String::new();
            loop {
                line.clear();
                let n = (&mut reader).take(8192).read_line(&mut line).unwrap_or(0);
                if n == 0 {
                    return session;
                }
                if line == ".\r\n" {
                    break;
                }
                let text = line
                    .strip_prefix('.')
                    .filter(|_| line.starts_with(".."))
                    .unwrap_or(&line);
                data.push_str(text);
            }
            session.data = Some(data);
            match behavior {
                SmtpBehavior::DropAfterData => return session,
                SmtpBehavior::RejectData(code) => say(&mut w, &format!("{code} no\r\n")),
                _ => say(&mut w, "250 queued\r\n"),
            }
        } else if upper == "QUIT" {
            say(&mut w, "221 bye\r\n");
            session.finished_normally = true;
            return session;
        } else {
            say(&mut w, "500 unknown\r\n");
        }
    }
}
