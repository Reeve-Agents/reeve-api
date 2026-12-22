# Reorder level, expiry discount floor and order feeds (T-RD-945, RQ-062)

Checked 2026-12-21, desk research only (KEP-20, INC-4). No marketplace seller account was opened, no API key requested and no order was read. The reorder formula is general stock-control knowledge from a secondary source; the discount floor is a Reeve design rule, not an official one; the marketplace pages could not be read, so every feed term is `[AWAITING DATA: marketplace feed terms]`. Examples use made-up numbers.

Plain words: Reeve can tell an owner "you will run out in about 3 days, order now" and "these tins expire in 10 days, sell them at a discount, but never below what they cost you". The owner sets, or accepts, the rule; Reeve only suggests.

## 1. Reorder level

| Point | Evidence | Open |
|---|---|---|
| Basic formula | "Reorder Point = normal consumption during lead time + safety stock", and "reorder level = average daily usage rate x lead time in days". [Reorder point, encyclopedia entry (secondary source, tagged as needing citations)](https://en.wikipedia.org/wiki/Reorder_point) | `[AWAITING DATA: a primary source such as a textbook or standards body]` |
| Safety stock | A statistical formula exists (for 95% cover the factor is 1.65), but the same page says "No universal formula exists for safety stock". | The owner's own choice of cover. |

Proposed default (a suggestion, not a decision), for a small shop with few sales per day:

```
reorder level = average daily sales x (supplier lead days + safety days)
```

| Made-up item | Average daily sales | Lead days | Safety days (example 2) | Reorder level |
|---|---|---|---|---|
| Cooking oil 1 L | 6 | 3 | 2 | 6 x (3 + 2) = 30 units |

Rules around it:
1. Sales come from the owner's records of the last 28 days (assumption, `[AWAITING DECISION: Hans, window length]`); with fewer than 7 days of data Reeve says "not enough history" and asks the owner for a number.
2. Plain code does the arithmetic; a model never computes a number (same stance as T-DP-943).
3. The owner can overwrite any level, and the overwrite wins.

`[AWAITING DECISION: Hans, default reorder rule: average sales x (lead days + safety days) with how many safety days]`

## 2. Expiry discount and its floor

| Point | Evidence | Open |
|---|---|---|
| Regulator rules on selling near-expiry goods | The food regulator's site could not be reached (name resolution failed). | `[AWAITING DATA: BPOM or ministry rule on selling food near its date and on labelling]` |
| Discount ladder | No official source exists for "how much off"; any ladder is the owner's commercial choice. | Owner decides. |

Reeve design rule (not an official rule), which the Auditor check requires:

```
discounted price = max(normal price x (1 - discount), unit cost)
```

The discount floor is never below unit cost. If an owner types a discount that would sell below cost, Reeve shows the cost price and asks "sell at a loss on purpose?" and leaves the answer to the owner (KEP-21 style, a hard ask, no silent clearance).

Made-up illustration, normal price Rp12,000, unit cost Rp8,000:

| Days to expiry | Suggested discount | Price before floor | Price after floor |
|---|---|---|---|
| 30 | 10% | Rp10,800 | Rp10,800 |
| 14 | 20% | Rp9,600 | Rp9,600 |
| 7 | 40% | Rp7,200 | Rp8,000 (floor) |

The ladder numbers are an example only; `[AWAITING DECISION: Hans, default ladder]` if a default is wanted.

## 3. Marketplace order feeds at Rp0

| Source | What was readable | Open |
|---|---|---|
| TikTok Shop partner centre | The page returned an empty shell. | `[AWAITING DATA: marketplace feed terms]` |
| Shopee Open Platform | The fetch was refused. | `[AWAITING DATA: marketplace feed terms]` |
| Lazada Open Platform | Only a title and "loading". | `[AWAITING DATA: marketplace feed terms]` |
| Tokopedia seller pages | Timed out. | `[AWAITING DATA: marketplace feed terms]` |
| Bukalapak | Not checked. | `[AWAITING DATA: marketplace feed terms]` |
| Seller-centre order export (CSV or Excel) | Seller education pages for Shopee and Lazada did not show the export steps (one redirected to a login page). | `[AWAITING DATA: which marketplaces let a seller download orders and in what columns]` |

Fall back until the terms are read (both are design choices, no source claimed):
1. The owner downloads an order file from the seller centre and gives it to Reeve (a manual file import). Unverified that every marketplace offers it.
2. The mock order feed of F-CN-12, which is how Reeve is tested today.

Every feed needs its source named before Reeve is allowed to depend on it. No feed in this table has one yet, so none is approved. A real feed brings a sign-up and terms of use: Hans's call (BR-020).

## 4. Open items

- `[AWAITING DECISION: Hans, default reorder rule]`
- `[AWAITING DATA: marketplace feed terms, expiry-sale rules, primary source for the reorder formula]`
