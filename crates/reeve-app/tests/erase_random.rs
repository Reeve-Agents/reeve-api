//! T-PL-969: 200 workspaces made by chance, with people whose names overlap and whose lines name
//! each other. After one person is erased, everything that the others have is as it was, except
//! that their full name, their number and their email are `[dihapus]` in what others wrote, and
//! that the name of somebody whose name holds theirs is not touched. All names are invented.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};

/// Names that overlap on purpose: shared words, a name inside another, and words of the program.
const NAMES: [&str; 12] = [
    "Sari Contoh",
    "Sari Contoh Dua",
    "Budi Sari Contoh",
    "Pay Contoh",
    "Sent Contoh",
    "Rent Contoh",
    "Chat Contoh",
    "Budi Contoh",
    "Rina Contoh",
    "Contoh Sari",
    "Dewi Pay Contoh",
    "Rina Sari",
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

struct Who {
    name: String,
    phone: String,
    email: String,
}

/// The words that are not theirs: only the full name, the number and the email of `v` are taken
/// out, as whole words, and never inside the name of somebody else that holds it.
fn expected(text: &str, v: &Who, others: &[&Who]) -> String {
    let strip = |w: &str| -> (String, String) {
        let t = w.trim_end_matches([',', '.', '?', '!', ';', ':']);
        (t.to_string(), w[t.len()..].to_string())
    };
    let tokens = |name: &str| -> Vec<String> { name.split(' ').map(str::to_lowercase).collect() };
    let words: Vec<&str> = text.split(' ').collect();
    let at = |i: usize, name: &str| -> Option<usize> {
        let t = tokens(name);
        if i + t.len() > words.len() {
            return None;
        }
        for (k, want) in t.iter().enumerate() {
            let (w, _) = strip(words[i + k]);
            // Only the last word may have something after it.
            if k + 1 < t.len() && w.len() != words[i + k].len() {
                return None;
            }
            if w.to_lowercase() != *want {
                return None;
            }
        }
        Some(t.len())
    };
    let digits = |s: &str| -> String {
        let d: String = s.chars().filter(char::is_ascii_digit).collect();
        d.strip_prefix("62").map_or(d.clone(), |r| format!("0{r}"))
    };
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        // The name of somebody else that holds theirs, from this word on.
        let held = others
            .iter()
            .filter(|o| o.name.to_lowercase().contains(&v.name.to_lowercase()))
            .filter_map(|o| at(i, &o.name))
            .max();
        if let Some(n) = held {
            out.extend(words[i..i + n].iter().map(ToString::to_string));
            i += n;
            continue;
        }
        if let Some(n) = at(i, &v.name) {
            let (_, tail) = strip(words[i + n - 1]);
            out.push(format!("[dihapus]{tail}"));
            i += n;
            continue;
        }
        let (w, tail) = strip(words[i]);
        if digits(&w) == digits(&v.phone) || w.to_lowercase() == v.email {
            out.push(format!("[dihapus]{tail}"));
        } else {
            out.push(words[i].to_string());
        }
        i += 1;
    }
    out.join(" ")
}

/// Every string of a card or a row, changed as the words of others are.
fn map_strings(v: &Value, f: &dyn Fn(&str) -> String) -> Value {
    match v {
        Value::String(s) => Value::String(f(s)),
        Value::Array(a) => Value::Array(a.iter().map(|x| map_strings(x, f)).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), map_strings(x, f))).collect()),
        other => other.clone(),
    }
}

fn workspace(seed: u64) -> (Program, Vec<Who>, Vec<Vec<String>>, usize) {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let count = 3 + rng.below(4);
    let mut taken: Vec<usize> = Vec::new();
    while taken.len() < count {
        let n = rng.below(NAMES.len());
        if !taken.contains(&n) {
            taken.push(n);
        }
    }
    let p = Program::new(true);
    p.set_up();
    let agreed = json!({"how": "said_so", "words": null});
    let mut people = Vec::new();
    for (k, n) in taken.iter().enumerate() {
        let who = Who {
            name: NAMES[*n].to_string(),
            phone: format!("+6281200000{:02}", 10 + k),
            email: format!("p{k}@example.test"),
        };
        let new = json!({"name": who.name, "due_day": 1, "amount": 500_000 + 10_000 * k, "phone": who.phone,
            "email": who.email, "agreed": agreed});
        p.post("/people", new);
        people.push(who);
    }
    // What each person writes: words of their own, and words that name somebody else.
    let mut said: Vec<Vec<String>> = Vec::new();
    for _ in &people {
        let mut lines = Vec::new();
        for _ in 0..(1 + rng.below(3)) {
            let other = &people[rng.below(people.len())];
            let line = match rng.below(7) {
                0 => "Terima kasih".to_string(),
                1 => "Boleh bayar tanggal 5?".to_string(),
                2 => format!("Tolong cek {} ya", other.name),
                3 => format!("Nomor {} yang baru kak", other.phone),
                4 => format!("Kirim ke {} saja", other.email),
                5 => format!("Sama seperti {}, boleh?", other.name),
                _ => format!("Hubungi {} atau {}.", other.phone.replace("+62", "0"), other.name),
            };
            lines.push(line);
        }
        said.push(lines);
    }
    let victim = rng.below(people.len());
    (p, people, said, victim)
}

