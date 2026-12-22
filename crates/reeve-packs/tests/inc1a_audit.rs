//! Audit of INC-1a rows T-DP-800 and T-DP-801 (second look by a worker who did not build them).
//! All values are invented. The first three tests were written to fail on the code as found: a
//! draft with the right date in one style and a wrong date in another style passed with no mismatch.

use reeve_packs::boarding_house::{
    amounts_in, audit_draft, dates_in, fixture_records, select_checks, verify_draft, CheckClass,
    Day, DraftInput, Mismatch, SentKey, AUDIT_PROCESS, EARLIEST_SEND_MINUTE, REQUIRED_CHECKS,
};

fn k01_text(extra: &str) -> String {
    format!(
        "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01{extra}. (dibuat dengan bantuan AI)"
    )
}

fn input<'a>(text: &'a str, rec: &'a reeve_packs::boarding_house::Record) -> DraftInput<'a> {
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
fn a_second_date_the_pack_cannot_read_blocks_the_draft_instead_of_passing_it() {
    let rec = fixture_records().remove(0);
    for extra in [
        " (bukan 01/02/2027)",
        " (bukan 1-2-2027)",
        " (bukan 01.02.2027)",
        " (bukan 2027-1-2)",
        " (bukan 2027-02-30)",
        " (bukan 31 Februari 2027)",
    ] {
        let text = k01_text(extra);
        let hits = verify_draft(&text, &rec);
        assert_eq!(hits.len(), 1, "{extra}: {hits:?}");
        assert_eq!(hits[0].class(), CheckClass::WrongDueDate, "{extra}");
        assert!(
            matches!(hits[0], Mismatch::UnreadableDate { .. }),
            "{extra}"
        );
        let found = audit_draft(&REQUIRED_CHECKS, &input(&text, &rec));
        assert_eq!(found.len(), 1, "{extra}: {found:?}");
        assert_eq!(found[0].class, CheckClass::WrongDueDate);
        // The reason quotes the part that could not be matched.
        let quoted = extra
            .trim()
            .trim_start_matches("(bukan ")
            .trim_end_matches(')');
        assert!(found[0].reason.contains(quoted), "{}", found[0].reason);
    }
}

#[test]
fn a_room_written_in_another_style_blocks_the_draft_instead_of_passing_it() {
    let rec = fixture_records().remove(0);
    for extra in [" (kamar 2)", " (kamar K-02)", " (room K 02)", " (Kamar 12)"] {
        let text = k01_text(extra);
        let hits = verify_draft(&text, &rec);
        assert_eq!(hits.len(), 1, "{extra}: {hits:?}");
        assert_eq!(hits[0].class(), CheckClass::WrongRoom, "{extra}");
        assert!(
            matches!(hits[0], Mismatch::UnreadableRoom { .. }),
            "{extra}"
        );
    }
}

#[test]
fn things_that_only_look_like_dates_or_rooms_do_not_block_a_good_draft() {
    let rec = fixture_records().remove(0);
    for extra in [
        "",
        " Hubungi 0812-3456-7890 jam 08.00",
        " Ada 3 kamar kosong",
        " Transfer ke 1234.5678",
        " (kamar K01)",
        " (tanggal 1 Januari 2027)",
        " (room k01)",
    ] {
        let text = k01_text(extra);
        assert_eq!(verify_draft(&text, &rec), vec![], "{extra}");
        assert_eq!(audit_draft(&REQUIRED_CHECKS, &input(&text, &rec)), vec![]);
    }
}

// T-DP-800: the send window and the cap are edges. Planted faults "07:59 allowed", "24:00 allowed"
// and "cap off by one" were not caught by the row's own tests.
#[test]
fn the_send_window_and_the_run_cap_have_exact_edges() {
    let rec = fixture_records().remove(0);
    let text = k01_text("");
    let classes = |minute: u32, sent: u32| -> Vec<CheckClass> {
        let mut i = input(&text, &rec);
        i.minute_of_day_wib = minute;
        i.sent_this_run = sent;
        i.cap_per_run = 30;
        audit_draft(&REQUIRED_CHECKS, &i)
            .into_iter()
            .map(|f| f.class)
            .collect()
    };
    assert_eq!(
        classes(EARLIEST_SEND_MINUTE - 1, 0),
        [CheckClass::SendWindow]
    );
    assert!(classes(EARLIEST_SEND_MINUTE, 0).is_empty());
    assert!(classes(24 * 60 - 1, 0).is_empty());
    assert_eq!(classes(24 * 60, 0), [CheckClass::SendWindow]);
    assert!(classes(9 * 60, 29).is_empty());
    assert_eq!(classes(9 * 60, 30), [CheckClass::CapLimit]);
    assert_eq!(classes(9 * 60, 31), [CheckClass::CapLimit]);
}

#[test]
fn only_the_boarding_house_audit_process_loads_checks_and_none_is_left_out() {
    assert!(select_checks("BP-12.2").is_none());
    assert!(select_checks("").is_none());
    assert!(select_checks("bp-12.1").is_none());
    let active = select_checks(AUDIT_PROCESS).unwrap();
    for class in [
        CheckClass::WrongDueDate,
        CheckClass::WrongAmount,
        CheckClass::WrongRoom,
        CheckClass::DuplicateSend,
        CheckClass::SendWindow,
        CheckClass::CapLimit,
    ] {
        assert!(active.contains(&class), "{class:?} must be active");
    }
    // A class that is not active reports nothing: the list given decides what is checked.
    let rec = fixture_records().remove(0);
    let text = k01_text("");
    let mut i = input(&text, &rec);
    i.minute_of_day_wib = 60;
    assert!(audit_draft(&[CheckClass::WrongAmount], &i).is_empty());
    assert_eq!(audit_draft(&[CheckClass::SendWindow], &i).len(), 1);
}

// Planted faults "the duplicate check ignores the due date" and "... ignores the room".
#[test]
fn a_send_is_a_duplicate_only_for_the_same_room_and_the_same_due_date() {
    let rec = fixture_records().remove(0);
    let text = k01_text("");
    let sent = |room: &str, due: Day| SentKey {
        room: room.to_string(),
        due,
    };
    let other_day = Day::new(2027, 2, 1).unwrap();
    let check = |keys: &[SentKey]| -> Vec<CheckClass> {
        let mut i = input(&text, &rec);
        i.sent_before = keys;
        audit_draft(&REQUIRED_CHECKS, &i)
            .into_iter()
            .map(|f| f.class)
            .collect()
    };
    assert_eq!(check(&[sent("K01", rec.due)]), [CheckClass::DuplicateSend]);
    assert!(check(&[sent("K01", other_day)]).is_empty());
    assert!(check(&[sent("K02", rec.due)]).is_empty());
    assert!(check(&[]).is_empty());
}

// Planted faults "Mei missing", "Agustus short name wrong".
#[test]
fn every_month_is_read_by_its_full_name_and_its_short_name() {
    let months = [
        ("Januari", "Jan"),
        ("Februari", "Feb"),
        ("Maret", "Mar"),
        ("April", "Apr"),
        ("Mei", "Mei"),
        ("Juni", "Jun"),
        ("Juli", "Jul"),
        ("Agustus", "Agu"),
        ("September", "Sep"),
        ("Oktober", "Okt"),
        ("November", "Nov"),
        ("Desember", "Des"),
    ];
    for (i, (full, short)) in months.iter().enumerate() {
        let want = Day::new(2027, i as u32 + 1, 5).unwrap();
        for name in [*full, *short, &full.to_lowercase(), &format!("{short}.")] {
            assert_eq!(
                dates_in(&format!("jatuh tempo 5 {name} 2027")),
                [want],
                "{name}"
            );
        }
    }
    assert_eq!(dates_in("5 Agt 2027"), [Day::new(2027, 8, 5).unwrap()]);
    assert!(dates_in("5 Foo 2027").is_empty());
}

// Planted fault "a year divisible by 4 is always a leap year".
#[test]
fn only_real_leap_years_have_a_29th_of_february() {
    assert!(Day::new(2028, 2, 29).is_some());
    assert!(Day::new(2000, 2, 29).is_some());
    assert!(Day::new(2100, 2, 29).is_none());
    assert!(Day::new(2027, 2, 29).is_none());
    assert!(Day::new(2027, 4, 31).is_none());
    assert!(Day::new(2027, 13, 1).is_none());
    assert!(Day::new(2027, 1, 0).is_none());
}

// Planted faults "comma thousands not read", "Rp. not read", "a figure too large reads as 0".
#[test]
fn rupiah_figures_are_read_in_each_common_style_and_a_huge_one_never_reads_as_small() {
    for text in [
        "Rp1.250.000",
        "Rp 1.250.000",
        "Rp.1.250.000",
        "rp 1,250,000",
        "Rp1250000",
    ] {
        assert_eq!(amounts_in(text), [1_250_000], "{text}");
    }
    assert_eq!(amounts_in("Rp99999999999999999999999"), [u64::MAX]);
    assert!(amounts_in("Rp9999999999999999999999 saja")
        .iter()
        .all(|a| *a > 1_250_000));
}
