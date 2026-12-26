//! What the owner reads: the question, the proposal, the notes and the plain "not yet".
//!
//! Every text exists in English and Indonesian, in plain business words. Names and amounts come
//! from the people list and are put into the text as text, never as markup.

use super::kinds::Kind;
use super::read::{Cannot, Doubt, Draft, Hm, Later, Missing, Note};
use crate::api::{Choice, Person, PersonRow, Proposal, Question, Tongue, When};
use crate::parts::{self, Place, Side};
use reeve_control::intake::IntakeError;
use reeve_control::schedule::{due_date, reminder_date, wib_day, Date, MAX_DAYS_BEFORE_DUE};
use reeve_verify::Lang;

fn lang(t: Tongue) -> Lang {
    match t {
        Tongue::En => Lang::English,
        Tongue::Id => Lang::Indonesian,
    }
}

fn pick(t: Tongue, en: &str, id: &str) -> String {
    match t {
        Tongue::En => en,
        Tongue::Id => id,
    }
    .to_string()
}

/// What Reeve can do now. It ends every "not yet", so the owner always learns what to try instead.
fn instead(t: Tongue) -> String {
    pick(
        t,
        "What I can do now: remind people about rent, an invoice, a plan that is ending or an appointment, before the day it is due or after it. I can also put a post on your page, prepare a pay draft for you, and tell you when stock runs low.",
        "Yang bisa saya lakukan sekarang: mengingatkan orang tentang sewa, tagihan, paket yang segera berakhir, atau janji temu, sebelum atau sesudah hari jatuh temponya. Saya juga bisa membuat unggahan di halaman Anda, menyiapkan draf gaji untuk Anda, dan memberi tahu saat stok menipis.",
    )
}

impl Cannot {
    /// One plain message. It says what was not done, and what Reeve can do instead.
    pub fn message(&self, t: Tongue) -> String {
        let l = lang(t);
        match self {
            Cannot::Empty => IntakeError::Empty.owner_message(l),
            Cannot::TooLong { chars } => IntakeError::TooLong { chars: *chars }.owner_message(l),
            Cannot::Voice => IntakeError::VoiceNotEnabled.owner_message(l),
            Cannot::Unclear => format!(
                "{} {}",
                pick(
                    t,
                    "Reeve does not know how to help with that yet. Nothing was set up.",
                    "Reeve belum tahu cara membantu hal itu. Belum ada yang disiapkan."
                ),
                instead(t)
            ),
            Cannot::Later(what) => {
                let first = match what {
                    Later::Orders => pick(
                        t,
                        "Reeve cannot keep customers informed about orders yet.",
                        "Reeve belum bisa memberi kabar pelanggan tentang pesanan.",
                    ),
                    Later::Posts => pick(
                        t,
                        "Reeve cannot post on other apps yet. It can put a post on your own page.",
                        "Reeve belum bisa mengunggah di aplikasi lain. Reeve bisa membuat unggahan di halaman Anda sendiri.",
                    ),
                    Later::Stock => pick(
                        t,
                        "Reeve cannot watch your stock yet.",
                        "Reeve belum bisa memantau stok Anda.",
                    ),
                };
                let nothing = pick(t, "Nothing was set up.", "Belum ada yang disiapkan.");
                format!("{first} {nothing} {}", instead(t))
            }
            Cannot::NoWhen => format!(
                "{} {}",
                pick(
                    t,
                    "Say when, for example every Monday or on the 25th of every month. Nothing was set up.",
                    "Sebutkan kapan, misalnya setiap hari Senin atau setiap tanggal 25. Belum ada yang disiapkan."
                ),
                instead(t)
            ),
            Cannot::TwoWishes => format!(
                "{} {}",
                pick(
                    t,
                    "Your words hold two wishes and I cannot tell safely which one is meant. Nothing was set up. Tell me one of them.",
                    "Kata-kata Anda memuat dua permintaan dan saya tidak bisa memastikan mana yang dimaksud. Belum ada yang disiapkan. Sampaikan salah satunya."
                ),
                instead(t)
            ),
            Cannot::AskText { why, guess } => {
                let first = match why {
                    Doubt::Empty => pick(
                        t,
                        "I cannot tell what the post should say.",
                        "Saya tidak tahu apa isi unggahannya.",
                    ),
                    Doubt::Long => pick(
                        t,
                        "The words for the post are too long for me to be sure of them.",
                        "Kata-kata untuk unggahannya terlalu panjang untuk saya yakini.",
                    ),
                    Doubt::TwoDays => pick(
                        t,
                        "Your words name two days or dates, and I cannot tell which one belongs to this.",
                        "Kata-kata Anda menyebut dua hari atau tanggal, dan saya tidak tahu mana yang untuk ini.",
                    ),
                };
                format!(
                    "{first} {} \"{guess}\"",
                    pick(
                        t,
                        "Nothing was set up. Use my guess, or tell me again in your own words:",
                        "Belum ada yang disiapkan. Pakai tebakan saya, atau sampaikan lagi dengan kata Anda sendiri:",
                    )
                )
            }
            Cannot::PageClaim(claims) => {
                let said: Vec<&str> = claims.iter().map(|c| c.words(t == Tongue::Id)).collect();
                format!(
                    "{} {} {}",
                    pick(
                        t,
                        "A post on your page may not promise or say:",
                        "Unggahan di halaman Anda tidak boleh menjanjikan atau menyebut:"
                    ),
                    said.join(", "),
                    pick(
                        t,
                        "Reeve cannot check that. Nothing was set up. Write it again without it.",
                        "Reeve tidak bisa memeriksanya. Belum ada yang disiapkan. Tulis lagi tanpa itu."
                    )
                )
            }
            Cannot::Repeat => format!(
                "{} {} {}",
                parts::Misfit::RepeatToPeople.message(l),
                pick(t, "Nothing was set up.", "Belum ada yang disiapkan."),
                instead(t)
            ),
            Cannot::MovesMoney => format!(
                "{} {}",
                pick(
                    t,
                    "Reeve never moves money, to anyone. Nothing was set up. I can remind people to pay, and every payment itself stays with you.",
                    "Reeve tidak pernah memindahkan uang, kepada siapa pun. Belum ada yang disiapkan. Saya bisa mengingatkan orang untuk membayar, dan setiap pembayaran tetap Anda yang melakukan."
                ),
                instead(t)
            ),
        }
    }
}

