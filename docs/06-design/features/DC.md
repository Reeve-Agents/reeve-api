# Decision features (DC)

Planned behaviour unless a `path:line` is cited under Today. Decision prompts are examples, not authorisation to send or spend. Every decision message follows [principle P2](../principles.md): one question under 20 words, 2 to 4 real options, one recommendation with its reason (never Explain first), impact, risk and cost in plain words, a default and an undo. Default for every held action: declined after 24 hours (Hans, 2026-12-20). Tasks: [DC-backlog.md](DC-backlog.md). Sequences: [sequence/DC.md](../sequence/DC.md).

## F-DC-01 Decision message format

- **Who:** Owner.
- **Trigger:** An action needs a choice.
- **Outcome:** One short question explains the action, its consequences and safe default.
- **Data touched:** action summary, options, expiry and decision record.
- **Failure cases:** Missing cost or unclear impact: hold and ask for clarification.
- **Decision message:** "Approve this reminder?" Options: Approve (recommended: it is only a reminder and the Validator already checked the amount and the name); Edit the text first; Decline; Explain first. Impact: the customer receives the reminder once. Risk: the text can still be wrong, so read it. Cost: Rp0 to approve; the send price per message [AWAITING DATA: channel price]. Default: declined after 24 hours. Undo: decline before sending; a sent message cannot be recalled.
- **Today:** Held actions exist with open, approved, declined status (`packages/broker/src/generic.ts:105`, `:185`) and approval above the limit needs a passkey that commits to the exact action (`apps/api/src/app.ts:1107`, `:1114`). The seven P2 fields on the message are planned, no code yet. Sequence SEQ-DC-01.

## F-DC-02 Decision messages in chat

- **Who:** Owner.
- **Trigger:** An eligible decision is ready and the owner has enabled chat.
- **Outcome:** A button opens a secure decision flow without exposing private details in chat.
- **Data touched:** delivery preference, minimal notification and held action.
- **Failure cases:** Disconnected chat, expired link or mismatched identity: keep action held.
- **Decision message:** "Review this held reminder?" Options: Open the secure review (recommended: you see the full text and the customer before choosing, and the chat shows no private details); Remind me in 1 hour; Decline; Explain first. Impact: a late review may delay the reminder. Risk: someone else could see the chat, so it holds only a link and no names or amounts. Cost: Rp0 charged by Reeve on Telegram; WhatsApp price [AWAITING DATA: channel price]. Default: declined after 24 hours. Undo: decline is final for this action; ask again to start over.
- **Today:** A Telegram webhook answers the demo questions (`apps/api/src/meko-telegram.ts:44`, reply at `:117`). A bilingual Rust library slice (`crates/reeve-control/src/chat_decision.rs`, `T-DC-920`) now builds mock WhatsApp/email button messages with all P2 fields, 24-hour decline, role checks, and duplicate-answer protection; live button webhooks remain planned. Sequence SEQ-DC-02.

## F-DC-03 Explain first

- **Who:** Owner.
- **Trigger:** Owner asks for an explanation of a pending choice.
- **Outcome:** A short explanation is shown and the unchanged decision is presented again.
- **Data touched:** decision summary, explanation and action version.
- **Failure cases:** Explanation unavailable or action changed: do not grant approval.
- **Decision message:** "Review the explanation?" Options: Back to the decision (recommended: the explanation changes nothing, so the choice and its default are still yours); Ask the manager to explain; Explain first (read it again). Impact: the decision waits while you read. Risk: if the action changed meanwhile, the old approval is void and a new summary is shown. Cost: Rp0 for the stored explanation; a new model answer counts against the Rp0 cap (BR-020, proposed). Default: declined after 24 hours. Undo: close the explanation at any time.
- **Today:** The Ask agent records an explain decision (`packages/crew/src/ask.ts:298`) but there is no Explain first step on a pending choice: planned, no code yet. Sequence SEQ-DC-03.

## F-DC-04 Defaults and deadlines

- **Who:** Owner.
- **Trigger:** A held action has not been answered.
- **Outcome:** A deadline is visible and after 24 hours the action is declined and recorded.
- **Data touched:** held action, deadline, status and decision receipt.
- **Failure cases:** Clock or storage unavailable: fail closed and do not release.
- **Decision message:** "Review this action before it expires?" Options: Review now (recommended: the deadline is 24 hours, so a quick look avoids a silent decline); Remind me 1 hour before; Decline now; Explain first. Impact: after 24 hours the action is declined and nothing is sent. Risk: a late answer means asking again. Cost: Rp0. Default: declined after 24 hours. Undo: a declined action needs a new request.
- **Today:** Only the passkey challenge expires (`apps/api/src/app.ts:586`); a held action has no deadline: planned, no code yet. Decline exists (`apps/api/src/app.ts:1095`). Sequence SEQ-DC-04.

## F-DC-05 Ask Reeve

- **Who:** Owner.
- **Trigger:** Owner asks about the business.
- **Outcome:** An answer is based on authorised data and does not itself perform an action.
- **Data touched:** question, permitted business context and response.
- **Failure cases:** No evidence, uncertain answer or unavailable service: say so and offer human review.
- **Decision message:** "Review this answer?" Options: Show the records it used (recommended: every claim has a record tag, so you can check it in one tap); Ask a person to check; Leave it; Explain first. Impact: the answer never changes any record. Risk: an answer can be incomplete or wrong. Cost: Rp0 for the fixed question types (`packages/crew/src/ask.ts:122`); a model answer [AWAITING DATA: model cost per question]. Default: nothing happens if unanswered. Undo: dismiss the answer; no record changed.
- **Today:** AskBusiness answers business questions (`packages/crew/src/ask.ts:129`, `:244`); the answer is told to only explain (`packages/crew/src/ask.ts:40`). Mock only (demo): `reeve_control::ask_reeve` (`crates/reeve-control/src/ask_reeve.rs:821`) answers six fixed question types read only from mock records, names the records used, says "I do not have that" and offers a person when there is no evidence, and reserves under the monthly cap (BR-023) when a model wording is asked; it also stops a model wording after 200 a day in the owner chat or 50 a day on the public page (BR-015, counted per WIB day). The review card words are in the same module; no screen yet. Sequence SEQ-DC-05.

## F-DC-06 Notification and digest preferences

- **Who:** Owner.
- **Trigger:** Owner changes how they receive updates.
- **Outcome:** Preferences apply to eligible updates without hiding required held decisions.
- **Data touched:** notification channels, digest preference and change record.
- **Failure cases:** Delivery fails or preferences cannot be saved: show failure and retain prior settings.
- **Decision message:** "Receive a daily summary?" Options: Use the daily summary (recommended: one message a day instead of many, and held decisions still arrive at once); Only urgent decisions, no summary; Keep current settings; Explain first. Impact: fewer interruptions. Risk: a routine update can wait until the next summary. Cost: Rp0 charged by Reeve on Telegram. Default: current settings stay. Undo: change the settings again at any time.
- **Today:** One daily summary is built (`packages/crew/src/digest.ts:40`) and sent through a sender that is dry-run by default (`:74`) or Telegram (`:76`). A bilingual Rust library slice (`crates/reeve-control/src/daily_digest.rs`, `T-DP-923`) now stores owner notification and digest preferences in `PreferenceBook` with ledger receipts (retaining prior settings on failure and never hiding waiting decisions); the UI preference screen remains planned. Sequence SEQ-DC-06.

