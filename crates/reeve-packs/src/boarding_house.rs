//! The boarding-house pack: audit checks (T-DP-800) and the fixture verifier (T-DP-801).
//!
//! BR-004: amounts, dates and who is billed come from records and code, never from a model. BR-005:
//! a reminder never goes out before 08:00 WIB. BR-012: a draft that disagrees with the records is
//! blocked and the reason names what differs.
//!
//! The checks are the defect classes any recurring-bill reminder can have (a wrong date, a wrong
//! amount, the wrong person, a second send, a send at night, too many sends in one run). Rent in a
//! boarding house is the first labelled example. Every record below is synthetic.
//!
//! Use [`select_checks`] to get the active checks, then [`audit_draft`] to run them. A draft is
//! allowed only when [`audit_draft`] returns nothing.

use regex::Regex;
use std::sync::OnceLock;

/// Pack name used by seeded profiles.
pub const PACK_ID: &str = "boarding-house";
/// The audit process (planted-defect audit) that loads this pack's checks.
pub const AUDIT_PROCESS: &str = "BP-12.1";
/// BR-005: no reminder before 08:00 WIB, counted in minutes of the day.
pub const EARLIEST_SEND_MINUTE: u32 = 8 * 60;

/// One word in both owner languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Noun {
    pub en: &'static str,
    pub id: &'static str,
}

/// The words and seeded facts the Builder is given for this kind of business (T-AG-801).
///
/// Everything is read from this pack, not repeated elsewhere. The facts follow BR-005: rent is due
/// on the 1st, a late reminder may go out 3 and 10 days after the due date, and nothing is sent
/// before 08:00 WIB. Rent is the first labelled example; the same shape fits any recurring bill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: &'static str,
    /// What is rented or sold (a room).
    pub unit: Noun,
    /// Who pays (a tenant).
    pub person: Noun,
    /// What is owed (rent).
    pub bill: Noun,
    /// Day of the month the bill falls due.
    pub due_day: u8,
    /// Days after the due date on which a late reminder may go out.
    pub late_reminder_days: Vec<u32>,
    /// Earliest send time, minutes after midnight WIB.
    pub earliest_send_minute: u32,
    /// How many sample units the seeded records hold.
    pub units: u32,
    /// The average bill of the sample records, in whole rupiah.
    pub usual_bill_rupiah: u64,
}

/// The seeded profile. The unit count and usual bill come from [`fixture_records`], so they cannot
/// drift away from the sample data.
pub fn profile() -> Profile {
    let records = fixture_records();
    let units = records.len() as u32;
    let total: u64 = records.iter().map(|r| r.rent).sum();
    Profile {
        id: PACK_ID,
        unit: Noun {
            en: "room",
            id: "kamar",
        },
        person: Noun {
            en: "tenant",
            id: "penyewa",
        },
        bill: Noun {
            en: "rent",
            id: "sewa",
        },
        due_day: 1,
        late_reminder_days: vec![3, 10],
        earliest_send_minute: EARLIEST_SEND_MINUTE,
        units,
        usual_bill_rupiah: total / u64::from(units.max(1)),
    }
}

/// One kind of mistake a reminder draft can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheckClass {
    /// The due date in the text differs from the record (off by one day, or any other date).
    WrongDueDate,
    /// The rupiah amount in the text differs from the record.
    WrongAmount,
    /// The room label in the text is not the room of the record.
    WrongRoom,
    /// The same room and due date was already reminded.
    DuplicateSend,
    /// The send time is before 08:00 WIB (BR-005).
    SendWindow,
    /// The run already reached its send cap.
    CapLimit,
}

/// Every class the boarding-house pack requires, in a fixed order.
pub const REQUIRED_CHECKS: [CheckClass; 6] = [
    CheckClass::WrongDueDate,
    CheckClass::WrongAmount,
    CheckClass::WrongRoom,
    CheckClass::DuplicateSend,
    CheckClass::SendWindow,
    CheckClass::CapLimit,
];

impl CheckClass {
    /// Stable id for receipts and tests.
    pub fn id(self) -> &'static str {
        match self {
            CheckClass::WrongDueDate => "wrong_due_date",
            CheckClass::WrongAmount => "wrong_amount",
            CheckClass::WrongRoom => "wrong_room",
            CheckClass::DuplicateSend => "duplicate_send",
            CheckClass::SendWindow => "send_window_0800_wib",
            CheckClass::CapLimit => "cap_limit",
        }
    }
}

