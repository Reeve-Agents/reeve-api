//! End to end: one saved request meets the real boarding-house pack and the real practice apps
//! (T-AG-801), and what the Builder is shown goes through the connector rules (T-CN-800, T-CN-801).
//!
//! Every value is invented. The pack and the apps come from `reeve-packs` and `reeve-connectors`;
//! nothing here is a stand-in.

use reeve_api::requests::RequestStore;
use reeve_builder::context::{attach_saved, Access, ContextError, Declaration};
use reeve_builder::sources::{SeededConnectors, SeededPacks, MOCK_CHAT};
use reeve_connectors::mock_registry::{approved_tools, Mode, READ_TOOL, WRITE_TOOL};
use reeve_connectors::resolver::{resolve_recipe, ActionWish, StepWish, Work};
use reeve_packs::boarding_house::{self, EARLIEST_SEND_MINUTE};

const T: i64 = 1_797_814_800;

fn store() -> RequestStore {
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

#[test]
fn a_saved_request_runs_from_context_to_a_zero_cost_manifest() {
    let ctx = attach_saved(
        &store(),
        "REQ-0001",
        &Declaration::seeded(),
        &SeededPacks,
        &SeededConnectors,
    )
    .unwrap();

    // The pack facts are the ones `reeve-packs` holds, not copies.
    let profile = boarding_house::profile();
    assert_eq!(ctx.pack.id, boarding_house::PACK_ID);
    assert_eq!(ctx.pack.units, profile.units);
    assert_eq!(ctx.pack.bill_rupiah, profile.usual_bill_rupiah);
    assert_eq!(
        u32::from(ctx.pack.earliest_send_minute_wib),
        EARLIEST_SEND_MINUTE
    );

    // The Builder sees exactly the approved tools, no more and no fewer.
    let approved: Vec<String> = approved_tools().into_iter().map(|t| t.id).collect();
    assert_eq!(ctx.tool_ids(), approved);
    let writes: Vec<&str> = ctx
        .connectors
        .iter()
        .flat_map(|c| &c.tools)
        .filter(|t| t.access == Access::Write)
        .map(|t| t.id.as_str())
        .collect();
    assert_eq!(writes, [WRITE_TOOL]);

    // Lay out the recipe with only what the Builder was shown. It resolves to those two actions.
    let tools = ctx.tool_ids();
    let read = [tools[0]];
    let write = [tools[1]];
    let manifest = resolve_recipe(&[
        StepWish {
            name: "Find unpaid",
            action: Some(ActionWish {
                mode: Mode::Read,
                tool_ids: &read,
                scopes: &[],
            }),
            work: Work::Code,
        },
        StepWish {
            name: "Send reminder",
            action: Some(ActionWish {
                mode: Mode::Write,
                tool_ids: &write,
                scopes: &[],
            }),
            work: Work::Code,
        },
    ])
    .unwrap();
    assert_eq!(manifest.actions(), [READ_TOOL, WRITE_TOOL]);
    assert_eq!(manifest.estimate_rp, 0);

    // The pack the Builder was given also has the checks the Auditor will run on this recipe.
    let checks = boarding_house::select_checks(boarding_house::AUDIT_PROCESS).unwrap();
    assert_eq!(checks.len(), boarding_house::REQUIRED_CHECKS.len());
}

#[test]
fn an_app_the_owner_did_not_declare_never_reaches_the_builder() {
    let only_sheet = Declaration {
        pack: boarding_house::PACK_ID.to_string(),
        connectors: vec!["mock_records".to_string()],
    };
    let ctx = attach_saved(
        &store(),
        "REQ-0001",
        &only_sheet,
        &SeededPacks,
        &SeededConnectors,
    )
    .unwrap();
    assert_eq!(ctx.tool_ids(), [READ_TOOL]);
    assert!(!serde_json::to_string(&ctx).unwrap().contains(MOCK_CHAT));
}

#[test]
fn an_unknown_pack_or_app_is_refused() {
    let bad_pack = Declaration {
        pack: "boarding_house".to_string(), // wrong spelling: the real id has a hyphen
        ..Declaration::seeded()
    };
    assert_eq!(
        attach_saved(
            &store(),
            "REQ-0001",
            &bad_pack,
            &SeededPacks,
            &SeededConnectors
        )
        .unwrap_err(),
        ContextError::UnknownPack("boarding_house".to_string())
    );
    let bad_app = Declaration {
        pack: boarding_house::PACK_ID.to_string(),
        connectors: vec!["mock_calendar".to_string()],
    };
    assert_eq!(
        attach_saved(
            &store(),
            "REQ-0001",
            &bad_app,
            &SeededPacks,
            &SeededConnectors
        )
        .unwrap_err(),
        ContextError::UnknownConnector("mock_calendar".to_string())
    );
}
