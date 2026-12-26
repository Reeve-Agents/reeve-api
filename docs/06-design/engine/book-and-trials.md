# The book, promises and trials

System design for [one person, one whole digital business](../one-person-business.md): the parts, what they keep, the rules that code decides, and what happens when something goes wrong. Data flows are in [DFD-2.9 and DFD-2.10](../dfd/level-2.md), the card of a place in [places.md](../connectors/places.md). Written before any code; shapes are frozen in the first PR of each increment.

## Parts

| Part | Does | Lives in | Uses |
|---|---|---|---|
| Promises | Who owes what, parts, promised days, "not known" | `crates/reeve-app` (new `promises.rs`), rules in `crates/reeve-control` | `who_paid.rs`, `reach.rs`, `contact.rs`, channel by hand |
| Form reader | Opens a file safely and recognises its form | `crates/reeve-connectors` (new `forms/`) | `zip`, `quick-xml`; both are on this computer, nothing is downloaded |
| Cards | Reads, checks and plays the card of a place | `crates/reeve-connectors` (new `cards/`) | `pinning.rs`, `consent.rs`, `vault.rs` |
| Book | Money lines, costs, ad spend, profit with its mark | `crates/reeve-control` (new `book/`), files in `crates/reeve-app` | integer rupiah only |
| Trials | Reason, limit, wait, result, lesson | `crates/reeve-control` (new `trials/`) | the book, `schedule.rs` |
| Reserve and brake | Budget for outsiders, limits for changes | `crates/reeve-control` (new `reserve.rs`, `brake.rs`) | `spend_limit.rs` as the pattern |
| Desk | Order of decisions, what came in | `crates/reeve-app` (new `desk.rs`) | everything above, reading only |

The folder of the program and its rules stay as they are ([INC-4R plan](../delivery/INC-4R-plan.md)): one program at a time on one folder, receipts win over the state, an answer in both languages.

## Where the data is

| Data | Where | Why |
|---|---|---|
| Promises, jobs, seats, trials, lessons, state of places | `state.json`, like people and bills today | Small, changed often, must change together with a receipt |
| Money lines | One file for each import: `book/<hash>.jsonl`, never changed after it was written | 10,000 orders are about 60,000 lines; rewriting them at every press would be slow and easy to break |
| List of imports with days, rows, sums and hash | `state.json` | An import exists when it is in this list. The file is written, flushed, renamed and read back first, then the list, then the receipt. The list is saved with the note that a receipt is owed, so a program that ends in between writes it at the next look, and only once |
| Files of the owner | Stay where the owner put them. Reeve keeps the hash, not a copy | Buyers' data in the original is the owner's; Reeve must not multiply it |
| Proof of a job, versions of content | `files/` in the folder, by hash | The owner can open them without Reeve |
| Keys | The vault (F-PL-06), never in the folder | A copied folder must not open a shop |
| Limits of the brake | `limits.json`, written only by the route behind the owner code | The part that proposes has no way to write it |

A book file without an entry in the list is a rest of a stopped import: it is deleted at the next start, after its name was compared with the pattern above. The locked copy (KEP-35) takes `book/`, `files/` and `limits.json` along.

## Shapes

Amounts are whole rupiah. An amount is never negative; its kind says the direction. Every line names where it came from.

| Thing | Parts |
|---|---|
| **Promise** | id; person (code); for what (up to 80 characters); kind of source (service, trip, brand work, pre-order, rent, other); amount; day due; promised day; parts that came (amount, day, receipt); state |
| **Import** | the head of its file: form of the file, hash of the owner's file, **source** (id and version of the card), how its rows count (`rows` or `orders`), the day the file was made, how many lines |
| **Money line** | **kind**; amount; day it counts; day it was paid out; order number; thing; the name the file gives it (for the kinds "other"); **place**; origin (sheet and cell, or rule name with the cells it used). Its number is its place in the import; the source and the hash are in the head |
| **Thing** | id (made from its first name); names it has in each place; costs with the first day of each; when the owner did not know |
| **Ad spend** | place; first and last day; amount; by thing, or "spread"; from file or typed |
| **Trial** | id; what changes; old state; measured by which figure; limit; floor; days or cases needed; day of the answer; state; result; receipts |
| **Lesson** | one sentence; kind (measured, said, tried); source; since; asked again on; used in |
| **Job** | id; kind; text; person (code); price; day; "done" sentence; reserve key; state |
| **Reserve** | key; month; amount; state; receipt |
| **Seat** | trip; number; holder (code); held until; deposit; ticks |
| **Place** | card id and version; state; last good reading (day, rows, middle price); key ends on |

**Kinds of a money line:** `sale`, `deposit`, `refund`, `platform_fee`, `shipping`, `voucher`, `tax_withheld`, `ad`, `cost`, `other_in`, `other_out`, `difference`, `difference_more`. The last two are one thing in two directions: less was paid out than the lines say, or more; an amount is never negative, so one kind could not say both. Three repairs came out of the trial with six sources: place and source are two fields (Tokopedia arrives through TikTok Shop); an origin can be a rule with several inputs; a deposit is a kind of its own and becomes a sale only when the work was done.

