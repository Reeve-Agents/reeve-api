//! Sentences an owner can start from (T-UX-960). The screen shows them under the empty box and a
//! press only fills that box: the owner changes the words and sends them. Reeve still starts empty,
//! because these are words and not automations.
//!
//! `tests/ready_sentences.rs` proves that each one, in both languages, ends in a proposal or in the
//! question for a missing list, never in "not possible". A new sentence belongs here only when that
//! test holds for it.

use crate::api::{ReadySentences, Tongue};

/// English and Indonesian, one kind of work each.
const SENTENCES: [(&str, &str); 6] = [
    (
        "Remind my tenants three days before the rent is due",
        "Ingatkan penyewa saya tiga hari sebelum sewa jatuh tempo",
    ),
    (
        "Remind customers a week before an invoice is due",
        "Kirim pengingat tagihan ke pelanggan seminggu sebelum jatuh tempo",
    ),
    (
        "Put our weekend menu on the page every Saturday",
        "Posting menu akhir pekan di halaman tiap Sabtu",
    ),
    (
        "Tell me when any item is running low",
        "Kasih tahu saya kalau ada barang yang menipis",
    ),
    (
        "Prepare the salary draft on the 25th of every month",
        "Siapkan draf gaji tiap tanggal 25",
    ),
    (
        "Remind me every Monday to order supplies",
        "Ingatkan saya tiap Senin untuk pesan bahan",
    ),
];

/// The sentences in the owner's language.
pub fn sentences(t: Tongue) -> ReadySentences {
    ReadySentences {
        sentences: SENTENCES
            .iter()
            .map(|(en, id)| match t {
                Tongue::En => (*en).to_string(),
                Tongue::Id => (*id).to_string(),
            })
            .collect(),
    }
}
