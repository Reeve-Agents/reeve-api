//! Deterministic gap ranking (T-AG-803, BP-11.1.2.1, F-AG-03, BR-004).
//!
//! Given the owner's words, list which of the five things a rule needs are still missing and
//! order the list by business impact. Same text in, same list out. No model is involved:
//! detection is word matching only, so a gap is never guessed.

pub mod coordinator;
pub mod rounds;

/// One thing a rule needs before it can be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// When or how often the action happens, for example "3 days before the due date".
    When,
    /// Who the action is about, for example customers, tenants or subscribers.
    Who,
    /// How an amount is decided, for example "Rp1,500,000" or "2 percent".
    AmountRule,
    /// How we know the job is finished, for example "stop once paid".
    DoneCriteria,
    /// Optional wording style, for example "friendly". Never blocks a build.
    Tone,
}

impl Field {
    /// Business impact from 0 to 100. A wrong or missing timing costs the most because a
    /// message sent at the wrong moment cannot be taken back; tone only changes wording.
    pub fn impact(self) -> u8 {
        match self {
            Field::When => 90,
            Field::Who => 80,
            Field::AmountRule => 70,
            Field::DoneCriteria => 60,
            Field::Tone => 10,
        }
    }

    /// Plain question to show the owner (no technical words).
    pub fn question(self) -> &'static str {
        match self {
            Field::When => "When should this happen, or how often?",
            Field::Who => "Who is this for?",
            Field::AmountRule => "How should the amount be decided?",
            Field::DoneCriteria => "How do we know the job is finished?",
            Field::Tone => "Should the wording sound friendly, formal or firm?",
        }
    }

    fn all() -> [Field; 5] {
        [
            Field::When,
            Field::Who,
            Field::AmountRule,
            Field::DoneCriteria,
            Field::Tone,
        ]
    }
}

/// A missing field with its rank data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
    pub field: Field,
    pub impact: u8,
    pub question: &'static str,
    /// True when the build can go ahead without an answer (tone only).
    pub optional: bool,
}

/// Lower-case words; `%` becomes the word `percent`; everything else that is not a letter or
/// digit separates words. Returned padded with spaces so phrases match on whole words.
fn normalize(text: &str) -> String {
    let mut out = String::from(" ");
    for ch in text.chars() {
        match ch {
            '%' => out.push_str(" percent "),
            c if c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ => out.push(' '),
        }
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    format!(" {} ", words.join(" "))
}

fn has_any(norm: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| norm.contains(&format!(" {p} ")))
}

fn is_number(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c.is_ascii_digit())
}

fn has_when(norm: &str, words: &[&str]) -> bool {
    const UNITS: [&str; 8] = [
        "day", "days", "hour", "hours", "week", "weeks", "minute", "minutes",
    ];
    let counted = words
        .windows(2)
        .any(|w| is_number(w[0]) && UNITS.contains(&w[1]));
    let clock = words.windows(2).any(|w| w[0] == "at" && is_number(w[1]));
    counted
        || clock
        || has_any(
            norm,
            &[
                "every",
                "daily",
                "weekly",
                "monthly",
                "yearly",
                "hourly",
                "each day",
                "each week",
                "each month",
                "morning",
                "evening",
                "tonight",
                "tomorrow",
                "immediately",
                "right away",
                "on the first",
                "on the 1st",
                "at once",
            ],
        )
}

fn has_amount_rule(norm: &str, words: &[&str]) -> bool {
    let money_word = words.iter().any(|w| {
        w.strip_prefix("rp").is_some_and(is_number) || w.strip_prefix("usd").is_some_and(is_number)
    });
    let marked_number = words.windows(2).any(|w| {
        (is_number(w[0]) && ["percent", "rupiah", "idr", "usd", "dollars"].contains(&w[1]))
            || (["rp", "idr", "usd"].contains(&w[0]) && is_number(w[1]))
    });
    money_word
        || marked_number
        || has_any(
            norm,
            &[
                "amount",
                "balance",
                "fee",
                "price",
                "total",
                "cost",
                "owed",
                "outstanding",
                "full amount",
                "flat rate",
            ],
        )
}

