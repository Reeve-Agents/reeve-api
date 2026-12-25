//! What is about a buyer goes out before anything is kept, and a good file is not refused for it.
//! An order number of 16 digits is usually only an order number, so one look at one number says
//! little; the column says more.
//!
//! | Where | What is found | What happens |
//! |---|---|---|
//! | Name of a thing, name of a sheet | A phone number, an email, a number built like an identity number | That piece is left out, and the names are counted |
//! | Order number, nearly all of the column (9 of 10), 20 or more different ones | Phone numbers, emails, words without a digit; or numbers built like identity numbers | The import is refused: it is the wrong column |
//! | The same, fewer than 20 | Phone or identity numbers | The owner is asked whether they are order numbers |
//! | Order number, only some of the column | A phone number, an email, words without a digit | The line stays without its order number, and they are counted |
//! | Order number, only some of the column | A number built like an identity number | Stays: about two of a hundred numbers of 16 digits look like one |
//!
//! Nothing of what was found is in a result, an error or a log: only how many.

use super::line::{Fault, Line, Origin, Why};
use reeve_receipts::{PiiKind, PiiScanner};
use std::collections::HashMap;

/// So many different order numbers make a column that can be judged without the owner.
const COLUMN: usize = 20;
/// The provinces of an identity number.
const PROVINCES: [u32; 38] = [
    11, 12, 13, 14, 15, 16, 17, 18, 19, 21, 31, 32, 33, 34, 35, 36, 51, 52, 53, 61, 62, 63, 64, 65,
    71, 72, 73, 74, 75, 76, 81, 82, 91, 92, 93, 94, 95, 96,
];

/// What was left out, as numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LeftOut {
    /// Different names of things and sheets that lost a piece.
    pub names: u32,
    /// Different order numbers that were none.
    pub orders: u32,
}

/// Built like an identity number: 16 digits, a province, a day (women: 40 more), a month.
pub fn is_identity(s: &str) -> bool {
    if s.len() != 16 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let two = |at: usize| s[at..at + 2].parse::<u32>().unwrap_or(0);
    PROVINCES.contains(&two(0)) && matches!(two(6), 1..=31 | 41..=71) && (1..=12).contains(&two(8))
}

fn has(s: &str, kind: PiiKind) -> bool {
    PiiScanner::default().scan_str(s).contains(&kind)
}

fn digits(s: &str) -> String {
    s.chars().filter(|c| !"-(). ".contains(*c)).collect()
}

/// A phone number and nothing else, however it is grouped.
fn is_phone(s: &str) -> bool {
    let flat = digits(s);
    let number = flat.strip_prefix('+').unwrap_or(&flat);
    !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) && has(&flat, PiiKind::Phone)
}

/// The first piece of a text that is about a person, as a range of its characters.
fn piece(chars: &[char]) -> Option<(usize, usize)> {
    let local = |c: char| c.is_alphanumeric() || "._%+-".contains(c);
    for at in (0..chars.len()).filter(|n| chars[*n] == '@') {
        let from = (0..at).rev().take_while(|n| local(chars[*n])).last();
        let to = (at + 1..chars.len())
            .take_while(|n| local(chars[*n]))
            .last();
        if let (Some(from), Some(to)) = (from, to) {
            let word: String = chars[from..=to].iter().collect();
            if has(&word, PiiKind::Email) {
                return Some((from, to + 1));
            }
        }
    }
    let in_run = |c: char| c.is_ascii_digit() || "+-(). ".contains(c);
    let word = |n: usize| {
        chars
            .get(n)
            .is_some_and(|c| c.is_alphanumeric() || *c == '_')
    };
    let mut at = 0;
    while at < chars.len() {
        if !in_run(chars[at]) {
            at += 1;
            continue;
        }
        let end = (at..chars.len())
            .find(|n| !in_run(chars[*n]))
            .unwrap_or(chars.len());
        // The groups of digits between spaces; one that touches a letter belongs to that word.
        let mut groups: Vec<(usize, usize)> = Vec::new();
        for (n, c) in chars.iter().enumerate().take(end).skip(at) {
            match groups.last_mut() {
                _ if *c == ' ' => {}
                Some((_, to)) if *to == n => *to = n + 1,
                _ => groups.push((n, n + 1)),
            }
        }
        groups.retain(|(from, to)| !(*from > 0 && word(*from - 1)) && !word(*to));
        for (n, (from, _)) in groups.iter().enumerate() {
            for (_, to) in groups[n..].iter().take(6).rev() {
                let text: String = chars[*from..*to].iter().collect();
                if is_phone(&text) || is_identity(&digits(&text)) {
                    return Some((*from, *to));
                }
            }
        }
        at = end;
    }
    None
}

