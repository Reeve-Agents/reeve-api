# RQ-023: Request limits for public endpoints

Measured 2026-12-21 by spike T-RD-032. **Recommendation:** answer D-33 with a per address limit on every route that needs no login, with the values in the table below. Today nothing stops one visitor from sending thousands of calls a second. On a laptop, one address pushed 1500 login e-mail requests through in 0.18 seconds and used up the shared daily Ask model budget (50 calls) in 0.03 seconds, after which every other visitor got the plain "no answer" reply. With the proposed limits, 100 calls in 10 seconds from one address ended in 3 to 21 accepted calls and the rest refused, while an ordinary visitor was never refused. This is a local measurement on one machine with no network in between. The cap values are a proposal and stay `[AWAITING DECISION: cap values]` until Hans answers D-33 (T-RD-033).

## In plain words

- A visitor who opens a shared report, checks a few decisions and asks two questions makes about 7 calls. That is nowhere near any limit proposed here (7 of 7 accepted).
- A script is different: it can make thousands of calls a second. Three things get expensive when it does: the e-mail sign-in (each call asks the e-mail service to send a message), Ask (each answer is written into the proof chain and slows the status page for everyone), and the shared Ask model budget.
- A limit per address stops the script and leaves everyone else alone: one address flooded the report route with 500 calls (20 accepted), and a second address calling at the same time was accepted 5 of 5.
- One weak spot: many people behind one address (an office, a school, a mobile carrier) share one limit. 30 people each opening a shared report and asking one question from one address had 10 of the 30 report opens and 27 of the 30 questions refused. Section "What the limits cost real visitors" shows the trade.

## What was tested

- The real `createAccountsApp` (`apps/api/src/accounts.ts`) with the real public Meko app (`createMekoApp`, `apps/api/src/meko.ts:39`), served on `127.0.0.1` only, over the fake Meko from `@reeve/meko`, a temporary folder and a temporary ledger. No hosted service, no production database and no real e-mail service were touched. A small local stub stands in for the e-mail service and only counts calls.
- Data: 12 synthetic bills over 5 days (about 60 rent or bill decisions), one owner exception and one share link. The routes behave the same for an invoice, a subscription notice or a marketing post, because the limit looks at the route and the address, not at what the decision is about.
- Load driver: a small node script (`docs/06-design/rnd/fixtures/request-limits/load.ts`), 16 callers at a time, 1500 calls per route. autocannon and k6 are not installed in the repo, and a script keeps the run free and reproducible.
- The limiter is a prototype that lives only in the fixtures (`limiter.ts`). Nothing in `apps/api` changed. It keeps a list of call times per address and route class (sliding window).
- Speeds vary between runs by about 10 to 40 percent on a laptop; read them as sizes (hundreds, thousands, tens of thousands per second), not as exact values.

## Public routes and what one address can do today

All routes below need no login. Speed is one address, no limit, 16 callers at a time, 1500 calls per route, loopback (no network delay). Source: `fixtures/request-limits/results.json`.

| Route | Calls per second | Median / p95 time (ms) | Why it matters |
|---|---|---|---|
| `GET /api/health` | 13809 | 0.7 / 2.4 | Cheap. Monitoring tools call it. |
| `GET /api/meko/public/status` | 3519 | 2.3 / 8.1 | Checks the whole proof chain on every call (`apps/api/src/meko.ts:45`), so its cost grows with the chain (see Ask below). |
| `GET /api/meko/public/decisions` | 13426 | 0.8 / 3.4 | List of decisions. |
| `GET /api/meko/public/decisions/:receipt` | 3382 | 4.0 / 8.6 | One decision plus its chain check. |
| `GET /api/meko/public/decisions/:receipt/verify` | 5668 | 2.4 / 5.0 | Chain check. |
| `GET /api/meko/public/report` | 2667 | 5.2 / 10.8 | Report data. |
| `GET /api/meko/public/report.html` | 2286 | 5.9 / 12.7 | Report page. |
| `GET /api/meko/public/shared/:token` | 2001 | 6.7 / 14.4 | Share link. Slowest read route. Also open to guessing tokens (see next section). |
| `POST /api/auth/passkey/login/options` | 18754 | 0.7 / 2.4 | Stores a challenge in memory on every call (`apps/api/src/accounts.ts:205`). |
| `POST /api/auth/passkey/register/options` | 19920 | 0.6 / 2.4 | Same (`apps/api/src/accounts.ts:177`). |
| `POST /api/auth/email/start` | 8214 | 1.4 / 4.4 | Each call asks the e-mail service to send a message (`apps/api/src/accounts.ts:236`). 1500 calls reached the stub 1500 times. |
| `POST /api/meko/public/ask` | 746 (writes) | 6.8 / 34.2 | Writes one decision per answer into the proof chain. Off unless `REEVE_MEKO_PUBLIC_ASK` is `on` (`apps/api/src/server.ts:68`). |

