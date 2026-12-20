# Decision features (DC)

Planned behaviour unless a specific implementation is cited. Decision prompts are examples, not authorisation to send or spend. Costs and times are unknown until measured.

## F-DC-01 Decision message format

- **Who:** Owner.
- **Trigger:** An action needs a choice.
- **Outcome:** One short question explains the action, its consequences and safe default.
- **Data touched:** action summary, options, expiry and decision record.
- **Failure cases:** Missing cost or unclear impact: hold and ask for clarification.
- **Decision message:** "Approve this reminder?" Options: Approve with passkey (recommended: It is only a reminder, if the content is verified); Decline; Explain first. Impact and risk: A customer may receive a reminder; it may be inaccurate. Cost: [AWAITING DATA: estimated cost unavailable]. Default: the action is declined after 24 hours. Undo: a sent message cannot be recalled.
- **Today:** planned design; existing catalogue may include partial functionality that needs code verification. Sequence SEQ-DC-01.

## F-DC-02 Decision messages in chat

- **Who:** Owner.
- **Trigger:** An eligible decision is ready and the owner has enabled chat.
- **Outcome:** A button opens a secure decision flow without exposing private details in chat.
- **Data touched:** delivery preference, minimal notification and held action.
- **Failure cases:** Disconnected chat, expired link or mismatched identity: keep action held.
- **Decision message:** "Review this held reminder?" Options: Open secure review (recommended: It lets you inspect the reminder before choosing); Decline; Explain first. Impact and risk: A delayed review may delay a reminder. Cost: [AWAITING DATA: estimated delivery cost unavailable]. Default: the action is declined after 24 hours. Undo: decline is final for this action.
- **Today:** planned design; existing catalogue may include partial functionality that needs code verification. Sequence SEQ-DC-02.

## F-DC-03 Explain first

- **Who:** Owner.
- **Trigger:** Owner asks for an explanation of a pending choice.
- **Outcome:** A short explanation is shown and the unchanged decision is presented again.
- **Data touched:** decision summary, explanation and action version.
- **Failure cases:** Explanation unavailable or action changed: do not grant approval.
- **Decision message:** "Review the explanation?" Options: Show explanation (recommended: It helps you understand before deciding); Decline; Explain first. Impact and risk: A decision may be delayed. Cost: [AWAITING DATA: free, time unavailable]. Default: the action is declined after 24 hours. Undo: close the explanation at any time.
- **Today:** planned design; existing catalogue may include partial functionality that needs code verification. Sequence SEQ-DC-03.

## F-DC-04 Defaults and deadlines

- **Who:** Owner.
- **Trigger:** A held action has not been answered.
- **Outcome:** A deadline is visible and after 24 hours the action is declined and recorded.
- **Data touched:** held action, deadline, status and decision receipt.
- **Failure cases:** Clock or storage unavailable: fail closed and do not release.
- **Decision message:** "Review this action before it expires?" Options: Review now (recommended: Reviewing avoids an unintended expiry); Decline; Explain first. Impact and risk: Delay can mean the action is not performed. Cost: [AWAITING DATA: free, time unavailable]. Default: the action is declined after 24 hours. Undo: a declined action requires a new request.
- **Today:** planned design; existing catalogue may include partial functionality that needs code verification. Sequence SEQ-DC-04.

## F-DC-05 Ask Reeve

- **Who:** Owner.
- **Trigger:** Owner asks about the business.
- **Outcome:** An answer is based on authorised data and does not itself perform an action.
- **Data touched:** question, permitted business context and response.
- **Failure cases:** No evidence, uncertain answer or unavailable service: say so and offer human review.
- **Decision message:** "Review this answer?" Options: Review sources (recommended: Sources help check whether the answer is reliable); Leave it; Explain first. Impact and risk: An answer can be incomplete or wrong. Cost: [AWAITING DATA: estimated model cost unavailable]. Default: no action is taken if unanswered. Undo: dismiss the answer without changing records.
- **Today:** AskBusiness answers business questions (`packages/crew/src/ask.ts:129`, `:244`); the surrounding P2 review flow is planned. Sequence SEQ-DC-05.

## F-DC-06 Notification and digest preferences

- **Who:** Owner.
- **Trigger:** Owner changes how they receive updates.
- **Outcome:** Preferences apply to eligible updates without hiding required held decisions.
- **Data touched:** notification channels, digest preference and change record.
- **Failure cases:** Delivery fails or preferences cannot be saved: show failure and retain prior settings.
- **Decision message:** "Receive a daily summary?" Options: Use daily summary (recommended: A summary reduces interruptions while keeping a review); Keep current settings; Explain first. Impact and risk: A delayed summary may hide time-sensitive updates. Cost: [AWAITING DATA: estimated delivery cost unavailable]. Default: current settings remain if unanswered. Undo: change the settings again at any time.
- **Today:** planned design; existing catalogue may include partial functionality that needs code verification. Sequence SEQ-DC-06.

