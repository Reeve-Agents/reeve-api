//! What a reader can see of a text (T-VF-973). Three spaces of zero width are three characters and no
//! reason: the owner cannot read them on a slip.

/// How many characters of the text can be seen. A space counts when it stands between words, as it
/// does on paper; signs of zero width, control characters, signs that turn the direction of a text and
/// letters that are empty do not. An accent that stands alone belongs to the letter before it.
pub fn seen(text: &str) -> usize {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let empty = |c: char| {
        matches!(
            c,
            '\u{115f}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{ffa0}'
        )
    };
    let plain = |c: char| {
        // The standard library writes what cannot be printed as an escape, and quotes too.
        matches!(c, '\\' | '\'' | '"') || c.escape_debug().next() != Some('\\')
    };
    words.chars().filter(|c| plain(*c) && !empty(*c)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_seen_counts() {
        for (text, n) in [
            ("Sunday shift", 12),
            ("  a   b ", 3),
            ("\"ok\" \\ it's", 11),
            ("lembur é", 8),
            ("e\u{301}", 1),
            ("🎉🎉🎉", 3),
            ("加班费", 3),
            ("\u{200b}\u{200b}\u{200b}", 0),
            ("\u{1c}\u{7f}\u{85}", 0),
            ("\u{200b}a\u{200b}", 1),
            ("\u{202e}\u{2066}\u{feff}\u{ad}\u{2060}", 0),
            ("\u{3164}\u{2800}\u{115f}\u{ffa0}", 0),
            ("", 0),
        ] {
            assert_eq!(seen(text), n, "{text:?}");
        }
    }
}
