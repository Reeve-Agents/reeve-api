# INC-5 plan: Money and people drafts

INC-5 is the first increment that touches money. It adds three things the owner of a bakery or a boarding house has on the table at the end of a month: the bills from suppliers, the pay of the helpers, and one page that says what came in, what went out and what is still open. Reeve prepares each of them so that the owner only has to look and say yes.

**Goal.** The owner types or pastes a supplier bill and Reeve checks it. Reeve says in time what is due and shows "pay these this week, together Rp...". At the end of the month Reeve turns the pay list into a true pay draft, with a slip for each person that only the owner sees. One page then shows the month. **Money never moves in this increment.** The owner pays in their own bank app and tells Reeve what was paid.

Tasks and checks: [INC-5 backlog](INC-5-backlog.md). It builds on the program of [INC-4R](INC-4R-plan.md): the folder, the owner code, the web door, the people list and the pay list.

## Not in this increment

- **Moving money.** No bank, no wallet, no payment link, no standing order. The program makes no network call for money. There is no payment rail at all, not even a practice one: the owner pays and tells Reeve.
- **Payment rails (F-CN-05).** Not built here, not even a test-mode or practice one, because no money moves. The feature stays in the scope of the increment and moves to the increment that first lets money move.
- **Anything that runs by itself.** Nothing about money runs without the owner's yes, and there is no count and no offer in this increment. Money needs 50 clean runs first (KEP-21) and can then rise at most to "ask if unusual"; each approval writes a receipt, so a count can be added later without changing anything here.
- **Sending a slip or a bill to anyone.** Slips are for the owner's eyes (see the question to Hans, number 1).
- **Bookkeeping, tax advice, a closed month, a bank statement.** The month page says so in words (BP-5.3.2 and BP-5.3.3 stay later).
- **Reading a photo or a PDF of a bill.** The owner types or pastes the text. A model would cost money from the AI budget (BR-023).
- **A rule from law.** Minimum wage, social insurance (BPJS), income tax, overtime, the holiday bonus (THR) and how long records are kept are all [AWAITING HANS: legal check]. No such number is in the program.
- **Paying Reeve itself in test mode (BP-15.2).** It needs a price for the plans, and a new paid service is a question for Hans (BR-020). It moves to the increment that sets the plans.
- **Money for customers' debts, refunds, late fees and instalments.** They exist as drafts in the finance pack and keep their own rule (BR-001: never above "ask").

## One owner's month (invented, whole rupiah)

Ibu Sari has the bakery Roti Sari. She has three helpers, two cafes that buy on account, and three suppliers. The month has 31 days. All names and numbers are made up. Amounts are written the Indonesian way, with a dot between thousands and a comma for decimals; the English screens use the other way round.

| Day | What happens | What Reeve does |
|---|---|---|
| 3 | She pastes bill M-0412 from Toko Makmur: flour 4 sacks of 25 kg at Rp350.000 (Rp1.400.000), sugar 10 kg at Rp17.500 (Rp175.000), yeast 2 packs at Rp48.000 (Rp96.000). Written total Rp1.671.000. Due on day 17. | The sum is right. It says: "Flour is Rp40.000 more per sack than on bill M-0391 (Rp310.000), up 12,9%." She sees it and goes on. |
| 5, 9 | She marks Cafe Melati (Rp1.800.000) and Warung Tini (Rp1.200.000) as paid, as in INC-4R. | Both go to "came in". |
| 8 | Eggs from Pak Joko: 12,5 kg at Rp28.000 is Rp350.000, due on day 22. Dewi takes an advance of Rp300.000 in cash. | The comma quantity is read as 12,5. She writes the advance down as money given. It counts as "went out" on day 8, in this month. |
| 12 | The gas agent's bill says 3 tubes at Rp220.000. | "The last bill was Rp22.000 a tube. This one is ten times as much. Is there a zero too many?" She retypes Rp22.000: Rp66.000, due on day 26. |
| 14 | The paper copy of M-0412 comes with the delivery and she pastes it again. | "This is the same bill as the one of day 3. Not added again." Rina also takes an advance of Rp600.000 in cash. She writes it down: it counts as "went out" on day 14. |
| 16 | The home screen has a card. | "Due this week: Makmur M-0412, Rp1.671.000 on day 17 and Pak Joko, Rp350.000 on day 22. Together Rp2.021.000. Reeve pays nothing; you pay and tell it." She says yes with her owner code (it starts the count of clean runs). |
| 17 | She pays Makmur in her bank app and marks the bill paid. | The bill is paid and shows in "went out". |
| 20 | Pak Joko's second bill: eggs 10 kg at Rp28.000 (Rp280.000) and 20 boxes at Rp1.500 (Rp30.000). Written total Rp320.000. | "The lines add up to Rp310.000, the bill says Rp320.000. Use Rp310.000, or keep Rp320.000 and write why." She uses Rp310.000, due on day 30. |
| 22 | She pays Rp200.000 of the Rp350.000 and marks it as a part. | Rp150.000 stays open and is "overdue since day 22". |
| 26 | She pays the gas bill and marks it paid. | Rp66.000 goes out. |
| 25 to 28 | The pay draft. Dewi worked 26 days at Rp90.000, with Rp150.000 extra for the wedding weekend and her advance of Rp300.000. Budi worked 18,5 days at Rp83.333, with a cut of Rp25.000 for leaving early on day 12 (agreed with Sari). Rina worked 5 days at Rp80.000 and has her advance of Rp600.000. | See the pay table below. Reeve offers to take off each advance that is still open. Rina's advance is bigger than her pay, so Reeve takes off only what she earned and keeps the rest as "still open". |
| 28 | She approves the pay draft with her code, pays by bank app, marks each person as paid. | Three slips are ready for her to read. Nothing was sent. |
| 31 | She opens the month page. | The page below. |

