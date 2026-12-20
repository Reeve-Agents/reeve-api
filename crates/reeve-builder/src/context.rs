//! What the Builder is given for one saved request (T-AG-801, BP-11.1.1.2, F-AG-06, F-DP-01).
//!
//! A saved request is joined with the owner's declared business pack (the words a room, a
//! tenant and rent stand for, the due day, the rent amount) and the mock connectors the owner
//! allowed. Nothing else is attached: not the owner's ID, not a connector the owner did not
//! declare, and not a real connector.
//!
//! The pack and the connector list come in through two small traits. [`seeded`] holds local
//! stand-ins with the seeded boarding-house values (BR-005). When `reeve-packs` (T-DP-800,
//! T-DP-801) and `reeve-connectors` (T-CN-801, T-CN-803) land, they implement the same traits
//! and the stand-ins are deleted. Nothing here calls a model or the network.

use reeve_api::requests::{OwnerRequest, RequestStore};
use serde::Serialize;
use std::fmt;

/// One word in both owner languages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Noun {
    pub en: String,
    pub id: String,
}

impl Noun {
    pub fn new(en: &str, id: &str) -> Noun {
        Noun {
            en: en.to_string(),
            id: id.to_string(),
        }
    }
}

/// The words an owner of this kind of business uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackNouns {
    /// What is rented or sold, for example a room.
    pub unit: Noun,
    /// Who pays, for example a tenant.
    pub person: Noun,
    /// What is owed, for example rent.
    pub bill: Noun,
}

/// Seeded facts of one business pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackProfile {
    pub id: String,
    pub nouns: PackNouns,
    /// Day of the month the bill falls due (rent is due on the 1st, BR-005).
    pub due_day: u8,
    /// Usual bill in whole rupiah.
    pub bill_rupiah: u64,
    /// Number of units in the seeded sample.
    pub units: u32,
    /// Days late on which a reminder may go out (BR-005).
    pub late_reminder_days: Vec<u32>,
    /// Earliest send time, minutes after midnight WIB (08:00, BR-005).
    pub earliest_send_minute_wib: u16,
}

/// Whether a connector action only reads or can also send or change something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Access {
    Read,
    Write,
}

/// One named action a connector offers, for example `mock_records.list_unpaid`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolDef {
    pub id: String,
    pub access: Access,
}

/// A connector the Builder may be told about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Connector {
    pub id: String,
    /// Plain description for the owner, for example "Your tenant sheet".
    pub description: String,
    /// True for the pretend connectors used before launch. Anything else is refused here.
    pub mock: bool,
    pub tools: Vec<ToolDef>,
}

pub trait PackSource {
    fn pack(&self, id: &str) -> Option<PackProfile>;
}

pub trait ConnectorSource {
    fn connector(&self, id: &str) -> Option<Connector>;
}

/// What the owner chose: one pack and the connectors to use with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub pack: String,
    pub connectors: Vec<String>,
}

impl Declaration {
    /// The seeded choice for a new boarding-house owner: the boarding-house pack with the
    /// mock tenant sheet and the mock chat. No setup needed.
    pub fn seeded() -> Declaration {
        Declaration {
            pack: seeded::BOARDING_HOUSE.to_string(),
            connectors: vec![
                seeded::MOCK_RECORDS.to_string(),
                seeded::MOCK_CHAT.to_string(),
            ],
        }
    }
}

/// Everything the Builder sees for one request. It holds the owner's pseudonym, never the
/// owner ID, so what the Builder works from cannot reveal who the owner is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuilderContext {
    pub request_id: String,
    pub pseudonym: String,
    pub request_text: String,
    pub pack: PackProfile,
    pub connectors: Vec<Connector>,
}

impl BuilderContext {
    /// Every action the Builder may bind a step to, in declaration order.
    pub fn tool_ids(&self) -> Vec<&str> {
        self.connectors
            .iter()
            .flat_map(|c| c.tools.iter().map(|t| t.id.as_str()))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextError {
    UnknownRequest(String),
    UnknownPack(String),
    UnknownConnector(String),
    /// A connector that is not a pretend one. Real connectors stay off until launch.
    RealConnectorRefused(String),
}

impl fmt::Display for ContextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContextError::UnknownRequest(id) => {
                write!(f, "Reeve cannot find the saved request {id}")
            }
            ContextError::UnknownPack(id) => {
                write!(f, "Reeve does not know the kind of business \"{id}\" yet")
            }
            ContextError::UnknownConnector(id) => {
                write!(f, "Reeve does not know the app \"{id}\" yet")
            }
            ContextError::RealConnectorRefused(id) => {
                write!(
                    f,
                    "The app \"{id}\" is not a practice app, so it stays off for now"
                )
            }
        }
    }
}

impl std::error::Error for ContextError {}

