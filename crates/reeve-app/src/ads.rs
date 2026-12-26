//! T-DP-757 (BP-5.8.3): the owner says what was spent on ads. The rule is in
//! [`reeve_control::book::ads`]; here are the questions, the answers and what is kept of them.
//!
//! Until every day of a month is told, its figures are "before ads". What the place took from the
//! payout for ads is shown, and is never taken for all of it.

use crate::api::{AdPeriod, AdQuestion, AdState, AdTold, Ads as View, SayAds, Tongue};
use crate::core::Core;
use crate::plan::{day_words, month_word, Both};
use crate::state::No;
use crate::words::{both, lang, pick};
use reeve_api::requests::wib_timestamp;
use reeve_control::book::ads::{periods, Ads, Before, Month, No as Refused, Period, Says, Told};
use reeve_control::book::costs::QUESTIONS;
use reeve_control::book::line::Day;
use reeve_control::cost_card::rupiah;
use reeve_control::schedule::wib_day;
use reeve_receipts::{append_checked, sha256_hex, Body, DecisionBody};

/// The workspace of the receipts.
const RECEIPTS: &str = "owner-ads";

/// "1 to 30 November 2026", "20 October 2026 to 10 December 2026", "8 November 2026".
fn days(from: Day, to: Day, t: Tongue) -> String {
    let (a, b) = (from.date(), to.date());
    let end = day_words(b, lang(t));
    let until = pick(t, "to", "sampai");
    match (a == b, (a.year, a.month) == (b.year, b.month)) {
        (true, _) => end,
        (_, true) => format!("{} {until} {end}", a.day),
        _ => format!("{} {until} {end}", day_words(a, lang(t))),
    }
}

fn month_key(m: Month) -> String {
    format!("{:04}-{:02}", m.year, m.month)
}

fn text_of(says: Says, t: Tongue) -> String {
    match says {
        Says::Rupiah(n) => rupiah(n, lang(t)),
        Says::NoAds => pick(t, "no ads", "tidak pasang iklan").into(),
        Says::Unknown => pick(t, "you do not know yet", "belum Anda tahu").into(),
    }
}

fn refused(no: &Refused) -> No {
    let words = both(|t| {
        let money = |n: u64| rupiah(n, lang(t));
        match no {
            Refused::NotHere => String::new(),
            Refused::TooLarge => pick(t, "That is more than Reeve can count. Look at the zeros.", "Itu lebih besar dari yang bisa dihitung Reeve. Periksa jumlah nolnya.").into(),
            Refused::Zero => pick(t, "When there were none, choose \"No ads\".", "Kalau memang tidak ada, pilih \"Tidak pasang\".").into(),
            Refused::Days => pick(t, "The last day comes before the first one.", "Hari terakhirnya lebih dulu dari hari pertama.").into(),
            Refused::Months => pick(t, "Write the amount for each month by itself. Of one amount for two months nobody can say what is for which.", "Isi jumlahnya untuk tiap bulan sendiri-sendiri. Kalau satu jumlah untuk dua bulan, tidak ada yang tahu berapa untuk bulan yang mana.").into(),
            Refused::TookMore(n) => match t {
                Tongue::En => format!("Your payouts of that month already took {} for ads. Write everything you spent together, that included.", money(*n)),
                Tongue::Id => format!("Uang cair bulan itu sudah dipotong {} untuk iklan. Isi semua biaya iklan jadi satu, termasuk potongan itu.", money(*n)),
            },
            Refused::Overlaps(old) => {
                let (said, when) = (text_of(old.says, t), days(old.from, old.to, t));
                match t {
                    Tongue::En => format!("You already wrote {said} for {when}. Take that away first, or write one amount for all of these days."),
                    Tongue::Id => format!("Anda sudah mengisi {said} untuk {when}. Hapus itu dulu, atau isi satu jumlah untuk semua hari itu."),
                }
            }
        }
    });
    match no {
        Refused::NotHere => No::not_here(),
        _ => No::not_accepted([&words.en, &words.id]),
    }
}

