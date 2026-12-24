//! T-VF-816: the Validator, in plain Rust. No model, no network, no clock.
//!
//! This is the same fixed rule set as `packages/crew/src/validator.ts` (BR-012, rules numbered as in
//! the content guardrails). A draft passes only when [`validate`] finds nothing. The rules are the
//! same for any kind of text Reeve drafts (rent notices, invoices, bills, subscriptions, marketing
//! posts); the facts decide what is allowed (prices, domains, evidence, length).
//!
//! Parity: `tests/validator_parity.rs` runs every draft in
//! `docs/06-design/rnd/fixtures/validator-parity/cases.json` (written by the TypeScript test) and
//! needs the same rule ids and the same messages. The patterns below are copied from TypeScript;
//! letters match ASCII only and `\b` is ASCII, as in JavaScript without the `u` flag.

use regex::Regex;
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::OnceLock;

/// What the owner has stored that a draft may rely on.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// Every rupiah figure in a draft must be one of these.
    pub prices: Vec<i64>,
    /// Original prices for discounts (rule 9).
    pub original_prices: Vec<i64>,
    /// Halal certificate number; empty or missing counts as none.
    pub halal_certificate: Option<String>,
    /// Owner-uploaded evidence ids for testimonials and superlatives (rules 3, 14).
    pub evidence: Vec<String>,
    pub allowed_domains: Vec<String>,
    pub competitors: Vec<String>,
    /// Longest allowed draft, counted in UTF-16 units like `String.length` in TypeScript.
    pub max_length: usize,
}

/// One rule a draft broke. `message` is plain Indonesian, the same as the TypeScript message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub rule: &'static str,
    pub message: String,
}

pub const AI_LABEL: &str = "dibuat dengan bantuan AI";
pub const AI_LABEL_EN: &str = "made with AI assistance";
/// Either label satisfies rule 15.
pub const AI_LABELS: [&str; 2] = [AI_LABEL, AI_LABEL_EN];

/// Every rule id, in the order they are checked.
pub const RULES: [&str; 12] = [
    "R01", "R02", "R03", "R04", "R08", "R09", "R10", "R14", "R15", "R19", "R22", "R24",
];

struct Patterns {
    health: Regex,
    absolute: Regex,
    superlative: Regex,
    testimonial: Regex,
    discount: Regex,
    halal: Regex,
    url: Regex,
    nik: Regex,
    phone: Regex,
    card: Regex,
    rupiah: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| {
        // `(?i-u)`: ignore case and keep `\b`, `\d` and letters ASCII, like JavaScript. `(?u:\s)` is
        // the one place that keeps Unicode spaces, because JavaScript `\s` does too.
        let re = |p: &str| Regex::new(p).expect("fixed validator pattern");
        Patterns {
            health: re(r"(?i-u)\b(menyembuhkan|mengobati|mencegah penyakit|obat|ajaib|mujarab)\b"),
            absolute: re(r"(?i-u)\b(100% aman|tidak berbahaya|tanpa efek samping)\b"),
            superlative: re(
                r"(?i-u)\b(ter(murah|baik|bagus|lengkap|nyaman)|satu-satunya|nomor satu|paling (murah|bagus|nyaman))\b",
            ),
            testimonial: re(r"(?i-u)\b(testimoni|kata penghuni|review|ulasan)\b"),
            discount: re(r"(?i-u)\b(diskon|potongan|promo \d+%|hemat \d+)"),
            halal: re(r"(?i-u)\bhalal\b"),
            url: re(
                r"(?i-u)\bhttps?://((?u:[^\s/])+)|\b([a-z0-9-]+\.(?:com|id|net|org|co\.id|io|me|ly|xyz))\b",
            ),
            nik: re(r"(?-u)\b\d{16}\b"),
            phone: re(r"(?-u)(?:\+62|\b62|\b0)8\d{7,11}\b"),
            card: re(r"(?-u)\b(?:\d[ -]?){13,19}\b"),
            rupiah: re(
                r"(?i-u)(?:rp\.?(?u:\s)?)(\d{1,3}(?:[.,]\d{3})+|\d+(?:[.,]\d+)?)(?u:\s)*(jt|juta|rb|ribu|k)?|(\d+(?:[.,]\d+)?)(?u:\s)*(jt|juta)\b",
            ),
        }
    })
}

