//! Who has paid? (T-WF-962) "Paid" is only known when the owner marks it. A reminder that goes
//! without a question would reach somebody who paid yesterday, so on the morning of such a run
//! Reeve asks once: "Has one of these paid since yesterday?", with one press for each person.
//!
//! - The question is there from the first look of the day. The run goes at its own time, but never
//!   before 10:00 and never less than an hour after the question. So whoever opens Reeve at 08:00
//!   has two hours, and whoever opens it at noon has one.
//! - Without an answer it goes as approved: that is what the owner said yes to.
//! - Only time in which Reeve ran counts. After it was off, asleep or paused the hour starts again.
//!   When that would end in the night, the run asks on a card instead.
//! - By itself only with the question behind it ([`Core::may_go_unasked`]). Whatever goes wrong with
//!   the question ends in a card, never in a message.
//!
//! A run on a card has the same press beside each person, because it asks anyway.

use crate::api::{Choice, Decide, Decision, DecisionKind, Tongue, Unpaid};
use crate::core::Core;
use crate::leaving::Back;
use crate::parts::When;
use crate::plan::{Both, Item, Plan};
use crate::state::{AskedPaid, Automation, Closed, No};
use crate::trust::earns;
use crate::words::{both, clock, day, lang, moment, pick, start_of};
use reeve_control::cost_card::rupiah;
use reeve_control::limits::Level;
use reeve_control::outbox_gate::PendingApproval;
use reeve_control::schedule::{wib_day, Date};
use reeve_receipts::{sha256_hex, short_id};

/// No reminder about money goes without a question before this minute of the day.
pub(crate) const FIRST: u16 = 10 * 60;
/// How long the question stands at least.
const TIME_TO_ANSWER: u64 = 3_600;
/// Reeve looks once a second. After a longer silence it was off, asleep or paused.
pub(crate) const WAS_AWAY: u64 = 20 * 60;

/// Reminders about what somebody owes, sent to them.
pub(crate) fn about_money(plan: &Plan) -> bool {
    earns(plan) && matches!(plan.parts.when, When::Due { .. })
}

/// The first minute of the day at which it goes, when it goes without a question.
pub(crate) fn minute_alone(plan: &Plan) -> u16 {
    if about_money(plan) {
        plan.parts.minute.max(FIRST)
    } else {
        plan.parts.minute
    }
}

fn card_id(automation: &str, run: u64) -> String {
    let run = format!("paid-{automation}-{run}");
    format!("paid-{}", short_id(&sha256_hex(run.as_bytes()), 16))
}

fn question(name: &Both) -> Both {
    Both {
        en: format!("{}: has one of these paid since yesterday?", name.en),
        id: format!("{}: ada yang sudah bayar sejak kemarin?", name.id),
    }
}

/// The due date a message is about.
fn due_of(about: &str) -> Option<&str> {
    about.strip_prefix("due-")?.get(..10)
}

fn date(text: &str) -> Option<Date> {
    let mut parts = text.splitn(3, '-');
    Some(Date {
        year: parts.next()?.parse().ok()?,
        month: parts.next()?.parse().ok()?,
        day: parts.next()?.parse().ok()?,
    })
}

impl Core {
    /// This automation sends about money without a question.
    fn goes_alone(&self, a: &Automation, plan: &Plan) -> bool {
        about_money(plan) && self.level(a) > Level::Ask
    }

    /// When the run that was planned for `at` goes, if it goes without a question.
    fn goes_at(a: &Automation, plan: &Plan, at: u64) -> u64 {
        let first = start_of(wib_day(at).0) + u64::from(minute_alone(plan)) * 60;
        let open = a.who_paid.as_ref().filter(|q| q.run == at && !q.over);
        open.map_or(first, |q| first.max(q.asked + TIME_TO_ANSWER))
    }

