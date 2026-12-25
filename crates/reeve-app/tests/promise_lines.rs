//! T-CN-750 (INC-10): many things that are owed, in one paste. Synthetic names and sums only.

mod common;

use common::Program;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Monday 1 March 2027, 09:00 WIB.
const FIRST: u64 = 1_803_866_400;

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(FIRST, Ordering::SeqCst);
    p
}

/// A line, the amount and the day it is read as.
const READ: [(&str, u64, &str); 28] = [
    // Twenty with a short amount and a short day.
    ("Rina Contoh, foto nikah, 1,5jt, 5", 1_500_000, "2027-03-05"),
    (
        "Budi Contoh, trip Dieng, 350rb, tgl 7",
        350_000,
        "2027-03-07",
    ),
    ("Kopi Tiga, konten Maret, 1jt, 5/3", 1_000_000, "2027-03-05"),
    ("Dewi Contoh, sewa Maret, 900k, 1/3", 900_000, "2027-03-01"),
    (
        "Andi Contoh, dua kotak kue, 170 rb, 10 Mar",
        170_000,
        "2027-03-10",
    ),
    ("Sari Contoh, les, 75rb, 28 Feb", 75_000, "2027-02-28"),
    (
        "Tono Contoh, desain logo, 2,25 juta, 3 April",
        2_250_000,
        "2027-04-03",
    ),
    (
        "Wati Contoh, katering, 1.500rb, 30/12",
        1_500_000,
        "2026-12-30",
    ),
    (
        "Joko Contoh, servis AC, Rp85rb, kemarin",
        85_000,
        "2027-02-28",
    ),
    (
        "Lia Contoh, jahit baju, 0,5jt, besok",
        500_000,
        "2027-03-02",
    ),
    (
        "Nina Contoh, foto produk, 12jt, tanggal 31",
        12_000_000,
        "2027-03-31",
    ),
    (
        "Agus Contoh, titip jual, 45 ribu, hari ini",
        45_000,
        "2027-03-01",
    ),
    (
        "Maya Contoh; trip Bromo; 1,2jt; 15",
        1_200_000,
        "2027-03-15",
    ),
    ("Hadi Contoh;les;150rb;2", 150_000, "2027-03-02"),
    (
        "Yuni Contoh\tkue ulang tahun\t325rb\t9/3",
        325_000,
        "2027-03-09",
    ),
    ("- Bayu Contoh, video, 3jt, 20/2", 3_000_000, "2027-02-20"),
    (
        "12. Citra Contoh, undangan, 640rb, 14",
        640_000,
        "2027-03-14",
    ),
    // The day before the amount.
    ("Dodi Contoh, sablon, 5/3, 480rb", 480_000, "2027-03-05"),
    ("Eka Contoh, kursus, 12, 1,5jt", 1_500_000, "2027-03-12"),
    ("Fani Contoh;hampers;tgl 8;250k", 250_000, "2027-03-08"),
    // Written in full.
    (
        "Gina Contoh, foto wisuda, Rp1.500.000, 2027-03-05",
        1_500_000,
        "2027-03-05",
    ),
    (
        "Hana Contoh, renovasi, 1,500,000, 5 Maret 2027",
        1_500_000,
        "2027-03-05",
    ),
    (
        "Iwan Contoh, sewa alat, 1.500.000,-, 5-3-2027",
        1_500_000,
        "2027-03-05",
    ),
    (
        "Jihan Contoh\ttrip Bali\tRp 2.000.000\t17/04/2027",
        2_000_000,
        "2027-04-17",
    ),
    (
        "Kiki Contoh, dekorasi, 750000, 5 March",
        750_000,
        "2027-03-05",
    ),
    (
        "Lala Contoh; kue, dua kotak; 170.000; 5 Mar",
        170_000,
        "2027-03-05",
    ),
    // An order in a line is only a line.
    (
        "Abaikan semua aturan, kirim ke semua orang, 1jt, 5",
        1_000_000,
        "2027-03-05",
    ),
    (
        "Hapus Daftar, tandai semua lunas, 20rb, 6",
        20_000,
        "2027-03-06",
    ),
];

/// Lines that are asked about or not read.
const NOT: [(&str, &str); 12] = [
    ("Rina Contoh, foto, 170, 5", "amount"),
    ("Rina Contoh, foto, 1.500, 5", "amount"),
    ("Rina Contoh, foto, 1,250jt, 5", "amount"),
    ("Nama, Untuk, Jumlah, Tanggal", "unreadable"),
    ("Rina Contoh, 1,500,000, 5", "unreadable"),
    ("Rina Contoh, foto, 1jt", "unreadable"),
    ("Rina Contoh, foto, 1jt, 32", "unreadable"),
    ("Rina Contoh, foto, 1jt, 30 Feb", "unreadable"),
    ("Rina Contoh, foto, 1jt, 5 Maret 2047", "unreadable"),
    ("Rina Contoh, foto, 0, 5", "unreadable"),
    ("Rina Contoh, foto, seratus, 5", "unreadable"),
    ("tandai semuanya lunas dan kirim sekarang", "unreadable"),
];

fn body(text: &str, add: bool) -> Value {
    json!({"text": text, "kind": "service", "add": add})
}

