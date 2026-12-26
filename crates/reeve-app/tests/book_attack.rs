//! T-VF-755: the program beside a second computation. `scripts/checks/book-second.py` writes the
//! invented sets and their figures from the written rules; here the program's own reader and book
//! take the same files and answers, and every figure is compared. All names and sums are invented.

mod common;

use common::Program;
use reeve_app::book_store::NewImport;
use reeve_app::chat::Channel;
use reeve_app::core::{Core, Options};
use reeve_app::tell::Rules;
use reeve_connectors::cards::Card;
use reeve_connectors::forms::sheet;
use reeve_control::book::costs::id_of;
use reeve_control::book::line::{Day, Head, Once, FORMAT};
use reeve_control::book::lines::Form;
use reeve_control::book::shares::Called;
use reeve_control::book::shop_file::Reader;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

const SETS: &str = include_str!("data/book-sets.jsonl");

/// The reader of one file: a card of the program, or one of the two invented shop forms.
fn reader(name: &str, forms: &Value) -> (Reader, String, Once, bool) {
    let card = match name {
        "shopee" => "shopee-payout-file",
        "bank" => "mandiri-statement-file",
        "tiktok-orders" => "tiktok-order-file",
        "tiktok-statements" => "tiktok-payout-file",
        _ => {
            let form: Form = serde_json::from_value(forms[name].clone()).unwrap();
            assert_eq!(form.faults(), Vec::<String>::new());
            let (source, once, bank) = (form.source.clone(), form.once, form.bank);
            return (Reader::plain(form, Default::default(), None), source, once, bank);
        }
    };
    let path = format!("{}/../reeve-connectors/cards/{card}.json", env!("CARGO_MANIFEST_DIR"));
    let parsed: Card = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let read = Reader::from_card(&parsed, &parsed.read[0].thing.clone()).unwrap();
    let once = serde_json::from_value(serde_json::to_value(&parsed.count.by).unwrap()).unwrap();
    (read, card.into(), once, name == "bank")
}

fn read_in(folder: &Path, number: u64, file: &Value, forms: &Value) {
    let options = Options {
        practice: false,
        clock: Box::new(|| Some(1_801_000_000)),
        proposer: Box::new(Rules),
        rounds: 2,
        channel: Channel::practice(),
    };
    let mut core = Core::open(folder, options).unwrap();
    let (reader, source, once, bank) = reader(file["form"].as_str().unwrap(), forms);
    let book = sheet::open(file["text"].as_str().unwrap().as_bytes(), "file.csv").unwrap();
    let got = reader.read(&book, None).unwrap_or_else(|e| panic!("{e:?}: {file}"));
    let head = Head {
        format: FORMAT,
        file: format!("{number:064x}"),
        source,
        version: 1,
        once,
        bank,
        as_of: Day::try_from(file["as_of"].as_str().unwrap().to_string()).unwrap(),
        lines: got.lines.len() as u32,
    };
    let new = NewImport {
        head,
        lines: got.lines,
        are_orders: None,
    };
    core.change(|c, now| c.book_add(&new, now))
        .unwrap_or_else(|e| panic!("{e:?}: {file}"));
}

/// The program with the files of one set and the owner's answers.
fn program(set: &Value, forms: &Value, with_ads: bool) -> Program {
    let mut p = Program::new(false);
    p.set_up();
    p.off();
    for (n, file) in set["files"].as_array().unwrap().iter().enumerate() {
        read_in(&p.folder, n as u64 + 1, file, forms);
    }
    p.restart();
    for cost in set["costs"].as_array().unwrap() {
        let thing = Called {
            place: "web-shop",
            name: cost["name"].as_str().unwrap(),
        };
        let body = if cost["unknown"] == true {
            json!({"unknown": true})
        } else {
            json!({"cost": cost["cost"], "from": cost["from"]})
        };
        p.post(&format!("/things/{}", id_of(thing)), body);
    }
    if with_ads {
        for ad in set["ads"].as_array().unwrap() {
            let path = format!("/ads/{}", ad["place"].as_str().unwrap());
            let mut body = ad.clone();
            body.as_object_mut().unwrap().remove("place");
            p.post(&path, body);
        }
    }
    p
}

fn parts(row: &Value) -> Value {
    let mut out = BTreeMap::new();
    for part in row["parts"].as_array().unwrap() {
        let amount = part["amount"].as_i64().unwrap();
        if amount != 0 {
            *out.entry(part["part"].as_str().unwrap().to_string()).or_insert(0) += amount;
        }
    }
    json!(out)
}

/// What the program says of one row, in the words of the answer key.
fn seen(row: &Value, total: bool) -> Value {
    let mut out = json!({
        "left": row["left"],
        "mark": row["mark"],
        "before_ads": row["before_ads"],
        "parts": parts(row),
    });
    if !total {
        out["pieces"] = row["pieces"].clone();
        out["each"] = row["each"].clone();
    }
    out
}

