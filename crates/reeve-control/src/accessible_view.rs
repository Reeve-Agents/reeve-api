//! T-UX-904 (F-UX-08, SEQ-UX-08): view data a screen reader and large text can use.
//!
//! Every INC-2 screen is described as [`ScreenData`]: its controls (each action has a plain
//! label) and its states (held, declined, expired, paused, over budget, outside workflow,
//! loading, offline, error), each with a short name and a short description in English and
//! Indonesian. A colour or an icon may be added as a hint, but never instead of words.
//!
//! - **Checks.** [`check`] reads each screen in both languages and reports a [`Finding`] for an
//!   unlabelled control, a colour or icon with no text, jargon, a translation that is missing,
//!   a line too long to reflow at large text, and two controls with the same label.
//!   [`missing_states`] lists states no screen describes.
//! - **No second copy of the words.** Lines come from the helpers that already hold them
//!   (`InboxAction::label`, `ItemStatus::label`, `p2_card`, `spend_limit`, `workflow_scope`,
//!   [`Surface`]). Only the three states that had no words yet (loading, offline, error) and the
//!   short descriptions of held, declined and expired are written here.
//! - **Read it.** [`render`] shows a screen in the owner's language through the same
//!   [`LanguageDesk`] as every other INC-2 line, so a missing translation shows marked English
//!   and is recorded, never blank.
//!
//! The web view contract (T-UX-902) is built in parallel; when it lands, its view types should
//! produce [`ScreenData`] through [`controls_from_choices`] and [`StateData::with_text`].
//! Library only: no screen, no network, no model.

use crate::clarify::explain_label;
use crate::decision_inbox::{InboxAction, ItemStatus};
use crate::global_pause::PauseBlock;
use crate::owner_language::{LanguageDesk, Line, Surface};
use crate::p2_card::{approve_label, wait_label};
use crate::p2_defs::Choice;
use crate::spend_limit::{Budget, Hold, HoldReason};
use crate::web_contract::{Inc2Screen, WebErrorKind, WebView};
use crate::workflow_scope::ScopeRefusal;
use reeve_verify::Lang;
use reeve_workflow::copy::contains_jargon;

/// Longest label that still fits a button at large text.
pub const MAX_LABEL: usize = 40;
/// Longest state name.
pub const MAX_NAME: usize = 30;
/// Longest state description (about two short sentences).
pub const MAX_DESCRIPTION: usize = 160;

/// The states an owner can meet on any INC-2 screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateKind {
    Held,
    Declined,
    Expired,
    Paused,
    OverBudget,
    OutsideWorkflow,
    Loading,
    Offline,
    Error,
}

/// A colour hint. Never the only cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    Green,
    Amber,
    Red,
    Grey,
}

/// An icon hint. Never the only cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Clock,
    Cross,
    Pause,
    Coin,
    Fence,
    Spinner,
    Plug,
    Warning,
}

/// Screen used when a state is described without a particular screen.
const GENERIC: Inc2Screen = Inc2Screen::DecisionInbox;

fn web_line(f: impl Fn(Lang) -> String) -> Line {
    Line::both("state_description", f)
}

/// The words of a loading, offline or error view from the web contract (T-UX-902), so they are
/// written once. Message first, then the next step.
fn web_text<T>(view: &WebView<T>) -> String {
    match view {
        WebView::Loading(s) => s.message.clone(),
        WebView::Offline(s) => format!("{} {}", s.message, s.next_step),
        WebView::Error(s) => format!("{} {}", s.message, s.next_step),
        WebView::Ready(_) => String::new(),
    }
}

impl StateKind {
    pub const ALL: [StateKind; 9] = [
        StateKind::Held,
        StateKind::Declined,
        StateKind::Expired,
        StateKind::Paused,
        StateKind::OverBudget,
        StateKind::OutsideWorkflow,
        StateKind::Loading,
        StateKind::Offline,
        StateKind::Error,
    ];

    /// The colour and icon that go with the words.
    pub fn cue(self) -> (Colour, Icon) {
        match self {
            StateKind::Held => (Colour::Amber, Icon::Clock),
            StateKind::Declined | StateKind::Expired => (Colour::Grey, Icon::Cross),
            StateKind::Paused => (Colour::Amber, Icon::Pause),
            StateKind::OverBudget => (Colour::Red, Icon::Coin),
            StateKind::OutsideWorkflow => (Colour::Red, Icon::Fence),
            StateKind::Loading => (Colour::Grey, Icon::Spinner),
            StateKind::Offline => (Colour::Amber, Icon::Plug),
            StateKind::Error => (Colour::Red, Icon::Warning),
        }
    }

