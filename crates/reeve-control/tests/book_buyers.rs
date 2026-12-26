//! T-PL-755: what is about a buyer goes out before anything is kept, and a good file is not refused
//! for a number that only looks like one. All numbers and names are invented.

use reeve_control::book::buyers::{holds_buyer, is_identity, leave_out, LeftOut};
use reeve_control::book::line::{Day, Fault, Kind, Line, Origin, Why};
use reeve_control::schedule::Date;

fn lines(orders: impl IntoIterator<Item = String>) -> Vec<Line> {
    let day = Date {
        year: 2026,
        month: 12,
        day: 3,
    };
    let line = |order: String| Line {
        kind: Kind::Sale,
        amount: 10_000,
        day: Day::new(day).unwrap(),
        paid_out: None,
        order: Some(order),
        sum: None,
        thing: Some("Kaos polos hitam, L".into()),
        name: None,
        pieces: None,
        place: "shopee".into(),
        origin: Origin::Cell("Orders!B7".into()),
    };
    orders.into_iter().map(line).collect()
}

/// Numbers without a pattern, the same in each run.
struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn digits(&mut self, n: usize) -> String {
        (0..n).map(|_| char::from(b'0' + self.below(10) as u8)).collect()
    }

    /// Built like an identity number; every second one of a woman.
    fn identity(&mut self) -> String {
        let province = [31, 32, 35, 11, 51, 73][self.below(6) as usize];
        let day = 1 + self.below(31) + 40 * self.below(2);
        let month = 1 + self.below(12);
        format!("{province}{}{day:02}{month:02}{}", self.digits(4), self.digits(6))
    }

    fn phone(&mut self) -> String {
        let start = ["08", "+628", "628"][self.below(3) as usize];
        format!("{start}1{}", self.digits(8))
    }
}

fn person() -> Fault {
    Fault {
        why: Why::Person,
        line: None,
    }
}

#[test]
fn files_with_long_order_numbers_are_read_whole() {
    let mut r = Random(0x9E37_79B9_7F4A_7C15);
    for size in [16, 18] {
        let orders: Vec<String> = (0..5_000).map(|_| r.digits(size)).collect();
        let look = orders.iter().filter(|o| is_identity(o)).count();
        // Some of the numbers with 16 digits do look like one, and they stay order numbers.
        assert_eq!((50..250).contains(&look), size == 16, "{look}");
        let mut all = lines(orders.clone());
        assert_eq!(leave_out(&mut all, None), Ok(LeftOut::default()));
        let kept: Vec<String> = all.into_iter().filter_map(|l| l.order).collect();
        assert_eq!(kept, orders);
    }
    assert!(!is_identity("5760123456789012"));
}