impl Core {
    /// `GET /ads`. It changes nothing.
    pub fn ads_view(&self, t: Tongue) -> Result<View, No> {
        let files = self.money_book()?;
        let all = periods(&files.book(&self.state.same_money.answers));
        let since = |place: &str| {
            let mine = all.iter().filter(|p| p.place == place);
            mine.map(|p| p.from).min()
        };
        let ask = self.state.ads.to_ask(&all, self.now().unwrap_or(0));
        let ask = ask.into_iter().take(QUESTIONS);
        Ok(View {
            revision: self.state.revision,
            questions: ask
                .map(|(p, from, to)| question(p, from, to, since(p.place).unwrap_or(from), t))
                .collect(),
            periods: all.iter().map(|p| self.ad_period(p, t)).collect(),
            says: pick(
                t,
                "What you pay for ads yourself is in no file of a shop. Until you say it, a figure is \"before ads\".",
                "Iklan yang Anda bayar sendiri tidak ada di file toko mana pun. Sampai Anda mengisinya, angkanya \"sebelum iklan\".",
            )
            .into(),
        })
    }

    fn ad_period(&self, p: &Period, t: Tongue) -> AdPeriod {
        let (state, amount) = match self.state.ads.ads(p) {
            Ads::Known(s) if s.by_owner() => (AdState::Known, Some(s.amount())),
            Ads::Known(_) => (AdState::NoAds, Some(0)),
            Ads::Before { why, .. } => {
                let state = match why {
                    Before::NotSaid => AdState::NotSaid,
                    Before::Part => AdState::Part,
                    Before::Unknown => AdState::Unknown,
                    Before::TookMore => AdState::TookMore,
                };
                (state, None)
            }
        };
        let text = match (state, amount) {
            (AdState::NoAds, _) => text_of(Says::NoAds, t),
            (_, Some(n)) => rupiah(n, lang(t)),
            _ => pick(t, "before ads", "sebelum iklan").into(),
        };
        let told = self.state.ads.of(p.place, p.month).map(|x| AdTold {
            from: x.from.to_string(),
            to: x.to.to_string(),
            days_text: days(x.from, x.to, t),
            amount: match x.says {
                Says::Rupiah(n) => Some(n),
                Says::NoAds | Says::Unknown => None,
            },
            text: text_of(x.says, t),
        });
        AdPeriod {
            place: p.place.into(),
            month: month_key(p.month),
            month_text: format!("{} {}", month_word(p.month.month, lang(t)), p.month.year),
            from: p.from.to_string(),
            to: p.to.to_string(),
            before_ads: amount.is_none(),
            state,
            amount,
            text,
            taken: p.taken,
            taken_text: rupiah(p.taken, lang(t)),
            told: told.collect(),
        }
    }

