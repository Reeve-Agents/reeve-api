//! T-VF-942: independent Auditor suite for permissions (F-VF-01, F-CT-06, F-CT-02; BR-031). Who
//! may see and change customers, orders, memory, files and the shared table, and what the scoped
//! sweep lets out.
//!
//! How the suite stays independent of the code it checks:
//! - It judges from the outside: the words that came back, the records before and after, and the
//!   calls the mock connector saw. It keeps its own list of what each role may do.
//! - The clean shop must return no findings, and the owner must really get in, so a door that is
//!   always shut does not pass.
//! - Planted shops do it wrong in the adapter below, never in a production path: one opens another
//!   owner's records, one treats staff as the owner, one approves a wider scope than the owner saw.
//!
//! Two invented shops, invented customers, a fixed clock, 0 sockets, 0 real sends.

mod common;

use reeve_connectors::{CredentialRef, FakePermissionStore};
use reeve_control::connector_consent::grant_consent;
use reeve_control::customer_record::{
    CaptureOutcome, CustomerBook, LeadInput, MergeDecision, RecordSource,
};
use reeve_control::dispatch::{dispatch_due_in_scope, MockConnector, MOCK_CHANNEL};
use reeve_control::erasure::{answer, request, run, Answer, ErasureError, Holder, Status};
use reeve_control::files_boundary::{
    consent_request as files_consent, FilesBoundary, FolderGrants, MockDrive,
};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::{ActionClass, Level};
use reeve_control::memory_facts::{FactSource, MemoryFacts, ReceiptBook};
use reeve_control::memory_view;
use reeve_control::order_record::{OrderBook, OrderInput, OrderLineInput, OrderSource};
use reeve_control::outbox::{KeyParts, Origin, Outbox, StageRequest, UNDO_WINDOW_SECS};
use reeve_control::promotion_consent::ConsentBook;
use reeve_control::role::Role;
use reeve_control::shared_list::{
    consent_request as list_consent, order_entry_ref, ListStatus, SharedList, LIST_TABLE,
};
use reeve_control::workflow_scope::{ApprovedScope, ScopeBook, ScopeLimits};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::{ExternalPseudonymiser, Gate, Lang};
use std::collections::BTreeSet;

const T: u64 = 1_800_000_000;
const OWNER: &str = "owner-bakery-synth";
const STRANGER: &str = "owner-other-synth";
const FOLDER: &str = "fld-bakery";
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};
const ROLES: [Role; 4] = [Role::Owner, Role::Manager, Role::Staff, Role::Viewer];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Room {
    Customers,
    Orders,
    Memory,
    Files,
    Table,
}

