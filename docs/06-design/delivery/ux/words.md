# One word for one thing (T-UX-602)

For whoever writes a sentence that an owner reads: the screens (`apps/owner/app/words.js`) and the program (`crates/reeve-app/src`). The same thing gets the same word in both places. Indonesian is written with the same care as English: both carry the same meaning.

## Words

| We mean | English | Indonesian | Not |
|---|---|---|---|
| What reaches a person, before and after it goes | message | pesan | text, teks |
| The words somebody writes or pastes into a box | text, your words | teks, kata-kata Anda | message |
| The owner's "go ahead" | your yes | persetujuan Anda | approval, confirmation |
| A card that waits for the owner | decision | keputusan | request, ticket |
| Money somebody owes and has not paid | not in yet | belum masuk | debt, outstanding |
| Writing down something that happened | write down | catat | log, record, register |
| Putting a new thing on a list | add | tambah | create |
| Changing something that was written | change | ubah | edit, correct, betulkan |
| Taking a thing off a list | remove, take off the list | hapus, keluarkan dari daftar | delete, take away, drop |
| Money the business did not get and stops asking for | let it go | relakan | write off |
| Everybody the business pays or is paid by | people | orang | contacts, users |
| A supplier's paper with a sum to pay | bill | tagihan | invoice |
| What a person earns for a month | pay | gaji | salary, payroll |
| Money given before pay | money given before pay | kasbon | advance payment |
| Proof of what Reeve did | receipt | bukti | log, ledger |
| The copy kept in case the computer is lost | safe copy | salinan aman | backup |
| A sheet file of the owner that Reeve reads | file | file | berkas, document, dokumen |
| The money lines Reeve keeps from files | the book | buku | database, records |
| Trying without anything leaving | practice | latihan | demo, test mode, sandbox |
| Stopping all that goes out | pause | jeda | disable |
| The owner's secret digits | owner code | kode pemilik | password, PIN, passkey |

## Screens

Desk (Meja), Today (Hari ini), Decisions (Keputusan), Not in yet (Belum masuk), then More (Lainnya) in the order of an owner's day, money first and settings last: Bills (Tagihan), Pay (Gaji), Month (Bulan), A file (File), People (Orang), Lists (Daftar), Chat (Obrolan), Page (Halaman), Receipts (Bukti), Safe copy (Salinan aman), Lock (Kunci).

## Rules

1. A screen with nothing on it says what to do next.
2. A "no" says how to go on, and is brought into the window if it is outside it.
3. A date is written in words ("Saturday 26 December"), never as numbers. The browser's own date box is the one exception.
4. A name in `words.js` is written once in each language. A test fails when it is written twice (`apps/owner/test/app-language.test.ts`).