/// Whether a text still holds something about a person. The scanner of the receipts has the last
/// word on phone numbers and emails; of the numbers with 16 digits only the build counts.
pub fn holds_buyer(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    piece(&chars).is_some() || has(text, PiiKind::Phone) || has(text, PiiKind::Email)
}

/// The text without these pieces. `None`: nothing readable is left.
fn without(text: &str) -> Option<String> {
    let mut chars: Vec<char> = text.chars().collect();
    while let Some((from, to)) = piece(&chars) {
        chars.splice(from..to, [' ']);
    }
    let left: String = chars.into_iter().collect();
    let words = left.split_whitespace();
    let left: Vec<&str> = words
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .collect();
    let left = left.join(" ");
    (!left.is_empty() && !holds_buyer(&left)).then_some(left)
}

/// What an order number looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Looks {
    Order,
    Phone,
    Identity,
    /// An email, or words without a digit: a name, a note. Never an order number.
    Words,
}

fn looks(order: &str) -> Looks {
    if order.contains('@') || !order.chars().any(|c| c.is_ascii_digit()) {
        Looks::Words
    } else if is_phone(order) {
        Looks::Phone
    } else if is_identity(&digits(order)) {
        Looks::Identity
    } else {
        Looks::Order
    }
}

/// "INV 001" is `001`: a word without a digit beside the number may be a name.
fn number_only(order: &str) -> String {
    let words = order.split_whitespace();
    let numbers = words.filter(|w| w.chars().any(|c| c.is_ascii_digit()));
    let all = order.split_whitespace().count();
    match all {
        1 => order.trim().into(),
        _ => numbers.collect::<Vec<_>>().join("-"),
    }
}

/// Takes out what is about buyers. `are_orders` is the owner's answer to [`Why::Ask`]: `true`, they
/// are order numbers and stay; `false`, they are not, and the lines go on without them.
pub fn leave_out(lines: &mut [Line], are_orders: Option<bool>) -> Result<LeftOut, Fault> {
    // Each different order number once, with how many lines have it: the lines say how much of the
    // column it is, the different ones whether there are enough to judge.
    let mut kinds: HashMap<String, (Looks, usize)> = HashMap::new();
    for order in lines.iter().filter_map(|l| l.order.as_deref()) {
        match kinds.get_mut(order) {
            Some((_, rows)) => *rows += 1,
            None => {
                kinds.insert(order.into(), (looks(order), 1));
            }
        }
    }
    let rows = |of: &[Looks]| -> usize {
        let of = kinds.values().filter(|(k, _)| of.contains(k));
        of.map(|(_, n)| n).sum()
    };
    let every: usize = kinds.values().map(|(_, n)| n).sum();
    let nearly_all = |n: usize| n > 0 && n * 10 >= every * 9;
    let numbers = nearly_all(rows(&[Looks::Phone, Looks::Identity]));
    let no = |why| Err(Fault { why, line: None });
    if kinds.len() >= COLUMN {
        if nearly_all(rows(&[Looks::Phone, Looks::Words])) || nearly_all(rows(&[Looks::Identity])) {
            return no(Why::Person);
        }
    } else if numbers && are_orders.is_none() {
        return no(Why::Ask);
    }
    let asked = numbers && kinds.len() < COLUMN;
    let stays = |k: Looks| match k {
        Looks::Order => true,
        Looks::Words => false,
        Looks::Phone => asked && are_orders == Some(true),
        Looks::Identity => !asked || are_orders == Some(true),
    };
    let mut out = LeftOut {
        orders: kinds.values().filter(|(k, _)| !stays(*k)).count() as u32,
        names: 0,
    };
    let mut names: HashMap<String, Option<String>> = HashMap::new();
    let mut clean = |name: &str, names_out: &mut u32| -> Option<String> {
        if let Some(known) = names.get(name) {
            return known.clone();
        }
        let left = if holds_buyer(name) {
            *names_out += 1;
            without(name)
        } else {
            Some(name.to_string())
        };
        names.insert(name.into(), left.clone());
        left
    };
    for l in lines {
        let order = l.order.take().filter(|o| stays(kinds[o].0));
        l.order = order.map(|o| number_only(&o)).filter(|o| !o.is_empty());
        l.thing = l.thing.take().and_then(|t| clean(&t, &mut out.names));
        l.name = l.name.take().and_then(|t| clean(&t, &mut out.names));
        let cells = match &mut l.origin {
            Origin::Cell(cell) => std::slice::from_mut(cell),
            Origin::Rule { cells, .. } => cells.as_mut_slice(),
        };
        for cell in cells {
            if let Some((sheet, at)) = cell.rsplit_once('!') {
                let left = clean(sheet, &mut out.names);
                if left.as_deref() != Some(sheet) {
                    *cell = format!("{}!{at}", left.as_deref().unwrap_or("?"));
                }
            }
        }
    }
    Ok(out)
}
