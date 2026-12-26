#!/usr/bin/env python3
"""T-VF-755, the second computation for payout statements that name no orders.

Written from BR-034 and KEP-24, not from the Rust code. All names and amounts are invented.

  python3 -I scripts/checks/book-second-sums.py > crates/reeve-app/tests/data/book-sum-sets.jsonl

The rules as computed here, for one place:
1. A statement row is a sum: never an order, no thing.
2. An order file has a day in the 60 days up to the day of the sum (a called-off order counts):
   the orders give sales, vouchers and refunds; the revenue of the sum stands beside; its fees and
   its adjustment count, on the day of the sum. An adjustment that takes money is not sure.
3. A file covers its first to its last order. Days of the month, up to its last sum, in no file:
   more than 7 in a row make the month not known; up to 7 make it provisional. Such days before the
   month make it provisional. A month with fees and no sale has no figure: fees alone are no loss.
4. No order in the window: the revenue counts as sales of no thing, provisional.
5. A source without order numbers beside an order file: the one read later is left out until the
   owner answers, and the months it tells about are provisional.
The rules do not say if a figure with none of these reasons is sure, so then either mark passes.
"""

import json
import pathlib
import random
from datetime import date, timedelta

CARDS = pathlib.Path(__file__).resolve().parents[2] / "crates/reeve-connectors/cards"
PRODUCTS = ["Kaos hitam", "Topi rajut", "Tas kain", "Gelang manik"]
NOTE_DAYS = 7
WINDOW = 60


def headings(card):
    form = json.loads((CARDS / f"{card}.json").read_text())["read"][0]["file"]["form"]
    return list(form["columns"])


ORDER_HEAD = headings("tiktok-order-file")
STATEMENT_HEAD = headings("tiktok-payout-file")
SHEET_FORM = {
    "source": "w6-sheet",
    "version": 1,
    "once": "rows",
    "place": {"fixed": "tiktok-shop"},
    "columns": {
        "Date": "day",
        "Item": "thing",
        "Amount": {"money": {"kind": "sale", "sign": "plus"}},
    },
}


def csv(head, rows):
    return "".join(",".join(str(row.get(h, "")) for h in head) + "\n" for row in [dict(zip(head, head))] + rows)


def order_file(orders):
    rows = [
        {
            "Order ID": o["id"],
            "Order Status": "Canceled" if o["off"] else "Completed",
            "Product Name": o["thing"],
            "SKU Subtotal Before Discount": o["amount"],
            "SKU Seller Discount": o["voucher"],
            "Order Refund Amount": o["refund"],
            "Created Time": o["day"].isoformat(),
        }
        for o in orders
    ]
    last = max(o["day"] for o in orders)
    return {"form": "tiktok-orders", "as_of": last.isoformat(), "text": csv(ORDER_HEAD, rows)}


def statement_file(sums):
    rows = [
        {
            "Statement Date": s["day"].isoformat(),
            "Statement ID": s["id"],
            "Settlement Amount": s["revenue"] - s["fee"] + s["adjustment"],
            "Revenue": s["revenue"],
            "Fees": -s["fee"],
            "Adjustment": s["adjustment"],
            "Status": "Paid",
            "Payout ID": "PAY-" + s["id"],
        }
        for s in sums
    ]
    last = max(s["day"] for s in sums)
    return {"form": "tiktok-statements", "as_of": last.isoformat(), "text": csv(STATEMENT_HEAD, rows)}


def sheet_file(rows):
    out = [{"Date": d.isoformat(), "Item": t, "Amount": a} for d, t, a in rows]
    last = max(d for d, _, _ in rows)
    return {"form": "sheet", "as_of": last.isoformat(), "text": csv(["Date", "Item", "Amount"], out)}


def month(d):
    return f"{d.year}-{d.month:02d}"


def days(first, last):
    while first <= last:
        yield first
        first += timedelta(1)