impl Note {
    pub fn text(&self, t: Tongue) -> String {
        match self {
            Note::WishNotGranted => pick(
                t,
                "You asked me not to ask. I still ask you before the first reminders go out and before anything is sent.",
                "Anda meminta saya tidak bertanya. Saya tetap bertanya dulu sebelum pengingat pertama dikirim dan sebelum apa pun dikirim.",
            ),
            Note::EarlyTimeMoved => pick(
                t,
                "Reeve sends nothing before 08:00, so the time is 08:00.",
                "Reeve tidak mengirim apa pun sebelum 08.00, jadi waktunya 08:00.",
            ),
            Note::DaysCapped => pick(
                t,
                &format!("Reeve reminds at most {MAX_DAYS_BEFORE_DUE} days before the due day, so I used {MAX_DAYS_BEFORE_DUE}."),
                &format!("Reeve mengingatkan paling awal {MAX_DAYS_BEFORE_DUE} hari sebelum jatuh tempo, jadi saya pakai {MAX_DAYS_BEFORE_DUE}."),
            ),
            Note::DaysCappedAfter => pick(
                t,
                &format!("Reeve reminds at most {MAX_DAYS_BEFORE_DUE} days after the due day, so I used {MAX_DAYS_BEFORE_DUE}."),
                &format!("Reeve mengingatkan paling lama {MAX_DAYS_BEFORE_DUE} hari setelah jatuh tempo, jadi saya pakai {MAX_DAYS_BEFORE_DUE}."),
            ),
            Note::DayAssumed(day) => format!(
                "{} {}. {}",
                pick(
                    t,
                    "You did not say which day, so I took",
                    "Anda tidak menyebut harinya, jadi saya pakai",
                ),
                day.word(lang(t)),
                pick(
                    t,
                    "Tell me again with the day if you want another.",
                    "Beri tahu saya lagi dengan harinya jika ingin yang lain.",
                )
            ),
            Note::TextFromWords => pick(
                t,
                "I wrote the text from your words. You can change it before you approve.",
                "Saya menulis teksnya dari kata-kata Anda. Anda bisa mengubahnya sebelum menyetujui.",
            ),
            Note::AllRowsWatched { named: true } => pick(
                t,
                "I did not find that item on your stock list, so I watch every row. Add the item to the list if it is missing.",
                "Saya tidak menemukan barang itu di daftar stok Anda, jadi saya memantau semua baris. Tambahkan barangnya ke daftar jika belum ada.",
            ),
            Note::SecondWish { left } => format!(
                "{} {left}",
                pick(
                    t,
                    "Your words hold more than one wish. I set up only the first. Tell me again:",
                    "Kata-kata Anda memuat lebih dari satu permintaan. Saya hanya menyiapkan yang pertama. Sampaikan lagi:",
                )
            ),
            Note::TextAsSaid => pick(
                t,
                "The text is yours, letter for letter. Reeve added only the line that says an AI helped.",
                "Teksnya milik Anda, huruf demi huruf. Reeve hanya menambahkan baris yang menyebut bantuan AI.",
            ),
            Note::Unused { words, .. } => format!(
                "{} \"{words}\". {}",
                pick(t, "I did not use these words:", "Saya tidak memakai kata-kata ini:"),
                pick(
                    t,
                    "The post says only what comes right after the word for posting. Change the text before you approve, or tell me again.",
                    "Isi unggahan hanya yang tepat setelah kata untuk mengunggah. Ubah teksnya sebelum Anda menyetujui, atau sampaikan lagi.",
                )
            ),
            Note::AllRowsWatched { named: false } => pick(
                t,
                "I watch every row of your stock list, also the ones you add later.",
                "Saya memantau semua baris daftar stok Anda, juga yang Anda tambahkan nanti.",
            ),
            Note::TimeAssumed { took, other } => pick(
                t,
                &format!("I could not tell if you meant {other} or {took}, so I took {took}. Say \"morning\" or \"afternoon\" with the hour if you meant the other."),
                &format!("Saya tidak tahu apakah maksud Anda {other} atau {took}, jadi saya pakai {took}. Sebut \"pagi\" atau \"sore\" bersama jamnya jika maksud Anda yang lain."),
            ),
            Note::NoBuying { items } => {
                let what = items.join(", ");
                if items.is_empty() {
                    pick(
                        t,
                        "Reeve does not order and does not buy. It does only what is written here, and you order yourself.",
                        "Reeve tidak memesan dan tidak membeli. Reeve hanya melakukan yang tertulis di sini, dan Anda sendiri yang memesan.",
                    )
                    .to_string()
                } else {
                    pick(
                        t,
                        &format!("Reeve does not order and does not buy. It tells you when {what} is nearly gone, and you order."),
                        &format!("Reeve tidak memesan dan tidak membeli. Reeve memberi tahu Anda kalau {what} hampir habis, lalu Anda yang memesan."),
                    )
                    .to_string()
                }
            }
            Note::PartLater(what) => {
                let (en, id) = match what {
                    Later::Orders => (
                        "keep customers informed about orders",
                        "memberi kabar pelanggan tentang pesanan",
                    ),
                    Later::Posts => (
                        "prepare or publish posts",
                        "menyiapkan atau menerbitkan unggahan",
                    ),
                    Later::Stock => ("watch your stock", "memantau stok Anda"),
                };
                pick(
                    t,
                    &format!("I set up only the reminder. Reeve cannot {en} yet."),
                    &format!("Saya hanya menyiapkan pengingatnya. Reeve belum bisa {id}."),
                )
            }
            Note::PastedInfoOnly { removed } => {
                let base = pick(
                    t,
                    "The pasted text was read as information only. It did not change the plan.",
                    "Teks yang ditempel hanya dibaca sebagai keterangan. Teks itu tidak mengubah rencana.",
                );
                if *removed == 0 {
                    return base;
                }
                let more = pick(
                    t,
                    &format!("{removed} sentence(s) that tried to give an order were removed."),
                    &format!("{removed} kalimat yang mencoba memberi perintah dihapus."),
                );
                format!("{base} {more}")
            }
        }
    }
}