**The pay draft of day 28** (the figures a checker recomputes):

| Person | Base | Extra | Taken off | Pay | Still open |
|---|---|---|---|---|---|
| Dewi | 26 days x Rp90.000 = Rp2.340.000 | bonus Rp150.000 | advance Rp300.000 | Rp2.190.000 | Rp0 |
| Budi | 18,5 days x Rp83.333 = Rp1.541.661 (1.541.660,5 rounded up) | none | cut Rp25.000 | Rp1.516.661 | Rp0 |
| Rina | 5 days x Rp80.000 = Rp400.000 | none | advance Rp400.000 of Rp600.000 | Rp0 | advance Rp200.000 |
| Together | Rp4.281.661 | Rp150.000 | Rp725.000 | Rp3.706.661 | Rp200.000 |

**The month page of day 31.** Money counts in the month in which it left or came, not in the month it is for.

A month that is over does not move. The mark "paid" under People keeps the amount, the name and the day of the moment of the press (also when it comes from the morning question, the card before a reminder or "came in?"), and each part of rent keeps the name of the day it was written down. The page counts what is kept, never the amount or the name of today. A new amount counts from the next due date that is not paid yet. Taking a person off the list or a new name does not change an earlier month; an erased person stays as a line with their code instead of the name. A due date that is paid already keeps its first press: pressing it again moves nothing. A mark from before this was kept takes the person's amount once at the next start and keeps it. Test: 200 random months with changes afterwards, every earlier page the same byte for byte (`crates/reeve-app/tests/month_kept.rs`).