    /// Whether it still fits in the day: later the hours of the business are over.
    fn fits_today(&self, goes: u64, at: u64) -> bool {
        let last = u64::from(self.hours().last_start()) * 60;
        goes <= start_of(wib_day(at).0) + last
    }

    /// Whom the run at `at` would remind, as the lists say it now.
    fn to_remind(&self, plan: &Plan, at: u64, now: u64) -> Vec<Item> {
        let mut items = self.run_of_day(plan, wib_day(at).0);
        items.retain(|i| !self.has_stopped(&i.to, now) && !self.handled(plan, i, now));
        items
    }

    /// The times during which Reeve was away do not count as time to answer.
    pub(crate) fn back_after_a_while(&mut self, now: u64) {
        let real = self.real_now();
        let away = match (self.looked, real) {
            (Some(last), Some(real)) => real.abs_diff(last) > WAS_AWAY,
            _ => true,
        };
        self.looked = real;
        if !away {
            return;
        }
        for a in &mut self.state.automations {
            let looked_until = a.looked_until;
            if let Some(q) = a.who_paid.as_mut() {
                if !q.over && looked_until < q.run {
                    q.asked = now;
                }
            }
        }
    }

    /// Asks, once for each run that would go without a question today.
    pub(crate) fn ask_who_paid(&mut self, now: u64) -> Result<(), No> {
        if !self.hours().open(now) {
            return Ok(());
        }
        for n in 0..self.state.automations.len() {
            let a = &self.state.automations[n];
            let Some(plan) = a.runs().and_then(|v| v.plan()) else {
                continue;
            };
            let at = start_of(wib_day(now).0) + u64::from(plan.parts.minute) * 60;
            let asked = a.who_paid.as_ref().is_some_and(|q| q.run == at);
            if asked || a.looked_until >= at || !self.goes_alone(a, &plan) {
                continue;
            }
            let goes = Core::goes_at(a, &plan, at).max(now + TIME_TO_ANSWER);
            if !self.fits_today(goes, at) || self.to_remind(&plan, at, now).is_empty() {
                continue;
            }
            let id = card_id(&plan.id, at);
            if self.note_trail(&id).is_empty() {
                self.note_receipt(&id, &plan.parts.name.en, "paid_asked", now)?;
            }
            self.state.automations[n].who_paid = Some(AskedPaid {
                run: at,
                asked: now,
                over: false,
            });
        }
        Ok(())
    }

    /// The run waits for the owner's answer, or for its time.
    pub(crate) fn waits_for_who_paid(&self, plan: &Plan, at: u64, now: u64) -> bool {
        let Some(a) = self.automation(&plan.id) else {
            return false;
        };
        let asked = a.who_paid.as_ref().is_some_and(|q| q.run == at);
        let goes = Core::goes_at(a, plan, at);
        asked && self.goes_alone(a, plan) && now < goes && self.fits_today(goes, at)
    }

    /// Nothing about money goes without a question before the owner had the time to say who paid.
    pub(crate) fn may_go_unasked(&self, plan: &Plan, at: u64, now: u64) -> bool {
        if !about_money(plan) {
            return true;
        }
        let a = self.automation(&plan.id);
        a.is_some_and(|a| {
            let asked = a.who_paid.as_ref().is_some_and(|q| q.run == at);
            asked && now >= Core::goes_at(a, plan, at)
        })
    }

    /// For the day: when a run that waits goes.
    pub(crate) fn waiting_run(&self, plan: &Plan, after: u64) -> Option<u64> {
        let a = self.automation(&plan.id)?;
        let q = a.who_paid.as_ref().filter(|q| a.looked_until < q.run)?;
        if self.to_remind(plan, q.run, after).is_empty() || !self.goes_alone(a, plan) {
            return None;
        }
        Some(Core::goes_at(a, plan, q.run)).filter(|at| *at > after)
    }