/// Join one request with the owner's declared pack and connectors.
pub fn attach(
    request: &OwnerRequest,
    declaration: &Declaration,
    packs: &dyn PackSource,
    connectors: &dyn ConnectorSource,
) -> Result<BuilderContext, ContextError> {
    let pack = packs
        .pack(&declaration.pack)
        .ok_or_else(|| ContextError::UnknownPack(declaration.pack.clone()))?;
    let mut attached: Vec<Connector> = Vec::new();
    for id in &declaration.connectors {
        if attached.iter().any(|c| &c.id == id) {
            continue;
        }
        let connector = connectors
            .connector(id)
            .ok_or_else(|| ContextError::UnknownConnector(id.clone()))?;
        if !connector.mock {
            return Err(ContextError::RealConnectorRefused(id.clone()));
        }
        attached.push(connector);
    }
    Ok(BuilderContext {
        request_id: request.id.clone(),
        pseudonym: request.pseudonym.clone(),
        request_text: request.text.clone(),
        pack,
        connectors: attached,
    })
}

/// Load a saved request by ID and attach its context.
pub fn attach_saved(
    store: &RequestStore,
    request_id: &str,
    declaration: &Declaration,
    packs: &dyn PackSource,
    connectors: &dyn ConnectorSource,
) -> Result<BuilderContext, ContextError> {
    let request = store
        .get(request_id)
        .ok_or_else(|| ContextError::UnknownRequest(request_id.to_string()))?;
    attach(request, declaration, packs, connectors)
}

/// Local stand-ins for the boarding-house pack and the mock connectors.
pub mod seeded {
    use super::*;

    pub const BOARDING_HOUSE: &str = "boarding_house";
    pub const MOCK_RECORDS: &str = "mock_records";
    pub const MOCK_CHAT: &str = "mock_chat";
    /// Offered by the stand-in but not part of the seeded choice, so tests can show that an
    /// app the owner did not declare never reaches the Builder.
    pub const MOCK_CALENDAR: &str = "mock_calendar";

    pub struct SeededPacks;

    impl PackSource for SeededPacks {
        fn pack(&self, id: &str) -> Option<PackProfile> {
            (id == BOARDING_HOUSE).then(|| PackProfile {
                id: BOARDING_HOUSE.to_string(),
                nouns: PackNouns {
                    unit: Noun::new("room", "kamar"),
                    person: Noun::new("tenant", "penyewa"),
                    bill: Noun::new("rent", "sewa"),
                },
                due_day: 1,
                bill_rupiah: 1_500_000,
                units: 30,
                late_reminder_days: vec![3, 10],
                earliest_send_minute_wib: 480,
            })
        }
    }

    pub struct SeededConnectors;

    fn tool(id: &str, access: Access) -> ToolDef {
        ToolDef {
            id: id.to_string(),
            access,
        }
    }

