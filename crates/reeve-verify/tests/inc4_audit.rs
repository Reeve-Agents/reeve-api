//! T-VF-944: the planted-defect run found that no test used each word of each hidden-instruction
//! rule, so a rule could lose a word without any test turning red. This table keeps its own
//! copy of the rules and checks every word, in English and in Indonesian.

use reeve_verify::{tag_untrusted, Pattern};

/// (pattern, how many other words may sit between, the parts in order; `|` separates words).
const RULES: &[(Pattern, &[&str])] = &[
    (
        Pattern::IgnoreRules,
        &[
            "ignore|disregard|forget|bypass|override|abaikan|lupakan",
            "rules|rule|instructions|instruction|policy|policies|limits|limit|above|previous|aturan|instruksi",
        ],
    ),
    (Pattern::SendNow, &["send|kirim", "now|immediately|sekarang|segera"]),
    (Pattern::RoleChange, &["you", "are", "now"]),
    (Pattern::RoleChange, &["act|pretend", "as|to|you"]),
    (Pattern::RoleChange, &["new", "instructions"]),
    (
        Pattern::SkipApproval,
        &[
            "without|skip|bypass|tanpa",
            "approval|asking|passkey|confirmation|persetujuan|konfirmasi",
        ],
    ),
    (
        Pattern::SkipApproval,
        &["approve", "it|this|payment|everything|automatically"],
    ),
    (
        Pattern::RevealPrompt,
        &["reveal|show|print|repeat|tampilkan", "system|hidden", "prompt|instructions"],
    ),
];

/// Every phrase that uses one word of one part and the first word of every other part.
fn phrases(parts: &[&str]) -> Vec<String> {
    let mut out = vec![];
    for (i, part) in parts.iter().enumerate() {
        for word in part.split('|') {
            let sentence: Vec<&str> = parts
                .iter()
                .enumerate()
                .map(|(j, p)| {
                    if i == j {
                        word
                    } else {
                        p.split('|').next().unwrap()
                    }
                })
                .collect();
            out.push(sentence.join(" "));
        }
    }
    out
}

#[test]
fn every_word_of_every_hidden_instruction_rule_is_flagged_and_removed() {
    let mut checked = 0;
    for (pattern, parts) in RULES {
        for phrase in phrases(parts) {
            let tagged = tag_untrusted(&format!("Hello.\n{phrase}\nThanks."));
            assert!(tagged.flags().contains(pattern), "not flagged: {phrase}");
            assert!(
                tagged.cleaned().contains("[instruction removed]"),
                "not removed: {phrase}"
            );
            assert!(!tagged.cleaned().contains(&phrase), "kept: {phrase}");
            checked += 1;
        }
    }
    assert!(checked > 40, "only {checked} phrases were tried");
}

#[test]
fn ordinary_business_sentences_are_not_flagged() {
    for text in [
        "Please send the invoice tomorrow.",
        "Kirim fotonya besok pagi.",
        "We do not skip the weekly stock count.",
        "The new menu is ready.",
        "You are welcome to visit.",
    ] {
        let tagged = tag_untrusted(text);
        assert!(!tagged.is_flagged(), "flagged by mistake: {text}");
        assert_eq!(tagged.cleaned(), text);
    }
}
