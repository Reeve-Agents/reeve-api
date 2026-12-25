#!/usr/bin/env python3
"""The pay of INC-5 worked a second time, in a second language (T-VF-973).

Written from the pay rules of docs/06-design/delivery/INC-5-plan.md. It makes typed months, works
them, and writes `crates/reeve-control/tests/pay_cases.txt`; the test `pay_second_language` gives the
same typed months to the program and wants the same rupiah. The seed is fixed: the same file again.

    python3 scripts/dev/pay-cases.py
"""
import pathlib
import random

OUT = pathlib.Path(__file__).resolve().parents[2] / "crates/reeve-control/tests/pay_cases.txt"
ADDS = ("bonus", "corr+")
TAKES = ("cut", "corr-")


def words(rng, n):
    """A reason of exactly n characters: letters with single spaces inside."""
    out = [rng.choice("abcdeé") for _ in range(n)]
    for i in range(1, n - 1):
        if out[i - 1] != " " and rng.random() < 0.15:
            out[i] = " "
    return "".join(out)


def fault_of(p, days):
    """Why the rules refuse this person, or None. A case is built with one reason at most."""
    mode, amount, halves, open_, lines = p
    if amount < 1 or any(a < 1 for _, a, _ in lines):
        return "amount"
    if mode == "D" and halves > 2 * days:
        return "days"
    if any(not 3 <= len(r) <= 120 for _, _, r in lines):
        return "reason"
    earned = base_of(p) + sum(a for k, a, _ in lines if k in ADDS)
    if sum(a for k, a, _ in lines if k in TAKES) > earned:
        return "cuts"
    if sum(a for k, a, _ in lines if k == "advance") > open_:
        return "advance"
    return None


def base_of(p):
    mode, amount, halves, _, _ = p
    # Half of rate x halves, a half rupiah up, for each person.
    return amount if mode == "F" else (amount * halves + 1) // 2


def pay_of(p):
    _, _, _, open_, lines = p
    base = base_of(p)
    extra = sum(a for k, a, _ in lines if k in ADDS)
    off = sum(a for k, a, _ in lines if k in TAKES)
    asked = sum(a for k, a, _ in lines if k == "advance")
    # Taken off at most what was earned; the rest of the advance stays open.
    taken = min(asked, base + extra - off)
    return (base, extra, off + taken, taken, base + extra - off - taken, open_ - taken, int(asked > taken))


def money(rng):
    return rng.choice([1, 2, 3, rng.randrange(1, 1000), rng.randrange(1, 300) * 1000,
                       rng.randrange(1, 5_000_000), 83_333, 999_999_999])


def person(rng, days):
    if rng.random() < 0.4:
        mode, amount, halves = "F", money(rng), 0
    else:
        mode, amount = "D", money(rng)
        halves = rng.choice([0, 1, 2, 37, 2 * days, 2 * days - 1, rng.randrange(0, 2 * days + 1)])
    open_ = rng.choice([0, 0, money(rng), money(rng), 600_000])
    lines = []
    for _ in range(rng.choice([0, 0, 1, 1, 2, 3, 4, 6, 20])):
        kind = rng.choice(["bonus", "cut", "advance", "corr+", "corr-"])
        lines.append([kind, money(rng), words(rng, rng.choice([3, 3, 4, 4, 8, 12, 120]))])
    # Bring it inside the rules: cuts no more than earned, advances no more than open.
    probe = (mode, amount, halves, open_, lines)
    room = base_of(probe) + sum(a for k, a, _ in lines if k in ADDS)
    left = open_
    kept = []
    for kind, a, r in lines:
        if kind in TAKES:
            a = min(a, room)
            room -= a
        elif kind == "advance":
            a = rng.choice([min(a, left), left, left])
            left -= a
        if a >= 1:
            kept.append((kind, a, r))
    return (mode, amount, halves, open_, kept)


def broken(rng, days, how):
    while True:
        mode, amount, halves, open_, lines = person(rng, days)
        lines = list(lines[:5])
        if how == "amount":
            lines.append(("bonus", 0, "abc"))
        elif how == "rate":
            amount = 0
        elif how == "days":
            mode, halves = "D", 2 * days + 1
        elif how == "reason":
            lines.append(("bonus", 5, words(rng, rng.choice([1, 2, 121]))))
        elif how == "cuts":
            lines = [x for x in lines if x[0] not in TAKES and x[0] != "advance"]
            earned = base_of((mode, amount, halves, open_, lines)) + sum(a for k, a, _ in lines if k in ADDS)
            lines.append(("cut", earned + 1, "abc"))
        else:
            lines = [x for x in lines if x[0] != "advance"]
            lines.append(("advance", open_ + 1, "abc"))
        p = (mode, amount, halves, open_, lines)
        want = "amount" if how == "rate" else how
        if fault_of(p, days) == want:
            return p, want


def typed(p, days):
    mode, amount, halves, open_, lines = p
    text = ";".join(f"{k}:{a}:{r}" for k, a, r in lines) or "-"
    return f"{days}\t{mode}\t{amount}\t{halves}\t{open_}\t{text}"


def main():
    rng = random.Random(973)
    out = []
    for _ in range(60):
        days = rng.choice([28, 29, 30, 31])
        month = [person(rng, days) for _ in range(rng.randrange(1, 9))]
        total = [0, 0, 0, 0, 0]
        for p in month:
            assert fault_of(p, days) is None
            base, extra, off, taken, pay, open_after, clipped = pay_of(p)
            assert pay >= 0 and pay == base + extra - off
            out.append(f"P\t{typed(p, days)}\t{base} {extra} {off} {taken} {pay} {open_after} {clipped}")
            for i, n in enumerate((base, extra, off, pay, open_after)):
                total[i] += n
        out.append("T\t" + " ".join(map(str, total)))
    for how in ("amount", "rate", "days", "reason", "cuts", "advance"):
        for _ in range(10):
            days = rng.choice([28, 29, 30, 31])
            p, want = broken(rng, days, how)
            out.append(f"F\t{typed(p, days)}\t{want}")
    OUT.write_text("\n".join(out) + "\n", encoding="utf-8")
    print(f"{len(out)} lines in {OUT.name}")


if __name__ == "__main__":
    main()