    /// A short name.
    pub fn name(self) -> Line {
        let pair = |en: &str, id: &str| Line::pair("state_name", en, id);
        match self {
            StateKind::Held => Line::both("state_name", |l| ItemStatus::Held.label(l).into()),
            StateKind::Declined => {
                Line::both("state_name", |l| ItemStatus::Declined.label(l).into())
            }
            StateKind::Expired => Line::both("state_name", |l| ItemStatus::Expired.label(l).into()),
            StateKind::Paused => pair("Paused", "Dijeda"),
            StateKind::OverBudget => pair("Over budget", "Melebihi anggaran"),
            StateKind::OutsideWorkflow => pair("Not approved", "Belum disetujui"),
            StateKind::Loading => pair("Loading", "Memuat"),
            StateKind::Offline => pair("No connection", "Tidak ada koneksi"),
            StateKind::Error => pair("Something went wrong", "Ada yang salah"),
        }
    }

    /// A short description. Words that already exist elsewhere are reused, not copied.
    pub fn description(self) -> Line {
        let pair = |en: &str, id: &str| Line::pair("state_description", en, id);
        match self {
            StateKind::Held => pair(
                "Reeve is waiting for your answer. Nothing happens until you decide.",
                "Reeve menunggu jawaban Anda. Tidak ada yang terjadi sampai Anda memutuskan.",
            ),
            StateKind::Declined => pair(
                "This was declined. Nothing was sent.",
                "Ini ditolak. Tidak ada yang terkirim.",
            ),
            StateKind::Expired => pair(
                "No answer came within 24 hours, so this was declined. Nothing was sent.",
                "Tidak ada jawaban dalam 24 jam, jadi ini ditolak. Tidak ada yang terkirim.",
            ),
            StateKind::Paused => Surface::PauseBlocked(PauseBlock::Paused).line(),
            StateKind::OverBudget => {
                let held = Hold {
                    reason: HoldReason::CapReached,
                    remaining: Some(0),
                };
                let used_up = Budget {
                    cap: 1,
                    settled: 1,
                    reserved: 0,
                };
                Surface::BudgetHeld(&held, Some(&used_up)).line()
            }
            StateKind::OutsideWorkflow => {
                Line::both("state_description", |l| ScopeRefusal::message(l).into())
            }
            StateKind::Loading => web_line(|l| web_text(&WebView::<()>::loading(GENERIC, l))),
            StateKind::Offline => web_line(|l| web_text(&WebView::<()>::offline(GENERIC, l))),
            StateKind::Error => {
                web_line(|l| web_text(&WebView::<()>::error(GENERIC, l, WebErrorKind::Unavailable)))
            }
        }
    }
}

/// One action on a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlData {
    pub id: String,
    pub label: Line,
    pub icon: Option<Icon>,
    pub colour: Option<Colour>,
}

impl ControlData {
    /// A control with words only.
    pub fn new(id: &str, label: Line) -> ControlData {
        ControlData {
            id: id.to_string(),
            label,
            icon: None,
            colour: None,
        }
    }
}

/// One state a screen can be in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateData {
    pub state: StateKind,
    pub name: Line,
    pub description: Line,
    pub icon: Option<Icon>,
    pub colour: Option<Colour>,
}

impl StateData {
    /// The standard words, colour and icon for a state.
    pub fn standard(state: StateKind) -> StateData {
        let (colour, icon) = state.cue();
        StateData {
            state,
            name: state.name(),
            description: state.description(),
            icon: Some(icon),
            colour: Some(colour),
        }
    }

    /// The standard name and cues with a description read from a web contract view in each
    /// language.
    pub fn from_web(state: StateKind, view: impl Fn(Lang) -> WebView<()>) -> StateData {
        StateData {
            description: web_line(|l| web_text(&view(l))),
            ..StateData::standard(state)
        }
    }

    /// The standard name with a description built by the screen (for example a deadline text).
    pub fn with_text(state: StateKind, description_en: &str, description_id: &str) -> StateData {
        StateData {
            description: Line::pair("state_description", description_en, description_id),
            ..StateData::standard(state)
        }
    }
}

/// One screen's view data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenData {
    pub screen: &'static str,
    pub controls: Vec<ControlData>,
    pub states: Vec<StateData>,
}

/// Controls from the options of a view built once in English and once in Indonesian. The options
/// are matched by position, so both views must list them in the same order.
pub fn controls_from_choices(
    prefix: &str,
    english: &[Choice],
    indonesian: &[Choice],
) -> Vec<ControlData> {
    english
        .iter()
        .enumerate()
        .map(|(i, en)| {
            let id = indonesian.get(i).map(|c| c.label.as_str());
            ControlData::new(
                &format!("{prefix}-{}", i + 1),
                Line::new("choice", &en.label, id),
            )
        })
        .collect()
}