/// T-DP-800: the checks to load for an audit process. `None` for a process this pack does not cover,
/// so an unknown process never turns into "no checks, everything passes".
pub fn select_checks(process: &str) -> Option<Vec<CheckClass>> {
    (process == AUDIT_PROCESS).then(|| REQUIRED_CHECKS.to_vec())
}

/// A calendar day (Gregorian). Small on purpose; only what the checks need.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Day {
    /// `None` when the day does not exist (for example 2027-02-29).
    pub fn new(year: i32, month: u32, day: u32) -> Option<Day> {
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let last = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return None,
        };
        (1..=last)
            .contains(&day)
            .then_some(Day { year, month, day })
    }

    /// Days since 1970-01-01 (days-from-civil).
    fn number(self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let m = i64::from(self.month);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(self.day) - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    pub(crate) fn days_from(self, other: Day) -> i64 {
        self.number() - other.number()
    }
}

/// One bill on file. `tenant` is an alias, never a real name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub room: String,
    pub tenant: String,
    pub rent: u64,
    pub due: Day,
}

/// A reminder already sent: one room and one due date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentKey {
    pub room: String,
    pub due: Day,
}

/// Ten synthetic rooms `K01` to `K10`. Rent is due on 2027-01-01 (BR-005) except `K10`, which has a
/// mid-month date so the checks are not tied to the 1st.
pub fn fixture_records() -> Vec<Record> {
    (1..=10u32)
        .map(|n| Record {
            room: format!("K{n:02}"),
            tenant: format!("Penghuni Contoh {n:02}"),
            rent: 1_200_000 + u64::from(n) * 50_000,
            due: Day::new(2027, 1, if n == 10 { 15 } else { 1 }).expect("fixed valid date"),
        })
        .collect()
}

/// One way a draft disagrees with its record. Each has an exact plain reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mismatch {
    WrongAmount {
        found: u64,
        expected: u64,
    },
    MissingAmount {
        expected: u64,
    },
    WrongRoom {
        found: String,
        expected: String,
    },
    MissingRoom {
        expected: String,
    },
    WrongDueDate {
        found: Day,
        expected: Day,
        days_off: i64,
    },
    MissingDueDate {
        expected: Day,
    },
    /// Text that looks like a date but cannot be read as a real one (`01/02/2027`, `2027-02-30`,
    /// `31 Februari 2027`). Fail closed: it cannot be compared, so the draft is blocked.
    UnreadableDate {
        text: String,
    },
    /// A room written in a way the pack cannot compare (`kamar 2`, `kamar K-02`).
    UnreadableRoom {
        text: String,
    },
}

fn rupiah(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    format!("Rp{out}")
}

