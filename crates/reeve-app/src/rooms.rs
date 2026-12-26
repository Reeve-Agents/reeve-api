//! Every route of the plan, on a real workspace (T-PL-956). It reads the call, asks [`Core`], and
//! answers in the shapes of [`crate::api`].

use crate::api::{
    AddBill, AddFact, AddPerson, AddPromise, AddRow, AddTyped, AddressChange, AgreeAll, ApprovePay,
    ApproveWeek, BackupCall, ChangeAdvance, ChangeAnswer, ChangeAutomation, ChangeBill,
    ChangeClass, ChangeCorrection, ChangeFact, ChangePay, ChangePerson, ChangePromise, ChangeRow,
    ChangeTyped, Decide, Done, EraseCall, ErrorCode, GiveAdvance, HandAnswerIn, HandCameIn,
    HandEmailIn, HandOpenIn, LanguageChoice, LockCall, MarkPaid, NewCorrection, Pause, PeopleLines,
    PersonDone, Problem, ReadBill, Recover, Refusal, ReopenPay, RestoreCall, RowDone, Say, SayAds,
    SayBook, SayThing, Setup, Skip, Tell, TellAnswer, Tongue, WeekLimit,
};
use crate::api::{CameIn, MakeText, PromiseLines};
use crate::core::Core;
use crate::lock::shut;
use crate::parts::ListId;
use crate::plan::Both;
use crate::screens::Screens;
use crate::state::No;
use crate::web::{status_of, Call, Method, Reply, Rooms};
use crate::words::lang;
use serde::de::DeserializeOwned;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub struct House {
    core: Arc<Mutex<Core>>,
    screens: Screens,
}

/// Every route: its first word, and if something follows it. What is not here does not exist, so a
/// test that goes through this list has seen all of them.
pub const ROUTES: &[(Method, &str, bool)] = &[
    (Method::Get, "status", false),
    (Method::Get, "lock", false),
    (Method::Get, "backup", false),
    (Method::Get, "restore", false),
    (Method::Get, "erase", true),
    (Method::Get, "home", false),
    (Method::Get, "tell", false),
    (Method::Get, "ready", false),
    (Method::Get, "people", false),
    (Method::Get, "lists", false),
    (Method::Get, "answers", false),
    (Method::Get, "page", false),
    (Method::Get, "bills", false),
    (Method::Get, "promises", false),
    (Method::Get, "bills", true),
    (Method::Get, "hand", false),
    (Method::Get, "month", true),
    (Method::Get, "pay", true),
    (Method::Get, "things", false),
    (Method::Get, "book-questions", false),
    (Method::Get, "earned", false),
    (Method::Get, "earned", true),
    (Method::Get, "ads", false),
    (Method::Get, "decisions", false),
    (Method::Get, "chat", false),
    (Method::Get, "receipts", false),
    (Method::Post, "setup", false),
    (Method::Post, "language", false),
    (Method::Post, "lock", false),
    (Method::Post, "backup", false),
    (Method::Post, "recover", false),
    (Method::Post, "restore", false),
    (Method::Post, "erase", true),
    (Method::Post, "tell", false),
    (Method::Post, "tell", true),
    (Method::Post, "people", false),
    (Method::Post, "people", true),
    (Method::Post, "people-lines", false),
    (Method::Post, "people-agreed", false),
    (Method::Post, "lists", true),
    (Method::Post, "answers", true),
    (Method::Post, "answer-classes", true),
    (Method::Post, "facts", false),
    (Method::Post, "facts", true),
    (Method::Post, "bills", false),
    (Method::Post, "promises", false),
    (Method::Post, "promise-lines", false),
    (Method::Post, "came-in", false),
    (Method::Post, "promise-text", false),
    (Method::Get, "came-after", false),
    (Method::Get, "desk", false),
    (Method::Post, "promises", true),
    (Method::Post, "bills", true),
    (Method::Post, "hand", true),
    (Method::Post, "month", true),
    (Method::Post, "pay", true),
    (Method::Post, "things", true),
    (Method::Post, "book-questions", true),
    (Method::Post, "ads", true),
    (Method::Post, "decisions", true),
    (Method::Post, "automations", true),
    (Method::Post, "chat", true),
    (Method::Post, "undo", true),
    (Method::Post, "pause", false),
    (Method::Post, "practice", true),
];