/// What is wrong with one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// No words in either language.
    Unlabelled,
    /// No words, only a colour or an icon.
    VisualOnly,
    /// A technical word.
    Jargon(&'static str),
    /// The words exist in only one language.
    NotTranslated,
    /// Longer than the limit, so it may be cut at large text.
    TooLong(usize),
    /// Another control on the same screen reads the same.
    DuplicateLabel,
}

/// One problem, with where it is. `item` is a control id or a state name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub screen: &'static str,
    pub item: String,
    pub lang: Lang,
    pub fault: Fault,
}

fn blank(s: &str) -> bool {
    s.trim().is_empty()
}

fn check_line(
    out: &mut Vec<Finding>,
    screen: &'static str,
    item: &str,
    line: &Line,
    lang: Lang,
    max: usize,
    visual: bool,
) {
    let mut add = |fault| {
        out.push(Finding {
            screen,
            item: item.to_string(),
            lang,
            fault,
        })
    };
    let missing_both = blank(&line.english) && line.indonesian.as_deref().is_none_or(blank);
    if missing_both {
        add(if visual {
            Fault::VisualOnly
        } else {
            Fault::Unlabelled
        });
        return;
    }
    let shown = line.show(lang);
    if shown.fell_back {
        add(Fault::NotTranslated);
    }
    if let Some(word) = contains_jargon(&shown.text) {
        add(Fault::Jargon(word));
    }
    let len = shown.text.chars().count();
    if len > max {
        add(Fault::TooLong(len));
    }
}

/// Every problem on the given screens, read in English and in Indonesian. Empty when all is well.
pub fn check(screens: &[ScreenData]) -> Vec<Finding> {
    let mut out = vec![];
    for s in screens {
        for lang in [Lang::English, Lang::Indonesian] {
            let mut seen: Vec<(String, &str)> = vec![];
            for c in &s.controls {
                let visual = c.icon.is_some() || c.colour.is_some();
                check_line(&mut out, s.screen, &c.id, &c.label, lang, MAX_LABEL, visual);
                let has_words = !blank(&c.label.english)
                    || c.label.indonesian.as_deref().is_some_and(|t| !blank(t));
                let text = c.label.show(lang).text;
                if has_words {
                    if seen.iter().any(|(t, _)| *t == text) {
                        out.push(Finding {
                            screen: s.screen,
                            item: c.id.clone(),
                            lang,
                            fault: Fault::DuplicateLabel,
                        });
                    }
                    seen.push((text, &c.id));
                }
            }
            for st in &s.states {
                let visual = st.icon.is_some() || st.colour.is_some();
                let item = format!("{:?}", st.state);
                check_line(&mut out, s.screen, &item, &st.name, lang, MAX_NAME, visual);
                check_line(
                    &mut out,
                    s.screen,
                    &item,
                    &st.description,
                    lang,
                    MAX_DESCRIPTION,
                    visual,
                );
            }
        }
    }
    out
}

/// States that no screen describes.
pub fn missing_states(screens: &[ScreenData]) -> Vec<StateKind> {
    StateKind::ALL
        .into_iter()
        .filter(|k| {
            !screens
                .iter()
                .flat_map(|s| &s.states)
                .any(|s| s.state == *k)
        })
        .collect()
}

/// The INC-2 screens as view data, built from the helpers that hold the words.
pub fn inc2_screens() -> Vec<ScreenData> {
    let both = |key: &'static str, f: fn(Lang) -> &'static str| Line::both(key, |l| f(l).into());
    let from_state = StateData::standard;
    let inbox_controls = [
        (InboxAction::Approve, "approve"),
        (InboxAction::Decline, "decline"),
        (InboxAction::RequestChange, "change"),
        (InboxAction::RequestNewReview, "ask-again"),
        (InboxAction::ExplainFirst, "explain-first"),
    ]
    .map(|(a, id)| ControlData::new(id, Line::both("action", |l| a.label(l).into())))
    .to_vec();
    let spend = |lang| {
        let held = Hold {
            reason: HoldReason::UnknownPrice,
            remaining: None,
        };
        crate::spend_limit::hold_card(&held, None, lang)
            .map(|c| c.options)
            .unwrap_or_default()
    };
    let mut screens = vec![
        ScreenData {
            screen: "decision_inbox",
            controls: inbox_controls,
            states: [StateKind::Held, StateKind::Declined, StateKind::Expired]
                .map(from_state)
                .to_vec(),
        },
        ScreenData {
            screen: "approval_card",
            controls: vec![
                ControlData::new("approve", both("action", approve_label)),
                ControlData::new("not-yet", both("action", wait_label)),
                ControlData::new("explain-first", both("action", explain_label)),
            ],
            states: vec![from_state(StateKind::Held)],
        },
        ScreenData {
            screen: "spend_hold",
            controls: controls_from_choices(
                "option",
                &spend(Lang::English),
                &spend(Lang::Indonesian),
            ),
            states: vec![from_state(StateKind::OverBudget)],
        },
        ScreenData {
            screen: "pause",
            controls: vec![],
            states: vec![from_state(StateKind::Paused)],
        },
        ScreenData {
            screen: "workflow_stop",
            controls: vec![],
            states: vec![from_state(StateKind::OutsideWorkflow)],
        },
    ];
    screens.extend(web_screens());
    screens
}

