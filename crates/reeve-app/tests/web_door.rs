//! T-PL-953: who gets an answer at the door. The calls are written by hand on a real socket, so
//! nothing between the test and the door tidies them up.

use reeve_app::api::{Refusal, Status};
use reeve_app::examples::Examples;
use reeve_app::screens::Screens;
use reeve_app::web::{Door, MAX_BODY};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Home {
    port: u16,
    key: String,
}

impl Home {
    fn new() -> Home {
        let door = Door::open(0).unwrap();
        let address = door.address();
        let (start, key) = address.split_once("/#key=").unwrap();
        assert_eq!(start, format!("http://127.0.0.1:{}", door.port()));
        let home = Home {
            port: door.port(),
            key: key.to_string(),
        };
        std::thread::spawn(move || {
            door.serve(Arc::new(Examples::new(Screens::default())));
        });
        home
    }

    fn raw(&self, call: &str) -> (u16, String, String) {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.write_all(call.as_bytes()).unwrap();
        let mut all = String::new();
        s.read_to_string(&mut all).unwrap();
        let (head, body) = all.split_once("\r\n\r\n").unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, head.to_lowercase(), body.to_string())
    }

    /// A call as the page makes it, with `more` head lines.
    fn call(&self, first: &str, more: &str, body: &str) -> (u16, String, String) {
        self.raw(&format!(
            "{first} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{more}\r\n{body}",
            self.port
        ))
    }

    fn key(&self) -> String {
        format!("X-Reeve-Key: {}\r\n", self.key)
    }

    fn post(&self, more: &str, body: &str) -> (u16, String, String) {
        let head = format!(
            "{}{}Content-Type: application/json\r\nContent-Length: {}\r\n{more}",
            self.key(),
            press(),
            body.len()
        );
        self.call("POST /api/v1/pause", &head, body)
    }
}

/// Each change is a press of its own.
fn press() -> String {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1_000);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    format!("X-Reeve-Press: press-{n}\r\n")
}

const YES: &str = r#"{"on":true}"#;

#[test]
fn the_page_with_the_key_gets_its_answer_in_its_language() {
    let h = Home::new();
    let (status, head, body) = h.call("GET /api/v1/status?lang=id", &h.key(), "");
    assert_eq!(status, 200);
    assert!(head.contains("cache-control: no-store"));
    let s: Status = serde_json::from_str(&body).unwrap();
    assert!(s.now.text.contains("Januari"), "{}", s.now.text);
    assert_eq!(h.post("", YES).0, 200);
    // As a browser sends it.
    let ours = format!(
        "Origin: http://127.0.0.1:{}\r\nSec-Fetch-Site: same-origin\r\n",
        h.port
    );
    assert_eq!(h.post(&ours, YES).0, 200);
}

#[test]
fn without_the_key_or_from_another_website_nothing_is_answered() {
    let h = Home::new();
    let other_key = format!("X-Reeve-Key: {}\r\n", "0".repeat(h.key.len()));
    let refused = |more: &str| {
        let (status, head, body) = h.call("GET /api/v1/status", more, "");
        assert!(!head.contains("access-control"), "{head}");
        let r: Refusal = serde_json::from_str(&body).unwrap();
        assert!(!r.error.message.is_empty());
        status
    };
    assert_eq!(refused(""), 401);
    assert_eq!(refused(&other_key), 401);
    // Not a part of the key either, and not the key with more after it.
    for near in [
        &h.key[..1],
        &h.key[..h.key.len() - 1],
        &format!("{}0", h.key),
    ] {
        assert_eq!(refused(&format!("X-Reeve-Key: {near}\r\n")), 401);
    }
    assert_eq!(refused(&format!("{}{other_key}", h.key())), 401);
    for from in [
        "Origin: https://example.com\r\n",
        "Origin: null\r\n",
        "Origin: http://127.0.0.1:1\r\n",
        "Sec-Fetch-Site: cross-site\r\n",
        "Sec-Fetch-Site: same-site\r\n",
    ] {
        assert_eq!(refused(&format!("{}{from}", h.key())), 401, "{from}");
    }
    // The question a browser asks before it adds the header for another website.
    let (status, head, _) = h.call(
        "OPTIONS /api/v1/status",
        "Origin: https://example.com\r\nAccess-Control-Request-Headers: x-reeve-key\r\n",
        "",
    );
    assert_eq!(status, 400);
    assert!(!head.contains("access-control"));
}

#[test]
fn a_foreign_name_that_points_here_is_refused_also_for_the_screens() {
    let h = Home::new();
    let port = h.port;
    for host in [
        "Host: reeve.example.com\r\n".to_string(),
        format!("Host: reeve.example.com:{port}\r\n"),
        "Host: 127.0.0.1\r\n".to_string(),
        format!("Host: 127.0.0.1:{port}\r\nHost: example.com\r\n"),
        String::new(),
    ] {
        for path in ["/", "/api/v1/status"] {
            let call = format!("GET {path} HTTP/1.1\r\n{host}{}\r\n", h.key());
            assert_eq!(h.raw(&call).0, 401, "{path} {host}");
        }
    }
    let call = format!(
        "GET /api/v1/status HTTP/1.1\r\nHost: localhost:{port}\r\n{}\r\n",
        h.key()
    );
    assert_eq!(h.raw(&call).0, 200);
}

