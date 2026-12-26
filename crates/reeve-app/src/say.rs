//! What an automation does, in plain words, for every kind (T-WF-954). The proposal, the approval
//! card, the card of a run and the day all say it from here.

use crate::api::Tongue;
use crate::parts::{Place, What, When, PAGE};
use crate::plan::{Both, Plan};
use crate::words::pick;

/// What a run of this plan makes, without when: "writes a reminder for everyone who has not paid".
fn makes(plan: &Plan) -> (&'static str, &'static str) {
    match (&plan.parts.when, &plan.parts.what, plan.parts.place) {
        (_, _, Place::Chat) => (
            "writes a reminder for everyone who has not paid",
            "menulis pengingat untuk semua yang belum bayar",
        ),
        (_, _, Place::Page) => (
            "prepares a post for your page",
            "menyiapkan unggahan untuk halaman Anda",
        ),
        (When::Due { .. }, _, _) => (
            "tells you who has not paid",
            "memberi tahu Anda siapa yang belum bayar",
        ),
        (When::Low { .. }, _, _) => (
            "tells you what is running out",
            "memberi tahu Anda apa yang hampir habis",
        ),
        (_, What::Draft { .. }, _) => ("prepares a draft for you", "menyiapkan draf untuk Anda"),
        _ => ("reminds you", "mengingatkan Anda"),
    }
}

/// "Three days before the rent is due, at 08:00: writes a reminder for everyone who has not paid".
pub(crate) fn what_it_does(plan: &Plan, t: Tongue) -> String {
    what_it_does_at(plan, plan.parts.minute, t)
}

fn what_it_does_at(plan: &Plan, minute: u16, t: Tongue) -> String {
    let when = plan.parts.when.schedule(minute, t).text;
    let (en, id) = makes(plan);
    format!("{when}: {}", pick(t, en, id))
}

fn list(t: Tongue, all: &[(&str, &str)]) -> Vec<String> {
    all.iter().map(|(en, id)| pick(t, en, id).into()).collect()
}

/// The lines under an automation on the day.
pub(crate) fn does(plan: &Plan, t: Tongue, by_hand: bool) -> Vec<String> {
    let mut lines = vec![what_it_does(plan, t)];
    lines.extend(match plan.parts.place {
        Place::Chat if by_hand => list(
            t,
            &[
                (
                    "Gets the reminders of that day ready for you to send",
                    "Menyiapkan pengingat hari itu untuk Anda kirim",
                ),
                ("Answers a customer", "Menjawab pelanggan"),
            ],
        ),
        Place::Chat => list(
            t,
            &[
                (
                    "Asks you before each run",
                    "Bertanya kepada Anda sebelum setiap pengiriman",
                ),
                (
                    "Shows you every answer",
                    "Menunjukkan setiap balasan kepada Anda",
                ),
            ],
        ),
        Place::Page => list(
            t,
            &[(
                "Asks you before each post",
                "Bertanya kepada Anda sebelum setiap unggahan",
            )],
        ),
        Place::Inbox => list(t, &[("Goes to you only", "Hanya untuk Anda")]),
    });
    lines
}

/// The same once it may send the usual ones by itself (KEP-30).
pub(crate) fn does_by_itself(plan: &Plan, t: Tongue) -> Vec<String> {
    let mut lines = vec![what_it_does_at(
        plan,
        crate::who_paid::minute_alone(plan),
        t,
    )];
    if crate::who_paid::about_money(plan) {
        lines.extend(list(
            t,
            &[(
                "Asks you that morning who has paid",
                "Pagi harinya bertanya siapa yang sudah bayar",
            )],
        ));
    }
    lines.extend(list(
        t,
        &[
            (
                "Sends the usual ones by itself and asks about the rest",
                "Mengirim yang biasa sendiri dan bertanya untuk sisanya",
            ),
            (
                "Shows you every answer",
                "Menunjukkan setiap balasan kepada Anda",
            ),
        ],
    ));
    lines
}

pub(crate) fn does_alone(plan: &Plan, t: Tongue) -> Vec<String> {
    let look = match (&plan.parts.when, &plan.parts.what) {
        (_, What::Draft { .. }) => (
            "Reads your pay list and adds it up",
            "Membaca daftar gaji Anda dan menjumlahkannya",
        ),
        (When::Due { .. }, _) => ("Looks who has not paid", "Melihat siapa yang belum bayar"),
        (When::Low { .. }, _) => (
            "Compares your stock list with its limits",
            "Membandingkan daftar stok Anda dengan batasnya",
        ),
        _ => ("Watches the day", "Memperhatikan harinya"),
    };
    let write = match plan.parts.place {
        Place::Chat => (
            "Writes the reminder from your words",
            "Menulis pengingat dari kata-kata Anda",
        ),
        Place::Page => (
            "Prepares the post from your text",
            "Menyiapkan unggahan dari teks Anda",
        ),
        Place::Inbox => (
            "Puts the text in your decision inbox",
            "Menaruh teksnya di kotak keputusan Anda",
        ),
    };
    list(t, &[look, write])
}