fn text_of_files(p: &Program) -> String {
    let mut all = String::new();
    for entry in std::fs::read_dir(&p.folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            all.push_str(&String::from_utf8_lossy(&std::fs::read(path).unwrap()).to_lowercase());
        }
    }
    all
}

#[test]
fn after_an_erase_what_the_others_have_is_as_it_was_but_for_their_name_number_and_email() {
    // The test must have something to find: lines that were changed, and names that were kept.
    let (mut changed, mut kept) = (0, 0);
    for seed in 1..=200u64 {
        let (mut p, people, said, v) = workspace(seed);
        for (k, lines) in said.iter().enumerate() {
            for line in lines {
                p.says(&format!("K{:02}", k + 1), line);
            }
        }
        let victim = &people[v];
        let others: Vec<&Who> = people.iter().enumerate().filter(|(k, _)| *k != v).map(|(_, w)| w).collect();
        let alias = |k: usize| format!("K{:02}", k + 1);
        let say = |text: &str| expected(text, victim, &others);
        // As it was.
        let rows_before = p.get("/people")["people"].clone();
        let threads_before: Vec<Vec<(String, String)>> = (0..people.len()).map(|k| p.thread(&alias(k))).collect();
        let cards_before: Vec<Value> = p
            .open()
            .into_iter()
            .filter(|c| c["customer"]["person"]["alias"] != alias(v))
            .collect();
        p.post(&format!("/erase/{}", alias(v)), json!({"owner_code": CODE}));
        p.restart();
        // The people: the same, but the one.
        let rows_after = p.get("/people")["people"].clone();
        let before: Vec<&Value> = rows_before.as_array().unwrap().iter().filter(|r| r["alias"] != alias(v)).collect();
        let after: Vec<&Value> = rows_after.as_array().unwrap().iter().collect();
        assert_eq!(before, after, "seed {seed}: people");
        // The words of the others.
        for k in (0..people.len()).filter(|k| *k != v) {
            let want: Vec<(String, String)> = threads_before[k].iter().map(|(f, t)| (f.clone(), say(t))).collect();
            assert_eq!(p.thread(&alias(k)), want, "seed {seed}: chat of {}", alias(k));
            changed += want.iter().zip(&threads_before[k]).filter(|(a, b)| a.1 != b.1).count();
            let holds = |t: &str| t.contains(&format!("{} ", victim.name)) || t.ends_with(&victim.name);
            kept += want.iter().filter(|(_, t)| people.iter().any(|o| o.name != victim.name && o.name.contains(&victim.name) && t.contains(&o.name)) && !holds(t)).count();
        }
        assert_eq!(p.thread(&alias(v)), Vec::new(), "seed {seed}");
        // The cards of the others: the same words, with the name, number and email changed.
        let cards_after = p.open();
        let want: Vec<Value> = cards_before.iter().map(|c| map_strings(c, &say)).collect();
        assert_eq!(cards_after, want, "seed {seed}: cards");
        // No file holds the name (outside a longer name), the number or the email.
        let mut text = text_of_files(&p);
        let mut holders: Vec<String> = others.iter().map(|o| o.name.to_lowercase()).collect();
        holders.sort_by_key(|h| std::cmp::Reverse(h.len()));
        for h in holders.iter().filter(|h| h.contains(&victim.name.to_lowercase())) {
            text = text.replace(h.as_str(), "@");
        }
        for needle in [victim.name.to_lowercase(), "6281200000".to_string() + &victim.phone[11..], victim.email.clone()] {
            if let Some(at) = text.find(&needle) {
                let from = at.saturating_sub(200);
                panic!("seed {seed}: {needle} is still in a file: {}", &text[from..(at + 100).min(text.len())]);
            }
        }
    }
    assert!(changed > 100, "{changed} lines were changed");
    assert!(kept >= 3, "{kept} lines kept a longer name");
}
