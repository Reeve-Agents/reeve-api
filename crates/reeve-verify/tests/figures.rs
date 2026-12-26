//! One reader for "is there a figure in this text" (T-WF-953, BR-012): every spelling that people
//! use for money, a percent, another currency, an account or a phone, and a web address is found; a
//! small number that is no price is not. Every name and number is invented.

use reeve_verify::figures::{figures_in, has_figure, Kind};

/// The way each text writes its figure, with what the reader must say it is.
const FOUND: &[(&str, Kind)] = &[
    // The spellings of one amount of money.
    ("Rp50.000", Kind::Money),
    ("Rp 50.000", Kind::Money),
    ("Rp50,000", Kind::Money),
    ("Rp. 50.000", Kind::Money),
    ("rp50000", Kind::Money),
    ("50.000", Kind::Money),
    ("50,000", Kind::Money),
    ("50000", Kind::Number),
    ("50rb", Kind::Money),
    ("50 rb", Kind::Money),
    ("50 ribu", Kind::Money),
    ("50ribu", Kind::Money),
    ("5k", Kind::Money),
    ("150k", Kind::Money),
    ("1,5jt", Kind::Money),
    ("1.5jt", Kind::Money),
    ("1,5 juta", Kind::Money),
    ("1 juta 500", Kind::Money),
    ("900 ribu", Kind::Money),
    ("satu setengah juta", Kind::Money),
    ("lima puluh ribu", Kind::Money),
    ("lima belas ribu", Kind::Money),
    ("dua ratus ribu", Kind::Money),
    ("seratus ribu rupiah", Kind::Money),
    ("IDR 50000", Kind::Money),
    ("IDR50.000", Kind::Money),
    ("50.000 rupiah", Kind::Money),
    ("50000 rupiah", Kind::Money),
    ("fifty thousand", Kind::Money),
    ("fifty thousand rupiah", Kind::Money),
    ("one hundred thousand", Kind::Money),
    ("two million", Kind::Money),
    // Other currencies.
    ("$5", Kind::Currency),
    ("$ 5", Kind::Currency),
    ("5 dollars", Kind::Currency),
    ("5 USD", Kind::Currency),
    ("USD 5", Kind::Currency),
    ("€5", Kind::Currency),
    ("5 euro", Kind::Currency),
    ("10 SGD", Kind::Currency),
    ("five dollars", Kind::Money),
    // A percent.
    ("20%", Kind::Percent),
    ("20 %", Kind::Percent),
    ("20 percent", Kind::Percent),
    ("20 persen", Kind::Percent),
    ("2,5%", Kind::Percent),
    // A long row of digits.
    ("1234567890", Kind::Account),
    ("rek 1234567890", Kind::Account),
    ("0812 3456 7890", Kind::Account),
    ("0812-3456-7890", Kind::Account),
    ("+62 812 3456 7890", Kind::Account),
    ("1234 5678 9012 3456", Kind::Account),
    // A web address.
    ("www.pay.example", Kind::Link),
    ("pay.example.com", Kind::Link),
    ("http://pay.example", Kind::Link),
    ("https://pay.example/x", Kind::Link),
    ("bit.ly/x", Kind::Link),
    ("toko.id/promo", Kind::Link),
    ("WWW.TOKO.CO", Kind::Link),
    // Found by the audit of W6 (W6-4R-7, W6-4R-14).
    ("linktr.ee/kos", Kind::Link),
    ("forms.gle/abc", Kind::Link),
    ("toko.asia", Kind::Link),
    ("kos.top/x", Kind::Link),
    ("promo.vip", Kind::Link),
    ("goo.gl/abc", Kind::Link),
    ("lnkd.in/abc", Kind::Link),
    ("gocap", Kind::Money),
    ("goceng", Kind::Money),
    ("ceban", Kind::Money),
    ("5jeti", Kind::Money),
    ("5 jeti", Kind::Money),
    ("RM5", Kind::Currency),
    ("RM 5", Kind::Currency),
    ("5 RM", Kind::Currency),
    ("S$5", Kind::Currency),
    ("5 ringgit", Kind::Currency),
    ("AUD 5", Kind::Currency),
    ("５０００", Kind::Number),
    ("１５０００", Kind::Number),
    ("Ｒｐ５０．０００", Kind::Money),
    ("２０％", Kind::Percent),
    ("１２３４５６７８９０", Kind::Account),
];

/// Texts around the figure: it is found in each.
const AROUND: &[&str] = &[
    "{} ",
    "Halo {{name}}, denda {} kalau telat",
    "kue cuma {} hari ini",
    "Pay {} now.",
    "Total: {}!",
    "({})",
];

/// Texts with no figure: a small number is a room, an hour, a day or a block.
const NONE: &[&str] = &[
    "kamar 12",
    "jam 8",
    "3 hari lagi",
    "blok B2",
    "lantai 3",
    "RT 04 RW 02",
    "pukul 16.30",
    "tanggal 5",
    "jam 9 malam",
    "at 7 in the evening",
    "remind tenants 3 days before",
    "2027-03-08",
    "tahun 2027",
    "Halo {name}, sewa kamar 12 sebesar {amount} jatuh tempo {due_date}.",
    "Pesan ini dibantu AI.",
    "Thank you, see you on Monday.",
    "sampai jumpa hari senin",
    "room B2 at 9:30",
    "5 kamar kosong",
    "versi 2",
    "e.g. a mug",
    "kamar １２",
    "jam ８",
    "Terima kasih.Sampai jumpa",
    "harga rm sudah ok",
    "kami buka pukul ９ pagi",
];

#[test]
fn every_spelling_is_a_figure_and_says_what_it_is() {
    let wrong: Vec<String> = FOUND
        .iter()
        .filter_map(|(said, kind)| {
            let found = figures_in(said);
            (!found.iter().any(|f| f.kind == *kind))
                .then(|| format!("{said}: wanted {kind:?}, got {found:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_figure_is_found_in_the_middle_of_a_sentence_too() {
    let mut texts = 0;
    for (said, _) in FOUND {
        for frame in AROUND {
            let text = frame.replace("{}", said);
            assert!(has_figure(&text), "{text}");
            texts += 1;
        }
    }
    assert!(texts >= 300, "{texts}");
}

#[test]
fn what_is_no_figure_is_not_one() {
    for text in NONE {
        // The places of the program are filled in from what it knows.
        let text = text
            .replace("{name}", "")
            .replace("{amount}", "")
            .replace("{due_date}", "");
        assert!(
            figures_in(&text).is_empty(),
            "{text}: {:?}",
            figures_in(&text)
        );
    }
}

#[test]
fn the_figures_come_in_the_order_they_stand_and_each_place_counts_once() {
    let found = figures_in("Rp50.000 dan www.pay.example, rek 1234567890, diskon 20%");
    let said: Vec<&str> = found.iter().map(|f| f.said.as_str()).collect();
    assert_eq!(said, ["Rp50.000", "www.pay.example", "1234567890", "20%"]);
    assert_eq!(figures_in("Rp 1.500.000").len(), 1);
    assert_eq!(figures_in("$5 atau 5 dollars").len(), 2);
}

#[test]
fn a_figure_in_full_width_is_said_as_the_owner_wrote_it_and_stands_where_it_stood() {
    let text = "Halo, denda １５０００ ya";
    let found = figures_in(text);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].said, "１５０００");
    assert_eq!(&text[found[0].at.clone()], "１５０００");
}
