# Daily view style

Status: decided (D-07 Option B, 2026-12-21, KEP-19); rendering unblocked (T-UX-906). Hans decided on 2026-12-21 that the owner's daily view must look exactly like the owner app in reeve-web, and later on 2026-12-21 chose Option B (Rust core + native web UI + Tauri 2; [ADR-0008](../../02-architecture/decisions/ADR-0008-screen-framework-tauri-web.md)). The daily view data exists today as a view model only ([daily view data](../../../crates/reeve-control/src/daily_view.rs), T-UX-900). This document adds no framework and no code; it is the style contract the screen task copies.

Reference: the repository `Reeve-Agents/reeve-web`, branch `main`, commit `13698924ada4`, checked on 2026-12-21. Files: `src/owner/OwnerApp.tsx` (the Today tab, `Today` function), `src/owner/owner.css` (every class below), `src/studio/studio.css` (the palette values that owner.css repeats), `src/styles.css` (the two font families). Line numbers below point at those files at that commit. If reeve-web changes, re-read it and update this page in the same change as the screen.

Not copied on purpose: the manifest, the service worker and the installable app wording in reeve-web. Reeve is never a PWA (KEP-12), so the screen is an ordinary web page.

## How the daily view maps to the page

```mermaid
flowchart TD
  A[owner shell: max width 560px, dark ground] --> B[bar: brand and business name]
  A --> C[main: one stack, 20px between blocks]
  C --> D[summary notice]
  C --> E[prompt card with buttons]
  C --> F[decisions card]
  C --> G[needs attention card]
  C --> H[recent activity card]
  C --> I[money card]
  C --> J[default line footnote]
```

Order on the screen follows the order of the owner's need: what they must decide, what broke, what happened, the money, then what happens if they do nothing. Reeve-web puts its notice first, then its cards, then a footnote; the same order is kept.

## Tokens

All values are copied as written. The names are reeve-web's own, set on the `.owner` element (`owner.css:3`).

### Colour

| Token | Value | Role | Source |
|---|---|---|---|
| `--o-bg` | `#000b16` | page ground, also the body ground | `owner.css:6`, `owner.css:29` |
| `--o-fill` | `#001f3f` | filled group (card) | `owner.css:7` |
| `--o-fill-2` | `#012a52` | pressed or disabled button, track | `owner.css:8` |
| `--o-neutral` | `#2a3b52` | quiet button, pill button | `owner.css:9` |
| `--o-label` | `#f6f7ed` | main text | `owner.css:10` |
| `--o-label-2` | `rgba(246, 247, 237, 0.66)` | secondary text | `owner.css:11` |
| `--o-sep` | `rgba(246, 247, 237, 0.12)` | inset hairline between rows | `owner.css:12` |
| `--o-accent` | `#dbe64c` | the one accent: notice, main button, signal label | `owner.css:13` |
| `--o-on-accent` | `#001f3f` | text on the accent | `owner.css:14` |
| `--o-blue` | `#1e488f` | date pill | `owner.css:15` |
| `--o-blue-text` | `#a9c1f2` | caution figure | `owner.css:16` |
| `--o-teal` | `#00545f` | proof marks | `owner.css:17` |
| `--o-bad` | `#c2413a` | solid bad mark | `owner.css:18` |
| `--o-bad-text` | `#ff9b94` | bad figure text | `owner.css:19` |
| tab bar ground | `#00101f` | bottom bar | `owner.css:550` |
| error text and ground | `#ffd9d9` on `#3a1418` | app error block | `owner.css:101` to `owner.css:102` |
| disabled button text | `#7d8a9c` | text on a disabled `.o-btn` | `owner.css:342` |

The same palette comes from studio.css: `--bg #000b16`, `--fill #001f3f`, `--fill-2 #012a52`, `--label #f6f7ed`, `--sep rgba(246, 247, 237, 0.12)`, `--tint #dbe64c` (the accent), `--on-tint #001f3f`, `--blue #1e488f`, `--blue-text #a9c1f2`, `--teal #00545f`, `--neutral #2a3b52`, `--danger-solid #c2413a` (`studio.css:6` to `studio.css:34`). One difference to know: studio.css `--label-2` is `rgba(246, 247, 237, 0.64)`, while owner.css uses `0.66`. The owner value wins, because the daily view is an owner screen.

