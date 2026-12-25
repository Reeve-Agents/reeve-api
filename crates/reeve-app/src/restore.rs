//! T-PL-965: a Reeve that was put back from a copy. What the screens read, and what is kept in the
//! state about it. The plan is `docs/06-design/delivery/INC-4R-plan.md`, "Backup and restore".
//!
//! A restored Reeve starts with a hold: nothing leaves until the owner has seen which messages the
//! old Reeve may have sent since the copy, and has answered once with the owner code. Reeve cannot
//! know whether the old one is still running, and says so.

use crate::api::{
    LineAnswer, RestoreCall, RestoreLine, RestoreMode, RestorePerson, RestoreView, SinceCopy,
    Tongue,
};
use crate::core::Core;
use crate::plan::Both;
use crate::state::No;
use crate::words::{moment, pick};
use serde::{Deserialize, Serialize};

/// One message that was due between the copy and the restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DueLine {
    pub id: String,
    pub alias: String,
    pub what: Both,
    pub due: u64,
    pub answer: LineAnswer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonRow {
    pub alias: String,
    pub answer: SinceCopy,
}

/// Kept in the state of a Reeve that was put back from a copy. No secret is in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestoreBook {
    /// When the copy was made, and when it was put back.
    pub taken: u64,
    pub restored: u64,
    pub lineage: String,
    pub epoch: u64,
    pub lines: Vec<DueLine>,
    pub people: Vec<PersonRow>,
    /// The card was answered with the owner code: messages can leave again.
    pub answered: bool,
}

impl Core {
    pub fn restore_view(&self, t: Tongue) -> RestoreView {
        let Some(book) = &self.state.restore else {
            return RestoreView {
                revision: self.state.revision,
                mode: RestoreMode::None,
                message: String::new(),
                taken: None,
                restored: None,
                lines: Vec::new(),
                people: Vec::new(),
                removed_again: String::new(),
                cannot_know: Vec::new(),
            };
        };
        let name_of = |alias: &str| {
            self.person(alias)
                .map_or_else(|| alias.to_string(), |p| p.name.clone())
        };
        let mode = if !book.answered {
            RestoreMode::Card
        } else if book.people.iter().any(|p| p.answer == SinceCopy::Open) {
            RestoreMode::People
        } else {
            RestoreMode::Done
        };
        let taken = moment(book.taken, t);
        let message = pick(
            t,
            "This is a copy from {when}. Since then the old Reeve may have sent the messages below. Reeve cannot know. Nothing leaves until you have said for each if it left.",
            "Ini salinan dari {when}. Sejak itu Reeve yang lama mungkin sudah mengirim pesan di bawah ini. Reeve tidak bisa tahu. Tidak ada yang keluar sampai Anda mengatakan untuk setiap pesan apakah sudah terkirim.",
        )
        .replace("{when}", &taken.text);
        RestoreView {
            revision: self.state.revision,
            mode,
            message,
            taken: Some(taken),
            restored: Some(moment(book.restored, t)),
            lines: book
                .lines
                .iter()
                .map(|l| RestoreLine {
                    id: l.id.clone(),
                    alias: l.alias.clone(),
                    name: name_of(&l.alias),
                    what: l.what.get(crate::words::lang(t)).to_string(),
                    due: moment(l.due, t),
                    answer: l.answer,
                })
                .collect(),
            people: book
                .people
                .iter()
                .map(|p| RestorePerson {
                    alias: p.alias.clone(),
                    name: name_of(&p.alias),
                    answer: p.answer,
                })
                .collect(),
            removed_again: pick(
                t,
                "Somebody you removed since then may be here again. Look at your people.",
                "Orang yang sudah Anda hapus sejak itu mungkin ada lagi di sini. Lihat daftar orang Anda.",
            )
            .to_string(),
            cannot_know: cannot_know(t),
        }
    }

    pub(crate) fn restore_call(&mut self, _said: &RestoreCall) -> Result<Both, No> {
        self.must_be_set_up()?;
        if self.state.restore.is_none() {
            return Err(No::not_accepted([
                "This Reeve was not put back from a copy. There is nothing to answer.",
                "Reeve ini tidak dipulihkan dari salinan. Tidak ada yang perlu dijawab.",
            ]));
        }
        Err(No::not_accepted([
            "Answering the card is not switched on in this version yet.",
            "Menjawab kartu ini belum bisa dinyalakan di versi ini.",
        ]))
    }
}

/// What nobody can know without a server, said plainly on the card.
pub fn cannot_know(t: Tongue) -> Vec<String> {
    [
        (
            "Whether the old computer is still running and has sent something since the copy. Reeve can only list what was due.",
            "Apakah komputer lama masih menyala dan sudah mengirim sesuatu sejak salinan. Reeve hanya bisa mendaftar apa yang jatuh tempo.",
        ),
        (
            "What customers wrote to the old computer after the copy: a STOP, \"I paid\", a complaint.",
            "Apa yang ditulis pelanggan ke komputer lama setelah salinan: STOP, \"sudah bayar\", keluhan.",
        ),
        (
            "Whether the old Reeve will ever be told. It learns only when it can read the folder of the copies.",
            "Apakah Reeve yang lama akan pernah diberi tahu. Ia baru tahu kalau bisa membaca folder salinan.",
        ),
    ]
    .iter()
    .map(|(en, id)| pick(t, en, id).to_string())
    .collect()
}