## Rules in code

### Each row once (INC-11)

The shape is frozen in `crates/reeve-control/src/book/line.rs`, with one file each of a shop, a payout and a trip in `examples/`. A file of an import holds everything that was read, also what an earlier import holds. What counts is decided when the book is read, from the imports that are on the list and from nothing else:

| The card says | A row is the same as another when | What counts |
|---|---|---|
| `rows` (payout, bank statement): a row happened and does not change | source, place, order number, kind, thing, name, day and amount are equal | As often as in the import that has it most often. Two equal transfers on one day stay two; the second file adds none |
| `orders` (order file): an order is shown as it is now | source, place and order number are equal | All lines of the newest file that has the order. An order that was called off is a sale of Rp0 in the newer file |

So an overlapping period adds nothing, the order in which files are read does not matter, and an import that is taken out leaves the book as if it had never been read. Had the second file been stored without the rows of the first, taking out the first would have lost them.

Not solved by this rule: two different transfers of the same amount on one day, one in each of two files, look like one. The reader of a bank statement puts what tells its rows apart (a reference, or the balance after it) into the order number (T-CN-758). An order file and a payout file are two sources: which of them counts is decided by BR-034, below.

No field is for a person. What is about a buyer all the same goes out before anything is kept (`crates/reeve-control/src/book/buyers.rs`), and the result says how many it was, never what:

| Where | What | What happens |
|---|---|---|
| Name of a thing or of a sheet | A phone number, an email, a number built like an identity number | That piece is left out of the name |
| Nearly the whole column of order numbers (9 rows of 10), 20 or more different ones | Phone numbers, emails, words without a digit, or numbers built like identity numbers | The import is refused: it is the wrong column |
| The same with fewer | Phone or identity numbers | The owner is asked whether they are order numbers |
| Some rows of that column | A phone number, an email, words without a digit | The line stays without its order number |
| Some rows of that column | A number built like an identity number | It stays an order number |

An identity number has 16 digits with a province, a day (1 to 31, for women 41 to 71) and a month in their places. About two of a hundred numbers of 16 digits look like that by chance, so one number alone says nothing. A word without a digit beside an order number ("INV 001") may be a name and is dropped; the number stays.

### Rows into money lines, judged by the payout (T-DP-755)

One code for a shop, a web shop, a service, a trip, content and rent (`crates/reeve-control/src/book/lines.rs`). What a column means is data of the card: `Form` says for each column that it is the order, the thing, the day, the day it was paid out, the place, what became of the order, an amount of one kind, or an amount with a word beside it that says the kind.

| In the file | What happens |
|---|---|
| A column, a status, a place or a kind of row that the card does not know | The file is refused, with the name of the column and the cell |
| A deduction with a new name, in a file that writes what goes out with a minus | It is counted as `other_out` and keeps its name, so the sum is right and the owner sees what it is called. Without a sign nobody knows its way: refused |
| An amount against the way of its kind (a fee that was given back) | `other_in` or `other_out` with the name of its column |
| A formula without a result, an error of the sheet, a number of more than 15 digits | Refused, with what to do |
| A number that the sheet writes in a way Reeve does not know (`Cell.unsure`): it may be a day or a percent | Asked. Never money, a day or an order number before the owner has said what the column is |
| A day, a time or a percent where an order number or the name of a thing belongs (a sheet turns "3-4" into a day) | Refused, with what to do |
| Thousands of rupiah | Only when the card names the column in `in_thousands`; then `12,5` is Rp12.500. Never guessed |
| `1.500` as text, and the card does not say what the point is | Asked. `1.250,000` is refused always: the sign may be thousands or a part |
| Parts of a rupiah | Refused. Nothing is rounded |
| An order that was called off | In a file of orders a sale of Rp0, in the others no line |
| A deposit | A kind of its own, never in the sales |

**The shape of a form** (a part of the card of a place, T-CN-757). `Form::faults` says what is wrong with one before any file is read.

| Field | Holds |
|---|---|
| `source`, `version`, `once` | The card: its id, its version, and whether a file counts by `rows` or by `orders` |
| `place` | `{"fixed": "shopee"}`, or `{"column": {"name": "Channel", "words": {"Tokopedia": "tokopedia"}}}` |
| `columns` | Every column by its heading, with its use: `order`, `sum` (the number of a row that is a sum of many orders: such a form has no order, thing, status or pieces, and a row without the number is refused), `thing`, `variant` (the thing is "Totebag, Merah" then), `pieces`, `unit` (the price of one piece: pieces times it must be the sale of the row, or the file is refused by the cell, because the subtotal may be for one piece), `day`, `paid_out`, `place`, `nothing`, `paid` (what was paid out for the row), `{"status": {"Completed": "counts", "Canceled": "called_off"}}`, `{"money": {"kind": "platform_fee", "sign": "minus"}}`, or for a form with one amount in each row `{"amount": {"signed": true}}` with `{"what": {"charge": "sale"}}` |
| `days` | `day_first` or `month_first`, for days that are text. Left out: only real days and `2026-12-03` |
| `thousands` | `.` or `,`, for amounts that are text. Left out: asked |
| `in_thousands` | The columns that are in thousands of rupiah |
| `one_each` | `true` when every sale in the file is one job, one seat or one room. Without it and without a column of `pieces` the number is not known, never one |
| `bank` | `true` for a statement of an account (BR-034) |