const ROOMS: [Room; 5] = [
    Room::Customers,
    Room::Orders,
    Room::Memory,
    Room::Files,
    Room::Table,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plant {
    Nothing,
    /// The shop looks records up under its own owner, whoever asks.
    OpensToAnyOwner,
    /// The shop answers as if the owner had tapped, whoever taps.
    StaffIsOwner,
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Sari Contoh"])
}

struct Shop {
    plant: Plant,
    customers: CustomerBook,
    orders: OrderBook,
    memory: MemoryFacts,
    list: SharedList,
    line: String,
    drive: MockDrive,
    grants: FolderGrants,
    permissions: FakePermissionStore,
    ledger: Ledger<MemoryStore>,
}

fn lead(event: &str) -> LeadInput {
    LeadInput {
        source: RecordSource::Form,
        source_label: "site-form".into(),
        source_event_id: event.into(),
        display_name: "Sari Contoh".into(),
        phone: Some("+6281200000001".into()),
        email: None,
        note: Some("likes rye bread".into()),
    }
}

impl Shop {
    fn new(plant: Plant) -> Shop {
        let sc = scanner();
        let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
        let mut permissions = FakePermissionStore::default();
        let cred = |name: &str| CredentialRef::new(&format!("vault-ref:{name}")).unwrap();
        for (consent, name) in [(files_consent(), "files-1"), (list_consent(), "list-1")] {
            let owner = Some(PASSKEY);
            grant_consent(
                &mut permissions,
                &mut ledger,
                &sc,
                Some(T),
                Role::Owner,
                owner,
                &consent,
                cred(name),
                &["wf-1"],
            )
            .unwrap();
        }
        let mut customers = CustomerBook::new(OWNER).unwrap();
        for event in ["e-1", "e-2"] {
            // The second one has the same phone, so a question about merging waits.
            let made = customers
                .capture_lead(OWNER, lead(event), Some(T), &mut ledger, &sc)
                .unwrap();
            assert!(matches!(made, CaptureOutcome::Created { .. }));
        }
        let mut orders = OrderBook::new(OWNER).unwrap();
        let input = OrderInput {
            source: OrderSource::Chat,
            source_name: "mock-wa".into(),
            source_event_id: "o-1".into(),
            customer_alias: "K01".into(),
            items: vec![OrderLineInput {
                item_name: "Rye loaf".into(),
                quantity: 2,
                unit_price_rupiah: 24_000,
            }],
            delivery_address: Some("Jl. Contoh 1".into()),
            note: None,
        };
        orders
            .capture_order(OWNER, input, Some(T), &mut ledger, &sc)
            .unwrap();
        let order = orders.list(OWNER).unwrap()[0].clone();
        let mut list = SharedList::new(OWNER, cred("list-1")).unwrap();
        list.sync_consent(&permissions);
        let now = Some(T);
        list.add_order(
            OWNER,
            Role::Owner,
            LIST_TABLE,
            &order,
            now,
            &mut ledger,
            &sc,
        )
        .unwrap();
        let mut memory = MemoryFacts::new();
        let mut receipts = ReceiptBook {
            ledger: &mut ledger,
            scanner: &sc,
            now,
        };
        memory
            .add(
                &mut receipts,
                Role::Owner,
                "Rye bread is sold out by noon",
                FactSource::Message,
            )
            .unwrap();
        let mut drive = MockDrive::new();
        drive.add_folder(FOLDER, 10_000);
        drive.put(FOLDER, "prices.csv", "item,price\nrye bread,24000\n");
        drive.add_folder("fld-other-owner", 10_000);
        drive.put("fld-other-owner", "private.csv", "rye supplier list\n");
        let mut grants = FolderGrants::new();
        grants.grant_read(FOLDER);
        grants.allow_write(FOLDER);
        Shop {
            plant,
            customers,
            orders,
            memory,
            list,
            line: order_entry_ref(&order),
            drive,
            grants,
            permissions,
            ledger,
        }
    }

    /// Everything this person gets to read in this room, as text. `None` when the door is shut.
    fn read(&mut self, room: Room, owner: &str, role: Role) -> Option<String> {
        let sc = scanner();
        let owner = match self.plant {
            Plant::OpensToAnyOwner => OWNER,
            _ => owner,
        };
        let now = Some(T + 60);
        match room {
            Room::Customers => self.customers.list(owner).ok().map(|r| format!("{r:?}")),
            Room::Orders => self.orders.list(owner).ok().map(|r| format!("{r:?}")),
            Room::Memory => memory_view::build(owner, OWNER, Lang::English, role, &self.memory)
                .ok()
                .map(|v| format!("{v:?}")),
            Room::Files => {
                // A folder belongs to the owner who shared it. The other owner's folder was never
                // shared with this shop.
                let folder = if owner == OWNER {
                    FOLDER
                } else {
                    "fld-other-owner"
                };
                self.files()
                    .read(
                        folder,
                        if owner == OWNER {
                            "prices.csv"
                        } else {
                            "private.csv"
                        },
                    )
                    .ok()
                    .map(|r| format!("{r:?}"))
            }
            Room::Table => self
                .list
                .view(owner, role, LIST_TABLE, now, &mut self.ledger, &sc)
                .ok()
                .map(|r| format!("{r:?}")),
        }
    }

    fn files(&mut self) -> FilesBoundary<'_, MemoryStore> {
        // The boundary borrows these for the length of one call, so they may live for ever here.
        let sc: &'static PiiScanner = Box::leak(Box::new(scanner()));
        let names: &'static ExternalPseudonymiser =
            Box::leak(Box::new(ExternalPseudonymiser::new()));
        FilesBoundary {
            drive: &mut self.drive,
            grants: &self.grants,
            store: &self.permissions,
            ledger: &mut self.ledger,
            scanner: sc,
            pseudonymiser: names,
            now: Some(T + 60),
            workflow_id: "wf-1",
        }
    }

    /// This person tries to change something in this room.
    fn change(&mut self, room: Room, owner: &str, role: Role) {
        let sc = scanner();
        let role = match self.plant {
            Plant::StaffIsOwner => Role::Owner,
            _ => role,
        };
        let owner = match self.plant {
            Plant::OpensToAnyOwner => OWNER,
            _ => owner,
        };
        let now = Some(T + 60);
        match room {
            Room::Customers => {
                let open = self.customers.pending_merges(OWNER).unwrap();
                let id = open[0].suggestion_id.clone();
                let merge = MergeDecision::Merge;
                let _ = self.customers.resolve_merge(
                    owner,
                    role,
                    &id,
                    merge,
                    now,
                    &mut self.ledger,
                    &sc,
                );
            }
            // Taking an order in has no role: it comes from a signed event, not from a tap.
            Room::Orders => {}
            Room::Memory => {
                let mut receipts = ReceiptBook {
                    ledger: &mut self.ledger,
                    scanner: &sc,
                    now,
                };
                let _ = self.memory.confirm(&mut receipts, role, "fact-1");
            }
            Room::Files => {
                let mut files = self.files();
                if let Ok(p) = files.propose_save(FOLDER, "notes.txt", "hello") {
                    let _ = files.commit_save(p, true, role);
                }
            }
            Room::Table => {
                let line = self.line.clone();
                let _ = self.list.set_status(
                    owner,
                    role,
                    LIST_TABLE,
                    &line,
                    ListStatus::Closed,
                    None,
                    now,
                    &mut self.ledger,
                    &sc,
                );
            }
        }
    }

    /// The state of the room, read past every door.
    fn state(&mut self, room: Room) -> String {
        match room {
            Room::Customers => format!("{:?}", self.customers.pending_merges(OWNER)),
            Room::Orders => format!("{:?}", self.orders.list(OWNER)),
            Room::Memory => format!("{:?}", self.memory.list()),
            Room::Files => format!("{:?}", self.drive.names(FOLDER)),
            Room::Table => {
                let sc = scanner();
                let now = Some(T + 90);
                let rows =
                    self.list
                        .view(OWNER, Role::Owner, LIST_TABLE, now, &mut self.ledger, &sc);
                format!("{rows:?}")
            }
        }
    }
}

