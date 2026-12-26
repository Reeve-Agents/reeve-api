//! Runnable Reeve (INC-4R): one program on one computer.
//!
//! The rules live in the other crates. This one holds what joins them: the workspace folder, the
//! clock, the owner code, the web door and the mock chat. The plan is
//! `docs/06-design/delivery/INC-4R-plan.md`.

// `|| No::stopped()` is on purpose: the reason of a stop is the line that asks for it, and a
// function that is passed by its name would give the line of the standard library instead.
#![allow(clippy::redundant_closure)]

pub mod address;
mod ads;
pub mod again;
pub mod answer_check;
pub mod answers;
pub mod api;
pub mod backup;
pub mod backup_file;
pub mod backup_marker;
pub mod backup_restore;
pub mod backup_run;
pub mod backup_write;
pub mod bills;
pub mod book_store;
pub mod bulk;
pub mod came_after;
mod came_in;
mod channel;
pub mod chat;
pub mod claims;
pub mod contact;
pub mod core;
pub mod decide;
pub mod desk;
mod earned;
pub mod erase;
mod erase_codes;
mod erase_copies;
pub mod erase_files;
mod erase_words;
pub mod examples;
pub mod file_drop;
pub mod hand;
mod hand_mail;
pub mod hours;
mod leaving;
pub mod lists;
pub mod lock;
pub mod month;
mod month_due;
pub mod names;
pub mod notes;
mod offer;
pub mod outside;
pub mod owner;
pub mod owner_code;
pub mod parts;
pub mod pasted_line;
pub mod pay;
mod pay_second;
pub mod plan;
pub mod plan_check;
pub mod presses;
pub mod promise_lines;
pub mod promise_reader;
mod promise_text;
pub mod promises;
mod reach;
pub mod ready;
mod reopen;
pub mod replace;
pub mod restore;
pub mod rooms;
pub mod say;
pub mod screens;
pub mod start;
pub mod state;
pub mod tell;
mod things;
mod trust;
pub mod views;
pub mod web;
mod who_paid;
pub mod words;
pub mod workspace;