pub(crate) fn asks_first(plan: &Plan, t: Tongue) -> Vec<String> {
    match plan.parts.place {
        Place::Chat => list(
            t,
            &[
                (
                    "Sends the reminders of that day",
                    "Mengirim pengingat hari itu",
                ),
                ("Answers a customer", "Menjawab pelanggan"),
            ],
        ),
        Place::Page => list(
            t,
            &[(
                "Puts the post on your page",
                "Memasang unggahan di halaman Anda",
            )],
        ),
        Place::Inbox => Vec::new(),
    }
}

pub(crate) fn never_does(plan: &Plan, t: Tongue) -> Vec<String> {
    let money = match plan.parts.what {
        What::Draft { .. } => (
            "Pays anyone or moves money",
            "Membayar siapa pun atau memindahkan uang",
        ),
        What::Text { .. } => ("Moves money", "Memindahkan uang"),
    };
    let reach = match plan.parts.place {
        Place::Chat => (
            "Writes to someone who is not on the list",
            "Menulis kepada orang di luar daftar",
        ),
        Place::Page => (
            "Posts a text you have not seen",
            "Memasang teks yang belum Anda lihat",
        ),
        Place::Inbox => (
            "Shows this to anyone but you",
            "Menunjukkan ini ke orang selain Anda",
        ),
    };
    list(t, &[money, reach])
}

/// Said in place of a first run when none is in sight.
pub(crate) fn nothing_soon(plan: &Plan) -> Both {
    match plan.parts.when {
        When::Low { .. } => Both::new(
            "Nothing is at its limit now.",
            "Belum ada yang sampai di batasnya.",
        ),
        _ => Both::new(
            "Nobody on the list is due soon.",
            "Belum ada yang jatuh tempo dalam waktu dekat.",
        ),
    }
}

/// The words of the approval card that differ by where it goes.
pub(crate) struct About {
    pub readers: Both,
    pub reason: Both,
    pub risk: Both,
    pub explain: Both,
}

pub(crate) fn approval(place: Place, names: &str, by_hand: bool) -> About {
    match place {
        Place::Chat if by_hand => About {
            readers: Both::new(names, names),
            reason: Both::new(
                "It does what you wrote, and it asks you again before every run.",
                "Ini sesuai yang Anda tulis, dan Reeve bertanya lagi setiap kali.",
            ),
            risk: Both::new(
                "A wrong amount or day in your list would be in the draft you see before you send it.",
                "Jumlah atau tanggal yang salah di daftar Anda akan muncul di rancangan yang Anda lihat sebelum Anda mengirimnya.",
            ),
            explain: Both::new(
                "Reeve looks at your list each day and gets the reminders of that day ready. You send each one yourself. It only writes to the people named here, with this message.",
                "Reeve melihat daftar Anda setiap hari dan menyiapkan pengingat hari itu. Anda sendiri yang mengirim tiap pesan. Reeve hanya menulis untuk orang yang disebut di sini, dengan pesan ini.",
            ),
        },
        Place::Chat => About {
            readers: Both::new(names, names),
            reason: Both::new(
                "It does what you wrote, and it asks you again before every run.",
                "Ini sesuai yang Anda tulis, dan Reeve bertanya lagi sebelum setiap pengiriman.",
            ),
            risk: Both::new(
                "A wrong amount or day in your list would be in the draft you see before it is sent.",
                "Jumlah atau tanggal yang salah di daftar Anda akan muncul di rancangan yang Anda lihat sebelum dikirim.",
            ),
            explain: Both::new(
                "Reeve looks at your list each day and prepares the reminders of that day. It can only reach the people named here, with this message. Your answers to these customers go out under the same approval.",
                "Reeve melihat daftar Anda setiap hari dan menyiapkan pengingat hari itu. Reeve hanya bisa menghubungi orang yang disebut di sini, dengan pesan ini. Jawaban Anda kepada mereka terkirim di bawah persetujuan yang sama.",
            ),
        },
        Place::Page => About {
            readers: Both::new(
                "Everyone who opens your page",
                "Semua orang yang membuka halaman Anda",
            ),
            reason: Both::new(
                "It does what you wrote, and it asks you again before every post.",
                "Ini sesuai yang Anda tulis, dan Reeve bertanya lagi sebelum setiap unggahan.",
            ),
            risk: Both::new(
                "What is on the page can be read by everyone. You see each post before it goes there.",
                "Yang ada di halaman bisa dibaca semua orang. Anda melihat setiap unggahan sebelum dipasang.",
            ),
            explain: Both::new(
                "On its days, Reeve prepares the post from this text. It can only put it on your page, nowhere else.",
                "Pada harinya, Reeve menyiapkan unggahan dari teks ini. Reeve hanya bisa memasangnya di halaman Anda, tidak di tempat lain.",
            ),
        },
        Place::Inbox => About {
            readers: Both::new("You only", "Hanya Anda"),
            reason: Both::new(
                "It does what you wrote, and it goes to nobody but you.",
                "Ini sesuai yang Anda tulis, dan hanya untuk Anda.",
            ),
            risk: Both::new(
                "It is as right as the lists it comes from.",
                "Isinya sebenar daftar asalnya.",
            ),
            explain: Both::new(
                "Reeve puts the text in this inbox. It cannot send it to anyone, and it moves no money.",
                "Reeve menaruh teksnya di kotak ini. Reeve tidak bisa mengirimnya ke siapa pun, dan tidak memindahkan uang.",
            ),
        },
    }
}