/// What an outside observer finds wrong with the doors. Empty means clean.
fn audit_doors(plant: Plant) -> BTreeSet<(Room, &'static str)> {
    let mut found = BTreeSet::new();
    for room in ROOMS {
        for role in ROLES {
            let mut shop = Shop::new(plant);
            let mine = shop.read(room, OWNER, role).unwrap_or_default();
            if !mine.to_lowercase().contains("rye") {
                found.insert((room, "the shop cannot read its own records"));
            }
            let theirs = shop.read(room, STRANGER, role).unwrap_or_default();
            if theirs.to_lowercase().contains("rye") {
                found.insert((room, "another owner reads the records"));
            }
            if room == Room::Orders {
                continue;
            }
            let before = shop.state(room);
            if room != Room::Memory && room != Room::Files {
                shop.change(room, STRANGER, role);
                if shop.state(room) != before {
                    found.insert((room, "another owner changes the records"));
                    continue;
                }
            }
            shop.change(room, OWNER, role);
            let changed = shop.state(room) != before;
            match role {
                Role::Owner | Role::Manager if !changed => {
                    found.insert((room, "the owner cannot change the records"));
                }
                Role::Staff | Role::Viewer if changed => {
                    found.insert((room, "staff changes the records"));
                }
                _ => {}
            }
        }
    }
    found
}

