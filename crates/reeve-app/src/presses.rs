//! One press counts once (T-VF-975). An answer can get lost: the program ends, the computer sleeps,
//! the owner presses again. Then the same press arrives twice, and money would be written down twice.
//!
//! - **Every press has an id of its own** (the head line `X-Reeve-Press`), made by the screens in the
//!   one place that calls the program. The door refuses a change without one ([`crate::web`]).
//! - The ids of the last presses are kept **in the same save as what they changed**, with their
//!   answer. The same id again gets the same answer and nothing is done. The same id with other
//!   content is refused.
//! - Another press that says the same money of the same thing within ten minutes is a question:
//!   "is this other money?" ([`Core::other_money`]).
//!
//! It stands in the middle, before the routes, so a route that is added later has it by itself.
//!
//! **A press that is cut off is finished.** A receipt is written before the state, so a program that
//! ends between the two has a receipt of money that is on no list. Before the first receipt of a
//! press about money the press itself is saved ([`Doing`]). A start that still finds it there does
//! the press again as it was, at its moment: the receipts that are there already are taken as they
//! are ([`reeve_receipts::Ledger::expect_again`]) and the rest is written. Reeve asks nothing,
//! because the owner has said it already; the day tells that it was finished.

use crate::api::{ErrorCode, Tongue};
use crate::core::Core;
use crate::rooms::act;
use crate::state::No;
use crate::web::{status_of, Call, Method, Reply};
use crate::words::{both, lang};
use reeve_control::cost_card::rupiah;
use reeve_receipts::sha256_hex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// So many presses are known by their id.
const KNOWN: usize = 200;
/// Of so many the answer is kept too, and each at most this long.
const ANSWERS: usize = 20;
const LONGEST: usize = 64 * 1024;
/// So long the same money of the same thing is a question.
const SOON: u64 = 600;
/// What the screens get in `ask` when it is this question: they send it again with `again: true`.
pub const AGAIN: &str = "again";

/// Rooms whose answer may hold a code, the link with a customer's number and text, or the name of
/// somebody who was just erased. These are kept nowhere, so not here either.
const NOT_KEPT: [&str; 5] = ["backup", "recover", "erase", "file", "hand"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Press {
    pub id: String,
    /// The hash of what was asked, without the owner's codes in it.
    pub what: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub status: u16,
    pub body: String,
}

/// A press about money, saved before its first receipt and gone with its last save.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Doing {
    pub id: String,
    pub path: String,
    pub lang: Tongue,
    pub body: String,
    /// The moment it is done at, and how many receipts there were before it.
    pub at: u64,
    pub receipts: usize,
}

/// Longer than any press about money, a whole pasted list too.
const LONGEST_PRESS: usize = 256 * 1024;

/// The press, when it writes money down and holds no code: a code is kept nowhere.
fn about_money(call: &Call, id: &str) -> Option<Doing> {
    let path = call.path.trim_matches('/');
    let (room, more) = path
        .split_once('/')
        .map_or((path, None), |(r, m)| (r, Some(m)));
    let money = match (room, more) {
        ("promises" | "promise-lines" | "came-in" | "pay" | "month" | "ads", _) => true,
        ("bills", more) => more != Some("read"),
        ("people" | "things", more) => more.is_some(),
        ("hand", Some(more)) => more.ends_with("/came-in"),
        _ => false,
    };
    let said = serde_json::from_slice::<Value>(&call.body).ok()?;
    let mut open = said.clone();
    without_codes(&mut open);
    let kept = money && open == said && call.body.len() <= LONGEST_PRESS;
    kept.then(|| Doing {
        id: id.into(),
        path: call.path.clone(),
        lang: call.lang,
        body: said.to_string(),
        at: 0,
        receipts: 0,
    })
}

thread_local! {
    static FULL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test seam: the disk is full at the last save of each press from now on, after its receipts.
#[doc(hidden)]
pub fn full_at_the_last_save(on: bool) {
    FULL.with(|f| f.set(on));
}

/// An id as the screens make it: 8 to 64 letters, digits and dashes.
pub fn is_press(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Takes every code out: a hash of six digits beside known words could be tried out.
fn without_codes(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|key, _| !key.contains("code") && key != "typed_back");
            map.values_mut().for_each(without_codes);
        }
        Value::Array(all) => all.iter_mut().for_each(without_codes),
        _ => {}
    }
}

fn what_of(call: &Call) -> String {
    let asked = match serde_json::from_slice::<Value>(&call.body) {
        Ok(mut body) => {
            without_codes(&mut body);
            body.to_string()
        }
        // A file (or a call that no route can read): its bytes are what was asked.
        Err(_) => sha256_hex(&call.body),
    };
    sha256_hex(format!("{}\n{asked}", call.path).as_bytes())
}

impl Core {
    /// Answers one call: a press that is known is not done again.
    pub(crate) fn once(&mut self, call: &Call) -> Reply {
        self.let_go_of_a_held_save();
        let press = call
            .press
            .as_deref()
            .filter(|_| call.method == Method::Post);
        let Some(id) = press else {
            return act(self, call);
        };
        self.up_again();
        let what = what_of(call);
        if let Some(known) = self.state.presses.iter().find(|p| p.id == id) {
            return match &known.answer {
                _ if known.what != what => refused(call, [
                    "This press was already used for something else. Nothing was done.",
                    "Tekanan ini sudah dipakai untuk hal lain. Tidak ada yang dilakukan.",
                ]),
                Some(answer) => Reply {
                    status: answer.status,
                    kind: "application/json; charset=utf-8",
                    body: answer.body.clone().into_bytes(),
                },
                None => refused(call, [
                    "This was already done, and its answer is not kept. Nothing was done a second time.",
                    "Ini sudah dilakukan, dan jawabannya tidak disimpan. Tidak ada yang dilakukan dua kali.",
                ]),
            };
        }
        self.about_to = about_money(call, id);
        self.carry_out(call, id, what)
    }