Not covered: routes behind a login or a secret (owner screens, `/api/meko/tick`, `/bills/`, `/journal/`, webhooks). Each webhook proves itself by signature or secret and is a separate question.

## Four problems

1. **No per address limit exists.** `apps/api` has no limiter. The only cap is the Ask model budget (`ASK_DAILY_CAP = { chat: 200, public: 50 }`, `apps/api/src/ask-llm.ts:9`), and that cap is shared by everyone.
2. **One address can use the whole public Ask budget.** 60 open questions from one address used all 50 model calls in 0.03 seconds (first answer: written by the model; after that: no model answers). Three other addresses asking afterwards all got the plain "no answer" reply (3 of 3).
3. **Every Ask grows the proof chain and slows the status page.** One answer adds 474 bytes to the chain file (962237 bytes after 2000 asks, from 13281). The status page checks the whole chain on each call: median 0.7 ms before, 17.4 ms after 1000 asks, 34.0 ms after 2000. The status page is the one a monitor or a judge opens. The chain never shrinks, so a script that asks all day makes it slower for good until a fix lets status read a saved result instead of re-checking.
4. **Sign-in challenges pile up in memory.** The two maps `registrations` and `logins` are cleared only when someone finishes the sign-in step (`apps/api/src/accounts.ts:137,184,212`); the 5 minute time limit is checked only on lookup. 300000 unauthenticated calls to `login/options` raised the used memory from 32 MiB to 69 MiB (about 129 bytes per call, after a forced cleanup). At that rate 1 million calls cost about 120 MiB. This is slow, not instant, but it never goes down on its own.

Also for D-33: the share link route returns 404 for a revoked or wrong token. Without a limit, a script can try tokens at about 2000 per second. The token length and guessing odds were not checked in this spike; a limit is cheap insurance either way.

## Proposed limits per address

Values are per address and per route class, counted in a sliding window. "Class" groups routes with the same cost. Each row can have several windows; a call is refused if any window is full. A refused call gets HTTP 429 with a `retry-after` header and a plain sentence ("Terlalu sering. Coba lagi sebentar lagi.").

| Class | Routes | Proposed limit | Reason from the measurements |
|---|---|---|---|
| Health | `GET /api/health` | 30 per 10 s | A monitor polls about once every 10 to 60 seconds (assumption, not measured). The route is cheap (13809 per second), so the limit only stops floods. |
| Read | `GET /api/meko/public/status`, `/decisions`, `/report`, `/report.html`, `/shared/:token` | 20 per 10 s, 60 per minute | A page open makes 2 to 4 of these calls. The slowest (`/shared`, about 2000 per second) and the status page (grows with the chain) need a ceiling. |
| Verify | `GET /api/meko/public/decisions/:receipt` and `/verify` | 10 per 10 s, 30 per minute | Each call checks a chain. A person checks a handful of decisions at a time. |
| Ask | `POST /api/meko/public/ask` | 3 per 10 s, 6 per minute, 30 per day | Each answer adds 474 bytes to the chain and may spend a model call. 30 a day per address means one address can no longer use the daily model budget of 50 alone; two addresses still can. |
| Passkey sign-in | `POST /api/auth/passkey/*` | 10 per minute, 60 per hour | A real sign-in makes 2 calls. 10 a minute allows retries; 60 an hour caps memory growth at about 8 KB per address and hour. |
| E-mail sign-in | `POST /api/auth/email/*` | 3 per 10 minutes, 10 per day | Each accepted call is one e-mail asked from the e-mail service (1500 in 0.18 s without a limit). A person asks for a link once or twice. |

