//! One program in a folder of its own, driven through its routes, with a clock the test moves.
#![allow(dead_code)]

use reeve_app::api::Tongue;
use reeve_app::book_store::NewImport;
use reeve_app::chat::Channel;
use reeve_app::core::{Core, Options};
use reeve_app::rooms::House;
use reeve_app::screens::Screens;
use reeve_app::tell::{Proposer, Reading, Request, Rules};
use reeve_app::web::{Call, Method, Rooms};
use reeve_control::book::line::{Day, Head, Kind, Line, Once, Origin, FORMAT};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

/// Monday 25 January 2027, 09:00 in Jakarta.
pub const MONDAY: u64 = 1_800_842_400;
pub const CODE: &str = "482915";
static FOLDERS: AtomicUsize = AtomicUsize::new(0);
static PRESSES: AtomicUsize = AtomicUsize::new(0);

/// A folder of this test file. All files run in one program and each has its own copy of this module
/// and its own count, so the name of the file is part of the folder name.
fn own_folder(what: &str, n: usize) -> PathBuf {
    let file = module_path!().replace("::", "-");
    std::env::temp_dir().join(format!("reeve-{what}-{}-{file}-{n}", std::process::id()))
}

pub struct Program {
    pub folder: PathBuf,
    pub clock: Arc<AtomicU64>,
    house: Option<House>,
    practice: bool,
    messages: usize,
    reads: Option<fn(&str) -> Reading>,
    channel: Channel,
    lock: bool,
    /// A mail server on this computer for the texts by email (T-CN-751).
    pub mail: Option<String>,
}

/// Stands for the rules or a model that know every kind.
struct Reads(fn(&str) -> Reading);

impl Proposer for Reads {
    fn read(&self, request: &Request) -> Reading {
        (self.0)(request.words())
    }
}

impl Program {
    pub fn new(practice: bool) -> Program {
        Program::with(practice, None)
    }

    /// With somebody else reading the owner's words.
    pub fn with(practice: bool, reads: Option<fn(&str) -> Reading>) -> Program {
        let n = FOLDERS.fetch_add(1, Ordering::SeqCst);
        let folder = own_folder("run", n);
        let _ = std::fs::remove_dir_all(&folder);
        let mut p = Program {
            folder,
            clock: Arc::new(AtomicU64::new(MONDAY)),
            house: None,
            practice,
            messages: 0,
            reads,
            channel: Channel::practice(),
            lock: false,
            mail: None,
        };
        p.start();
        p
    }

    /// A program in a folder that already holds a Reeve (one that was put back from a copy), with
    /// the clock at `now`. The folder is taken away with it.
    pub fn existing(folder: PathBuf, now: u64) -> Program {
        let mut p = Program {
            folder,
            clock: Arc::new(AtomicU64::new(now)),
            house: None,
            practice: false,
            messages: 0,
            reads: None,
            channel: Channel::practice(),
            lock: false,
            mail: None,
        };
        p.start();
        p
    }

    /// A folder name that nobody has: for what is put back into it.
    pub fn new_folder() -> PathBuf {
        let n = FOLDERS.fetch_add(1, Ordering::SeqCst);
        own_folder("back", n)
    }

    fn start(&mut self) {
        let clock = self.clock.clone();
        let mut core = Core::open(
            &self.folder,
            Options {
                practice: self.practice,
                clock: Box::new(move || Some(clock.load(Ordering::SeqCst))),
                proposer: match self.reads {
                    Some(reads) => Box::new(Reads(reads)),
                    None => Box::new(Rules),
                },
                rounds: 2,
                channel: self.channel.clone(),
            },
        )
        .unwrap();
        core.use_mail_server(self.mail.clone());
        let house = House::new(core, Screens::default());
        self.house = Some(if self.lock { house.with_lock() } else { house });
    }

    /// The program ends without a word, and starts again.
    pub fn restart(&mut self) {
        self.house = None;
        self.start();
    }

