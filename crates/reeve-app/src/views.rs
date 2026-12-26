//! What the screens read (T-PL-956). Nothing here changes anything.

use crate::api::{
    Agreed, AgreedHow, Automation as Row, AutomationState, Chat, Home, Leaving, Line as LineView,
    Mode, Page, People, PersonRow, Post, Receipt, Receipts, Status, TellNow, Thread, Tongue,
};
use crate::core::Core;
use crate::plan::Agreement;
use crate::say;
use crate::state::Line;
use crate::words::{day, lang, moment, pick, start_of};
use reeve_control::cost_card::rupiah;
use reeve_control::outbox::{ItemStatus, Origin};
use reeve_control::schedule::wib_day;
use reeve_receipts::{verify, Entry};
use std::collections::BTreeSet;

fn permission_text(agreed: Option<&Agreement>, t: Tongue) -> String {
    let Some(a) = agreed else {
        return pick(
            t,
            "No permission written down yet.",
            "Belum ada persetujuan tercatat.",
        )
        .into();
    };
    let how = match a.how {
        AgreedHow::WroteFirst => pick(t, "they wrote first", "mereka yang menulis duluan"),
        AgreedHow::Contract => pick(t, "it is in the contract", "ada di kontrak"),
        AgreedHow::SaidSo => pick(t, "they said so", "mereka bilang setuju"),
        AgreedHow::Other => a.words.as_deref().unwrap_or_default(),
    };
    let since = day(a.at, t).text;
    match t {
        Tongue::En => format!("Agreed: {how}. Written down {since}."),
        Tongue::Id => format!("Setuju: {how}. Dicatat {since}."),
    }
}

impl Core {
    pub fn status(&self, t: Option<Tongue>) -> Status {
        let language = self.language();
        let t = t.unwrap_or(language);
        let mut notices: Vec<String> = self.notices.iter().map(|n| n.get(lang(t)).into()).collect();
        notices.extend(
            self.pay_drift_notices()
                .iter()
                .map(|n| String::from(n.get(lang(t)))),
        );
        if let Some(why) = &self.broken {
            notices.insert(0, why.get(lang(t)).into());
        } else if self.mode() == crate::api::Mode::Stopped {
            let no = crate::state::No::stopped();
            notices.insert(
                0,
                format!("{} {}", no.message.get(lang(t)), no.next.get(lang(t))),
            );
        }
        Status {
            revision: self.state.revision,
            mode: self.mode(),
            notices,
            business_name: self.state.setup.as_ref().map(|s| s.business_name.clone()),
            language,
            chosen_language: self.state.screen_language,
            now: moment(self.now().unwrap_or_default(), t),
            practice_clock: self.state.practice.is_some(),
            open_decisions: self.open_decisions() as u32,
            locks_in: self.locks_in(),
        }
    }