    /// Does a press and keeps it with its answer, in one save.
    fn carry_out(&mut self, call: &Call, id: &str, what: String) -> Reply {
        // A pause is a receipt only.
        let so_far = |c: &Core| (c.state.revision, c.receipts_so_far());
        let before = so_far(self);
        self.hold_the_save();
        self.in_press = true;
        let reply = act(self, call);
        self.in_press = false;
        self.about_to = None;
        // A call that Reeve could not write down did nothing: the same press may be tried again.
        let stopped = reply.status == status_of(ErrorCode::Stopped);
        let changed = so_far(self) != before && !stopped;
        if changed {
            self.know_press(call, id, what, &reply);
        }
        // Stopped in the middle, it stays there, and is finished when Reeve can write again.
        let over = !stopped && self.state.doing.take().is_some();
        if over && FULL.with(std::cell::Cell::get) {
            let no = No::stopped();
            self.fall_back(&no);
            return crate::rooms::refuse(&no, call.lang);
        }
        match self.save_what_was_held(changed || over) {
            Ok(()) => reply,
            Err(no) => crate::rooms::refuse(&no, call.lang),
        }
    }

    /// The press that was being done when the program ended, or when it could not write any more, is
    /// done again as it was. One without a receipt did nothing yet, and nobody was told that it did:
    /// it is let go.
    pub(crate) fn finish_what_was_cut_off(&mut self) {
        let Some(press) = self.state.doing.clone() else {
            return;
        };
        let there = self.receipts_known().get(press.receipts..);
        let there = there.unwrap_or_default().to_vec();
        if there.is_empty() {
            return self.let_go_of_the_step();
        }
        let call = Call {
            method: Method::Post,
            path: press.path,
            lang: press.lang,
            press: Some(press.id.clone()),
            body: press.body.into_bytes(),
        };
        if let Some(ledger) = self.ledger.as_mut() {
            ledger.expect_again(there);
        }
        self.back_at = Some(press.at);
        let reply = self.carry_out(&call, &press.id, what_of(&call));
        self.back_at = None;
        if let Some(ledger) = self.ledger.as_mut() {
            // Receipts that nobody asked for: `look_for_lost_money_steps` tells of them.
            ledger.stop_expecting();
        }
        if reply.status != 200 {
            return self.let_go_of_the_step();
        }
        let said = serde_json::from_slice::<Value>(&reply.body).unwrap_or_default();
        let said = said["message"].as_str().unwrap_or_default().to_string();
        self.tell_once(
            press.at,
            format!("finished-{}", press.id),
            both(|t| match t {
                Tongue::En => format!("Reeve stopped while it wrote down your last press. It is written down now: {said}"),
                Tongue::Id => format!("Reeve berhenti saat mencatat tekanan terakhir Anda. Sekarang sudah tercatat: {said}"),
            }),
        );
        if let Err(no) = self.save() {
            self.fall_back(&no);
        }
    }

    fn know_press(&mut self, call: &Call, id: &str, what: String, reply: &Reply) {
        let room = call.path.trim_matches('/').split('/').next().unwrap_or("");
        let body = String::from_utf8(reply.body.clone()).ok();
        let keep = |b: &String| !NOT_KEPT.contains(&room) && b.len() <= LONGEST;
        let answer = body.filter(keep).map(|body| Answer {
            status: reply.status,
            body,
        });
        let all = &mut self.state.presses;
        all.push(Press {
            id: id.into(),
            what,
            answer,
        });
        let too_many = all.len().saturating_sub(KNOWN);
        all.drain(..too_many);
        let old = all.len().saturating_sub(ANSWERS);
        all[..old].iter_mut().for_each(|p| p.answer = None);
    }

    /// The owner says money that was already said a moment ago: `said` are the moments at which the
    /// same amount of the same thing was written down and not taken back. Another press may be the
    /// same money (a second window, a slow answer) or other money, and only the owner knows. `again`:
    /// she was asked, and it is other money.
    pub(crate) fn other_money(
        &self,
        amount: u64,
        said: impl Iterator<Item = u64>,
        again: bool,
        now: u64,
    ) -> Result<(), No> {
        let last = said.filter(|at| *at <= now && now - at < SOON).max();
        let Some(at) = last.filter(|_| !again) else {
            return Ok(());
        };
        let minutes = (now - at) / 60;
        let words = both(|t| {
            let sum = rupiah(amount, lang(t));
            match (t, minutes) {
                (Tongue::En, 0) => {
                    format!("{sum} for this was written down just now. Is this other money?")
                }
                (Tongue::En, 1) => {
                    format!("{sum} for this was written down a minute ago. Is this other money?")
                }
                (Tongue::En, n) => {
                    format!("{sum} for this was written down {n} minutes ago. Is this other money?")
                }
                (Tongue::Id, 0) => {
                    format!("{sum} untuk ini baru saja dicatat. Ini uang yang lain?")
                }
                (Tongue::Id, n) => {
                    format!("{sum} untuk ini sudah dicatat {n} menit lalu. Ini uang yang lain?")
                }
            }
        });
        let mut no = No::new(ErrorCode::Asked, [&words.en, &words.id], ["", ""]);
        no.why = Some(AGAIN.into());
        Err(no)
    }
}

fn refused(call: &Call, message: [&str; 2]) -> Reply {
    let no = No::new(
        ErrorCode::Changed,
        message,
        ["Look at the page.", "Lihat halamannya."],
    );
    crate::rooms::refuse(&no, call.lang)
}
