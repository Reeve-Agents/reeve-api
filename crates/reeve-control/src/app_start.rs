//! App-start caller for [`crate::workflow_scope::book_at_start`] and daily view shell
//! payload builder (`T-CT-903`, `T-UX-906`, `BR-031`, `KEP-19`).
//!
//! Reads saved scopes from disk at app start and restores them through `book_at_start`. Any
//! missing file starts empty; any unreadable, corrupt, or duplicate file fails closed (empty
//! `ScopeBook` plus a plain EN/ID owner message). Also builds the typed `WebView<DailyView>`
//! payload (`installable_pwa: false`) for the native web UI and Tauri 2 shell.

use crate::approval_hold::ApprovalHolds;
use crate::cost_card::CostInput;
use crate::daily_view::{
    self, check_view, DailyInput, DailyView, Money, Owned, Problem, ProblemKind,
};
use crate::history::{describe, when_known, Counts, Noun, Nouns, RunKind, RunRecord};
use crate::p2_card::{build as build_card, P2Input};
use crate::version_summary::summarize;
use crate::web_contract::{check_contract, from_daily_result, WebView};
use crate::workflow_scope::{book_at_start, RestoreError, ScopeBook};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::{append_audit, AuditResult, Lang};
use reeve_workflow::copy::{Bill, Locale};
use reeve_workflow::predicates::Predicate;
use reeve_workflow::recipe::TriggerBlock;
use reeve_workflow::triggers::Trigger;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;

const SYNTHETIC_NOW: u64 = 1_800_000_000;
const SYNTHETIC_VERSION: &str = "1111111111111111111111111111111111111111111111111111111111111111";

/// Result of restoring approved workflow scopes when the desktop or web app starts.
#[derive(Debug)]
pub struct AppStart {
    pub book: ScopeBook,
    pub unreadable: Option<RestoreError>,
    pub scopes_restored: usize,
}

impl AppStart {
    /// True when saved scopes could not be read and the book failed closed to empty.
    pub fn failed_closed(&self) -> bool {
        self.unreadable.is_some() && self.book.is_empty()
    }

    /// Plain owner-facing warning when saved scopes could not be restored.
    pub fn unreadable_notice(&self, lang: Lang) -> Option<&'static str> {
        self.unreadable.map(|e| e.owner_message(lang))
    }
}

/// Restore approved scopes from an optional saved string via `workflow_scope::book_at_start`.
pub fn start_from_text(saved: Option<&str>) -> AppStart {
    let at = book_at_start(saved);
    let scopes_restored = at.book.len();
    AppStart {
        book: at.book,
        unreadable: at.unreadable,
        scopes_restored,
    }
}

/// Read saved scopes from `scopes_path` at real app start and call `book_at_start`.
///
/// Missing file => first start (empty book, no warning).
/// Unreadable file or invalid JSON/shapes => fails closed (empty book + plain owner message).
pub fn start_from_file(scopes_path: Option<&Path>) -> AppStart {
    let Some(path) = scopes_path else {
        return start_from_text(None);
    };
    if !path.exists() {
        return start_from_text(None);
    }
    match fs::read_to_string(path) {
        Ok(text) => start_from_text(Some(&text)),
        Err(_) => AppStart {
            book: ScopeBook::new(),
            unreadable: Some(RestoreError::Unreadable),
            scopes_restored: 0,
        },
    }
}

/// Payload handed to the native web UI and Tauri 2 shell (`T-UX-906`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyShellPayload {
    pub business_name: String,
    pub domain: String,
    pub scopes_restored: usize,
    pub scope_warning: Option<String>,
    pub view: WebView<DailyView>,
    /// What this app knows about the receipts the view links to. A receipt that is not here gets
    /// no "Proof" control on the screen.
    #[serde(default)]
    pub proofs: Vec<ProofFacts>,
}

/// The facts of one receipt, shown when the owner taps "Proof" (T-UX-906).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofFacts {
    pub receipt_link: String,
    /// What happened, in the words of the line.
    pub what: String,
    /// Such as `Monday 08:00`, to name the control.
    pub short_when: String,
    /// Such as `Monday 21 Dec 2026, 08:00 WIB`.
    pub when: String,
    /// True only when this app has checked the receipt itself.
    pub checked: bool,
}

const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTHS_ID: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
];

