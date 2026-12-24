//! Trust counts for one way to the customers (T-WF-961, KEP-30). The owner approved an automation, and
//! let some of it go by itself, for messages that travel by one channel. By another one a mistake
//! looks different and reaches people differently, so nothing of that counts there.
//!
//! The channel is part of the version of an automation ([`Plan::sent_by`]) and of the version of a
//! kind of question, and the approved scope names it, so the sending gate refuses a message by any
//! other one. When the program starts with another channel than the last time:
//!
//! 1. Everything starts at zero and asks ([`Core::everything_asks_again`]). It is in the receipts, so
//!    it still holds when the business goes back to the channel before.
//! 2. What waits for customers is taken back: it was approved for the channel before. The question of
//!    a customer opens again, and a reminder is owed by the next version.
//! 3. Each automation that writes to customers stops, and the same one by the new channel waits for a
//!    yes.
//!
//! This happens before anything else, also in a pause. A program that ends in between does it again.

use crate::api::{ErrorCode, Fact, Tongue};
use crate::core::Core;
use crate::leaving::Back;
use crate::parts::{Place, OWNER, PAGE};
use crate::plan::{Both, Plan};
use crate::state::{No, Trusted, Waiting};
use crate::trust::earns;
use crate::words::{lang, pick};
use reeve_control::dispatch::MOCK_CHANNEL;

/// As the state has it.
pub(crate) fn kept(channel: &str) -> Option<String> {
    (channel != MOCK_CHANNEL).then(|| channel.to_string())
}

impl Core {
    /// The channel that what is approved and counted now is for.
    pub(crate) fn channel_now(&self) -> &str {
        self.state.channel.as_deref().unwrap_or(MOCK_CHANNEL)
    }

    /// Does what is needed when messages travel by another way than before.
    pub(crate) fn follow_the_channel(&mut self, now: u64) -> Result<(), No> {
        if self.channel_now() == self.channel.id {
            return Ok(());
        }
        self.everything_asks_again(now)?;
        // The newest wish for each automation that is on, or waits for its first yes.
        let wishes: Vec<(String, Plan, Option<Waiting>)> = self
            .state
            .automations
            .iter()
            .filter_map(|a| {
                let version = a.waiting.as_ref().map(|w| &w.version).or(a.runs())?;
                Some((a.id.clone(), version.plan()?, a.waiting.clone()))
            })
            .filter(|(_, plan, _)| earns(plan))
            .collect();
        for (id, ..) in &wishes {
            self.owe(id, std::slice::from_ref(id), "");
            if let Some(a) = self.state.automations.iter_mut().find(|a| a.id == *id) {
                // Going back to a channel gives the same version, and the keys of its cards are spent.
                a.fresh = a.owed.clone();
            }
        }
        // Kept before the cards are gone.
        self.save()?;
        self.take_back(
            now,
            |p, _| ![PAGE, OWNER].contains(&p.tenant_alias.as_str()),
            Both::new(
                "Messages travel by another way now",
                "Pesan sekarang lewat jalur lain",
            ),
            Back::Off,
        )?;
        for a in &mut self.state.automations {
            if a.runs().and_then(|v| v.plan()).is_some_and(|p| earns(&p)) {
                a.stopped = true;
                a.owes_decline = true;
                a.trust = Trusted::default();
            }
        }
        self.state.answers.trust.clear();
        self.state.channel = kept(self.channel.id);
        let mut asked = 0;
        for (id, plan, before) in wishes {
            let (telling, mut replaces, beside) = before
                .map(|w| (w.telling, w.replaces, w.beside))
                .unwrap_or_default();
            // The one before it is off already.
            replaces.retain(|r| *r != id);
            match self.ask_for_approval(&plan, telling, now) {
                Err(no) if no.code == ErrorCode::Stopped => return Err(no),
                Err(_) => continue,
                Ok(()) => asked += 1,
            }
            let mut all = self.state.automations.iter_mut();
            if let Some(w) = all.find(|a| a.id == id).and_then(|a| a.waiting.as_mut()) {
                (w.replaces, w.beside) = (replaces, beside);
            }
        }
        let name = self.channel.name.clone();
        self.tell(
            now,
            Both {
                en: format!("Messages to your customers now go through {}. Reeve asks you each time again, and {asked} of your automations wait for a new yes.", name.en),
                id: format!("Pesan ke pelanggan Anda sekarang lewat {}. Reeve kembali bertanya setiap kali, dan {asked} otomatisasi menunggu persetujuan baru Anda.", name.id),
            },
        );
        // On the disk before the "no" for the versions by the channel before.
        self.save()?;
        self.settle_replaced(now)
    }

    /// On the approval card: by which way it reaches customers.
    pub(crate) fn channel_line(&self, plan: &Plan, t: Tongue) -> Option<Fact> {
        (plan.parts.place == Place::Chat).then(|| Fact {
            label: pick(t, "Goes through", "Lewat").into(),
            text: self.channel.name.get(lang(t)).into(),
        })
    }
}
