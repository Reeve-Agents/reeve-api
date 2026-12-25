//! T-PL-961: the program as a whole process, which is how the Mac app meets a folder: started and
//! stopped over and over, started twice, killed in the middle of its work, and given a folder it
//! cannot write.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("reeve-pl961-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn reeve(folder: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_reeve"));
    command.arg("--practice").arg("--workspace").arg(folder);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

/// Each call is a press of its own.
static PRESSES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// One call as the screens make it. `None` when the program is gone before it answered.
fn call(port: u16, key: &str, method: &str, path: &str, body: &str) -> Option<(u16, String)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .ok()?;
    let host = format!("127.0.0.1:{port}");
    write!(
        stream,
        "{method} /api/v1{path} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nX-Reeve-Key: {key}\r\nX-Reeve-Press: press-{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        PRESSES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1_000,
        body.len()
    )
    .ok()?;
    let mut all = String::new();
    stream.read_to_string(&mut all).ok()?;
    let (head, body) = all.split_once("\r\n\r\n")?;
    Some((head.split(' ').nth(1)?.parse().ok()?, body.to_string()))
}

struct Running {
    child: Child,
    port: u16,
    key: String,
}

impl Running {
    fn start(folder: &Path) -> Running {
        let mut child = reeve(folder).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let Some(address) = line.trim().strip_prefix("REEVE_READY http://127.0.0.1:") else {
            let mut why = String::new();
            child
                .stderr
                .take()
                .unwrap()
                .read_to_string(&mut why)
                .unwrap();
            panic!("Reeve did not start: {why}");
        };
        let (port, key) = address.split_once("/#key=").unwrap();
        Running {
            port: port.parse().unwrap(),
            key: key.to_string(),
            child,
        }
    }

    fn call(&self, method: &str, path: &str, body: &str) -> Option<(u16, String)> {
        call(self.port, &self.key, method, path, body)
    }

    fn set_up(&self) {
        let body = r#"{"business_name":"Kos Test","language":"en","owner_code":"482915"}"#;
        let (status, answer) = self.call("POST", "/setup", body).unwrap();
        assert_eq!(status, 200, "{answer}");
    }

    /// Every start is locked (T-UX-963).
    fn open(&self) {
        let body = r#"{"action":"open","owner_code":"482915"}"#;
        assert_eq!(self.call("GET", "/people", "").unwrap().0, 423);
        let (status, answer) = self.call("POST", "/lock", body).unwrap();
        assert_eq!(status, 200, "{answer}");
    }

    /// The program's own word on itself. A stopped program has read something it cannot trust.
    fn status(&self) -> String {
        let (status, answer) = self.call("GET", "/status", "").unwrap();
        assert_eq!(status, 200, "{answer}");
        assert!(!answer.contains("\"stopped\""), "{answer}");
        answer
    }

    /// Ends it the hard way, as a crash or a forced quit would.
    fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn started_and_stopped_over_and_over_it_finds_everything_again() {
    let f = Folder::new("loop");
    let first = Running::start(&f.0);
    first.set_up();
    first.kill();
    for _ in 0..8 {
        let program = Running::start(&f.0);
        program.open();
        let status = program.status();
        assert!(status.contains("Kos Test"), "{status}");
        assert!(status.contains("\"notices\":[]"), "{status}");
        program.kill();
    }
}

#[test]
fn a_second_start_on_the_same_folder_says_so_and_the_first_goes_on() {
    let f = Folder::new("twice");
    let first = Running::start(&f.0);
    // Two copies at once would both go on for good, so this does not wait for good.
    let mut second = reeve(&f.0).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while second.try_wait().unwrap().is_none() {
        if Instant::now() > end {
            let _ = second.kill();
            first.kill();
            panic!("a second copy runs on the same folder");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let second = second.wait_with_output().unwrap();
    assert!(!second.status.success());
    assert!(second.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&second.stderr).trim(),
        "Reeve is already open with this folder."
    );
    first.status();
    first.kill();
}

#[test]
fn killed_in_the_middle_of_its_work_it_does_not_stop() {
    let f = Folder::new("killed");
    let program = Running::start(&f.0);
    program.set_up();
    program.kill();
    let mut added = 0;
    for round in 0..8u64 {
        let program = Running::start(&f.0);
        program.open();
        let port = program.port;
        let key = program.key.clone();
        let writer = std::thread::spawn(move || {
            let mut answered = 0;
            for n in 0.. {
                let person =
                    format!(r#"{{"name":"Orang {round}-{n}","due_day":5,"amount":100000}}"#);
                match call(port, &key, "POST", "/people", &person) {
                    Some((200, _)) => answered += 1,
                    _ => break,
                }
            }
            answered
        });
        // Not the same moment each round.
        std::thread::sleep(Duration::from_millis(15 + 23 * round));
        program.kill();
        added += writer.join().unwrap();

        let again = Running::start(&f.0);
        again.open();
        again.status();
        let (status, people) = again.call("GET", "/people", "").unwrap();
        assert_eq!(status, 200);
        // Everyone the owner was told about is there. One more may be: saved, not yet answered.
        let there = people.matches("\"due_day\"").count();
        assert!(there >= added, "round {round}: {there} of {added}");
        added = there;
        again.kill();
    }
    assert!(added > 0, "no write got through, so nothing was tried");
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_is_said_in_plain_words() {
    use std::os::unix::fs::PermissionsExt;

    let f = Folder::new("readonly");
    fs::set_permissions(&f.0, fs::Permissions::from_mode(0o500)).unwrap();
    let outside = reeve(&f.0.join("Reeve")).output().unwrap();
    fs::set_permissions(&f.0, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!outside.status.success());
    let why = String::from_utf8_lossy(&outside.stderr);
    assert!(why.starts_with("Reeve cannot use this folder: "), "{why}");
}