/// The facts of one run. `None` when its time is not a Jakarta time, so no date is made up. The
/// synthetic receipts are in no ledger, so none of them counts as checked.
fn proof_facts(run: &RunRecord, nouns: &Nouns, lang: Lang) -> Option<ProofFacts> {
    let (locale, months) = match lang {
        Lang::English => (Locale::En, &MONTHS_EN),
        Lang::Indonesian => (Locale::Id, &MONTHS_ID),
    };
    let short_when = when_known(&run.at, locale).filter(|_| run.at.ends_with("+07:00"))?;
    let (day_name, time) = short_when.split_once(' ')?;
    let mut date = run.at.split_once('T')?.0.split('-');
    let (year, month, day) = (date.next()?, date.next()?, date.next()?);
    let month = months.get(month.parse::<usize>().ok()?.checked_sub(1)?)?;
    let day: u32 = day.parse().ok()?;
    let line = describe(run, nouns, locale);
    // The line starts with its own time, which the panel shows on its own row.
    let what = line
        .text
        .strip_prefix(&format!("{short_when}: "))
        .unwrap_or(&line.text);
    Some(ProofFacts {
        receipt_link: line.receipt_link,
        what: what.to_string(),
        when: format!("{day_name} {day} {month} {year}, {time} WIB"),
        short_when,
        checked: false,
    })
}

/// Synthetic day modes for side-by-side verification against `reeve-web` Today tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntheticDayMode {
    BusyDay,
    QuietDay,
    MoneyUnavailable,
    NoOwner,
    OtherOwner,
}

fn synthetic_boarding_house_nouns() -> Nouns {
    Nouns {
        en: Noun::new("tenant", "tenants"),
        id: Noun::new("penyewa", "penyewa"),
    }
}

/// Build the synthetic daily view payload after running `book_at_start` (`AppStart`).
pub fn build_synthetic_daily_payload(
    start: &AppStart,
    lang: Lang,
    mode: SyntheticDayMode,
) -> DailyShellPayload {
    let (business_name, domain) = match lang {
        Lang::English => ("Mawar Boarding House", "Boarding house"),
        Lang::Indonesian => ("Kost Mawar", "Rumah kos"),
    };

    let nouns = synthetic_boarding_house_nouns();
    let owner = if mode == SyntheticDayMode::NoOwner {
        ""
    } else {
        "owner-1"
    };

    let trigger_block = TriggerBlock {
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        all: vec![Predicate::Unpaid, Predicate::ThreeDaysBefore],
    };
    let summary = summarize(SYNTHETIC_VERSION, &trigger_block, Bill::Rent, lang)
        .expect("synthetic summary is valid");
    let mut ledger = Ledger::open(MemoryStore::default()).expect("in-memory ledger opens");
    append_audit(
        &mut ledger,
        &PiiScanner::new(["K03"]),
        &AuditResult {
            at: "2026-12-21T08:00:00Z",
            run_id: "run-audit-1",
            version_hash: SYNTHETIC_VERSION,
            passed: true,
            score: 100,
            counts: None,
            suite_version: None,
        },
    )
    .expect("audit appends");
    let mut holds = ApprovalHolds::in_memory();
    holds
        .hold("rent-reminders", SYNTHETIC_VERSION, Some(SYNTHETIC_NOW))
        .expect("hold records");

    let card = build_card(P2Input {
        version_hash: SYNTHETIC_VERSION,
        summary: &summary,
        entries: &ledger.store().stored,
        planted: 6,
        cost: CostInput::free_code(),
        holds: &holds,
        now: Some(SYNTHETIC_NOW + 60),
        lang,
    })
    .expect("synthetic P2 card builds");

    let decisions = match mode {
        SyntheticDayMode::BusyDay | SyntheticDayMode::MoneyUnavailable => {
            vec![Owned::new("owner-1", card)]
        }
        SyntheticDayMode::OtherOwner => vec![Owned::new("owner-2", card)],
        SyntheticDayMode::QuietDay | SyntheticDayMode::NoOwner => vec![],
    };

    let activity = match mode {
        SyntheticDayMode::BusyDay | SyntheticDayMode::MoneyUnavailable => vec![
            Owned::new(
                "owner-1",
                RunRecord {
                    run_id: "run-sent-1".into(),
                    at: "2026-12-21T08:00:00+07:00".into(),
                    kind: RunKind::Sent,
                    reason: None,
                    counts: Some(Counts {
                        reminded: 3,
                        skipped: 1,
                        problems: 0,
                    }),
                    receipt_hash: "aaaa1111aaaa1111".into(),
                },
            ),
            Owned::new(
                "owner-1",
                RunRecord {
                    run_id: "run-skip-1".into(),
                    at: "2026-12-20T08:00:00+07:00".into(),
                    kind: RunKind::Skipped,
                    reason: Some("nothing_due".into()),
                    counts: None,
                    receipt_hash: "bbbb2222bbbb2222".into(),
                },
            ),
            Owned::new(
                "owner-1",
                RunRecord {
                    run_id: "run-fail-1".into(),
                    at: "2026-12-19T08:00:00+07:00".into(),
                    kind: RunKind::Failed,
                    reason: Some("connector_blocked".into()),
                    counts: None,
                    receipt_hash: "cccc3333cccc3333".into(),
                },
            ),
        ],
        _ => vec![],
    };

    let problems = match mode {
        SyntheticDayMode::BusyDay | SyntheticDayMode::MoneyUnavailable => vec![Owned::new(
            "owner-1",
            Problem {
                subject: match lang {
                    Lang::English => "Rent reminders".into(),
                    Lang::Indonesian => "Pengingat sewa".into(),
                },
                kind: ProblemKind::Missed(2),
            },
        )],
        _ => vec![],
    };

    let money = match mode {
        SyntheticDayMode::MoneyUnavailable => Owned::new(
            "owner-1",
            Money {
                balance: None,
                stale: true,
            },
        ),
        _ => Owned::new(
            "owner-1",
            Money {
                balance: Some(1_500_000),
                stale: false,
            },
        ),
    };

    let result = daily_view::build(DailyInput {
        owner,
        lang,
        now: Some(SYNTHETIC_NOW + 60),
        nouns: &nouns,
        decisions: &decisions,
        activity: &activity,
        problems: &problems,
        money: Some(&money),
    });

    if let Ok(ref v) = result {
        debug_assert!(check_view(v).is_empty(), "{:?}", check_view(v));
    }

    let view = from_daily_result(lang, result);
    debug_assert!(
        check_contract(&view).is_empty(),
        "{:?}",
        check_contract(&view)
    );

    // Only for a view that shows its lines: a refused view carries no facts either.
    let proofs = match view {
        WebView::Ready(_) => activity
            .iter()
            .filter_map(|a| proof_facts(&a.item, &nouns, lang))
            .collect(),
        _ => Vec::new(),
    };

    DailyShellPayload {
        proofs,
        business_name: business_name.into(),
        domain: domain.into(),
        scopes_restored: start.scopes_restored,
        scope_warning: start.unreadable_notice(lang).map(str::to_string),
        view,
    }
}

