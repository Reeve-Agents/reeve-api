//! The kinds of automation "Tell Reeve" can propose. This table is the one place that lists them.
//!
//! The first slice has one family: a reminder about something with a due day (rent, an invoice, a
//! plan that is ending, an appointment). A second family is a new table next to this one; the code
//! that reads the owner's words and the code that draws the proposal only ask this table.

use crate::api::Tongue;
use crate::plan::Both;
use reeve_builder::goal_draft::Shape;
use serde::{Deserialize, Serialize};

/// What the reminder is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Rent,
    Invoice,
    Renewal,
    Appointment,
}

/// A text in both languages.
#[derive(Debug, Clone, Copy)]
pub struct Pair {
    pub en: &'static str,
    pub id: &'static str,
}

impl Pair {
    pub fn get(self, tongue: Tongue) -> &'static str {
        match tongue {
            Tongue::En => self.en,
            Tongue::Id => self.id,
        }
    }
}

const fn pair(en: &'static str, id: &'static str) -> Pair {
    Pair { en, id }
}

/// Everything that differs between the kinds.
#[derive(Debug)]
pub struct Info {
    pub kind: Kind,
    /// The kind the words are matched against (`reeve_builder::goal_draft`).
    pub shape: Shape,
    /// What the screen sends back when the owner picks this kind.
    pub answer: &'static str,
    pub name: Pair,
    /// The goal, with `{when}` for "three days before" and so on.
    pub goal: Pair,
    /// The button of the question "What should I remind them about?".
    pub label: Pair,
    /// One of them, as in "You already have a rent reminder".
    pub one: Pair,
    /// The first thing it does alone.
    pub looks: Pair,
    /// How many days before the due day it reminds when the owner says nothing.
    pub days: u8,
    /// The text, with `{name}`, `{amount}` and `{due_date}`. It carries the AI label.
    pub message: Pair,
    /// The name when it reminds after the due day.
    pub late_name: Pair,
    /// The text after the due day. It carries the AI label.
    pub late: Pair,
}