    /// The program starts again, and messages to customers travel by this channel from now on.
    pub fn restart_by(&mut self, channel: Channel) {
        self.channel = channel;
        self.restart();
    }

    /// The program starts again, with a lock from now on.
    pub fn restart_locked(&mut self) {
        self.lock = true;
        self.restart();
    }

    /// A payout file of a place is read in: (thing, kind, amount, day). There is no route for that
    /// yet, so the program ends, the file goes into its book, and it starts again. "+Nastar" is in the
    /// order of the line before it, and "+" too, without the name of a thing.
    pub fn read_in(&mut self, place: &str, lines: &[(&str, Kind, u64, &str)]) -> String {
        let day = |d: &str| Day::try_from(d.to_string()).unwrap();
        let mut order = 0;
        let made: Vec<Line> = lines
            .iter()
            .enumerate()
            .map(|(n, (thing, kind, amount, on))| {
                let (same, thing) = (thing.starts_with('+'), thing.trim_start_matches('+'));
                order = if same { order } else { n };
                (n, order, thing, kind, amount, on)
            })
            .map(|(n, order, thing, kind, amount, on)| Line {
                kind: *kind,
                amount: *amount,
                day: day(on),
                paid_out: Some(day(on)),
                order: Some(format!("{place}-{on}-{order}")),
                sum: None,
                thing: (!thing.is_empty()).then(|| thing.to_string()),
                name: None,
                pieces: (*kind == Kind::Sale).then_some(1),
                place: place.into(),
                origin: Origin::Cell(format!("Income!H{}", n + 6)),
            })
            .collect();
        let head = Head {
            format: FORMAT,
            file: reeve_receipts::sha256_hex(format!("{place}{lines:?}").as_bytes()),
            source: format!("{place}-payout-file"),
            version: 1,
            once: Once::Rows,
            bank: false,
            as_of: made.iter().map(|l| l.day).max().unwrap(),
            lines: made.len() as u32,
        };
        self.add_import(head, made)
    }

    /// Lines of one file of a place as they are, with where they come from. "Order X" and "Sum X" say
    /// what the number is; without one the file has no numbers.
    pub fn read_as(&mut self, place: &str, source: &str, lines: &[(&str, Kind, u64, &str)]) -> String {
        let day = |d: &str| Day::try_from(d.to_string()).unwrap();
        let one = |(n, (number, kind, amount, on)): (usize, &(&str, Kind, u64, &str))| {
            let sum = number.strip_prefix("Sum ").map(String::from);
            Line {
                kind: *kind,
                amount: *amount,
                day: day(on),
                paid_out: sum.is_some().then(|| day(on)),
                order: number.strip_prefix("Order ").map(String::from),
                thing: (sum.is_none() && *kind == Kind::Sale).then(|| "Totebag".into()),
                name: matches!(kind, Kind::OtherIn | Kind::OtherOut).then(|| "Adjustment".into()),
                sum,
                pieces: None,
                place: place.into(),
                origin: Origin::Cell(format!("A!B{}", n + 2)),
            }
        };
        let made: Vec<Line> = lines.iter().enumerate().map(one).collect();
        let orders = made.iter().any(|l| l.order.is_some());
        let head = Head {
            format: FORMAT,
            file: reeve_receipts::sha256_hex(format!("{place}{source}{lines:?}").as_bytes()),
            source: source.into(),
            version: 1,
            once: if orders { Once::Orders } else { Once::Rows },
            bank: false,
            as_of: made.iter().map(|l| l.day).max().unwrap(),
            lines: made.len() as u32,
        };
        self.add_import(head, made)
    }

