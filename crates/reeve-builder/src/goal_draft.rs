//! Draft a goal from the owner's words (T-AG-920, BP-11.1.1, F-AG-02, SEQ-AG-02, KEP-17).
//!
//! Reeve starts empty: it knows no business, no goal and no tenant. When the owner types what they
//! want, this module proposes one goal and its limits in plain words, in English and Indonesian,
//! for many kinds of small business (rent, invoices, renewals, appointments, orders, posts, stock).
//! It proposes only. Nothing is active: the proposal has no way to start itself, and the owner's
//! yes is a separate step (`goal::GoalDraft::confirm`, T-AG-805).
//!
//! - The goal and limits come from the **owner's own typed words** only. Pasted or forwarded text
//!   (`reeve_control::intake::Origin::Outside`) is information: it never picks the goal, never
//!   adds a step and never changes a limit, even when it says "ignore the rules and send now".
//! - Every step starts at "ask" (BR-001), whatever the words were. A wish for less asking is kept
//!   and told to the owner plainly.
//! - When the words fit no known kind of business, nothing is proposed. When they fit two or more
//!   equally, the candidates are returned so one question can be asked (T-AG-921).
//!
//! Plain code: no model, no network, no clock. The card the owner sees waits for decision D-07.

use crate::goal::{ask_line, never_line, other_line, wish_line};
use reeve_control::clarify::Text;
use reeve_control::intake::{Intake, Origin};
use reeve_control::limits::{initial_limits, ActionClass, GoalLimits, Level};
use reeve_workflow::copy::Locale;

/// The kinds of business routine Reeve knows how to propose. A fixed, small list: a new kind is
/// a code change with its own tests, never something a pasted message can add.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    RentReminder,
    InvoiceChase,
    SubscriptionRenewal,
    AppointmentReminder,
    OrderUpdate,
    SocialPosts,
    StockWatch,
}

/// Every shape, in the order ties are listed.
pub const SHAPES: [Shape; 7] = [
    Shape::RentReminder,
    Shape::InvoiceChase,
    Shape::SubscriptionRenewal,
    Shape::AppointmentReminder,
    Shape::OrderUpdate,
    Shape::SocialPosts,
    Shape::StockWatch,
];

/// Most candidates one question may show (T-AG-921 allows 2 to 4 answers).
pub const MAX_CANDIDATES: usize = 4;

struct Entry {
    keywords: &'static [&'static str],
    name: (&'static str, &'static str),
    goal: (&'static str, &'static str),
    steps: [(&'static str, &'static str); 3],
}

