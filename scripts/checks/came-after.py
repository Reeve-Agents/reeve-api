#!/usr/bin/env python3
"""T-DP-751: the second computation of "came in within 14 days after a text".

Written from the rule in docs/06-design/engine/book-and-trials.md, not from the Rust code. It
invents histories from a fixed seed, works them out day by day, and prints one JSON line for each.
The test `came_after` compares the program with these lines:

    python3 -I scripts/checks/came-after.py > crates/reeve-app/tests/data/came-after.jsonl

Days are numbers here: 0 is Monday 1 March 2027. Everything is invented.
"""

import json
import random

WINDOW = 14
HISTORIES = 300


def invent(r):
    """Promises as [amount, due, [[amount, day, taken back], ...], [[disputed from, until], ...]],
    texts as [day, [promises]]. A dispute without an end has none yet."""
    promises = []
    for _ in range(r.randint(1, 5)):
        amount = r.randint(1, 400) * 5_000
        due = r.randint(-20, 40)
        parts, left = [], amount
        for _ in range(r.choice([0, 1, 1, 2, 3])):
            if left == 0:
                break
            piece = left if r.random() < 0.5 else r.randint(1, left)
            back = r.random() < 0.15
            parts.append([piece, due + r.randint(-3, 45), back])
            if not back:
                left -= piece
        # Sometimes the person said that it was wrong, and the owner decided later, or not yet.
        disputes, day = [], due + r.randint(-5, 10)
        for _ in range(r.choice([0, 0, 1, 2])):
            until = day + r.randint(0, 12)
            disputes.append([day, until])
            day = until + r.randint(0, 6)
        if disputes and r.random() < 0.3:
            disputes[-1][1] = None
        promises.append([amount, due, parts, disputes])
    texts = []
    for _ in range(r.choice([0, 1, 2, 3, 5])):
        about = sorted(r.sample(range(len(promises)), r.randint(1, len(promises))))
        # Half of them near the edge of the window, where a mistake of one day shows.
        near = [d for n in about for _, d, _ in promises[n][2]]
        if near and r.random() < 0.5:
            day = r.choice(near) - r.choice([-1, 0, 1, 13, 14, 15])
        else:
            day = r.randint(-20, 70)
        texts.append([day, about])
    return promises, texts


def work_out(promises, texts):
    """Walks over every day once, the way somebody would with a paper calendar."""
    came = after = 0
    weeks = {}
    before, since = [], []
    last_text = {}
    paid = {n: 0 for n in range(len(promises))}
    ran = {n: 0 for n in range(len(promises))}
    any_text = False
    for day in range(-60, 160):
        week = (day // 7) * 7
        for when, about in texts:
            if when == day:
                any_text = True
                weeks.setdefault(week, [0, 0, 0])[2] += 1
                for n in about:
                    last_text[n] = day
        for n, (amount, due, parts, disputes) in enumerate(promises):
            for piece, when, back in parts:
                if when != day or back:
                    continue
                row = weeks.setdefault(week, [0, 0, 0])
                came += piece
                row[0] += piece
                if n in last_text and day <= last_text[n] + WINDOW:
                    after += piece
                    row[1] += piece
                paid[n] += piece
                if paid[n] == amount:
                    (since if any_text else before).append(ran[n])
            # The evening: one more day open, unless it is not due yet or disputed.
            wrong = any(a <= day and (b is None or day < b) for a, b in disputes)
            if day >= due and not wrong:
                ran[n] += 1
    return {
        "came": came,
        "after": after,
        "weeks": [[w, *weeks[w]] for w in sorted(weeks)],
        "before": sorted(before),
        "since": sorted(since),
    }


def main():
    r = random.Random(751)
    for _ in range(HISTORIES):
        promises, texts = invent(r)
        line = {"promises": promises, "texts": texts, **work_out(promises, texts)}
        print(json.dumps(line, separators=(",", ":")))


if __name__ == "__main__":
    main()