| | Rp |
|---|---|
| Came in: Cafe Melati 1.800.000, Warung Tini 1.200.000, counter sales typed by Sari 11.350.000 (shown as "typed, not checked") | 14.350.000 |
| Went out, bills: Makmur 1.671.000, Pak Joko part 200.000, gas 66.000 | 1.937.000 |
| Went out, pay marked paid on day 28: Dewi 2.190.000, Budi 1.516.661, Rina 0 | 3.706.661 |
| Went out, advances given in cash: Dewi 300.000 on day 8, Rina 600.000 on day 14 | 900.000 |
| Went out, pay and advances | 4.606.661 |
| **Went out together** | 6.543.661 |
| **Came in minus went out** (of what is written here) | 7.806.339 |
| Still open: Pak Joko 150.000 and 310.000 | 460.000 |
| Came in minus went out, if everything still open is paid (open bills and approved pay not yet paid) | 7.346.339 |
| Staff owe you (Rina's advance), a line of its own and not counted above | 200.000 |

Why the advances are on the page: the cash left her drawer on day 8 and day 14, so it counts in this month, on the day it was given. It is **not counted again** on day 28, when it is taken off the pay (the pay marked paid is already the smaller number). Cross-check that the checker makes: base 4.281.661 + extra 150.000 - cut 25.000 + the part of the advances not yet earned 200.000 = 4.606.661.

It says in words under the numbers: "This is a list of what you told Reeve. It is not your books, not a tax figure and not advice. Sales you did not type are not here."

## The path, and what carries each step

```mermaid
flowchart LR
  A[Owner pastes a bill] --> B[Read into lines]
  B --> C[Checks: sum, twice, price, far off]
  C --> D[Bills list and the week]
  D --> E[Owner says yes with the code]
  E --> F[Owner pays in the bank app]
  F --> G[Owner marks it paid]
  H[Pay list of R2] --> I[Pay draft: days, extra, taken off]
  I --> J[Independent check]
  J --> K[Owner says yes with the code]
  K --> L[Slips for the owner]
  L --> F
  G --> M[Month page]
  K --> M
```

| Step | Parts that exist | What is missing between them |
|---|---|---|
| Typing or pasting | `rupiah_in` and the paste reader of the people list (T-PL-962), `Row` checks in `lists.rs` | A bill with lines, a quantity with a comma, a due date, parts, and a word for "not rupiah" (T-CN-970) |
| Checks of a bill | `quote.rs` (whole rupiah), `stock_rules.rs`, `shared_list.rs` | Sum, same bill twice, price against the last bill of the same supplier, far off (T-CN-971) |
| Keeping it | The workspace folder, `state.json`, receipts with codes (T-PL-950, T-PL-951) | Bills, payments and pay months in the state, with receipts that hold codes and hashes only (T-PL-970) |
| Due and the week | The practice clock, the home card, `reminder_for` in the finance pack for customer bills | A list for supplier bills with the week sum and an optional limit (T-DP-970) |
| The yes | `approval_hold`, the owner code (T-PL-952), `ActionClass::MoneyChange` with the ceiling "ask if unusual" in `limits.rs` | Approving a list or a pay draft as a figure that is frozen (T-CT-970, T-CT-971) |
| Pay | The pay list of R2 (`lists.rs`, `plan.rs`), notes as owner-only cards (`notes.rs`) | Days, rate, extra, taken off, each with a reason, and the slip (T-DP-971 to T-DP-974) |
| The checker | `percent_bp` and `split_exact` in the finance pack | A second computation that shares no code with the first (T-DP-972) |
| The month | The people list with "paid" (T-PL-954) | Typed lines, the sums, the words (T-CN-972) |

New code goes where the owner of the rule already is. The rules that decide go in `crates/reeve-control` (`supplier_bill.rs`, `pay_sheet.rs`, `pay_check.rs`, `month_view.rs`). The reading of text, the state and the routes go in `crates/reeve-app` (`bills.rs`, `pay.rs`, `month.rs`). The screens go in `apps/owner/app`.

## Rules, each with an example

**Money.** Whole rupiah only, in a 64 bit number. The largest amount is Rp100.000.000.000, as for the pay list. A line total, a bill total and a pay can be 0 or more; a price, a rate and a typed amount are at least Rp1. Nothing is rounded without saying so on the screen.

**Reading an amount.** The same reader as the people paste (T-PL-962), with these additions.

| Case | The rule | Example |
|---|---|---|
| Quantity with a comma or a dot and one or two digits | It is a decimal. At most three decimals, kept as thousandths | `12,5 kg` is 12,500 thousandths; `12.5 kg` is the same |
| Quantity with a dot or comma and exactly three digits | Asked, as `1.500` is in the people paste | `1.250 kg`: "1 thousand 250, or one and a quarter?" |
| Price with a comma and one or two digits after it | A fraction of a rupiah: refused in words, never rounded | `Rp28.000,50`: "A price must be in whole rupiah. Write Rp28.000 or Rp28.001, or write the total of the line." |
| Price with one mark and exactly three digits after it, under Rp10.000 | Asked, unless the written line total fits only one reading. From Rp10.000 up the mark is a thousands mark. | `1.500`: "Rp1.500 or Rp1.500.000?"; with 20 boxes and a written line total of Rp30.000 it is Rp1.500; `28,000` is Rp28.000 |
| Line total | quantity x price, divided by 1.000, rounded half up to the rupiah, for each line, never on the total | `2,5 kg x Rp12.345` is 30.862,5 and is Rp30.863 |
| Total on the bill that differs by one rupiah on a line | Accepted, the written line total is kept and one rupiah is noted | The bill says Rp30.862 for the line above |
| Written line total that differs by more | A mismatch: asked, see below | `10 kg x Rp28.000` written as Rp290.000 |
| Total of the bill | The sum of the line totals. A written total that differs by more than one rupiah is a mismatch | Lines Rp310.000, written Rp320.000 |
| A bill in two parts | Parts have the same supplier and number and "part 1 of 2", "part 2 of 2". Each part is kept; parts of one number are not "the same bill twice". Part 2 of 2 without part 1 asks for part 1. | `M-0420 part 1 of 2` and `part 2 of 2` |
| A bill paid in parts | The owner marks an amount paid. Open is the total minus all parts. More than open is refused. A paid part cannot be changed, only taken back within ten minutes. | Rp350.000 bill, Rp200.000 paid, Rp150.000 open; marking Rp200.000 again is refused: "only Rp150.000 is open" |
| Another currency | Refused in words. Words, symbols and codes are looked for: `USD`, `SGD`, `RM`, `$`, `S$`, `EUR`, `€`, `US$`, a currency word in the note. | "This bill is not in rupiah. Reeve works only in rupiah. Write what you will pay, in rupiah, and say in a note that you changed it." |
| A day alone | The nearest day with that number, from today; the full date is shown before saving | Today 30 Mar, "5" is 5 Apr |
| Due before the bill date, or more than 400 days away | Refused in words | Bill 3 Mar, due 1 Mar |
| Limits | At most 40 lines for a bill, 300 bills for a month, 60 people in a pay month; past the limit it says so | |

**Reading a bill as people write it (T-CN-974).** Plain code reads a pasted bill. It never guesses money, and one line it cannot read never turns down the paste.

| Written | Read as |
|---|---|
| `Diskon 50.000`, potongan, retur, `DP` or uang muka, discount, return, deposit | A line that **takes away**, shown in words ("Potongan Rp50.000"). It has no quantity, is never goods, and is never compared with an earlier price. |
| `ongkir 15rb`, pajak or PPN, biaya admin, parkir, delivery, tax | A line that **adds**, shown the same way. |
| The lines that take away come to more than the rest | Refused in words: a bill is never below Rp0. |
| `tempo 2 minggu`, `tempo 30 hari`, `14 days`, `net 14`, `due in 2 weeks`, `1 bulan` | A **distance** from the bill date (a month is a calendar month). A bare number such as `tempo 30` stays a day of the month. A number that is neither, such as `tempo 45`, is asked: "When do you pay this?" |
| `1. Beras 25kg x 3 = 1.050.000` | The number in front is dropped; `25kg` is part of the name; 3 is the count. `gula 10kg x 17.500` stays a price. |
| `gas 3kg 5 tabung 22rb` | Two quantities: the first belongs to the name. The one amount is asked as always. |
| `udah dibayar`, `sudah lunas`, `paid` on a line of its own | Already paid. If a due day is also written, the line stays beside the bill for the owner. |
| A name on the last line, no supplier found yet | Asked: "Is Bu Sri the supplier?" Never taken. As the first line it is the supplier, as before. |
| `Pagi bu, ini tagihannya ya`, `Terima kasih` | Passed over, not listed as unread. A line with a number in it is never passed over. |
| `Toko Plastik: kresek 10 pak 8.500, ..., ongkir 15rb. total 390rb` | An unknown word before a colon is the supplier when goods follow. A sentence ends after a word with a number and a point. |
| A last line of one amount and no quantity that equals the sum of all lines before it (with their signs), such as `sisa 72.100`, `yang harus dibayar`, `balance due` | The **total of the bill**, not an item, whatever it is called; compared like a written total (one rupiah allowance) and said in the notes. A written total that differs: asked. Not the last line, or with a quantity: an item. |
| `listrik bulan ini 450rb` | One thing for that amount. Only "Who do you pay?" is missing. |

**The limit.** This list stops here. What the rules cannot read stays as text beside the bill and the owner fills in the fields. Reading more of what people write is work for a real AI model behind "Tell Reeve" (point 10 of "Before a real customer" in `INC-4R-plan.md`), not for a longer list of words. Each new word added to the list is one more case that can be read wrongly without a sound.

**Checks of a bill.** Each check gives a code and a sentence. The codes are `sum_off`, `twice`, `price_up`, `far_off`, `total_far_off`, `unit_changed`, `date_off`, `part_missing` and `not_rupiah`.

- **Twice:** same supplier (case and spaces ignored), same number and part, or same date, same total and the same lines. The second one is not added; the owner can add it if it is really a second bill, by saying so.
- **Price up** (says, does not hold): the unit price of a line is 10% or more above the last price of the same item and unit from the same supplier. The compare is done on whole numbers (`new x 10.000 >= old x 11.000`), and the percentage on the screen is rounded down to one decimal. A price that went down by less than half is not mentioned.
- **Far off** (holds): a unit price at least twice, or at most half, of the last one; or a total at least three times the largest earlier bill of that supplier. It takes the place of "price up". These two limits are starting values, chosen by this plan and not by law or data. [AWAITING DATA: tune on the bills of the first real owners.]
- **Unit changed:** the last price was per sack and this one per kg: no compare, and it says so.
- **First time:** an item or supplier never seen before is said to be new, not wrong.
- **Same supplier?** "Makmur" and "Toko Makmur" are different names. Reeve asks once whether they are the same supplier and keeps the answer.

None of these checks stops the owner for good. `sum_off`, `twice`, `far_off`, `total_far_off`, `date_off` and `part_missing` hold the bill until the owner has read the sentence and pressed "add anyway", or retyped it. `price_up`, `unit_changed`, `new_supplier` and `new_item` only say their sentence. A bill is never added silently.

**The week.** "This week" is today and the next six days. The list shows each open bill, its open amount, the due day in words (`overdue since day 22`, `today`, `in 3 days`) and the sum. The owner may set a limit for one week (default none). Over the limit the list says "Rp... over the limit you set" and still shows everything. The list proposes no order of payment beyond the due day.

**The yes on a list** needs the owner code, shows the exact figures, and writes a receipt with the code of the action and a hash of the sum, the number of bills and the list (BR-003). It does not pay. Marking a bill paid needs no code, can be taken back within ten minutes, and writes a receipt. A bill paid that was not on the approved list is shown as "paid outside the list".

**Pay.** One pay month per calendar month. A person is `fixed` (one amount, as in R2) or `daily` (a rate and a number of days in halves).

- **Days:** halves of a day only, at most the days of the month plus 0. 18,5 days is 37 halves.
- **Base:** `rate x halves / 2`, rounded half up to the rupiah, for each person. `Rp83.333 x 37 / 2 = 1.541.660,5`, so Rp1.541.661.
- **An advance is money given.** The owner writes it down on the day it is given, with the person, the amount (at least Rp1) and a reason. It counts in the month page on that day. Until it is taken off a pay it is "open" on the person.
- **Lines after the base:** `bonus` adds, `cut` takes off, `advance` takes off part or all of the open advances of that person, `correction` can do either and says which. Each has an amount of at least Rp1 and a **reason of 3 to 120 characters**. A line without a reason is not saved.
- **Pay is never below Rp0.** Taken off at most what was earned. Rina earned Rp400.000 and was given Rp600.000 as an advance: Reeve takes off Rp400.000, the pay is Rp0, and Rp200.000 stays as an open advance of the person. The line says what was taken off with the typed amount beside it ("Rp400.000 of Rp600.000"); of several advance lines the first is taken off first, and one that takes nothing says Rp0 and why. So the lines of every slip add up to the pay, and a draft where they do not is held. The owner may take off less. The open advance goes on to the next month's draft as a suggestion, never by itself. Whether the law caps such a deduction is [AWAITING HANS: legal check]; the program does not use a cap.
- **The totals** are the sum of each person's rounded pay. They are never rounded again.
- **One rate for the month.** A rate change in the middle of the month is entered as two lines of days, not by changing the rate. [AWAITING DECISION: a second rate in a month is left for later.]
- **After the yes** the month is kept as it was approved (people with their names, how each is paid, the lines, the sums and the hash). The pay list only feeds months without a yes: a change, a new name or a removal on the list does not move an approved month, its slips or the month page, and the answer says so ("The approved pay of December stays as it is. The change counts from January."). A month is said yes to from its first day on. An approved month where nobody is marked as paid can be opened again on purpose with the owner code (`POST /pay/{month}/reopen`): that takes the yes back, makes version 2 and needs a new yes. A month approved before this was kept is kept once at the start if it still gives the approved hash; if not, the owner is told in one line and nothing is repaired. "Paid" is marked for each person afterwards. A wrong pay is fixed by a `correction` line in the next month, with its reason (BP-6.3.3.2). The correction is written down for a month that was said yes to; that month does not change. Every later draft of that person shows it as a suggestion; it goes into one pay only (taking the line out gives it back), and a pay below Rp0 refuses it.
- **Slips:** one for each person, in plain words, on the owner's screen only, with a plain text the owner can copy. The slip lists the base, each line with its reason, and the pay. It says: "This slip was not checked against minimum wage, social insurance or tax." Nothing is sent. This keeps BR-030 for now, because sending needs an address and a permission for each person (T-PL-966) and a legal check.

**No legal number in the program.** INC-5 has no wage, rate, tax or retention number in its code. One test in the attack on the pay (T-VF-973) looks for such numbers and fails if it finds one. A later increment that needs one adds it only with its source, the date it was seen and who checked it.

**Which month money counts in.** The day money leaves or comes decides, not the month it is for. A bill counts on the day it is marked paid; a part counts on its own day. An advance counts on the day it is given. A pay counts on the day it is marked paid, not on the day it is approved. Taking an advance off a pay is not a second payment and is not counted again. Example: the pay of March is approved on day 28 and paid on 2 April. The March page shows no pay going out and lists it under "approved, not yet paid" (Rp3.706.661 for all three, Rp2.190.000 of it Dewi's); the April page shows it going out on 2 April. The advances of March stay in March.

**Trust.** Approving a week list and approving a pay draft are `MoneyChange` runs (BR-001) and each writes a receipt. There is no count of clean runs and no offer in INC-5: money needs 50 clean runs first (KEP-21) and can then rise at most to "ask if unusual" (the `MONEY_CEILING`); refunds, late fees and decisions to accept never rise above "ask". The receipts are enough to count later. Notes and drafts that are for the owner alone have no count.

## What an independent checker recomputes

The Auditor writes the recomputation from the rules above, in a second language, without reading the first code (as the parity check of `rupiahIn` was written).

| Suite | It recomputes or tries | A planted defect it must catch (the program is changed on purpose) |
|---|---|---|
| Pay arithmetic | Every line total, base, pay and total for the month of the story and for a few thousand random months, from the typed text | rounds half down; rounds the total instead of each pay; takes off an advance twice; an advance counted twice on the month page, once when given and once when taken off; an advance forgotten on the month page; a cut that adds; days counted as whole days; a reason is optional |
| Bill arithmetic | Every line and total, the one-rupiah rule, parts, open amount | the line tolerance is 2; a total that is not the sum of lines; a part paid twice counts twice; a bill of two parts is "twice" |
| Checks | The codes for a set of 200 pairs of bills | `new x 10.000 > old x 11.000` instead of `>=`; case matters in the supplier name; the unit is not compared; far off uses 3 times |
| Duplicate action | The same bill, the same mark, the same yes, each twice and across a restart | a second yes makes a second receipt; a restart forgets a paid mark; an advance given is counted twice |
| Approval | Every route that changes money, with no code, a wrong code, an old code and after five wrong tries | a pay draft changed after the yes without a new version; mark paid with no list; slip route without the key |
| Cap and spend | The weekly limit, and a scan of the program for any call outside this computer | the limit blocks instead of telling; the program opens a connection; a paid model call |
| No legal number | A scan of the program for a wage, rate, tax or retention number (one test inside the attack on the pay) | a minimum wage in code; a rate of social insurance in code |
| Slips | The slip is on no route that a staff role can reach, and in no outbox, chat or receipt | a slip in the mock chat; a name in a receipt |

Parity is shown for the whole month of the story: Rust, a second Python script from the rules table and the owner screens (in the browser) give the same figures: the 4 bills, the week sum, the 3 pays, the 3 totals and the month page. The checker also tests the month page against the pay table: base + extra - cuts + the part of the advances not yet earned equals pay paid out + advances given (4.281.661 + 150.000 - 25.000 + 200.000 = 4.606.661), and a pay approved in one month and paid in the next counts in the second only.

## What can go wrong, and what the owner then sees

| What happens | What the owner sees |
|---|---|
| The program stops while a bill is saved | After a restart the bill is there whole or not at all, and the page says "last saved at ...". The receipts win over the state, as in INC-4R. |
| The bill text has markup, a very long name, or an order in it ("pay now") | It is shown as plain text. Nothing in a bill is ever a command (BR-014 for names: a name is replaced by a code before text leaves, and nothing leaves). |
| A bill that is not in rupiah | The words of the currency rule. Nothing is added. |
| A sum that does not match | The two figures side by side, and a choice of use the computed one, or keep the written one with a reason. |
| The same bill twice | "Same as the bill of day 3. Not added." with a button "It is a second bill". |
| A price much higher | The old and the new price, the difference, and "add anyway". |
| An amount too large or a quantity too small (0) | "This is more than Reeve can keep (Rp100.000.000.000)", or "A quantity is at least 0,001". |
| Marking paid more than is open | "Only Rp150.000 is open." |
| Marking a payment that the list did not have | Accepted and shown as "paid outside the list". |
| A pay draft where the second computation differs | The draft is held, with both figures, and cannot be approved. It is shown as "Reeve cannot make these figures agree. Nothing was changed." |
| A person removed after the yes | The version stays; a new version is needed to change it. |
| The owner code is wrong five times | The same lock of five minutes as everywhere (T-PL-952). |
| Two windows or two copies open | The lock of the folder (T-PL-950): the second copy says so. |
| The clock jumps | A missed card is told, not made up late (as in T-PL-955). |
| The owner opens the month with nothing typed | "Nothing yet. Add a bill, a pay month, or what came in." |

## The data shapes (frozen when the first route is merged)

Money is a whole number of rupiah. A date is `YYYY-MM-DD`. Names live in the state and in the screens only; receipts hold codes (`S01` for a supplier, `K01` for a person), hashes and sums.

```json
{
  "id": "B004",
  "supplier": "Toko Makmur",
  "supplier_code": "S01",
  "number": "M-0412",
  "part": { "n": 1, "of": 1 },
  "bill_date": "2027-03-03",
  "due_date": "2027-03-17",
  "lines": [
    { "what": "Flour", "qty_milli": 4000, "unit": "sack", "unit_price": 350000, "line_total": 1400000, "written_total": 1400000 }
  ],
  "total": 1671000,
  "written_total": 1671000,
  "paid": [{ "date": "2027-03-17", "amount": 1671000 }],
  "open": 0,
  "state": "paid",
  "checks": [
    { "code": "price_up", "line": 0, "was": 310000, "now": 350000, "tenths_of_percent": 129, "words": "Flour is Rp40.000 more per sack than on bill M-0391 (Rp310.000), up 12,9%." }
  ],
  "note": ""
}
```

`state` is `held` (a check wants a look), `open`, `part_paid`, `paid` or `taken_back`. Every sentence in `words` comes in both languages according to `?lang=`.

```json
{
  "week_from": "2027-03-16",
  "week_to": "2027-03-22",
  "items": [
    { "bill": "B004", "supplier": "Toko Makmur", "open": 1671000, "due_date": "2027-03-17", "due_words": "in 1 day" },
    { "bill": "B005", "supplier": "Pak Joko", "open": 350000, "due_date": "2027-03-22", "due_words": "in 6 days" }
  ],
  "total": 2021000,
  "limit": null,
  "over_limit": null,
  "approved": false,
  "says": "Reeve pays nothing. You pay, and tell Reeve."
}
```

```json
{
  "month": "2027-03",
  "version": 1,
  "state": "draft",
  "people": [
    {
      "alias": "K02", "name": "Budi", "mode": "daily", "rate": 83333, "halves": 37,
      "base": 1541661,
      "lines": [{ "kind": "cut", "amount": 25000, "reason": "Left early on the 12th, agreed" }],
      "pay": 1516661, "advance_open": 0, "paid": false
    }
  ],
  "total_base": 4281661, "total_extra": 150000, "total_taken_off": 725000, "total_pay": 3706661,
  "check": { "agrees": true, "second_total": 3706661 }
}
```

```json
{
  "month": "2027-03",
  "came_in": { "people": 3000000, "typed": [{ "note": "Counter sales", "amount": 11350000 }], "total": 14350000 },
  "went_out": { "bills": 1937000, "pay": 3706661, "advances": 900000, "total": 6543661 },
  "left": 7806339,
  "open": { "bills": 460000, "bills_after": 7346339, "advances_owed": 200000, "pay_approved_not_paid": 0 },
  "says": "This is a list of what you told Reeve. It is not your books, not a tax figure and not advice."
}
```

An advance given: `{ "alias": "K01", "date": "2027-03-08", "amount": 300000, "reason": "Advance, taken in cash", "open": 0 }` (`open` is what has not been taken off a pay yet).

A slip: `{ "alias": "K02", "month": "2027-03", "lines": [{ "label": "Base", "amount": 1541661 }, { "label": "Cut: Left early on the 12th, agreed", "amount": -25000 }], "pay": 1516661, "says": "..." }`. It exists on one route that answers only on this computer and has no send.

## Routes

Under `/api/v1`, with the key, as in INC-4R. The types go in `crates/reeve-app/src/api.rs`, and a test reads every example file into them.

| Route | What it is for | Example |
|---|---|---|
| `GET /bills`, `POST /bills/read` | The list of bills; read a pasted text, change nothing, answer the lines, the checks and the questions | `bills.json`, `bill-read.json` |
| `POST /bills` | Add what was read (after the owner has seen it), also "add anyway" | `bill-add.json` |
| `POST /bills/{id}` | Mark paid (a part or all), take that back, add a note, take the bill off the list | `bill-paid.json` |
| `GET /bills/week`, `POST /bills/week/approve` | The week and the yes | `bills-week.json`, `bills-week-approve.json` |
| `GET /pay/{month}`, `POST /pay/{month}/person/{alias}` | The pay draft; days, rate, a line | `pay.json`, `pay-change.json` |
| `POST /pay/{month}/approve`, `POST /pay/{month}/paid/{alias}` | The yes; mark one person as paid | `pay-approve.json`, `pay-paid.json` |
| `GET /pay/{month}/slip/{alias}` | The slip for the owner | `slip.json` |
| `GET /month/{month}`, `POST /month/{month}/typed`, `POST /month/{month}/typed/{n}` | The month page; a typed line of money in; change or take away a typed line | `month.json`, `month-typed.json`, `month-typed-change.json` |

A refusal is the same `{"error": {"code", "message", "next_step"}}` as everywhere. Fields may be added later; none is renamed or removed.

## Waves

| Wave | What the owner can do at the end | Tasks |
|---|---|---|
| A: Supplier bills | Paste a bill, see what is wrong with it, see what is due this week, say yes, pay herself, mark paid, in parts too | T-CN-970, T-CN-971, T-CN-974, T-PL-970, T-DP-970, T-CT-970, T-UX-970, T-VF-970, T-VF-971 |
| B: Pay | From the R2 list to a pay draft that adds up, a second computation that agrees, the yes, slips on screen, mark paid, fix a pay in the next month | T-DP-971 to T-DP-974, T-PL-971, T-CT-971, T-UX-971, T-VF-972, T-VF-973 |
| C: The month | The month page, with advances and the month in which money counts, the whole story walked and attacked | T-CN-972, T-UX-972, T-VF-974, T-VF-975 |

Wave A is useful alone. Wave B needs the pay list of R2 and the owner code. Wave C needs both.

## Before a real customer

[AWAITING HANS: legal check] for every row, none is a number the program uses. Read on 25 December 2026 by desk research, not legal advice. A row marked "secondary" was not read in the text of the rule itself.

| Topic | What the sources say, in words | Source and what kind | Status |
|---|---|---|---|
| Minimum wage by province | The governor sets it every year, from 1 January. Since 17 December 2025 the rules are PP 49/2025, the second change of PP 36/2021. The figures for 2027 are not found yet. | Legal database of the labour ministry, `jdih.kemnaker.go.id/peraturan/detail/2802`; official | [AWAITING HANS: legal check] and [AWAITING DATA: 2027 figures] |
| Social insurance for work (BPJS Ketenagakerjaan) | Old age (JHT) is paid by the employer and the worker, pension (JP) too; accident (JKK) and death (JKM) by the employer. The page gives shares of the wage. | The agency's own page `bpjsketenagakerjaan.go.id/artikel/18913`; official page, not the rule text | [AWAITING HANS: legal check] |
| Health insurance (BPJS Kesehatan) | A share of the wage split between employer and worker, with an upper wage limit. Perpres 64/2020. The present figures are not checked. | Secondary | [AWAITING HANS: legal check] and [AWAITING DATA: present figures] |
| Overtime | PP 35/2021 sets an hourly rate from the monthly wage and a higher rate for the first and later hours. The article numbers differ between sources, and an older ministerial rule is listed as no longer valid. | Secondary | [AWAITING HANS: legal check] |
| Holiday bonus (THR) | Permenaker 6/2016, with a circular each year. Due before the feast, one month's wage after twelve months, a fine for late payment. | Secondary | [AWAITING HANS: legal check] |
| Income tax of the employee (PPh 21) | The monthly and daily rate tables (TER) of PMK 168/2023, with a true-up in December. | Pages of the tax office `pajak.go.id`; official pages | [AWAITING HANS: legal check] |
| Keeping records | Company records for ten years, from the law on company documents (UU 8/1997) and the tax general provisions law, as quoted by a tax publisher. | Secondary; related to RQ-037 | [AWAITING HANS: legal check]. INC-5 deletes no bill and no pay month, so it needs no number. |
| A deduction from pay for an advance | Whether a cap exists. | Not read | [AWAITING DATA: not researched] |
| Stamp duty on receipts and slips | Whether any applies. | Not read | [AWAITING DATA: not researched] |
| What a slip must contain | Whether any content is required. | Not read | [AWAITING DATA: not researched] |

Who confirms the list, and at what cost, is RQ-038 (T-RD-048). Until then the screens of pay say they do not check any of this, and no pay is said to be "correct" in law, only "adds up".

## Who builds what

The owner of each row is left open. This is the kind of work, not a person.

| Kind of work | Rows |
|---|---|
| The rules in `reeve-control` and their tests | T-CN-971, T-DP-972, T-CT-971 |
| Reading text, state, routes in `reeve-app` | T-CN-970, T-PL-970, T-PL-971, T-DP-970, T-DP-971, T-DP-973, T-DP-974 |
| Screens in `apps/owner/app` | T-UX-970 to T-UX-972 |
| Walks in a real browser window | T-VF-970, T-VF-972, T-VF-974 |
| Attacks and the second computation, by someone who did not write the rule | T-VF-971, T-VF-973, T-VF-975 |

Order inside a wave: types and examples, the rules with their tests, the state, the routes, the screens, the walk, the attack. Each PR is about 500 changed lines (`docs/runbooks/worker-checks.md`). A row that touches `apps/api`, `packages/` or `runtime/` is not planned here.

## If we had only one week

Keep, in this order: reading a bill (T-CN-970), the checks of a bill (T-CN-971), keeping bills (T-PL-970), the week list and "marked paid" with parts (T-DP-970), the bills screen (T-UX-970) and the attack on wave A (T-VF-971). That gives an owner something real: paste a bill, see what is wrong, see what to pay this week.

Leave out first: the month page (T-CN-972, T-UX-972), the correction line (T-DP-974), the optional week limit, a bill in two parts, the typed "came in" lines, the second-language walk, and everything about slips. Then the whole of wave B, whose arithmetic and legal weight need a calm week of their own.

## Questions for Hans

Two of the three questions of the first draft were decided by the orchestrator, as recommended:

- **Slips** are for the owner's eyes only in INC-5. BR-030 (an agent sends them after approval) comes back when each person has an address and a permission (T-PL-966) and the pay words are checked.
- **Bills** are typed or pasted text only. Reading a photo would use the AI budget of Rp100.000 a month (BR-023) and waits until a first real owner says what the bills look like.

One question is Hans's, because it is a cost:

1. **Legal check: who reads minimum wage, BPJS, overtime, THR and tax, and when?** RQ-038 has no answer yet. Until it does, no pay can be called correct in law, only "adds up". *Recommendation:* hire one adviser, once, before any real owner uses the pay draft. It does not hold INC-5 up, because the program uses no legal number (one test proves it). Cost: [AWAITING DATA: no quote yet]. If unanswered: practice only, no real pay.