    /// An import that was read from a file goes into the book, and the program starts again.
    pub fn add_import(&mut self, head: Head, lines: Vec<Line>) -> String {
        let new = NewImport { head, lines, are_orders: Some(true) };
        self.off();
        let now = self.now();
        let options = Options {
            practice: self.practice,
            clock: Box::new(move || Some(now)),
            proposer: Box::new(Rules),
            rounds: 2,
            channel: self.channel.clone(),
        };
        let mut core = Core::open(&self.folder, options).unwrap();
        let id = core.change(|c, now| c.book_add(&new, now)).unwrap().id;
        drop(core);
        self.start();
        id
    }

    /// The program is off.
    pub fn off(&mut self) {
        self.house = None;
    }

    pub fn call(&self, method: Method, path: &str, lang: Tongue, body: Value) -> (u16, Value) {
        // Each call is a press of its own, as the screens do it.
        let n = PRESSES.fetch_add(1, Ordering::SeqCst);
        self.press(&format!("press-{n:06}"), method, path, lang, body)
    }

    /// A call with the id of its press: the same id is the same press.
    pub fn press(
        &self,
        id: &str,
        method: Method,
        path: &str,
        lang: Tongue,
        body: Value,
    ) -> (u16, Value) {
        let reply = self.house.as_ref().unwrap().answer(&Call {
            method,
            path: path.into(),
            lang,
            press: (method == Method::Post).then(|| id.into()),
            body: body.to_string().into_bytes(),
        });
        (reply.status, serde_json::from_slice(&reply.body).unwrap())
    }

    pub fn get(&self, path: &str) -> Value {
        let (status, body) = self.call(Method::Get, path, Tongue::En, Value::Null);
        assert_eq!(status, 200, "{path}: {body}");
        body
    }

    pub fn post(&self, path: &str, body: Value) -> Value {
        let (status, body) = self.call(Method::Post, path, Tongue::En, body);
        assert_eq!(status, 200, "{path}: {body}");
        body
    }

    /// A read that may be refused.
    pub fn call_get(&self, path: &str) -> (u16, Value) {
        self.call(Method::Get, path, Tongue::En, Value::Null)
    }

    /// A call that may be refused.
    pub fn call_post(&self, path: &str, body: Value) -> (u16, Value) {
        self.call(Method::Post, path, Tongue::En, body)
    }

    /// A call that is refused: the status and the words.
    pub fn refused(&self, path: &str, body: Value) -> (u16, String) {
        let (status, body) = self.call(Method::Post, path, Tongue::En, body);
        assert_ne!(status, 200, "{path}: {body}");
        (status, body["error"]["message"].as_str().unwrap().into())
    }

    /// Every word in the receipts, without keys and hashes.
    pub fn words_in_receipts(&self) -> BTreeSet<String> {
        let mut words = BTreeSet::new();
        let text = std::fs::read_to_string(self.folder.join("receipts.jsonl")).unwrap();
        for line in text.lines() {
            collect(&serde_json::from_str(line).unwrap(), &mut words);
        }
        words
    }

    /// What the app around the program asks it, without a route.
    pub fn house(&self) -> &House {
        self.house.as_ref().unwrap()
    }

    /// When the question of the open card of a customer ends (its deadline).
    pub fn deadline_of_question(&self) -> u64 {
        let open = self.open();
        let card = open.iter().find(|c| c["kind"] == "customer_asks").unwrap();
        card["deadline"]["at"].as_u64().unwrap()
    }

    pub fn tick(&self) {
        self.house.as_ref().unwrap().tick();
    }

    pub fn now(&self) -> u64 {
        self.clock.load(Ordering::SeqCst)
    }

    /// Time passes, with a look at the clock every quarter of an hour.
    pub fn wait(&self, seconds: u64) {
        let end = self.now() + seconds;
        while self.now() < end {
            self.clock
                .store(end.min(self.now() + 900), Ordering::SeqCst);
            self.tick();
        }
    }

    pub fn set_up(&self) {
        self.post(
            "/setup",
            json!({"business_name": "Kost Contoh", "language": "en", "owner_code": CODE}),
        );
    }

