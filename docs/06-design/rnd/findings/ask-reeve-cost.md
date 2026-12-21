# Ask Reeve cost per question (T-RD-946, RQ-063, BR-023)

Computed 2026-12-21 from the price table in the repo and the public price pages. No model was called and no key was used. The token counts below are assumed sizes of a replayed mock question, not measured usage (`[AWAITING DATA: measured tokens from a real run, after Hans allows one]`). Rupiah figures are rounded to the nearest rupiah or to two decimals for amounts under Rp100.

Plain words: on the cheap default model one Ask answer costs about Rp5 to Rp36. The monthly budget of Rp100,000 then pays for roughly 2,800 to 21,700 questions. On the bigger models one answer costs Rp92 to Rp1,437, and the budget runs out after 69 to 1,085 questions.

## 1. Inputs and sources

| Input | Value | Source |
|---|---|---|
| Ask model today | Claude Haiku 5.5, only when `REEVE_ASK_LLM=on` | `apps/api/src/ask-llm.ts:7`, `docs/05-ai/models-and-costs.md` |
| Haiku 5.5 price per million tokens | Input USD 0.10, output USD 0.50 (prompts over 100,000 tokens: 0.50 and 2.50) | [Claude pricing page](https://platform.claude.com/docs/en/about-claude/pricing), read 2026-12-21; same as `packages/llm/src/usage.ts:27` |
| Sonnet 5.5 | Input USD 2, output USD 10 | Same page and file |
| Opus 5.5 | Input USD 4, output USD 20 | `packages/llm/src/usage.ts:27` (not re-read on the page) |
| Cache | Write 1.25x input, read 0.1x on most models (Haiku 5.5 cache hit USD 0.01 per million) | Pricing page |
| Free tier of that API | "The Claude API has no free tier or self-serve trial, and new accounts don't include free credits." | Pricing page |
| Exchange rate | Rp18,426 per USD on 2026-12-21 (Bank Indonesia JISDOR). The repo still uses Rp18,154 (JISDOR 2026-11-11, `packages/llm/src/usage.ts:97`). | [Bank Indonesia JISDOR](https://www.bi.go.id/id/statistik/informasi-kurs/jisdor/default.aspx) |
| Answer cap | 1,500 output tokens, 200 calls per WIB day for chats and 50 for the public page | `apps/api/src/ask-llm.ts:9-10` |
| Budget | Rp100,000 per month, warning at 80% (Rp80,000), hold at 100%, checked before each call, in rupiah | BR-023 in `docs/01-business/business-rules.md` |

Formula: `rupiah per question = (input tokens x input price + output tokens x output price) / 1,000,000 x rate`.

## 2. Assumed question sizes (replayed mock questions)

| Size | Input tokens | Output tokens | Meaning |
|---|---|---|---|
| Small | 1,500 | 200 | Short question with two or three records |
| Typical | 4,000 | 600 | A week of sales in the prompt |
| Heavy | 12,000 | 1,500 | Many records, answer at the cap (Haiku thinks before answering and that counts against the cap, `apps/api/src/ask-llm.ts` comment on `maxTokens`) |

## 3. Cost per question (rate Rp18,426 per USD)

| Model | Size | USD | Rupiah per question | Questions per Rp100,000 | Questions before the 80% warning (Rp80,000) |
|---|---|---|---|---|---|
| Haiku 5.5 | Small | 0.00025 | Rp4.61 | 21,708 | 17,366 |
| Haiku 5.5 | Typical | 0.0007 | Rp12.90 | 7,753 | 6,202 |
| Haiku 5.5 | Heavy | 0.00195 | Rp35.93 | 2,783 | 2,226 |
| Sonnet 5.5 | Small | 0.005 | Rp92.13 | 1,085 | 868 |
| Sonnet 5.5 | Typical | 0.014 | Rp257.96 | 387 | 310 |
| Sonnet 5.5 | Heavy | 0.039 | Rp718.61 | 139 | 111 |
| Opus 5.5 | Small | 0.01 | Rp184.26 | 542 | 434 |
| Opus 5.5 | Typical | 0.028 | Rp515.93 | 193 | 155 |
| Opus 5.5 | Heavy | 0.078 | Rp1,437.23 | 69 | 55 |

With the repo's older rate (Rp18,154) every figure is about 1.5% lower; for example Haiku Typical is Rp12.71.

```chart
type: bar
title: Questions per Rp100,000 at Typical size
unit: questions
model,Questions
Haiku 5.5,7753
Sonnet 5.5,387
Opus 5.5,193
```

## 4. Against the daily cap and BR-023

- The daily caps allow 250 calls per day (200 chats and 50 public). At the Typical Haiku cost that is Rp3,225 per day, about Rp96,750 over 30 days. This is just inside the Rp100,000 budget; the 80% warning would show on about day 25.
- At the Heavy Haiku cost 250 calls per day is about Rp8,983 per day; the Rp100,000 budget would be used after about 11 days. The BR-023 check, not the call cap, is what stops the spend, so the check must run before every call and count in rupiah.
- On Sonnet or Opus, the budget does not cover the call caps at all (250 Typical calls on Sonnet would be about Rp64,500 in one day). Ask must stay on the cheap model (`F-AG-07` model routing).

## 5. Other models (not chosen)

| Option | What the official page says | Open |
|---|---|---|
| Gemini API free tier | A free tier exists for "limited access to certain models" with free input and output tokens. The paid price of the cheapest Flash-Lite model was read as USD 0.10 input and 0.40 output from a summary of the page (unverified). Free tier states "Content used to improve our products"; paid states it is not used. [Gemini pricing](https://aistudio.google.com/docs/pricing) | `[AWAITING DATA: free-tier request limits per day and minute]`. Customer records sent under a free tier that uses content to improve products would clash with the personal-data stance, see [duplicate-matching-consent.md](duplicate-matching-consent.md). |
| Groq | A rate-limit table lists, for example, 10 requests per minute and 100 per day for one model; the page does not make clear which plan the table is for. [Groq limits](https://console.groq.com/docs/rate-limits) | `[AWAITING DATA: free-plan limits and data use]` |
| OpenRouter free models | 20 requests per minute; 50 requests per day with fewer than 10 credits bought, 1,000 per day with at least 10. [OpenRouter limits](https://openrouter.ai/docs/api-reference/limits) | `[AWAITING DATA: model prices]` and whether buying credits is allowed (BR-020) |

`[AWAITING DECISION: Hans, whether any free-tier model may see owner records at all]`

## 6. What this means for Reeve

1. The default cost per question is a number, Rp4.61 to Rp35.93 on Haiku 5.5, and the budget check must be in rupiah before the call (BR-023).
2. The cost is dominated by output and by how many records go into the prompt; keeping the prompt small and the answer short is the main lever, more than the model price.
3. Prices change; the repo table is dated 11 Nov 2026 and the Haiku and Sonnet rows match the page read today. Opus and the exchange rate need a re-check at each review. `[AWAITING DATA: model prices, measured tokens]`
