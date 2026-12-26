//! T-PL-755: keeping the book. An import is whole or absent, also when the program ends between any
//! two writes; the same file and an overlapping period add nothing; one that is taken out leaves
//! exactly the book from before; and nothing in the folder is touched that is not ours.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_app::api::Tongue;
use reeve_app::backup_file::TEST_COST;
use reeve_app::backup_restore::restore;
use reeve_app::backup_write::{fail_at, steps_so_far, Fault};
use reeve_app::book_store::{Added, NewImport};
use reeve_app::chat::Channel;
use reeve_app::core::{Core, Options};
use reeve_app::state::No;
use reeve_app::tell::Rules;
use reeve_control::book::line::{from_bytes, Day, Head, Kind, Line, Once, Origin, FORMAT};
use reeve_control::schedule::{civil_from_days, days_from_civil, Date};
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

/// The core alone in a folder of its own, set up.
struct Shop {
    core: Option<Core>,
    folder: PathBuf,
}

impl Drop for Shop {
    fn drop(&mut self) {
        fail_at(None);
        self.core = None;
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn open(folder: &std::path::Path) -> Core {
    let options = Options {
        practice: false,
        clock: Box::new(|| Some(MONDAY)),
        proposer: Box::new(Rules),
        rounds: 2,
        channel: Channel::practice(),
    };
    Core::open(folder, options).unwrap()
}

impl Shop {
    fn new() -> Shop {
        let folder = Program::new_folder();
        let mut core = open(&folder);
        let set_up = json!({"business_name": "Kos Melati", "language": "en", "owner_code": CODE});
        core.set_up(&serde_json::from_value(set_up).unwrap()).unwrap();
        Shop {
            core: Some(core),
            folder,
        }
    }

    fn core(&mut self) -> &mut Core {
        self.core.as_mut().unwrap()
    }

    fn restart(&mut self) {
        self.core = None;
        self.core = Some(open(&self.folder));
    }

    fn add(&mut self, new: &NewImport) -> Result<Added, No> {
        self.core().change(|c, now| c.book_add(new, now))
    }

    fn out(&mut self, id: &str) -> Result<(), No> {
        self.core().change(|c, now| c.book_take_out(id, now)).map(|_| ())
    }

    /// The figures of the book, in no order: what somebody sees who does not know the files.
    fn book(&mut self) -> Vec<String> {
        let book = self.core().money_book().unwrap();
        let line = |l: &Line| format!("{} {:?} {} {:?}", l.day, l.kind, l.amount, l.order);
        let mut out: Vec<String> = book.counted().iter().map(|c| line(c.line)).collect();
        out.sort();
        out
    }

    /// The files in `book/`.
    fn files(&self) -> Vec<String> {
        let all = std::fs::read_dir(self.folder.join("book"));
        let all = all.into_iter().flatten().flatten();
        let mut names: Vec<String> = all
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn state(&self) -> Value {
        let text = std::fs::read_to_string(self.folder.join("state.json")).unwrap();
        serde_json::from_str(text.lines().nth(1).unwrap()).unwrap()
    }

    fn on_the_list(&self) -> usize {
        self.state()["book"]["imports"].as_array().map_or(0, Vec::len)
    }

    /// The receipts of the book, in order: what was done with which import.
    fn receipts(&self) -> Vec<String> {
        let text = std::fs::read_to_string(self.folder.join("receipts.jsonl")).unwrap_or_default();
        let all = text.lines().map(|l| serde_json::from_str::<Value>(l).unwrap());
        all.filter(|r| r["workspace"] == "owner-book")
            .map(|r| format!("{} {}", r["action"].as_str().unwrap(), r["subject"].as_str().unwrap()))
            .collect()
    }
}

fn day(n: i64) -> Day {
    let first = Date {
        year: 2027,
        month: 1,
        day: 1,
    };
    Day::new(civil_from_days(days_from_civil(first) + n - 1)).unwrap()
}

/// A payout file of these days: each day has a sale with two equal fees.
fn payouts(days: std::ops::RangeInclusive<i64>) -> NewImport {
    let last = *days.end();
    let line = |kind, amount, on: i64, column: &str| Line {
        kind,
        amount,
        day: day(on),
        paid_out: Some(day(on + 3)),
        order: Some(format!("2701{on:02}ABCDEF")),
        sum: None,
        thing: None,
        name: None,
        pieces: None,
        place: "shopee".into(),
        origin: Origin::Cell(format!("Income!{column}{}", on + 6)),
    };
    let lines: Vec<Line> = days
        .flat_map(|on| {
            [
                line(Kind::Sale, 100_000 + on as u64, on, "H"),
                line(Kind::PlatformFee, 1_250, on, "T"),
                line(Kind::PlatformFee, 1_250, on, "U"),
            ]
        })
        .collect();
    NewImport {
        head: Head {
            format: FORMAT,
            file: format!("{:064x}", lines.len() * 1_000 + last as usize),
            source: "shopee-payout-file".into(),
            version: 1,
            once: Once::Rows,
            bank: false,
            as_of: day(last),
            lines: lines.len() as u32,
        },
        lines,
        are_orders: None,
    }
}

#[test]
fn an_import_is_a_file_that_is_named_by_its_hash_and_is_there_after_a_restart() {
    let mut s = Shop::new();
    let added = s.add(&payouts(1..=10)).unwrap();
    assert_eq!((added.id.as_str(), added.sums.lines), ("F001", 30));
    assert_eq!(added.already, Some(0));
    assert_eq!(added.sums.money_out, 25_000);
    assert_eq!(added.sums.money_in, 1_000_055);
    let files = s.files();
    assert_eq!(files.len(), 1);
    let bytes = std::fs::read(s.folder.join("book").join(&files[0])).unwrap();
    let hash = reeve_receipts::sha256_hex(&bytes);
    assert_eq!(files[0], format!("{hash}.jsonl"));
    assert_eq!(from_bytes(&bytes).unwrap().1, payouts(1..=10).lines);
    let before = s.book();
    s.restart();
    assert_eq!(s.book(), before);
    assert_eq!(s.receipts(), ["book_added F001"]);
    assert!(s.state()["book"]["owed"].is_null());
}

#[test]
fn the_same_file_and_an_overlapping_period_add_nothing_and_taking_out_gives_the_book_before() {
    let mut s = Shop::new();
    s.add(&payouts(1..=10)).unwrap();
    let first = s.book();
    let no = s.add(&payouts(1..=10)).unwrap_err();
    assert!(no.message.en.contains("You already read this file, on Monday 25 January."), "{no:?}");
    assert_eq!((s.on_the_list(), s.files().len()), (1, 1));
    // A longer period: only its new days are more.
    let longer = s.add(&payouts(1..=14)).unwrap();
    assert_eq!((longer.sums.lines, longer.already), (42, Some(30)));
    let both = s.book();
    assert_eq!(both.len(), 42);
    // A period inside it adds nothing.
    let inside = s.add(&payouts(3..=5)).unwrap();
    assert_eq!(inside.already, Some(9));
    assert_eq!(s.book(), both);
    // Out again, in another order than they came in: the book before, each time.
    s.out("F003").unwrap();
    assert_eq!(s.book(), both);
    s.out("F001").unwrap();
    assert_eq!(s.book(), both, "the longer file holds all of it");
    s.restart();
    assert_eq!(s.book(), both);
    s.add(&payouts(1..=10)).unwrap();
    s.out("F002").unwrap();
    assert_eq!(s.book(), first);
    s.out("F004").unwrap();
    assert_eq!((s.book().len(), s.files().len()), (0, 0));
    // An id is never given twice, and one that is out is not here.
    assert_eq!(s.out("F004").unwrap_err().code, reeve_app::api::ErrorCode::NotFound);
    assert_eq!(s.add(&payouts(1..=10)).unwrap().id, "F005");
    let want = "added F001, added F002, added F003, taken_out F003, taken_out F001, added F004, \
                taken_out F002, taken_out F004, added F005";
    assert_eq!(s.receipts().join(", ").replace("book_", ""), want);
}

/// What the program finds after it ended at `step` of `act`, and what the owner finds.
fn ends_at(step: usize, s: &mut Shop, act: impl FnOnce(&mut Shop)) {
    fail_at(Some((step, Fault::Crash)));
    let ended = catch_unwind(AssertUnwindSafe(|| act(s)));
    fail_at(None);
    assert!(ended.is_err(), "step {step} is a step");
    s.restart();
    s.core().tick();
}

#[test]
fn a_program_that_ends_between_any_two_writes_has_the_import_whole_or_not_at_all() {
    let ready = || {
        let mut s = Shop::new();
        s.add(&payouts(1..=3)).unwrap();
        s
    };
    let steps = {
        let mut s = ready();
        fail_at(None);
        s.add(&payouts(4..=9)).unwrap();
        steps_so_far()
    };
    assert_eq!(steps, 9);
    let (mut whole, mut absent) = (0, 0);
    for step in 1..=steps {
        let mut s = ready();
        let before = s.book();
        ends_at(step, &mut s, |s| drop(s.add(&payouts(4..=9))));
        let there = s.on_the_list() == 2;
        // One file for each import on the list, one receipt for each step that counts, no debt.
        assert_eq!(s.files().len(), s.on_the_list(), "step {step}");
        assert!(s.state()["book"]["owed"].is_null(), "step {step}");
        if there {
            whole += 1;
            assert_eq!(s.book().len(), 27, "step {step}");
            assert_eq!(s.receipts(), ["book_added F001", "book_added F002"], "step {step}");
        } else {
            absent += 1;
            assert_eq!(s.book(), before, "step {step}");
            assert_eq!(s.receipts(), ["book_added F001"], "step {step}");
            // The same file can be read again.
            assert_eq!(s.add(&payouts(4..=9)).unwrap().already, Some(0));
        }
        assert!(s.core().receipts(Tongue::En).adds_up);
    }
    assert!(whole >= 2 && absent >= 5, "{whole} {absent}");
}

#[test]
fn a_program_that_ends_while_an_import_is_taken_out_has_it_whole_or_not_at_all() {
    let ready = || {
        let mut s = Shop::new();
        s.add(&payouts(1..=3)).unwrap();
        s.add(&payouts(2..=9)).unwrap();
        s
    };
    let steps = {
        let mut s = ready();
        fail_at(None);
        s.out("F001").unwrap();
        steps_so_far()
    };
    assert_eq!(steps, 6);
    for step in 1..=steps {
        let mut s = ready();
        ends_at(step, &mut s, |s| drop(s.out("F001")));
        let there = s.on_the_list() == 2;
        assert_eq!(there, step == 1, "step {step}");
        assert_eq!(s.files().len(), s.on_the_list(), "step {step}");
        assert_eq!(s.book().len(), if there { 27 } else { 24 }, "step {step}");
        let receipts = s.receipts().len();
        assert_eq!(receipts, if there { 2 } else { 3 }, "step {step}");
        assert!(s.state()["book"]["owed"].is_null(), "step {step}");
    }
}

#[test]
fn a_disk_that_refuses_or_lies_leaves_the_book_as_it_was() {
    for kind in [ErrorKind::StorageFull, ErrorKind::PermissionDenied] {
        for step in 1..=7 {
            let mut s = Shop::new();
            s.add(&payouts(1..=3)).unwrap();
            let before = s.book();
            fail_at(Some((step, Fault::Error(kind))));
            let no = s.add(&payouts(4..=9)).unwrap_err();
            fail_at(None);
            assert!(no.message.en.contains("did nothing"), "step {step}: {no:?}");
            assert_eq!(s.book(), before, "step {step}");
            assert_eq!(s.add(&payouts(4..=9)).unwrap().id, "F002", "step {step}");
            s.restart();
            assert_eq!((s.files().len(), s.book().len()), (2, 27), "step {step}");
        }
    }
    let mut s = Shop::new();
    s.add(&payouts(1..=3)).unwrap();
    let before = s.book();
    fail_at(Some((2, Fault::Lie)));
    assert!(s.add(&payouts(4..=9)).is_err(), "what was read back is not what was written");
    fail_at(None);
    assert_eq!((s.book(), s.files().len()), (before, 1));
}

#[test]
fn at_the_start_a_rest_of_ours_goes_and_nothing_else_does() {
    let mut s = Shop::new();
    s.add(&payouts(1..=3)).unwrap();
    let good = s.files();
    let book = s.folder.join("book");
    let hash = "a1".repeat(32);
    let ours = [format!("{hash}.jsonl"), format!("{hash}.jsonl.partial"), format!("{}.partial", good[0])];
    let others = [
        "notes.txt".to_string(),
        format!("{}.jsonl", "C3".repeat(32)),
        format!("{}.jsonl", "a1".repeat(31)),
        format!("{hash}.json"),
        format!("x{hash}.jsonl"),
        format!("{hash}.jsonl.bak"),
    ];
    for name in ours.iter().chain(&others) {
        std::fs::write(book.join(name), "x").unwrap();
    }
    // A folder with such a name is nobody's rest.
    std::fs::create_dir(book.join(format!("{}.jsonl", "b2".repeat(32)))).unwrap();
    s.restart();
    let mut want: Vec<String> = good.iter().chain(&others).cloned().collect();
    want.push(format!("{}.jsonl", "b2".repeat(32)));
    want.sort();
    assert_eq!(s.files(), want);
    assert_eq!(s.book().len(), 9);
    // The program ends right after the list was saved, and then that state cannot be read. The one
    // before it does not know the import, and its file is not thrown away.
    fail_at(Some((8, Fault::Crash)));
    let ended = catch_unwind(AssertUnwindSafe(|| drop(s.add(&payouts(4..=9)))));
    fail_at(None);
    assert!(ended.is_err() && s.on_the_list() == 2);
    let before = s.files();
    s.core = None;
    std::fs::write(s.folder.join("state.json"), "broken").unwrap();
    s.restart();
    let known = s.core().money_book().unwrap().ids;
    assert_eq!((s.files(), known), (before, vec!["F001".to_string()]));
}

#[test]
fn a_file_that_is_missing_or_changed_gives_no_figures_and_is_named() {
    for damage in ["gone", "cut", "changed"] {
        let mut s = Shop::new();
        s.add(&payouts(1..=3)).unwrap();
        s.add(&payouts(4..=9)).unwrap();
        let name = s.state()["book"]["imports"][0]["hash"].as_str().unwrap().to_string();
        let path = s.folder.join("book").join(format!("{name}.jsonl"));
        let text = std::fs::read_to_string(&path).unwrap();
        match damage {
            "gone" => std::fs::remove_file(&path).unwrap(),
            "cut" => std::fs::write(&path, &text[..text.len() / 2]).unwrap(),
            _ => std::fs::write(&path, text.replacen("100001", "900001", 1)).unwrap(),
        }
        s.restart();
        let no = s.core().money_book().unwrap_err();
        let says = "the one you read on Monday 25 January, with 9 lines";
        assert!(no.message.en.contains(says), "{damage}: {no:?}");
        // At the start it is said when it can be seen without reading everything.
        let status = s.core().status(None);
        assert_eq!(serde_json::to_string(&status).unwrap().contains(says), damage != "changed");
        // The way out that the words name.
        s.out("F001").unwrap();
        assert_eq!(s.book().len(), 18);
        assert_eq!(s.add(&payouts(1..=3)).unwrap().already, Some(0));
        assert_eq!(s.book().len(), 27);
    }
}

#[test]
fn what_is_about_a_buyer_is_in_no_file_and_a_name_in_a_thing_can_be_found() {
    let mut s = Shop::new();
    let mut some = payouts(1..=12);
    some.lines[4].thing = Some("Pulsa 50rb 0812-3456-7890".into());
    some.lines[5].thing = Some("Kaos sari.contoh@surat.id L".into());
    some.lines[6].thing = Some("Mug 3174056503900001".into());
    // One odd row: a phone number where the order number belongs.
    some.lines[33].order = Some("+62 813-9876-5432".into());
    some.lines[0].order = Some("budi@surat.id".into());
    let added = s.add(&some).unwrap();
    assert_eq!((added.left_out.names, added.left_out.orders), (3, 2));
    assert_eq!(added.sums.lines, 36, "no money is lost with it");
    s.core().tick();
    s.restart();
    let mut all = String::new();
    let mut folders = vec![s.folder.clone()];
    while let Some(folder) = folders.pop() {
        for e in std::fs::read_dir(folder).unwrap() {
            let path = e.unwrap().path();
            match path.is_dir() {
                true => folders.push(path),
                false => all.push_str(&String::from_utf8_lossy(&std::fs::read(path).unwrap())),
            }
        }
    }
    let no_marks = common::without_hashes(&all).replace(['-', ' '], "");
    for bad in ["3456", "surat.id", "sari.contoh", "9876", "3174", "budi"] {
        assert!(!no_marks.contains(bad), "{bad}");
    }
    for good in ["\"Pulsa 50rb\"", "\"Kaos L\"", "\"Mug\""] {
        assert!(all.contains(good), "{good}");
    }
    s.out("F001").unwrap();
    // A column of phone numbers is refused; with a few rows the owner is asked.
    let mut phones = payouts(1..=30);
    for (n, l) in phones.lines.iter_mut().enumerate() {
        l.order = Some(format!("0812345{:05}", n / 3));
    }
    let no = s.add(&phones).unwrap_err();
    assert!(no.message.en.contains("nothing was kept"), "{no:?}");
    phones.lines.truncate(9);
    phones.head.lines = 9;
    let no = s.add(&phones).unwrap_err();
    assert_eq!(no.code, reeve_app::api::ErrorCode::Asked);
    assert!(!format!("{no:?}").contains("0812"));
    assert_eq!((s.on_the_list(), s.files().len()), (0, 0));
    phones.are_orders = Some(false);
    let added = s.add(&phones).unwrap();
    assert_eq!((added.id.as_str(), added.left_out.orders), ("F002", 3));
    s.out("F002").unwrap();
    let mut mug = payouts(1..=3);
    mug.lines[0].thing = Some("Mug nama RINA".into());
    s.add(&mug).unwrap();
    s.add(&payouts(4..=6)).unwrap();
    assert_eq!(s.core().book_files_with(" rina "), ["F003"]);
    assert!(s.core().book_files_with("Sari").is_empty());
    assert!(s.core().book_files_with("  ").is_empty());
}

const DAY: u64 = 86_400;

fn at(now: u64) -> Options {
    Options {
        practice: false,
        clock: Box::new(move || Some(now)),
        proposer: Box::new(Rules),
        rounds: 2,
        channel: Channel::practice(),
    }
}

/// A folder for the copies beside the shop, and the recovery code.
fn with_copies(s: &mut Shop) -> (PathBuf, String) {
    let spot = s.folder.with_extension("copies");
    std::fs::create_dir_all(&spot).unwrap();
    let mut say = |said: Value| {
        let call = serde_json::from_value(said).unwrap();
        s.core().change(|c, now| c.backup_call(&call, now)).unwrap()
    };
    say(json!({"folder": spot.to_string_lossy()}));
    let done = serde_json::to_value(say(json!({"make_code": true}))).unwrap();
    let code = done["code"].as_str().unwrap().to_string();
    say(json!({"typed_back": code}));
    (spot, code)
}

fn newest_copy(spot: &std::path::Path) -> PathBuf {
    let all = std::fs::read_dir(spot).unwrap();
    let mut all: Vec<_> = all.map(|e| e.unwrap().path()).collect();
    all.retain(|p| p.extension().is_some_and(|e| e == "age"));
    all.sort_by_key(|p| p.metadata().unwrap().modified().unwrap());
    all.pop().unwrap()
}

fn copy_now(s: &mut Shop) {
    let call = serde_json::from_value(json!({"now": true})).unwrap();
    s.core().change(|c, now| c.backup_call(&call, now)).unwrap();
}

#[test]
fn a_locked_copy_and_a_restore_bring_the_book_back_and_only_what_is_on_its_list() {
    let mut s = Shop::new();
    let (spot, code) = with_copies(&mut s);
    s.add(&payouts(1..=10)).unwrap();
    s.add(&payouts(8..=14)).unwrap();
    s.add(&payouts(20..=22)).unwrap();
    s.out("F003").unwrap();
    std::fs::write(s.folder.join("book").join("notes.txt"), "not ours").unwrap();
    copy_now(&mut s);
    let file = newest_copy(&spot);
    // A copy is locked: nothing of the book can be read in it.
    let bytes = std::fs::read(&file).unwrap();
    assert!(!bytes.windows(8).any(|w| w == b"shopee-p"));
    let steps = {
        let into = Program::new_folder();
        fail_at(None);
        restore(&file, &code, TEST_COST, &into, at(MONDAY + 3 * DAY)).unwrap();
        let steps = steps_so_far();
        let mut back = Shop {
            core: Some(open(&into)),
            folder: into,
        };
        assert_eq!(back.book(), s.book());
        let mut listed = s.files();
        listed.retain(|n| n != "notes.txt");
        assert_eq!((back.files(), listed.len()), (listed, 2));
        // It goes on from there: the same file is known, and the ids go on.
        assert!(back.add(&payouts(1..=10)).is_err());
        assert_eq!(back.add(&payouts(20..=22)).unwrap().id, "F004");
        steps
    };
    // A program that ends at any step of the restore leaves the whole folder or none.
    for step in 1..=steps {
        let into = Program::new_folder();
        fail_at(Some((step, Fault::Crash)));
        let ended = catch_unwind(AssertUnwindSafe(|| {
            restore(&file, &code, TEST_COST, &into, at(MONDAY + 3 * DAY))
        }));
        fail_at(None);
        assert!(ended.is_err(), "step {step} is a step");
        if into.exists() {
            let mut back = Shop {
                core: Some(open(&into)),
                folder: into,
            };
            assert_eq!(back.book(), s.book(), "step {step}");
        }
    }
    let _ = std::fs::remove_dir_all(&spot);
}

#[test]
fn a_copy_is_made_while_a_file_of_the_book_is_missing_and_says_so_after_the_restore() {
    let mut s = Shop::new();
    let (spot, code) = with_copies(&mut s);
    s.add(&payouts(1..=3)).unwrap();
    s.add(&payouts(4..=9)).unwrap();
    let gone = s.state()["book"]["imports"][0]["hash"].as_str().unwrap().to_string();
    std::fs::remove_file(s.folder.join("book").join(format!("{gone}.jsonl"))).unwrap();
    copy_now(&mut s);
    let into = Program::new_folder();
    restore(&newest_copy(&spot), &code, TEST_COST, &into, at(MONDAY + DAY)).unwrap();
    let mut back = Shop {
        core: Some(open(&into)),
        folder: into,
    };
    assert!(back.core().money_book().is_err());
    let status = serde_json::to_string(&back.core().status(None)).unwrap();
    assert!(status.contains("cannot be read any more"), "{status}");
    back.out("F001").unwrap();
    assert_eq!(back.book().len(), 18);
    let _ = std::fs::remove_dir_all(&spot);
}

#[test]
fn a_copy_holds_no_path_outside_the_book() {
    use reeve_app::book_store::is_book_path;
    let hash = "a1".repeat(32);
    assert!(is_book_path(&format!("book/{hash}.jsonl")));
    for bad in [
        format!("{hash}.jsonl"),
        format!("book/../{hash}.jsonl"),
        format!("/book/{hash}.jsonl"),
        format!("book/{hash}.jsonl/x"),
        format!("book/{hash}"),
        format!("book\\{hash}.jsonl"),
        format!("book/{}.jsonl", "g1".repeat(32)),
        "book/state.json".into(),
        "book/".into(),
    ] {
        assert!(!is_book_path(&bad), "{bad}");
    }
}

#[test]
fn an_erased_customer_with_a_word_of_the_book_as_name_leaves_the_book_as_it_is() {
    let mut p = Program::new(false);
    p.set_up();
    p.off();
    let mut s = Shop {
        core: Some(open(&p.folder)),
        folder: p.folder.clone(),
    };
    s.add(&payouts(1..=3)).unwrap();
    let before = s.book();
    s.core = None;
    p.restart();
    p.add("Shopee Payout", 5, 1_000_000);
    p.post("/erase/K01", json!({"owner_code": CODE}));
    assert_eq!(p.get("/people")["people"].as_array().unwrap().len(), 0);
    p.off();
    s.core = Some(open(&p.folder));
    assert_eq!(s.book(), before);
}
