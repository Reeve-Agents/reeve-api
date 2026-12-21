//! T-VF-810: the audit verdict in the owner's words.
//!
//! The owner reads one plain sentence per problem, and each sentence names the business risk (a wrong
//! price, a message to the wrong person, a leaked secret). Rule ids, error text, stack traces and
//! hashes never reach the owner: a finding is a [`Risk`], and a [`Risk`] can only produce text from
//! the fixed table below. Anything this module does not know becomes [`Risk::Unexplained`] and the
//! original text is dropped, not echoed.
//!
//! The pass line only ever uses real counts: "Checked by a separate checker: 24 of 24 test mistakes
//! caught". Fewer caught than planted is a fail, whatever the flag says. Scoring itself is in
//! [`crate::score`]; this module only words a result that exists.
//!
//! The same sentences fit a rent reminder, an invoice, a bill, a subscription notice or a post.

use std::collections::HashSet;

/// A business risk the owner can understand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Risk {
    // The twelve fixed draft rules (Validator).
    HealthClaim,
    AbsoluteSafetyClaim,
    UnprovenBest,
    NamesCompetitor,
    HalalWithoutCertificate,
    DiscountWithoutOriginalPrice,
    UnknownPrice,
    UnprovenReview,
    MissingAiLabel,
    TooLong,
    UnapprovedLink,
    PersonalData,
    // The classes of planted test mistakes (Auditor).
    WrongDateOrLimit,
    WrongDecision,
    BrokenPolicy,
    WrongConnection,
    WrongWording,
    WrongTiming,
    MissingStep,
    WrongAmount,
    UnsafeSend,
    /// A check failed and Reeve cannot explain it in plain words yet.
    Unexplained,
}

impl Risk {
    /// Every risk, so a test can scan every sentence.
    pub const ALL: [Risk; 22] = [
        Risk::HealthClaim,
        Risk::AbsoluteSafetyClaim,
        Risk::UnprovenBest,
        Risk::NamesCompetitor,
        Risk::HalalWithoutCertificate,
        Risk::DiscountWithoutOriginalPrice,
        Risk::UnknownPrice,
        Risk::UnprovenReview,
        Risk::MissingAiLabel,
        Risk::TooLong,
        Risk::UnapprovedLink,
        Risk::PersonalData,
        Risk::WrongDateOrLimit,
        Risk::WrongDecision,
        Risk::BrokenPolicy,
        Risk::WrongConnection,
        Risk::WrongWording,
        Risk::WrongTiming,
        Risk::MissingStep,
        Risk::WrongAmount,
        Risk::UnsafeSend,
        Risk::Unexplained,
    ];

    /// The risk behind a Validator rule id such as `R10`. Unknown ids give `None`.
    pub fn from_rule(rule: &str) -> Option<Risk> {
        Some(match rule {
            "R01" => Risk::HealthClaim,
            "R02" => Risk::AbsoluteSafetyClaim,
            "R03" => Risk::UnprovenBest,
            "R04" => Risk::NamesCompetitor,
            "R08" => Risk::HalalWithoutCertificate,
            "R09" => Risk::DiscountWithoutOriginalPrice,
            "R10" => Risk::UnknownPrice,
            "R14" => Risk::UnprovenReview,
            "R15" => Risk::MissingAiLabel,
            "R19" => Risk::TooLong,
            "R22" => Risk::UnapprovedLink,
            "R24" => Risk::PersonalData,
            _ => return None,
        })
    }

    /// The risk behind a class of planted test mistake (`boundary`, `logic`, `policy`, `wiring`,
    /// `wording`, `schedule`, `missing`, `formula`, `safety`). Unknown words give `None`.
    pub fn from_class(class: &str) -> Option<Risk> {
        Some(match class {
            "boundary" => Risk::WrongDateOrLimit,
            "logic" => Risk::WrongDecision,
            "policy" => Risk::BrokenPolicy,
            "wiring" => Risk::WrongConnection,
            "wording" => Risk::WrongWording,
            "schedule" => Risk::WrongTiming,
            "missing" => Risk::MissingStep,
            "formula" => Risk::WrongAmount,
            "safety" => Risk::UnsafeSend,
            _ => return None,
        })
    }