### Type

| Token | Value | Source |
|---|---|---|
| display font (all text) | `"Inter Tight", system-ui, sans-serif` | `src/styles.css:20`, body at `src/styles.css:34` |
| mono font (labels, footnotes, pills) | `"JetBrains Mono", ui-monospace, monospace` | `src/styles.css:22` |
| screen title (`.o-h`) | 22px, weight 800, letter spacing -0.02em, line height 1.15 | `owner.css:138` |
| business name in the bar (`.owner__biz`) | 20px, weight 800, letter spacing -0.02em | `owner.css:55` |
| body line (`.o-list li`) | 15px, line height 1.4 | `owner.css:287` |
| secondary text (`.o-muted`) | 15px, line height 1.5, `--o-label-2` | `owner.css:145` |
| label (`.o-label`) | mono 600 12px, letter spacing 0.1em, uppercase, `--o-label-2` | `owner.css:129` |
| footnote (`.o-foot`) | mono 12px, line height 1.5, `--o-label-2` | `owner.css:151` |
| notice headline (`.o-notice b`) | 16px | `owner.css:175` |
| notice text (`.o-notice span`) | 14px | `owner.css:178` |
| pill (`.o-flag__date`) | mono 700 11px | `owner.css:313` |
| option text (`.o-flag__opts`) | 13px, `--o-label-2` | `owner.css:321` |
| button (`.o-btn`) | 700 16px, line height 1 | `owner.css:327` |

### Size and shape

| Token | Value | Source |
|---|---|---|
| owner shell max width | `560px`, centred | `owner.css:3` to `owner.css:28` |
| bar height | `60px` plus the top safe area (`--o-bar`) | `owner.css:4`, `owner.css:33` |
| tab bar height token | `64px` (`--o-tab`) | `owner.css:5` |
| main padding | 16px each side (at least), bottom is `64px + 32px` plus the bottom safe area | `owner.css:105` |
| gap between blocks (`.o-stack`) | `20px` | `owner.css:117` |
| card (`.o-card`) | gap 8px, padding 16px, radius 14px, no border, no shadow | `owner.css:122` |
| list row (`.o-list li`) | padding 12px 0; a row after the first has `box-shadow: 0 -1px 0 var(--o-sep)` as its hairline | `owner.css:287`, `owner.css:292` |
| notice (`.o-notice`) | min height 56px, padding 14px 16px, radius 14px, gap 2px | `owner.css:158` |
| main button (`.o-btn`) | min height 52px, full width, radius 14px, no border | `owner.css:327` |
| button row (`.o-actions`) | flex, wrap, gap 8px, top margin 8px; each button grows from 140px | `owner.css:373`, `owner.css:379` |
| pill radius | `999px` | `owner.css:313` |
| app error block | margin 12px 16px 0, padding 12px 14px, radius 12px | `owner.css:97` |
| empty block (`.owner__empty`) | gap 8px, padding 32px 0 | `owner.css:109` |
| press feedback | `transform: scale(0.98)` for notice and main button | `owner.css:172`, `owner.css:338` |
| focus ring | `outline: 3px solid var(--o-accent)`, offset 2px | `owner.css:83` |
| touch target | at least 44px (round buttons) and 52px (main button) | `owner.css:67`, `owner.css:327` |