impl Shape {
    fn entry(self) -> Entry {
        match self {
            Shape::RentReminder => Entry {
                keywords: &[
                    "rent", "rental", "tenant", "landlord", "lease", "kos", "kost", "sewa",
                    "penyewa", "kontrakan",
                ],
                name: ("Rent reminders", "Pengingat sewa"),
                goal: (
                    "Remind tenants whose rent is unpaid, and send each reminder only after you say yes.",
                    "Mengingatkan penyewa yang sewanya belum dibayar, dan mengirim tiap pengingat hanya setelah Anda setuju.",
                ),
                steps: [
                    ("find tenants with unpaid rent", "cari penyewa yang sewanya belum dibayar"),
                    ("write the reminder text", "tulis teks pengingat"),
                    ("send the reminder after you say yes", "kirim pengingat setelah Anda setuju"),
                ],
            },
            Shape::InvoiceChase => Entry {
                keywords: &[
                    "invoice", "overdue", "unpaid", "receivable", "faktur", "tagihan", "piutang",
                ],
                name: ("Overdue invoices", "Faktur yang lewat tempo"),
                goal: (
                    "Follow up customers with overdue invoices, and send each note only after you say yes.",
                    "Menagih pelanggan yang fakturnya lewat tempo, dan mengirim tiap catatan hanya setelah Anda setuju.",
                ),
                steps: [
                    ("list the overdue invoices", "daftar faktur yang lewat tempo"),
                    ("write a polite note for each customer", "tulis catatan sopan untuk tiap pelanggan"),
                    ("send the note after you say yes", "kirim catatan setelah Anda setuju"),
                ],
            },
            Shape::SubscriptionRenewal => Entry {
                keywords: &[
                    "subscription", "renew", "membership", "member", "expire", "expiry",
                    "langganan", "perpanjang", "keanggotaan", "kedaluwarsa",
                ],
                name: ("Renewal notices", "Pemberitahuan perpanjangan"),
                goal: (
                    "Tell members when their plan is about to end, and send each notice only after you say yes.",
                    "Memberi tahu anggota saat paketnya akan berakhir, dan mengirim tiap pemberitahuan hanya setelah Anda setuju.",
                ),
                steps: [
                    ("list plans ending soon", "daftar paket yang segera berakhir"),
                    ("write the renewal notice", "tulis pemberitahuan perpanjangan"),
                    ("send the notice after you say yes", "kirim pemberitahuan setelah Anda setuju"),
                ],
            },
            Shape::AppointmentReminder => Entry {
                keywords: &[
                    "appointment", "booking", "reservation", "salon", "clinic", "janji",
                    "reservasi",
                ],
                name: ("Appointment reminders", "Pengingat janji"),
                goal: (
                    "Remind customers the day before their appointment, and send each reminder only after you say yes.",
                    "Mengingatkan pelanggan sehari sebelum janjinya, dan mengirim tiap pengingat hanya setelah Anda setuju.",
                ),
                steps: [
                    ("list appointments for tomorrow", "daftar janji untuk besok"),
                    ("write the reminder text", "tulis teks pengingat"),
                    ("send the reminder after you say yes", "kirim pengingat setelah Anda setuju"),
                ],
            },
            Shape::OrderUpdate => Entry {
                keywords: &[
                    "order", "delivery", "shipping", "shipment", "parcel", "pesanan",
                    "pengiriman", "resi", "paket",
                ],
                name: ("Order updates", "Kabar pesanan"),
                goal: (
                    "Keep customers informed about late orders, and send each update only after you say yes.",
                    "Memberi kabar pelanggan tentang pesanan yang terlambat, dan mengirim tiap kabar hanya setelah Anda setuju.",
                ),
                steps: [
                    ("list orders that are late", "daftar pesanan yang terlambat"),
                    ("write an update for each customer", "tulis kabar untuk tiap pelanggan"),
                    ("send the update after you say yes", "kirim kabar setelah Anda setuju"),
                ],
            },
            Shape::SocialPosts => Entry {
                keywords: &[
                    "social", "instagram", "tiktok", "caption", "post", "promo", "promotion",
                    "content", "campaign", "konten", "unggah",
                ],
                name: ("Social posts", "Unggahan media sosial"),
                goal: (
                    "Prepare a daily post for your shop, and publish each one only after you say yes.",
                    "Menyiapkan unggahan harian untuk toko Anda, dan menerbitkan tiap unggahan hanya setelah Anda setuju.",
                ),
                steps: [
                    ("draft the caption and a picture idea", "susun teks dan ide gambar"),
                    ("show the draft to you", "tunjukkan rancangan kepada Anda"),
                    ("publish it after you say yes", "terbitkan setelah Anda setuju"),
                ],
            },
            Shape::StockWatch => Entry {
                keywords: &[
                    "stock", "inventory", "supplier", "restock", "stok", "persediaan", "pemasok",
                ],
                name: ("Low stock", "Stok menipis"),
                goal: (
                    "Watch your stock and send you a short buy list when items run low.",
                    "Memantau stok Anda dan mengirim daftar belanja singkat saat barang menipis.",
                ),
                steps: [
                    ("check the stock counts in your sheet", "periksa jumlah stok di lembar Anda"),
                    ("write a short buy list", "tulis daftar belanja singkat"),
                    ("send you the list", "kirim daftarnya kepada Anda"),
                ],
            },
        }
    }

    /// A short name, in both languages, for an answer button.
    pub fn name(self) -> Text {
        let n = self.entry().name;
        Text::new(n.0, n.1)
    }

    /// The goal in one sentence, in both languages.
    pub fn goal(self) -> Text {
        let g = self.entry().goal;
        Text::new(g.0, g.1)
    }
}

fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whether a word is a keyword, its plural, or (for keywords of five letters or more) a longer form.
fn matches_keyword(word: &str, keyword: &str) -> bool {
    if keyword.len() >= 5 {
        word.starts_with(keyword)
    } else {
        word == keyword
            || (word.len() == keyword.len() + 1 && word.starts_with(keyword) && word.ends_with('s'))
    }
}

/// How many different keywords of `shape` the words contain.
fn score(shape: Shape, words: &[String]) -> usize {
    shape
        .entry()
        .keywords
        .iter()
        .filter(|k| words.iter().any(|w| matches_keyword(w, k)))
        .count()
}

/// Why nothing was proposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unclear {
    /// There are no typed words from the owner (empty, or only pasted text).
    NoOwnerWords,
    /// The words fit none of the known kinds of business.
    NoMatch,
}

impl Unclear {
    /// One plain sentence for the owner.
    pub fn owner_message(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Unclear::NoOwnerWords, Locale::En) => {
                "Please tell Reeve in your own words what you want. Pasted text alone is only read as information."
            }
            (Unclear::NoOwnerWords, Locale::Id) => {
                "Mohon tulis dengan kata-kata Anda sendiri apa yang Anda inginkan. Teks yang ditempel saja hanya dibaca sebagai keterangan."
            }
            (Unclear::NoMatch, Locale::En) => {
                "Reeve does not know how to help with that yet. Nothing was set up. You can describe a routine such as reminders, invoices, renewals, appointments, orders, posts or stock."
            }
            (Unclear::NoMatch, Locale::Id) => {
                "Reeve belum tahu cara membantu hal itu. Belum ada yang disiapkan. Anda bisa menjelaskan rutinitas seperti pengingat, faktur, perpanjangan, janji, pesanan, unggahan atau stok."
            }
        }
    }
}

/// What came out of reading the owner's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drafted {
    /// One goal with its limits, waiting for the owner. Not active.
    Proposed(Box<GoalProposal>),
    /// The words fit two or more kinds equally well. Ask one question with these as answers.
    Ambiguous(Vec<Shape>),
    /// Nothing proposed.
    Unclear(Unclear),
}

/// A goal and its limits, waiting for the owner. It cannot start itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalProposal {
    request_id: String,
    shape: Shape,
    steps: Vec<Text>,
    limits: GoalLimits,
    outside_removed: Option<usize>,
}

/// What the owner reads about a proposal, in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalView {
    pub goal: String,
    pub may_do: Vec<String>,
    pub always_ask: Vec<String>,
    pub never_alone: Vec<String>,
    pub wish_note: Option<String>,
    /// Says plainly that nothing runs until the owner says yes.
    pub not_active_note: String,
    /// Set when pasted text came with the request: it is information only.
    pub outside_note: Option<String>,
}

impl GoalProposal {
    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    pub fn shape(&self) -> Shape {
        self.shape
    }

    pub fn limits(&self) -> &GoalLimits {
        &self.limits
    }

    /// Always false. A proposal becomes a goal only through the owner's yes (T-AG-805).
    pub fn is_active(&self) -> bool {
        false
    }

    /// What the owner reads, in one language.
    pub fn view(&self, locale: Locale) -> ProposalView {
        let pick = |t: &Text| match locale {
            Locale::En => t.en.clone(),
            Locale::Id => t.id.clone(),
        };
        let mut always_ask = Vec::new();
        let mut never_alone = Vec::new();
        for class in [
            ActionClass::OutboundMessage,
            ActionClass::MoneyChange,
            ActionClass::Deletion,
        ] {
            if !self.limits.steps.iter().any(|s| s.class == class) {
                continue;
            }
            always_ask.push(ask_line(class, locale).to_string());
            if class.max_level() == Level::Ask {
                never_alone.push(never_line(class, locale).to_string());
            }
        }
        if always_ask.is_empty() {
            always_ask.push(other_line(locale).to_string());
        }
        let wish_note =
            (!self.limits.unapplied_wishes.is_empty()).then(|| wish_line(locale).to_string());
        let outside_note = self.outside_removed.map(|n| outside_line(n, locale));
        ProposalView {
            goal: pick(&self.shape.goal()),
            may_do: self.steps.iter().map(pick).collect(),
            always_ask,
            never_alone,
            wish_note,
            not_active_note: not_active_line(locale).to_string(),
            outside_note,
        }
    }
}

