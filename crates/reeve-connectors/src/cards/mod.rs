//! The card of a place (T-CN-755, F-CN-24, BP-16.6): one file for each place, read by one engine.
//! A new place is a new card with recorded answers and needs no new code, unless its way of signing
//! is new.
//!
//! The first PR of the task froze the names and the types of the 15 parts with two invented example
//! cards (`cards/examples/`). The second is the check that decides whether a card is good
//! (`check.rs`). `accepted.json` with `npm run check` comes in the third. See
//! `docs/06-design/connectors/places.md`.

pub mod accepted;
mod card;
pub mod check;
pub mod usual;

pub use card::{
    Ask, Author, Card, Change, Columns, Cost, Count, Counting, Deduction, Demand, FileForm,
    FileRead, Kept, KeptKind, Lane, Limits, Money, Read, Recorded, Right, Source, Speed, Terms,
    TooMuch, Unit, UnknownDeduction, Usual, Way, WayBack, WayKind, Word,
};

/// The 15 parts of a card, by the name of the field in the file, in the order of `places.md`.
/// `id`, `version` and `lane` are one part with three fields and one test each.
pub const PARTS: [&str; 15] = [
    "id/version/lane",
    "right",
    "way",
    "asks",
    "read",
    "change",
    "count",
    "money",
    "usual",
    "speed",
    "cost",
    "terms",
    "gone",
    "recorded",
    "words",
];

/// The names of all fields of the top level of a card, in the order of the file.
pub const FIELDS: [&str; 17] = [
    "id", "version", "lane", "right", "way", "asks", "read", "change", "count", "money", "usual",
    "speed", "cost", "terms", "gone", "recorded", "words",
];
