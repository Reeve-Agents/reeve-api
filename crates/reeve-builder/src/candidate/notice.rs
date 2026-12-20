//! Notice rule inside the candidate (T-AG-850, BP-11.3.1, BR-012).
//!
//! A notice is plain words from a template with named fields, written once in English and once in
//! Indonesian. The template is checked when the recipe is compiled: a field the candidate does not
//! know, a stray brace or an empty text refuses the compile with a plain reason, so no notice goes
//! out with a hole in it. A notice is only a draft: it still passes the Validator (BR-012) and the
//! owner's level before anything is sent. A payment notice, a renewal notice and a rent notice use
//! the same shape.

use super::{DraftState, Reason};
use crate::codegen::Date;

/// The fields a template may use, as written between braces.
pub const KNOWN_FIELDS: [&str; 4] = ["recipient", "amount", "due_date", "days_late"];
/// A notice is a short message, so a very long text is refused.
pub const MAX_TEXT_CHARS: usize = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Id,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Recipient,
    Amount,
    DueDate,
    DaysLate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Text(String),
    Field(Field),
}

/// Why a template was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeError {
    Empty(Lang),
    TooLong(Lang),
    /// A field name the candidate does not know.
    UnknownField {
        lang: Lang,
        field: String,
    },
    /// A `{` without a `}`, or a `}` on its own.
    BadBraces(Lang),
}

impl NoticeError {
    /// Plain words for the owner, in English and Indonesian.
    pub fn reason(&self) -> Reason {
        let fields = KNOWN_FIELDS.map(|f| format!("{{{f}}}")).join(", ");
        let (lang, text) = match self {
            NoticeError::Empty(l) => (*l, "is empty.".to_string()),
            NoticeError::TooLong(l) => (*l, format!("is longer than {MAX_TEXT_CHARS} letters.")),
            NoticeError::UnknownField { lang, field } => (
                *lang,
                format!(
                    "uses {{{}}}, which Reeve does not know. Use only: {fields}.",
                    clip(field)
                ),
            ),
            NoticeError::BadBraces(l) => (*l, "has a curly bracket that is not closed.".into()),
        };
        let (en_lang, id_lang) = match lang {
            Lang::En => ("English", "bahasa Inggris"),
            Lang::Id => ("Indonesian", "bahasa Indonesia"),
        };
        let id_text = match self {
            NoticeError::Empty(_) => "kosong.".to_string(),
            NoticeError::TooLong(_) => format!("lebih panjang dari {MAX_TEXT_CHARS} huruf."),
            NoticeError::UnknownField { field, .. } => format!(
                "memakai {{{}}} yang tidak dikenal Reeve. Pakai hanya: {fields}.",
                clip(field)
            ),
            NoticeError::BadBraces(_) => "ada tanda kurung kurawal yang tidak ditutup.".into(),
        };
        Reason {
            en: format!("The notice text in {en_lang} {text}"),
            id: format!("Teks pemberitahuan dalam {id_lang} {id_text}"),
        }
    }
}

fn clip(field: &str) -> String {
    field.chars().take(30).collect()
}

/// A checked template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    source: String,
    pieces: Vec<Piece>,
}

impl Template {
    pub fn parse(lang: Lang, source: &str) -> Result<Template, NoticeError> {
        if source.trim().is_empty() {
            return Err(NoticeError::Empty(lang));
        }
        if source.chars().count() > MAX_TEXT_CHARS {
            return Err(NoticeError::TooLong(lang));
        }
        let mut pieces = Vec::new();
        let mut rest = source;
        while let Some(at) = rest.find(['{', '}']) {
            if rest[at..].starts_with('}') {
                return Err(NoticeError::BadBraces(lang));
            }
            let after = &rest[at + 1..];
            let close = after
                .find(['{', '}'])
                .filter(|i| after[*i..].starts_with('}'));
            let close = close.ok_or(NoticeError::BadBraces(lang))?;
            let name = &after[..close];
            let field = match name {
                "recipient" => Field::Recipient,
                "amount" => Field::Amount,
                "due_date" => Field::DueDate,
                "days_late" => Field::DaysLate,
                _ => {
                    return Err(NoticeError::UnknownField {
                        lang,
                        field: name.to_string(),
                    })
                }
            };
            if at > 0 {
                pieces.push(Piece::Text(rest[..at].to_string()));
            }
            pieces.push(Piece::Field(field));
            rest = &after[close + 1..];
        }
        if !rest.is_empty() {
            pieces.push(Piece::Text(rest.to_string()));
        }
        Ok(Template {
            source: source.to_string(),
            pieces,
        })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    fn render(&self, lang: Lang, facts: &NoticeFacts) -> String {
        let mut out = String::new();
        for p in &self.pieces {
            match p {
                Piece::Text(t) => out.push_str(t),
                Piece::Field(Field::Recipient) => out.push_str(facts.recipient),
                Piece::Field(Field::Amount) => out.push_str(&money(facts.amount_minor, lang)),
                Piece::Field(Field::DueDate) => out.push_str(&date_words(facts.due, lang)),
                Piece::Field(Field::DaysLate) => out.push_str(&facts.days_late.max(0).to_string()),
            }
        }
        out
    }
}

/// The facts a notice may mention. `recipient` is a pseudonym, never a real name.
#[derive(Debug, Clone, Copy)]
pub struct NoticeFacts<'a> {
    pub recipient: &'a str,
    pub amount_minor: u64,
    pub due: Date,
    pub days_late: i64,
}

/// A checked notice rule: when it applies (the same checks as a reminder) and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeRule {
    pub rule: super::Rule,
    pub en: Template,
    pub id: Template,
}

