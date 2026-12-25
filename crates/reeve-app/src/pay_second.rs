//! T-DP-972: the draft of a month is computed a second time, from what the owner typed, by
//! `reeve_control::pay_check`. Nothing here uses the figures or the inputs of the first
//! computation. A person whose figures differ makes the draft not ready, so it cannot be approved.

use crate::api::Tongue;
use crate::core::Core;
use crate::pay::{PayConfig, PayMonth, SavedMode};
use crate::words::{lang, pick};
use reeve_control::cost_card::rupiah;
use reeve_control::pay_check::{compute, Fault, Figures, Kind, Person, Typed, Wage};
use reeve_control::pay_sheet::PersonPay;
use reeve_control::schedule::{days_in_month, Date};

fn kind(word: &str) -> Option<Kind> {
    Some(match word {
        "bonus" => Kind::Bonus,
        "cut" => Kind::Cut,
        "advance" => Kind::Advance,
        "correction_adds" => Kind::CorrectionAdds,
        "correction_takes_off" => Kind::CorrectionTakes,
        _ => return None,
    })
}

/// The last day of a month written `YYYY-MM`.
fn end_of(month: &str) -> Option<Date> {
    let (y, m) = month.split_once('-')?;
    let (year, month) = (y.parse().ok()?, m.parse().ok()?);
    (1..=12).contains(&month).then(|| Date {
        year,
        month,
        day: days_in_month(year, month),
    })
}

impl Core {
    /// What is open of a person's advances for one month. At the end of this month, and of every
    /// later month that took some off, no more may have been taken off than was given by then.
    fn second_open(&self, id: &str, month: &str) -> i64 {
        let given = |until: Date| -> i64 {
            let all = self.state.pay.advances.iter();
            all.filter(|a| a.person == id && a.day <= until)
                .map(|a| a.amount)
                .sum()
        };
        let took = |m: &PayMonth| -> i64 {
            let all = m.advance_taken.iter();
            all.filter(|(who, _)| who == id).map(|(_, n)| *n).sum()
        };
        let others = || self.state.pay.months.iter().filter(|m| m.month != month);
        let later = others().filter(|m| m.month.as_str() > month && took(m) > 0);
        let ends = later.map(|m| m.month.as_str()).chain([month]);
        ends.filter_map(|end| {
            let before = others().filter(|m| m.month.as_str() <= end);
            Some(given(end_of(end)?) - before.map(took).sum::<i64>())
        })
        .min()
        .unwrap_or(0)
        .max(0)
    }

    /// One person's figures again.
    pub(crate) fn second_pay(
        &self,
        id: &str,
        list_amount: u64,
        config: Option<&PayConfig>,
        month: &str,
    ) -> Result<Figures, Fault> {
        let end = end_of(month).ok_or(Fault::Month)?;
        let wage = match config.and_then(|c| c.mode) {
            Some(SavedMode::Fixed { amount }) => Wage::Fixed(amount),
            Some(SavedMode::Daily { rate, halves }) => Wage::Daily { rate, halves },
            None => Wage::Fixed(i64::try_from(list_amount).map_err(|_| Fault::Amount)?),
        };
        let typed = config.map(|c| c.lines.as_slice()).unwrap_or_default();
        let lines = typed
            .iter()
            .map(|l| {
                Some(Typed {
                    kind: kind(&l.kind)?,
                    amount: l.amount,
                    reason: l.reason.clone(),
                })
            })
            .collect::<Option<Vec<_>>>()
            // A line of a kind nobody knows is never left out without a word.
            .ok_or(Fault::Amount)?;
        let person = Person {
            code: id.into(),
            wage,
            lines,
            advance_open: self.second_open(id, month),
        };
        let year = i32::try_from(end.year).map_err(|_| Fault::Month)?;
        let mut month = compute(year, end.month, &[person])?;
        month.people.pop().ok_or(Fault::Amount)
    }
}

/// What the owner reads when the two do not agree, with both pays. `None`: every figure agrees.
pub(crate) fn differ(
    first: &PersonPay,
    again: &Result<Figures, Fault>,
    t: Tongue,
) -> Option<String> {
    let money = |n: i64| rupiah(n.max(0) as u64, lang(t));
    let second = match again {
        Ok(b) => {
            let one = [
                first.base,
                first.extra,
                first.taken_off,
                first.advance_taken,
                first.advance_open_after,
                first.pay,
            ];
            let two = [
                b.base,
                b.extra,
                b.taken_off,
                b.advance_taken,
                b.advance_left,
                b.pay,
            ];
            if one == two {
                return None;
            }
            money(b.pay)
        }
        Err(_) => pick(t, "no figure", "tidak ada angka").into(),
    };
    Some(
        pick(
            t,
            "Reeve cannot make these figures agree: {first} and {second}. Nothing was changed.",
            "Reeve tidak bisa membuat angka-angka ini cocok: {first} dan {second}. Tidak ada yang diubah.",
        )
        .replace("{first}", &money(first.pay))
        .replace("{second}", &second),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_figure_that_differs_is_said_with_both_pays() {
        let first = PersonPay {
            alias: "pay-1".into(),
            base: 100,
            extra: 20,
            taken_off: 30,
            advance_taken: 10,
            pay: 90,
            advance_open_after: 5,
            advance_clipped: false,
        };
        let same = Figures {
            code: "pay-1".into(),
            base: 100,
            extra: 20,
            taken_off: 30,
            advance_taken: 10,
            advance_left: 5,
            pay: 90,
        };
        assert_eq!(differ(&first, &Ok(same.clone()), Tongue::En), None);
        let changes: [fn(&mut Figures); 6] = [
            |f| f.base += 1,
            |f| f.extra += 1,
            |f| f.taken_off += 1,
            |f| f.advance_taken += 1,
            |f| f.advance_left += 1,
            |f| f.pay += 1,
        ];
        for change in changes {
            let mut other = same.clone();
            change(&mut other);
            assert!(differ(&first, &Ok(other), Tongue::En).is_some());
        }
        let said = differ(&first, &Err(Fault::Reason), Tongue::En).unwrap();
        assert_eq!(
            said,
            "Reeve cannot make these figures agree: Rp90 and no figure. Nothing was changed."
        );
        let mut other = same;
        other.pay = 91;
        let said = differ(&first, &Ok(other), Tongue::Id).unwrap();
        assert!(said.contains("Rp90 dan Rp91"), "{said}");
    }
}