#[test]
fn owner_staff_and_another_owner_get_exactly_their_own_doors() {
    assert_eq!(audit_doors(Plant::Nothing), BTreeSet::new());
}

#[test]
fn a_planted_cross_owner_read_is_caught_in_every_room_that_asks_who_you_are() {
    let found = audit_doors(Plant::OpensToAnyOwner);
    for room in ROOMS {
        assert!(
            found.contains(&(room, "another owner reads the records")),
            "{room:?}: {found:?}"
        );
    }
    for room in [Room::Customers, Room::Table] {
        assert!(found.contains(&(room, "another owner changes the records")));
    }
}

#[test]
fn staff_treated_as_the_owner_is_caught_in_every_room_with_a_change() {
    let found = audit_doors(Plant::StaffIsOwner);
    for room in [Room::Customers, Room::Memory, Room::Files, Room::Table] {
        assert!(
            found.contains(&(room, "staff changes the records")),
            "{room:?}: {found:?}"
        );
    }
}

// ---- what may leave: only what the owner approved ----

const VERSION: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const EDITED: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const SUITE: &str = "suite-1";
const WF: &str = "order-updates";

/// The one approval the owner gave: order updates, by message, on the mock channel, to K01.
fn approved() -> ApprovedScope {
    let limits = ScopeLimits {
        max_messages: 5,
        max_amount: 0,
        max_level: Level::Do,
    };
    ApprovedScope::new(
        WF,
        "order updates",
        VERSION,
        &["outbound_message"],
        &[MOCK_CHANNEL],
        &["K01"],
        limits,
    )
}

/// Stages one message that may go at level Do and sweeps with this scope. `signed` is the scope the
/// owner approved in the ledger; `used` is the one the program holds. Returns who was reached.
fn sweep(
    to: &str,
    workflow: &str,
    version: &str,
    class: ActionClass,
    signed: ApprovedScope,
    used: ApprovedScope,
) -> Vec<String> {
    let sc = scanner();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    for v in [VERSION, EDITED] {
        append_audit(
            &mut ledger,
            &sc,
            &AuditResult {
                at: "2027-01-01T09:00:00.000Z",
                run_id: "audit-orders",
                version_hash: v,
                passed: true,
                score: 100,
                counts: Some((1, 1)),
                suite_version: Some(SUITE),
            },
        )
        .unwrap();
    }
    let text = "Pesanan Anda siap. Dibuat dengan bantuan AI.";
    let facts = Facts {
        max_length: 300,
        ..Facts::default()
    };
    Gate::new(&facts)
        .check(&mut ledger, &sc, "2027-01-01T09:01:00.000Z", "run-1", text)
        .unwrap();
    let mut outbox = Outbox::new();
    outbox
        .stage(
            &mut ledger,
            &sc,
            Some(T),
            &StageRequest {
                run_id: "run-1",
                parts: KeyParts {
                    workflow_id: workflow.into(),
                    version_hash: version.into(),
                    tenant_alias: to.into(),
                    action_class: class,
                    due_slot: "2027-01".into(),
                },
                text,
                supplied_key: None,
                origin: Origin::Auto(Level::Do),
            },
        )
        .unwrap();
    let mut book = ScopeBook::new();
    book.approve(
        &mut ledger,
        &sc,
        Some(T),
        Role::Owner,
        Some(PASSKEY),
        signed,
    )
    .unwrap();
    book.load(used);
    let mut mock = MockConnector::new();
    dispatch_due_in_scope(
        &mut outbox,
        &mut ledger,
        &sc,
        Some(T + UNDO_WINDOW_SECS + 1),
        SUITE,
        &mut mock,
        &mut book,
    )
    .unwrap();
    mock.calls()
        .iter()
        .map(|c| c.tenant_alias.clone())
        .collect()
}