    pub fn add(&self, name: &str, due_day: u8, amount: u64) -> String {
        // Somebody who agreed: without that nothing Reeve starts reaches them (T-PL-966).
        let agreed = json!({"how": "said_so", "words": null});
        let new = json!({"name": name, "due_day": due_day, "amount": amount, "agreed": agreed});
        self.post("/people", new)["alias"].as_str().unwrap().into()
    }

    pub fn open(&self) -> Vec<Value> {
        let open = self.get("/decisions")["open"].as_array().unwrap().clone();
        // The number on every screen is the number of cards.
        assert_eq!(self.get("/status")["open_decisions"], open.len());
        open
    }

    /// The only open decision, which must be of this kind.
    pub fn only(&self, kind: &str) -> Value {
        let open = self.open();
        assert_eq!(open.len(), 1, "{open:#?}");
        assert_eq!(open[0]["kind"], kind);
        open[0].clone()
    }

    pub fn decide(&self, card: &Value, answer: Value) -> Value {
        self.post(
            &format!("/decisions/{}", card["id"].as_str().unwrap()),
            answer,
        )
    }

    pub fn says(&mut self, alias: &str, text: &str) -> Value {
        self.messages += 1;
        let id = format!("m-{}", self.messages);
        self.post(
            &format!("/chat/{alias}"),
            json!({"text": text, "message_id": id}),
        )
    }

    /// What one person has in their chat: (from, text).
    pub fn thread(&self, alias: &str) -> Vec<(String, String)> {
        let chat = self.get("/chat");
        let threads = chat["threads"].as_array().unwrap();
        let thread = threads.iter().find(|t| t["person"]["alias"] == alias);
        let text = |v: &Value| v.as_str().unwrap().to_string();
        thread.map_or(Vec::new(), |t| {
            let all = t["messages"].as_array().unwrap().iter();
            all.map(|m| (text(&m["from"]), text(&m["text"]))).collect()
        })
    }

    /// From empty to an approved automation for these people.
    pub fn approved(&self, people: &[(&str, u8, u64)]) {
        self.set_up();
        for (name, due_day, amount) in people {
            self.add(name, *due_day, *amount);
        }
        let words = "remind my tenants three days before the rent is due";
        let told = self.post("/tell", json!({"words": words, "pasted": null}));
        assert_eq!(told["step"], "proposal", "{told}");
        let path = format!("/tell/{}", told["id"].as_str().unwrap());
        let told = self.post(&path, json!({"this_is_it": true}));
        assert_eq!(told["step"], "waiting_for_yes", "{told}");
        let card = self.only("approve_automation");
        self.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        self.house = None;
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A hash or an id made from one. A phone number has digits only, so it is never taken for one.
fn is_hash(word: &str) -> bool {
    let hex = word.bytes().all(|b| b.is_ascii_hexdigit());
    word.len() >= 12 && hex && word.bytes().any(|b| b.is_ascii_alphabetic())
}

/// The text with every hash left out. A search for "0812" finds it in a random hash about once in a
/// hundred runs, and that is no phone number.
pub fn without_hashes(text: &str) -> String {
    let words = text.split_inclusive(|c: char| !c.is_ascii_alphanumeric());
    let kept = words.map(|w| {
        let word = w.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        if is_hash(word) {
            &w[word.len()..]
        } else {
            w
        }
    });
    kept.collect()
}

fn collect(value: &Value, words: &mut BTreeSet<String>) {
    match value {
        Value::String(text) => {
            let all = text.split(|c: char| !c.is_alphanumeric());
            words.extend(
                all.filter(|w| !w.is_empty() && !is_hash(w))
                    .map(str::to_lowercase),
            );
        }
        Value::Array(all) => all.iter().for_each(|v| collect(v, words)),
        Value::Object(all) => all.values().for_each(|v| collect(v, words)),
        _ => {}
    }
}