    pub fn home(&self, t: Tongue) -> Home {
        let now = self.now().unwrap_or_default();
        let everyone: BTreeSet<&String> = self.state.people.iter().map(|p| &p.alias).collect();
        let automations = self.state.automations.iter().filter_map(|a| {
            let version = a
                .approved
                .as_ref()
                .or(a.waiting.as_ref().map(|w| &w.version))?;
            let plan = version.plan()?;
            let state = match (&a.approved, a.stopped) {
                // The same one waits for a new yes, by another way to the customers.
                (Some(_), true) if a.waiting.is_some() => AutomationState::WaitingForYes,
                (Some(_), true) => AutomationState::Stopped,
                (Some(_), false) => AutomationState::On,
                (None, _) => AutomationState::WaitingForYes,
            };
            let on = state == AutomationState::On;
            Some(Row {
                id: a.id.clone(),
                name: plan.parts.name.get(lang(t)).into(),
                state,
                state_text: match state {
                    AutomationState::On => match self.mode() {
                        Mode::Stopped => {
                            pick(t, "On, but Reeve has stopped", "Aktif, tapi Reeve berhenti")
                        }
                        Mode::Paused => {
                            pick(t, "On, but Reeve is paused", "Aktif, tapi Reeve dijeda")
                        }
                        _ => pick(t, "On", "Aktif"),
                    },
                    AutomationState::Stopped => pick(t, "Stopped", "Dihentikan"),
                    AutomationState::WaitingForYes => {
                        pick(t, "Waits for your approval", "Menunggu persetujuan Anda")
                    }
                }
                .into(),
                does: match self.level(a) {
                    reeve_control::limits::Level::Ask => say::does(&plan, t, self.by_hand()),
                    _ => say::does_by_itself(&plan, t),
                },
                next_run: on
                    .then(|| self.next_shown(&plan, now))
                    .flatten()
                    .map(|at| moment(at, t)),
                people: plan
                    .people()
                    .iter()
                    .filter(|p| everyone.contains(p))
                    .cloned()
                    .collect(),
                not_included: self
                    .everyone_for(&plan.parts.when)
                    .into_iter()
                    .filter(|p| on && !plan.people().is_empty() && !plan.people().contains(p))
                    .collect(),
                place: plan.parts.place,
                trust: self.trust_view(a, t),
            })
        });
        let lines = |attention: bool| -> Vec<LineView> {
            let all = self.state.lines.iter().rev();
            all.filter(|l| l.attention == attention)
                .take(20)
                .map(|l| line(l, t))
                .collect()
        };
        let today = wib_day(now).0;
        let alone = self.state.lines.iter().rev();
        let alone = alone
            .filter(|l| l.by_itself && wib_day(l.at).0 == today)
            .map(|l| line(l, t));
        let mut leaving: Vec<Leaving> = self
            .day
            .outbox
            .items()
            .iter()
            // A pause holds one past its ten minutes: it has not left and can still be taken back.
            .filter(|i| i.status == ItemStatus::Staged && (i.due_at > now || self.paused()))
            .map(|i| Leaving {
                id: i.key.as_str().into(),
                to: self.who(&i.parts.tenant_alias, t),
                text: i.text.clone(),
                leaves: moment(i.due_at, t),
                by_itself: matches!(i.origin, Origin::Auto(_)),
            })
            .collect();
        leaving.sort_by_key(|l| l.leaves.at);
        Home {
            revision: self.state.revision,
            title: pick(t, "Your day", "Hari Anda").into(),
            summary: crate::decide::waiting_words(self.open_decisions(), t),
            automations: automations.collect(),
            attention: lines(true),
            activity: lines(false),
            leaving_soon: leaving,
            by_hand: self.by_hand(),
            by_itself: alone.collect(),
            bills_due: self.bills_due_card(t),
        }
    }

    pub fn tell_now(&self, t: Tongue) -> TellNow {
        let current = self.telling_view(t);
        TellNow {
            revision: self.state.revision,
            // While a sentence is in hand, the second wish is said in its notes.
            rest: self.state.rest.clone().filter(|_| current.is_none()),
            current,
        }
    }

    pub fn people(&self, t: Tongue) -> People {
        let now = self.now().unwrap_or_default();
        let row = |p: &crate::plan::Person| PersonRow {
            alias: p.alias.clone(),
            way: self.way_of(&p.alias),
            name: p.name.clone(),
            due_day: p.due_day,
            amount: p.amount,
            amount_text: match p.amount {
                0 => pick(t, "No monthly amount", "Tidak ada tagihan bulanan").into(),
                amount => rupiah(amount, lang(t)),
            },
            no_monthly: p.amount == 0,
            next_due: day(Core::due_at(p.due_day, now), t),
            paid: p.paid.contains(&Core::next_due(p.due_day, now).to_string()),
            last_due: Core::last_due(p, now).map(|d| day(start_of(d), t)),
            last_paid: Core::last_due(p, now).is_some_and(|d| p.paid.contains(&d.to_string())),
            stopped: self.has_stopped(&p.alias, now),
            phone: p.phone.as_deref().map(crate::address::shown),
            email: p.email.clone(),
            agreed: p.agreed.as_ref().map(|a| Agreed {
                how: a.how,
                words: a.words.clone(),
                since: moment(a.at, t),
            }),
            permission_text: permission_text(p.agreed.as_ref(), t),
            shared_text: self.shared_text(&p.alias, t),
        };
        People {
            revision: self.state.revision,
            people: self.state.people.iter().map(row).collect(),
        }
    }