fn screen_name(screen: Inc2Screen) -> &'static str {
    match screen {
        Inc2Screen::DailyView => "web_daily_view",
        Inc2Screen::DecisionInbox => "web_decision_inbox",
        Inc2Screen::ExplainFirst => "web_explain_first",
        Inc2Screen::Deadline => "web_deadline",
        Inc2Screen::SpendLimit => "web_spend_limit",
        Inc2Screen::WorkflowScope => "web_workflow_scope",
        Inc2Screen::HealthStatus => "web_health_status",
        Inc2Screen::BusinessMemory => "web_business_memory",
        Inc2Screen::SharedList => "web_shared_list",
    }
}

/// The loading, offline and error views of every web screen, with their buttons and the error
/// prompt options, read from the web contract (T-UX-902).
fn web_screens() -> Vec<ScreenData> {
    let screens = [
        Inc2Screen::DailyView,
        Inc2Screen::DecisionInbox,
        Inc2Screen::ExplainFirst,
        Inc2Screen::Deadline,
        Inc2Screen::SpendLimit,
        Inc2Screen::WorkflowScope,
        Inc2Screen::HealthStatus,
        Inc2Screen::BusinessMemory,
        Inc2Screen::SharedList,
    ];
    let mut out: Vec<ScreenData> = screens
        .into_iter()
        .map(|sc| {
            let loading = |l| WebView::<()>::loading(sc, l);
            let offline = |l| WebView::<()>::offline(sc, l);
            let error = |l| WebView::<()>::error(sc, l, WebErrorKind::Unavailable);
            ScreenData {
                screen: screen_name(sc),
                controls: [
                    web_control("cancel", loading),
                    web_control("retry", offline),
                ]
                .into_iter()
                .flatten()
                .collect(),
                states: vec![
                    StateData::from_web(StateKind::Loading, loading),
                    StateData::from_web(StateKind::Offline, offline),
                    StateData::from_web(StateKind::Error, error),
                ],
            }
        })
        .collect();
    for kind in [
        WebErrorKind::SessionExpired,
        WebErrorKind::Unauthorized,
        WebErrorKind::OtherOwner,
        WebErrorKind::VersionChanged,
        WebErrorKind::ClockUnavailable,
        WebErrorKind::WrongLanguage,
    ] {
        let error = move |l| WebView::<()>::error(GENERIC, l, kind);
        let mut controls: Vec<ControlData> = web_control("retry", error).into_iter().collect();
        if let (WebView::Error(en), WebView::Error(id)) =
            (error(Lang::English), error(Lang::Indonesian))
        {
            if let (Some(a), Some(b)) = (&en.prompt, &id.prompt) {
                let have: Vec<String> = controls.iter().map(|c| c.label.english.clone()).collect();
                controls.extend(
                    controls_from_choices("prompt", &a.options, &b.options)
                        .into_iter()
                        .filter(|c| !have.contains(&c.label.english)),
                );
            }
        }
        out.push(ScreenData {
            screen: "web_error",
            controls,
            states: vec![StateData::from_web(StateKind::Error, error)],
        });
    }
    out
}

/// The one button a web view state carries (cancel or retry), if it has one.
fn web_control(id: &str, view: impl Fn(Lang) -> WebView<()>) -> Option<ControlData> {
    let label = |l| match view(l) {
        WebView::Loading(s) => Some(s.cancel_label),
        WebView::Offline(s) => Some(s.retry_label),
        WebView::Error(s) => s.retry_label,
        WebView::Ready(_) => None,
    };
    let (en, idn) = (label(Lang::English)?, label(Lang::Indonesian)?);
    Some(ControlData::new(
        id,
        Line::new("web_button", &en, Some(&idn)),
    ))
}

/// A screen in the owner's language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    /// `(control id, label)`. The label is the whole accessible name.
    pub controls: Vec<(String, String)>,
    /// `(state, name, description)`. Read the name first, then the description.
    pub states: Vec<(StateKind, String, String)>,
}

/// Show a screen through the owner's language desk. Missing translations are marked and recorded.
pub fn render(desk: &mut LanguageDesk, screen: &ScreenData) -> Rendered {
    Rendered {
        controls: screen
            .controls
            .iter()
            .map(|c| (c.id.clone(), desk.show(&c.label)))
            .collect(),
        states: screen
            .states
            .iter()
            .map(|s| (s.state, desk.show(&s.name), desk.show(&s.description)))
            .collect(),
    }
}