/// The core stays usable after a panic in one call: the disk has the last whole state.
fn enter(core: &Mutex<Core>) -> MutexGuard<'_, Core> {
    core.lock().unwrap_or_else(PoisonError::into_inner)
}

impl House {
    pub fn new(core: Core, screens: Screens) -> House {
        House {
            core: Arc::new(Mutex::new(core)),
            screens,
        }
    }

    /// Locks now, and after some minutes without a press (T-PL-967). Every program the owner starts
    /// has it ([`crate::start`]); only tests go without.
    pub fn with_lock(self) -> House {
        enter(&self.core).use_lock();
        self
    }

    pub(crate) fn look<T>(&self, with: impl FnOnce(&mut Core) -> T) -> T {
        with(&mut enter(&self.core))
    }

    /// One look at the clock.
    pub fn tick(&self) {
        enter(&self.core).tick();
    }

    /// For the moment before the program ends: waits until the step in hand is on the disk, and
    /// lets no other one start. There is no way back.
    pub fn rest(&self) {
        std::mem::forget(enter(&self.core));
    }

    /// Looks at the clock about once a second, until the program ends.
    pub fn start_clock(&self) {
        let core = self.core.clone();
        std::thread::spawn(move || loop {
            enter(&core).tick();
            std::thread::sleep(Duration::from_secs(1));
        });
    }
}

/// A change of person that needs a look first: an address that is there would change.
fn unseen(
    core: &Core,
    call: &Call,
    alias: &str,
    t: Tongue,
) -> Result<Option<Vec<AddressChange>>, No> {
    let new: ChangePerson = read(call)?;
    if new.seen || new.remove {
        return Ok(None);
    }
    let check = core.address_check(alias, &new, t)?;
    Ok((!check.is_empty()).then_some(check))
}

fn read<T: DeserializeOwned>(call: &Call) -> Result<T, No> {
    serde_json::from_slice(&call.body).map_err(|_| {
        No::new(
            ErrorCode::BadRequest,
            [
                "Reeve could not read this call.",
                "Reeve tidak bisa membaca permintaan ini.",
            ],
            ["Reload the page.", "Muat ulang halaman."],
        )
    })
}

pub(crate) fn refuse(no: &No, t: Tongue) -> Reply {
    let why = no.why.as_deref().map(String::from);
    let (ask, reason) = match no.code {
        ErrorCode::Asked => (why, None),
        _ => (None, why),
    };
    Reply::json(
        status_of(no.code),
        &Refusal {
            error: Problem {
                code: no.code,
                message: no.message.get(lang(t)).into(),
                next_step: no.next.get(lang(t)).into(),
                reason,
                ask,
                field: no.field,
            },
        },
    )
}

fn done(core: &Core, message: &Both, t: Tongue) -> Reply {
    Reply::json(
        200,
        &Done {
            revision: core.status(None).revision,
            message: message.get(lang(t)).into(),
        },
    )
}

/// What a call does, and its answer.
pub(crate) fn act(core: &mut Core, call: &Call) -> Reply {
    answer(core, call).unwrap_or_else(|no| refuse(&no, call.lang))
}

