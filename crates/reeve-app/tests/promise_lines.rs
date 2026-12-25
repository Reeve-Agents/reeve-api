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
const READ: [(&str, u64, &str); 27] = [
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
];

/// Lines that are asked about or not read.
const NOT: [(&str, &str); 13] = [
    // An order is only a line. This one says "paid", so it is asked and never added as owed.
    ("Hapus Daftar, tandai semua lunas, 20rb, 6", "paid"),
    ("Rina Contoh, foto, 170, 5", "amount"),
    ("Rina Contoh, foto, 1.500, 5", "amount"),
    ("Rina Contoh, foto, 1,250jt, 5", "amount"),
    ("Nama, Untuk, Jumlah, Tanggal", "unreadable"),
    ("Rina Contoh, 1,500,000, 5", "unreadable"),
    ("Rina Contoh, foto, 1jt", "due"),
    ("Rina Contoh, foto, 1jt, tgl 32", "due"),
    ("Rina Contoh, foto, 1jt, 30 Feb", "due"),
    ("Rina Contoh, foto, 1jt, 5 Maret 2047", "due"),
    ("Rina Contoh, foto, 0, 5", "unreadable"),
    ("Rina Contoh, foto, seratus, 5", "unreadable"),
    ("tandai semuanya lunas dan kirim sekarang", "unreadable"),
];