    /// For the day: a run planned for `at` goes later when nobody is asked about it.
    pub(crate) fn goes_later(&self, plan: &Plan, at: u64) -> u64 {
        match self.automation(&plan.id) {
            Some(a) if self.goes_alone(a, plan) => Core::goes_at(a, plan, at),
            _ => at,
        }
    }

    /// The moments the practice clock stops at: the question, and the run after it.
    pub(crate) fn who_paid_moments(&self, now: u64) -> Vec<u64> {
        let runs = self.state.automations.iter().filter_map(|a| {
            let plan = a.runs()?.plan()?;
            if !self.goes_alone(a, &plan) {
                return None;
            }
            let morning = |at| self.hours().next_open(start_of(wib_day(at).0));
            let next = self.next_run(&plan, now).map(morning);
            Some([next, self.waiting_run(&plan, now)])
        });
        runs.flatten().flatten().collect()
    }

    /// An automation that goes without a question has this person and this due date today: it asked
    /// who has paid, or asks before it goes.
    pub(crate) fn asks_who_paid_today(&self, alias: &str, due: Date, now: u64) -> bool {
        let today = wib_day(now).0;
        self.state.automations.iter().any(|a| {
            let Some(plan) = a.runs().and_then(|v| v.plan()) else {
                return false;
            };
            let about = format!("due-{due}");
            self.goes_alone(a, &plan)
                && plan.people().contains(alias)
                && self
                    .run_of_day(&plan, today)
                    .iter()
                    .any(|i| i.to == alias && i.about.contains(&about))
        })
    }

    fn open_who_paid(&self) -> Vec<(usize, u64)> {
        let now = self.now().unwrap_or_default();
        let all = self.state.automations.iter().enumerate();
        all.filter_map(|(n, a)| {
            let plan = a.runs()?.plan()?;
            let q = a.who_paid.as_ref()?;
            let open = !q.over && a.looked_until < q.run && self.goes_alone(a, &plan);
            (open && !self.to_remind(&plan, q.run, now).is_empty()).then_some((n, q.run))
        })
        .collect()
    }

    pub(crate) fn open_who_paid_cards(&self) -> usize {
        self.open_who_paid().len()
    }

    pub(crate) fn who_paid_cards(&self, t: Tongue) -> Vec<Decision> {
        let all = self.open_who_paid().into_iter();
        all.filter_map(|(n, run)| self.who_paid_card(n, run, t))
            .collect()
    }

    pub(crate) fn who_paid_with(&self, id: &str) -> Option<(usize, u64)> {
        let mut all = self.open_who_paid().into_iter();
        all.find(|(n, run)| card_id(&self.state.automations[*n].id, *run) == id)
    }

    fn who_paid_card(&self, n: usize, run: u64, t: Tongue) -> Option<Decision> {
        let a = &self.state.automations[n];
        let plan = a.runs()?.plan()?;
        let now = self.now()?;
        let goes = Core::goes_at(a, &plan, run);
        let items = self.to_remind(&plan, run, now);
        let unpaid = items
            .iter()
            .filter_map(|i| self.unpaid(&i.to, i.about.first()?, t))
            .collect();
        let say = |en: &str, id: &str| pick(t, en, id).replace("{at}", &clock(goes));
        Some(Decision {
            id: card_id(&a.id, run),
            kind: DecisionKind::WhoPaid,
            question: question(&plan.parts.name).get(lang(t)).into(),
            about: Vec::new(),
            messages: Vec::new(),
            unpaid,
            reach: Vec::new(),
            first_words: None,
            customer: None,
            reason: say(
                "Reeve only knows that somebody paid when you say so.",
                "Reeve hanya tahu seseorang sudah bayar kalau Anda menandainya.",
            ),
            impact: say(
                "Whoever paid gets no reminder. The others get theirs at {at}.",
                "Yang sudah bayar tidak menerima pengingat. Yang lain menerimanya pukul {at}.",
            ),
            risk: say(
                "Somebody who paid and is not marked gets a reminder that is not needed.",
                "Yang sudah bayar tetapi belum ditandai menerima pengingat yang tidak perlu.",
            ),
            cost: "Rp0".into(),
            explain: say(
                "You let Reeve send these without asking. On the morning of such a run it asks only this. After that each message still waits ten minutes on your day.",
                "Anda mengizinkan Reeve mengirim ini tanpa bertanya. Di pagi harinya Reeve hanya menanyakan ini. Setelah itu setiap pesan masih menunggu sepuluh menit di hari Anda.",
            ),
            // A fact, so Reeve cannot recommend it.
            options: vec![Choice {
                answer: "nobody_else".into(),
                label: say("Nobody else has paid", "Tidak ada lagi yang sudah bayar"),
                recommended: false,
            }],
            needs_code: false,
            can_write: false,
            deadline: moment(goes, t),
            if_silent: say(
                "The reminders go at {at}, as you approved.",
                "Pengingat keluar pukul {at}, seperti yang Anda setujui.",
            ),
            undo: say(
                "Under People you can mark somebody as not paid again.",
                "Di bagian Orang Anda bisa menandai seseorang belum bayar lagi.",
            ),
        })
    }

