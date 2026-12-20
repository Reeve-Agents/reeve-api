# RQ-046: Blocked reminder threshold

Replay 50 synthetic reminders in ten independent recipe-version groups of five using `npx tsx docs/06-design/rnd/fixtures/replay.ts`. A planted incorrect amount is the only defect; the real validator checks it against a fixed authorised amount. For this experiment only, a group is labelled as needing review when it has at least two planted bad drafts. A false alarm is a flagged group below that label; a miss is a group meeting that label without a flag. Group sizes and labels are invented, not production incident data.

| Blocked count per recipe version | False alarms, 10 groups | Misses, 10 groups |
|---|---:|---:|
| 1 | 2 | 0 |
| 2 | 0 | 0 |
| 3 | 0 | 3 |

**Provisional proposal:** flag at two blocked messages per recipe version. The zero-error result is circular because the synthetic review label itself uses two planted defects; it does not establish a real-world optimum, fairness, user burden, or a safe automatic action. Individual invalid drafts stay blocked regardless of this flag. Count must be atomic per exact version and replay-safe; a flag is for review and does not authorise sending. [AWAITING DATA: owner review and broader, independently labelled cases, including validator misses, volume and time-window analysis.] The count has no expiry window in this proposal; decide that before implementation.
