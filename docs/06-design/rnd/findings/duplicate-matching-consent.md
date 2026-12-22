# Duplicate matching, consent and erasure (T-RD-942, RQ-059, RQ-037)

Checked 2026-12-21, desk research only (KEP-20, INC-4). This is not legal advice and no legal statement below is a fact until a reviewer confirms it (`[AWAITING DATA: legal confirmation]`, T-RD-048, Hans). No customer data was used; examples are made up. Phone and email standards come from their own published sources; the law text itself could not be read (see section 3).

Plain words: Reeve may notice that two customer cards look like one person and ask the owner "same person?". It never merges by itself. The owner's yes is a recorded decision, and a customer's request to be forgotten has to reach both cards and any backup copy of the match.

## 1. Match rule (a suggestion for the owner)

What the sources say:

| Point | Evidence | Source |
|---|---|---|
| A phone number can be written many ways | When parsing, libphonenumber "usually" removes a country's national or trunk prefix, and the ITU rule is that the national significant number is at most fifteen digits. Indonesia's country code 62 is also a valid area code, which is an ambiguity. | [libphonenumber FAQ](https://github.com/google/libphonenumber/blob/master/FAQ.md) |
| The international numbering plan is current | ITU E.164 shows "In force". | ITU recommendation E.164, landing page on itu.int (address not written out here) |
| An email local part is limited | Up to 64 octets. Whether it is case sensitive is stated in RFC 5321, but the sentence was read only from a summary. | RFC 3696 (read); RFC 5321 `[AWAITING DATA: verbatim sentence]` |
| Matching has a trade-off | In record linkage a higher "match" threshold gives fewer false links but misses more true matches (Fellegi and Sunter, 1969). | Encyclopedia summary, secondary source |

Proposed rule (a suggestion, not a decision):

| Signal | Strength | Example (made up) |
|---|---|---|
| Same phone after cleaning (spaces and dashes removed, leading 0 turned into +62) | Strong | `0812 3456 7890` and `+62 812-3456-7890` |
| Same email after lowercasing | Strong | `K03@example.test` and `k03@example.test` |
| Same name only | Weak, never enough alone | Two customers called "Budi" |
| Same phone but different names | Show both, ask the owner | A shared family phone |

Rules that hold whatever the thresholds are:
1. Reeve only suggests; the owner decides each merge, and an undo keeps both original cards.
2. A name alone never produces a suggestion.
3. A suggestion shows why ("same phone number") in plain words, never a score.
4. The match uses the owner's own records only; no outside lookup.

`[AWAITING DECISION: Hans, match rule (which signals, and whether a shared phone is shown as a suggestion at all)]`

## 2. Consent record (what Reeve keeps)

A design that would satisfy a reviewer, still to be checked by one:

| Field | Why |
|---|---|
| Who agreed (customer card, pseudonym in tests) | Tie the consent to a person |
| What for (reminder, marketing, order updates) | Consent per purpose, not one blanket yes |
| When and how (message, form, in person), with the words shown | Proof the owner can show |
| Withdrawn when | Withdrawal must stop messages (see WhatsApp opt-out in [whatsapp-reply-window.md](whatsapp-reply-window.md)) |

This already matches the consent flow of F-DP-04 and BR-004. `[AWAITING DATA: legal confirmation that this record meets the Indonesian personal data law's consent rules]`.

## 3. What the law page could and could not be read

| Item | Status |
|---|---|
| Law number | UU 27/2022 on Personal Data Protection, enacted 2022-10-17, state gazette LN.2022/196, additional gazette TLN 6820, status "Berlaku" on the national regulation database. [peraturan.bpk.go.id](https://peraturan.bpk.go.id/Details/229798/uu-no-27-tahun-2022) |
| Court ruling | Constitutional Court decision 151/PUU-XXII/2024 changes "dan" to "dan/atau" in Article 53(1)(b) (the page's own note). |
| Articles on consent, withdrawal, erasure and timelines | `[AWAITING DATA: the PDF is scanned images and its text was not readable; article numbers must come from a reviewer or a text copy]` |
| Implementing regulation | `[AWAITING DATA: not checked]` |

## 4. Erasure meets retention

[retention.md](retention.md) records that tax and bookkeeping records may have to be kept for 10 years and other records for 5, with the article numbers it found. A customer's request to be forgotten therefore cannot always delete everything at once. Proposed way to hold both (design, to be confirmed):

1. A request to erase is recorded and acknowledged at once.
2. Data that no rule requires Reeve to keep is removed; data under a retention rule stays, marked "kept by law until <date>", and is hidden from marketing and reminders.
3. A merged card keeps a record of which cards were combined, so erasure reaches both.
4. The receipt records the event with codes and hashes only, not the customer's data.

`[AWAITING DATA: legal confirmation, T-RD-048]`

## 5. Next steps

- `[AWAITING DECISION: Hans, match rule]`
- `[AWAITING DATA: legal confirmation of consent record and erasure timing]`
- Test plan once decided: made-up pairs for each row of the table in section 1, including a shared phone and a name-only pair.