/// Everything missing from `request`, highest business impact first.
/// Deterministic: no clock, no randomness, no model.
pub fn rank_gaps(request: &str) -> Vec<Gap> {
    let norm = normalize(request);
    let words: Vec<&str> = norm.split_whitespace().collect();
    let who = has_any(
        &norm,
        &[
            "tenant",
            "tenants",
            "customer",
            "customers",
            "client",
            "clients",
            "subscriber",
            "subscribers",
            "member",
            "members",
            "supplier",
            "suppliers",
            "vendor",
            "vendors",
            "staff",
            "team",
            "everyone",
            "guest",
            "guests",
            "student",
            "students",
            "patient",
            "patients",
            "buyer",
            "buyers",
            "follower",
            "followers",
            "reader",
            "readers",
            "people",
            "users",
            "user",
            "contact",
            "contacts",
        ],
    );
    let done = has_any(
        &norm,
        &[
            "until",
            "once",
            "stop",
            "stops",
            "finished",
            "complete",
            "completed",
            "marked",
            "confirmed",
            "paid in full",
            "as soon as",
            "when paid",
            "after paid",
        ],
    );
    let tone = has_any(
        &norm,
        &[
            "polite",
            "friendly",
            "formal",
            "casual",
            "warm",
            "firm",
            "gentle",
            "professional",
            "tone",
            "cheerful",
            "respectful",
            "kind",
            "strict",
            "politely",
            "firmly",
            "kindly",
            "warmly",
            "gently",
        ],
    );
    let present = |f: Field| match f {
        Field::When => has_when(&norm, &words),
        Field::Who => who,
        Field::AmountRule => has_amount_rule(&norm, &words),
        Field::DoneCriteria => done,
        Field::Tone => tone,
    };
    let mut gaps: Vec<Gap> = Field::all()
        .into_iter()
        .filter(|f| !present(*f))
        .map(|f| Gap {
            field: f,
            impact: f.impact(),
            question: f.question(),
            optional: f == Field::Tone,
        })
        .collect();
    gaps.sort_by_key(|g| std::cmp::Reverse(g.impact));
    gaps
}

/// Just the field order, handy for tests and logs.
pub fn gap_fields(request: &str) -> Vec<Field> {
    rank_gaps(request).into_iter().map(|g| g.field).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Field::*;

    /// Six partial prompts across different businesses, each with its exact expected gap list.
    const CASES: [(&str, &[Field]); 6] = [
        // Rent: audience and timing missing apart from amount, done and tone.
        (
            "Remind tenants to pay rent",
            &[When, AmountRule, DoneCriteria, Tone],
        ),
        // Invoices: timing, amount and done missing.
        (
            "Chase customers about invoices politely",
            &[When, AmountRule, DoneCriteria],
        ),
        // Subscriptions: only the audience and done criteria are given partly.
        (
            "Warn subscribers 3 days before renewal",
            &[AmountRule, DoneCriteria, Tone],
        ),
        // Posts: no audience, amount or done rule; has timing and tone.
        (
            "Publish a friendly post every Monday morning",
            &[Who, AmountRule, DoneCriteria],
        ),
        // Stock alert: nothing about who or when.
        (
            "Tell the team when stock is low, stop once restocked",
            &[When, AmountRule, Tone],
        ),
        // Nothing useful at all: everything missing, ranked by impact.
        ("Handle it", &[When, Who, AmountRule, DoneCriteria, Tone]),
    ];

    #[test]
    fn six_partial_prompts_give_the_exact_ranked_gap_list() {
        for (prompt, expected) in CASES {
            assert_eq!(gap_fields(prompt), expected.to_vec(), "prompt: {prompt}");
        }
    }

    #[test]
    fn missing_send_timing_ranks_ahead_of_optional_tone() {
        let gaps = rank_gaps("Remind tenants of rent");
        let when = gaps.iter().position(|g| g.field == When).unwrap();
        let tone = gaps.iter().position(|g| g.field == Tone).unwrap();
        assert!(when < tone);
        assert!(gaps[tone].optional && !gaps[when].optional);
        assert!(When.impact() > Tone.impact());
    }

    #[test]
    fn same_text_always_gives_the_same_list() {
        for (prompt, _) in CASES {
            assert_eq!(rank_gaps(prompt), rank_gaps(prompt));
        }
    }

    #[test]
    fn list_is_sorted_by_impact_with_no_ties() {
        let gaps = rank_gaps("Handle it");
        assert!(gaps.windows(2).all(|w| w[0].impact > w[1].impact));
    }

    #[test]
    fn a_complete_request_has_no_gaps() {
        let full = "Every month, 3 days before the due date, send a friendly reminder to \
                    customers who owe Rp250000, and stop once paid";
        assert!(rank_gaps(full).is_empty());
    }

    #[test]
    fn case_and_punctuation_do_not_change_the_answer() {
        assert_eq!(
            gap_fields("SEND   a REMINDER!!! to customers... 3 days before due, Rp1500000?"),
            gap_fields("send a reminder to customers 3 days before due rp1500000"),
        );
        assert!(!gap_fields("charge 2% every week to members").contains(&AmountRule));
    }
}
