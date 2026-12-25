//! T-PL-950: what a start finds when a file is cut, changed, gone or in use, and when the program
//! was killed in the middle of its work.

use reeve_app::workspace::{Broken, Found, Notice, OpenError, Workspace};
use reeve_receipts::{Body, LifecycleBody, LifecycleEvent};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("reeve-app-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Folder(dir)
    }

    fn open(&self) -> Found<Vec<String>> {
        Workspace::open(&self.0).unwrap()
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// As it is after a day: two receipts, a state for each, and the program has ended.
    fn used(name: &str) -> Folder {
        let f = Folder::new(name);
        let found = f.open();
        let mut l = found.ledger.unwrap();
        for n in ["one", "two"] {
            l.append(&receipt(n)).unwrap();
            let words = vec![n.to_string()];
            found.workspace.save(&words, l.store().known()).unwrap();
        }
        f
    }

    fn change(&self, name: &str, change: impl Fn(&mut Vec<u8>)) {
        let mut bytes = fs::read(self.file(name)).unwrap();
        change(&mut bytes);
        fs::write(self.file(name), bytes).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn receipt(run: &str) -> Body {
    Body::Lifecycle(LifecycleBody {
        at: "2027-01-15T08:00:00+07:00".into(),
        run_id: run.into(),
        event: LifecycleEvent::ScheduleStarted,
        operation_id: None,
        reason: None,
        receipt_hash: None,
    })
}

const STATE: &str = "state.json";
const PREVIOUS: &str = "state.previous.json";
const RECEIPTS: &str = "receipts.jsonl";

fn count(found: &Found<Vec<String>>) -> usize {
    found.ledger.as_ref().unwrap().store().known().len()
}

fn why(found: Found<Vec<String>>) -> Broken {
    found.ledger.err().expect("nothing may be written")
}

#[test]
fn the_first_start_is_empty_and_the_next_one_finds_everything() {
    let f = Folder::new("first");
    let found = f.open();
    assert!(found.state.is_none() && found.notices.is_empty());
    assert_eq!(count(&found), 0);
    drop(found);
    // Opened and closed without any work is still a first start.
    assert_eq!(count(&f.open()), 0);

    let f = Folder::used("next");
    let found = f.open();
    assert_eq!(count(&found), 2);
    assert_eq!(found.state, Some(vec!["two".to_string()]));
    assert_eq!(found.notices, []);
}

#[test]
fn one_copy_at_a_time() {
    let f = Folder::used("twice");
    let first = f.open();
    let second = Workspace::open::<Vec<String>>(&f.0);
    assert!(matches!(second, Err(OpenError::AlreadyOpen)));
    drop(first);
    assert_eq!(count(&f.open()), 2);
}

#[test]
fn a_receipt_cut_off_anywhere_is_set_aside_and_work_goes_on() {
    let whole = Folder::used("cut");
    let bytes = fs::read(whole.file(RECEIPTS)).unwrap();
    // The third receipt was being written when the power went.
    let mut l = whole.open().ledger.unwrap();
    l.append(&receipt("three")).unwrap();
    drop(l);
    let three = fs::read(whole.file(RECEIPTS)).unwrap();
    for end in bytes.len() + 1..three.len() {
        fs::write(whole.file(RECEIPTS), &three[..end]).unwrap();
        let found = whole.open();
        assert_eq!(found.notices, [Notice::HalfReceipt], "cut at {end}");
        assert_eq!(count(&found), 2);
        assert_eq!(fs::read(whole.file(RECEIPTS)).unwrap(), bytes);
    }
    let aside = fs::read(whole.file("receipts.half-written")).unwrap();
    assert!(aside.starts_with(&three[bytes.len()..=bytes.len()]));
    let mut l = whole.open().ledger.unwrap();
    l.append(&receipt("four")).unwrap();
    drop(l);
    let found = whole.open();
    assert_eq!((count(&found), found.notices.len()), (3, 0));
}

/// A write that failed half way leaves something in the file. The next receipt must not be glued
/// to it.
#[test]
fn what_a_failed_write_left_behind_does_not_spoil_the_next_receipt() {
    let f = Folder::used("failed-write");
    let mut l = f.open().ledger.unwrap();
    f.change(RECEIPTS, |b| b.extend_from_slice(b"{\"at\":\"20"));
    l.append(&receipt("three")).unwrap();
    drop(l);
    let found = f.open();
    assert_eq!((count(&found), found.notices.len()), (3, 0));
}

#[test]
fn changed_or_missing_receipts_stop_everything_and_the_state_can_still_be_read() {
    let f = Folder::used("changed");
    let start = fs::read(f.file(RECEIPTS)).unwrap();
    let text = String::from_utf8(start.clone()).unwrap();
    let first = text.lines().next().unwrap();
    for (now, reason) in [
        (text.replacen("one", "0ne", 1), Broken::Receipts),
        (text.replacen("two", "tw0", 1), Broken::Receipts),
        (text.replacen("{", "", 1), Broken::Receipts),
        (text.replacen("08:00", "08:0\u{e9}", 1), Broken::Receipts),
        (text[first.len() + 1..].to_string(), Broken::Receipts),
        (format!("{first}\n"), Broken::ReceiptsMissing),
        (String::new(), Broken::ReceiptsMissing),
        // Cut in the middle of a receipt that was confirmed.
        (text[..text.len() - 9].to_string(), Broken::ReceiptsMissing),
    ] {
        fs::write(f.file(RECEIPTS), &now).unwrap();
        let found = f.open();
        assert_eq!(found.state, Some(vec!["two".to_string()]));
        assert_eq!(why(found), reason, "{now}");
    }
    // A whole chain, and just as long, but not the one this state belongs to.
    let other = Folder::new("other-chain");
    let mut l = other.open().ledger.unwrap();
    for n in ["one", "three"] {
        l.append(&receipt(n)).unwrap();
    }
    fs::copy(other.file(RECEIPTS), f.file(RECEIPTS)).unwrap();
    assert_eq!(why(f.open()), Broken::ReceiptsMissing);
    fs::remove_file(f.file(RECEIPTS)).unwrap();
    assert_eq!(why(f.open()), Broken::ReceiptsMissing);
    // Put back, it works again.
    fs::write(f.file(RECEIPTS), start).unwrap();
    assert_eq!(count(&f.open()), 2);
}

#[test]
fn a_damaged_state_falls_back_to_the_one_before_it() {
    let damage: [Damage; 5] = [
        ("empty", |b| b.clear()),
        ("half", |b| b.truncate(b.len() / 2)),
        ("last byte", |b| {
            b.pop();
        }),
        ("one letter", |b| {
            let at = b.windows(3).rposition(|w| w == b"two").unwrap();
            b[at] = b'T';
        }),
        ("format", |b| b[10] = b'9'),
    ];
    for (name, change) in damage {
        let f = Folder::used("state");
        assert!(fs::read(f.file(STATE))
            .unwrap()
            .starts_with(b"{\"format\":1"));
        f.change(STATE, change);
        let found = f.open();
        assert_eq!(found.notices, [Notice::PreviousState], "{name}");
        assert_eq!(found.state, Some(vec!["one".to_string()]), "{name}");
        assert_eq!(count(&found), 2, "{name}");
        drop(found);
        // Both gone: receipts without a state are not a first start.
        f.change(PREVIOUS, |b| b.fill(b'x'));
        let found = f.open();
        assert_eq!(found.state, None);
        assert_eq!(why(found), Broken::State, "{name}");
    }
    let f = Folder::used("no-state");
    fs::remove_file(f.file(STATE)).unwrap();
    assert_eq!(f.open().notices, [Notice::PreviousState]);
    fs::remove_file(f.file(PREVIOUS)).unwrap();
    assert_eq!(why(f.open()), Broken::State);
}

type Damage = (&'static str, fn(&mut Vec<u8>));

#[cfg(unix)]
#[test]
fn only_the_owner_can_read_the_files() {
    use std::os::unix::fs::PermissionsExt;
    let f = Folder::used("rights");
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&f.0), 0o700);
    for name in [RECEIPTS, STATE, PREVIOUS, "reeve.lock"] {
        assert_eq!(mode(&f.file(name)), 0o600, "{name}");
    }
}

const KILLED: &str = "REEVE_APP_KILLED_IN";

/// The name of a test of this file: alone in its program, or as one part of `all`.
fn name_here(test: &str) -> String {
    match module_path!().split_once("::") {
        Some((_, file)) => format!("{file}::{test}"),
        None => test.to_string(),
    }
}

/// Not a check of its own: the program that the next test kills.
#[test]
fn works_until_it_is_killed() {
    let Some(folder) = std::env::var_os(KILLED) else {
        return;
    };
    let found = Workspace::open::<Vec<String>>(Path::new(&folder)).unwrap();
    let mut l = found.ledger.unwrap();
    let mut state = found.state.unwrap_or_default();
    loop {
        let name = format!("run-{}", l.store().known().len());
        l.append(&receipt(&name)).unwrap();
        println!("receipt");
        state.push(name);
        found.workspace.save(&state, l.store().known()).unwrap();
        println!("state");
    }
}

#[test]
fn killed_at_any_moment_nothing_confirmed_is_lost() {
    let f = Folder::new("killed");
    drop(f.open().workspace.save(&Vec::<String>::new(), &[]));
    let (mut receipts, mut saved) = (0, 0);
    for round in 0..12u32 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &name_here("works_until_it_is_killed"),
                "--nocapture",
            ])
            .env(KILLED, &f.0)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut count_line = |line: &str| match line.rsplit(' ').next() {
            Some("receipt") => receipts += 1,
            Some("state") => saved += 1,
            _ => {}
        };
        for _ in 0..4 + round % 3 {
            count_line(&lines.next().unwrap().unwrap());
        }
        std::thread::sleep(std::time::Duration::from_micros(700 * u64::from(round)));
        child.kill().unwrap();
        child.wait().unwrap();
        lines.map_while(Result::ok).for_each(|l| count_line(&l));

        let found = f.open();
        assert!(!found.notices.contains(&Notice::PreviousState));
        let known = count(&found);
        let state = found.state.unwrap();
        assert!(
            (receipts..=receipts + 1).contains(&known),
            "round {round}: {known} receipts, {receipts} confirmed"
        );
        assert!(
            (saved..=saved + 1).contains(&state.len()),
            "round {round}: {} saved",
            state.len()
        );
        // The next program goes on from what is there.
        receipts = known;
        saved = state.len();
    }
}