    /// One plain English sentence naming the business risk.
    pub fn english(self) -> &'static str {
        match self {
            Risk::HealthClaim => "A message could promise a health benefit that you cannot prove.",
            Risk::AbsoluteSafetyClaim => {
                "A message could promise that something is completely safe."
            }
            Risk::UnprovenBest => {
                "A message could say you are the best or the cheapest with no proof."
            }
            Risk::NamesCompetitor => "A message could name a competitor.",
            Risk::HalalWithoutCertificate => {
                "A message could say halal with no certificate on file."
            }
            Risk::DiscountWithoutOriginalPrice => {
                "A message could offer a discount with no original price on file."
            }
            Risk::UnknownPrice => "A message could show a price that is not in your price list.",
            Risk::UnprovenReview => "A message could quote a customer review with no proof.",
            Risk::MissingAiLabel => "A message could go out without saying it was made with AI.",
            Risk::TooLong => "A message could be longer than your limit.",
            Risk::UnapprovedLink => "A message could link to a website you have not approved.",
            Risk::PersonalData => "A message could show someone's ID, phone or card number.",
            Risk::WrongDateOrLimit => {
                "A reminder could go out on the wrong day or at the edge of a limit."
            }
            Risk::WrongDecision => "Reeve could take the wrong decision for a customer.",
            Risk::BrokenPolicy => "Reeve could break one of your rules.",
            Risk::WrongConnection => {
                "Reeve could pick up the wrong information or send to the wrong person."
            }
            Risk::WrongWording => "A message could be worded in a way you did not approve.",
            Risk::WrongTiming => "A message could go out at the wrong time.",
            Risk::MissingStep => "Reeve could skip a step you asked for.",
            Risk::WrongAmount => "Reeve could work out the wrong amount.",
            Risk::UnsafeSend => "Reeve could send something it should keep private.",
            Risk::Unexplained => "A check failed and Reeve cannot explain why in plain words yet.",
        }
    }

    /// The same sentence in Indonesian.
    pub fn indonesian(self) -> &'static str {
        match self {
            Risk::HealthClaim => {
                "Pesan bisa menjanjikan manfaat kesehatan yang tidak bisa Anda buktikan."
            }
            Risk::AbsoluteSafetyClaim => "Pesan bisa menjanjikan sesuatu pasti aman.",
            Risk::UnprovenBest => {
                "Pesan bisa menyebut Anda yang terbaik atau termurah tanpa bukti."
            }
            Risk::NamesCompetitor => "Pesan bisa menyebut nama pesaing.",
            Risk::HalalWithoutCertificate => {
                "Pesan bisa menyebut halal tanpa sertifikat yang tersimpan."
            }
            Risk::DiscountWithoutOriginalPrice => {
                "Pesan bisa menawarkan diskon tanpa harga asli yang tersimpan."
            }
            Risk::UnknownPrice => {
                "Pesan bisa menampilkan harga yang tidak ada di daftar harga Anda."
            }
            Risk::UnprovenReview => "Pesan bisa mengutip ulasan pelanggan tanpa bukti.",
            Risk::MissingAiLabel => {
                "Pesan bisa terkirim tanpa keterangan bahwa dibuat dengan bantuan AI."
            }
            Risk::TooLong => "Pesan bisa lebih panjang dari batas Anda.",
            Risk::UnapprovedLink => "Pesan bisa memuat tautan ke situs yang belum Anda setujui.",
            Risk::PersonalData => {
                "Pesan bisa menampilkan NIK, nomor HP atau nomor kartu seseorang."
            }
            Risk::WrongDateOrLimit => {
                "Pengingat bisa terkirim di hari yang salah atau tepat di batas aturan."
            }
            Risk::WrongDecision => {
                "Reeve bisa mengambil keputusan yang salah untuk seorang pelanggan."
            }
            Risk::BrokenPolicy => "Reeve bisa melanggar salah satu aturan Anda.",
            Risk::WrongConnection => {
                "Reeve bisa mengambil data yang salah atau mengirim ke orang yang salah."
            }
            Risk::WrongWording => "Pesan bisa memakai kata-kata yang belum Anda setujui.",
            Risk::WrongTiming => "Pesan bisa terkirim di waktu yang salah.",
            Risk::MissingStep => "Reeve bisa melewatkan langkah yang Anda minta.",
            Risk::WrongAmount => "Reeve bisa menghitung jumlah yang salah.",
            Risk::UnsafeSend => "Reeve bisa mengirim sesuatu yang seharusnya tetap rahasia.",
            Risk::Unexplained => {
                "Satu pengecekan gagal dan Reeve belum bisa menjelaskannya dengan kata sederhana."
            }
        }
    }
}