The phone app (`apps/owner`) differs from this table on purpose in three places (phone run of 2026-12-23): round buttons and proof controls are at least 48px (Android's 48 dp), the bar is at least 60px and grows with large text, and a long business name wraps instead of being cut with an ellipsis. A proof control is a button that opens the facts of one receipt, not a link.

Rules that run through every class: no outlined boxes, groups are filled, rows are split by inset hairlines, the accent is the only bright colour, and a disabled button is a solid grey fill, never see-through (`owner.css:1` to `owner.css:2`, `owner.css:341`).

## Field by field

`DailyView` is defined at [`daily_view.rs`](../../../crates/reeve-control/src/daily_view.rs). Each row says which reeve-web element the field should look like. "Exact" means the same class and structure as reeve-web. "Nearest" means reeve-web has no element for it, so the closest existing pattern is used; those are listed again under [Not matched exactly](#not-matched-exactly).

| Field | Becomes | reeve-web class | Fit |
|---|---|---|---|
| shell | one column, dark ground | `.owner`, `.owner__main`, `.o-stack` | exact |
| `title` ("Your day") | first heading above the stack | `.o-h` (22px, 800) | nearest |
| `summary_line` when something waits | accent notice, sentence in the bold line, no second line | `.o-notice` with `<b>` | nearest |
| `summary_line` when nothing waits | muted line in a card | `.o-card` with `.o-muted` | exact |
| `prompt.question` | heading of the prompt card | `.o-card` with `.o-h` | exact |
| `prompt.options` | one button per option; the recommended one is the accent button, the others are grey | `.o-actions` with `.o-btn` and `.o-btn--ghost` | exact |
| `decisions` heading | signal label on a card | `.o-card` with `.o-label.o-label--signal` ("Needs your approval" in reeve-web) | exact |
| `DecisionLine.question` | row text | `li.o-flag` text, 15px | exact |
| `DecisionLine.deadline` | date pill at the top of the row | `.o-flag__date` | exact |
| `DecisionLine.summary` | small line under the question | `.o-flag__opts` | exact |
| `DecisionLine.can_approve` true | accent button in the row | `.o-actions .o-btn` | exact |
| `DecisionLine.can_approve` false | the same button, disabled (solid grey) | `.o-btn:disabled` | exact |
| `attention` heading | plain label on a card | `.o-card` with `.o-label` | exact |
| `AttentionLine.text` | one row per problem, hairline between rows | `.o-list` with `li.o-flag` ("Flagged for you" card) | exact |
| `AttentionLine.receipt_link` | small link under the row text | `.o-foot` | nearest |
| `activity` heading | plain label on a card | `.o-card` with `.o-label` ("What Reeve did") | exact |
| `HistoryLine.text` | one row per line, newest first | `.o-list` with `li` | exact |
| `HistoryLine.receipt_link` | small link under the row text | `.o-foot` | nearest |
| `money_line` available | one line, large and bold | `.o-card` with `.o-label` and `.o-h` | nearest |
| `money_line` unavailable | one muted line | `.o-card` with `.o-label` and `.o-muted` | nearest |
| `default_line` | footnote at the end of the stack | `.o-foot` | exact |
| `DailyBlock::owner_message` for NoOwner | empty block | `.owner__empty` | exact |
| `DailyBlock::owner_message` for OtherOwner and WrongLanguage | error block, role alert | `.owner__error` | exact |

Details a screen builder needs:

- Row structure for a decision follows `LiveHeld` (`OwnerApp.tsx:496` to `OwnerApp.tsx:510`): `li.o-flag` holds the pill, the question, then `.o-actions`. The summary line goes between the question and the buttons.
- The attention card keeps the plain `.o-label`. A caution tint on its label, using `--o-bad-text`, is allowed only if Hans asks; reeve-web uses that colour for numbers (`owner.css:274`), never for a label.
- A section with no items is left out. Reeve-web shows an empty line only for its activity card ("Nothing needed doing.", `OwnerApp.tsx:262`), and the view carries no copy for it; the summary line already says that nothing needs the owner.
- Order inside a card is the order the view returns. The view already sorts, so the screen never sorts again.
- Receipt links keep the wording the owner already knows from reeve-web's proof tab: "Proof" in English and "Bukti" in Indonesian (default chosen 2026-12-21; Hans may still change it). The view carries no label for it, so the screen supplies these words.
- The decision button text is not in the view. Reeve-web's held-action buttons read "Send with fingerprint" and "Do not send" (`OwnerApp.tsx:501`, `OwnerApp.tsx:504`). The screen takes the wording from the decision card, in the owner's language.

## Words the view already uses

The screen shows these exactly as the view returns them. It never retranslates and never shortens them.

| Where | English | Indonesian |
|---|---|---|
| title | Your day | Hari Anda |
| heading 1 | Needs your decision | Perlu keputusan Anda |
| heading 2 | Recent activity | Aktivitas terbaru |
| heading 3 | Needs attention | Perlu perhatian |
| heading 4 | Money | Uang |
| summary, quiet day | Nothing needs you today. | Hari ini tidak ada yang perlu Anda urus. |
| summary, busy day | 2 decisions are waiting, 1 thing needs attention. | 2 keputusan menunggu, 1 hal perlu perhatian. |
| money, known | Balance: Rp1,500,000 | Saldo: Rp1.500.000 |
| money, unknown or stale | Balance: unavailable right now | Saldo: tidak tersedia saat ini |
| prompt question | Review today's decisions? | Tinjau keputusan hari ini? |
| prompt option, recommended | Review decisions | Tinjau keputusan |
| prompt option | Not now | Nanti dulu |
| prompt option | Explain first | Jelaskan dulu |
| default line | If you do not answer, nothing is approved or sent. | Jika Anda tidak menjawab, tidak ada yang disetujui atau dikirim. |
| attention, stopped | Rent reminders stopped after repeated problems. Nothing more is sent until you decide | the same sentence in Indonesian from the view |
| attention, missed | Rent reminders missed 2 scheduled times. Nothing was sent for them | the same sentence in Indonesian from the view |
| no owner | Your day cannot be shown yet. Sign in first. | Hari Anda belum bisa ditampilkan. Masuk dulu. |
| other owner | Your day is not shown, because some of the information is not yours. Nothing was approved or sent. | Hari Anda tidak ditampilkan, karena sebagian informasi bukan milik Anda. Tidak ada yang disetujui atau dikirim. |
| wrong language | Your day is not shown, because a decision is in another language. | Hari Anda tidak ditampilkan, karena satu keputusan memakai bahasa lain. |

The summary and attention sentences are built in the view with the real counts and names; the rows above are examples with generic names. The fixed Indonesian strings are at `daily_view.rs:108` to `daily_view.rs:128`, the headings at `daily_view.rs:194`.

The reeve-web owner app is English only today (`OwnerApp.tsx:71`). The tab names "Today" and "Proof" have no Indonesian form there, and the daily view does not need them: the title comes from the view.

## Not matched exactly

1. **Title.** Reeve-web has no page title on the Today tab. Its bar holds the brand and the business name (`.owner__brand`, `.owner__biz`), and a tab bar names the page. The nearest element is the `.o-h` heading.
2. **Summary line.** The reeve-web notice has a bold line and a second line (`OwnerApp.tsx:218` to `OwnerApp.tsx:221`). The view gives one sentence, so only the bold line is used. The notice is also a button there; here it is not a button, so the element is a `div` with the same class and no press feedback.
3. **Receipt links.** No Today element carries a link. The `.o-foot` style (mono 12px, secondary colour) is the nearest quiet text style.
4. **Money.** Reeve-web shows money-like numbers as a card with a label, a 36px figure and a track (`.o-kpi`). The view returns one finished sentence, so a card with `.o-h` is used. Matching the figure style exactly would need the view to return the label and the number apart. That is a view change and is not made here.
5. **Attention colour.** Reeve-web has no styled "needs attention" card. The plain flagged card is used, with no red.
6. **Loading, offline and error states.** Reeve-web shows "Loading your business…" in `.owner__empty` (`OwnerApp.tsx:136`). The view has no such state; T-UX-902 covers it.
7. **Empty sections.** See the detail above: they are left out.
8. **Navigation.** The tab bar (`.tabbar`, `owner.css:540`) belongs to the app shell, not to the view, so it is not mapped here.

## Checking later

Now that D-07 is decided (2026-12-21, KEP-19, Option B: Rust core + native web UI + Tauri 2), the screen task (T-UX-906 in [INC-2 backlog](../delivery/INC-2-backlog.md)) renders a synthetic day in both languages and compares it side by side with reeve-web's Today tab. A script that compares this page's token table with reeve-web's `owner.css` was not added: it would need a checkout of the reeve-web repository inside the reeve-api CI run, which the project does not allow today. The commit above is the baseline for a manual comparison.