#[test]
fn a_column_of_buyers_is_refused_and_a_few_are_asked_about() {
    let mut r = Random(0x2545_F491_4F6C_DD1D);
    let columns: [fn(&mut Random) -> String; 5] = [
        Random::identity,
        Random::phone,
        |r| format!("pembeli{}@surat.id", r.digits(5)),
        |r| format!("Sari {}", ["Umpama", "Contoh"][r.below(2) as usize].repeat(1 + r.below(40) as usize)),
        // Phone numbers and emails in one column.
        |r| match r.below(2) {
            0 => r.phone(),
            _ => format!("pembeli{}@surat.id", r.digits(5)),
        },
    ];
    for (n, make) in columns.into_iter().enumerate() {
        let column: Vec<String> = (0..200).map(|_| make(&mut r)).collect();
        assert_eq!(leave_out(&mut lines(column.clone()), None), Err(person()), "{n}");
        // One in ten is something else: still the wrong column. The owner's answer does not help.
        let odd = |every: usize| -> Vec<String> {
            let one = |(k, o): (usize, &String)| match k % every {
                0 => format!("A{k}"),
                _ => o.clone(),
            };
            column.iter().enumerate().map(one).collect()
        };
        assert_eq!(leave_out(&mut lines(odd(20)), Some(true)), Err(person()), "{n}");
        // One in three is an order number: only what is of a buyer goes.
        let mut some = lines(odd(3));
        let out = leave_out(&mut some, None).unwrap();
        let left = some.iter().filter(|l| l.order.is_some()).count();
        match n {
            0 => assert_eq!((left, out.orders), (200, 0)),
            _ => assert!(left == 67 && out.orders > 30, "{n}: {left} {out:?}"),
        }
        assert_eq!(some.len(), 200, "the money stays");
    }
    // Nineteen are too few to judge: asked. The answer decides, and an email is never an order.
    let ask = Err(Fault {
        why: Why::Ask,
        line: None,
    });
    for make in [Random::identity, Random::phone] {
        let few: Vec<String> = (0..19).map(|_| make(&mut r)).collect();
        assert_eq!(leave_out(&mut lines(few.clone()), None), ask);
        let mut yes = lines(few.clone());
        assert_eq!(leave_out(&mut yes, Some(true)), Ok(LeftOut::default()));
        assert!(yes.iter().zip(&few).all(|(l, o)| l.order.as_ref() == Some(o)));
        let mut not = lines(few);
        assert_eq!(leave_out(&mut not, Some(false)).unwrap().orders, 19);
        assert!(not.iter().all(|l| l.order.is_none()));
    }
    let mut few = lines(["a@surat.id".into(), "b@surat.id".into()]);
    assert_eq!(leave_out(&mut few, Some(true)).unwrap().orders, 2);
}

#[test]
fn of_a_name_only_the_piece_about_a_person_goes() {
    let named = |thing: &str| {
        let mut one = lines(["A1".to_string()]);
        one[0].thing = Some(thing.into());
        let out = leave_out(&mut one, None).unwrap();
        (one.remove(0).thing, out.names)
    };
    for (name, left) in [
        ("Kabel 100m 628123456789", "Kabel 100m"),
        ("SKU 0812-3456-7890", "SKU"),
        ("Pulsa 50rb (0812 3456 7890)", "Pulsa 50rb"),
        ("Pulsa 50rb 0812.3456.7890 cepat", "Pulsa 50rb cepat"),
        ("WA:+62 812 3456 7890, Kaos L", "WA: Kaos L"),
        ("Kaos untuk sari.c+1@surat.co.id merah", "Kaos untuk merah"),
        ("Mug 3174 0565 0390 0001", "Mug"),
        ("Mug 3174056503900001 dan 081234567890", "Mug dan"),
    ] {
        let (got, names) = named(name);
        assert_eq!((got.as_deref(), names), (Some(left), 1), "{name}");
        assert!(!holds_buyer(left), "{left}");
    }
    assert_eq!(named("081234567890"), (None, 1));
    for fine in [
        "Sabun cair 8991234567890",
        "Kertas A4 80 gsm 5760123456789012",
        "Papan 100-200 (40 x 60) 2.500.000",
        "Kaos no. 08",
        "Tiket @ 2 orang",
        "Kabel USB3-0812345678A",
    ] {
        assert_eq!(named(fine), (Some(fine.into()), 0), "{fine}");
    }
    // One name on many lines is one name, and the sheet it came from is a name too.
    let mut many = lines(["A1", "A2", "A3"].map(String::from));
    for l in &mut many {
        l.thing = Some("SKU 0812-3456-7890".into());
        l.origin = Origin::Rule {
            name: "payout_check".into(),
            cells: vec!["Toko 081234567890!B7".into(), "081234567890!B8".into(), "C9".into()],
        };
    }
    assert_eq!(leave_out(&mut many, None).unwrap().names, 3);
    let Origin::Rule { cells, .. } = &many[2].origin else {
        panic!()
    };
    assert_eq!(cells, &["Toko!B7", "?!B8", "C9"]);
    // An order number with a word beside it keeps the number.
    let mut words = lines(["INV 001", "Order 12", "Pesanan Sari 7-A"].map(String::from));
    leave_out(&mut words, None).unwrap();
    let orders: Vec<&str> = words.iter().filter_map(|l| l.order.as_deref()).collect();
    assert_eq!(orders, ["001", "12", "7-A"]);
}
