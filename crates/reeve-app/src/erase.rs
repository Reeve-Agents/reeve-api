//! T-PL-969 (KEP-36): erase one customer. The plan is `docs/06-design/delivery/INC-4R-plan.md`,
//! "Erase one customer". This step holds what the screens read: what goes, what stays, and what the
//! copies do. The erase itself comes in the next step; until then the call says so.

use crate::api::{EraseView, Fact, Person, Tongue};
use crate::core::Core;
use crate::plan::Both;
use crate::state::No;
use crate::words::pick;

impl Core {
    /// The person, from the list or from those taken off it.
    fn erasable(&self, alias: &str) -> Option<&crate::plan::Person> {
        let all = self.state.people.iter().chain(&self.state.gone);
        all.into_iter().find(|p| p.alias == alias)
    }

    /// How many lines of the chat are theirs.
    fn chat_lines_of(&self, alias: &str) -> usize {
        self.chat.said().iter().filter(|s| s.alias == alias).count()
    }

    /// How many messages and questions of theirs wait.
    fn waiting_of(&self, alias: &str) -> usize {
        let items = self.day.outbox.items().iter();
        let sending = items
            .filter(|i| i.parts.tenant_alias == alias)
            .filter(|i| {
                matches!(
                    i.status,
                    reeve_control::outbox::ItemStatus::Staged
                        | reeve_control::outbox::ItemStatus::Failed
                )
            })
            .count();
        let cards = self
            .day
            .approvals
            .pending()
            .iter()
            .filter(|p| p.parts.tenant_alias == alias)
            .count();
        sending + cards + self.questions_about(&[alias.to_string()]).len()
    }

    /// What erasing this person does, before anything is done.
    pub fn erase_view(&self, alias: &str, t: Tongue) -> Result<EraseView, No> {
        let person = self.erasable(alias).ok_or_else(No::not_here)?;
        let fact = |label: &str, text: String| Fact {
            label: label.to_string(),
            text,
        };
        let count = |n: usize, one: &str, many: &str, none: &str| match n {
            0 => none.to_string(),
            1 => one.to_string(),
            n => many.replace("{n}", &n.to_string()),
        };
        let lines = self.chat_lines_of(alias);
        let waiting = self.waiting_of(alias);
        let en = matches!(t, Tongue::En);
        let goes = vec![
            fact(
                pick(t, "Name and numbers", "Nama dan nomor"),
                pick(
                    t,
                    "The name, the phone number, the email and the other addresses they had, and what they agreed to.",
                    "Nama, nomor telepon, email dan alamat lain yang pernah mereka punya, dan persetujuan mereka.",
                )
                .into(),
            ),
            fact(
                pick(t, "The chat", "Obrolan"),
                if en {
                    count(
                        lines,
                        "1 line of the chat loses its words.",
                        "{n} lines of the chat lose their words.",
                        "Nothing was written in the chat.",
                    )
                } else {
                    count(
                        lines,
                        "1 baris obrolan kehilangan isinya.",
                        "{n} baris obrolan kehilangan isinya.",
                        "Tidak ada yang ditulis di obrolan.",
                    )
                },
            ),
            fact(
                pick(t, "What waits", "Yang menunggu"),
                if en {
                    count(
                        waiting,
                        "1 message or question for them is taken back. It does not leave.",
                        "{n} messages or questions for them are taken back. They do not leave.",
                        "Nothing waits for them.",
                    )
                } else {
                    count(
                        waiting,
                        "1 pesan atau pertanyaan untuk mereka ditarik kembali. Tidak dikirim.",
                        "{n} pesan atau pertanyaan untuk mereka ditarik kembali. Tidak dikirim.",
                        "Tidak ada yang menunggu untuk mereka.",
                    )
                },
            ),
            fact(
                pick(t, "Saved answers", "Jawaban tersimpan"),
                pick(
                    t,
                    "An answer that you saved from their own question goes too. The others stay.",
                    "Jawaban yang Anda simpan dari pertanyaan mereka sendiri ikut hilang. Yang lain tetap.",
                )
                .into(),
            ),
        ];
        let stays = vec![
            fact(
                pick(t, "The receipts", "Catatan bukti"),
                pick(
                    t,
                    "What was asked, approved and sent to their code stays as proof, without a name or a number. Nobody can tell who it was from the code.",
                    "Apa yang ditanyakan, disetujui dan dikirim ke kode mereka tetap sebagai bukti, tanpa nama atau nomor. Dari kode itu tidak ada yang bisa tahu siapa mereka.",
                )
                .into(),
            ),
            fact(
                pick(t, "A STOP", "STOP"),
                pick(
                    t,
                    "If they had written STOP, that stays as a code made from their number, so nobody writes to them again. The number cannot be read back from the code, but whoever has the file and Reeve's key could test a number.",
                    "Jika mereka pernah menulis STOP, itu tetap sebagai kode dari nomor mereka, supaya tidak ada yang menulis lagi. Nomor tidak bisa dibaca dari kode itu, tetapi siapa pun yang punya file dan kunci Reeve bisa mencoba sebuah nomor.",
                )
                .into(),
            ),
        ];
        let blocked = (self.owes_promises(alias) > 0).then(|| {
            pick(
                t,
                "Something from this person has not come in yet. Write down that it came, or let it go. Then erase.",
                "Masih ada uang yang belum masuk dari orang ini. Catat uangnya masuk, atau lepas dulu. Setelah itu hapus.",
            )
            .to_string()
        });
        Ok(EraseView {
            revision: self.state.revision,
            person: Person {
                alias: person.alias.clone(),
                name: self.name_of(&person.alias),
            },
            goes,
            stays,
            copies: pick(
                t,
                "The locked copies cannot be changed. They hold this person until they are replaced: at most 8 weeks. If you put a copy back before that, Reeve erases them again before anything else.",
                "Salinan terkunci tidak bisa diubah. Salinan itu menyimpan orang ini sampai diganti: paling lama 8 minggu. Jika Anda memulihkan salinan sebelum itu, Reeve menghapus mereka lagi sebelum yang lain.",
            )
            .to_string(),
            blocked,
            needs_code: true,
        })
    }

    pub(crate) fn erase_call(&mut self, alias: &str) -> Result<Both, No> {
        self.must_be_set_up()?;
        self.erasable(alias).ok_or_else(No::not_here)?;
        Err(No::not_accepted([
            "Erasing a person is not switched on in this version yet.",
            "Menghapus seseorang belum bisa dinyalakan di versi ini.",
        ]))
    }
}
