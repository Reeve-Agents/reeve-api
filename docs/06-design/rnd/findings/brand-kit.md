# RQ-051: Owner brand-kit fields that change message wording

Checked `2026-12-21` against [F-AS-05](../../features/AS.md#f-as-05-brand-kit-logo-colours-tone), [SEQ-AS-05](../../sequence/AS.md#seq-as-05-brand-kit), [BP-12.3.1.2](../../processes/L1-12-check-and-approve.md#bp-123-validate-every-message), [INC-1a-backlog.md](../../delivery/INC-1a-backlog.md), `BR-004`, `BR-012`, and `packages/crew/src/validator.ts:24-96`.

**Takeaway:** Ten wording fields belong in the owner's versioned brand kit (`F-AS-05`, deferred past `INC-1` to `INC-6` per [increments.md](../../delivery/increments.md)). **Hard safety boundary (`BR-004`, `BR-012`):** brand-kit fields shape *how* a message sounds (greeting, formality, sign-off, language, emoji, banned owner words), **never** business facts (rupiah amounts, due dates, invoice/order IDs, recipients) and **never** override the deterministic Message Validator (AI disclosure label, no unverified superlatives/health/halal claims, no raw PII leaks, allowed domains only). Checked again `2026-12-23`: `F-AS-05` itself names only the logo, colours, a short tone description and words never to use, so of the fields below only `tone` and `forbidden_words` are in it; the others are **proposals** for the owner to decide. The code line references were reopened and match.

## Brand-kit wording fields and where each attaches to a recipe

| Brand-kit field | Allowed values / rule | Generic business example | Recipe step it changes | Safety and Validator check (`BR-004`, `BR-012`) |
|---|---|---|---|---|
| `business_name` | Plain display name (short text, no unverified claims) | `"Invoice due"` -> `"Tagihan dari Toko Mawar jatuh tempo"` | **Prepare draft** (`BP-11.2.2` / `BP-7.2.1`) and **Render template** (`F-TP-06`) | Cannot add banned superlatives (`"Termurah"`) or change prices/dates (`BR-012`). |
| `language_choice` | `id`, `en`, or `match_customer` (`F-TP-06`) | `"Your invoice is due in 3 days"` -> `"Tagihan Anda jatuh tempo dalam 3 hari"` | **Localise & Prepare draft** (`F-TP-06`, `BP-10.3`) and **Check tone/language** (`BP-12.3.1.2`) | Validator verifies message language matches target (`T-VF-816`) and switches AI label (`AI_LABEL` vs `AI_LABEL_EN`). |
| `formality` | `formal` (*Bapak/Ibu, Anda*), `polite_casual` (*Kak*), or `warm_direct` | `"Mohon pelunasan Bapak/Ibu"` -> `"Halo Kak, pengingat tagihan ya"` | **Prepare draft** (`BP-11.2.2` / `BP-2.2`) and **Check tone/language** (`BP-12.3.1.2`) | Applied only to phrasing slots around code-computed amounts and dates (`BR-004`). |
| `tone` | 2-3 plain descriptors (`"warm, polite, short"` per `F-AS-05`) | `"Pay immediately"` -> `"Friendly reminder: invoice #104 is due in 3 days"` | **Prepare draft** (model prompt or template variant) and **Check tone/language** (`BP-12.3.1.2`) | `F-AS-05` rule: if owner tone asks for a forbidden claim, kit saves it, but Validator still blocks the draft (`BR-012`). |
| `greeting` | Opening pattern with safe recipient placeholder (`[Nama]`) | `""` -> `"Selamat pagi Kak [Nama],"` (for booking, invoice, or order update) | **Prepare draft** (`BP-11.2.2`) before **Pseudonym restore** (`BP-12.3.1.3`) | Recipient name is pseudonymised during model calls (`BP-12.3.1.3`) and restored only at final approved egress. |
| `sign_off` | Closing line (business name / team signature, no raw personal phone/NIK) | `""` -> `"Terima kasih, Tim Klinik Melati"` | **Prepare draft** (`BP-11.2.2`) and **Check PII / length** (`BP-12.3.1.2`) | Validator `R24` (`validator.ts:94`) blocks raw personal phone/NIK/card leaks if typed into sign-off. |
| `emoji_policy` | `none`, `minimal` (max 1-2 neutral icons), or `friendly` | `"Order #42 shipped"` -> `"Order #42 sudah dikirim 📦"` (`friendly`) vs no emoji (`none`) | **Prepare draft** (`BP-7.2.1` / `BP-11.2.2`) and **Check tone** (`BP-12.3.1.2`) | Deterministic regex/count check rejects emojis when set to `none`, or caps count for `minimal` on invoices/notices. |
| `forbidden_words` | List of owner "words never to use" (`F-AS-05`, e.g., slang, competitor names) | Blocks `"murahan"` or `"gratis"` in a cafe/agency post draft | **Check tone and language** (`BP-12.3.1.2` / `validator.ts`) | Extends `BR-012` blocklist per owner; failing draft retries once (`BP-12.3.2.1`), then holds for owner (`BP-12.3.2.2`). |
| `approved_links` | Verified domain / `wa.me` / payment-link host list | Adds `"Lihat detail: tokomawar.id"` instead of an unverified shortlink | **Prepare draft** (`BP-7.2.1`) and **Allowed domain check** (`validator.ts:89-93`) | Maps directly to `facts.allowed_domains` (`R22`); unknown domains are blocked by Validator. |
| `channel_hashtags_or_footer` | Social-post tags + mandatory AI disclosure placement (`F-AS-05`, `BR-012`) | Replaces hardcoded `#kossurabaya` (`packages/crew/src/konten.ts:65`) with owner tags | **Prepare social/content draft** (`BP-7.2.1`, `BP-2.3.2.1`) | Must preserve `AI_LABEL` / `AI_LABEL_EN` (`R15`) and fit channel `max_length` (`R19`). |

## How a brand kit attaches to a recipe (`SEQ-AS-05` + `BP-12.3`)

```mermaid
flowchart LR
  BK["Approved Brand Kit vN<br/>(F-AS-05, SEQ-AS-05)"] -->|"pinned version ref"| DRAFT["Draft message step<br/>(BP-11.2.2 / BP-7.2.1)"]
  CODE["Code facts: amount, date, recipient<br/>(BR-004)"] --> DRAFT
  BK -->|"forbidden_words, language, allowed_domains"| VAL["Message Validator<br/>(BP-12.3.1.2, BR-012)"]
  DRAFT --> VAL
  VAL -->|pass| OUT["Ask owner / 10-min outbox<br/>(BP-12.2 / BR-003)"]
  VAL -->|"fail twice"| HOLD["Hold for owner<br/>(BP-12.3.2.2)"]
```

- **Version pinning (proposed):** a recipe would read the approved brand-kit version when it runs, and each receipt would record which version shaped the draft. `SEQ-AS-05` today only has the orchestrator read the current kit and record approvals and restores; `F-AS-05` says assets already approved stay as they were.
- **Open design detail:** `[AWAITING DATA: whether changing business_name or language_choice in the brand kit forces a fresh passkey re-approval of active recipes, or applies after one owner preview per SEQ-AS-05]`
