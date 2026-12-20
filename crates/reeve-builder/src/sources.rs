//! The real pack and app lists behind [`PackSource`] and [`ConnectorSource`] (T-AG-801).
//!
//! The packs come from `reeve-packs` and the practice apps from `reeve-connectors`. This file only
//! translates their facts into what the Builder is shown. It holds no values of its own, so the
//! Builder cannot see a pack or an app that the approved lists do not have.

use crate::context::{
    Access, Connector, ConnectorSource, Noun, PackNouns, PackProfile, PackSource, ToolDef,
};
use reeve_connectors::mock_registry::{self, Mode};
use reeve_packs::boarding_house;

/// Pack id of the seeded boarding-house pack.
pub const BOARDING_HOUSE: &str = boarding_house::PACK_ID;
/// The practice records sheet.
pub const MOCK_RECORDS: &str = "mock_records";
/// The practice chat.
pub const MOCK_CHAT: &str = "mock_chat";

fn noun(n: boarding_house::Noun) -> Noun {
    Noun::new(n.en, n.id)
}

/// The packs that exist in `reeve-packs`. Today that is the boarding house.
pub struct SeededPacks;

impl PackSource for SeededPacks {
    fn pack(&self, id: &str) -> Option<PackProfile> {
        if id != BOARDING_HOUSE {
            return None;
        }
        let p = boarding_house::profile();
        Some(PackProfile {
            id: p.id.to_string(),
            nouns: PackNouns {
                unit: noun(p.unit),
                person: noun(p.person),
                bill: noun(p.bill),
            },
            due_day: p.due_day,
            bill_rupiah: p.usual_bill_rupiah,
            units: p.units,
            late_reminder_days: p.late_reminder_days,
            earliest_send_minute_wib: p.earliest_send_minute as u16,
        })
    }
}

/// The practice apps behind the approved mock tools of `reeve-connectors`. Every one is a mock.
pub struct SeededConnectors;

impl ConnectorSource for SeededConnectors {
    fn connector(&self, id: &str) -> Option<Connector> {
        let app = mock_registry::app(id)?;
        Some(Connector {
            id: app.id,
            description: app.description,
            mock: true,
            tools: app
                .tools
                .into_iter()
                .map(|t| ToolDef {
                    id: t.id,
                    access: match t.mode {
                        Mode::Read => Access::Read,
                        Mode::Write => Access::Write,
                    },
                })
                .collect(),
        })
    }
}