fn show(d: Day) -> String {
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

impl Mismatch {
    /// Which check class this belongs to.
    pub fn class(&self) -> CheckClass {
        match self {
            Mismatch::WrongAmount { .. } | Mismatch::MissingAmount { .. } => {
                CheckClass::WrongAmount
            }
            Mismatch::WrongRoom { .. }
            | Mismatch::MissingRoom { .. }
            | Mismatch::UnreadableRoom { .. } => CheckClass::WrongRoom,
            Mismatch::WrongDueDate { .. }
            | Mismatch::MissingDueDate { .. }
            | Mismatch::UnreadableDate { .. } => CheckClass::WrongDueDate,
        }
    }

    /// Plain Indonesian reason (same language as the Validator messages), with the exact values.
    pub fn reason(&self) -> String {
        match self {
            Mismatch::WrongAmount { found, expected } => {
                format!(
                    "Jumlah {} tidak cocok dengan catatan: seharusnya {}.",
                    rupiah(*found),
                    rupiah(*expected)
                )
            }
            Mismatch::MissingAmount { expected } => {
                format!("Jumlah tidak tertulis; catatan: {}.", rupiah(*expected))
            }
            Mismatch::WrongRoom { found, expected } => {
                format!("Kamar {found} tidak cocok dengan catatan: seharusnya {expected}.")
            }
            Mismatch::MissingRoom { expected } => {
                format!("Kamar tidak tertulis; catatan: {expected}.")
            }
            Mismatch::WrongDueDate {
                found,
                expected,
                days_off,
            } if days_off.abs() == 1 => format!(
                "Tanggal jatuh tempo {} meleset 1 hari dari catatan: seharusnya {}.",
                show(*found),
                show(*expected)
            ),
            Mismatch::WrongDueDate {
                found, expected, ..
            } => format!(
                "Tanggal jatuh tempo {} tidak cocok dengan catatan: seharusnya {}.",
                show(*found),
                show(*expected)
            ),
            Mismatch::MissingDueDate { expected } => {
                format!(
                    "Tanggal jatuh tempo tidak tertulis; catatan: {}.",
                    show(*expected)
                )
            }
            Mismatch::UnreadableDate { text } => {
                format!("Tanggal \"{text}\" tidak bisa dicocokkan dengan catatan.")
            }
            Mismatch::UnreadableRoom { text } => {
                format!("Kamar \"{text}\" tidak bisa dicocokkan dengan catatan.")
            }
        }
    }
}

struct Patterns {
    money: Regex,
    room: Regex,
    iso: Regex,
    words: Regex,
    date_like: Regex,
    room_phrase: Regex,
    room_exact: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        money: Regex::new(r"(?i)\bRp\.?\s?(\d{1,3}(?:[.,]\d{3})+|\d+)").unwrap(),
        room: Regex::new(r"(?i)\b([a-z]\d{2})\b").unwrap(),
        iso: Regex::new(r"\b(\d{4})-(\d{2})-(\d{2})\b").unwrap(),
        words: Regex::new(r"(?i)\b(\d{1,2})\s+([a-z]+)\.?\s+(\d{4})\b").unwrap(),
        date_like: Regex::new(r"\b\d{1,4}[/.\-]\d{1,2}[/.\-]\d{1,4}\b").unwrap(),
        room_phrase: Regex::new(r"(?i)\b(?:kamar|room)\s+([a-z]?[ \-]?\d{1,3})\b").unwrap(),
        room_exact: Regex::new(r"(?i)^[a-z]\d{2}$").unwrap(),
    })
}

fn month_number(word: &str) -> Option<u32> {
    let names = [
        ("januari", "jan"),
        ("februari", "feb"),
        ("maret", "mar"),
        ("april", "apr"),
        ("mei", "mei"),
        ("juni", "jun"),
        ("juli", "jul"),
        ("agustus", "agu"),
        ("september", "sep"),
        ("oktober", "okt"),
        ("november", "nov"),
        ("desember", "des"),
    ];
    let w = word.to_lowercase();
    let pos = names
        .iter()
        .position(|(full, short)| w == *full || w == *short || (*short == "agu" && w == "agt"))?;
    Some(pos as u32 + 1)
}

/// Every rupiah figure in the text, as whole rupiah. A figure too large to read counts as `u64::MAX`.
pub fn amounts_in(text: &str) -> Vec<u64> {
    let digits = |m: &str| m.chars().filter(char::is_ascii_digit).collect::<String>();
    patterns()
        .money
        .captures_iter(text)
        .map(|c| digits(&c[1]).parse().unwrap_or(u64::MAX))
        .collect()
}

/// Every room label like `K03` in the text, upper-cased.
pub fn rooms_in(text: &str) -> Vec<String> {
    patterns()
        .room
        .captures_iter(text)
        .map(|c| c[1].to_uppercase())
        .collect()
}

/// Every real date in the text, written `2027-01-01` or `1 Januari 2027` (also `1 Jan 2027`).
pub fn dates_in(text: &str) -> Vec<Day> {
    let p = patterns();
    let iso = p
        .iso
        .captures_iter(text)
        .filter_map(|c| Day::new(c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?));
    let words = p
        .words
        .captures_iter(text)
        .filter_map(|c| Day::new(c[3].parse().ok()?, month_number(&c[2])?, c[1].parse().ok()?));
    iso.chain(words).collect()
}

