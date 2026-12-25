//! T-PL-969: finding a person's name, number and email in a text, and taking them out. Only whole
//! words are taken, never a piece of a longer word, and never the name of somebody else that holds
//! the name: "Sari Contoh" is taken out of "Sari Contoh paid" and not out of "Sari Contoh Dua".
//! Only the full name, the number and the email: the first name alone is not looked for.

/// What is looked for in a text, and what it is changed to.
#[derive(Debug, Clone, Default)]
pub struct Who {
    /// The full name.
    pub name: String,
    /// Numbers, as their digits with the country as `0` ([`digits_of`]).
    pub numbers: Vec<String>,
    /// Emails, in small letters.
    pub emails: Vec<String>,
    /// Names of other people that hold the full name as words: they stay as they are.
    pub protect: Vec<String>,
}

impl Who {
    /// The text with their name, numbers and emails changed to `with`.
    pub fn clean(&self, text: &str, with: &str) -> String {
        let mut text = if self.name.trim().is_empty() {
            text.to_string()
        } else {
            replace_name(text, &self.name, &self.protect, with)
        };
        for email in &self.emails {
            text = replace_email(&text, email, with);
        }
        for number in &self.numbers {
            text = replace_number(&text, number, with);
        }
        text
    }

    /// Whether the text holds their name, a number or an email.
    pub fn is_in(&self, text: &str) -> bool {
        self.clean(text, "\u{1}") != text
    }
}

/// Digits of a phone number with the country as `0`: `+6281200000011` and `081200000011` match.
pub fn digits_of(s: &str) -> String {
    let digits: String = s.chars().filter(char::is_ascii_digit).collect();
    match digits.strip_prefix("62") {
        Some(rest) => format!("0{rest}"),
        None => digits,
    }
}