#[test]
fn a_change_must_be_json_of_a_known_size() {
    let h = Home::new();
    let head = |more: &str| h.call("POST /api/v1/pause", &format!("{}{}{more}", h.key(), press()), YES);
    let json = "Content-Type: application/json\r\n";
    assert_eq!(head(json).0, 400, "no length");
    assert_eq!(
        head("Content-Type: text/plain\r\nContent-Length: 11\r\n").0,
        400
    );
    assert_eq!(head("Content-Length: 11\r\n").0, 400);
    assert_eq!(
        head(&format!(
            "{json}Content-Length: 11\r\nContent-Length: 5\r\n"
        ))
        .0,
        400
    );
    assert_eq!(head(&format!("{json}Content-Length: +11\r\n")).0, 400);
    assert_eq!(
        head(&format!(
            "{json}Content-Length: 11\r\nTransfer-Encoding: chunked\r\n"
        ))
        .0,
        400
    );
    assert_eq!(
        head(&format!("{json}Content-Length: {}\r\n", MAX_BODY + 1)).0,
        400
    );
    // More than it said: a second call hidden behind the first.
    assert_eq!(
        h.call(
            "POST /api/v1/pause",
            &format!("{}{}{json}Content-Length: 11\r\n", h.key(), press()),
            &format!("{YES}GET / HTTP/1.1\r\n\r\n")
        )
        .0,
        400
    );
    let big = format!("{{\"on\":true{}}}", " ".repeat(MAX_BODY - 11));
    assert_eq!(big.len(), MAX_BODY);
    assert_eq!(h.post("", &big).0, 200);
    assert_eq!(h.post("", &format!("{big} ")).0, 400);
}

/// Without the id of its press nobody can say later whether a change was done (T-VF-975).
#[test]
fn a_change_without_the_id_of_its_press_is_not_let_in() {
    let h = Home::new();
    let with = |press: &str| {
        let head = format!(
            "{}{press}Content-Type: application/json\r\nContent-Length: {}\r\n",
            h.key(),
            YES.len()
        );
        h.call("POST /api/v1/pause", &head, YES).0
    };
    let long = format!("X-Reeve-Press: {}\r\n", "a".repeat(65));
    for bad in [
        "",
        "X-Reeve-Press: \r\n",
        "X-Reeve-Press: short\r\n",
        "X-Reeve-Press: with a space\r\n",
        "X-Reeve-Press: press-0001\r\nX-Reeve-Press: press-0002\r\n",
        &long,
    ] {
        assert_eq!(with(bad), 400, "{bad:?}");
    }
    assert_eq!(with(&press()), 200);
    // A read needs none.
    assert_eq!(h.call("GET /api/v1/status", &h.key(), "").0, 200);
}

#[test]
fn a_call_that_cannot_be_read_gets_a_plain_refusal() {
    let h = Home::new();
    for call in [
        "nonsense\r\n\r\n".to_string(),
        "GET http://example.com/ HTTP/1.1\r\n\r\n".to_string(),
        format!("GET / HTTP/1.1\r\nHost : 127.0.0.1:{}\r\n\r\n", h.port),
        format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(20 * 1024)),
    ] {
        assert_eq!(h.raw(&call).0, 400, "{}", &call[..call.len().min(60)]);
    }
    let put = h.call("PUT /api/v1/status", &h.key(), "");
    assert_eq!(put.0, 400);
}

#[test]
fn only_the_files_of_the_screens_are_there_and_they_run_nothing_from_elsewhere() {
    let h = Home::new();
    for (path, kind) in [
        ("/", "text/html"),
        ("/app.js", "text/javascript"),
        ("/app.css", "text/css"),
    ] {
        let (status, head, body) = h.call(&format!("GET {path}"), "", "");
        assert_eq!(status, 200, "{path}");
        assert!(head.contains(kind) && head.contains("script-src 'self'"));
        assert!(head.contains("frame-ancestors 'none'") && !head.contains("unsafe"));
        assert!(!body.contains(&h.key), "the key is in {path}");
    }
    for path in [
        "/app.js/",
        "/../Cargo.toml",
        "/%2e%2e/Cargo.toml",
        "/index.html",
        "//app.js",
    ] {
        assert_eq!(h.call(&format!("GET {path}"), "", "").0, 404, "{path}");
    }
}

#[test]
fn a_call_that_hangs_stops_nobody_else_and_is_let_go() {
    let h = Home::new();
    let mut hanging: Vec<TcpStream> = (0..8)
        .map(|_| {
            let mut s = TcpStream::connect(("127.0.0.1", h.port)).unwrap();
            s.write_all(b"GET / HTT").unwrap();
            s
        })
        .collect();
    let start = Instant::now();
    assert_eq!(h.call("GET /", "", "").0, 200);
    assert!(start.elapsed() < Duration::from_secs(2));
    let mut all = String::new();
    hanging[0]
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    hanging[0].read_to_string(&mut all).unwrap();
    assert!(all.starts_with("HTTP/1.1 400"), "{all}");
}

#[test]
fn every_start_has_another_key() {
    let (a, b) = (Home::new(), Home::new());
    assert_eq!(a.key.len(), 64);
    assert_ne!(a.key, b.key);
}

#[test]
fn many_calls_after_each_other_do_not_use_up_the_places() {
    let h = Home::new();
    for n in 0..200 {
        assert_eq!(h.call("GET /", "", "").0, 200, "call {n}");
    }
}
