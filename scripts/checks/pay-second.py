#!/usr/bin/env python3
"""A third computation of the pay of many months (T-VF-973), written from the rules of
docs/06-design/delivery/INC-5-plan.md and from nothing in the program.

It plays random histories of an owner: advances given, how people are paid, lines, the yes of a month
(in order and not), the yes taken back, paid marks, a changed pay list and a restart. After each step it
says what the program must answer (`ok` or `no`), and at a check it says every figure of a month.
`crates/reeve-app/tests/pay_random.rs` plays the same steps on the real program and wants the same
answers. The seed is fixed: the same output again.

    python3 scripts/checks/pay-second.py                    # 250 histories of 12 months: 3000 months
    python3 scripts/checks/pay-second.py --histories 5 --seed 7

Lines of the output, separated by tabs:
    H  people  list amounts (comma)     a new history: a new empty program with these people
    A  person  date  amount  ok|no      money given before the pay
    L  person  amount                   the amount of the pay list changes
    M  month  person  F amount | D rate halves  ok|no
    W  month  person  kind  amount  reason  ok|no
    R  month  person  index  ok|no
    Y  month  ok|no                     the yes with the owner code
    O  month  ok|no                     the yes taken back
    P  month  person  ok|no             marked as paid
    X                                   the program stops and starts again
    C  month  state  ready  then one `id:fault` or `id:base,extra,taken_off,pay,open_after` for each
       person, then the totals base,extra,taken_off,pay,open_after
"""
import argparse
import random
import sys

MAX = 100_000_000_000
MOST_LINES = 20
KINDS = ("bonus", "cut", "advance", "correction_adds", "correction_takes_off")
ADDS = ("bonus", "correction_adds")
YEAR = 2027
MONTHS = [f"{YEAR}-{m:02d}" for m in range(1, 13)]


def days_in(month):
    m = int(month[5:])
    return [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1]


def reason_ok(reason):
    return 3 <= len(" ".join(reason.split())) <= 120


class Book:
    """What the owner has done so far, and the rules that follow from it."""

    def __init__(self, amounts):
        self.list = list(amounts)  # amount of each person of the pay list, index 0 is pay-1
        self.advances = []  # (person index, "YYYY-MM-DD", amount)
        self.cfg = {}  # month -> person index -> {"mode": None|("F", a)|("D", r, h), "lines": [...]}
        self.approved = {}  # month -> kept figures, only while the yes stands
        self.reserved = {}  # month -> {person: taken}: what an approved month took, kept when taken back
        self.paid = {}  # month -> set of persons
        self.drafts = set()

    # ---- what is open of the advances of a person for a month
    def given_by(self, person, month):
        end = f"{month}-{days_in(month):02d}"
        return sum(a for p, day, a in self.advances if p == person and day <= end)

    def taken(self, person, month):
        return self.reserved.get(month, {}).get(person, 0)

    def open_of(self, person, month):
        before = sum(self.taken(person, m) for m in self.reserved if m < month)
        open_ = self.given_by(person, month) - before
        for later in self.reserved:
            if later > month and self.taken(person, later) > 0:
                up_to = sum(self.taken(person, m) for m in self.reserved if m <= later and m != month)
                open_ = min(open_, self.given_by(person, later) - up_to)
        return max(open_, 0)

    # ---- the pay of a person
    def config(self, month, person):
        return self.cfg.get(month, {}).get(person, {"mode": None, "lines": []})

    def figures(self, person, month, config=None):
        """(fault, figures) of a person: figures are base, extra, taken_off, pay, open_after, taken."""
        config = config or self.config(month, person)
        mode = config["mode"]
        if mode is None:
            base = self.list[person]
            if not 1 <= base <= MAX:
                return "amount", None
        elif mode[0] == "F":
            base = mode[1]
            if not 1 <= base <= MAX:
                return "amount", None
        else:
            rate, halves = mode[1], mode[2]
            if not 1 <= rate <= MAX:
                return "amount", None
            if halves > 2 * days_in(month):
                return "days", None
            base = (rate * halves + 1) // 2  # half a rupiah goes up, for this person
            if base > MAX:
                return "amount", None
        if len(config["lines"]) > MOST_LINES:
            return "lines", None
        extra = cut = advance = 0
        for kind, amount, reason in config["lines"]:
            if not 1 <= amount <= MAX:
                return "amount", None
            if not reason_ok(reason):
                return "reason", None
            if kind in ADDS:
                extra += amount
            elif kind == "advance":
                advance += amount
            else:
                cut += amount
        earned = base + extra
        if earned > MAX:
            return "amount", None
        if cut > earned:
            return "cuts", None
        open_ = self.open_of(person, month)
        if advance > open_:
            return "advance", None
        taken = min(advance, earned - cut)
        return None, (base, extra, cut + taken, earned - cut - taken, open_ - taken, taken)

    def month_view(self, month):
        if month in self.approved:
            return self.approved[month]
        rows = [self.figures(p, month) for p in range(len(self.list))]
        return self.view_of(month, rows)

    def view_of(self, month, rows):
        totals = [0, 0, 0, 0, 0]
        for p, (fault, f) in enumerate(rows):
            if fault:
                totals[4] += self.open_of(p, month)
            else:
                for i in range(4):
                    totals[i] += f[i]
                totals[4] += f[4]
        ready = all(fault is None for fault, _ in rows)
        return {"rows": rows, "totals": totals, "ready": ready}

    def is_paid(self, month, person):
        return person in self.paid.get(month, set())


