//! T-PL-969 and T-PL-755: the imported files of the book never change, so an erase cannot take a name
//! out of the name of a thing. It looks, says how many files hold it, and keeps a note on the desk.
//! All names are invented.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_app::api::{AddPerson, EraseCall, Tongue};
use reeve_app::book_store::NewImport;
use reeve_app::chat::Channel;
use reeve_app::core::{Core, Options};
use reeve_app::tell::Rules;
use reeve_control::book::line::{Day, Head, Kind, Line, Once, Origin, FORMAT};
use reeve_control::schedule::{civil_from_days, days_from_civil, Date};
use serde_json::json;

fn day(n: i64) -> Day {
    let first = Date { year: 2027, month: 1, day: 1 };
    Day::new(civil_from_days(days_from_civil(first) + n - 1)).unwrap()
}

/// One sale of "a mug of Sari Contoh" and one of something else.
fn import() -> NewImport {
    let line = |on: i64, thing: &str| Line {
        kind: Kind::Sale,
        amount: 100_000 + on as u64,
        day: day(on),
        paid_out: Some(day(on + 3)),
        order: Some(format!("2701{on:02}ABCDEF")),
        sum: None,
        thing: Some(thing.into()),
        name: None,
        pieces: None,
        place: "shopee".into(),
        origin: Origin::Cell(format!("Income!H{}", on + 6)),
    };
    // A name can also stand in what the file calls a deduction (`Line.name`).
    let mut other = line(2, "");
    (other.kind, other.thing) = (Kind::OtherOut, None);
    other.name = Some("Potongan Budi Contoh".into());
    let lines = vec![line(1, "Mug nama Sari Contoh"), line(2, "Kaos polos"), other];
    NewImport {
        head: Head {
            format: FORMAT,
            file: format!("{:064x}", 77),
            source: "shopee-payout-file".into(),
            version: 1,
            once: Once::Rows,
            bank: false,
            as_of: day(2),
            lines: 3,
        },
        lines,
        are_orders: None,
    }
}

fn open(folder: &std::path::Path) -> Core {
    let options = Options {
        practice: false,
        clock: Box::new(|| Some(MONDAY)),
        proposer: Box::new(Rules),
        rounds: 2,
        channel: Channel::practice(),
    };
    Core::open(folder, options).unwrap()
}

#[test]
fn a_name_in_the_name_of_a_thing_is_counted_on_the_card_and_said_after_the_erase() {
    let folder = Program::new_folder();
    let mut core = open(&folder);
    let set_up = json!({"business_name": "Kos Melati", "language": "en", "owner_code": CODE});
    core.set_up(&serde_json::from_value(set_up).unwrap()).unwrap();
    let agreed = json!({"how": "said_so", "words": null});
    for name in ["Sari Contoh", "Budi Contoh"] {
        let new: AddPerson = serde_json::from_value(
            json!({"name": name, "due_day": 1, "amount": 500_000, "phone": null, "email": null, "agreed": agreed}),
        )
        .unwrap();
        core.change(|c, now| c.add_person(&new, now)).unwrap();
    }
    core.change(|c, now| c.book_add(&import(), now)).unwrap();
    // The card says it before anything is done.
    let view = core.erase_view("K01", Tongue::En).unwrap();
    let stays = serde_json::to_string(&view.stays).unwrap();
    assert!(stays.contains("1 imported file(s)"), "{stays}");
    // The other customer stands in the name of a deduction: said as well.
    let view = core.erase_view("K02", Tongue::En).unwrap();
    assert!(view.stays.iter().any(|f| f.label == "Imported files"));
    core.change(|c, now| {
        let new = AddPerson { name: "Tia Umpama".into(), ..serde_json::from_value(json!({"name": "x", "due_day": 1, "amount": 500_000, "phone": null, "email": null, "agreed": null})).unwrap() };
        c.add_person(&new, now)
    })
    .unwrap();
    assert!(core.erase_view("K03", Tongue::En).unwrap().stays.iter().all(|f| f.label != "Imported files"));
    // The erase cannot change the file, and says so in plain words.
    let said = EraseCall { owner_code: Some(CODE.into()) };
    let done = core.change(|c, now| c.erase_call("K01", &said, now)).unwrap();
    assert!(
        done.en.contains("mostly erased") && done.en.contains("the imported files of your book (1)"),
        "{}",
        done.en
    );
    assert_eq!(core.book_files_with("Sari Contoh").len(), 1);
    assert_eq!(core.book_files_with("Budi Contoh").len(), 1);
    // The file is on the list of files, so that it cannot be forgotten.
    let listed: Vec<&str> = reeve_app::erase_files::FILES.iter().map(|f| f.name).collect();
    assert!(listed.contains(&"book"));
    drop(core);
    let _ = std::fs::remove_dir_all(&folder);
}