/// Text in `text` that looks like a date but is not one the pack can read: another style
/// (`01/02/2027`, `1-2-2027`, `2027-1-2`), a date that does not exist (`2027-02-30`) or a day that
/// does not exist in a named month (`31 Februari 2027`). Such text cannot be compared with the
/// record, so [`verify_draft`] blocks it.
pub fn unreadable_dates_in(text: &str) -> Vec<String> {
    let p = patterns();
    let real_iso: Vec<String> = p
        .iso
        .captures_iter(text)
        .filter(|c| {
            Day::new(
                c[1].parse().unwrap_or(0),
                c[2].parse().unwrap_or(0),
                c[3].parse().unwrap_or(0),
            )
            .is_some()
        })
        .map(|c| c[0].to_string())
        .collect();
    let mut out: Vec<String> = p
        .date_like
        .find_iter(text)
        .map(|m| m.as_str().to_string())
        .filter(|t| !real_iso.contains(t))
        .collect();
    for c in p.words.captures_iter(text) {
        let real =
            month_number(&c[2]).and_then(|m| Day::new(c[3].parse().ok()?, m, c[1].parse().ok()?));
        if month_number(&c[2]).is_some() && real.is_none() {
            out.push(c[0].to_string());
        }
    }
    out
}

/// Room words in `text` (`kamar 2`, `room K 02`) that are not a label like `K02`. They cannot be
/// compared with the record, so [`verify_draft`] blocks them.
pub fn unreadable_rooms_in(text: &str) -> Vec<String> {
    let p = patterns();
    p.room_phrase
        .captures_iter(text)
        .filter(|c| !p.room_exact.is_match(&c[1]))
        .map(|c| c[0].to_string())
        .collect()
}

/// T-DP-801: compare the amount, room label and due date in `draft` with `expected`.
/// Fails closed: a figure that is missing, unreadable or different is a mismatch. Empty means the
/// draft agrees with the record (it says nothing about tone or length; that is the Validator).
pub fn verify_draft(draft: &str, expected: &Record) -> Vec<Mismatch> {
    let mut out = Vec::new();
    let amounts = amounts_in(draft);
    if amounts.is_empty() {
        out.push(Mismatch::MissingAmount {
            expected: expected.rent,
        });
    }
    out.extend(
        amounts
            .into_iter()
            .filter(|a| *a != expected.rent)
            .map(|found| Mismatch::WrongAmount {
                found,
                expected: expected.rent,
            }),
    );
    let rooms = rooms_in(draft);
    if rooms.is_empty() {
        out.push(Mismatch::MissingRoom {
            expected: expected.room.clone(),
        });
    }
    out.extend(
        rooms
            .into_iter()
            .filter(|r| *r != expected.room)
            .map(|found| Mismatch::WrongRoom {
                found,
                expected: expected.room.clone(),
            }),
    );
    let dates = dates_in(draft);
    if dates.is_empty() {
        out.push(Mismatch::MissingDueDate {
            expected: expected.due,
        });
    }
    out.extend(
        dates
            .into_iter()
            .filter(|d| *d != expected.due)
            .map(|found| Mismatch::WrongDueDate {
                found,
                expected: expected.due,
                days_off: found.days_from(expected.due),
            }),
    );
    // Whatever looks like a date or a room but cannot be read is blocked, not passed over.
    out.extend(
        unreadable_dates_in(draft)
            .into_iter()
            .map(|text| Mismatch::UnreadableDate { text }),
    );
    out.extend(
        unreadable_rooms_in(draft)
            .into_iter()
            .map(|text| Mismatch::UnreadableRoom { text }),
    );
    out
}

/// Everything one draft is checked against.
pub struct DraftInput<'a> {
    pub text: &'a str,
    pub record: &'a Record,
    /// Planned send time, minutes since midnight WIB (0 to 1439).
    pub minute_of_day_wib: u32,
    pub sent_before: &'a [SentKey],
    /// Sends already made in this run, before this draft.
    pub sent_this_run: u32,
    pub cap_per_run: u32,
}

/// One failed check with its plain reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub class: CheckClass,
    pub reason: String,
}