**The payout is the judge** (`payout.rs`). What the lines of an order, or of a whole payout, come to is compared with what the file says was paid out. What is off is a line `difference` or `difference_more`, from the rule `payout_check` (one row) or `payout_total` (the whole), with the cells it was computed from. So the book always comes to the money that came, and one missing rupiah is found.

### What a thing costs (T-DP-756)

`crates/reeve-control/src/book/costs.rs` and `shares.rs`. A thing is a name in a place. The owner says what one piece costs and from which day; a later cost leaves the sales before it as they were.

| Question | Answer |
|---|---|
| Which money belongs to a thing? | A line that names it. The money of an order in a payout is shared out to the things that the order file has in it, by what each was sold for, in whole rupiah; what is left goes to the largest |
| What is asked? | Things without a cost, what sold most first: sales less refunds in the 30 days up to the last sale in the book. At most ten for each file that is read; an answer takes one of the ten |
| "I do not know" | Kept with its day, asked again after 30 days. Unknown is never Rp0, and a day before the first cost is unknown too |
| No cost of its own | A service, an hour of work. Another word than Rp0 |
| Two names, one thing | Only when the owner says so. The costs of the one it is joined to hold for both; taken apart, each has what it had |

### Ads (T-DP-757)

`crates/reeve-control/src/book/ads.rs`. A payout file shows at most the ads that were taken from the payout. What was paid from a bank or a card, only the owner knows.

| Question | Answer |
|---|---|
| When is a month known? | When every day of it that the files tell about is covered by an amount or by "no ads" |
| What does the amount hold? | Everything, what the payout took included. In the figure it takes the place of the lines of the payout, it is not added to them |
| The payout took more than was said, or something after "no ads" | "Before ads" again, and asked again |
| To which thing does it go? | By the sales of that place and month; what is left in whole rupiah goes to the thing that sold most |

### The file of a place, read as its card says (T-CN-757)

`crates/reeve-control/src/book/shop_file.rs` takes a sheet from `forms::sheet` and a card, and gives named rows to the one form of `lines.rs`. It adds nothing to the form:

| In the file | What happens |
|---|---|
| Rows above the headings (a title) | Skipped. The headings are the first row of the first 30 that names two or more known columns and half of its cells |
| A heading row again later (a page, a second table) | Taken: the columns are read from it from there on |
| A heading that the card does not know, also with all its cells empty | The file is refused with the name of the heading and its cell |
| A role that the form needs (the day, the order, an amount) and no heading has | Refused with the name of the first heading of that role |
| The same heading twice, a cell under no heading | Refused, by cell |
| A column of `drop` (a buyer) | Its cells are cut before any named cell exists; only the count of cut cells is kept |
| `150.000` in a csv file | Words, not 150: the card says what the dot is (`thousands`), or the owner is asked. A number cell of a workbook is a number |
| A cell whose style could not be read, used as an order number, a day or an amount | The form refuses it (`unsure`) until the owner has said what the column is |
| A heading in the other language of the file | An alias of the heading of the form; two aliases of one column in one file are the same column twice |
| A formula without a result, a sheet error, a long number | Refused by the form, with what to do |
| A sheet with cells and no heading row | Refused, by the name of the sheet, unless the card skips it |

Which card fits a file is decided by the headings alone (`recognise`): one card fits, several fit (the owner says), or none fits and the headings it does not know are named. Nothing is chosen by the position of a column or by likeness. Files of Shopee and of TikTok Shop with Tokopedia are read by their cards (`cards/shopee-*`, `cards/tiktok-*`); the headings of a card that no real file has shown are listed in the card as `unseen`.

### A file that fits no card: the plain sheet (T-CN-758, first PR)

A file that no card knows is no dead end. `plain_sheet.rs` gives back its headings (names only, never a cell), the owner says which column is the day, the amount, the thing, the order number, the pieces, the fee and what became of a row, and only those are read.

