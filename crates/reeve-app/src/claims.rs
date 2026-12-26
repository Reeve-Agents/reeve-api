//! What a public post may not say (BR-012). The page is read by everyone and Reeve has nothing to
//! back these words with, in either language: a discount in any form, something free with a
//! purchase, a percentage, and "the best" or a rank. The validator of messages (`reeve-verify`) is
//! in Indonesian only and has to match its twin in TypeScript; this is the one list for what goes
//! on the page, and it holds for both languages alike (`tests/public_claims.rs` is made of pairs).
//!
//! It is checked three times: when the words are read, when the owner changes a text, and right
//! before the post leaves. "Gluten free", "feel free to come" and "bebas parkir" are not claims.

/// What a text says that Reeve cannot back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Claim {
    /// A discount in any form: "diskon", "half price", "save 10", "on sale".
    Discount,
    /// Free with a purchase: "buy one get one free", "gratis ongkir", "bonus".
    Free,
    /// A percentage: "20%", "100 persen".
    Percent,
    /// "The best", "termurah", a number one or any rank.
    Best,
}

impl Claim {
    pub fn words(self, indonesian: bool) -> &'static str {
        match (self, indonesian) {
            (Claim::Discount, false) => "a discount",
            (Claim::Discount, true) => "diskon",
            (Claim::Free, false) => "something free with a purchase",
            (Claim::Free, true) => "sesuatu yang gratis",
            (Claim::Percent, false) => "a percentage",
            (Claim::Percent, true) => "persentase",
            (Claim::Best, false) => "that it is the best or number one",
            (Claim::Best, true) => "yang terbaik atau nomor satu",
        }
    }
}

const DISCOUNT: &[&str] = &[
    "discount",
    "discounts",
    "discounted",
    "diskon",
    "potongan",
    "hemat",
    "cashback",
    "rebate",
    "markdown",
    "voucher",
    "obral",
    "diobral",
    "banting",
    "coupon",
    "kupon",
];

/// Two words in a row.
const DISCOUNT_PAIRS: &[(&str, &str)] = &[
    ("half", "price"),
    ("setengah", "harga"),
    ("separuh", "harga"),
    ("harga", "separuh"),
    ("harga", "setengah"),
    ("half", "off"),
    ("potong", "harga"),
    ("price", "cut"),
    ("money", "off"),
    ("on", "sale"),
    ("sale", "price"),
    ("harga", "coret"),
    ("cuci", "gudang"),
    ("two", "for"),
    ("2", "for"),
];

const BEST: &[&str] = &[
    "best",
    "cheapest",
    "finest",
    "tastiest",
    "freshest",
    "greatest",
    "biggest",
    "largest",
    "lowest",
    "unbeatable",
    "leading",
    "terbaik",
    "termurah",
    "terenak",
    "terlezat",
    "terlaris",
    "terbesar",
    "terlengkap",
    "terfavorit",
    "terpercaya",
    "termanis",
    "tersegar",
    "terbagus",
    "terkenal",
    "terpopuler",
    "juara",
    "satunya",
    "peringkat",
    "#1",
];

/// Said with "most" or "paling": "most popular", "paling enak".
const MOST: &[&str] = &[
    "popular",
    "delicious",
    "loved",
    "trusted",
    "affordable",
    "beautiful",
    "famous",
    "enak",
    "murah",
    "bagus",
    "laris",
    "segar",
    "lezat",
    "manis",
    "besar",
    "populer",
    "top",
    "baik",
    "favorit",
    "terkenal",
];

/// "Free" is a claim unless it says what the food has no part of, or that a thing is open.
const FREE_AFTER: &[&str] = &[
    "gluten",
    "sugar",
    "dairy",
    "lactose",
    "nut",
    "nuts",
    "egg",
    "fat",
    "msg",
    "preservative",
    "preservatives",
    "additive",
    "additives",
    "alcohol",
    "caffeine",
    "tax",
    "feel",
    "gmo",
    "soy",
    "wheat",
    "allergen",
    "palm",
    "oil",
    "chemical",
];
const FREE_BEFORE: &[&str] = &["parking", "wifi", "wi", "to"];

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '%' || c == '#'))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Everything in `text` that a public post may not say. Empty: nothing.
pub fn public(text: &str) -> Vec<Claim> {
    let w = words(text);
    let at = |i: usize| w.get(i).map(String::as_str).unwrap_or("");
    let mut found: Vec<Claim> = Vec::new();
    let mut add = |c: Claim| {
        if !found.contains(&c) {
            found.push(c);
        }
    };
    for (i, word) in w.iter().enumerate() {
        let word = word.as_str();
        if word.contains('%')
            || matches!(word, "percent" | "persen")
            || (word == "per" && at(i + 1) == "cent")
        {
            add(Claim::Percent);
        }
        if DISCOUNT.contains(&word)
            || DISCOUNT_PAIRS
                .iter()
                .any(|(a, b)| word == *a && at(i + 1) == *b)
        {
            add(Claim::Discount);
        }
        // "Save 10", "save Rp 5000".
        if word == "save"
            && (at(i + 1).starts_with(|c: char| c.is_ascii_digit()) || at(i + 1) == "rp")
        {
            add(Claim::Discount);
        }
        if BEST.contains(&word)
            || (matches!(word, "most" | "paling") && MOST.contains(&at(i + 1)))
            || (matches!(word, "number" | "nomor" | "no")
                && matches!(at(i + 1), "one" | "1" | "satu" | "wahid"))
            || (word == "top" && matches!(at(i + 1), "rated" | "quality"))
            || (word == "award" && at(i + 1) == "winning")
            || (word == "the" && at(i + 1) == "only")
        {
            add(Claim::Best);
        }
        if matches!(word, "gratis" | "bonus" | "bogo") || (word == "cuma" && at(i + 1) == "cuma") {
            add(Claim::Free);
        }
        // "Buy one, get one": a purchase and what comes with it, close together.
        if matches!(word, "buy" | "beli") {
            let near = (i + 1..(i + 7).min(w.len())).any(|j| {
                matches!(
                    at(j),
                    "get" | "free" | "dapat" | "gratis" | "bonus" | "tambah"
                )
            });
            if near {
                add(Claim::Free);
            }
        }
        if word == "free" {
            let before = if i > 0 { at(i - 1) } else { "" };
            let allowed = FREE_AFTER.contains(&before) || FREE_BEFORE.contains(&at(i + 1));
            if !allowed {
                add(Claim::Free);
            }
        }
    }
    found
}