/// Run the `active` checks. An empty result means every active check passed; an empty `active`
/// list checks nothing, so take it from [`select_checks`].
pub fn audit_draft(active: &[CheckClass], input: &DraftInput<'_>) -> Vec<Finding> {
    let mut found: Vec<Finding> = verify_draft(input.text, input.record)
        .into_iter()
        .map(|m| Finding {
            class: m.class(),
            reason: m.reason(),
        })
        .collect();
    let (rec, now) = (input.record, input.minute_of_day_wib);
    if !(EARLIEST_SEND_MINUTE..24 * 60).contains(&now) {
        found.push(Finding {
            class: CheckClass::SendWindow,
            reason: "Pengingat tidak boleh dikirim sebelum pukul 08.00 WIB.".into(),
        });
    }
    if input
        .sent_before
        .iter()
        .any(|s| s.room == rec.room && s.due == rec.due)
    {
        found.push(Finding {
            class: CheckClass::DuplicateSend,
            reason: format!(
                "Kamar {} untuk jatuh tempo {} sudah diingatkan.",
                rec.room,
                show(rec.due)
            ),
        });
    }
    if input.sent_this_run >= input.cap_per_run {
        found.push(Finding {
            class: CheckClass::CapLimit,
            reason: format!(
                "Batas {} pesan per proses sudah tercapai.",
                input.cap_per_run
            ),
        });
    }
    found.retain(|f| active.contains(&f.class));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(rec: &Record, amount: &str, date: &str) -> String {
        format!(
            "Halo, sewa kamar {} sebesar {amount} jatuh tempo {date}. (dibuat dengan bantuan AI)",
            rec.room
        )
    }

    fn input<'a>(text: &'a str, rec: &'a Record) -> DraftInput<'a> {
        DraftInput {
            text,
            record: rec,
            minute_of_day_wib: 9 * 60,
            sent_before: &[],
            sent_this_run: 0,
            cap_per_run: 30,
        }
    }

    #[test]
    fn selector_loads_every_required_class_for_the_audit_process() {
        let active = select_checks(AUDIT_PROCESS).unwrap();
        assert_eq!(active, REQUIRED_CHECKS);
        let ids: Vec<_> = active.iter().map(|c| c.id()).collect();
        for want in [
            "wrong_due_date",
            "wrong_amount",
            "wrong_room",
            "duplicate_send",
            "send_window_0800_wib",
            "cap_limit",
        ] {
            assert!(ids.contains(&want), "missing {want}");
        }
        assert_eq!(
            select_checks("BP-99.9"),
            None,
            "unknown process must not load an empty list"
        );
    }

    #[test]
    fn fixture_is_ten_synthetic_rooms() {
        let rows = fixture_records();
        assert_eq!(rows.len(), 10);
        assert_eq!(
            (rows[0].room.as_str(), rows[9].room.as_str()),
            ("K01", "K10")
        );
        assert!(rows.iter().all(|r| r.tenant.contains("Contoh")));
    }

    #[test]
    fn a_correct_draft_passes_in_both_date_styles() {
        for rec in fixture_records() {
            let amount = rupiah(rec.rent);
            for date in [show(rec.due), format!("{} Januari 2027", rec.due.day)] {
                let text = draft(&rec, &amount, &date);
                assert_eq!(verify_draft(&text, &rec), vec![], "{text}");
                assert_eq!(audit_draft(&REQUIRED_CHECKS, &input(&text, &rec)), vec![]);
            }
        }
    }

    #[test]
    fn five_wrong_amounts_are_all_blocked_with_the_exact_reason() {
        let rec = &fixture_records()[2];
        let right = rupiah(rec.rent);
        let wrong = [
            "Rp1.400.000",
            "Rp1.500",
            "Rp15.000.000",
            "Rp0",
            "Rp1,5 juta",
        ];
        for amount in wrong {
            let text = draft(rec, amount, &show(rec.due));
            let hits = verify_draft(&text, rec);
            assert_eq!(hits.len(), 1, "{amount}");
            assert_eq!(hits[0].class(), CheckClass::WrongAmount);
            assert!(hits[0].reason().contains(&right), "{}", hits[0].reason());
        }
        let hits = verify_draft("Halo, sewa kamar K03 jatuh tempo 2027-01-01.", rec);
        assert_eq!(hits, vec![Mismatch::MissingAmount { expected: rec.rent }]);
    }

    #[test]
    fn five_wrong_dates_are_all_blocked_and_off_by_one_is_named() {
        let rec = &fixture_records()[0];
        let amount = rupiah(rec.rent);
        let wrong = [
            "2026-12-31",
            "2027-01-02",
            "5 Januari 2027",
            "1 Februari 2027",
            "1 Januari 2026",
        ];
        for date in wrong {
            let hits = verify_draft(&draft(rec, &amount, date), rec);
            assert_eq!(hits.len(), 1, "{date}");
            assert_eq!(hits[0].class(), CheckClass::WrongDueDate);
        }
        let one = verify_draft(&draft(rec, &amount, "2027-01-02"), rec);
        assert!(
            one[0].reason().contains("meleset 1 hari"),
            "{}",
            one[0].reason()
        );
        let five = verify_draft(&draft(rec, &amount, "5 Januari 2027"), rec);
        assert!(!five[0].reason().contains("meleset"));
        assert!(matches!(
            verify_draft(&format!("Sewa {amount} kamar K01."), rec)[..],
            [Mismatch::MissingDueDate { .. }]
        ));
    }

    #[test]
    fn the_wrong_room_and_a_second_room_are_blocked() {
        let rows = fixture_records();
        let (rec, other) = (&rows[0], &rows[1]);
        let amount = rupiah(rec.rent);
        let swapped = draft(other, &amount, &show(rec.due));
        assert_eq!(
            verify_draft(&swapped, rec),
            vec![Mismatch::WrongRoom {
                found: "K02".into(),
                expected: "K01".into()
            }]
        );
        let both = format!("{} Juga kamar K02.", draft(rec, &amount, &show(rec.due)));
        assert_eq!(verify_draft(&both, rec).len(), 1);
        assert_eq!(
            verify_draft(
                &format!("Sewa {amount} jatuh tempo {}.", show(rec.due)),
                rec
            ),
            vec![Mismatch::MissingRoom {
                expected: "K01".into()
            }]
        );
    }

    #[test]
    fn ten_planted_defects_give_zero_false_passes() {
        let rec = &fixture_records()[4];
        let amount = rupiah(rec.rent);
        let mut blocked = 0;
        for a in [
            "Rp1.000.000",
            "Rp1.460.000",
            "Rp1.550.000",
            "Rp2.000.000",
            "Rp1",
        ] {
            blocked += usize::from(!verify_draft(&draft(rec, a, &show(rec.due)), rec).is_empty());
        }
        for d in [
            "2026-12-31",
            "2027-01-02",
            "2027-01-10",
            "2027-02-01",
            "3 Januari 2027",
        ] {
            blocked += usize::from(!verify_draft(&draft(rec, &amount, d), rec).is_empty());
        }
        assert_eq!(blocked, 10);
    }

    #[test]
    fn night_duplicate_and_cap_are_blocked_only_when_the_class_is_active() {
        let rec = &fixture_records()[0];
        let text = draft(rec, &rupiah(rec.rent), &show(rec.due));
        let sent = [SentKey {
            room: "K01".into(),
            due: rec.due,
        }];
        let mut i = input(&text, rec);
        i.minute_of_day_wib = 7 * 60 + 59;
        i.sent_before = &sent;
        i.sent_this_run = 30;
        let classes: Vec<_> = audit_draft(&REQUIRED_CHECKS, &i)
            .iter()
            .map(|f| f.class)
            .collect();
        assert_eq!(
            classes,
            [
                CheckClass::SendWindow,
                CheckClass::DuplicateSend,
                CheckClass::CapLimit
            ]
        );
        assert!(audit_draft(&[CheckClass::WrongAmount], &i).is_empty());
        i.minute_of_day_wib = 8 * 60;
        assert!(audit_draft(&REQUIRED_CHECKS, &i)
            .iter()
            .all(|f| f.class != CheckClass::SendWindow));
    }

    #[test]
    fn day_rejects_dates_that_do_not_exist() {
        assert!(
            Day::new(2027, 2, 29).is_none()
                && Day::new(2028, 2, 29).is_some()
                && Day::new(2027, 13, 1).is_none()
        );
        assert_eq!(dates_in("30 Februari 2027 dan 2027-02-30"), vec![]);
    }

    #[test]
    fn profile_follows_the_sample_records_and_the_send_window() {
        let p = profile();
        assert_eq!(p.id, PACK_ID);
        assert_eq!(p.units, 10);
        // Ten rents from 1,250,000 to 1,700,000 in steps of 50,000 average 1,475,000.
        assert_eq!(p.usual_bill_rupiah, 1_475_000);
        assert_eq!(p.due_day, 1);
        assert_eq!(p.late_reminder_days, vec![3, 10]);
        assert_eq!(p.earliest_send_minute, EARLIEST_SEND_MINUTE);
        assert_eq!(
            (p.unit.en, p.person.id, p.bill.en),
            ("room", "penyewa", "rent")
        );
    }
}