fn lower(c: char) -> char {
    let mut all = c.to_lowercase();
    match (all.next(), all.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

/// The words of a name: separated by any white space.
fn words_of(name: &str) -> Vec<Vec<char>> {
    name.split_whitespace()
        .map(|w| w.chars().map(lower).collect())
        .collect()
}

/// Where the name `words` stands at `i`, as whole words: the end of it.
fn name_at(chars: &[char], i: usize, words: &[Vec<char>]) -> Option<usize> {
    if i > 0 && chars[i - 1].is_alphanumeric() {
        return None;
    }
    let mut at = i;
    for (n, word) in words.iter().enumerate() {
        if n > 0 {
            let start = at;
            while at < chars.len() && chars[at].is_whitespace() {
                at += 1;
            }
            if at == start {
                return None;
            }
        }
        for c in word {
            if at >= chars.len() || lower(chars[at]) != *c {
                return None;
            }
            at += 1;
        }
    }
    (at >= chars.len() || !chars[at].is_alphanumeric()).then_some(at)
}

/// Their full name taken out as whole words, any case; what holds it in `protect` stays.
pub fn replace_name(text: &str, name: &str, protect: &[String], with: &str) -> String {
    let mine = words_of(name);
    if mine.is_empty() {
        return text.to_string();
    }
    let others: Vec<Vec<Vec<char>>> = protect.iter().map(|p| words_of(p)).collect();
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        // A longer name that holds theirs is somebody else's, the longest first.
        let kept = others.iter().filter_map(|o| name_at(&chars, i, o)).max();
        if let Some(end) = kept {
            out.extend(&chars[i..end]);
            i = end;
        } else if let Some(end) = name_at(&chars, i, &mine) {
            out.push_str(with);
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn email_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '+')
}

/// An email taken out where it stands alone: not inside a longer address.
pub fn replace_email(text: &str, email: &str, with: &str) -> String {
    let want: Vec<char> = email.chars().map(lower).collect();
    if want.is_empty() {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let end = i + want.len();
        let same = end <= chars.len()
            && chars[i..end]
                .iter()
                .zip(&want)
                .all(|(a, b)| lower(*a) == *b);
        let before =
            i == 0 || !(email_char(chars[i - 1]) || chars[i - 1] == '.' || chars[i - 1] == '@');
        let after = end >= chars.len()
            || !(email_char(chars[end])
                || chars[end] == '@'
                || (chars[end] == '.' && chars.get(end + 1).is_some_and(|c| email_char(*c))));
        if same && before && after {
            out.push_str(with);
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Where a number written in any way stands at `i`, if it is `number`: the end of it. The digits
/// may be joined by spaces, dashes, dots and brackets; a plus may start it.
fn number_at(chars: &[char], i: usize, number: &str) -> Option<usize> {
    let joins = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '-' | '.' | '(' | ')' | '/' | '_' | '\u{2010}'..='\u{2015}'
            )
    };
    if i > 0 && (chars[i - 1].is_ascii_digit() || chars[i - 1].is_alphabetic()) {
        return None;
    }
    let mut at = i;
    if chars.get(at) == Some(&'+') {
        at += 1;
    }
    if chars.get(at) == Some(&'(') {
        at += 1;
    }
    if !chars.get(at).is_some_and(char::is_ascii_digit) {
        return None;
    }
    let mut digits = String::new();
    let mut last = at;
    while at < chars.len() && (chars[at].is_ascii_digit() || joins(chars[at])) {
        if chars[at].is_ascii_digit() {
            digits.push(chars[at]);
            last = at + 1;
            if digits_of(&digits) == number {
                let next = chars.get(last);
                return next
                    .is_none_or(|c| !c.is_ascii_digit() && !c.is_alphabetic())
                    .then_some(last);
            }
            // More digits than the number has: it is another one.
            if digits.len() > number.len() + 2 {
                return None;
            }
        }
        at += 1;
    }
    let _ = last;
    None
}

/// A number taken out however it is written.
pub fn replace_number(text: &str, number: &str, with: &str) -> String {
    if number.len() < 7 {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(end) = number_at(&chars, i, number) {
            out.push_str(with);
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(name: &str, protect: &[&str]) -> Who {
        Who {
            name: name.into(),
            numbers: vec![digits_of("+6281200000001")],
            emails: vec!["sari@example.test".into()],
            protect: protect.iter().map(ToString::to_string).collect(),
        }
    }

    #[test]
    fn the_full_name_goes_as_whole_words_in_any_case() {
        let w = who("Sari Contoh", &[]);
        assert_eq!(w.clean("Halo SARI  contoh, ok", "[x]"), "Halo [x], ok");
        // The first name alone, a longer word and a piece of a word stay.
        assert_eq!(
            w.clean("Halo Sari. Sarinah Contohan", "[x]"),
            "Halo Sari. Sarinah Contohan"
        );
        assert_eq!(w.clean("Asari Contoh", "[x]"), "Asari Contoh");
    }

    #[test]
    fn the_name_of_somebody_else_that_holds_it_stays() {
        let w = who("Sari Contoh", &["Sari Contoh Dua", "Budi Sari Contoh"]);
        let text = "Sari Contoh Dua and Budi Sari Contoh and Sari Contoh";
        assert_eq!(
            w.clean(text, "[x]"),
            "Sari Contoh Dua and Budi Sari Contoh and [x]"
        );
        assert_eq!(w.clean("sari contoh dua", "[x]"), "sari contoh dua");
    }

    #[test]
    fn names_that_are_words_of_the_program_are_only_words_in_a_text() {
        for name in ["Pay", "Sent", "Rent", "K01", "chat"] {
            let w = Who {
                name: name.into(),
                ..Who::default()
            };
            let text = format!("{name} wrote; payment, rent K011 and {name}.");
            let out = w.clean(&text, "@");
            // Their name goes where it is a whole word; a longer word or code around it stays.
            assert!(
                out.starts_with("@ wrote;") && out.ends_with("and @."),
                "{name}: {out}"
            );
            assert!(
                out.contains("payment") && out.contains("K011"),
                "{name}: {out}"
            );
        }
    }

    #[test]
    fn a_number_goes_however_it_is_written_and_only_that_number() {
        let w = who("Sari Contoh", &[]);
        for written in [
            "+62 812-0000-0001",
            "0812-0000-0001",
            "081200000001",
            "(0812) 0000 0001",
            "62812 0000 0001",
            "+6281200000001",
        ] {
            assert_eq!(
                w.clean(&format!("call {written}. Thanks"), "[x]"),
                "call [x]. Thanks",
                "{written}"
            );
        }
        // Two numbers one after the other: only theirs goes.
        assert_eq!(
            w.clean("081200000002 081200000001 and 0812-0000-0001", "[x]"),
            "081200000002 [x] and [x]"
        );
        // Another number, an amount, a date.
        for same in [
            "0812-0000-0002",
            "Rp1.500.000 on 2027-02-01",
            "08120000000011",
            "x081200000001",
        ] {
            assert_eq!(w.clean(same, "[x]"), same);
        }
    }

    #[test]
    fn an_email_goes_where_it_stands_alone() {
        let w = who("Sari Contoh", &[]);
        assert_eq!(w.clean("Mail SARI@example.test.", "[x]"), "Mail [x].");
        assert_eq!(w.clean("(sari@example.test)", "[x]"), "([x])");
        for same in [
            "xsari@example.test",
            "sari@example.test.id",
            "sari@example.testing",
            "a.sari@example.test",
        ] {
            assert_eq!(w.clean(same, "[x]"), same, "{same}");
        }
    }
}