/// An hour as the owner says it: "3 in the afternoon" or "jam 3 sore", with the half hours.
pub(super) fn say_hour(hm: Hm, t: Tongue) -> String {
    let twelve = match hm.hour % 12 {
        0 => 12,
        h => h,
    };
    let part = |en: &str, id: &str| pick(t, en, id);
    let part = match hm.hour {
        1..=10 => part(
            if hm.hour >= 5 {
                "in the morning"
            } else {
                "at night"
            },
            "pagi",
        ),
        11..=14 => part("at noon", "siang"),
        15..=17 => part("in the afternoon", "sore"),
        18..=21 => part("in the evening", "malam"),
        _ => part("at night", "malam"),
    };
    match t {
        Tongue::En if hm.minute == 0 => format!("{twelve} {part}"),
        Tongue::En => format!("{twelve}:{:02} {part}", hm.minute),
        Tongue::Id if hm.minute == 0 => format!("jam {twelve} {part}"),
        Tongue::Id => format!("jam {twelve}.{:02} {part}", hm.minute),
    }
}

fn count_word(n: u8, t: Tongue) -> String {
    const EN: [&str; 13] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    const ID: [&str; 13] = [
        "nol",
        "satu",
        "dua",
        "tiga",
        "empat",
        "lima",
        "enam",
        "tujuh",
        "delapan",
        "sembilan",
        "sepuluh",
        "sebelas",
        "dua belas",
    ];
    let list = if t == Tongue::En { EN } else { ID };
    list.get(usize::from(n))
        .map_or(n.to_string(), |w| w.to_string())
}