/// App-start convenience combining [`start_from_file`] (`book_at_start`) and synthetic daily view.
pub fn start_and_build_synthetic_day(
    scopes_path: Option<&Path>,
    lang: Lang,
    mode: SyntheticDayMode,
) -> DailyShellPayload {
    let start = start_from_file(scopes_path);
    build_synthetic_daily_payload(&start, lang, mode)
}

/// Serve the native web UI and daily-view JSON API over `127.0.0.1` with zero external crates.
pub fn serve_local_http(
    port: u16,
    scopes_path: Option<&Path>,
    default_lang: Lang,
    index_html: &str,
) -> std::io::Result<()> {
    let start = start_from_file(scopes_path);
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let bound = listener.local_addr()?.port();
    println!("REEVE_OWNER_WEB_READY http://127.0.0.1:{bound}");
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else {
            continue;
        };
        let mut reader = BufReader::new(&stream);
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).is_err() {
            continue;
        }
        let target = request_line.split_whitespace().nth(1).unwrap_or("/");
        let (status, content_type, body) = if target == "/api/health" {
            (
                "200 OK",
                "application/json; charset=utf-8",
                r#"{"status":"ok"}"#.to_string(),
            )
        } else if target.starts_with("/api/daily-view") {
            let lang = if target.contains("lang=id") {
                Lang::Indonesian
            } else if target.contains("lang=en") {
                Lang::English
            } else {
                default_lang
            };
            let mode = if target.contains("mode=quiet") {
                SyntheticDayMode::QuietDay
            } else if target.contains("mode=unavailable") {
                SyntheticDayMode::MoneyUnavailable
            } else {
                SyntheticDayMode::BusyDay
            };
            let payload = build_synthetic_daily_payload(&start, lang, mode);
            let json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
            ("200 OK", "application/json; charset=utf-8", json)
        } else {
            ("200 OK", "text/html; charset=utf-8", index_html.to_string())
        };
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
    }
    Ok(())
}

/// Pure helper for parsing `en` / `id` language tags.
pub fn parse_lang(tag: &str) -> Option<Lang> {
    match tag.trim().to_ascii_lowercase().as_str() {
        "en" | "english" => Some(Lang::English),
        "id" | "indonesian" => Some(Lang::Indonesian),
        _ => None,
    }
}

/// Pure helper for parsing synthetic day modes.
pub fn parse_mode(mode: &str) -> SyntheticDayMode {
    match mode.trim().to_ascii_lowercase().as_str() {
        "quiet" => SyntheticDayMode::QuietDay,
        "unavailable" => SyntheticDayMode::MoneyUnavailable,
        "no_owner" => SyntheticDayMode::NoOwner,
        "other_owner" => SyntheticDayMode::OtherOwner,
        _ => SyntheticDayMode::BusyDay,
    }
}