    pub fn chat_view(&self, t: Tongue) -> Chat {
        let now = self.now().unwrap_or_default();
        let gone = self.state.gone.iter();
        let gone = gone.filter(|p| !p.erased);
        let gone = gone.filter(|p| self.chat.said().iter().any(|s| s.alias == p.alias));
        let threads = self.state.people.iter().chain(gone).map(|p| Thread {
            person: self.who(&p.alias, t),
            stopped: self.has_stopped(&p.alias, now),
            messages: self
                .chat
                .said()
                .iter()
                .filter(|s| s.alias == p.alias)
                .map(|s| Core::bubble(s, t))
                .collect(),
        });
        Chat {
            revision: self.state.revision,
            notice: pick(
                t,
                "This is a practice chat. Nothing really goes out.",
                "Ini obrolan latihan. Tidak ada yang benar-benar terkirim.",
            )
            .into(),
            threads: threads.collect(),
        }
    }

    /// The practice page (T-CN-953), newest first.
    pub fn page_view(&self, t: Tongue) -> Page {
        let post = |s: &crate::chat::Said| Post {
            text: s.text.clone(),
            when: moment(s.at, t),
        };
        Page {
            revision: self.state.revision,
            notice: pick(
                t,
                "This is a practice page. Nobody else can see it.",
                "Ini halaman latihan. Tidak ada orang lain yang bisa melihatnya.",
            )
            .into(),
            posts: self.page.said().iter().rev().map(post).collect(),
        }
    }

    pub fn receipts(&self, t: Tongue) -> Receipts {
        let entries = match &self.ledger {
            Some(ledger) => ledger.store().known().to_vec(),
            // Stopped: show what can still be read, without trusting it.
            None => reeve_receipts::read_entries(&self.workspace.folder().join("receipts.jsonl"))
                .unwrap_or_default(),
        };
        let adds_up = self.broken.is_none() && verify(&entries).is_ok();
        Receipts {
            revision: self.state.revision,
            adds_up,
            message: if adds_up {
                pick(
                    t,
                    "Every receipt fits the one before it. This shows that nothing in between was changed. It cannot show that the last ones were not cut off.",
                    "Setiap catatan cocok dengan catatan sebelumnya. Ini menunjukkan tidak ada yang diubah di tengahnya. Ini tidak bisa menunjukkan bahwa catatan terakhir tidak dipotong.",
                )
            } else {
                pick(
                    t,
                    "The receipts do not add up. Something was changed, damaged or removed. Reeve sends nothing.",
                    "Catatannya tidak cocok. Ada yang diubah, rusak, atau dihapus. Reeve tidak mengirim apa pun.",
                )
            }
            .into(),
            receipts: entries
                .iter()
                .enumerate()
                .rev()
                .take(200)
                .map(|(n, e)| {
                    let mut line = receipt(n as u64, e, t);
                    for p in self.state.gone.iter().filter(|p| p.erased) {
                        let gone = pick(t, "(erased person)", "(orang yang dihapus)");
                        line.text = line.text.replace(&format!("({})", p.alias), gone);
                    }
                    line
                })
                .collect(),
        }
    }
}

fn line(l: &Line, t: Tongue) -> LineView {
    LineView {
        when: moment(l.at, t),
        text: l.text.get(lang(t)).into(),
        receipt: l.receipt,
    }
}

