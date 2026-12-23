Independent audit of the quote send (#300, T-DP-947) and the mock booking form (#303, T-CN-950). I wrote neither. Each defect has a test that failed on the old code first.

**Fixed**
- **A form that came in a burst was lost (T-CN-950).** Above the source's limit the entry waited in line, but nothing ever took it out, and the same form sent again was dropped as a repeat. `FormBooking::release` now takes the waiting entries, and one whose step failed goes back in line.
- **After a restart a new customer got the name of an older one (customer record).** Names start at K01 again, but a STOP, an owner's no and a sent message are kept under that name. So a STOP from one person would silence another, and a START from one would open contact with the other. A name is now never given twice, for forms, leads and imports, and an entry that was cut off keeps the name it had.
- **A time the customer moved away from could not be asked again (T-CN-950).** The form was dropped as a repeat and nobody was told.
- **A quote could arrive after its last moment (T-DP-947).** The message waits ten minutes, but the date was checked at the yes only. The quote must now still be good when the wait is over.

**Safe because:** the owner's yes, the ten minute undo and the approved scope are the same. The new receipts hold a hash of the event id and the last name an import gave, never a real name, phone, email or text. Mock only.

**Proven by:** new tests in `form_booking.rs`, `quote_send.rs` and `customer_record.rs`, with a failed write at each step followed by a restart, and planted defects, PLANTED.

**Not covered:** a second form for the same time with another answer about messages is dropped as a repeat. A quote held longer than ten minutes, for example by a pause, is not checked again when it leaves.

Changelog: A booking form that waits out a burst is booked, a customer's name is never given to someone else after a restart, and a quote is not sent when it ends during the undo time (T-CN-950, T-DP-947).