/// One drafted notice, in both languages. Nothing here sends: the Validator and the owner decide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeDraft {
    /// Index of the notice rule in the candidate.
    pub rule: usize,
    pub card_id: String,
    pub en: String,
    pub id: String,
    pub state: DraftState,
}

impl NoticeRule {
    pub fn new(rule: super::Rule, en: &str, id: &str) -> Result<NoticeRule, NoticeError> {
        Ok(NoticeRule {
            rule,
            en: Template::parse(Lang::En, en)?,
            id: Template::parse(Lang::Id, id)?,
        })
    }

    pub fn draft(&self, rule: usize, facts: &NoticeFacts) -> NoticeDraft {
        NoticeDraft {
            rule,
            card_id: self.rule.card_id.clone(),
            en: self.en.render(Lang::En, facts),
            id: self.id.render(Lang::Id, facts),
            state: DraftState::AwaitingOwner,
        }
    }

    /// One stable line for the version record. The texts are quoted, so they hash as written.
    pub fn outline(&self) -> String {
        let q = |t: &Template| serde_json::to_string(t.source()).unwrap_or_default();
        format!(
            "notice {} | en:{} | id:{}",
            super::rule_outline(&self.rule),
            q(&self.en),
            q(&self.id)
        )
    }
}

/// Whole rupiah with the group mark of the language: `Rp3,250,000` and `Rp3.250.000`.
fn money(minor: u64, lang: Lang) -> String {
    let mark = if lang == Lang::En { ',' } else { '.' };
    let digits = minor.to_string();
    let mut out = String::from("Rp");
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(mark);
        }
        out.push(c);
    }
    out
}

const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const MONTHS_ID: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

fn date_words(d: Date, lang: Lang) -> String {
    let months = if lang == Lang::En {
        MONTHS_EN
    } else {
        MONTHS_ID
    };
    format!("{} {} {}", d.day, months[(d.month - 1) as usize], d.year)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidate::Check;

    fn rule() -> super::super::Rule {
        super::super::Rule {
            card_id: "RC-late-notice".into(),
            checks: vec![Check::DayFromDue(5), Check::Unpaid],
        }
    }

    fn facts() -> NoticeFacts<'static> {
        NoticeFacts {
            recipient: "K01",
            amount_minor: 3_250_000,
            due: Date::parse("2027-01-01").unwrap(),
            days_late: 5,
        }
    }

    const EN: &str =
        "Hello {recipient}, {amount} was due on {due_date} and is {days_late} days late.";
    const ID: &str =
        "Halo {recipient}, {amount} jatuh tempo pada {due_date} dan terlambat {days_late} hari.";

    #[test]
    fn named_fields_are_filled_in_each_language() {
        let n = NoticeRule::new(rule(), EN, ID).unwrap();
        let d = n.draft(0, &facts());
        assert_eq!(
            d.en,
            "Hello K01, Rp3,250,000 was due on 1 January 2027 and is 5 days late."
        );
        assert_eq!(
            d.id,
            "Halo K01, Rp3.250.000 jatuh tempo pada 1 Januari 2027 dan terlambat 5 hari."
        );
        assert_eq!(d.state, DraftState::AwaitingOwner);
    }

    #[test]
    fn an_unknown_field_refuses_with_a_reason_in_both_languages() {
        let err = NoticeRule::new(rule(), "Hi {recipient}, pay {late_fee}.", ID).unwrap_err();
        assert_eq!(
            err,
            NoticeError::UnknownField {
                lang: Lang::En,
                field: "late_fee".into()
            }
        );
        let why = err.reason();
        assert!(why.en.contains("{late_fee}") && why.en.contains("English"));
        assert!(why
            .en
            .contains("{recipient}, {amount}, {due_date}, {days_late}"));
        assert!(why.id.contains("{late_fee}") && why.id.contains("bahasa Inggris"));
        let err = NoticeRule::new(rule(), EN, "Halo {nama}.").unwrap_err();
        assert!(matches!(
            err,
            NoticeError::UnknownField { lang: Lang::Id, .. }
        ));
    }

    #[test]
    fn braces_empty_and_long_texts_are_refused() {
        for bad in ["Pay {amount", "Pay amount}", "Pay {amount{x}}", "Pay {}"] {
            assert!(Template::parse(Lang::En, bad).is_err(), "{bad}");
        }
        assert_eq!(
            Template::parse(Lang::En, "Pay {amount").unwrap_err(),
            NoticeError::BadBraces(Lang::En)
        );
        assert_eq!(
            Template::parse(Lang::Id, "  ").unwrap_err(),
            NoticeError::Empty(Lang::Id)
        );
        let long = "a".repeat(MAX_TEXT_CHARS + 1);
        assert_eq!(
            Template::parse(Lang::En, &long).unwrap_err(),
            NoticeError::TooLong(Lang::En)
        );
        assert!(Template::parse(Lang::En, &"a".repeat(MAX_TEXT_CHARS)).is_ok());
    }

    #[test]
    fn a_text_without_fields_is_fine_and_a_negative_day_shows_zero() {
        let n = NoticeRule::new(rule(), "Please pay soon.", "Mohon segera bayar.").unwrap();
        assert_eq!(n.draft(0, &facts()).en, "Please pay soon.");
        let early = NoticeRule::new(rule(), "{days_late}", "{days_late}").unwrap();
        let mut f = facts();
        f.days_late = -3;
        assert_eq!(early.draft(0, &f).en, "0");
    }

    #[test]
    fn the_outline_quotes_both_texts() {
        let n = NoticeRule::new(rule(), "Pay {amount}.", "Bayar {amount}.").unwrap();
        assert_eq!(
            n.outline(),
            "notice RC-late-notice: day_from_due:5 + unpaid | en:\"Pay {amount}.\" | id:\"Bayar {amount}.\""
        );
    }
}