/// `2027-01-29T08:00:00+07:00` as Unix seconds.
pub(crate) fn seconds(at: &str) -> Option<u64> {
    let part = |from: usize, to: usize| at.get(from..to)?.parse::<u32>().ok();
    let date = reeve_control::schedule::Date {
        year: at.get(0..4)?.parse().ok()?,
        month: part(5, 7)?,
        day: part(8, 10)?,
    };
    let time = part(11, 13)? * 3_600 + part(14, 16)? * 60 + part(17, 19)?;
    Some(crate::words::start_of(date) + u64::from(time))
}

fn receipt(number: u64, e: &Entry, t: Tongue) -> Receipt {
    let f = e.fields();
    let text = |k: &str| f.get(k).and_then(|v| v.as_str()).unwrap_or("");
    Receipt {
        number,
        when: moment(seconds(text("at")).unwrap_or_default(), t),
        text: in_words(e, t),
        fingerprint: e.entry_hash().unwrap_or("").chars().take(12).collect(),
    }
}

/// One receipt in plain words. A kind nobody named here is shown by its own code, never hidden.
fn in_words(e: &Entry, t: Tongue) -> String {
    let f = e.fields();
    let text = |k: &str| f.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let number = |k: &str| f.get(k).and_then(serde_json::Value::as_i64).unwrap_or(0);
    let what = match text("kind") {
        "receipt" => {
            return pick(
                t,
                "The checker planted {p} mistakes in an automation and found {c}",
                "Pemeriksa menanam {p} kesalahan di otomatisasi dan menemukan {c}",
            )
            .replace("{p}", &number("planted").to_string())
            .replace("{c}", &number("caught").to_string())
        }
        "approval" => match (text("rulebook_id"), text("outcome")) {
            (reeve_control::autonomy::RULEBOOK, "") => (
                "You let Reeve send the usual ones without asking",
                "Anda mengizinkan Reeve mengirim yang biasa tanpa bertanya",
            ),
            (reeve_control::autonomy::RULEBOOK, _) => (
                "You said: keep asking me. The count starts again",
                "Anda memilih tetap ditanya. Hitungannya mulai lagi",
            ),
            (crate::offer::RULEBOOK, _) => (
                "You approved answering one kind of question",
                "Anda menyetujui jawaban untuk satu jenis pertanyaan",
            ),
            ("global_pause", _) => ("You switched Reeve on again", "Anda menyalakan Reeve lagi"),
            (crate::decide::RULEBOOK, "declined") => (
                "An automation was not approved, or stopped",
                "Satu otomatisasi tidak disetujui, atau dihentikan",
            ),
            (crate::decide::RULEBOOK, _) => (
                "You approved an automation",
                "Anda menyetujui satu otomatisasi",
            ),
            (_, "") => (
                "Who and what your approval covers was written down",
                "Cakupan persetujuan Anda dicatat",
            ),
            _ => ("You said no", "Anda menolak"),
        },
        "lifecycle" => match (text("event"), text("reason")) {
            ("schedule_started", _) => ("A run started", "Satu pengiriman dimulai"),
            ("schedule_skipped", "missed") => ("A run was missed", "Satu pengiriman terlewat"),
            ("schedule_skipped", _) => ("A run was not started", "Satu pengiriman tidak dimulai"),
            ("validator_passed", _) => {
                ("A message passed the check", "Satu pesan lolos pemeriksaan")
            }
            ("validator_failed", _) => (
                "A message did not pass the check",
                "Satu pesan tidak lolos pemeriksaan",
            ),
            ("outbox_staged", "by_itself") => (
                "A usual message waits ten minutes and then leaves by itself",
                "Satu pesan yang biasa menunggu sepuluh menit lalu terkirim sendiri",
            ),
            ("outbox_staged", _) => (
                "You said yes: a message waits ten minutes",
                "Anda setuju: satu pesan menunggu sepuluh menit",
            ),
            ("outbox_undone", why) if crate::leaving::in_words(why).is_some() => {
                crate::leaving::in_words(why).unwrap_or_default()
            }
            ("outbox_undone", _) => ("A message was taken back", "Satu pesan dibatalkan"),
            (event, _) => (event, event),
        },
        "operation" => match (text("event"), text("ref")) {
            ("blocked", "global_pause") => ("You paused everything", "Anda menjeda semuanya"),
            ("blocked", _) => ("Something was held back", "Sesuatu ditahan"),
            ("send_started", _) => ("Sending started", "Pengiriman dimulai"),
            ("message_sent", _) => ("A message was sent", "Satu pesan terkirim"),
            ("message_sent_by_owner", _) => (
                "You said a message arrived",
                "Anda menyatakan satu pesan sampai",
            ),
            (event, _) => (event, event),
        },
        "decision" => match text("action") {
            "auto_run" if text("run_id").starts_with("reply-") => (
                "An answer went well and counts",
                "Satu jawaban berjalan baik dan dihitung",
            ),
            "auto_run" => (
                "A run went well and counts",
                "Satu pengiriman berjalan baik dan dihitung",
            ),
            "override" => (
                "You said no to a message, so the count starts again",
                "Anda menolak satu pesan, jadi hitungannya mulai lagi",
            ),
            "complaint" => (
                "A customer objected, so the count starts again",
                "Pelanggan keberatan, jadi hitungannya mulai lagi",
            ),
            "hand_opened" => (
                "You opened WhatsApp for a message to send by hand",
                "Anda membuka WhatsApp untuk satu pesan yang dikirim sendiri",
            ),
            "hand_said_sent" => (
                "You said you sent a message by hand",
                "Anda bilang sudah mengirim satu pesan sendiri",
            ),
            "hand_said_not_sent" => (
                "You said you did not send a message by hand",
                "Anda bilang belum mengirim satu pesan sendiri",
            ),
            "hand_said_later" => (
                "You said you will send a message by hand later",
                "Anda bilang akan mengirim satu pesan sendiri nanti",
            ),
            "hand_closed" => (
                "A message by hand was closed, because it is not right any more",
                "Satu pesan yang dikirim sendiri ditutup, karena isinya sudah tidak tepat",
            ),
            "hand_said_came_in" => (
                "You said the money came in after a message by hand",
                "Anda bilang uangnya masuk setelah satu pesan yang dikirim sendiri",
            ),
            "hand_said_not_yet" => (
                "You said the money has not come in yet",
                "Anda bilang uangnya belum masuk",
            ),
            "undo" => (
                "You took a message back, so the count starts again",
                "Anda membatalkan satu pesan, jadi hitungannya mulai lagi",
            ),
            "ask_again" => (
                "You want to be asked each time again, so the count starts again",
                "Anda mau ditanya setiap kali lagi, jadi hitungannya mulai lagi",
            ),
            "other_answer" => (
                "You gave another answer than the one from before, so the count starts again",
                "Anda memberi jawaban lain dari yang sebelumnya, jadi hitungannya mulai lagi",
            ),
            "contact_stopped" => ("A customer wrote STOP", "Pelanggan menulis STOP"),
            "contact_unsure" => (
                "A customer's words may mean stop, so everything to them is held",
                "Kata pelanggan mungkin berarti berhenti, jadi semua untuk mereka ditahan",
            ),
            "contact_unsure_cleared" => (
                "You said a customer did not ask to stop",
                "Anda menyatakan pelanggan tidak minta berhenti",
            ),
            "contact_reopened" => ("A customer wrote START", "Pelanggan menulis START"),
            "accepted" => ("A customer's message came in", "Pesan pelanggan masuk"),
            "message_asked" => (
                "A message was shown to you first",
                "Satu pesan ditunjukkan dulu ke Anda",
            ),
            "pay_approved" => (
                "You said yes to the pay of a month",
                "Anda menyetujui gaji satu bulan",
            ),
            "pay_paid" => (
                "You wrote down that you paid a person",
                "Anda mencatat bahwa Anda sudah membayar satu orang",
            ),
            "pay_unpaid" => (
                "You took back the mark that a person was paid",
                "Anda membatalkan tanda bahwa satu orang sudah dibayar",
            ),
            "advance_given" => (
                "You wrote down money you gave to a person before their pay",
                "Anda mencatat uang yang diberikan ke seseorang sebelum gajinya",
            ),
            "advance_removed" => (
                "You took an advance off the list",
                "Anda menghapus satu uang muka dari daftar",
            ),
            "paid_asked" => (
                "You were asked who has paid, before a run by itself",
                "Anda ditanya siapa yang sudah bayar, sebelum pengiriman yang jalan sendiri",
            ),
            "paid_answered" => (
                "You said who has paid",
                "Anda menyatakan siapa yang sudah bayar",
            ),
            "bill_paid" => (
                "You marked a supplier bill as paid",
                "Anda menandai satu tagihan pemasok sebagai dibayar",
            ),
            "bill_unpaid" => (
                "You took back the mark on a payment",
                "Anda membatalkan satu tanda pembayaran",
            ),
            "bill_removed" => (
                "You took a supplier bill off the list",
                "Anda menghapus satu tagihan pemasok dari daftar",
            ),
            "week_approved" => (
                "You said yes to the list of bills to pay this week",
                "Anda menyetujui daftar tagihan yang dibayar minggu ini",
            ),
            "bill_added" => (
                "You wrote down a supplier bill",
                "Anda mencatat satu tagihan pemasok",
            ),
            "book_added" => (
                "You read a file into your book",
                "Anda membaca satu file ke buku Anda",
            ),
            "ads_amount" => ("You said what you spent on ads", "Anda mengisi biaya iklan"),
            "ads_none" => (
                "You said that you bought no ads",
                "Anda menyatakan tidak pasang iklan",
            ),
            "ads_unknown" => (
                "You said that you do not know yet what you spent on ads",
                "Anda menyatakan belum tahu biaya iklan",
            ),
            "ads_taken_back" => (
                "You took away what you had said about ads",
                "Anda menghapus isian soal iklan",
            ),
            "same_money_said" => (
                "You answered a question about money in more than one file",
                "Anda menjawab pertanyaan soal uang di lebih dari satu file",
            ),
            "same_money_taken_back" => (
                "You took back an answer about money in more than one file",
                "Anda menghapus jawaban soal uang di lebih dari satu file",
            ),
            "thing_cost" => (
                "You said what a thing costs you",
                "Anda mengisi modal satu barang",
            ),
            "thing_no_cost" => (
                "You said that a thing has no cost of its own",
                "Anda menyatakan satu barang tidak punya modal sendiri",
            ),
            "thing_unknown" => (
                "You said that you do not know yet what a thing costs",
                "Anda menyatakan belum tahu modal satu barang",
            ),
            "thing_cost_taken_back" => (
                "You took away what a thing costs",
                "Anda menghapus modal satu barang",
            ),
            "things_joined" => (
                "You said that two names are one thing",
                "Anda menyatakan dua nama adalah satu barang",
            ),
            "things_apart" => (
                "You said that two names are two things",
                "Anda menyatakan dua nama adalah dua barang",
            ),
            "book_taken_out" => (
                "You took a file out of your book",
                "Anda mengeluarkan satu file dari buku Anda",
            ),
            "promise_added" => (
                "You wrote down that somebody owes you something",
                "Anda mencatat bahwa seseorang belum membayar sesuatu",
            ),
            "promise_changed" => (
                "You corrected something that somebody owes you",
                "Anda memperbaiki catatan uang yang belum masuk",
            ),
            "money_came" => (
                "You wrote down money that came in",
                "Anda mencatat uang yang masuk",
            ),
            "came_in_answered" => (
                "You answered whether money has come in",
                "Anda menjawab apakah ada uang yang sudah masuk",
            ),
            "money_taken_back" => (
                "You took back a note of money that came in",
                "Anda membatalkan catatan uang yang masuk",
            ),
            "day_named" => (
                "You wrote down the day on which somebody pays",
                "Anda mencatat tanggal seseorang janji membayar",
            ),
            "promise_disputed" => (
                "You wrote down that somebody says an amount is wrong",
                "Anda mencatat bahwa seseorang bilang jumlahnya tidak benar",
            ),
            "promise_right" => (
                "You looked at an amount, and it is right",
                "Anda memeriksa satu jumlah, dan memang benar",
            ),
            "promise_given_up" => (
                "You let go of something that somebody owes you",
                "Anda melepas uang yang belum masuk dari seseorang",
            ),
            "promise_opened_again" => (
                "You opened something again that you had let go",
                "Anda membuka lagi uang yang tadinya dilepas",
            ),
            "note_shown" => (
                "Reeve put a note for you in your inbox",
                "Reeve menaruh catatan untuk Anda di kotak masuk",
            ),
            "note_shown_again" => (
                "A note for you was shown again",
                "Catatan untuk Anda ditunjukkan lagi",
            ),
            "note_tomorrow" => (
                "You want to see a note again tomorrow",
                "Anda mau melihat satu catatan lagi besok",
            ),
            "note_done" => (
                "You are done with a note",
                "Anda selesai dengan satu catatan",
            ),
            "note_closed" => ("A note was closed", "Satu catatan ditutup"),
            "message_replaced" => (
                "A message was taken back: a newer version took its place",
                "Satu pesan ditarik kembali: versi yang lebih baru menggantikannya",
            ),
            "answer_saved" => (
                "An answer of yours was kept for the same question",
                "Satu jawaban Anda disimpan untuk pertanyaan yang sama",
            ),
            "answer_changed" => (
                "You changed a kept answer",
                "Anda mengubah jawaban tersimpan",
            ),
            "answer_removed" => (
                "You removed a kept answer",
                "Anda menghapus jawaban tersimpan",
            ),
            "fact_added" => (
                "You wrote down a fact about your business",
                "Anda mencatat satu fakta tentang usaha Anda",
            ),
            "fact_changed" => ("You changed a fact", "Anda mengubah satu fakta"),
            "fact_removed" => ("You removed a fact", "Anda menghapus satu fakta"),
            "permission_written" => (
                "You wrote down that somebody agreed to messages",
                "Anda mencatat bahwa seseorang setuju menerima pesan",
            ),
            "permission_taken_back" => (
                "You took a permission back",
                "Anda mencabut satu persetujuan",
            ),
            "message_declined" => ("You said no to a message", "Anda menolak satu pesan"),
            "message_unanswered" => (
                "A message was not sent: nobody answered for 24 hours",
                "Satu pesan tidak dikirim: tidak ada jawaban selama 24 jam",
            ),
            a if a.starts_with("message_")
                && crate::leaving::in_words(&a["message_".len()..]).is_some() =>
            {
                crate::leaving::in_words(&a["message_".len()..]).unwrap_or_default()
            }
            "question_asked" => ("A question went to you", "Satu pertanyaan dikirim ke Anda"),
            "question_reopened" => (
                "A question is open again: its answer did not leave",
                "Satu pertanyaan terbuka lagi: jawabannya tidak jadi terkirim",
            ),
            "question_declined_24h" => (
                "A question had no answer for 24 hours",
                "Satu pertanyaan tidak dijawab 24 jam",
            ),
            "question_closed_no_answer" => (
                "You closed a question without an answer",
                "Anda menutup satu pertanyaan tanpa jawaban",
            ),
            a if a.starts_with("reply_owner") => (
                "Reeve has no answer of its own, so you decide",
                "Reeve tidak punya jawaban sendiri, jadi Anda yang menentukan",
            ),
            a if a.starts_with("question_answered") => {
                ("You answered a question", "Anda menjawab satu pertanyaan")
            }
            action => (action, action),
        },
        kind => (kind, kind),
    };
    let what = pick(t, what.0, what.1);
    let who = [text("tenant"), text("conversation_id")]
        .into_iter()
        .find(|a| a.starts_with('K') && a.len() <= 6);
    match who {
        Some(alias) => format!("{what} ({alias})"),
        None => what.to_string(),
    }
}