def runs(missing):
    out = []
    for d in missing:
        if out and out[-1][-1] + timedelta(1) == d:
            out[-1].append(d)
        else:
            out.append([d])
    return out


def answer(order_files, sums, held_months=()):
    """The figures of every month that has money."""
    orders = [o for f in order_files for o in f]
    covered = set()
    for f in order_files:
        covered.update(days(min(o["day"] for o in f), max(o["day"] for o in f)))
    months = {}

    def of(d):
        return months.setdefault(month(d), {"parts": {}, "unknown": False, "provisional": False})

    def add(d, part, amount):
        if amount:
            parts = of(d)["parts"]
            parts[part] = parts.get(part, 0) + amount

    for o in orders:
        if not o["off"]:
            add(o["day"], "sales", o["amount"])
            add(o["day"], "vouchers", -o["voucher"])
            add(o["day"], "refunds", -o["refund"])
    last_sum = {}
    window_of = {}
    for s in sums:
        day = s["day"]
        add(day, "fees", -s["fee"])
        add(day, "other", s["adjustment"])
        of(day)["provisional"] |= s["adjustment"] < 0
        if any(day - timedelta(WINDOW) <= o["day"] <= day for o in orders):
            m = month(day)
            last_sum[m] = max(day, last_sum.get(m, day))
            window_of[m] = min(day - timedelta(WINDOW), window_of.get(m, day))
        else:
            add(day, "sales", s["revenue"])
            of(day)["provisional"] = True
    for m, last in last_sum.items():
        first = date(last.year, last.month, 1)
        for run in runs([d for d in days(window_of[m], last) if d not in covered]):
            inside = [d for d in run if d >= first]
            # A run over the edge of a month must read the same both ways, or the rules leave a choice.
            if inside and (len(inside) > NOTE_DAYS) != (len(run) > NOTE_DAYS):
                raise Choice(run)
            if len(inside) > NOTE_DAYS:
                months[m]["unknown"] = True
            else:
                months[m]["provisional"] = True
    for m in held_months:
        if m in months:
            months[m]["provisional"] = True
    for v in months.values():
        v["unknown"] |= "fees" in v["parts"] and not v["parts"].get("sales")
    return {
        m: {
            "left": None if v["unknown"] else sum(v["parts"].values()),
            "provisional": True if v["provisional"] and not v["unknown"] else None,
            "parts": {k: a for k, a in v["parts"].items() if a},
        }
        for m, v in sorted(months.items())
    }


class Choice(Exception):
    pass


