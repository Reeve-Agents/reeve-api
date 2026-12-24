//! A phone number and an email, checked for their form and kept in one form (T-PL-966). Whether
//! anybody is behind them is not known.

/// The number with its country, as "+6281200000011". "0812-0000-0011", "+62 812 0000 0011" and
/// "6281200000011" are one number. Another country is written with "+" or "00". `None`: this is
/// not a phone number.
pub fn phone(words: &str) -> Option<String> {
    let mark = |c: &char| matches!(c, ' ' | '-' | '.' | '(' | ')');
    let s: String = words.trim().chars().filter(|c| !mark(c)).collect();
    let (mut with_country, mut digits) = match s.strip_prefix('+') {
        Some(rest) => (true, rest),
        None => (false, s.as_str()),
    };
    if !with_country {
        if let Some(rest) = digits.strip_prefix("00") {
            (with_country, digits) = (true, rest);
        }
    }
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let indonesian = match digits.strip_prefix('0') {
        Some(rest) if !with_country => Some(rest),
        _ => digits.strip_prefix("62"),
    };
    match indonesian {
        Some(number) => {
            // "+62 0812...": the zero of the local way of writing is left in by many.
            let number = number.strip_prefix('0').unwrap_or(number);
            let fine = !number.starts_with('0') && (7..=12).contains(&number.len());
            fine.then(|| format!("+62{number}"))
        }
        None => {
            let fine = with_country && !digits.starts_with('0') && (8..=15).contains(&digits.len());
            fine.then(|| format!("+{digits}"))
        }
    }
}

/// A kept number in the form people know: "0812-0000-0011", or with "+" from another country.
pub fn shown(number: &str) -> String {
    let Some(rest) = number.strip_prefix("+62") else {
        return number.into();
    };
    let all = format!("0{rest}");
    match (all.get(..4), all.get(4..8), all.get(8..)) {
        (Some(a), Some(b), Some(c)) if !c.is_empty() => format!("{a}-{b}-{c}"),
        _ => all,
    }
}

/// In small letters. `None`: this is not an email address.
pub fn email(words: &str) -> Option<String> {
    let s = words.trim().to_lowercase();
    let odd = |c: char| c.is_whitespace() || c.is_control() || "<>(),;:\"".contains(c);
    if s.len() > 254 || s.chars().any(odd) {
        return None;
    }
    let (local, domain) = s.split_once('@')?;
    let fine = !local.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains("..");
    fine.then_some(s)
}

/// Words that are meant as a phone number and not as an amount: an amount does not begin with "+"
/// or "0", and none has eleven digits beginning with 62.
pub fn looks_like_phone(words: &str) -> bool {
    let s = words.trim();
    let digits = s.chars().filter(char::is_ascii_digit).count();
    let meant = s.starts_with('+')
        || (s.starts_with('0') && digits >= 9)
        || (s.starts_with("62") && digits >= 11 && !s.contains([',', '.']));
    meant && phone(s).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_number_however_it_is_written() {
        for words in [
            "0812-0000-0011",
            "0812 0000 0011",
            "+62 812 0000 0011",
            "+62 0812-0000-0011",
            "6281200000011",
            "0062 812 0000 0011",
            "(0812) 0000.0011",
        ] {
            assert_eq!(phone(words).as_deref(), Some("+6281200000011"), "{words}");
        }
        assert_eq!(shown("+6281200000011"), "0812-0000-0011");
        assert_eq!(phone("+48 500 000 011").as_deref(), Some("+48500000011"));
        assert_eq!(shown("+48500000011"), "+48500000011");
        for words in [
            "",
            "812-0000-0011",
            "0812",
            "1500000",
            "+0812000000",
            "0812x",
        ] {
            assert_eq!(phone(words), None, "{words}");
        }
    }

    #[test]
    fn an_email_and_what_is_meant_as_a_phone() {
        assert_eq!(
            email(" Sari@Contoh.Example "),
            Some("sari@contoh.example".into())
        );
        for words in [
            "sari",
            "@contoh.example",
            "sari@contoh",
            "a b@contoh.example",
            "a@@b.example",
            "a@b..example",
        ] {
            assert_eq!(email(words), None, "{words}");
        }
        for words in ["081200000011", "+62 812 0000 0011", "6281200000011"] {
            assert!(looks_like_phone(words), "{words}");
        }
        for words in ["1500000", "1.500.000", "628.000.000", "62000000", "0"] {
            assert!(!looks_like_phone(words), "{words}");
        }
    }
}