    /// `POST /ads/{place}`: one answer about some days.
    pub fn say_ads(&mut self, place: &str, new: &SayAds, now: u64) -> Result<Both, No> {
        self.must_be_set_up()?;
        let read = |d: &String| Day::try_from(d.clone()).ok();
        let today = Day::new(wib_day(now).0).ok_or_else(No::stopped)?;
        let days_said = read(&new.from).zip(read(&new.to));
        let Some((from, to)) = days_said.filter(|(_, to)| *to <= today) else {
            return Err(No::not_accepted([
                "Say for which days: until today at the latest, written like 2027-03-17.",
                "Katakan untuk hari apa saja: paling akhir hari ini, ditulis seperti 2027-03-17.",
            ]));
        };
        let says = match (new.amount, new.no_ads, new.unknown, new.take_back) {
            (Some(n), false, false, false) => Some(Says::Rupiah(n)),
            (None, true, false, false) => Some(Says::NoAds),
            (None, false, true, false) => Some(Says::Unknown),
            (None, false, false, true) => None,
            _ => {
                return Err(No::not_accepted([
                    "Say one thing: an amount, no ads, or that you do not know.",
                    "Katakan satu hal: jumlahnya, tidak pasang iklan, atau belum tahu.",
                ]))
            }
        };
        let mut ads = self.state.ads.clone();
        if let Some(says) = says {
            let files = self.money_book()?;
            let all = periods(&files.book(&self.state.same_money.answers));
            if all.iter().all(|p| p.place != place) {
                return Err(No::not_here());
            }
            let told = Told {
                place: place.into(),
                from,
                to,
                says,
                said_at: now,
            };
            ads.say(&all, told).map_err(|no| refused(&no))?;
        } else {
            ads.take_back(place, from, to).map_err(|no| refused(&no))?;
        }
        let (action, amount) = match says {
            Some(Says::Rupiah(n)) => ("ads_amount", n),
            Some(Says::NoAds) => ("ads_none", 0),
            Some(Says::Unknown) => ("ads_unknown", 0),
            None => ("ads_taken_back", 0),
        };
        self.ads_receipt(
            &format!("{place}|{from}|{to}|{action}|{amount}"),
            action,
            now,
        )?;
        self.state.ads = ads;
        Ok(both(|t| {
            let when = days(from, to, t);
            match (says, t) {
                (Some(Says::Rupiah(n)), Tongue::En) => format!("Written down: {} for ads, {when}. It is divided over what was sold in that month, by sales.", rupiah(n, lang(t))),
                (Some(Says::Rupiah(n)), Tongue::Id) => format!("Dicatat: iklan {}, {when}. Dibagi ke barang yang terjual bulan itu, menurut penjualannya.", rupiah(n, lang(t))),
                (Some(Says::NoAds), Tongue::En) => format!("Written down: no ads, {when}."),
                (Some(Says::NoAds), Tongue::Id) => format!("Dicatat: tidak pasang iklan, {when}."),
                (Some(Says::Unknown), Tongue::En) => "Written down as not known. The figure stays \"before ads\", and Reeve asks again in 30 days.".into(),
                (Some(Says::Unknown), Tongue::Id) => "Dicatat sebagai belum tahu. Angkanya tetap \"sebelum iklan\", dan Reeve bertanya lagi 30 hari lagi.".into(),
                (None, Tongue::En) => format!("Taken away. The figure for {when} is \"before ads\" again."),
                (None, Tongue::Id) => format!("Dihapus. Angka untuk {when} kembali \"sebelum iklan\"."),
            }
        }))
    }

    fn ads_receipt(&mut self, figures: &str, action: &str, now: u64) -> Result<(), No> {
        let hash = sha256_hex(figures.as_bytes());
        let run = format!("ads-{}", reeve_receipts::short_id(&hash, 16));
        let ledger = self.ledger.as_mut().ok_or_else(No::stopped)?;
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(now as i64),
            workspace: RECEIPTS.into(),
            run_id: run.clone(),
            agent: RECEIPTS.into(),
            conversation_id: run,
            trace_hash: hash,
            action: Some(action.into()),
            action_class: Some("money_change".into()),
            subject: None,
        });
        append_checked(ledger, &self.scanner, &body)
            .map(|_| ())
            .map_err(|e| No::stopped_by(&e))
    }
}

fn question(p: &Period, from: Day, to: Day, since: Day, t: Tongue) -> AdQuestion {
    let (place, when) = (p.place, days(from, to, t));
    let taken = rupiah(p.taken, lang(t));
    let words = match (p.taken > 0, t) {
        (false, Tongue::En) => format!("Did you buy ads for {place}, {when}? How much, all together?"),
        (false, Tongue::Id) => format!("Anda pasang iklan untuk {place}, {when}? Berapa semuanya?"),
        (true, Tongue::En) => format!("Your payouts of that month took {taken} for ads of {place}. How much did you spend on ads, {when}, all together, that included?"),
        (true, Tongue::Id) => format!("Uang cair bulan itu dipotong {taken} untuk iklan {place}. Berapa semua biaya iklan, {when}, termasuk potongan itu?"),
    };
    AdQuestion {
        place: place.into(),
        month: month_key(p.month),
        from: from.to_string(),
        to: to.to_string(),
        words,
        can_be_none: p.taken == 0,
        no_ads_since: since.to_string(),
        no_ads_since_text: day_words(since.date(), lang(t)),
    }
}