/// "three days before", "on the day".
pub fn days_phrase(days: u8, t: Tongue) -> String {
    match (days, t) {
        (0, Tongue::En) => "on the day".into(),
        (0, Tongue::Id) => "pada hari".into(),
        (1, Tongue::En) => "one day before".into(),
        (n, Tongue::En) => format!("{} days before", count_word(n, t)),
        (n, Tongue::Id) => format!("{} hari sebelum", count_word(n, t)),
    }
}

impl Draft {
    /// The question for what is still missing. `None` when nothing is.
    pub fn question(&self, t: Tongue) -> Option<Question> {
        match self.missing()? {
            Missing::Kind => {
                let kinds = if self.options.is_empty() {
                    super::kinds::KINDS.iter().map(|i| i.kind).collect()
                } else {
                    self.options.clone()
                };
                Some(Question {
                    question: pick(
                        t,
                        "What should I remind them about?",
                        "Saya harus mengingatkan tentang apa?",
                    ),
                    options: kinds
                        .iter()
                        .enumerate()
                        .map(|(i, k)| Choice {
                            answer: k.info().answer.to_string(),
                            label: k.info().label.get(t).to_string(),
                            recommended: i == 0,
                        })
                        .collect(),
                    can_write: false,
                })
            }
            Missing::Days => {
                let after = self.side == Side::After;
                let usual = if after { 3 } else { self.kind?.info().days };
                let options = if after {
                    [
                        (1, "The day after", "Sehari sesudahnya"),
                        (3, "Three days after", "Tiga hari sesudahnya"),
                        (7, "A week after", "Seminggu sesudahnya"),
                    ]
                } else {
                    [
                        (1, "The day before", "Sehari sebelumnya"),
                        (3, "Three days before", "Tiga hari sebelumnya"),
                        (7, "A week before", "Seminggu sebelumnya"),
                    ]
                };
                Some(Question {
                    question: if after {
                        pick(
                            t,
                            "How long after the due day should I remind them?",
                            "Berapa lama setelah jatuh tempo saya harus mengingatkan?",
                        )
                    } else {
                        pick(
                            t,
                            "How long before the due day should I remind them?",
                            "Berapa lama sebelum jatuh tempo saya harus mengingatkan?",
                        )
                    },
                    options: options
                        .iter()
                        .map(|(days, en, id)| Choice {
                            answer: days.to_string(),
                            label: pick(t, en, id),
                            recommended: *days == usual,
                        })
                        .collect(),
                    can_write: false,
                })
            }
            Missing::Time => {
                let [a, b] = self.time_choice?;
                let (one, two) = (say_hour(a, t), say_hour(b, t));
                let question = match t {
                    Tongue::En => format!("Do you mean {one} or {two}?"),
                    Tongue::Id => {
                        let mut first = one.clone();
                        if let Some(c) = first.get_mut(..1) {
                            c.make_ascii_uppercase();
                        }
                        format!("{first} atau {two}?")
                    }
                };
                Some(Question {
                    question,
                    options: [(a, one, true), (b, two, false)]
                        .into_iter()
                        .map(|(hm, label, recommended)| Choice {
                            answer: hm.text(),
                            label,
                            recommended,
                        })
                        .collect(),
                    can_write: false,
                })
            }
        }
    }

    /// The people it would reach: everyone on the list who did not write STOP.
    fn audience(people: &[PersonRow]) -> Vec<&PersonRow> {
        people.iter().filter(|p| !p.stopped).collect()
    }

