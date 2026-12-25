# Experience features (UX)

Owner-facing examples are synthetic. All new flows are planned; a partial or built label applies only to the cited code. Costs and time estimates must be measured before display.

## F-UX-01 Home overview

- **Who:** Owner, with Reeve app and API acting within the owner’s permissions.
- **Trigger:** the owner opens Home.
- **Outcome:** show decisions, recent agent activity and available money information in plain words.
- **Data touched:** authorised summaries, activity and decision counts.
- **Failure cases:** unavailable or stale balance is labelled unavailable, never zero.
- **Decision message:** "Review today’s decisions?" Options: Review decisions (recommended: pending items may need attention); Not now; Explain first. Impact: the owner sees outstanding work. Risk: a stale summary can omit a recent change. Cost and time: [AWAITING DATA: measured cost in rupiah and time in minutes]. Default if unanswered by [AWAITING DECISION: deadline]: nothing is approved or sent. Undo: leave the screen without changing data.
- **Today:** Partial: reeve-web `src/owner/OwnerApp.tsx:194` defines Today, and the owner screens of the runnable program show the real day in English and Indonesian (`apps/owner/app/today.js`, `T-UX-950`), also inside the Mac app (`T-PL-961`); the data is the program's own on this computer and every send is to a practice chat. Sequence SEQ-UX-01. Shared list view data (T-UX-940, `crates/reeve-control/src/list_view.rs`): one list of requests and orders in plain words, English and Indonesian, with one question when a request waits; mock data and a demo, no real screen.

## F-UX-02 Plain-words recipe editor

- **Who:** Owner, with Reeve app and API acting within the owner’s permissions.
- **Trigger:** the owner wants to create or change a recipe.
- **Outcome:** show when something happens, what Reeve does and what needs approval; retain the optional canvas separately.
- **Data touched:** draft recipe and its version, never connector secrets.
- **Failure cases:** invalid or incomplete recipe stays a draft and never runs.
- **Decision message:** "Save this recipe as a draft?" Options: Save draft (recommended: saving preserves work for review); Discard draft; Explain first. Impact: the proposed recipe is saved without starting. Risk: a draft can contain incorrect business rules. Cost and time: [AWAITING DATA: measured cost in rupiah and time in minutes]. Default if unanswered by [AWAITING DECISION: deadline]: leave the draft unsaved; no automation starts. Undo: discard or edit the draft before approval.
- **Today:** Planned, no code yet for this recipe editor. Sequence SEQ-UX-02.

## F-UX-03 Decision inbox

- **Who:** Owner, with Reeve app and API acting within the owner’s permissions.
- **Trigger:** an action needs an authorised owner decision.
- **Outcome:** show one held action at a time, its impact, cost, expiry and safe choice.
- **Data touched:** held action, exact version, deadline and decision receipt.
- **Failure cases:** missing item or changed version is refused; unanswered held actions decline after 24 hours.
- **Decision message:** "Review this held action?" Options: Review now (recommended: review gives the owner the action details); Decline; Explain first. Impact: a decision may release an action only after approval. Risk: a stale item could otherwise be mistaken for the current one. Cost and time: [AWAITING DATA: measured cost in rupiah and time in minutes]. Default if unanswered: decline at 24 hours and record the outcome. Undo: a declined action requires a new request.
- **Today:** Partial: reeve-web `src/owner/OwnerApp.tsx:456` defines LiveHeld; the full P2 inbox is planned. Sequence SEQ-UX-03. The shared list (T-UX-940, `crates/reeve-control/src/list_view.rs`) asks the owner or a manager one question when a request waits; mock data and a demo, not the full inbox.

## F-UX-04 Desktop application