fn answer(core: &mut Core, call: &Call) -> Result<Reply, No> {
    let t = call.lang;
    let mut parts = call.path.trim_matches('/').splitn(2, '/');
    let (room, id) = (parts.next().unwrap_or(""), parts.next());
    if !ROUTES.contains(&(call.method, room, id.is_some())) {
        return Err(No::not_here());
    }
    let ok = |core: &mut Core, step: Result<Both, No>| step.map(|m| done(core, &m, t));
    match (call.method, room, id) {
        (Method::Get, "status", None) => return Ok(Reply::json(200, &core.status(Some(t)))),
        (Method::Get, "lock", None) => return Ok(Reply::json(200, &core.lock_view(t))),
        (Method::Post, "lock", None) => {
            let said: LockCall = read(call)?;
            let step = core.lock_call(&said);
            return ok(core, step);
        }
        (Method::Get, "backup", None) => return Ok(Reply::json(200, &core.backup_view(t))),
        (Method::Post, "backup", None) => {
            let said: BackupCall = read(call)?;
            let done = core.change(|c, now| c.backup_call(&said, now))?;
            return Ok(Reply::json(200, &done));
        }
        (Method::Post, "recover", None) => {
            let said: Recover = read(call)?;
            let step = core.change(|c, now| c.recover_call(&said, now));
            return ok(core, step);
        }
        (Method::Get, "erase", Some(alias)) => {
            return Ok(Reply::json(200, &core.erase_view(alias, t)?))
        }
        (Method::Post, "erase", Some(alias)) => {
            let said: EraseCall = read(call)?;
            let step = core.change(|c, now| c.erase_call(alias, &said, now));
            return ok(core, step);
        }
        (Method::Get, "restore", None) => return Ok(Reply::json(200, &core.restore_view(t))),
        (Method::Post, "restore", None) => {
            let said: RestoreCall = read(call)?;
            let step = core.change(|c, now| c.restore_call(&said, now));
            return ok(core, step);
        }
        (Method::Get, "chat", None) => return Ok(Reply::json(200, &core.chat_view(t))),
        (Method::Get, "receipts", None) => return Ok(Reply::json(200, &core.receipts(t))),
        (Method::Get, "people", None) => return Ok(Reply::json(200, &core.people(t))),
        (Method::Get, "lists", None) => return Ok(Reply::json(200, &core.lists_view(t))),
        (Method::Get, "bills", None) => return Ok(Reply::json(200, &core.bills_view(t))),
        (Method::Get, "desk", None) => return Ok(Reply::json(200, &core.desk_view(t))),
        (Method::Get, "came-after", None) => return Ok(Reply::json(200, &core.came_after_view(t))),
        (Method::Get, "promises", None) => return Ok(Reply::json(200, &core.promises_view(t))),
        (Method::Get, "hand", None) => return Ok(Reply::json(200, &core.hand_view(t))),
        (Method::Get, "ads", None) => return Ok(Reply::json(200, &core.ads_view(t)?)),
        (Method::Get, "earned", None) => return Ok(Reply::json(200, &core.earned_view(None, t)?)),
        (Method::Get, "earned", Some(address)) => {
            return match address.split_once('/') {
                None => Ok(Reply::json(200, &core.earned_view(Some(address), t)?)),
                Some((month, id)) => Ok(Reply::json(200, &core.earned_from(month, id, t)?)),
            }
        }
        (Method::Get, "book-questions", None) => {
            return Ok(Reply::json(200, &core.book_questions(t)?))
        }
        (Method::Get, "things", None) => return Ok(Reply::json(200, &core.things_view(t)?)),
        (Method::Get, "month", Some(month)) => {
            return Ok(Reply::json(200, &core.month_page(month, t)?))
        }
        (Method::Get, "pay", Some(address)) => {
            let parts: Vec<&str> = address.split('/').collect();
            return match parts[..] {
                [month] => Ok(Reply::json(200, &core.pay_view(month, t)?)),
                [month, "slip", id] => Ok(Reply::json(200, &core.pay_slip(month, id, t)?)),
                _ => Err(No::not_here()),
            };
        }
        (Method::Get, "bills", Some("week")) => return Ok(Reply::json(200, &core.bills_week(t)?)),
        (Method::Get, "answers", None) => return Ok(Reply::json(200, &core.answers_view(t))),
        (Method::Get, "page", None) => return Ok(Reply::json(200, &core.page_view(t))),
        (Method::Get, "home", None) => return Ok(Reply::json(200, &core.home(t))),
        (Method::Get, "tell", None) => return Ok(Reply::json(200, &core.tell_now(t))),
        (Method::Get, "ready", None) => return Ok(Reply::json(200, &crate::ready::sentences(t))),
        (Method::Get, "decisions", None) => return Ok(Reply::json(200, &core.decisions(t))),
        (Method::Post, "language", None) => {
            let said: LanguageChoice = read(call)?;
            let step = core.change(|c, _| {
                c.keep_screen_language(said.language);
                Ok(Both::new("", ""))
            });
            return ok(core, step);
        }
        (Method::Post, "setup", None) => {
            let setup: Setup = read(call)?;
            let step = core.change(|c, _| c.set_up(&setup));
            return ok(core, step);
        }
        _ => {}
    }
    match (call.method, room, id) {
        (Method::Post, "tell", None) => {
            let said: Tell = read(call)?;
            core.change(|c, _| c.tell_reeve(&said))?;
            core.telling_view(t)
                .map(|v| Reply::json(200, &v))
                .ok_or_else(No::not_here)
        }
        (Method::Post, "tell", Some(id)) => {
            let said: TellAnswer = read(call)?;
            // What was dropped is still shown once, as dropped.
            let before = core.telling_view(t);
            core.change(|c, now| c.answer_telling(id, &said, now))?;
            let revision = core.status(None).revision;
            let view = core.telling_view(t).or_else(|| {
                before.map(|mut v| {
                    v.revision = revision;
                    v.step = crate::api::TellStep::Dropped;
                    v.message = Both::new("Dropped.", "Dibatalkan.").get(lang(t)).into();
                    (v.question, v.proposal, v.decision) = (None, None, None);
                    v
                })
            });
            view.map(|v| Reply::json(200, &v)).ok_or_else(No::not_here)
        }
        (Method::Post, "ads", Some(place)) => {
            let said: SayAds = read(call)?;
            let step = core.change(|c, now| c.say_ads(place, &said, now));
            ok(core, step)
        }
        (Method::Post, "book-questions", Some(id)) => {
            let said: SayBook = read(call)?;
            let step = core.change(|c, now| c.say_book(id, &said, now));
            ok(core, step)
        }
        (Method::Post, "things", Some(id)) => {
            let said: SayThing = read(call)?;
            let step = core.change(|c, now| c.say_thing(id, &said, now));
            ok(core, step)
        }
        (Method::Post, "month", Some(address)) => {
            let parts: Vec<&str> = address.split('/').collect();
            match parts[..] {
                [month, "typed"] => {
                    let new: AddTyped = read(call)?;
                    let step = core.change(|c, now| c.typed_add(month, &new, now));
                    ok(core, step)
                }
                [month, "typed", n] => {
                    let n: u32 = n.parse().map_err(|_| No::not_here())?;
                    let new: ChangeTyped = read(call)?;
                    let step = core.change(|c, now| c.typed_change(month, n, &new, now));
                    ok(core, step)
                }
                _ => Err(No::not_here()),
            }
        }
        (Method::Post, "hand", Some(address)) => {
            let parts: Vec<&str> = address.split('/').collect();
            match parts[..] {
                [id, "open"] => {
                    let said: HandOpenIn = read(call)?;
                    let mut opened = core.change(|c, now| c.hand_open(id, &said, t, now))?;
                    opened.revision = core.status(None).revision;
                    Ok(Reply::json(200, &opened))
                }
                [id, "email"] => {
                    let said: HandEmailIn = read(call)?;
                    let mut sent = core.change(|c, now| c.hand_email(id, &said, t, now))?;
                    sent.revision = core.status(None).revision;
                    Ok(Reply::json(200, &sent))
                }
                [id, "email-undo"] => {
                    let step = core.change(|c, now| c.hand_email_undo(id, now));
                    ok(core, step)
                }
                [id, "answer"] => {
                    let said: HandAnswerIn = read(call)?;
                    let step = core.change(|c, now| c.hand_answer(id, &said, now));
                    ok(core, step)
                }
                [id, "came-in"] => {
                    let said: HandCameIn = read(call)?;
                    let step = core.change(|c, now| c.hand_came_in(id, &said, now));
                    ok(core, step)
                }
                _ => Err(No::not_here()),
            }
        }
        (Method::Post, "pay", Some("corrections")) => {
            let new: NewCorrection = read(call)?;
            let step = core.change(|c, now| c.correction_add(&new, now));
            ok(core, step)
        }
        (Method::Post, "pay", Some("advances")) => {
            let new: GiveAdvance = read(call)?;
            let step = core.change(|c, now| c.advance_give(&new, now));
            ok(core, step)
        }
        (Method::Post, "pay", Some(address)) => {
            let parts: Vec<&str> = address.split('/').collect();
            match parts[..] {
                ["corrections", n] => {
                    let n: u32 = n.parse().map_err(|_| No::not_here())?;
                    let new: ChangeCorrection = read(call)?;
                    let step = core.change(|c, now| c.correction_change(n, &new, now));
                    ok(core, step)
                }
                ["advances", n] => {
                    let n: u32 = n.parse().map_err(|_| No::not_here())?;
                    let new: ChangeAdvance = read(call)?;
                    let step = core.change(|c, now| c.advance_change(n, &new, now));
                    ok(core, step)
                }
                [month, "reopen"] => {
                    let said: ReopenPay = read(call)?;
                    let step = core.change(|c, now| c.pay_reopen(month, &said, now));
                    ok(core, step)
                }
                [month, "approve"] => {
                    let said: ApprovePay = read(call)?;
                    let step = core.change(|c, now| c.pay_approve(month, &said, t, now));
                    ok(core, step)
                }
                [month, "paid", id] => {
                    let said: MarkPaid = read(call)?;
                    let step = core.change(|c, now| c.pay_paid(month, id, &said, now));
                    ok(core, step)
                }
                [month, "person", id] => {
                    let new: ChangePay = read(call)?;
                    let step = core.change(|c, _| c.pay_change(month, id, &new, t));
                    ok(core, step)
                }
                _ => Err(No::not_here()),
            }
        }
        // Reads what was typed and changes nothing.
        (Method::Post, "bills", Some("read")) => {
            let said: ReadBill = read(call)?;
            Ok(Reply::json(200, &core.bill_read(&said, t)?))
        }
        (Method::Post, "bills", Some("week/approve")) => {
            let said: ApproveWeek = read(call)?;
            let step = core.change(|c, now| c.bills_week_approve(&said, t, now));
            ok(core, step)
        }
        (Method::Post, "bills", Some("week/limit")) => {
            let new: WeekLimit = read(call)?;
            let step = core.change(|c, now| c.set_week_limit(&new, now));
            ok(core, step)
        }
        (Method::Post, "bills", Some(id)) => {
            let new: ChangeBill = read(call)?;
            let mut done = core.change(|c, now| c.bill_change(id, &new, t, now))?;
            done.revision = core.status(None).revision;
            Ok(Reply::json(200, &done))
        }
        (Method::Post, "bills", None) => {
            let new: AddBill = read(call)?;
            let mut added = core.change(|c, now| c.bill_add(&new, t, now))?;
            added.revision = core.status(None).revision;
            added.read.revision = added.revision;
            Ok(Reply::json(200, &added))
        }
        (Method::Post, "promises", id) => {
            let mut done = match id {
                Some(id) => {
                    let new: ChangePromise = read(call)?;
                    core.change(|c, now| c.promise_change(id, &new, t, now))?
                }
                None => {
                    let new: AddPromise = read(call)?;
                    core.change(|c, now| c.promise_add(&new, t, now))?
                }
            };
            done.revision = core.status(None).revision;
            Ok(Reply::json(200, &done))
        }
        (Method::Post, "promise-text", None) => {
            let said: MakeText = read(call)?;
            let mut made = core.change(|c, now| c.promise_text(&said, t, now))?;
            made.revision = core.status(None).revision;
            Ok(Reply::json(200, &made))
        }
        (Method::Post, "came-in", None) => {
            let said: CameIn = read(call)?;
            let mut done = core.change(|c, now| c.came_in(&said, t, now))?;
            done.revision = core.status(None).revision;
            Ok(Reply::json(200, &done))
        }
        (Method::Post, "promise-lines", None) => {
            let said: PromiseLines = read(call)?;
            let mut all = if said.add {
                core.change(|c, now| c.add_promises(&said, now, t))?
            } else {
                core.read_promises(&said, t)?
            };
            all.revision = core.status(None).revision;
            Ok(Reply::json(200, &all))
        }
        (Method::Post, "people-lines", None) => {
            let said: PeopleLines = read(call)?;
            let mut all = if said.add {
                core.change(|c, now| c.add_people(&said, now, t))?
            } else {
                core.read_people(&said, t)?
            };
            all.revision = core.status(None).revision;
            Ok(Reply::json(200, &all))
        }
        (Method::Post, "people-agreed", None) => {
            let said: AgreeAll = read(call)?;
            let step = core.change(|c, now| c.agree_all(&said, now));
            ok(core, step)
        }
        // An address that would change is shown back first, and nothing is changed.
        (Method::Post, "people", Some(alias)) if unseen(core, call, alias, t)?.is_some() => {
            let check = unseen(core, call, alias, t)?.unwrap_or_default();
            let message = Both::new(
                "Look at the old and the new one, then save. Nothing is changed yet.",
                "Lihat yang lama dan yang baru, lalu simpan. Belum ada yang diubah.",
            );
            Ok(Reply::json(
                200,
                &PersonDone {
                    revision: core.status(None).revision,
                    message: message.get(lang(t)).into(),
                    alias: alias.into(),
                    check,
                },
            ))
        }
        (Method::Post, "people", id) => {
            let (message, alias) = match id {
                None => {
                    let new: AddPerson = read(call)?;
                    core.change(|c, now| c.add_person(&new, now))?
                }
                Some(alias) => {
                    let new: ChangePerson = read(call)?;
                    core.change(|c, now| c.change_person(alias, &new, now))?
                }
            };
            Ok(Reply::json(
                200,
                &PersonDone {
                    revision: core.status(None).revision,
                    message: message.get(lang(t)).into(),
                    alias,
                    check: Vec::new(),
                },
            ))
        }
        (Method::Post, "lists", Some(address)) => {
            let (list, row) = match address.split_once('/') {
                Some((list, row)) => (list, Some(row)),
                None => (address, None),
            };
            let list = ListId::of(list).ok_or_else(No::not_here)?;
            let (message, row) = match row {
                None => {
                    let new: AddRow = read(call)?;
                    core.change(|c, _| c.add_row(list, &new))?
                }
                Some(row) => {
                    let new: ChangeRow = read(call)?;
                    core.change(|c, now| c.change_row(list, row, &new, now))?
                }
            };
            Ok(Reply::json(
                200,
                &RowDone {
                    revision: core.status(None).revision,
                    message: message.get(lang(t)).into(),
                    row,
                },
            ))
        }
        (Method::Post, "answers", Some(id)) => {
            let new: ChangeAnswer = read(call)?;
            let step = core.change(|c, now| c.change_answer(id, &new, now));
            ok(core, step)
        }
        (Method::Post, "answer-classes", Some(id)) => {
            let new: ChangeClass = read(call)?;
            let step = core.change(|c, now| c.change_class(id, &new, now));
            ok(core, step)
        }
        (Method::Post, "facts", None) => {
            let new: AddFact = read(call)?;
            let step = core.change(|c, now| c.add_fact(&new, now));
            ok(core, step)
        }
        (Method::Post, "facts", Some(id)) => {
            let new: ChangeFact = read(call)?;
            let step = core.change(|c, now| c.change_fact(id, &new, now));
            ok(core, step)
        }
        (Method::Post, "decisions", Some(id)) => {
            let said: Decide = read(call)?;
            let step = core.change(|c, now| c.decide(id, &said, now));
            ok(core, step)
        }
        (Method::Post, "automations", Some(id)) => {
            let change: ChangeAutomation = read(call)?;
            let step = core.change(|c, now| c.change_automation(id, change.action, now));
            ok(core, step)
        }
        (Method::Post, "chat", Some(alias)) => {
            let say: Say = read(call)?;
            let step =
                core.change(|c, now| c.customer_says(alias, &say.text, &say.message_id, now));
            ok(core, step)
        }
        (Method::Post, "undo", Some(id)) => {
            let step = core.change(|c, now| c.undo(id, now));
            ok(core, step)
        }
        (Method::Post, "pause", None) => {
            let pause: Pause = read(call)?;
            let step =
                core.change(|c, now| c.set_pause(pause.on, pause.owner_code.as_deref(), now));
            ok(core, step)
        }
        (Method::Post, "practice", Some("skip")) => {
            let skip: Skip = read(call)?;
            let step = core.skip(skip.to);
            ok(core, step)
        }
        _ => Err(No::not_here()),
    }
}

impl Rooms for House {
    fn answer(&self, call: &Call) -> Reply {
        let mut core = enter(&self.core);
        if let Some(no) = shut(&mut core, call) {
            return refuse(&no, call.lang);
        }
        core.once(call)
    }

    fn screen(&self, path: &str) -> Option<Reply> {
        self.screens.get(path)
    }
}