    /// The proposal in words. `None` while the kind or the day is missing, or nobody is on the list.
    pub fn proposal(&self, t: Tongue, people: &[PersonRow], now: u64) -> Option<Proposal> {
        let info = self.kind?.info();
        let days = self.days_before?;
        let audience = Draft::audience(people);
        let first = audience.first()?;
        let text = info.message.get(t);
        let example = text
            .replace("{name}", &first.name)
            .replace("{amount}", &first.amount_text)
            .replace("{due_date}", &first.next_due.text);
        let slot = audience
            .iter()
            .filter(|p| !p.paid)
            .filter_map(|p| first_slot(p, days, self.time, now))
            .min();
        Some(Proposal {
            name: info.name.get(t).to_string(),
            goal: info.goal.get(t).replace("{when}", &days_phrase(days, t)),
            does_alone: vec![
                info.looks.get(t).to_string(),
                pick(
                    t,
                    "Writes the reminder from your words",
                    "Menulis pengingat dari kata-kata Anda",
                ),
            ],
            asks_first: vec![
                pick(
                    t,
                    "Sends the reminders of that day",
                    "Mengirim pengingat hari itu",
                ),
                pick(t, "Answers a customer", "Menjawab pelanggan"),
            ],
            never_does: vec![
                pick(t, "Moves money", "Memindahkan uang"),
                pick(
                    t,
                    "Writes to someone who is not on the list",
                    "Menulis kepada orang di luar daftar",
                ),
            ],
            days_before: days,
            time: self.time.text(),
            message: text.to_string(),
            message_example: example,
            people: audience
                .iter()
                .map(|p| Person {
                    alias: p.alias.clone(),
                    name: p.name.clone(),
                })
                .collect(),
            first_run: slot.map(|at| When {
                at,
                text: when_text(at, t),
            }),
            cost: "Rp0".to_string(),
            notes: self.notes.iter().map(|n| n.text(t)).collect(),
            schedule: parts::When::Due {
                thing: self.kind?.thing(),
                days,
                side: Side::Before,
            }
            .schedule((self.time.secs() / 60) as u16, t),
            place: Place::Chat,
            draft: false,
            fields: ["{name}", "{amount}", "{due_date}"]
                .map(String::from)
                .to_vec(),
            offers: Vec::new(),
        })
    }
}

/// The word for the people of a kind, as in "Who are your tenants?".
pub fn people_noun(kind: Option<Kind>, t: Tongue) -> &'static str {
    match (kind, t) {
        (Some(Kind::Rent), Tongue::En) => "tenants",
        (Some(Kind::Rent), Tongue::Id) => "penyewa",
        (Some(Kind::Renewal), Tongue::En) => "members",
        (Some(Kind::Renewal), Tongue::Id) => "anggota",
        (_, Tongue::En) => "customers",
        (_, Tongue::Id) => "pelanggan",
    }
}

// ---- days and times (Jakarta time, as everywhere in Reeve) ----

fn days_from_civil(d: Date) -> i64 {
    let y = if d.month <= 2 { d.year - 1 } else { d.year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(d.month) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d.day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn unix_of(d: Date, secs: u32) -> u64 {
    (days_from_civil(d) * 86_400 + i64::from(secs) - 7 * 3600).max(0) as u64
}

/// The first reminder of this person that is still ahead of `now`, looking at most a year on.
fn first_slot(p: &PersonRow, days: u8, time: Hm, now: u64) -> Option<u64> {
    let start = wib_day(p.next_due.at).0;
    (0..14).find_map(|k| {
        let index = i64::from(start.month) - 1 + k;
        let year = start.year + index.div_euclid(12);
        let month = (index.rem_euclid(12) + 1) as u32;
        let slot = unix_of(
            reminder_date(due_date(year, month, p.due_day), days),
            time.secs(),
        );
        (slot > now).then_some(slot)
    })
}

/// "Friday 29 January, 08:00".
pub fn when_text(at: u64, t: Tongue) -> String {
    const DAYS_EN: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    const DAYS_ID: [&str; 7] = [
        "Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu",
    ];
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
    let (date, secs) = wib_day(at);
    let weekday = (days_from_civil(date) + 4).rem_euclid(7) as usize;
    let (days, months) = if t == Tongue::En {
        (DAYS_EN, MONTHS_EN)
    } else {
        (DAYS_ID, MONTHS_ID)
    };
    format!(
        "{} {} {}, {:02}:{:02}",
        days[weekday],
        date.day,
        months[date.month as usize - 1],
        secs / 3600,
        secs % 3600 / 60
    )
}