- **Who:** Owner, with Reeve app and API acting within the owner’s permissions.
- **Trigger:** the owner installs and opens the desktop package.
- **Outcome:** open the owner workspace in an installable desktop application, not a PWA.
- **Data touched:** local settings, authorised cached data and session state.
- **Failure cases:** failed update or offline access preserves data and reports no remote action.
- **Decision message:** "Install the available update?" Options: Install later (recommended: waiting avoids interrupting current work); Install now; Explain first. Impact: an update may require a restart. Risk: an unverified or failed update can interrupt work. Cost and time: [AWAITING DATA: measured cost in rupiah and time in minutes]. Default if unanswered by [AWAITING DECISION: deadline]: keep the current version. Undo: roll back only when a compatible signed version exists.
- **Today:** Partial: the Tauri 2 shell (`apps/owner/src-tauri`, `T-UX-906`, `T-PL-961`, KEP-19) runs the program inside a Mac app (`.app` built and started on one Mac); `.dmg`, Linux and Windows bundles, signing and a working phone build remain planned. Sequence SEQ-UX-04.

## F-UX-05 Mobile application

- **Who:** Owner, with Reeve app and API acting within the owner’s permissions.
- **Trigger:** the owner installs and opens the mobile package.
- **Outcome:** open an installable mobile app with accessible controls, not a PWA or bookmark.
- **Data touched:** local settings, authorised cache and session state.
- **Failure cases:** offline or expired session cannot approve or send; show the next step.
- **Decision message:** "Continue when connected?" Options: Wait for connection (recommended: waiting avoids sending from an outdated view); Review saved information; Explain first. Impact: the owner can review cached information if available. Risk: cached information may be outdated. Cost and time: [AWAITING DATA: measured cost in rupiah and time in minutes]. Default if unanswered by [AWAITING DECISION: deadline]: no remote action is taken. Undo: close the screen without a change.
- **Today:** Planned, no code yet for a Rust mobile package. Sequence SEQ-UX-05.

## F-UX-06 Web application

- **Who:** Owner, with Reeve app and API acting within the owner’s permissions.
- **Trigger:** the owner opens Reeve in a browser.
- **Outcome:** show the real web app without requiring PWA installation; preserve owner control.
- **Data touched:** session, authorised workspace and displayed run information.
- **Failure cases:** session expires or API fails: show business impact and do not claim an action happened.
- **Decision message:** "Sign in again?" Options: Sign in (recommended: signing in restores access to the owner workspace); Not now; Explain first. Impact: the owner may resume reviewing work. Risk: the interrupted action may not have completed. Cost and time: [AWAITING DATA: measured cost in rupiah and time in minutes]. Default if unanswered by [AWAITING DECISION: deadline]: leave the action unchanged. Undo: close the sign-in screen.
- **Today:** Built in TypeScript: reeve-web `src/App.tsx:795` defines App, plus the non-PWA owner screens served by the runnable program (`apps/owner/app/`, `crates/reeve-app/src/screens.rs`, `T-UX-950`). Sequence SEQ-UX-06.

## F-UX-07 English and Indonesian

- **Who:** Owner, with Reeve app and API acting within the owner’s permissions.
- **Trigger:** the owner chooses a screen language.
- **Outcome:** show owner screens in the selected language and persist the preference; do not translate customer-authored content.
- **Data touched:** language preference and translation keys.
- **Failure cases:** missing translation falls back to clearly marked English without hiding a decision.
- **Decision message:** "Use Indonesian for your screens?" Options: Use Indonesian (recommended: the owner can choose the language they understand); Keep English; Explain first. Impact: labels change for this owner. Risk: a missing translation may reduce clarity. Cost and time: [AWAITING DATA: measured cost in rupiah and time in minutes]. Default if unanswered by [AWAITING DECISION: deadline]: keep the current language. Undo: change the language again in settings.
- **Today:** Library code only, in audit (T-UX-903): the owner's choice is saved as a receipt (`crates/reeve-control/src/owner_language.rs`, `choose`) and every INC-2 owner line follows it (`Surface`, `LanguageDesk::render`), with marked English and a recorded key when a translation is missing. No settings screen yet, and only the Explain first label goes through the desk, so coverage is not complete. Sequence SEQ-UX-07. The shared list view (T-UX-940, `crates/reeve-control/src/list_view.rs`) has every Reeve line in both languages; mock data and a demo.

## F-UX-08 Accessible and low-end experience

