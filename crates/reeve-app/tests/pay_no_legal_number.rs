//! T-VF-973: the pay code holds no wage, rate or tax number (INC-5-plan, "No legal number in the
//! program"). A number that is not about counting days, people, characters or amounts fails here;
//! whoever adds one says where it comes from first.

const FILES: [(&str, &str); 4] = [
    ("pay.rs", include_str!("../src/pay.rs")),
    ("pay_second.rs", include_str!("../src/pay_second.rs")),
    (
        "pay_sheet.rs",
        include_str!("../../reeve-control/src/pay_sheet.rs"),
    ),
    (
        "pay_check.rs",
        include_str!("../../reeve-control/src/pay_check.rs"),
    ),
];

/// Small counts, days of months, lengths, years, ten minutes, and the largest amount.
const ALLOWED: [&str; 27] = [
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "10",
    "11",
    "12",
    "16",
    "20",
    "28",
    "29",
    "30",
    "31",
    "56",
    "60",
    "120",
    "100",
    "400",
    "2000",
    "2100",
    "100000000000",
];

/// Ten minutes, in seconds.
const ALSO: &str = "600";

/// The numbers written in the code: not in words between quotes, not in comments, not the number of
/// a field. A number with a fraction comes back with its point.
fn numbers(code: &str) -> Vec<String> {
    let all: Vec<char> = code.chars().collect();
    let part_of_a_name = |c: char| c.is_alphanumeric() || c == '_';
    let (mut found, mut at) = (Vec::new(), 0);
    while at < all.len() {
        match all[at] {
            '"' => {
                at += 1;
                while at < all.len() && all[at] != '"' {
                    at += if all[at] == '\\' { 2 } else { 1 };
                }
                at += 1;
            }
            '/' if all.get(at + 1) == Some(&'/') => {
                while at < all.len() && all[at] != '\n' {
                    at += 1;
                }
            }
            c if c.is_ascii_digit() => {
                let before = at.checked_sub(1).map(|i| all[i]);
                let mut end = at;
                while end < all.len() && (all[end].is_ascii_digit() || all[end] == '_') {
                    end += 1;
                }
                if all.get(end) == Some(&'.') && all.get(end + 1).is_some_and(char::is_ascii_digit)
                {
                    end += 1;
                    while end < all.len() && all[end].is_ascii_digit() {
                        end += 1;
                    }
                }
                if !before.is_some_and(|b| part_of_a_name(b) || b == '.') {
                    found.push(all[at..end].iter().filter(|c| **c != '_').collect());
                }
                while end < all.len() && part_of_a_name(all[end]) {
                    end += 1;
                }
                at = end;
            }
            c if part_of_a_name(c) => {
                while at < all.len() && part_of_a_name(all[at]) {
                    at += 1;
                }
            }
            _ => at += 1,
        }
    }
    found
}

#[test]
fn the_pay_code_has_no_wage_rate_or_tax_number() {
    for (name, text) in FILES {
        let code = text.split("#[cfg(test)]").next().unwrap_or(text);
        let other: Vec<String> = numbers(code)
            .into_iter()
            .filter(|n| !ALLOWED.contains(&n.as_str()) && n != ALSO)
            .collect();
        assert!(other.is_empty(), "{name}: {other:?}");
    }
}

#[test]
fn the_reader_of_numbers_sees_a_wage_and_a_rate() {
    let code = "let umr = 5_067_381; let rate = 0.04; // 999\n let s = \"888\"; x.0; a2 + i64";
    assert_eq!(numbers(code), ["5067381", "0.04"]);
}