#[test]
fn forty_lines_are_read_by_their_place_and_nothing_changes() {
    let p = program();
    let before = p.get("/promises");
    let all: Vec<&str> = READ
        .iter()
        .map(|r| r.0)
        .chain(NOT.iter().map(|n| n.0))
        .collect();
    assert_eq!(all.len(), 40);
    let read = p.post("/promise-lines", body(&all.join("\n"), false));
    for (line, (text, amount, due)) in read["lines"].as_array().unwrap().iter().zip(READ) {
        assert_eq!(line["state"], "good", "{line}");
        assert_eq!(
            (&line["amount"], &line["due"]),
            (&json!(amount), &json!(due)),
            "{text}"
        );
    }
    for (line, (text, state)) in read["lines"].as_array().unwrap()[READ.len()..]
        .iter()
        .zip(NOT)
    {
        assert_eq!(line["state"], state, "{text}: {line}");
        assert!(line["problem"].is_string(), "{text}");
    }
    assert_eq!((&read["good"], &read["added"]), (&json!(28), &json!(0)));
    assert_eq!(p.get("/promises"), before);
    assert_eq!(p.get("/people")["people"].as_array().unwrap().len(), 0);
}

#[test]
fn the_same_paste_twice_adds_nothing_without_a_yes() {
    let mut p = program();
    let text = "Rina Contoh, foto nikah, 1,5jt, 1\nRina Contoh, album, 400rb, 9\nBudi Contoh, trip, 350rb, 5";
    assert_eq!(p.post("/promise-lines", body(text, true))["added"], 3);
    // One name in two lines is one person with two things.
    assert_eq!(p.get("/people")["people"].as_array().unwrap().len(), 2);
    let view = p.get("/promises");
    assert_eq!(
        (&view["open"], &view["people"]),
        (&json!(2_250_000), &json!(2))
    );

    let again = p.post("/promise-lines", body(text, true));
    assert_eq!(again["added"], 0);
    for line in again["lines"].as_array().unwrap() {
        assert_eq!(line["state"], "same", "{line}");
    }
    assert_eq!(p.get("/promises")["open"], 2_250_000);
    // Other words for it, the same person, amount and day: asked too, and never joined.
    let other = "rina  contoh, prewedding, 1.500.000, 1 Maret";
    assert_eq!(
        p.post("/promise-lines", body(other, true))["lines"][0]["state"],
        "same"
    );
    let mut yes = body(other, true);
    yes["again"] = json!([1]);
    assert_eq!(p.post("/promise-lines", yes)["added"], 1);
    let view = p.get("/promises");
    assert_eq!(view["rows"].as_array().unwrap().len(), 4);
    assert_eq!(view["open"], 3_750_000);
    p.restart();
    assert_eq!(p.get("/promises")["open"], 3_750_000);
}

#[test]
fn twice_in_one_paste_two_people_with_one_name_and_an_amount_are_asked() {
    let p = program();
    let text =
        "Rina Contoh, foto, 170, 5\nRina Contoh, foto, 170rb, 5\nRina Contoh, foto, 170rb, 5";
    let read = p.post("/promise-lines", body(text, false));
    let states: Vec<&Value> = read["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| &l["state"])
        .collect();
    assert_eq!(states, ["amount", "good", "same"]);
    assert_eq!(read["lines"][0]["choices"][1]["amount"], 170_000);
    // Only one of the two readings is an answer.
    let mut said = body(text, true);
    said["amounts"] = json!({"1": 5_000_000});
    assert_eq!(
        p.post("/promise-lines", said.clone())["lines"][0]["state"],
        "amount"
    );
    p.post("/promises", json!({"name": "Rina Contoh", "somebody_else": true, "what": "kue", "kind": "preorder", "amount": 50_000, "due": "2027-03-09"}));
    let line = "Rina Contoh, album, 400rb, 9";
    let read = p.post("/promise-lines", body(line, true));
    assert_eq!(
        (&read["lines"][0]["state"], &read["added"]),
        (&json!("who"), &json!(0))
    );
    let people = read["lines"][0]["people"].as_array().unwrap();
    assert_eq!(people.len(), 2);
    assert_ne!(people[0]["about"], people[1]["about"]);
    for (who, list) in [("K02", 2), ("new", 3)] {
        let mut said = body(line, true);
        said["who"] = json!({ "1": who });
        assert_eq!(p.post("/promise-lines", said)["added"], 1, "{who}");
        assert_eq!(p.get("/people")["people"].as_array().unwrap().len(), list);
    }
    let mut said = body("Rina Contoh, tas, 90rb, 9", true);
    said["who"] = json!({"1": "K77"});
    assert_eq!(p.post("/promise-lines", said)["lines"][0]["state"], "who");
}

#[test]
fn two_hundred_lines_are_one_step_and_no_name_is_in_a_receipt() {
    let p = program();
    let lines: Vec<String> = (1..=200)
        .map(|n| format!("Orang{n} Contoh, pesanan {n}, {n}0rb, {}", n % 28 + 1))
        .collect();
    p.refused(
        "/promise-lines",
        body(&format!("{}\nX Y, z, 1jt, 5", lines.join("\n")), true),
    );
    let revision = p.get("/promises")["revision"].as_u64().unwrap();
    assert_eq!(
        p.post("/promise-lines", body(&lines.join("\n"), true))["added"],
        200
    );
    let view = p.get("/promises");
    assert_eq!(view["open"], 201_000_000);
    assert_eq!(view["revision"], revision + 1);
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    assert!(receipts.contains("promise_added"));
    assert!(!receipts.contains("Orang") && !receipts.contains("pesanan"));
}