pub const KINDS: [Info; 4] = [
    Info {
        kind: Kind::Rent,
        shape: Shape::RentReminder,
        answer: "rent",
        name: pair("Rent reminders", "Pengingat sewa"),
        goal: pair(
            "Remind the tenants who have not paid, {when} the rent is due.",
            "Mengingatkan penyewa yang belum bayar, {when} sewa jatuh tempo.",
        ),
        label: pair("The rent", "Sewa"),
        one: pair("a rent reminder", "pengingat sewa"),
        looks: pair("Looks who has not paid", "Melihat siapa yang belum bayar"),
        days: 3,
        message: pair(
            "Hello {name}, your rent of {amount} is due on {due_date}. Please reply here if you have a question. (Made with AI assistance)",
            "Halo {name}, sewa Anda sebesar {amount} jatuh tempo pada {due_date}. Silakan balas di sini jika ada pertanyaan. (Dibuat dengan bantuan AI)",
        ),
        late_name: pair("Late rent reminders", "Pengingat sewa terlambat"),
        late: pair(
            "Hello {name}, your rent of {amount} was due on {due_date} and is not paid yet. Please reply here if you have a question. (Made with AI assistance)",
            "Halo {name}, sewa Anda sebesar {amount} jatuh tempo pada {due_date} dan belum dibayar. Silakan balas di sini jika ada pertanyaan. (Dibuat dengan bantuan AI)",
        ),
    },
    Info {
        kind: Kind::Invoice,
        shape: Shape::InvoiceChase,
        answer: "invoice",
        name: pair("Invoice reminders", "Pengingat tagihan"),
        goal: pair(
            "Remind the customers who have not paid, {when} the invoice is due.",
            "Mengingatkan pelanggan yang belum bayar, {when} tagihan jatuh tempo.",
        ),
        label: pair("An open invoice", "Tagihan yang belum dibayar"),
        one: pair("an invoice reminder", "pengingat tagihan"),
        looks: pair("Looks who has not paid", "Melihat siapa yang belum bayar"),
        days: 3,
        message: pair(
            "Hello {name}, your invoice of {amount} is due on {due_date}. Please reply here if you have a question. (Made with AI assistance)",
            "Halo {name}, tagihan Anda sebesar {amount} jatuh tempo pada {due_date}. Silakan balas di sini jika ada pertanyaan. (Dibuat dengan bantuan AI)",
        ),
        late_name: pair("Late invoice reminders", "Pengingat tagihan terlambat"),
        late: pair(
            "Hello {name}, your invoice of {amount} was due on {due_date} and is not paid yet. Please reply here if you have a question. (Made with AI assistance)",
            "Halo {name}, tagihan Anda sebesar {amount} jatuh tempo pada {due_date} dan belum dibayar. Silakan balas di sini jika ada pertanyaan. (Dibuat dengan bantuan AI)",
        ),
    },
    Info {
        kind: Kind::Renewal,
        shape: Shape::SubscriptionRenewal,
        answer: "renewal",
        name: pair("Renewal reminders", "Pengingat perpanjangan"),
        goal: pair(
            "Remind the members who have not renewed, {when} the plan ends.",
            "Mengingatkan anggota yang belum memperpanjang, {when} paketnya berakhir.",
        ),
        label: pair("A plan that is ending", "Paket yang segera berakhir"),
        one: pair("a renewal reminder", "pengingat perpanjangan"),
        looks: pair("Looks who has not renewed", "Melihat siapa yang belum memperpanjang"),
        days: 7,
        message: pair(
            "Hello {name}, your plan of {amount} ends on {due_date}. Please reply here if you would like to renew. (Made with AI assistance)",
            "Halo {name}, paket Anda sebesar {amount} berakhir pada {due_date}. Silakan balas di sini jika ingin memperpanjang. (Dibuat dengan bantuan AI)",
        ),
        late_name: pair("Late renewal reminders", "Pengingat perpanjangan terlambat"),
        late: pair(
            "Hello {name}, your plan of {amount} ended on {due_date} and is not renewed yet. Please reply here if you would like to renew. (Made with AI assistance)",
            "Halo {name}, paket Anda sebesar {amount} berakhir pada {due_date} dan belum diperpanjang. Silakan balas di sini jika ingin memperpanjang. (Dibuat dengan bantuan AI)",
        ),
    },
    Info {
        kind: Kind::Appointment,
        shape: Shape::AppointmentReminder,
        answer: "appointment",
        name: pair("Appointment reminders", "Pengingat janji temu"),
        goal: pair(
            "Remind the customers who have not confirmed, {when} the appointment.",
            "Mengingatkan pelanggan yang belum konfirmasi, {when} janji temu.",
        ),
        label: pair("An appointment", "Janji temu"),
        one: pair("an appointment reminder", "pengingat janji temu"),
        looks: pair("Looks who has not confirmed", "Melihat siapa yang belum konfirmasi"),
        days: 1,
        message: pair(
            "Hello {name}, this is a reminder of your appointment on {due_date}. Please reply here if you need to change it. (Made with AI assistance)",
            "Halo {name}, ini pengingat untuk janji Anda pada {due_date}. Silakan balas di sini jika perlu mengubahnya. (Dibuat dengan bantuan AI)",
        ),
        late_name: pair("Missed appointment reminders", "Pengingat janji temu terlewat"),
        late: pair(
            "Hello {name}, we did not see you at your appointment on {due_date}. Please reply here if you would like another time. (Made with AI assistance)",
            "Halo {name}, kami tidak bertemu Anda pada janji temu {due_date}. Silakan balas di sini jika ingin waktu lain. (Dibuat dengan bantuan AI)",
        ),
    },
];

impl Kind {
    /// What is due.
    pub fn thing(self) -> Both {
        match self {
            Kind::Rent => Both::new("the rent", "sewa"),
            Kind::Invoice => Both::new("the invoice", "tagihan"),
            Kind::Renewal => Both::new("the renewal", "perpanjangan"),
            Kind::Appointment => Both::new("the appointment", "janji temu"),
        }
    }

    pub fn info(self) -> &'static Info {
        KINDS
            .iter()
            .find(|i| i.kind == self)
            .expect("every kind is in the table")
    }

    /// The kind for a matched shape. `None` for the shapes Reeve cannot run yet.
    pub fn of_shape(shape: Shape) -> Option<Kind> {
        KINDS.iter().find(|i| i.shape == shape).map(|i| i.kind)
    }

    /// The kind behind the `answer` a screen sent back.
    pub fn of_answer(answer: &str) -> Option<Kind> {
        KINDS.iter().find(|i| i.answer == answer).map(|i| i.kind)
    }
}