`[AWAITING DECISION: cap values]` Hans decides these in D-33 (T-RD-033). Option for him: keep Ask at 30 a day, or lower it to 10 a day while the model budget is 50 a day.

## Result of T-VF-104 test: 100 calls in 10 seconds from one address

One call every 100 ms for 10 seconds (100 calls) with the proposed limits on. Calls are spread over five addresses, one address per route, so the routes do not share counters.

| Route | Accepted | Refused (429) | What reached behind it |
|---|---|---|---|
| `GET /api/meko/public/shared/:token` | 21 | 79 | Read class: 20 per 10 s |
| `POST /api/meko/public/ask` | 4 | 96 | 4 new decisions in the chain instead of 100 |
| `GET /api/meko/public/decisions/:receipt/verify` | 12 | 88 | Verify class: 10 per 10 s plus 2 after the window moved |
| `POST /api/auth/email/start` | 3 | 97 | The e-mail stub received 3 calls, not 100 |
| `POST /api/auth/passkey/login/options` | 10 | 90 | Passkey class: 10 per minute |

Pass for the T-VF-104 test: 100 calls in 10 seconds to an Ask or share route end in refusals after the cap (96 of 100 and 79 of 100). The cap values themselves stay open.

## What the limits cost real visitors

| Case | Result | Reading |
|---|---|---|
| Ordinary visitor: open shared report, status, list, 1 decision, verify, 2 questions | 7 of 7 accepted | No effect. |
| One address floods the report route with 500 calls (16 callers at a time) | 20 accepted, 480 refused | Stopped. |
| A second address at the same time | 5 of 5 accepted | Other visitors are not affected. |
| 30 people behind one address, each opens a shared report and asks 1 question | Reports: 20 accepted, 10 refused. Questions: 3 accepted, 27 refused | A shared address hurts. See options below. |
| Header `x-forwarded-for` rotated on every call, proxy header not trusted | 3 accepted, 37 refused (40 calls) | Spoofing the header does not help when the server uses the real connection address. |

The shared address problem has three ways out, all for D-33: (A) accept it, because Ask is small today; (B) raise the Ask window to 10 per minute and keep 30 per day; (C) count a signed-in or share-link holder by token instead of by address. Recommendation: A for now and re-measure when public Ask goes live with real traffic. `[AWAITING DATA: real visitor counts per address]`.

## What was not measured

- Real traffic. All numbers are synthetic loopback calls from one machine. No network delay, no real browsers, no slow clients.
- The client address behind the hosted proxy. A limiter must read the address the proxy sets, and trust it only when the call came from the proxy; otherwise a visitor can fake it. The test harness trusts the header on purpose only to play many addresses on one machine (`TRUST_XFF=1`), and the run with trust off shows rotating the header gets nothing. `[AWAITING DATA: how the hosted proxy passes the client address]`
- Several server copies. The prototype counts in one process's memory, so restarts reset it and two copies each allow the full number. A hosted rollout needs a shared counter (for example in the database or at the proxy). Not tested.
- Real model cost, a real e-mail service or any database. A fake model that costs nothing was used and counted by the same daily cap code the product uses. The e-mail service has its own limits; this spike did not call it.
- Memory growth of the limiter itself: it forgets addresses after a day (`sweep`) but this was not load tested.

## Reproduce

```
npx tsx docs/06-design/rnd/fixtures/request-limits/load.ts          # about 1 minute, writes results.json
npx tsx docs/06-design/rnd/fixtures/request-limits/load.ts --quick  # about 30 seconds, smaller runs
```

Files in `docs/06-design/rnd/fixtures/request-limits/`: `server.ts` (local harness, loopback only), `limiter.ts` (prototype limiter and the proposed values), `load.ts` (test driver), `results.json` (the run quoted above, 2026-12-21). Related: `docs/02-architecture/security.md:34` (open question on rate limits), `docs/06-design/engine/threat-model.md:34` (row 10, public endpoint abuse, "rate limits are a known gap"), `docs/06-design/engine/engine-backlog.md:43` (T-VF-104).