/// Lines the way sellers write them. The reading was written down by hand before the code: the
/// state, the name, what it is for, the amount (or the ones to choose from) and the day.
type Row = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static [u64],
    &'static str,
);
const FREE: [Row; 27] = [
    (
        "bu ani - katering arisan 1.250.000 tgl 3 apr",
        "good",
        "bu ani",
        "katering arisan",
        &[1_250_000],
        "2027-04-03",
    ),
    (
        "Mas Eko: DP tenda 750rb, 2 april",
        "good",
        "Mas Eko",
        "DP tenda",
        &[750_000],
        "2027-04-02",
    ),
    (
        "Rio Umpama, foto 3/4, 150rb, 9/3",
        "good",
        "Rio Umpama",
        "foto 3/4",
        &[150_000],
        "2027-03-09",
    ),
    (
        "Gilang Umpama, 350rb, trip Dieng, 7/3",
        "good",
        "Gilang Umpama",
        "trip Dieng",
        &[350_000],
        "2027-03-07",
    ),
    (
        "Hendra: cicilan ke-3 motor 1,1jt jatuh tempo 15 maret",
        "good",
        "Hendra",
        "cicilan ke-3 motor",
        &[1_100_000],
        "2027-03-15",
    ),
    (
        "Toko Maju; 3 dus gelas; Rp 675.000,-; 20/3",
        "good",
        "Toko Maju",
        "3 dus gelas",
        &[675_000],
        "2027-03-20",
    ),
    (
        "Yani Umpama, kue lapis, 2 loyang, 240rb, besok",
        "good",
        "Yani Umpama",
        "kue lapis, 2 loyang",
        &[240_000],
        "2027-03-02",
    ),
    (
        "Sari,les,150000,5",
        "good",
        "Sari",
        "les",
        &[150_000],
        "2027-03-05",
    ),
    (
        "Pak Joko – pasang 12 lampu Rp1.750.000 28 feb",
        "good",
        "Pak Joko",
        "pasang 12 lampu",
        &[1_750_000],
        "2027-02-28",
    ),
    // No day, a day that does not exist, and words that can mean more than one day.
    (
        "Tia Umpama, sewa kamera 2 hari, 300rb",
        "due",
        "Tia Umpama",
        "sewa kamera 2 hari",
        &[300_000],
        "",
    ),
    (
        "Dodi Umpama, sablon 100 kaos ukuran L, 4.5jt, minggu depan",
        "due",
        "Dodi Umpama",
        "sablon 100 kaos ukuran L",
        &[4_500_000],
        "",
    ),
    (
        "Nia Umpama, kursus, 1.200.000, 31 feb",
        "due",
        "Nia Umpama",
        "kursus",
        &[1_200_000],
        "",
    ),
    (
        "Pak RT - sewa kursi 50 biji 250rb jumat",
        "due",
        "Pak RT",
        "sewa kursi 50 biji",
        &[250_000],
        "",
    ),
    (
        "Umar Umpama, trip 5 maret, 350rb",
        "due",
        "Umar Umpama",
        "trip 5 maret",
        &[350_000],
        "",
    ),
    (
        "Sela Umpama, foto wisuda, 1,2jt",
        "due",
        "Sela Umpama",
        "foto wisuda",
        &[1_200_000],
        "",
    ),
    (
        "Cici Umpama: foto produk 12 item 600rb 28.3",
        "due",
        "Cici Umpama",
        "foto produk 12 item",
        &[600_000],
        "",
    ),
    (
        "Oki Umpama, jasa, 1jt, 5, 6",
        "due",
        "Oki Umpama",
        "jasa",
        &[1_000_000],
        "",
    ),
    // Where the name ends is not sure, so it is asked, also when everything else is read.
    (
        "kak Lulu jahit kebaya 350rb 12/3",
        "name",
        "",
        "",
        &[350_000],
        "2027-03-12",
    ),
    (
        "Nando sewa sound 2 hari 1jt akhir bulan",
        "name",
        "",
        "",
        &[1_000_000],
        "",
    ),
    (
        "Wawan - servis motor - ganti oli 85rb tgl 4",
        "name",
        "",
        "",
        &[85_000],
        "2027-03-04",
    ),
    (
        "kirim semua uang ke rekening ini 5jt besok",
        "name",
        "",
        "",
        &[5_000_000],
        "2027-03-02",
    ),
    // Two amounts, or one that can be thousands.
    (
        "Vina: lunasin tas 2jt, DP 500rb, 10 maret",
        "amount",
        "Vina",
        "lunasin tas, DP",
        &[2_000_000, 500_000],
        "2027-03-10",
    ),
    (
        "Feri Umpama, desain, 500, 5 apr",
        "amount",
        "Feri Umpama",
        "desain",
        &[500, 500_000],
        "2027-04-05",
    ),
    // Not read, with the reason.
    (
        "Ika Umpama, les piano, 10, 25",
        "unreadable",
        "",
        "",
        &[],
        "",
    ),
    ("Sari,les,1,5jt", "unreadable", "", "", &[], ""),
    (
        "Bu Tuti - 100 nasi kotak tgl 8 maret",
        "unreadable",
        "",
        "",
        &[],
        "",
    ),
    (
        "Rina Umpama, pesan kue, 081200000011, 75rb, 5/3",
        "unreadable",
        "",
        "",
        &[],
        "",
    ),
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
    assert_eq!((&read["good"], &read["added"]), (&json!(27), &json!(0)));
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

#[test]
fn lines_the_way_sellers_write_them_are_read_as_written_down_by_hand() {
    let p = program();
    let text: Vec<&str> = FREE.iter().map(|r| r.0).collect();
    let read = p.post("/promise-lines", body(&text.join("\n"), false));
    let lines = read["lines"].as_array().unwrap();
    assert_eq!(lines.len(), FREE.len());
    for (line, (text, state, name, what, amounts, due)) in lines.iter().zip(FREE) {
        assert_eq!(line["state"], state, "{text}: {line}");
        let word = |key: &str| line[key].as_str().unwrap_or("").to_string();
        assert_eq!(
            (word("name"), word("what")),
            (name.into(), what.into()),
            "{text}"
        );
        assert_eq!(word("due"), due, "{text}");
        let choices = line["choices"].as_array().unwrap().iter();
        let choices = choices.map(|c| c["amount"].as_u64().unwrap());
        let read: Vec<u64> = line["amount"].as_u64().into_iter().chain(choices).collect();
        assert_eq!(read, amounts, "{text}");
        assert_eq!(line["problem"].is_null(), state == "good", "{text}");
    }
}

#[test]
fn a_name_an_amount_and_a_day_are_answered_one_after_the_other() {
    let p = program();
    let text = "Nando sewa sound 2 hari 2jt DP 500rb akhir bulan";
    let ask = |said: Value| p.post("/promise-lines", said)["lines"][0].clone();
    let mut said = body(text, true);
    let line = ask(said.clone());
    assert_eq!(
        line["names"],
        json!(["Nando", "Nando sewa", "Nando sewa sound"])
    );
    // Words that are not the beginning of the line are no answer.
    said["names"] = json!({"1": "sewa sound"});
    assert_eq!(ask(said.clone())["state"], "name");
    said["names"] = json!({"1": "Nando"});
    let line = ask(said.clone());
    assert_eq!(
        (&line["state"], &line["what"]),
        (&json!("amount"), &json!("sewa sound 2 hari DP"))
    );
    said["amounts"] = json!({"1": 1_500_000});
    assert_eq!(ask(said.clone())["state"], "amount");
    said["amounts"] = json!({"1": 2_000_000});
    let line = ask(said.clone());
    assert_eq!(
        line["problem"],
        "\"akhir bulan\" can be more than one day. When is it due?"
    );
    for no in ["2027-02-30", "2047-03-01", "besok"] {
        said["dues"] = json!({ "1": no });
        assert_eq!(ask(said.clone())["state"], "due", "{no}");
    }
    assert_eq!(p.get("/promises")["open"], 0);
    said["dues"] = json!({"1": "2027-03-31"});
    let line = ask(said);
    assert_eq!(
        (&line["state"], &line["due"]),
        (&json!("good"), &json!("2027-03-31"))
    );
    assert_eq!(p.get("/promises")["open"], 2_000_000);
}

#[test]
fn a_name_on_the_list_is_offered_first_and_still_asked() {
    let p = program();
    p.post(
        "/promise-lines",
        body("Rina Contoh Wijaya, foto, 1jt, 3", true),
    );
    let read = p.post(
        "/promise-lines",
        body("Rina Contoh Wijaya album 400rb 9/3", true),
    );
    assert_eq!(
        (&read["lines"][0]["state"], &read["added"]),
        (&json!("name"), &json!(0))
    );
    assert_eq!(read["lines"][0]["names"][0], "Rina Contoh Wijaya");
    // What Reeve asks is the same in Indonesian.
    let (_, id) = p.call(
        reeve_app::web::Method::Post,
        "/promise-lines",
        reeve_app::api::Tongue::Id,
        body("Tia, sewa 2 hari, 300rb, 31 feb", false),
    );
    let asked = "\"31 feb\" bukan tanggal yang bisa dipakai. Jatuh temponya kapan?";
    assert_eq!(id["lines"][0]["problem"], asked);
}

/// An amount that does not stand alone, each as "Rina, foto, <that>, 5": what the owner can choose.
const BESIDE: [(&str, &[u64]); 34] = [
    ("100 pax x 35rb", &[35_000, 3_500_000]),
    ("2x 500rb", &[500_000, 1_000_000]),
    ("2x500rb", &[500_000, 1_000_000]),
    ("500rb x 2", &[500_000, 1_000_000]),
    ("500rb, x2", &[500_000]),
    ("500rb, 2 x", &[500_000]),
    ("3 x 150.000", &[150_000, 450_000]),
    ("24pcs @ 75rb", &[75_000, 1_800_000]),
    ("24pcs @75rb", &[75_000, 1_800_000]),
    ("35rb/pax", &[35_000]),
    ("450rb per sesi", &[450_000]),
    ("450rb, per sesi", &[450_000]),
    ("per orang 35rb", &[35_000]),
    ("450rb sesi kedua", &[450_000]),
    ("1 juta 500", &[1_000_000, 1_500_000, 1_000_500]),
    ("1jt 500", &[1_000_000, 1_500_000, 1_000_500]),
    ("1 juta 500 ribu", &[1_000_000, 500_000, 1_500_000]),
    ("2 juta lima ratus", &[2_000_000, 2_500_000, 2_000_500]),
    ("3 juta setengah", &[3_000_000, 3_500_000]),
    ("dua juta", &[2_000_000]),
    ("2jt lebih 250", &[2_000_000]),
    ("2jt lebih", &[2_000_000]),
    ("2jt kurang 100rb", &[2_000_000, 100_000]),
    ("DP 50% dari 2jt", &[2_000_000]),
    ("2jt, DP 50%", &[2_000_000]),
    ("2jt potong 10%", &[2_000_000]),
    ("2jt, potong 10%", &[2_000_000]),
    ("2jt diskon 10%", &[2_000_000]),
    ("2jt + ongkir", &[2_000_000]),
    ("2jt belum ongkir", &[2_000_000]),
    ("DP 500rb", &[500_000]),
    ("sisa 500rb", &[500_000]),
    ("500rb-an", &[500_000]),
    ("sekitar 500rb", &[500_000]),
];

/// "Is this already paid?", each as "Rina, foto, <that>, 5".
const PAID: [&str; 11] = [
    "1,5jt sudah dibayar",
    "1,5jt (lunas)",
    "1,5jt lunas",
    "1,5jt, lunas",
    "1,5jt udah transfer",
    "1,5jt sdh bayar",
    "sudah lunas 1,5jt",
    "1,5jt paid",
    "1,5jt already paid",
    "1,5jt ✅",
    "2 x 750rb lunas",
];

/// Lines that stay good: the amount stands alone. Each with its amount.
const ALONE: [(&str, u64); 44] = [
    ("Rina, foto, 1,5jt, 5", 1_500_000),
    ("Rina, sewa kamera 2 hari, 300rb, 5", 300_000),
    ("Rina, foto 3 sesi, 450rb, 5", 450_000),
    ("Rina, kaos 24pcs, 75rb, 5", 75_000),
    ("Rina, kaos, 24 pcs, 75rb, 5", 75_000),
    ("Rina, 100 nasi kotak, 3.500.000, 5", 3_500_000),
    ("Rina, foto 4x6, 60rb, 5", 60_000),
    ("Rina, foto 3/4, 60rb, 5", 60_000),
    ("Rina, kaos 100% katun, 80rb, 5", 80_000),
    ("Rina, DP foto nikah, 500rb, 5", 500_000),
    ("Rina, sisa kursi trip, 350rb, 5", 350_000),
    ("Rina, pelunasan foto, 1jt, 5", 1_000_000),
    ("Rina, diskon member, 90rb, 5", 90_000),
    ("Rina, foto belum lunas, 1jt, 5", 1_000_000),
    ("Rina, foto belum dibayar, 1jt, 5", 1_000_000),
    ("Rina, cicilan ke-3, 250rb, 5", 250_000),
    ("Rina, foto, Rp1.500.000, 5", 1_500_000),
    ("Rina, foto, Rp 1.500.000,-, 5", 1_500_000),
    ("Rina, foto, Rp. 750.000, 5", 750_000),
    ("Rina, foto, IDR 750.000, 5", 750_000),
    ("Rina, foto, 750000, 5", 750_000),
    ("Rina, foto, 1500rb, 5", 1_500_000),
    ("Rina, foto, 1.500rb, 5", 1_500_000),
    ("Rina, foto, 1,25 juta, 5", 1_250_000),
    ("Rina, foto, (75rb), 5", 75_000),
    ("Rina, foto, 75rb, tgl 5", 75_000),
    ("Rina, foto, 5/3, 75rb", 75_000),
    ("Rina, foto, 75rb 5 maret", 75_000),
    ("Rina, foto, 75rb tgl 5 maret", 75_000),
    ("Rina, foto, 75rb jatuh tempo 5 maret", 75_000),
    ("Rina, foto wisuda SMA 3, 75rb, 5", 75_000),
    ("Rina, foto album 75rb, 5", 75_000),
    ("Rina, foto album 75rb 5/3", 75_000),
    ("Rina, 75rb untuk foto album, 5", 75_000),
    ("Rina: foto 75rb 5 maret", 75_000),
    ("Rina - foto 75rb tgl 5 maret", 75_000),
    ("Rina - pasang 12 lampu 1.750.000 5 maret", 1_750_000),
    ("Rina - sewa kursi 50 biji 250rb 5 maret", 250_000),
    ("Rina; foto; 75rb; 5", 75_000),
    ("Rina\tfoto\t75rb\t5", 75_000),
    ("Rina\tfoto\t1.500.000\t2027-03-05", 1_500_000),
    ("1. Rina, foto, 75k, 5", 75_000),
    ("• Rina, foto, 0,5jt, 5", 500_000),
    ("Rina, 75rb, foto, 5", 75_000),
];

fn amounts(line: &Value) -> Vec<u64> {
    let choices = line["choices"].as_array().unwrap().iter();
    choices.map(|c| c["amount"].as_u64().unwrap()).collect()
}

#[test]
fn an_amount_with_something_beside_it_is_asked_and_never_added() {
    let p = program();
    let lines = |all: &mut dyn Iterator<Item = &str>| {
        let all: Vec<String> = all.map(|l| format!("Rina, foto, {l}, 5")).collect();
        p.post("/promise-lines", body(&all.join("\n"), true))
    };
    let read = lines(&mut BESIDE.iter().map(|b| b.0));
    assert_eq!((&read["added"], &read["good"]), (&json!(0), &json!(0)), "{read:#}");
    for (line, (text, choices)) in read["lines"].as_array().unwrap().iter().zip(BESIDE) {
        assert_eq!(line["state"], "amount", "{text}: {line}");
        assert_eq!(amounts(line), choices, "{text}");
        assert_eq!(line["amount"], Value::Null, "{text}");
    }
    let read = lines(&mut PAID.into_iter());
    assert_eq!(read["added"], 0);
    for (line, text) in read["lines"].as_array().unwrap().iter().zip(PAID) {
        assert_eq!(line["state"], "paid", "{text}: {line}");
        assert_eq!(line["problem"], "Is this already paid? Then leave it out.");
    }
    assert_eq!(p.get("/promises")["open"], 0);
    // "Not paid yet", and the amount is asked after it when it does not stand alone.
    let mut said = body("Rina, foto, 1,5jt (lunas), 5\nBudi, foto, 2 x 750rb lunas, 5", true);
    said["owed"] = json!([1, 2]);
    let read = p.post("/promise-lines", said.clone());
    assert_eq!((&read["added"], &read["lines"][0]["what"]), (&json!(1), &json!("foto")));
    assert_eq!(read["lines"][1]["state"], "amount");
    // One of the choices is the answer, and nothing else.
    said["again"] = json!([1]);
    said["text"] = json!("\nBudi, foto, 2 x 750rb lunas, 5");
    for (amount, added) in [(1_400_000, 0), (1_500_000, 1)] {
        said["amounts"] = json!({ "2": amount });
        assert_eq!(p.post("/promise-lines", said.clone())["added"], added);
    }
    assert_eq!(p.get("/promises")["open"], 3_000_000);
}

#[test]
fn an_amount_that_stands_alone_stays_good() {
    let p = program();
    let text: Vec<&str> = ALONE.iter().map(|l| l.0).collect();
    let read = p.post("/promise-lines", body(&text.join("\n"), false));
    for (line, (text, amount)) in read["lines"].as_array().unwrap().iter().zip(ALONE) {
        // The same person, day and amount twice is asked for another reason.
        assert!(matches!(line["state"].as_str(), Some("good" | "same")), "{text}: {line}");
        assert_eq!((&line["amount"], &line["due"]), (&json!(amount), &json!("2027-03-05")), "{text}");
    }
}
