//! T-CN-980: the channel by hand (KEP-39). Reeve prepares the message; the owner presses one button,
//! WhatsApp opens with the approved text, and she sends it herself and tells Reeve what happened.
//! Reeve never says it sent a message, and never that one arrived.
//!
//! Plan: `docs/06-design/delivery/INC-4R-plan.md`, section "The channel by hand". The shapes are in
//! `api/hand*.json`. A name or a number is in the state and in the answer to a press, and nowhere
//! else: no receipt, log, error or file name.

use crate::api::{
    Hand, HandAnswerIn, HandCameIn, HandFollow, HandOpenIn, HandOpened, HandState, Tongue,
};
use crate::core::Core;
use crate::plan::Both;
use crate::state::No;
use crate::words::pick;
use serde::{Deserialize, Serialize};

/// The days after a message in which what comes in is counted.
pub const FOLLOW_DAYS: u32 = 14;

/// One message that waits for the owner's hands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandKept {
    /// `hand-1`.
    pub id: String,
    /// The code of the person.
    pub person: String,
    /// Exactly the approved text. In the state only.
    pub text: String,
    /// The due date it is about, `YYYY-MM-DD`, and the amount in whole rupiah.
    pub due: String,
    pub amount: u64,
    /// The key of the message in the outbox it left, for the receipts.
    pub key: String,
    pub state: HandState,
    /// Unix seconds.
    pub opened_at: Option<u64>,
    pub answered_at: Option<u64>,
    pub came_in_at: Option<u64>,
    /// How many times the button was pressed.
    pub presses: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HandBook {
    pub messages: Vec<HandKept>,
    /// How many were made, so that no id is given twice.
    pub given: u32,
}

impl Core {
    /// The messages that wait for the owner's hands, and what follows them.
    pub fn hand_view(&self, t: Tongue) -> Hand {
        Hand {
            revision: self.state.revision,
            open: 0,
            messages: Vec::new(),
            follow: HandFollow {
                window_days: FOLLOW_DAYS,
                still_open: Vec::new(),
                still_open_text: String::new(),
                came_in: Vec::new(),
                came_in_text: String::new(),
            },
            says: pick(
                t,
                "Reeve prepares the message. You send it yourself in WhatsApp and tell Reeve. Reeve cannot see whether it was sent or whether it arrived.",
                "Reeve menyiapkan pesannya. Anda mengirimnya sendiri lewat WhatsApp lalu memberi tahu Reeve. Reeve tidak bisa melihat apakah pesan terkirim atau sampai.",
            )
            .into(),
        }
    }

    /// The press of the button. Nothing makes a hand message yet, so there is none to open.
    pub fn hand_open(
        &mut self,
        id: &str,
        _said: &HandOpenIn,
        _t: Tongue,
        _now: u64,
    ) -> Result<HandOpened, No> {
        self.hand_find(id)?;
        Err(No::not_here())
    }

    /// The owner says what happened to it.
    pub fn hand_answer(&mut self, id: &str, _said: &HandAnswerIn, _now: u64) -> Result<Both, No> {
        self.hand_find(id)?;
        Err(No::not_here())
    }

    /// Some days after "sent": did the money come in?
    pub fn hand_came_in(&mut self, id: &str, _said: &HandCameIn, _now: u64) -> Result<Both, No> {
        self.hand_find(id)?;
        Err(No::not_here())
    }

    fn hand_find(&self, id: &str) -> Result<usize, No> {
        self.state
            .hand
            .messages
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(No::not_here)
    }
}