use serde::{Deserialize, Serialize};

/// The language of the owner-facing lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lang {
    English,
    Indonesian,
}

/// Turn any raw failure text (an error, a stack trace, a rule id) into a risk. The text is only
/// matched, never copied: the result is a fixed [`Risk`].
pub fn risk_from_raw(raw: &str) -> Risk {
    let word = raw.trim();
    Risk::from_rule(word)
        .or_else(|| Risk::from_class(&word.to_lowercase()))
        .unwrap_or(Risk::Unexplained)
}

/// What the separate checker found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditSummary {
    /// Test mistakes the checker planted.
    pub planted: u32,
    /// Planted mistakes the tests noticed.
    pub caught: u32,
    /// The risks of the mistakes that were missed, and of any real problem found.
    pub problems: Vec<Risk>,
}

impl AuditSummary {
    /// A pass needs at least one planted mistake and every one caught, with no problem left.
    pub fn passed(&self) -> bool {
        self.planted > 0 && self.caught == self.planted && self.problems.is_empty()
    }
}

/// The lines the owner reads: one line for the result, then one sentence per different problem.
///
/// A pass is a single line with the real counts. A fail starts with the same counts and lists each
/// business risk once, in the order found. With nothing planted there is nothing to report as
/// checked, and the line says so.
pub fn owner_lines(summary: &AuditSummary, lang: Lang) -> Vec<String> {
    let (planted, caught) = (summary.planted, summary.caught.min(summary.planted));
    if planted == 0 {
        return vec![match lang {
            Lang::English => "Not checked yet by a separate checker.".to_string(),
            Lang::Indonesian => "Belum diperiksa oleh pemeriksa terpisah.".to_string(),
        }];
    }
    let counts = match lang {
        Lang::English => {
            format!("Checked by a separate checker: {caught} of {planted} test mistakes caught")
        }
        Lang::Indonesian => {
            format!("Diperiksa oleh pemeriksa terpisah: {caught} dari {planted} kesalahan uji tertangkap")
        }
    };
    if summary.passed() {
        return vec![counts];
    }
    let mut lines = vec![format!("{counts}.")];
    let mut seen = HashSet::new();
    for risk in &summary.problems {
        if seen.insert(*risk) {
            lines.push(match lang {
                Lang::English => risk.english().to_string(),
                Lang::Indonesian => risk.indonesian().to_string(),
            });
        }
    }
    if summary.problems.is_empty() {
        // Some mistakes were missed but no risk is named: say so rather than leave a bare number.
        lines.push(
            match lang {
                Lang::English => Risk::Unexplained.english(),
                Lang::Indonesian => Risk::Unexplained.indonesian(),
            }
            .to_string(),
        );
    }
    lines
}

/// Technical words that must not appear in an owner-facing line. Returns the first one found.
///
/// It looks for stack-trace and code words, rule ids such as `R10`, snake_case or `::` names, file
/// names, hex strings of 16 or more characters and `0x` numbers. Plain business words pass.
pub fn jargon_in(line: &str) -> Option<String> {
    use regex::Regex;
    use std::sync::OnceLock;
    static P: OnceLock<Vec<(&str, Regex)>> = OnceLock::new();
    let patterns = P.get_or_init(|| {
        let re = |p: &str| Regex::new(p).expect("fixed jargon pattern");
        vec![
            ("rule id", re(r"\bR\d{2}\b")),
            ("path or module", re(r"::|[A-Za-z0-9_]+\.(rs|ts|js|json|toml)\b|/src/")),
            ("snake_case name", re(r"\b[a-z]+_[a-z_0-9]+\b")),
            ("camelCase name", re(r"\b[a-z]+[A-Z][A-Za-z]+\b")),
            ("long hex", re(r"\b[0-9a-fA-F]{16,}\b")),
            ("hex number", re(r"\b0x[0-9a-fA-F]+\b")),
            (
                "error word",
                re(r"(?i)\b(stack ?trace|traceback|panicked|backtrace|exception|null pointer|segfault|unwrap|errno|sha-?256|json|regex|http \d{3}|status code)\b"),
            ),
            ("line reference", re(r"\bat line \d+|:\d+:\d+")),
        ]
    });
    patterns
        .iter()
        .find(|(_, r)| r.is_match(line))
        .map(|(name, _)| (*name).to_string())
}
