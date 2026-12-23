Independent audit of one reply, limit and card per customer (#310, T-DP-956). I wrote none of it. Each defect has a test that failed on the old code first.

**Fixed**
- **A customer's second question of the day got no answer, and nobody was told.** The message key was the customer and the day, so another question looked like a repeat of the first. The key now also holds the answer: another question gets its own reply, the same question again still gets one.
- **A message delivered again after midnight could be answered twice.** The day came from our clock. It now comes from the signed event.
- **A "no" from the owner holds for that answer.** The customer can still ask something else the same day.

**What changes in the limit:** #310 meant one reply per customer per day. It is now each answer once per customer per day, so the shop's own list of answers is the ceiling. Every message above the first would otherwise be silence nobody hears about.

**Safe because:** the owner's card for prices, the ten minute undo, the approved scope and its own message limit are unchanged. Mock only.

**Proven by:** 16 tests in `inbound_day.rs`, one of them with a restart at every point, and planted defects, PLANTED.

**Not covered:** replies are filed under a code made from the channel and the sender, not under the customer's name on file. A real connector needs that link before a reply can leave. No real channel is connected.

Changelog: A customer who asks two different things on one day gets an answer to both (T-DP-956).
