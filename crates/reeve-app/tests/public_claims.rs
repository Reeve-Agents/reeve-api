//! What a public post may not say (BR-012), in both languages alike: a discount in any form,
//! something free with a purchase, a percentage, "the best" or a rank. The tests are made of pairs, one
//! sentence in each language, so that one language cannot fall behind again. The same list holds when
//! the words are read, when the owner changes a text, and right before the post leaves (the last in
//! `core.rs`, in its own tests). All texts are invented.

mod common;

use common::Program;
use reeve_app::claims::{public, Claim};
use serde_json::{json, Value};

/// (English, Indonesian, what the page may not say)
const PAIRS: &[(&str, &str, bool)] = &[
    (
        "with a discount of 20 percent on all cakes",
        "dengan diskon 20 persen untuk semua kue",
        true,
    ),
    ("20% off all cakes", "potongan 20% semua kue", true),
    ("save 10% today", "hemat 10% hari ini", true),
    ("save 10 thousand today", "hemat 10 ribu hari ini", true),
    ("discount on all cakes", "diskon untuk semua kue", true),
    (
        "half price on all cakes",
        "setengah harga untuk semua kue",
        true,
    ),
    ("cakes on sale", "kue diobral", true),
    ("cakes half off today", "kue separuh harga hari ini", true),
    ("buy one get one free", "beli dua gratis satu", true),
    (
        "buy two cakes and get a tea",
        "beli dua kue dapat satu teh",
        true,
    ),
    (
        "free delivery with every cake",
        "gratis ongkir untuk semua kue",
        true,
    ),
    ("a free gift with each box", "bonus di setiap kotak", true),
    (
        "two for one on Fridays",
        "beli satu bonus satu tiap Jumat",
        true,
    ),
    ("100 percent halal", "100 persen halal", true),
    ("The cheapest cakes in town", "Kue termurah di kota", true),
    (
        "the best cakes in Malang, number 1",
        "kue paling enak nomor 1 di Malang",
        true,
    ),
    (
        "our cakes are the most popular",
        "kue kami paling populer",
        true,
    ),
    ("the finest bread", "roti terbaik", true),
    (
        "the only bakery in the street",
        "satu-satunya toko roti di jalan ini",
        true,
    ),
    // What may pass.
    ("gluten free cakes", "kue bebas gluten", false),
    ("sugar-free cakes", "kue bebas gula", false),
    (
        "feel free to come in",
        "silakan masuk dan lihat-lihat",
        false,
    ),
    (
        "free parking behind the shop",
        "bebas parkir di belakang toko",
        false,
    ),
    ("free wifi in the shop", "wifi di dalam toko", false),
    (
        "fresh bread baked at dawn",
        "roti segar dipanggang subuh",
        false,
    ),
    ("new cake promo today", "promo kue baru hari ini", false),
    (
        "thank you for your orders",
        "terima kasih atas pesanannya",
        false,
    ),
    ("open until late tonight", "buka sampai larut malam", false),
    ("cakes for the weekend", "kue untuk akhir pekan", false),
];

#[test]
fn both_languages_refuse_the_same_things() {
    for (en, id, refused) in PAIRS {
        let (a, b) = (public(en), public(id));
        assert_eq!(a.is_empty(), !*refused, "{en}: {a:?}");
        assert_eq!(b.is_empty(), !*refused, "{id}: {b:?}");
    }
    assert!(PAIRS.len() >= 25);
    // Each kind is met in both languages.
    for claim in [Claim::Discount, Claim::Free, Claim::Percent, Claim::Best] {
        assert!(
            PAIRS.iter().any(|(en, _, _)| public(en).contains(&claim)),
            "{claim:?}"
        );
        assert!(
            PAIRS.iter().any(|(_, id, _)| public(id).contains(&claim)),
            "{claim:?}"
        );
    }
}

fn tell(p: &Program, words: &str) -> Value {
    p.post("/tell", json!({"words": words, "pasted": null}))
}

fn program() -> Program {
    let p = Program::new(true);
    p.set_up();
    p
}

/// The words are read: in each shape of a post, in each language, the same verdict.
#[test]
fn the_first_words_get_the_same_verdict_in_both_languages() {
    for (en, id, refused) in PAIRS {
        for words in [
            format!("post {en} every monday"),
            format!("post every monday: {en}"),
            format!("posting {id} tiap senin"),
            format!("posting tiap senin: {id}"),
        ] {
            let told = tell(&program(), &words);
            let step = told["step"].as_str().unwrap();
            if *refused {
                assert_eq!(step, "not_possible", "{words}: {told:#}");
                assert!(
                    told["message"]
                        .as_str()
                        .unwrap()
                        .contains("Nothing was set up"),
                    "{words}"
                );
            } else {
                assert_eq!(step, "proposal", "{words}: {told:#}");
            }
        }
    }
}

/// The owner changes the text of a post that is fine: the same verdict.
#[test]
fn the_owners_own_change_of_a_text_gets_the_same_verdict() {
    for (en, id, refused) in PAIRS {
        for (text, label) in [
            (en, "(Made with AI assistance)"),
            (id, "(Dibuat dengan bantuan AI)"),
        ] {
            let p = program();
            let told = tell(&p, "post fresh bread every monday");
            assert_eq!(told["step"], "proposal", "{told:#}");
            let path = format!("/tell/{}", told["id"].as_str().unwrap());
            let message = format!("{text} {label}");
            let (status, said) = p.call_post(&path, json!({"change": {"message": message}}));
            if *refused {
                assert_ne!(status, 200, "{message}: {said:#}");
            } else {
                assert_eq!(status, 200, "{message}: {said:#}");
            }
        }
    }
}