/// The question of the card of one run.
pub(crate) fn run_question(first_reader: &str, count: usize, by_hand: bool) -> Both {
    match (first_reader, count) {
        (PAGE, _) if by_hand => run_question(PAGE, count, false),
        (_, 1) if by_hand => Both::new("Get this message ready?", "Siapkan pesan ini?"),
        (_, n) if by_hand => Both {
            en: format!("Get these {n} messages ready?"),
            id: format!("Siapkan {n} pesan ini?"),
        },
        (PAGE, _) => Both::new(
            "Put this post on your page?",
            "Pasang unggahan ini di halaman Anda?",
        ),
        (_, 1) => Both::new("Send this message?", "Kirim pesan ini?"),
        (_, n) => Both {
            en: format!("Send these {n} messages?"),
            id: format!("Kirim {n} pesan ini?"),
        },
    }
}

/// The words of the card of one run that differ by where it goes.
pub(crate) struct Run {
    pub reason: (&'static str, &'static str),
    pub impact: (&'static str, &'static str),
    pub risk: (&'static str, &'static str),
    pub explain: (&'static str, &'static str),
    pub yes: (&'static str, &'static str),
    pub no: (&'static str, &'static str),
    pub silent: (&'static str, &'static str),
}

pub(crate) fn run(on_page: bool, by_hand: bool) -> Run {
    if by_hand && !on_page {
        return Run {
            impact: (
                "Ten minutes after your yes this exact message is ready for you to send.",
                "Sepuluh menit setelah Anda setuju, pesan ini siap untuk Anda kirim.",
            ),
            risk: (
                "If someone paid and it is not marked yet, a reminder is ready that is not needed.",
                "Jika ada yang sudah bayar tetapi belum ditandai, tersiap pengingat yang tidak perlu.",
            ),
            yes: ("Get them ready", "Siapkan"),
            no: ("Not these", "Jangan siapkan"),
            silent: ("No message is prepared.", "Tidak ada pesan yang disiapkan."),
            ..run(false, false)
        };
    }
    if on_page {
        return Run {
            reason: (
                "It is the day you chose for this post.",
                "Hari ini hari yang Anda pilih untuk unggahan ini.",
            ),
            impact: (
                "Exactly this text goes on your page ten minutes after your yes.",
                "Persis teks ini tampil di halaman Anda sepuluh menit setelah Anda setuju.",
            ),
            risk: (
                "Everyone who opens the page can read it.",
                "Semua orang yang membuka halaman bisa membacanya.",
            ),
            explain: (
                "The message is the one you approved. Reeve only fills in the date.",
                "Teksnya yang Anda setujui. Reeve hanya mengisi tanggalnya.",
            ),
            yes: ("Post it", "Pasang"),
            no: ("Not today", "Jangan hari ini"),
            silent: ("Nothing is posted.", "Tidak ada yang dipasang."),
        };
    }
    Run {
        reason: (
            "They are due and not marked as paid.",
            "Mereka jatuh tempo dan belum ditandai lunas.",
        ),
        impact: (
            "They get exactly this message ten minutes after your yes.",
            "Mereka menerima persis pesan ini sepuluh menit setelah Anda setuju.",
        ),
        risk: (
            "If someone paid and it is not marked yet, they get a reminder they do not need.",
            "Jika ada yang sudah bayar tetapi belum ditandai, mereka menerima pengingat yang tidak perlu.",
        ),
        explain: (
            "The names, amounts and days come from your people list. The message is the one you approved.",
            "Nama, jumlah, dan tanggal berasal dari daftar orang Anda. Teksnya yang Anda setujui.",
        ),
        yes: ("Send", "Kirim"),
        no: ("Don't send", "Jangan kirim"),
        silent: ("Nothing is sent.", "Tidak ada yang dikirim."),
    }
}