def emit(*fields):
    print("\t".join(str(f) for f in fields))


def amount_like(rng, cap=None):
    kind = rng.random()
    if kind < 0.05:
        n = rng.choice([1, 2, 3, 5, 999, 1000])
    elif kind < 0.9:
        n = rng.randint(1_000, 5_000_000)
    elif kind < 0.97:
        n = rng.randint(5_000_000, 900_000_000)
    else:
        n = rng.choice([MAX - 1, MAX, MAX + 1, MAX // 2, MAX // 3, 60_000_000_000])
    return min(n, cap) if cap else n


def reason_like(rng, bad=False):
    if bad:
        return rng.choice(["", "ab", "  a ", "x" * 121, " " * 5])
    words = ["agreed", "late", "weekend", "extra", "advance", "wedding", "Tuesday", "short", "twice", "k"]
    return " ".join(rng.choice(words) for _ in range(rng.randint(1, 4)))[:120]


def history(rng, number):
    big = number % 50 == 49
    people = 60 if big else rng.randint(2, 6)
    amounts = [amount_like(rng, 3_000_000) if rng.random() < 0.9 else amount_like(rng) for _ in range(people)]
    amounts = [min(max(a, 1), MAX) for a in amounts]
    book = Book(amounts)
    emit("H", people, ",".join(str(a) for a in amounts))
    months = MONTHS
    actions = []

    def pid(p):
        return f"pay-{p + 1}"

    def check(month):
        v = book.month_view(month)
        state = "approved" if month in book.approved else "draft"
        parts = []
        for p, (fault, f) in enumerate(v["rows"]):
            parts.append(f"{pid(p)}:{fault}" if fault else f"{pid(p)}:" + ",".join(str(x) for x in f[:5]))
        emit("C", month, state, int(v["ready"]), *parts, ",".join(str(x) for x in v["totals"]))

    def give(person, day):
        amount = amount_like(rng, 2_000_000)
        month = day[:7]
        book_ok = amount >= 1
        emit("A", pid(person), day, amount, "ok" if book_ok else "no")
        if book_ok:
            book.advances.append((person, day, amount))

    def edit(month, person):
        """One change of a person in a draft: how paid, a line or a line taken away."""
        approved = month in book.approved
        config = book.config(month, person)
        roll = rng.random()
        if roll < 0.3:
            if rng.random() < 0.5:
                mode = ("F", amount_like(rng, 4_000_000) if rng.random() < 0.9 else amount_like(rng))
                what = ("F", mode[1])
            else:
                rate = amount_like(rng, 200_000) if rng.random() < 0.9 else amount_like(rng)
                halves = rng.choice([0, 1, 2, 37, 52, 56, 57, 58, 60, 62, 63, 64, rng.randint(0, 70)])
                mode = what = ("D", rate, halves)
            new = {"mode": mode, "lines": list(config["lines"])}
            ok = not approved and book.figures(person, month, new)[0] is None
            fields = ["F", mode[1]] if mode[0] == "F" else ["D", mode[1], mode[2]]
            emit("M", month, pid(person), *fields, "ok" if ok else "no")
            if ok:
                book.cfg.setdefault(month, {})[person] = new
        elif roll < 0.9:
            kind = rng.choice(KINDS)
            amount = amount_like(rng, 600_000) if kind != "advance" else rng.randint(1, 900_000)
            if rng.random() < 0.03:
                amount = rng.choice([0, MAX + 1])
            bad = rng.random() < 0.05
            reason = reason_like(rng, bad)
            ok = False
            if not approved and reason_ok(reason) and amount >= 1:
                line = (kind, amount, " ".join(reason.split()))
                new = {"mode": config["mode"], "lines": config["lines"] + [line]}
                ok = book.figures(person, month, new)[0] is None
            emit("W", month, pid(person), kind, amount, reason if reason else "-", "ok" if ok else "no")
            if ok:
                book.cfg.setdefault(month, {})[person] = new
        else:
            lines = config["lines"]
            index = rng.randint(0, len(lines) + (1 if rng.random() < 0.1 else 0)) if lines else rng.randint(0, 1)
            ok = False
            if not approved and index < len(lines):
                new = {"mode": config["mode"], "lines": lines[:index] + lines[index + 1:]}
                ok = book.figures(person, month, new)[0] is None
            emit("R", month, pid(person), index, "ok" if ok else "no")
            if ok:
                book.cfg.setdefault(month, {})[person] = new

    def yes(month):
        view = book.month_view(month)
        ok = view["ready"]
        emit("Y", month, "ok" if ok else "no")
        if ok and month not in book.approved:
            took = {}
            for p, (fault, f) in enumerate(view["rows"]):
                if f[5] > 0:
                    took[p] = f[5]
            book.reserved[month] = took
            book.approved[month] = view

    def back(month):
        ok = month in book.approved and not book.paid.get(month)
        emit("O", month, "ok" if ok else "no")
        if ok:
            del book.approved[month]

    def mark(month, person):
        ok = month in book.approved and person not in book.paid.get(month, set())
        emit("P", month, pid(person), "ok" if ok else "no")
        if ok:
            book.paid.setdefault(month, set()).add(person)

    # ---- the story: some advances first, then the months, in order, now and then out of order
    for _ in range(rng.randint(0, people * 2)):
        give(rng.randrange(people), f"{YEAR}-{rng.randint(1, len(months)):02d}-{rng.randint(1, 28):02d}")
    order = list(months)
    if rng.random() < 0.3:
        i = rng.randrange(len(order))
        j = rng.randrange(len(order))
        order[i], order[j] = order[j], order[i]
    touched = set()
    for month in order:
        for _ in range(rng.randint(0, 2 if big else 8)):
            edit(month, rng.randrange(people))
        touched.add(month)
        roll = rng.random()
        if roll < 0.25:
            person = rng.randrange(people)
            amount = max(1, amount_like(rng, 3_000_000) // rng.choice([1, 1, 5, 50, 500]))
            book.list[person] = amount
            emit("L", pid(person), amount)
        if rng.random() < 0.15:
            give(rng.randrange(people), f"{month}-{rng.randint(1, days_in(month)):02d}")
        check(month)
        if rng.random() < 0.9:
            yes(month)
            if rng.random() < 0.1:
                yes(month)
            if rng.random() < 0.25:
                mark(month, rng.randrange(people))
            if rng.random() < 0.15:
                back(month)
                if rng.random() < 0.5:
                    edit(month, rng.randrange(people))
                    yes(month)
            if rng.random() < 0.1:
                edit(month, rng.randrange(people))  # refused: it stays as it is
        if rng.random() < 0.1:
            emit("X")
    for month in months:
        check(month)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--histories", type=int, default=250)
    ap.add_argument("--seed", type=int, default=20271)
    args = ap.parse_args()
    for n in range(args.histories):
        history(random.Random(args.seed * 1000 + n), n)
    return 0


if __name__ == "__main__":
    sys.exit(main())