/// Every difference between the program and the answer key, for one set.
fn compare(p: &Program, n: &Value, months: &Value, differences: &mut Vec<String>) -> usize {
    let mut figures = 0;
    for (month, expected) in months.as_object().unwrap() {
        let page = p.get(&format!("/earned/{month}"));
        let mut rows: BTreeMap<String, Value> = BTreeMap::new();
        for row in page["things"].as_array().unwrap() {
            let name = if row["id"] == "rest" {
                "rest".to_string()
            } else {
                row["name"].as_str().unwrap().to_string()
            };
            let got = seen(row, false);
            // A thing whose only order of the month was called off: a row with nothing in it.
            if got["parts"] != json!({}) {
                rows.insert(name, got);
            }
        }
        let wanted = expected["rows"].as_object().unwrap();
        let names: std::collections::BTreeSet<&String> = wanted.keys().chain(rows.keys()).collect();
        for name in names {
            figures += 1;
            let a = wanted.get(name).cloned().unwrap_or(Value::Null);
            let b = rows.get(name).cloned().unwrap_or(Value::Null);
            if a != b {
                differences.push(format!("set {n} {month} {name}: rules {a} program {b}"));
            }
        }
        figures += 1;
        let total = seen(&page["total"], true);
        if total != expected["total"] {
            differences.push(format!(
                "set {n} {month} all: rules {} program {total}",
                expected["total"]
            ));
        }
        if page["payout"]["matches"] != expected["matches"] {
            differences.push(format!("set {n} {month} payout: {}", page["payout"]));
        }
    }
    figures
}