    /// One row with "Already paid".
    fn unpaid(&self, alias: &str, about: &str, t: Tongue) -> Option<Unpaid> {
        let person = self.person(alias)?;
        let due = start_of(date(due_of(about)?)?);
        Some(Unpaid {
            alias: alias.into(),
            name: person.name.clone(),
            text: format!(
                "{}, {} {}",
                rupiah(person.amount, lang(t)),
                pick(t, "due", "jatuh tempo"),
                day(due, t).text
            ),
        })
    }

    /// The same rows for a card that asks to send.
    pub(crate) fn unpaid_on(
        &self,
        run: &str,
        cards: &[&PendingApproval],
        t: Tongue,
    ) -> Vec<Unpaid> {
        let money = self.plan_of_run(run).is_some_and(|(p, _)| about_money(&p));
        let cards = cards.iter().filter(|_| money);
        cards
            .filter_map(|c| self.unpaid(&c.parts.tenant_alias, c.order_ref.as_deref()?, t))
            .collect()
    }

    /// "Already paid" on a card that asks to send. The cards are the ones of its run.
    pub(crate) fn paid_on_run(&mut self, id: &str, said: &Decide, now: u64) -> Result<Both, No> {
        let of_run = |p: &&PendingApproval| crate::decide::run_decision(&p.run_id) == id;
        let cards = self.day.approvals.pending();
        let cards = cards.iter().filter(of_run).filter(|p| {
            let plan = self.plan_of_run(&p.run_id);
            plan.is_some_and(|(plan, _)| about_money(&plan))
        });
        let about = cards.filter_map(|p| {
            let about = p.order_ref.clone()?;
            Some((p.parts.tenant_alias.clone(), about))
        });
        let about = about.collect();
        self.they_paid(about, said, now)
    }

    pub(crate) fn answer_who_paid(
        &mut self,
        (n, run): (usize, u64),
        said: &Decide,
        now: u64,
    ) -> Result<Both, No> {
        let plan = self.state.automations[n].runs().and_then(|v| v.plan());
        let plan = plan.ok_or_else(No::not_here)?;
        match said.answer.as_str() {
            "paid" => {
                let items = self.to_remind(&plan, run, now).into_iter();
                let about = items.filter_map(|i| Some((i.to, i.about.into_iter().next()?)));
                let message = self.they_paid(about.collect(), said, now)?;
                if self.to_remind(&plan, run, now).is_empty() {
                    let all = Both::new("Everybody has paid", "Semua sudah bayar");
                    self.close_who_paid(n, all, now)?;
                }
                Ok(message)
            }
            "nobody_else" => {
                let nobody = Both::new("Nobody else has paid", "Tidak ada lagi yang sudah bayar");
                self.close_who_paid(n, nobody, now)?;
                let goes = Core::goes_at(&self.state.automations[n], &plan, run).max(now);
                Ok(both(|t| {
                    pick(
                        t,
                        "The reminders go at {at}. You can take them back for ten minutes after that.",
                        "Pengingat keluar pukul {at}. Setelah itu Anda masih bisa membatalkannya selama sepuluh menit.",
                    )
                    .replace("{at}", &clock(goes))
                }))
            }
            _ => Err(No::not_accepted([
                "That is not one of the answers.",
                "Itu bukan salah satu jawabannya.",
            ])),
        }
    }