class Maker:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.ids = 0

    def money(self, low, high):
        return self.r.randrange(low, high) * 500

    def order(self, day, off=False):
        self.ids += 1
        amount = self.money(80, 900)
        return {
            "id": 580000000 + self.ids,
            "day": day,
            "thing": self.r.choice(PRODUCTS),
            "amount": amount,
            "voucher": self.r.choice([0, 0, self.money(2, 30)]),
            "refund": self.r.choice([0, 0, 0, self.money(2, 60)]),
            "off": off,
        }

    def orders(self, first, last):
        """A file that covers exactly these days."""
        between = [first + timedelta(self.r.randrange((last - first).days + 1)) for _ in range(self.r.randrange(2, 7))]
        return [self.order(d) for d in sorted([first, last] + between)]

    def sum(self, day, adjustment=0):
        self.ids += 1
        revenue = self.money(400, 4000)
        return {"id": f"ST{self.ids}", "day": day, "revenue": revenue, "fee": revenue // 20, "adjustment": adjustment}

    def case(self, kind):
        r = self.r
        m = r.choice([4, 6, 8, 9, 10])
        first = date(2026, m, 1)
        before = first - timedelta(1)
        early = first - timedelta(75)
        late = first + timedelta(r.randrange(19, 27))
        adjustment = self.money(2, 20)
        sums = [self.sum(late, r.choice([0, adjustment]))]
        if kind == "covered":
            files = [self.orders(early, late)]
            sums.insert(0, self.sum(first + timedelta(r.randrange(1, 12))))
        elif kind == "adjustment takes":
            files = [self.orders(early, late)]
            sums[0]["adjustment"] = -adjustment
        elif kind in ("gap of 7", "gap of 8", "long gap"):
            size = {"gap of 7": 7, "gap of 8": 8, "long gap": r.randrange(10, 14)}[kind]
            start = first + timedelta(r.randrange(2, late.day - size - 2))
            files = [self.orders(early, start - timedelta(1)), self.orders(start + timedelta(size), late)]
        elif kind == "nothing before the month":
            files = [self.orders(first, late)]
            sums.insert(0, self.sum(first + timedelta(2)))
        elif kind == "month before only":
            files = [self.orders(early, before)]
        elif kind == "no order file in the window":
            old = first - timedelta(70)
            files = [self.orders(old - timedelta(20), old)] if r.random() < 0.6 else []
        elif kind == "only a called-off order near":
            old = first - timedelta(70)
            files = [self.orders(old - timedelta(20), old), [self.order(first, off=True), self.order(late, off=True)]]
        elif kind == "sum early in the next month":
            day = first + timedelta(r.randrange(1, 6))
            files = [self.orders(early, before)]
            sums = [self.sum(day)]
        else:
            raise ValueError(kind)
        return files, sums


KINDS = [
    "covered",
    "adjustment takes",
    "gap of 7",
    "gap of 8",
    "long gap",
    "nothing before the month",
    "month before only",
    "no order file in the window",
    "only a called-off order near",
    "sum early in the next month",
]


def names(order_files, extra=()):
    return sorted({o["thing"] for f in order_files for o in f if not o["off"]} | set(extra))


def one(n, kind, order_files, sums, expected):
    files = [order_file(f) for f in order_files]
    if sums:
        files.append(statement_file(sums))
    return {"n": n, "kind": kind, "files": files, "things": names(order_files), "months": expected}


def example():
    order = {"id": 580000001, "day": date(2026, 9, 1), "thing": "Kaos hitam", "amount": 500000, "voucher": 0, "refund": 0, "off": False}
    paid = {"id": "ST1", "day": date(2026, 9, 1), "revenue": 500000, "fee": 25000, "adjustment": 0}
    got = answer([[order]], [paid])
    assert got["2026-09"]["left"] == 475000, got
    return one(0, "the example of KEP-24", [[order]], [paid], got)


def plain_sheet(n, seed, sheet_first):
    """Rule 5: an order file and a plain sheet of the same place and days."""
    make = Maker(seed)
    r = make.r
    first = date(2026, r.choice([4, 6, 9]), 1)
    orders = make.orders(first, first + timedelta(20))
    rows = sorted((first + timedelta(r.randrange(21)), r.choice(PRODUCTS), make.money(80, 900)) for _ in range(r.randrange(3, 8)))
    files = [sheet_file(rows), order_file(orders)]
    if sheet_first:
        parts = {"sales": sum(a for _, _, a in rows)}
        expected = {month(first): {"left": parts["sales"], "provisional": True, "parts": parts}}
        things = sorted({t for _, t, _ in rows})
    else:
        files.reverse()
        expected = answer([orders], [], held_months=[month(first)])
        things = names([orders])
    return {"n": n, "kind": "plain sheet " + ("first" if sheet_first else "after the orders"), "files": files, "things": things, "months": expected}


def main():
    print(json.dumps({"forms": {"sheet": SHEET_FORM}}))
    print(json.dumps(example()))
    n = 0
    for turn in range(5):
        for kind in KINDS:
            n += 1
            seed = 755000 + n
            while True:
                try:
                    files, sums = Maker(seed).case(kind)
                    print(json.dumps(one(n, kind, files, sums, answer(files, sums))))
                    break
                except Choice:
                    seed += 1000
        n += 1
        print(json.dumps(plain_sheet(n, 755000 + n, turn % 2 == 0)))


main()