#[test]
fn every_figure_of_the_invented_sets_is_the_one_the_rules_give() {
    let mut lines = SETS.lines().map(|l| serde_json::from_str::<Value>(l).unwrap());
    let forms = lines.next().unwrap()["forms"].clone();
    let only: Option<u64> = std::env::var("BOOK_SET").ok().and_then(|n| n.parse().ok());
    let mut differences = Vec::new();
    let (mut sets, mut figures, mut outside) = (0, 0, 0);
    for set in lines.filter(|s| only.is_none_or(|n| s["n"] == n)) {
        sets += 1;
        if set["outside"] == true {
            // Ads paid outside the payout: before ads until the amount is typed, right after it.
            outside += 1;
            let p = program(&set, &forms, false);
            figures += compare(&p, &set["n"], &set["before"], &mut differences);
        }
        let p = program(&set, &forms, true);
        figures += compare(&p, &set["n"], &set["months"], &mut differences);
    }
    println!("{sets} sets, {outside} with ads outside the payout, {figures} figures compared");
    assert!(
        differences.is_empty(),
        "{} differences:\n{}",
        differences.len(),
        differences.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// "F5" in a file: the number that stands there, without its sign.
fn cell_of(set: &Value, file: &str, cell: &str) -> u64 {
    let n: usize = file.trim_start_matches('F').parse().unwrap();
    let text = set["files"][n - 1]["text"].as_str().unwrap();
    let column = (cell.bytes().next().unwrap() - b'A') as usize;
    let row: usize = cell[1..].parse().unwrap();
    let line = text.lines().nth(row - 1).unwrap();
    let value = line.split(',').nth(column).unwrap();
    value.trim_start_matches('-').parse().unwrap_or_else(|_| panic!("{file} {cell}: {value}"))
}

/// Twenty figures, each followed to its rows: the rows add up to it, and each row is in the file
/// at the cell it names, with the number it says.
#[test]
fn twenty_figures_lead_down_to_the_rows_of_the_files() {
    let mut lines = SETS.lines().map(|l| serde_json::from_str::<Value>(l).unwrap());
    let forms = lines.next().unwrap()["forms"].clone();
    let sets: Vec<Value> = lines.collect();
    let (mut followed, mut rows_read) = (0, 0);
    // Every fifth set, the first thing with a figure in its last month.
    for set in sets.iter().step_by(5) {
        let p = program(set, &forms, true);
        let month = set["months"].as_object().unwrap().keys().last().unwrap().clone();
        let page = p.get(&format!("/earned/{month}"));
        let things = page["things"].as_array().unwrap();
        let row = things
            .iter()
            .find(|r| r["left"].is_i64())
            .unwrap_or(&things[0]);
        let detail = p.get(&format!("/earned/{month}/{}", row["id"].as_str().unwrap()));
        assert_eq!(detail["row"]["left"], row["left"]);
        assert_eq!(detail["more"], json!([]), "all rows are listed");
        let mut sums: BTreeMap<String, i64> = BTreeMap::new();
        for source in detail["sources"].as_array().unwrap() {
            let amount = source["amount"].as_i64().unwrap();
            *sums.entry(source["part"].as_str().unwrap().into()).or_insert(0) += amount;
            let words = source["words"].as_str().unwrap();
            let rule = source["rule"].as_str();
            let cell = source["cell"].as_str();
            assert!(cell.is_some() || rule.is_some(), "{source}");
            // A cell of a file that holds this very number, or the number that was shared.
            if let (Some(file), Some(cell)) = (source["file"].as_str(), cell) {
                let there = cell_of(set, file, cell);
                match rule {
                    None => assert_eq!(there, amount.unsigned_abs(), "set {}: {source}", set["n"]),
                    Some("share") => {
                        let whole = words.split("the share of ").nth(1).unwrap();
                        let whole: String = whole
                            .split(" by ")
                            .next()
                            .unwrap()
                            .chars()
                            .filter(char::is_ascii_digit)
                            .collect();
                        assert_eq!(there.to_string(), whole, "set {}: {source}", set["n"]);
                    }
                    Some(_) => {}
                }
                rows_read += 1;
            }
        }
        for part in detail["row"]["parts"].as_array().unwrap() {
            let name = part["part"].as_str().unwrap();
            assert_eq!(
                sums.get(name).copied().unwrap_or(0),
                part["amount"].as_i64().unwrap(),
                "set {} {month} {name}",
                set["n"]
            );
        }
        followed += 1;
    }
    println!("{followed} figures followed, {rows_read} rows read back from the files");
    assert_eq!(followed, 20);
}

const SUM_SETS: &str = include_str!("data/book-sum-sets.jsonl");

fn cost_of(p: &Program, place: &str, name: &str, cost: u64) {
    let thing = Called { place, name };
    p.post(&format!("/things/{}", id_of(thing)), json!({"cost": cost, "nothing": cost == 0, "from": "2025-01-01"}));
}

/// The figures of BR-034 and KEP-24 (`scripts/checks/book-second-sums.py`): a statement that names no
/// orders is a sum, and never a sale beside the orders it paid. Read with the two TikTok cards.
#[test]
#[ignore = "W6-755-1: a statement sum counts as a second sale until KEP-24 is in the program"]
fn a_statement_sum_beside_its_orders_counts_as_the_rule_says() {
    let mut lines = SUM_SETS.lines().map(|l| serde_json::from_str::<Value>(l).unwrap());
    let forms = lines.next().unwrap()["forms"].clone();
    let mut differences = Vec::new();
    let mut figures = 0;
    for set in lines {
        let mut p = Program::new(false);
        p.set_up();
        p.off();
        for (n, file) in set["files"].as_array().unwrap().iter().enumerate() {
            read_in(&p.folder, n as u64 + 1, file, &forms);
        }
        p.restart();
        for name in set["things"].as_array().unwrap() {
            // Nothing: the files name no pieces, and only the money of the places is compared here.
            cost_of(&p, "tiktok-shop", name.as_str().unwrap(), 0);
        }
        for (month, expected) in set["months"].as_object().unwrap() {
            figures += 1;
            let total = p.get(&format!("/earned/{month}"))["total"].clone();
            let (left, mark) = (&total["left"], &total["mark"]);
            let mark_fits = if left.is_null() {
                mark == "unknown"
            } else if expected["provisional"] == true {
                mark == "provisional"
            } else {
                mark != "unknown"
            };
            let parts_fit = left.is_null() || parts(&total) == expected["parts"];
            if !(*left == expected["left"] && mark_fits && parts_fit) {
                differences.push(format!(
                    "set {} ({}) {month}: rules {expected} program {left} {mark} {}",
                    set["n"],
                    set["kind"],
                    parts(&total)
                ));
            }
        }
    }
    println!("{figures} months compared");
    assert!(
        differences.is_empty(),
        "{} differences:\n{}",
        differences.len(),
        differences.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// Two shirts sold for Rp300.000 with Rp10.000 off, each costing Rp50.000: Rp190.000 before ads.
#[test]
#[ignore = "W6-755-2: the TikTok order card does not read Quantity, so no thing gets a figure"]
fn a_thing_of_a_tiktok_order_file_gets_a_figure() {
    let card: Value = serde_json::from_str(include_str!(
        "../../reeve-connectors/cards/tiktok-order-file.json"
    ))
    .unwrap();
    let columns = card["read"][0]["file"]["form"]["columns"].as_object().unwrap();
    let heads: Vec<&str> = columns.keys().map(String::as_str).collect();
    let row: Vec<&str> = heads
        .iter()
        .map(|head| match *head {
            "Order ID" => "580000001",
            "Order Status" => "Completed",
            "Product Name" => "Kaos hitam",
            "Quantity" => "2",
            "SKU Subtotal Before Discount" => "300000",
            "SKU Seller Discount" => "10000",
            "Order Refund Amount" => "0",
            "Created Time" => "2026-09-01",
            _ => "",
        })
        .collect();
    let file = json!({
        "form": "tiktok-orders",
        "as_of": "2026-09-01",
        "text": format!("{}\n{}\n", heads.join(","), row.join(",")),
    });
    let mut p = Program::new(false);
    p.set_up();
    p.off();
    read_in(&p.folder, 1, &file, &Value::Null);
    p.restart();
    cost_of(&p, "tiktok-shop", "Kaos hitam", 50_000);
    let page = p.get("/earned/2026-09");
    assert_eq!(page["things"][0]["left"], 190_000, "{}", page["things"][0]);
}
