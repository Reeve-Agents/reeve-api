//! One program for every test file in this folder. The list is made by `build.rs`.
//! One file alone: `cargo test -p reeve-control --test booking_slot`, or `--test all booking_slot::`.
// Many files share `common`, so it is compiled once per file, as it was with one program per file.
#![allow(clippy::duplicate_mod)]

include!(concat!(env!("OUT_DIR"), "/all_tests.rs"));