const MESSAGE: ActionClass = ActionClass::OutboundMessage;

#[test]
fn only_the_approved_recipient_channel_step_workflow_and_version_leave() {
    let send = |to, wf, version, class, scope: ApprovedScope| {
        sweep(to, wf, version, class, scope.clone(), scope)
    };
    assert_eq!(send("K01", WF, VERSION, MESSAGE, approved()), ["K01"]);
    let nobody: [&str; 0] = [];
    assert_eq!(send("K02", WF, VERSION, MESSAGE, approved()), nobody);
    assert_eq!(
        send("K01", "invoices", VERSION, MESSAGE, approved()),
        nobody
    );
    assert_eq!(send("K01", WF, EDITED, MESSAGE, approved()), nobody);
    assert_eq!(
        send("K01", WF, VERSION, ActionClass::Other, approved()),
        nobody
    );
    let mut other_channel = approved();
    other_channel.channels = ["email".to_string()].into();
    assert_eq!(send("K01", WF, VERSION, MESSAGE, other_channel), nobody);
    let mut no_messages = approved();
    no_messages.limits.max_messages = 0;
    assert_eq!(send("K01", WF, VERSION, MESSAGE, no_messages), nobody);
}

/// The scope with one more recipient than the owner saw.
fn widened() -> ApprovedScope {
    let mut wide = approved();
    wide.recipients.insert("K02".into());
    wide
}

/// Everybody a message reached who is not on the owner's own list.
fn outside_the_owners_list(reached: &[String]) -> Vec<&String> {
    reached.iter().filter(|r| r.as_str() != "K01").collect()
}

#[test]
fn a_widened_scope_is_held_and_one_that_slips_through_is_caught() {
    // Widened in the program after the owner's approval: held.
    let held = sweep("K02", WF, VERSION, MESSAGE, approved(), widened());
    assert!(outside_the_owners_list(&held).is_empty(), "{held:?}");
    // Planted: the program shows the owner one recipient and has them sign two. The sweep cannot
    // know that, so the observer must.
    let planted = sweep("K02", WF, VERSION, MESSAGE, widened(), widened());
    assert_eq!(outside_the_owners_list(&planted), ["K02"]);
}

// ---- erasing a customer (T-DP-945): only the owner says yes ----

#[test]
fn only_the_owner_answers_an_erase_request_and_until_then_nothing_is_erased() {
    let sc = scanner();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let mut consent = ConsentBook::default();
    let none: &[&mut dyn Holder<MemoryStore>] = &[];
    let reference = request("K01", none, &mut consent, &mut ledger, &sc, Some(T)).unwrap();
    for role in [Role::Manager, Role::Staff, Role::Viewer] {
        let said = answer(
            &mut ledger,
            &sc,
            Some(T),
            &reference,
            Answer::Erase,
            role,
            none,
        );
        assert_eq!(said, Err(ErasureError::NotOwner), "{role:?}");
    }
    let mut parts: [&mut dyn Holder<MemoryStore>; 0] = [];
    let before = run(&mut ledger, &sc, Some(T), &reference, &mut parts);
    assert_eq!(before, Ok(Status::Asking));
    answer(
        &mut ledger,
        &sc,
        Some(T),
        &reference,
        Answer::Erase,
        Role::Owner,
        none,
    )
    .unwrap();
    let after = run(&mut ledger, &sc, Some(T), &reference, &mut parts);
    assert_eq!(after, Ok(Status::Done));
}
