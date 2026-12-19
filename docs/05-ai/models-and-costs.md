# Models and costs

Checked against code: 2026-12-18 @ 13b85c9.

**In short:** models only turn messy text into structure and write short messages. Code makes every decision (BR-004). The cheapest model that passes the tests is the default for each job, and every call is metered in USD and Rupiah.

## Which model does what

| Job | Default | Where | Why this one |
|---|---|---|---|
| SOP to rule cards (Builder) | Claude Opus 5.5, owner can pick another | `packages/llm/src/anthropic.ts:10` | Accuracy matters most; runs once per SOP |
| Message drafts and reply labels (Operator) | Provider chosen at startup | `apps/api/src/operator-llm.ts:21` | Short text, many calls |
| "Ask your business" free questions | Claude Haiku 5.5, off unless `REEVE_ASK_LLM=on` | `apps/api/src/ask-llm.ts:7` | Cheapest; capped per WIB day |
| Crew drafts (rent reminders, content) | Worker passed in by the caller | `packages/crew/src/crew.ts:188` | Facts only; Validator checks every draft |
| Offline demo | Sample rulebook, no model | `packages/llm/src/registry.ts:146` | Free; for demos without a key |

Other providers (OpenRouter, Gemini, Groq, DeepSeek, OpenAI, Ollama, any OpenAI-compatible server) are listed in `packages/llm/src/registry.ts:99`. Their model id comes from env, never hard-coded.

## Prices

List prices, USD per million tokens, checked 11 Nov 2026 (`packages/llm/src/usage.ts:27`):

| Model | Input | Output |
|---|---|---|
| Claude Opus 5.5 | 4 | 20 |
| Claude Sonnet 5.5 | 2 | 10 |
| Claude Haiku 5.5 | 0.10 (0.50 above 100K prompt tokens) | 0.50 (2.50 above 100K) |

- Prompt cache write costs 1.25x input; a cache read costs 0.1x.
- Any other model has no price until `REEVE_PRICE_OVERRIDES` gives one. The meter shows "unknown", never a guess.
- Rupiah = USD x one stated rate: 18,154 IDR per USD, JISDOR BI, 2026-11-11 (`packages/llm/src/usage.ts:97`).

## Caps

| Cap | Value | Where |
|---|---|---|
| Ask calls per WIB day, chats | 200 | `apps/api/src/ask-llm.ts:9` |
| Ask calls per WIB day, public page | 50 | `apps/api/src/ask-llm.ts:9` |
| Ask answer length | 1,500 tokens | `apps/api/src/ask-llm.ts:10` |
| New paid services | Rp0 per month without Hans's approval | BR-020, [business rules](../01-business/business-rules.md) |

## Measured

- Meko demo on 2026-11-23: 5 Haiku calls for the whole seeded run. [AWAITING DATA: exact USD of that run from the cost meter]
- Token bench: `apps/cli/src/token-bench.ts` compares a single big prompt against the crew's small facts-only prompts. Test: `apps/cli/test/token-bench.test.ts`.

## Related

- [safety](safety.md), [evaluation](evaluation.md), [prompt register](prompt/README.md)
- [ADR-0004 agent departments](../02-architecture/decisions/ADR-0004-agent-departments.md)