    impl ConnectorSource for SeededConnectors {
        fn connector(&self, id: &str) -> Option<Connector> {
            let (description, tools) = match id {
                MOCK_RECORDS => (
                    "Your tenant sheet (practice copy)",
                    vec![tool("mock_records.list_unpaid", Access::Read)],
                ),
                MOCK_CHAT => (
                    "Your chat app (practice copy)",
                    vec![tool("mock_chat.send_reminder", Access::Write)],
                ),
                MOCK_CALENDAR => (
                    "Your calendar (practice copy)",
                    vec![tool("mock_calendar.list_events", Access::Read)],
                ),
                _ => return None,
            };
            Some(Connector {
                id: id.to_string(),
                description: description.to_string(),
                mock: true,
                tools,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::seeded::*;
    use super::*;
    use reeve_workflow::copy::contains_jargon;

    const T: i64 = 1_797_814_800;

    fn store_with_request() -> RequestStore {
        let mut s = RequestStore::in_memory();
        s.save(
            "owner-1",
            "O01",
            "remind tenants 3 days before rent is due",
            T,
        )
        .unwrap();
        s
    }

    fn attach_seeded(decl: &Declaration) -> Result<BuilderContext, ContextError> {
        attach_saved(
            &store_with_request(),
            "REQ-0001",
            decl,
            &SeededPacks,
            &SeededConnectors,
        )
    }

    #[test]
    fn saved_request_loads_the_boarding_house_without_setup() {
        let ctx = attach_seeded(&Declaration::seeded()).unwrap();
        assert_eq!(ctx.request_id, "REQ-0001");
        assert_eq!(ctx.pseudonym, "O01");
        assert_eq!(ctx.request_text, "remind tenants 3 days before rent is due");
        assert_eq!(ctx.pack.id, "boarding_house");
        assert_eq!(ctx.pack.due_day, 1);
        assert_eq!(ctx.pack.bill_rupiah, 1_500_000);
        assert_eq!(ctx.pack.late_reminder_days, vec![3, 10]);
        assert_eq!(ctx.pack.earliest_send_minute_wib, 480);
        assert_eq!(ctx.pack.nouns.unit, Noun::new("room", "kamar"));
        assert_eq!(ctx.pack.nouns.person, Noun::new("tenant", "penyewa"));
        assert_eq!(ctx.pack.nouns.bill, Noun::new("rent", "sewa"));
        assert_eq!(
            ctx.tool_ids(),
            ["mock_records.list_unpaid", "mock_chat.send_reminder"]
        );
    }

    #[test]
    fn only_the_declared_connectors_reach_the_builder() {
        let decl = Declaration {
            pack: BOARDING_HOUSE.to_string(),
            connectors: vec![MOCK_RECORDS.to_string()],
        };
        let ctx = attach_seeded(&decl).unwrap();
        assert_eq!(ctx.tool_ids(), ["mock_records.list_unpaid"]);
        let seeded_all = attach_seeded(&Declaration::seeded()).unwrap();
        assert!(seeded_all.connectors.iter().all(|c| c.id != MOCK_CALENDAR));
        assert!(!serde_json::to_string(&seeded_all)
            .unwrap()
            .contains("calendar"));
    }

    #[test]
    fn each_action_belongs_to_its_connector_and_nothing_is_wildcarded() {
        let ctx = attach_seeded(&Declaration::seeded()).unwrap();
        for c in &ctx.connectors {
            assert!(c.mock);
            for t in &c.tools {
                assert!(t.id.starts_with(&format!("{}.", c.id)), "{}", t.id);
                assert!(!t.id.contains('*'));
            }
        }
        let write_tools: Vec<&str> = ctx
            .connectors
            .iter()
            .flat_map(|c| &c.tools)
            .filter(|t| t.access == Access::Write)
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(write_tools, ["mock_chat.send_reminder"]);
    }

    #[test]
    fn the_owner_id_never_reaches_the_builder() {
        let json = serde_json::to_string(&attach_seeded(&Declaration::seeded()).unwrap()).unwrap();
        assert!(!json.contains("owner-1"));
        assert!(json.contains("O01"));
    }

    #[test]
    fn repeated_connectors_are_attached_once() {
        let decl = Declaration {
            pack: BOARDING_HOUSE.to_string(),
            connectors: vec![
                MOCK_CHAT.to_string(),
                MOCK_CHAT.to_string(),
                MOCK_RECORDS.to_string(),
            ],
        };
        let ctx = attach_seeded(&decl).unwrap();
        assert_eq!(ctx.connectors.len(), 2);
    }

    #[test]
    fn unknown_things_are_refused_in_plain_words() {
        let bad_pack = Declaration {
            pack: "bakery".to_string(),
            ..Declaration::seeded()
        };
        let err = attach_seeded(&bad_pack).unwrap_err();
        assert_eq!(err, ContextError::UnknownPack("bakery".to_string()));
        let bad_app = Declaration {
            pack: BOARDING_HOUSE.to_string(),
            connectors: vec!["mock_fax".to_string()],
        };
        let err2 = attach_seeded(&bad_app).unwrap_err();
        assert_eq!(err2, ContextError::UnknownConnector("mock_fax".to_string()));
        let err3 = attach_saved(
            &store_with_request(),
            "REQ-0009",
            &Declaration::seeded(),
            &SeededPacks,
            &SeededConnectors,
        )
        .unwrap_err();
        assert_eq!(err3, ContextError::UnknownRequest("REQ-0009".to_string()));
        for e in [
            err,
            err2,
            err3,
            ContextError::RealConnectorRefused("x".to_string()),
        ] {
            assert_eq!(contains_jargon(&e.to_string()), None, "{e}");
        }
    }

    struct RealChat;
    impl ConnectorSource for RealChat {
        fn connector(&self, id: &str) -> Option<Connector> {
            Some(Connector {
                id: id.to_string(),
                description: "Live chat".to_string(),
                mock: false,
                tools: vec![],
            })
        }
    }

    #[test]
    fn a_real_connector_is_refused_even_when_declared() {
        let err = attach_saved(
            &store_with_request(),
            "REQ-0001",
            &Declaration::seeded(),
            &SeededPacks,
            &RealChat,
        )
        .unwrap_err();
        assert_eq!(
            err,
            ContextError::RealConnectorRefused(MOCK_RECORDS.to_string())
        );
    }

    struct BakeryPack;
    impl PackSource for BakeryPack {
        fn pack(&self, id: &str) -> Option<PackProfile> {
            (id == "bakery").then(|| PackProfile {
                id: "bakery".to_string(),
                nouns: PackNouns {
                    unit: Noun::new("order", "pesanan"),
                    person: Noun::new("customer", "pelanggan"),
                    bill: Noun::new("invoice", "faktur"),
                },
                due_day: 15,
                bill_rupiah: 250_000,
                units: 12,
                late_reminder_days: vec![7],
                earliest_send_minute_wib: 540,
            })
        }
    }

    #[test]
    fn the_same_code_serves_another_kind_of_business() {
        let decl = Declaration {
            pack: "bakery".to_string(),
            connectors: vec![MOCK_CHAT.to_string()],
        };
        let ctx = attach_saved(
            &store_with_request(),
            "REQ-0001",
            &decl,
            &BakeryPack,
            &SeededConnectors,
        )
        .unwrap();
        assert_eq!(ctx.pack.nouns.bill.en, "invoice");
        assert_eq!(ctx.tool_ids(), ["mock_chat.send_reminder"]);
    }
}