- **Who:** Owner, with Reeve app and API acting within the owner’s permissions.
- **Trigger:** the owner uses keyboard, screen reader, large text or a constrained device.
- **Outcome:** make owner tasks usable with clear labels and without relying on colour alone.
- **Data touched:** display settings and authorised content.
- **Failure cases:** unreadable content or insufficient resources prevents an action rather than hiding its consequences.
- **Decision message:** "Use larger text?" Options: Use larger text (recommended: larger text can make decisions easier to read); Keep current size; Explain first. Impact: more content may require scrolling. Risk: a screen might still need assistive technology. Cost and time: [AWAITING DATA: measured cost in rupiah and time in minutes]. Default if unanswered by [AWAITING DECISION: deadline]: retain current display settings. Undo: change display settings again.
- **Today:** View data and its checks are built (T-UX-904, `crates/reeve-control/src/accessible_view.rs`): every control has a plain label and each of 9 states (held, declined, expired, paused, over budget, outside workflow, loading, offline, error) has a short name and description in English and Indonesian, never colour or an icon alone. The checks run in both languages and catch an unlabelled control. No screen yet, so large-text and screen-reader behaviour in a real app is untested. Sequence SEQ-UX-08. The shared list view (T-UX-940, `crates/reeve-control/src/list_view.rs`) keeps one short line per customer text and adds a web screen name for the accessible checks; mock data and a demo, no real screen.

## F-UX-09 Guided first setup

- **Who:** Owner, with Reeve app and API acting within the owner’s permissions.
- **Trigger:** a new owner opens the workspace.
- **Outcome:** guide the owner through business details and a draft recipe without starting an action.
- **Data touched:** setup progress, business settings and draft.
- **Failure cases:** interrupted setup resumes without sending or spending; unknown steps are explained.
- **Decision message:** "Save your setup and continue later?" Options: Save and continue later (recommended: saving avoids re-entering the details); Discard draft; Explain first. Impact: setup remains incomplete until reviewed. Risk: a saved draft may be stale later. Cost and time: [AWAITING DATA: measured cost in rupiah and time in minutes]. Default if unanswered by [AWAITING DECISION: deadline]: do not activate any workflow. Undo: delete or edit the draft before approval.
- **Today:** Partial. Bilingual guided setup and mock connection setup view data (`T-UX-921`, `T-UX-922`) exist in `crates/reeve-control/src/guided_setup.rs` and `crates/reeve-control/src/connection_setup.rs` for the D-07 Option B stack; rendering in the native web/Tauri 2 shell and end-to-end UI tests stay open (`T-UX-906`, `T-UX-009`). Sequence SEQ-UX-09.

## F-UX-10 The desk: one order of decisions

- **Who:** Owner.
- **Trigger:** Reeve is opened, or something new needs a decision.
- **Outcome:** one page with at most three things on top, in one order: money that did not come in, what ends today, one proposal. Below: how much came in after texts in 14 days, what is running until when, and "everything else is fine, looked at 09:40". The rest is one press away.
- **Data touched:** open decisions, promises, trials, faults, the time of the last look.
- **Failure cases:** nothing to decide (one line, no filler), more than three (a count, never hidden), a figure that is not known (the word "unknown", never Rp0), the last look is older than a day (said first).
- **Decision messages:** each thing on the desk is its own decision message; the desk adds none.
- **Today:** planned. It extends Home (F-UX-01) and does not replace it. Sequence SEQ-UX-10.

## F-UX-11 Places: what Reeve may read and change

- **Who:** Owner.
- **Trigger:** the owner opens "Places", connects something or wants to leave.
- **Outcome:** every place on a line: what Reeve reads, what it may change ("nothing" is the start), until when the key works, last look, what it costs. A press opens the card with the terms, the way back and "remove". Places that cannot be connected are there too, with the reason and the way by hand.
- **Data touched:** cards and states of places (F-CN-24).
- **Failure cases:** key gone (says since when figures are old), a place that cannot be asked ("not known", not "fine"), removing while something runs (names what stops).
- **Decision messages:** "Remove this shop? Two automations stop. Your figures up to today stay." Options: keep (recommended when something is open), remove, explain first. Default: keep. Undo: connect again.
- **Today:** planned. Sequence SEQ-UX-11.