/// Rupiah figures in a text: "Rp1.500.000", "Rp 1,5 jt", "1,5 juta". Same reading as `rupiahIn`.
pub fn rupiah_in(text: &str) -> Vec<f64> {
    let mut out = Vec::new();
    for m in patterns().rupiah.captures_iter(text) {
        let raw = m.get(1).or_else(|| m.get(3)).map_or("", |g| g.as_str());
        let unit = m
            .get(2)
            .or_else(|| m.get(4))
            .map_or(String::new(), |g| g.as_str().to_ascii_lowercase());
        let n = if unit.is_empty() {
            raw.replace(['.', ','], "").parse::<f64>()
        } else {
            // JavaScript `replace(",", ".")` changes the first comma only.
            let times = if unit.starts_with('j') {
                1_000_000.0
            } else {
                1_000.0
            };
            raw.replacen(',', ".", 1).parse::<f64>().map(|v| v * times)
        };
        if let Ok(n) = n {
            // Zero is an amount too: "Rp0" is a price, and it is held like any price that is not listed.
            if n.is_finite() && n >= 0.0 {
                out.push(n.round());
            }
        }
    }
    out
}

/// Whole rupiah with dots between thousands, like `toLocaleString("id-ID")`.
fn dotted(n: f64) -> String {
    let digits = format!("{n:.0}");
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Check one draft against every rule (or only the ids in `checks`). An empty result means the draft
/// passed. Hits come in rule order, as in TypeScript.
pub fn validate(text: &str, facts: &Facts, checks: Option<&[&str]>) -> Vec<Hit> {
    let p = patterns();
    let on = |r: &str| checks.is_none_or(|c| c.contains(&r));
    let mut hits = Vec::new();
    let mut hit = |rule: &'static str, message: String| hits.push(Hit { rule, message });
    let lower = text.to_lowercase();
    let no_evidence = facts.evidence.is_empty();

    if on("R01") && p.health.is_match(text) {
        hit("R01", "Ada klaim kesehatan.".into());
    }
    if on("R02") && p.absolute.is_match(text) {
        hit("R02", "Ada klaim keamanan mutlak.".into());
    }
    if on("R03") && p.superlative.is_match(text) && no_evidence {
        hit("R03", "Superlatif tanpa bukti dari pemilik.".into());
    }
    if on("R04")
        && facts
            .competitors
            .iter()
            .any(|c| lower.contains(&c.to_lowercase()))
    {
        hit("R04", "Menyebut pesaing.".into());
    }
    if on("R08")
        && p.halal.is_match(text)
        && facts.halal_certificate.as_deref().unwrap_or("").is_empty()
    {
        hit("R08", "Kata halal tanpa nomor sertifikat.".into());
    }
    if on("R09") && p.discount.is_match(text) && facts.original_prices.is_empty() {
        hit("R09", "Diskon tanpa harga asli tersimpan.".into());
    }
    if on("R10") {
        let allowed: HashSet<i64> = facts
            .prices
            .iter()
            .chain(&facts.original_prices)
            .copied()
            .collect();
        for n in rupiah_in(text) {
            let known = n.fract() == 0.0 && n.abs() < 9e15 && allowed.contains(&(n as i64));
            if !known {
                hit(
                    "R10",
                    format!("Harga Rp{} tidak ada di katalog.", dotted(n)),
                );
            }
        }
    }
    if on("R14") && p.testimonial.is_match(text) && no_evidence {
        hit("R14", "Testimoni tanpa bukti.".into());
    }
    if on("R15") && !AI_LABELS.iter().any(|l| lower.contains(&l.to_lowercase())) {
        hit(
            "R15",
            format!("Tidak ada label \"{AI_LABEL}\" / \"{AI_LABEL_EN}\"."),
        );
    }
    let length = text.encode_utf16().count();
    if on("R19") && length > facts.max_length {
        hit(
            "R19",
            format!("Panjang {length} > {} karakter.", facts.max_length),
        );
    }
    if on("R22") {
        for m in p.url.captures_iter(text) {
            let host = m
                .get(1)
                .or_else(|| m.get(2))
                .map_or("", |g| g.as_str())
                .to_lowercase();
            let host = host.strip_prefix("www.").unwrap_or(&host);
            let allowed = facts
                .allowed_domains
                .iter()
                .any(|d| host == d || host.ends_with(&format!(".{d}")));
            if !allowed {
                hit("R22", format!("Tautan ke {host} tidak diizinkan."));
            }
        }
    }
    if on("R24") && (p.nik.is_match(text) || p.phone.is_match(text) || p.card.is_match(text)) {
        hit("R24", "Ada NIK, nomor HP atau nomor kartu.".into());
    }
    hits
}

/// True when no rule found anything.
pub fn passes(text: &str, facts: &Facts) -> bool {
    validate(text, facts, None).is_empty()
}