    /// Marks each of them as paid, for the date their message is about.
    fn they_paid(
        &mut self,
        about: Vec<(String, String)>,
        said: &Decide,
        now: u64,
    ) -> Result<Both, No> {
        let mut paid = Vec::new();
        for alias in &said.paid {
            let of = about.iter().find(|(to, _)| to == alias);
            let due = of.and_then(|(_, about)| due_of(about));
            paid.push((
                alias,
                due.ok_or_else(|| {
                    No::changed([
                        "This person is not on this card any more.",
                        "Orang ini sudah tidak ada di kartu ini.",
                    ])
                })?,
            ));
        }
        if paid.is_empty() {
            return Err(No::not_accepted([
                "Say who has paid.",
                "Pilih siapa yang sudah bayar.",
            ]));
        }
        for (alias, due) in paid {
            self.mark_paid(alias, due, now)?;
        }
        Ok(Both::new(
            "Marked as paid. No reminder for this date.",
            "Ditandai lunas. Tidak ada pengingat untuk tanggal ini.",
        ))
    }

    /// Paid for this due date: no reminder about it any more. An answer to them, or a reminder about
    /// another date, still goes.
    pub(crate) fn mark_paid(&mut self, alias: &str, due: &str, now: u64) -> Result<(), No> {
        let about = format!("due-{due}");
        self.take_back(
            now,
            |p, what| {
                let rest = what.strip_prefix(about.as_str());
                p.tenant_alias == alias && rest.is_some_and(|r| r.is_empty() || r.starts_with('-'))
            },
            Both::new("Marked as paid", "Ditandai lunas"),
            Back::Paid,
        )?;
        // A date that is paid already keeps the day, the amount and the name of its first press.
        let first = self.person(alias).filter(|p| !p.paid.contains(due));
        let worth = first.map(|p| self.worth_of(p, due));
        if let (Some(worth), Some(p)) = (
            worth,
            self.state.people.iter_mut().find(|p| p.alias == alias),
        ) {
            p.paid_kept.insert(due.into(), worth);
            p.paid_days.insert(due.into(), wib_day(now).0.to_string());
        }
        if let Some(p) = self.state.people.iter_mut().find(|p| p.alias == alias) {
            p.paid.insert(due.into());
        }
        Ok(())
    }

    /// What a due date of this person is worth at the moment of the press: what was due for it
    /// (the month on the list of what is owed keeps its own amount once its day is over), and the
    /// name now. The month page counts this and never looks at the person's amount again.
    pub(crate) fn worth_of(&self, p: &crate::plan::Person, due: &str) -> crate::plan::PaidKept {
        let own = self
            .state
            .promises
            .promises
            .iter()
            .find(|x| x.month && x.person == p.alias && x.due.to_string() == due);
        crate::plan::PaidKept {
            amount: own.map_or(p.amount, |x| x.amount),
            name: p.name.clone(),
        }
    }

