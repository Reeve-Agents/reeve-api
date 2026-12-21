//! Who may answer an owner decision card (T-WF-855, T-WF-856).
//!
//! Only the owner or a manager may decide on a card that can send a message again or release a
//! blocked draft. The caller (the channel or the sign-in layer) proves who is asking; this
//! library only checks the role it is told, and never reads the person's name or contact.
//! Library only: no network, no clock, no model calls.

use reeve_verify::Lang;
use serde::{Deserialize, Serialize};

/// The part a person plays in one business.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Manager,
    Staff,
    Viewer,
}

impl Role {
    /// True for the owner and a manager. Staff and viewers may look, not decide.
    pub fn may_decide(self) -> bool {
        matches!(self, Role::Owner | Role::Manager)
    }

    /// The plain reason shown when this role is not allowed to answer.
    pub fn refusal(self, lang: Lang) -> &'static str {
        match lang {
            Lang::English => "Only the owner or a manager can answer this. Nothing was changed.",
            Lang::Indonesian => {
                "Hanya pemilik atau manajer yang bisa menjawab ini. Tidak ada yang diubah."
            }
        }
    }
}
