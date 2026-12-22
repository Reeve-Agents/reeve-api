//! Reeve control modules in Rust (ADR-0006).
//!
//! Library only: no network, no clock, no model calls.

pub mod accessible_view;
pub mod app_start;
pub mod approval_hold;
pub mod approval_settlement;
pub mod ask_reeve;
pub mod autonomy;
pub mod booking_reminder;
pub mod chat_adapter;
pub mod chat_decision;
pub mod clarify;
pub mod clock_sim;
pub mod confirm;
pub mod connection_setup;
pub mod connector_consent;
pub mod connector_health;
pub mod cost_card;
pub mod crew;
pub mod customer_record;
pub mod daily_digest;
pub mod daily_view;
pub mod decision_deadline;
pub mod decision_inbox;
pub mod dispatch;
pub mod draft_editor;
pub mod draft_release;
pub mod explain_first;
pub mod files_boundary;
pub mod first_enquiry;
pub mod global_pause;
pub mod guided_setup;
pub mod health;
pub mod held_inbox;
pub mod history;
pub mod inbound_day;
pub mod inbound_gate;
pub mod intake;
pub mod keep_simple;
pub mod lead_capture;
pub mod limits;
pub mod order_receive;
pub mod order_record;
pub mod outbox;
pub mod outbox_gate;
pub mod owner_email;
pub mod owner_language;
pub mod owner_question;
pub mod p2_card;
pub mod p2_defs;
pub mod proof_badge;
pub mod quote_followup;
pub mod recipe_steps;
pub mod recipe_view;
pub mod reply_routing;
pub mod role;
pub mod run_explain;
pub mod run_start;
pub mod schedule;
pub mod self_check;
pub mod send_record;
pub mod sheet_connector;
pub mod spend_limit;
pub mod unknown_answer;
pub mod version_summary;
pub mod whatsapp_cloud;
pub mod workflow_scope;

pub mod status_view;
pub mod table_connector;
pub mod web_contract;

pub mod quote;

pub mod booking_slot;