    /// A mark from before the amount was kept takes the amount and the name of the person once,
    /// and keeps them. Called at the start.
    pub(crate) fn keep_paid_marks(&mut self) {
        let todo: Vec<(String, String)> = self
            .state
            .people
            .iter()
            .chain(&self.state.gone)
            .flat_map(|p| {
                let open = p.paid.iter().filter(|d| !p.paid_kept.contains_key(*d));
                open.map(|d| (p.alias.clone(), d.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        for (alias, due) in todo {
            let all = self.state.people.iter().chain(&self.state.gone);
            let Some(p) = all.into_iter().find(|p| p.alias == alias) else {
                continue;
            };
            let worth = self.worth_of(p, &due);
            let all = self.state.people.iter_mut().chain(&mut self.state.gone);
            if let Some(p) = all.into_iter().find(|p| p.alias == alias) {
                p.paid_kept.insert(due, worth);
            }
        }
    }

    fn close_who_paid(&mut self, n: usize, answer: Both, now: u64) -> Result<(), No> {
        let a = &self.state.automations[n];
        let (Some(q), Some(plan)) = (&a.who_paid, a.runs().and_then(|v| v.plan())) else {
            return Ok(());
        };
        let id = card_id(&a.id, q.run);
        if !self.note_trail(&id).iter().any(|a| a == "paid_answered") {
            self.note_receipt(&id, &answer.en, "paid_answered", now)?;
        }
        self.end_who_paid(n, &plan, answer, now);
        Ok(())
    }

    fn end_who_paid(&mut self, n: usize, plan: &Plan, answer: Both, now: u64) {
        let Some(q) = self.state.automations[n].who_paid.as_mut() else {
            return;
        };
        q.over = true;
        let id = card_id(&plan.id, q.run);
        self.close(Closed {
            id,
            kind: DecisionKind::WhoPaid,
            question: question(&plan.parts.name),
            answer,
            at: now,
            receipt: self.last_receipt(),
        });
    }

    /// The run starts now, answered or not.
    pub(crate) fn who_paid_is_over(&mut self, n: usize, plan: &Plan, at: u64, now: u64) {
        let q = self.state.automations[n].who_paid.as_ref();
        if q.is_some_and(|q| q.run == at && !q.over) {
            let none = Both::new("No answer", "Tidak dijawab");
            self.end_who_paid(n, plan, none, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::Channel;
    use crate::core::Options;

    /// A mark from before the amount was kept takes the amount of the person once, at the start,
    /// and keeps it: a later change of the amount does not reach it.
    #[test]
    fn an_old_mark_takes_the_amount_once_and_keeps_it() {
        let folder = std::env::temp_dir().join(format!("reeve-oldmark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut core = Core::open(
            &folder,
            Options {
                practice: false,
                clock: Box::new(|| Some(1_800_842_400)),
                proposer: Box::new(crate::tell::Rules),
                rounds: 2,
                channel: Channel::practice(),
            },
        )
        .unwrap();
        let setup = crate::api::Setup {
            business_name: "Kost Contoh".into(),
            language: Tongue::En,
            owner_code: "482915".into(),
        };
        core.change(|c, _| c.set_up(&setup)).unwrap();
        let new = crate::api::AddPerson {
            phone: None,
            email: None,
            agreed: None,
            name: "Dewi Contoh".into(),
            due_day: 1,
            amount: 1_500_000,
        };
        core.change(|c, now| c.add_person(&new, now)).unwrap();
        // A mark as the old program wrote it: a day, and nothing else.
        let p = &mut core.state.people[0];
        p.paid.insert("2027-03-01".into());
        p.paid_days.insert("2027-03-01".into(), "2027-03-02".into());
        p.paid_kept.clear();
        core.keep_paid_marks();
        let kept = &core.state.people[0].paid_kept["2027-03-01"];
        assert_eq!(
            (kept.amount, kept.name.as_str()),
            (1_500_000, "Dewi Contoh")
        );
        // Later changes and a second look at the start do not change it.
        core.state.people[0].amount = 1_800_000;
        core.state.people[0].name = "Dewi Baru".into();
        core.keep_paid_marks();
        let kept = &core.state.people[0].paid_kept["2027-03-01"];
        assert_eq!(
            (kept.amount, kept.name.as_str()),
            (1_500_000, "Dewi Contoh")
        );
        drop(core);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