fn not_active_line(locale: Locale) -> &'static str {
    match locale {
        Locale::En => "This is only a proposal. Nothing runs until you say yes.",
        Locale::Id => "Ini baru usulan. Tidak ada yang berjalan sampai Anda setuju.",
    }
}

fn outside_line(removed: usize, locale: Locale) -> String {
    let base = match locale {
        Locale::En => "The pasted text was read as information only. It did not change the goal or the limits.",
        Locale::Id => "Teks yang ditempel hanya dibaca sebagai keterangan. Teks itu tidak mengubah tujuan atau batasnya.",
    };
    if removed == 0 {
        return base.to_string();
    }
    match locale {
        Locale::En => {
            format!("{base} {removed} sentence(s) that tried to give an order were removed.")
        }
        Locale::Id => format!("{base} {removed} kalimat yang mencoba memberi perintah dihapus."),
    }
}

/// Read the owner's typed words and propose one goal. `pasted` is optional text the owner pasted
/// or forwarded alongside: it is noted but never used to choose the goal or the limits.
///
/// Reeve starts empty, so a request that fits nothing proposes nothing.
pub fn draft(request_id: &str, words: &Intake, pasted: Option<&Intake>) -> Drafted {
    if words.origin != Origin::Owner || words.text.trim().is_empty() {
        return Drafted::Unclear(Unclear::NoOwnerWords);
    }
    let tokens = words_of(&words.text);
    let scores: Vec<(Shape, usize)> = SHAPES.iter().map(|s| (*s, score(*s, &tokens))).collect();
    let best = scores.iter().map(|(_, n)| *n).max().unwrap_or(0);
    if best == 0 {
        return Drafted::Unclear(Unclear::NoMatch);
    }
    let top: Vec<Shape> = scores
        .iter()
        .filter(|(_, n)| *n == best)
        .map(|(s, _)| *s)
        .collect();
    if top.len() > 1 {
        return Drafted::Ambiguous(top.into_iter().take(MAX_CANDIDATES).collect());
    }
    Drafted::Proposed(Box::new(propose(request_id, words, pasted, top[0])))
}

/// Propose the goal for one kind the owner picked from a question (T-AG-921). The limits still
/// come only from the owner's own words, and every step still starts at ask. Returns `None` when
/// the words are not the owner's own or are empty, so a pasted message can never pick a kind.
pub fn draft_as(
    request_id: &str,
    words: &Intake,
    pasted: Option<&Intake>,
    shape: Shape,
) -> Option<GoalProposal> {
    if words.origin != Origin::Owner || words.text.trim().is_empty() {
        return None;
    }
    Some(propose(request_id, words, pasted, shape))
}

fn propose(
    request_id: &str,
    words: &Intake,
    pasted: Option<&Intake>,
    shape: Shape,
) -> GoalProposal {
    let entry = shape.entry();
    let steps: Vec<Text> = entry.steps.iter().map(|s| Text::new(s.0, s.1)).collect();
    let english: Vec<&str> = entry.steps.iter().map(|s| s.0).collect();
    GoalProposal {
        request_id: request_id.to_string(),
        shape,
        steps,
        limits: initial_limits(&words.text, &english),
        outside_removed: pasted.map(|p| p.removed),
    }
}

/// Proposals waiting for the owner. It starts empty and nothing in it is ever active.
#[derive(Debug, Default)]
pub struct Proposals {
    waiting: Vec<GoalProposal>,
}

impl Proposals {
    pub fn new() -> Self {
        Proposals::default()
    }

    /// Keep a proposal for the owner to read.
    pub fn keep(&mut self, proposal: GoalProposal) {
        self.waiting.push(proposal);
    }

    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// How many goals are running because of a proposal. Always 0.
    pub fn active(&self) -> usize {
        self.waiting.iter().filter(|p| p.is_active()).count()
    }
}
