//! KEP-26: which words may mean stop, and the question on the day's desks. Every customer and
//! message is invented.

use reeve_control::contact_stop::{may_mean_stop, word_in, Word};

#[test]
fn words_that_may_mean_stop_are_caught_and_never_read_as_a_plain_stop() {
    for text in [
        "tolong berhenti kirim",
        "stop please",
        "Please STOP.",
        "jangan kirim lagi",
        "udah ya jangan chat",
        "jgn wa saya lagi",
        "gak usah kirim-kirim lagi",
        "Don't send me anything",
        "do not message me again",
        "no more messages please",
        "hapus nomor saya",
        "remove me from the list",
        "berhentikan pesannya",
        // About something else: one question to the owner is the price of not missing the others.
        "saya berhenti sewa bulan depan",
        "does the bus stop here?",
    ] {
        assert!(may_mean_stop(text), "{text}");
        assert_eq!(word_in(text), None, "{text}");
    }
}

#[test]
fn ordinary_messages_and_plain_words_are_not_asked_about() {
    for text in [
        "kapan jatuh tempo?",
        "sudah saya kirim buktinya",
        "udah dikirim ya",
        "jangan lupa kirim tagihan",
        "please send the invoice",
        "don't forget to send it",
        "stopkontak di kamar rusak",
        "Is there parking for a motorbike?",
    ] {
        assert!(!may_mean_stop(text), "{text}");
    }
    for text in ["STOP", " berhenti! ", "Unsubscribe", "mulai", "START"] {
        assert!(!may_mean_stop(text), "{text}");
    }
    assert_eq!(word_in("BERHENTI"), Some(Word::Stop));
}