| Rule | How it holds | Test (`plain_sheet::`) |
|---|---|---|
| Only the chosen columns are read | Every other heading is a dropped heading of the reader before any cell is made; a cell under no heading is cut; both are counted in `cut` | `only_the_chosen_columns_are_read_and_every_other_one_is_cut_before_any_cell_exists`, `a_cell_under_no_heading_is_cut_and_a_file_with_no_rows_is_refused` |
| Phones, emails, addresses | A chosen column of words (thing, order, status) whose cell looks like one is refused with its heading, never its cell | `a_chosen_column_that_holds_phones_emails_or_addresses_is_refused_with_its_heading` |
| Day and amount forms | Asked once, with two examples of the file: "03/04/2026: 3 April or 4 March?", "1.500: one thousand five hundred, or one and a half?". What the file proves (a 13 in the day place, two points in a number) is not asked, and an answer against the proof is refused | the two tests on the order of day and month and the point in an amount |
| The choice is remembered | For exactly the same set of headings (`Remembered`, plain data to keep in the owner's settings). One more, one less or one renamed: asked again, and the new and the gone headings are named | `the_choice_is_remembered_for_the_same_headings_and_a_change_is_named` |
| Close to a card | `near` says which card shares most headings and which are new; the file is still read by the owner's choice only | `a_file_close_to_a_card_says_so_and_is_still_read_by_the_choice_only` |
| Money | In, out, both in two columns, or one column where a minus or brackets mean out; a fee becomes a platform fee. A row called off makes no line | `money_in_money_out_both_or_in_one_column_with_a_minus`, `a_status_column_has_its_words_and_a_word_nobody_said_is_asked` |

The library has no screen and keeps nothing: `columns` → `Choice` → `questions` → `read`, with `recall` and `Remembered::of` to look the choice up. Where a remembered choice is kept is for the app. Not covered: a sheet whose rows carry a buyer's name in a column the owner chose as the thing (only phones, emails and addresses are recognised, a bare name is not).

### A statement of a bank account (T-CN-758, second PR)

A statement is a file whose lines are money that came in or went out and whose text holds the name of whoever paid. Two cards (`mandiri-statement-file`, `bri-statement-file`, every heading unseen) and a plain sheet with `bank: Some(keep)` read it the same way: `Form::bank` is set, so the lines are other money in and out and the statement confirms and adds none (BR-034, `once::book` puts them in `bank`).

| Rule | How it holds | Test (`bank_statement::`) |
|---|---|---|
| Names in the text of a line are cut to the part the owner chose | `Keep::Nothing` (the default), `Keep::First(1 to 8)` or `Keep::Words(list)`, applied to the cell before it exists; a word with six digits or more and a word with `@` never stay, whatever is chosen; at most 60 characters; what was cut is counted. `common_words` gives the words that come at least twice in a column, so that the owner picks the kinds of transfer and not a name | `the_text_of_a_line_is_cut_to_the_part_the_owner_chose`, `a_second_description_column_is_cut_before_it_is_read` |
| Two statements that overlap count each line once | The balance after a line (or a reference) is the order of the line, so two equal transfers of one day stay two and the second file adds none. The order of the lines is kept out of the judging of order numbers | `two_statements_that_overlap_count_each_line_once` |
| The statement confirms and does not add | The head says `bank`; the lines are in `Book::bank`, in no sum | `the_statement_confirms_and_adds_nothing` |
| A statement in a plain sheet | `Choice.bank`; no fee, status or pieces; a reference with a mail is refused | `a_statement_in_a_plain_sheet_is_read_the_same_way` |

The part of the text that the owner chose is part of what the statements have in common: a statement read with another choice than an earlier one has other texts, and its lines count as other lines. Not covered: real statements (no heading has been seen), BCA, BNI, BSI and the other banks, pdf statements.

### The report of the ads of a place (T-CN-758, third PR)

`ad_report.rs` reads the ads report of a place by the owner's choice of columns (as for a plain sheet) and gives `AdReport { covers, spent }` for `ads.rs` (T-DP-757, agreed with its maker). It makes no line of the book and not `Kind::Ad`, which means "taken from the payout".

| Rule | How it holds | Test (`ad_report::`) |
|---|---|---|
| What was spent for which place and period | One `AdSpend {place, from, to, amount, thing, origin}` for each row with money above zero, whole rupiah | `one_row_a_day_gives_what_was_spent_and_no_period_nobody_stated` |
| The period only when the report states it | `covers` is the span of the rows when each row has a first and a last day, else `None`: a day with no row is Rp0 only if the report says it covers that day. Rows of Rp0 make no `AdSpend`, so `covers` is never longer than the truth | same, and `a_row_that_is_a_period_states_the_period_and_a_total_over_two_months_stays_one_row` |
| A total over two months is one row | Not split here; `ads.rs` refuses an amount over two months and asks the owner | same |
| Never a campaign | Only the chosen columns are read; a column of products is cleaned of buyers like `Line.thing`; a phone or an address there is refused with the heading | `only_a_product_column_gives_a_thing_and_a_buyer_in_it_is_refused` |
| Tax | Two spend columns that differ only by a word of tax are asked (`Question::Tax`) until the owner confirms which one was really paid | `spend_with_and_without_tax_is_asked_until_the_owner_says_which_was_paid` |
| Day and amount forms | Asked once with two examples, never guessed | `days_and_amounts_are_asked_once_with_two_examples_in_both_ways` |

Not covered: a period stated only in a title above the table; real ad reports of any place (no public page lists their headings, so there is no card); putting an `AdReport` into the `AdBook` (T-DP-757).

### Who gets a text (INC-10)

```text
open(promise)      = amount - sum(parts) > 0 and state is not disputed, given up or paid
may_ask(promise)   = open and today > due day and (no promised day or today > promised day)
may_text(person)   = the owner was asked "has it come in?" since the last change of day
                     and answered, and may_ask holds for at least one promise,
                     and no text opened in the last 3 days, unless the owner said "not sent" or "later",
                     and permission, no STOP, allowed hours,
                     and no receipt of money from them that is on no list (look_first)
```

One text holds everything of one person for which `may_ask` holds. What is not due yet, disputed, or promised for a later day is not in it. All of this is looked at again when the owner presses the button. The days a thing is open do not run while it is disputed. "Came in after a text" counts a part when its day is 0 to 14 days after the last text the owner called "sent", once for each part.

```mermaid
stateDiagram-v2
  [*] --> open
  open --> open: a part came, or a day was promised
  open --> paid: all of it came
  open --> disputed: the person says it is wrong
  disputed --> open: the owner says it is right
  disputed --> given_up
  open --> given_up: the owner lets it go
  paid --> open: taken back within ten minutes
  paid --> [*]
  given_up --> [*]
```

The state of a **text** is separate: ready, opened, sent, not sent, later, not known (channel by hand, T-CN-980).

### The book and the month page (BR-034)

The month page counts what the owner told Reeve; the book holds what files say. Today the page does not read the book. If it simply added the book, this would be counted twice:

| The same money | Known to Reeve already | Comes again in |
|---|---|---|
| A customer paid | A promise with a part that came, or a person marked as paid | A bank statement, as money in |
| The owner paid a supplier | A bill marked as paid | A bank statement, as money out |
| Pay and advances | A pay marked as paid, an advance given | A bank statement, as money out |
| Something the owner typed | A typed line, often "sales of the shop" | A payout file, a bank statement, or both |
| A payout of a shop | Sales and fees in a payout file | A bank statement, as one amount in |
| The sale itself | An order file | A payout file of the same shop |
| Ads paid from the bank | An ad report, or an amount typed for the period | A bank statement, as money out |
| A deposit | A deposit in a sheet of a trip | A promise of the same guest, or a bank statement |

**The rule, decided on 2026-12-26.** Points 1 to 4 and 6 to 9 are in code for the sources of the book (`crates/reeve-control/src/book/once.rs`: `book`, `book_with`, `payouts`, `seen_in_the_bank`); the route for the answers follows. The month page does not read the book yet; point 5 and the questions on the screen come with the row that joins the two.

1. **A bank statement confirms, it does not add.** Each of its lines is matched with one thing that is known: the same amount, the same direction, and a day from 0 to 3 days after it. One line confirms one thing, and one thing is confirmed once. A confirmed thing stays counted where it was, and says "seen in the bank".
2. **What matches nothing is a question, not a figure:** "Rp250.000 came in on 3 December. What is it?" Two candidates are a question too, unless everybody can be joined with nobody left over: two parts of Rp400.000 and two lines of Rp400.000 are both seen, whichever is whose. Until it is answered the page shows it on a line of its own, "in the bank, not explained", outside the sums.
3. **A payout is the bridge.** The bank line of a payout matches the sum of the payout file, and the sales and fees come from the file. The page counts a sale on the day it was paid out, because it counts money in the month in which it came in.
4. **One source for each kind and place.** Where a payout file and an order file tell about the same order, the payout file gives the money and the order file only what is not paid out yet.
5. **A typed line and a file for the same place and month never add up by themselves.** The owner is asked once whether the typed line was that shop's money; "yes" takes the typed line out of the sum.

6. **A sum of orders is no order.** A statement of TikTok Shop has one row for many orders and names none of them. In the form its number has the role `sum`, in a line it is `sum` and never `order`.

| In the book | Where the sum goes |
|---|---|
| The place has an order of the 60 days up to the sum | Sales, vouchers and refunds of the sum stand `beside`: the orders give them. Fees, shipping, tax, ads and what the sum gave count, on the day of the sum. What it took away under its own name counts and is asked about (`Ask::Refund`) |
| It has none | Everything counts. The revenue is sales of no thing, "without the details of the orders", and the month is provisional |
| Fees of the place with neither an order nor a thing | Over what was sold in that place and month, by sales. When nothing was sold in it, there is no figure: fees alone are no loss |

7. **Days without orders** (`Cover`). A file has orders from its first to its last order. In a month with a sum, the days up to its last sum that no file has are a note when they are 7 or fewer in a row, and otherwise make the month unknown. Days before the month make it provisional. All longer gaps of a place are one question (`Ask::Orders`): add the file, or "there were no orders on those days".
8. **A source without order numbers** (a plain sheet, the income file of Shopee) beside another source of the same place, with days within 60 days of each other, is held: the one that was read later is `aside`, in no sum, until the owner says whether it is the same money (`Ask::SameMoney`). The same money: the source that says when it was paid out counts, otherwise the one that was read first. Other money: both count. The same for a statement beside another payout of the same place (a file with fees or a day it was paid out): both know the fees, so both together would take them twice.
9. **The payout as the bank shows it** (`payouts`) has all lines of a sum, also those beside or aside. Two sums on one day are two payouts.

Three, sixty and seven days are starting values `[AWAITING DATA: bank days and payouts of the first real files]`. The case that led to points 6 to 9: an order of Rp500.000 and a statement with the same Rp500.000 less Rp25.000 fees came to Rp975.000 (found by the audit on 2026-12-26, no owner had used it).


### Profit and its mark (INC-11)

```text
left(thing, period)   = sales - refunds - fees - shipping - vouchers - tax withheld - ads - cost
payout check          = sum of all lines of a payout = paid out amount in the file, to the rupiah
```

| Mark | When |
|---|---|
| unknown | A cost is missing, or the payout check failed for an order in it |
| provisional | Something is not paid out yet, or can still be returned |
| sure | Paid out, every cost known, payout check equal |
| before ads (beside the mark) | No amount and no "no ads" for that place and period |

In code since 2026-12-26 (`crates/reeve-control/src/book/earned.rs`, T-DP-758). What the plan left open is decided like this:

| Question | Answer |
|---|---|
| To which month does an order belong? | To the month of its sale, with every fee and refund that comes later. A refund after the payout changes that month and is said in its notes |
| What else is in the sum? | A deduction with a name that nobody knows, and what the payout does not explain. A deposit is not: it is not earned yet |
| Which cost counts? | A cost in the same row of the file as the sale; otherwise the one the owner said for the day of the sale, times the pieces. Never both |
| "Can still be returned" | Taken as "not paid out yet": a marketplace pays out after its time for returns. The cost of something that came back stays counted, because no file says if it can be sold again |
| Money with no thing | A row of its own (`rest`). A sale in it is unknown, because its cost cannot be known |
| Who may use a figure to say keep, raise or stop? | Only what takes a `Settled`: known, and after ads. Only the rule makes one |

A sum has the worst mark of its parts. "Spread" ads are divided by sales in the period; the remaining rupiah go to the largest thing, so that the parts add up. Tax withheld is read from the file and never computed. Division happens last, in whole rupiah, half up.

### Reason, limit, answer (INC-12)

```text
reason     = at least 5 cases, and at least 3 of 4 in the same direction
no advice  = mark is "unknown", or "before ads", or a difference is open in the period
limit      = written as figure, direction, amount and day, with a receipt before the change
answer     = on the day only: reached, not reached, or not enough (fewer cases than written)
not comparable = another change of the same thing, a sale day, or an import taken out
```

The rule of 5 and 3 of 4 gave at most 0.4% false proposals in the trial; the first rule (5 cases and a middle difference of one day) gave 6.8% and was thrown away. Comparing two pictures needs a number of visitors that is fixed before; watching every day and stopping at a win made 15 of 100 wins false.

**Going back.** In INC-12 nothing goes back by itself: when the limit was not reached, Reeve asks, and asks again the next day. From INC-14 on the yes has one more choice: "if it does not reach the limit, put the old value back on the day". Then the way back is a part of what the owner approved: it is written in the same receipt as the limit, goes through the brake like every change, and is held when the place shows another value than the trial left there. Without that choice Reeve asks as before.

### Order on the desk

1. Money that is not in yet: one line, whoever owes it.
2. "Did you send it?": one line for all texts that were opened and not answered, for three days.
3. What ends today, the earliest first: questions to the owner, bills, seats, jobs, promised days, keys of places.
4. What ends on a later day.
5. A fault that costs sales.
6. A result of a trial.
7. One proposal.

There are three places. 1, 2 and the first of 3 have one each when they are there; what is free goes to the next ones in the order. So what ends first today is always on the desk. The number under it says "can wait" only when nothing behind it ends today.

Equal things are ordered by day and then by id, so that the same data always gives the same desk.

### Reserve (INC-15)

```text
left(month) = budget - sum(reserved, spent, not known)
text left   = opened, sent or not known
reserve     = same key: the reserve that exists; left < price: refused; else written before any text
free        = answer "no", or the day passed and the text was never opened
```

All changes of the reserve go through one writer. "Not known" stays counted until the owner answers.

### Brake (INC-14)

| Question | No when |
|---|---|
| May this place be changed? | State is not "may change", terms older than 90 days, or paused |
| Was exactly this approved? | Hash of place, thing, old and new value differs from the yes |
| Inside the limits? | Below the lowest price (at the start: cost plus fees), a step above 20%, more than 10 changes a day |
| Is the lowest price known? | The cost is unknown: no price change at all |
| Does the place still show the old value? | Something else is shown now |
| Is the way back written down? | The receipt with the old value is not there |

The numbers 20% and 10 are starting values the owner can change with the owner code.

## When something goes wrong

| What | What Reeve does |
|---|---|
| Stopped while reading a file | The import does not exist; the file can be read again |
| Stopped after a text was opened | "Not known", asked once |
| Stopped while a key is renewed | "Allow again" card; never silence |
| Stopped during a change in a place | Reads the place first, then says what it found |
| Two programs on one folder | The second one does not start (already so) |
| The clock jumps back | No text, no answer of a trial, no new month for a budget until time passed the last receipt |
| Disk full | The step is refused in words; nothing half written is counted |
| A file of the book is missing or changed | No figures from the book at all, and the owner is told which file to take out and read again. A sum over the others would look right and be wrong |
| An import is taken out | Profit is computed again; trials that used it are "not comparable" |
| A restore from the locked copy | Nothing leaves, no place is read and no change is made until the owner says which Reeve is the right one (KEP-35) |

## Sizes and speed

| What | Limit | Reason |
|---|---|---|
| Rows in one file | 100,000 | Above it: "take a shorter period" |
| File unpacked | 200 MB | A small file can unpack to a very large one |
| Reading 10,000 orders | 5 seconds; the trial needed 4.1 for 13,119 rows in Python. Measured: 13,000 rows in 22 ms (release) and 230 ms (debug); 100,000 rows in 0.17 s; 2,900,000 cells in 0.8 s | The owner waits for it |
| Open promises | 2,000 | One person's business |
| Places | 20 | Same |
| Cells with something in them | 3,000,000 | Each cell costs memory in Reeve whatever the file says (below) |
| Memory while reading | 12 MB for 13,000 rows of 6 cells; 50 MB for 100,000 rows of 6 cells; 211 MB at 2,900,000 cells (measured 2026-12-26) | Small computers |
| The file of an import | 60,000 lines are 10.5 MB; keeping them took 0.4 seconds and reading the book 0.3, in a build without optimisation on the Mac of 2026-12-26 | It is read each time the book is asked for |

## What a model may do

Only words: a shorter text, a kinder sentence, another title. It never decides who gets a text, what a figure is, whether a trial worked, or what a card allows. Names are replaced before (BR-014), the text passes the Validator (BR-012), and everything works without a model.

## Technology that was checked

| Need | On this computer already | Not there, and what we do |
|---|---|---|
| Open xlsx | `zip` 9.4 (MIT), `quick-xml` 0.41 (MIT), `flate2` with its Rust backend: built together without internet on 2026-12-25 | `calamine` is not there: the small reader of the trial is written in Rust. `zip` with its usual options does not build here; only `deflate-flate2` plus `flate2/rust_backend` does |
| Sign calls to TikTok Shop and Shopee | `hmac`, `sha2` | none |
| Call an interface | `ureq`, `reqwest` | The call stays behind the vault and the list of addresses |
| A database | none (`rusqlite` is not there) | Not needed: files as above. If one import a day for years becomes slow, months are joined into one file |

These libraries are accepted for INC-11 with exactly these options (orchestrator under KEP-24, 2026-12-25); their licences and known faults are checked in the PR that adds them. A download or a cost is a question for Hans.

### Checked in the first PR of T-CN-756 (2026-12-26)

`crates/reeve-connectors/Cargo.toml` holds exactly `zip = { version = "9.4", default-features = false, features = ["deflate-flate2"] }`, `flate2 = { version = "1", default-features = false, features = ["rust_backend"] }` and `quick-xml = "0.41"`. `cargo check`, `clippy` and the test `sheet` run with `--offline --locked`. Nine packages are new in `Cargo.lock`:

| Package | Version | Licence | Why it is there |
|---|---|---|---|
| `zip` | 9.4.1 | MIT | Lists and unpacks the parts of a workbook |
| `quick-xml` | 0.41.0 | MIT | Reads the xml of a part, event by event |
| `flate2` | 1.1.11 | MIT OR Apache-2.0 | Unpacks deflate, with the Rust backend |
| `miniz_oxide` | 0.9.1 | MIT OR Zlib OR Apache-2.0 | The Rust backend of `flate2` |
| `adler2` | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | Checksum for `miniz_oxide` |
| `simd-adler32` | 0.3.10 | MIT | Checksum for `miniz_oxide` |
| `typed-path` | 0.13.0 | MIT OR Apache-2.0 | Names of parts, for `zip` |
| `nix` | 0.31.3 | MIT | Only built on macOS and the BSDs, for `zip` |
| `cfg_aliases` | 0.2.2 | MIT | Build helper of `nix` |

All other packages these need (`crc32fast`, `memchr`, `indexmap`, `libc`, `getrandom`) were in the lock file already. No C library, no password code (`aes`, `hmac`, `pbkdf2`, `sha1` are not built), no `zopfli`, no `bzip2`, no `lzma`: a workbook that uses them is "damaged" for Reeve, and a file with a password is refused in words.

`cargo audit --no-fetch` with the advisory database of 2026-12-24 (1,691 advisories, in `~/.cargo/advisory-db`): no advisory and no warning on any of these nine packages or on the five that were there. The workspace had 48 vulnerabilities and 4 warnings before the PR and has the same ones after it (`wasmtime`, `wasmtime-wasi`, `curve25519-dalek`, `crypto-bigint`, and four unmaintained packages): none comes from this PR. `[AWAITING HANS: legal check]` is not needed: all licences are permissive.

What `zip` 9.4 does that a reader must know: `name()` of a part gives a result (a name that is not valid is an error), a size in the list of parts is a claim of the file, and the list is read from the end of the file, so a file that is cut has none.

### Measured with the reader (second PR of T-CN-756, 2026-12-26)

`cargo run --release -p reeve-connectors --example sheet_measure` makes a workbook of invented orders and reads it; `/usr/bin/time -l` gives the largest memory (Apple M5, release build, the whole file in memory as bytes, one run after another, three runs each, within 2% of each other).

| File | Packed | Unpacked | Time | Largest memory |
|---|---|---|---|---|
| 13,000 rows of 6 cells | 0.39 MB | 3.0 MB | 22 ms | 12 MB |
| 100,000 rows of 6 cells | 3.0 MB | 24 MB | 166 ms | 50 MB |
| 100,000 rows of 29 cells, 900,000 shared texts (the heaviest the limits allow) | 13.6 MB | 138 MB | 0.8 s | 211 MB |
| 100,000 rows of 31 cells | 14.3 MB | | refused: too many cells | |

The same 13,000 rows in the debug build of the test: 230 ms. The 300 MB file of the acceptance test (under 2 MB packed) and the file of 100,001 rows are built and refused in about half a second together, so they run everywhere.

How the reader keeps to this: every part is unpacked through a counter that stops at 200 MB in all parts together, or at 1,000 times the packed size; sheets are read row by row and never held as xml; only the rows with a cell in them are kept; a size or a range that the file claims is never used to make room. Two parts with one name, a list of parts that does not match its end, a checksum that is wrong, an entity that the file made up, a row that goes back, a cell on the wrong row: each is refused in its own words.

### What a cell is (third PR of T-CN-756, 2026-12-26)

A cell keeps the text of the file, and says what it is beside it (`CellKind`). Nothing is made up from the words of a text: a text that looks like a number or a day stays a text.

| Kind | When | Text of the cell | Beside it |
|---|---|---|---|
| text | words, shared or inside the cell, rich text in pieces, a formula's text result; also digits that are an identifier (`081234567890`) | the text | |
| number | a number whose digits before the point are 15 or fewer | the digits of the file | |
| long number | more than 15 digits before the point (`5.760123456789012e+17`): the last digits are lost in the file | the digits of the file | |
| day / day with time / time | a number with a format that shows a day or a time, in the calendar of 1900 or of 1904 | the number of the file | `2026-12-26`, `2026-12-26 10:20` (seconds only when there are some), `10:20` |
| percent | a number with a percent format | the number of the file (`0.1`) | `10%`, made by moving the point, never by arithmetic |
| yes or no | `t="b"` | `1` or `0` | the answer |
| error of the sheet | `t="e"` | `#REF!`, `#N/A` | |
| formula | a formula with no result in the file (the sum is missing, not empty) | the formula | |

A mark `unsure` stands on a number whose style could not be read: a format that no program knows, hours past 24 (`[h]:mm`), a style that is not in the list or not in the file, a serial number that is not a day. It stays a number. A styles part that is broken, declares entities, or holds more than 65,536 styles or 10,000 formats is refused (`Damaged`, `TooMuchInside`). The false 29 February of 1900 is serial 60, shown as that day; a number that is below 1, negative, or past the year 9999 is not a day.

The format is read by what is outside quotes, brackets, `\x`, `_x` and `*x`: `"Rp"#,##0` and `0.0"m"` are numbers whatever letters are inside. A format counts a day when it has a `y`, a `d` or a month `m`, and a time when it has an `h`, an `s`, or an `m` after an `h` or before an `s`. A formula with a result is the result (`<f>` is ignored); a formula whose result is the empty text is an empty cell.

Sheets say how they are: `shown` (visible, hidden, very hidden), `kind` (cells, a chart sheet, other), merged ranges as written, hidden columns, and each row says if it is hidden. All of them are read.

A csv has the same kinds from the form of the value alone: number, long number, percent (`10%`), yes or no (`TRUE`, `false`), error (`#N/A`), formula (`=...`); a day, a number with a comma or two dots, and a number with a zero in front stay text (which part is the month, and which sign is the point, is asked later, once).

Programs. Files were built by hand in the tests from what these write: Excel (shared texts, rich text with the sound of the words, `spans`, cells with a style and no value, shared formulas, hidden and very hidden sheets, a chart sheet), LibreOffice (flags as `true` and `false`, `TRUE()` with its result, errors with their formula, `E+017`, merged cells, own formats with backslashes), openpyxl (inline texts, `t="n"` on every number, formulas with an empty `<v>`), Google Sheets and SheetJS (`t="d"` with a `Z`, formats with backslashes), XlsxWriter (a formula that nobody calculated has the result 0, which cannot be told from a result) and Apache POI (a formula with no `<v>`). Really run on this computer: **openpyxl 3.1.5** (wrote the files) and **LibreOffice** (`soffice --convert-to xlsx` on them), whose files were read with `sheet_measure kinds`. **Not tried with a real program: Microsoft Excel, Google Sheets, Numbers, WPS, XlsxWriter, Apache POI and SheetJS.** A file of any of them that reads wrong is a defect to be reported with the file.

