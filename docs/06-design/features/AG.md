# Agent features (AG)

Detail for the features declared in [the catalogue](README.md). Engine design: agent chain ([agent-chain.md](../engine/agent-chain.md)). Tasks: [AG-backlog.md](AG-backlog.md). Sequences: [sequence/AG.md](../sequence/AG.md).

Examples are invented. Decision messages follow the P2 format in [principles](../principles.md#p2-one-decision-at-a-time-with-a-recommendation).

## F-AG-01 SOP to rule cards and code

- **Who:** Owner gives an SOP; Builder turns it into rule cards and code; Auditor checks.
- **Trigger:** the owner pastes or uploads written rules ("rent is due on the 1st, remind on day 3").
- **Outcome:** a draft workflow, with each rule shown back as a plain sentence, plus the tests the Auditor wrote.
- **Data touched:** reads D2 (packs); writes D1 (draft).
- **Failure cases:** a rule with no number or date, two rules that contradict, text that tries to give Reeve orders: the Builder lists them as questions and does not guess; outside text is data, never instructions (P6).
- **Decision messages:** "Your SOP says late fee 5% and also 10%. Which one is right?" Options: 5%, 10%, ask me later, explain first. Recommend the one used in past bills if memory has it; default: do not charge a fee; undo by editing the rule.
- **Today:** built (`packages/builder/src/index.ts:22`, `:35`). Sequence SEQ-AG-01.

## F-AG-02 Goal to workflow

- **Who:** Owner states an outcome; Orchestrator and Builder propose; Auditor checks.
- **Trigger:** the owner writes "I want fewer unpaid bills" or "answer customers on chat in the evening".
- **Outcome:** a recipe with 1 to 3 variants in plain words, each with impact, risk and cost; the owner picks one.
- **Data touched:** reads D2; writes D1 (draft) and D7 (model use).
- **Failure cases:** goal too vague (ask), goal needs a connector that is not available (say which one and offer the nearest), goal touches money or personal data (start at ask-first level).
- **Decision messages:** "Which recipe for unpaid bills?" with up to 3 recipe options. Recommend the smallest one (remind only); default: nothing starts; undo: delete the draft.
- **Today:** planned. Sequence SEQ-AG-02.

## F-AG-03 Clarifying questions through decision messages

- **Who:** Any agent that is unsure; Orchestrator groups; Owner answers.
- **Trigger:** an agent finds a gap code cannot fill: a missing number, two readings of a rule, a risky step.
- **Outcome:** at most three questions per round, each as a decision message with a recommendation. Answers are saved as business memory.
- **Data touched:** writes D2 (answers) and D5 (open questions with deadlines).
- **Failure cases:** the owner does not answer (default applies at the deadline; for money and messages the default is do nothing), answers contradict old memory (ask once more).
- **Decision messages:** this feature is the carrier; every question follows P2 and the format owned by F-DC-01.
- **Today:** planned; today the Builder returns a list of gaps. Sequence SEQ-AG-03.

## F-AG-04 Crew: Operator, Worker, Validator, Ask

- **Who:** four agents. Operator runs the schedule; Worker drafts; Validator checks messages; Ask answers questions read-only.
- **Trigger:** a scheduled tick, an owner question, a draft to check.
- **Outcome:** routine business work done and explained; Ask can read and explain but never act (BR-015).
- **Data touched:** D2, D3, D5; Ask reads only.
- **Failure cases:** Worker draft fails the Validator (back to the draft, never sent); Ask asked to act (refused and explained).
- **Decision messages:** raised through the ladder; see F-CT-02 and F-CT-07.
- **Today:** built (`packages/crew/src/validator.ts:71`, `packages/crew/src/ask.ts:7`, `packages/crew/src/livetick.ts:21`). A Rust crew model with named checks per handoff (code or AI by context) is in `crates/reeve-control/src/crew.rs` (T-AG-922); a candidate with a skipped check never activates. Sequence SEQ-AG-04.

## F-AG-05 Department agents with contracts

- **Who:** Marketing, Finance, Customer service, People and others; each works only inside a written contract (BR-022); Owner approves the contract.
- **Trigger:** the owner turns on a department, or a department's schedule fires.
- **Outcome:** a department proposes drafts and actions; tools, limits and who approves are in its contract; an outcome leaves a receipt.
- **Data touched:** reads D2; writes D5 and D4.
- **Failure cases:** tool changed since approval (refused, BR-028), over budget (refused before the call, BR-023), approval does not match the action (refused, BR-026).
- **Decision messages:** "Turn on Marketing with these limits?" Options: turn on drafts only, turn on with approval for every post, not now, explain first. Recommend drafts only; default stays off; undo by pausing.
- **Today:** contract, cost gate, approval guard and pinning exist in the reeve-core repo (`src/departments/contract.ts:66`, `cost-gate.ts:33`, `action-approval.ts:105`, `pinning.ts:76`); real passkey approval is a stub; rules BR-022 to BR-031 are decided (2026-12-21, KEP-17); real publishing and sending are not built (T-DP-027, T-DP-028). Sequence SEQ-AG-05.

## F-AG-06 Business memory

- **Who:** Owner reads and corrects; agents read.
- **Trigger:** an answer to a question, a correction, or a fact learned from a run.
- **Outcome:** a plain list of what Reeve knows ("Tenant in room 4 pays in cash"), each with its source and a Correct or Forget button.
- **Data touched:** D2.
- **Failure cases:** a fact from outside text with no confirmation (stored as unconfirmed and never used for money); personal data (pseudonymised before any model sees it, BR-014).
- **Decision messages:** "I think room 4 always pays in cash. Remember this?" Options: remember, not always, forget; recommend remember after 3 matching cases; default do not remember.
- **Today:** partial. Mock only, Rust: `crates/reeve-control/src/memory_facts.rs` (T-AG-940) keeps each fact with source, date and confirmed mark, and `crates/reeve-control/src/memory_view.rs` (T-AG-942) turns the list into bilingual view data (source, mark, unconfirmed first, edit, delete and confirm for the owner or a manager only). It is a demo with fake notes: no reeve-web screen and no stored list yet. Sequence SEQ-AG-06.

## F-AG-07 Model routing and cost control

- **Who:** Orchestrator and code decide; the model only writes words (BR-004).
- **Trigger:** any step that needs words (a draft, a summary, a question).
- **Outcome:** code-only steps cost Rp0; a model call goes to the cheapest model that fits and is checked against the owner's limit before the call.
- **Data touched:** D7.
- **Failure cases:** over limit (refused, owner asked), model down (fall back to a template), model reply fails format (template).
- **Decision messages:** "This month's AI cost is Rp80.000 of your Rp100.000 limit. Raise the limit, or keep it?" Recommend keep and shorten drafts; default keep the limit; undo by changing it back.
- **Today:** built: usage phases in `packages/llm/src/usage.ts:10`; the rupiah cost gate lives in the reeve-core repo (`src/departments/cost-gate.ts:33`). Sequence SEQ-AG-07.

## F-AG-08 Explain any run or decision

- **Who:** Ask agent; Owner and Staff ask.
- **Trigger:** "why did Reeve skip tenant 3?" or a tap on any history line.
- **Outcome:** a short answer built from step records and receipts, each sentence tied to a record.
- **Data touched:** reads D3 and D4.
- **Failure cases:** record missing (says so), question about a future action (answers with what the recipe would do and says it is not yet run).
- **Decision messages:** none; may offer "Change this rule?" which opens F-AG-01.
- **Today:** partial (the Ask agent answers in `apps/api/src/ask-llm.ts:7`). Sequence SEQ-AG-08.
