//! Reeve without its window (T-PL-968, KEP-36). Closing the window leaves the program at work, with
//! an icon in the menu bar. This is what that icon may say, and what stops when Reeve ends.
//!
//! Anybody at the computer can read it, also while Reeve is locked: a number and a day, never a name
//! and never an amount. Pausing is possible here too, because it only makes things safer.

use crate::api::{Mode, Tongue};
use crate::core::Core;
use crate::plan::Both;
use crate::rooms::House;
use crate::words::{both, moment, pick};
use reeve_control::outbox::ItemStatus;

/// What the icon knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outside {
    /// How many things wait for the owner.
    pub count: usize,
    /// "2 things wait for you.", or that Reeve is paused or has stopped.
    pub words: Both,
    /// "Setup": there is nothing to keep at work yet.
    pub mode: Mode,
    /// Pressed on a screen, else the one of the business. `None` before the first start.
    pub language: Option<Tongue>,
}

impl Core {
    fn outside(&self) -> Outside {
        let mode = self.mode();
        let count = self.open_decisions();
        let words = both(|t| {
            let state = match mode {
                Mode::Setup => return "Reeve".into(),
                Mode::Running => return crate::decide::waiting_words(count, t),
                Mode::Paused => pick(t, "Everything is paused.", "Semua dijeda."),
                Mode::Stopped => pick(
                    t,
                    "Reeve has stopped. Open it to see why.",
                    "Reeve berhenti. Buka untuk melihat sebabnya.",
                ),
            };
            match count {
                0 => state.into(),
                n => format!("{state} {}", crate::decide::waiting_words(n, t)),
            }
        });
        let of_business = self.state.setup.as_ref().map(|s| s.language);
        Outside {
            count,
            words,
            mode,
            language: self.state.screen_language.or(of_business),
        }
    }

    /// What does not happen while Reeve is off. `None`: nothing would have happened anyway.
    fn stands_still(&self) -> Option<Both> {
        if self.mode() != Mode::Running {
            return None;
        }
        let now = self.now()?;
        let on = self.state.automations.iter().filter_map(|a| a.runs());
        let plans: Vec<_> = on.map(|version| version.plan()).collect();
        let next = plans.iter().flatten();
        let next = next.filter_map(|plan| self.next_shown(plan, now)).min();
        let items = self.day.outbox.items().iter();
        let leaving = items.filter(|i| i.status == ItemStatus::Staged).count();
        if plans.is_empty() && leaving == 0 {
            return None;
        }
        Some(both(|t| {
            let mut says: Vec<String> = Vec::new();
            match (plans.len(), t) {
                (0, _) => {}
                (1, Tongue::En) => {
                    says.push("1 automation stands still until you open Reeve again.".into())
                }
                (n, Tongue::En) => says.push(format!(
                    "{n} automations stand still until you open Reeve again."
                )),
                (n, Tongue::Id) => says.push(format!(
                    "{n} otomatisasi berhenti sampai Anda membuka Reeve lagi."
                )),
            }
            if let Some(at) = next {
                let words = pick(t, "The next one is on {at}.", "Jadwal berikutnya {at}.");
                says.push(words.replace("{at}", &moment(at, t).text));
            }
            match (leaving, t) {
                (0, _) => {}
                (1, Tongue::En) => {
                    says.push("1 message that is on its way waits until then.".into())
                }
                (n, Tongue::En) => says.push(format!(
                    "{n} messages that are on their way wait until then."
                )),
                (n, Tongue::Id) => says.push(format!(
                    "{n} pesan yang akan terkirim menunggu sampai saat itu."
                )),
            }
            says.join(" ")
        }))
    }
}

impl House {
    pub fn outside(&self) -> Outside {
        self.look(|core| core.outside())
    }

    /// For the question before Reeve ends. `None`: it ends without one.
    pub fn stands_still(&self) -> Option<Both> {
        self.look(|core| core.stands_still())
    }

    /// "Pause everything", from the icon. Going on needs the window and the owner code.
    pub fn pause_all(&self) -> Result<(), Both> {
        self.look(|core| {
            core.change(|c, now| c.set_pause(true, None, now))
                .map(drop)
                .map_err(|no| no.message)
        })
    }

    /// The window was closed, so the next one meets the lock.
    pub fn lock_now(&self) {
        self.look(Core::lock_now);
    }
}
