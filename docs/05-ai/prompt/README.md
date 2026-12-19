# Prompt register

Checked against code: 2026-12-18 @ 13b85c9.

Prompts live in code, next to the code that checks their output. This page lists them so nobody has to search. Change a prompt only with a test that shows the output still passes its checks (D12).

| Prompt | Used by | Output checked by | Location |
|---|---|---|---|
| Builder, rent billing | SOP to rule cards | zod schema, Auditor | `packages/llm/src/schemas.ts:25` |
| Builder, stock | SOP to rule cards | zod schema, Auditor | `packages/llm/src/schemas.ts:30` |
| Builder, generic SOP | SOP to rule cards | zod schema, connector check | `packages/llm/src/schemas.ts:37` |
| Operator draft | Rewrites a reminder in the owner's tone | Placeholders kept, Validator | `apps/api/src/operator-llm.ts:21` |
| Operator classify | Labels a tenant reply | Fixed label list | `apps/api/src/operator-llm.ts:64` |
| Ask | Answers owner questions from facts | Read-only, cap | `packages/crew/src/ask.ts:30` |
| Crew draft | Short texts for the business | Validator | `packages/crew/src/crew.ts:188` |
| Token bench baseline | Cost comparison only | Bench test | `apps/cli/src/token-bench-lib.ts:93` |

Some prompts are written in Indonesian because the messages go to Indonesian tenants. That is product content, not project text.
