"""The second computation of T-VF-755: what is left of each thing and month, worked out from the
written rules and not from the program.

Rules used: docs/01-business/business-rules.md (BR-033, BR-034), features/DP.md (F-DP-15) and the
decisions written in engine/book-and-trials.md and INC-11-backlog.md. Invented data only.

It writes one line for each invented set: the files, the answers of the owner and the figures that
have to come out. `crates/reeve-app/tests/book_attack.rs` reads the files with the program's own
reader and compares.

    python3 -I scripts/checks/book-second.py > crates/reeve-app/tests/data/book-sets.jsonl

Where the rules leave two readings, this takes one and names it here, so that a difference can be
read as a question about the rule and not as a fault of either side:

 R1  The money of an order is shared to its things by the sale amount before the voucher, rounded
     down, and what is left goes to the thing with the largest sale.
 R2  Ads are divided by the same sale amounts over everything sold in the place and month; what is
     left goes to the thing that sold most in that month.
 R3  An amount typed for a whole month takes the place of what the payouts took.
 R4  "For one piece" is rounded half up: -34,405.5 becomes -34,405.
 R5  An amount typed for a month is divided once. Ads that payouts took are divided row by row, so
     that each part still names its cell. (Dividing their total once differs by a few rupiah.)
"""

import calendar
import datetime as dt
import json
import random
import sys

SEED = 755
ORDERS_FORM = {
    "source": "w6-orders", "version": 1, "once": "orders", "place": {"fixed": "web-shop"},
    "columns": {
        "Order ID": "order", "Created": "day", "Product": "thing", "Qty": "pieces",
        "Status": {"status": {"Completed": "counts", "Canceled": "called_off"}},
        "Subtotal": {"money": {"kind": "sale", "sign": "plus"}},
        "Voucher": {"money": {"kind": "voucher", "sign": "plus"}},
        "Refund": {"money": {"kind": "refund", "sign": "plus"}},
    },
}
PAYOUT_FORM = {
    "source": "w6-payout", "version": 1, "once": "rows", "place": {"fixed": "web-shop"},
    "columns": {
        "Order ID": "order", "Ordered": "day", "Paid on": "paid_out",
        "Gross": {"money": {"kind": "sale", "sign": "plus"}},
        "Voucher": {"money": {"kind": "voucher", "sign": "minus"}},
        "Refund": {"money": {"kind": "refund", "sign": "minus"}},
        "Fee": {"money": {"kind": "platform_fee", "sign": "minus"}},
        "Shipping": {"money": {"kind": "shipping", "sign": "minus"}},
        "Tax": {"money": {"kind": "tax_withheld", "sign": "minus"}},
        "Ads": {"money": {"kind": "ad", "sign": "minus"}},
        "Total": "paid",
    },
}
ORDERS_HEAD = "Order ID,Created,Product,Qty,Status,Subtotal,Voucher,Refund"
PAYOUT_HEAD = "Order ID,Ordered,Paid on,Gross,Voucher,Refund,Fee,Shipping,Tax,Ads,Total"
SHOPEE_HEAD = ("Order Creation Date,Product Price,Shipping Fee Paid by Buyer,"
               "Shipping Fee Rebate From Shopee,Reverse Shipping Fee,Commission Fee,Transaction Fee,"
               "Service Fee,Refund Amount to Buyer,Seller Voucher,Voucher & Subsidy Shopee,"
               "Lost Package Compensation,Final Amount")
MANDIRI_HEAD = "PostDate,Remarks,Debit,Credit,Balance"
PARTS = ("sales", "refunds", "fees", "shipping", "vouchers", "tax", "ads", "cost", "other",
         "difference")
THINGS = ["Kue Lapis", "Nastar", "Kaos Hitam", "Topi Rajut", "Sambal Botol", "Kopi Bubuk",
          "Lilin Wangi", "Tas Kain", "Sabun Herbal", "Keripik Tempe"]


def day(d):
    return d.isoformat()


def month_of(d):
    return d.isoformat()[:7]


def share(total, weights):
    """Whole rupiah by weight, rounded down; what is left goes to the largest weight (R1, R2)."""
    whole = sum(weights.values())
    if whole == 0:
        return None
    sign = -1 if total < 0 else 1
    out = {k: sign * (abs(total) * w // whole) for k, w in weights.items()}
    largest = max(sorted(weights), key=lambda k: weights[k])
    out[largest] += total - sum(out.values())
    return out


def each(left, pieces):
    if left is None or not pieces:
        return None
    return (left * 2 + pieces) // (pieces * 2)


class Set:
    def __init__(self, rng, n, outside_ads):
        self.rng, self.n, self.outside_ads = rng, n, outside_ads
        self.names = rng.sample(THINGS, rng.randint(2, 4))
        # Two or three months; sometimes one in the middle has no file at all.
        start = dt.date(2026, 10, 1)
        months = [start, dt.date(2026, 11, 1), dt.date(2026, 12, 1)]
        if n % 7 == 3:
            months = [months[0], months[2]]
        elif n % 3 == 0:
            months = months[1:]
        self.months = months
        self.orders = []
        number = 0
        taken_weights = set()
        for first in months:
            last = calendar.monthrange(first.year, first.month)[1]
            for _ in range(rng.randint(2, 5)):
                number += 1
                when = first.replace(day=rng.randint(1, last - 1))
                lines = []
                for name in rng.sample(self.names, rng.choice([1, 1, 2, 2, 3][: 2 * len(self.names)])
                                       if len(self.names) >= 3 else 1):
                    qty = rng.randint(1, 4)
                    # No two equal sale amounts in a set: "the largest" has one answer.
                    while True:
                        amount = rng.randrange(8_000, 400_000, 250)
                        if amount not in taken_weights:
                            taken_weights.add(amount)
                            break
                    voucher = rng.choice([0, 0, 0, rng.randrange(500, amount // 4, 250)])
                    lines.append({"name": name, "qty": qty, "sale": amount, "voucher": voucher})
                kind = rng.choices(["paid", "open", "canceled", "bare"], [70, 15, 8, 7])[0]
                order = {"id": f"INV-{n:03d}-{number:03d}", "day": when, "lines": lines, "kind": kind}
                if kind in ("paid", "bare"):
                    self.payout(order)
                elif kind == "open" and rng.random() < 0.3:
                    lines[0]["open_refund"] = rng.randrange(500, lines[0]["sale"] // 2, 250)
                self.orders.append(order)
        # A refund that comes in the next month, after the payout.
        self.late = []
        paid = [o for o in self.orders if o["kind"] == "paid" and o["day"].month < 12]
        if paid and n % 2 == 0:
            o = rng.choice(paid)
            when = dt.date(o["day"].year, o["day"].month + 1, rng.randint(1, 20))
            gross = sum(line["sale"] for line in o["lines"])
            self.late.append({"id": o["id"], "day": when,
                              "refund": rng.randrange(500, gross // 2, 250)})
        self.shopee = []
        if n % 4 == 1:
            for i in range(rng.randint(2, 4)):
                first = rng.choice(months)
                self.shopee.append(self.shopee_row(first.replace(day=2 + 3 * i + rng.randint(0, 2))))

    def payout(self, order):
        rng = self.rng
        gross = sum(line["sale"] for line in order["lines"])
        voucher = sum(line["voucher"] for line in order["lines"])
        p = {
            "gross": gross,
            "voucher": voucher,
            "refund": rng.choice([0, 0, 0, rng.randrange(500, gross // 3, 250)]),
            "fee": rng.randint(1, gross // 9),
            "shipping": rng.choice([0, rng.randint(1, 9_000)]),
            "tax": rng.choice([0, 0, rng.randint(1, gross // 50 + 1)]),
            "ads": rng.choice([0, 0, 0, rng.randint(1, gross // 20 + 1)]),
            "off": rng.choice([0] * 24 + [-1, 1, -rng.randint(2, 900), rng.randint(2, 900)]),
        }
        p["total"] = (p["gross"] - p["voucher"] - p["refund"] - p["fee"] - p["shipping"]
                      - p["tax"] - p["ads"] + p["off"])
        order["payout"] = p

    def shopee_row(self, when):
        rng = self.rng
        price = rng.randrange(20_000, 300_000, 500)
        row = {"day": when, "price": price,
               "buyer_ship": rng.choice([0, 9_000, 12_000]), "rebate": rng.choice([0, 0, 2_000]),
               "reverse": rng.choice([0, 0, 0, 7_000]), "commission": rng.randint(1, price // 20),
               "transaction": rng.randint(1, price // 40), "service": rng.randint(0, price // 50),
               "refund": rng.choice([0, 0, 0, price // 5]),
               "voucher": rng.choice([0, 0, 5_000]), "subsidy": rng.choice([0, 0, 1_500]),
               "lost": rng.choice([0, 0, 0, 0, 25_000])}
        row["total"] = (price + row["buyer_ship"] + row["rebate"] - row["reverse"]
                        - row["commission"] - row["transaction"] - row["service"] - row["refund"]
                        - row["voucher"] + row["subsidy"] + row["lost"])
        return row

    # ---- the files ----

    def order_rows(self, orders, changed=()):
        rows = []
        for o in orders:
            if o["kind"] == "bare":
                continue
            status = "Canceled" if o["kind"] == "canceled" or o["id"] in changed else "Completed"
            for line in o["lines"]:
                voucher = 0 if status == "Canceled" else line["voucher"]
                refund = 0 if status == "Canceled" else line.get("open_refund", 0)
                rows.append(f"{o['id']},{day(o['day'])},{line['name']},{line['qty']},{status},"
                            f"{line['sale']},{voucher},{refund}")
        return rows

    def payout_rows(self, orders, late):
        rows = []
        for o in orders:
            p = o.get("payout")
            if not p:
                continue
            paid_on = o["day"] + dt.timedelta(days=5)
            rows.append(f"{o['id']},{day(o['day'])},{day(paid_on)},{p['gross']},{-p['voucher']},"
                        f"{-p['refund']},{-p['fee']},{-p['shipping']},{-p['tax']},{-p['ads']},"
                        f"{p['total']}")
        for r in late:
            rows.append(f"{r['id']},{day(r['day'])},{day(r['day'] + dt.timedelta(days=2))},0,0,"
                        f"{-r['refund']},0,0,0,0,{-r['refund']}")
        return rows

    def files(self):
        rng = self.rng
        files = []
        cut = self.orders[: len(self.orders) * 2 // 3]
        if self.n % 5 == 2 and any(o["kind"] == "open" for o in cut):
            # The older file has an order as sold; the newer one has it as called off.
            called_off = next(o for o in cut if o["kind"] == "open")
            older = self.order_rows(cut)
            called_off["kind"] = "canceled"
            for line in called_off["lines"]:
                line.pop("open_refund", None)
            files.append(("orders", "2026-11-15", older))
        elif self.n % 3 == 1:
            files.append(("orders", "2026-11-15", self.order_rows(cut)))
        files.append(("orders", "2027-01-20", self.order_rows(self.orders)))
        with_payout = [o for o in self.orders if o.get("payout")]
        if with_payout or self.late:
            files.append(("payout", "2027-01-18", self.payout_rows(self.orders, self.late)))
            if self.n % 3 == 2 and with_payout:
                # A second payout file that overlaps: each row counts once.
                half = with_payout[: len(with_payout) // 2 + 1]
                files.append(("payout", "2027-01-19", self.payout_rows(half, [])))
        if self.shopee:
            rows = [",".join(str(x) for x in (
                day(r["day"]), r["price"], r["buyer_ship"], r["rebate"], -r["reverse"],
                -r["commission"], -r["transaction"], -r["service"], -r["refund"], -r["voucher"],
                r["subsidy"], r["lost"], r["total"])) for r in self.shopee]
            files.append(("shopee", "2027-01-21", rows))
        if self.n % 4 == 3 and with_payout:
            balance = 1_000_000
            rows = []
            for o in with_payout[:3]:
                balance += o["payout"]["total"]
                rows.append(f"{day(o['day'] + dt.timedelta(days=6))},PAYOUT,0,"
                            f"{o['payout']['total']},{balance}")
            balance += 250_000
            rows.append(f"2026-12-30,TRANSFER,0,250000,{balance}")
            files.append(("bank", "2027-01-22", rows))
        heads = {"orders": ORDERS_HEAD, "payout": PAYOUT_HEAD, "shopee": SHOPEE_HEAD,
                 "bank": MANDIRI_HEAD}
        if rng.random() < 0.5:
            files.reverse()
        return [{"form": form, "as_of": as_of, "text": "\n".join([heads[form], *rows]) + "\n"}
                for form, as_of, rows in files]

    # ---- the answers of the owner ----

    def costs(self):
        rng = self.rng
        sold = sorted({line["name"] for o in self.orders if o["kind"] in ("paid", "open")
                       for line in o["lines"]})
        out = []
        for i, name in enumerate(sold):
            what = rng.choices(["known", "change", "none", "unknown", "late"],
                               [55, 20, 7, 8, 10])[0]
            if i == 0 and self.n % 2 == 0:
                what = "change"
            if what == "none":
                continue
            if what == "unknown":
                out.append({"name": name, "unknown": True})
                continue
            first = "2026-12-10" if what == "late" else "2026-10-01"
            out.append({"name": name, "from": first, "cost": rng.randrange(1_000, 90_000, 250)})
            if what == "change":
                when = rng.choice(self.months).replace(day=rng.randint(8, 22))
                out.append({"name": name, "from": day(when),
                            "cost": rng.randrange(1_000, 90_000, 250)})
        return out

    # ---- the computation ----

    def compute(self, costs, ads_answers):
        """The figures, from what was sold and said. Returns (months, ads bounds)."""
        lines = []  # (place, month, key, part, amount) ; key is a thing or "rest"
        info = {}  # (month, key) -> {pieces, unknown, open, differs}
        sales = {}  # (place, month) -> {key: sale amount}
        taken = {}  # (place, month) -> ads the payouts took
        taken_rows = {}  # (place, month) -> each of them
        first_day, last_day = {}, {}
        off_months = {}

        def row(month, key):
            return info.setdefault((month, key), {"pieces": 0, "unknown": set(), "open": False,
                                                  "cost_known": True})

        def sold(place, when, key, amount):
            m = month_of(when)
            weights = sales.setdefault((place, m), {})
            weights[key] = weights.get(key, 0) + amount
            first_day[place] = min(first_day.get(place, when), when)
            last_day[place] = max(last_day.get(place, when), when)

        def cost_on(name, when):
            said = None
            for c in costs:
                if c["name"] == name and "cost" in c and c["from"] <= day(when):
                    if said is None or c["from"] >= said[0]:
                        said = (c["from"], c["cost"])
            return None if said is None else said[1]

        for o in self.orders:
            m = month_of(o["day"])
            late = [r for r in self.late if r["id"] == o["id"]]
            p = o.get("payout")
            if o["kind"] == "canceled":
                for line in o["lines"]:
                    sold("web-shop", o["day"], line["name"], 0)
                continue
            things = {line["name"]: line["sale"] for line in o["lines"]} if o["kind"] != "bare" else {}
            if things:
                for line in o["lines"]:
                    key = line["name"]
                    r = row(m, key)
                    r["pieces"] += line["qty"]
                    cost = cost_on(key, o["day"])
                    if cost is None:
                        r["cost_known"] = False
                        r["unknown"].add("cost")
                    else:
                        lines.append(("web-shop", m, key, "cost", -cost * line["qty"]))
            else:
                r = row(m, "rest")
                r["unknown"].add("no product")
            if p is None:
                # Not paid out: the order file gives the money.
                for line in o["lines"]:
                    key = line["name"]
                    row(m, key)["open"] = True
                    sold("web-shop", o["day"], key, line["sale"])
                    lines.append(("web-shop", m, key, "sales", line["sale"]))
                    if line["voucher"]:
                        lines.append(("web-shop", m, key, "vouchers", -line["voucher"]))
                    if line.get("open_refund"):
                        lines.append(("web-shop", m, key, "refunds", -line["open_refund"]))
                continue
            weights = things or {"rest": p["gross"]}
            money = [("sales", p["gross"]), ("vouchers", -p["voucher"]), ("refunds", -p["refund"]),
                     ("fees", -p["fee"]), ("shipping", -p["shipping"]), ("tax", -p["tax"]),
                     ("difference", p["off"])]
            for r_late in late:
                money.append(("refunds", -r_late["refund"]))
            for part, amount in money:
                if not amount:
                    continue
                for key, got in share(amount, weights).items():
                    if got:
                        lines.append(("web-shop", m, key, part, got))
                        if part == "sales":
                            sold("web-shop", o["day"], key, got)
            if p["ads"]:
                taken[("web-shop", m)] = taken.get(("web-shop", m), 0) + p["ads"]
                taken_rows.setdefault(("web-shop", m), []).append(p["ads"])
            if p["off"]:
                off_months[m] = off_months.get(m, 0) + abs(p["off"])
                for key in weights:
                    row(m, key)["unknown"].add("payout")
        for r in self.shopee:
            m = month_of(r["day"])
            row(m, "rest")["unknown"].add("no product")
            sold("shopee", r["day"], "rest", r["price"])
            for part, amount in [
                ("sales", r["price"]), ("other", r["buyer_ship"]), ("other", r["rebate"]),
                ("shipping", -r["reverse"]), ("fees", -r["commission"]),
                ("fees", -r["transaction"]), ("fees", -r["service"]), ("refunds", -r["refund"]),
                ("vouchers", -r["voucher"]), ("other", r["subsidy"]), ("other", r["lost"]),
            ]:
                if amount:
                    lines.append(("shopee", m, "rest", part, amount))

        # The days of each month and place that the files tell about.
        bounds = {}
        for (place, m) in sales:
            y, mo = int(m[:4]), int(m[5:])
            start = max(dt.date(y, mo, 1), first_day[place])
            end = min(dt.date(y, mo, calendar.monthrange(y, mo)[1]), last_day[place])
            bounds[(place, m)] = (start, end)
        answers = ads_answers(bounds, taken) if callable(ads_answers) else ads_answers
        known = {}
        for key, (start, end) in bounds.items():
            mine = [a for a in answers if (a["place"], a["from"][:7]) == key]
            said = {}
            for i, a in enumerate(mine):
                d = dt.date.fromisoformat(a["from"])
                while d <= dt.date.fromisoformat(a["to"]):
                    said[d] = i
                    d += dt.timedelta(days=1)
            d, every = start, True
            while d <= end:
                every = every and d in said
                d += dt.timedelta(days=1)
            if every:
                last = mine[said[end]]
                known[key] = 0 if last.get("no_ads") else last["amount"]
        # Ads, typed or taken, divided by sales.
        for (place, m), weights in sales.items():
            typed = known.get((place, m))
            for amount in [typed] if typed is not None else taken_rows.get((place, m), []):
                if amount:
                    for key, got in (share(-amount, weights) or {}).items():
                        if got:
                            lines.append((place, m, key, "ads", got))

        months = {}
        for (m, key), r in info.items():
            parts = {}
            places = set()
            for place, lm, lk, part, amount in lines:
                if (lm, lk) == (m, key):
                    parts[part] = parts.get(part, 0) + amount
                    places.add(place)
            for place, lm in sales:
                if lm == m and key in sales[(place, lm)]:
                    places.add(place)
            unknown = bool(r["unknown"])
            # A shop without order numbers of its own is paid out: its rows are payouts.
            mark = "unknown" if unknown else "provisional" if r["open"] else "sure"
            left = None if unknown else sum(parts.values())
            pieces = None if key == "rest" else r["pieces"]
            months.setdefault(m, {"rows": {}})["rows"][key] = {
                "left": left, "mark": mark, "pieces": pieces, "each": each(left, pieces),
                "before_ads": any((place, m) not in known for place in places),
                "parts": {k: v for k, v in parts.items() if v},
            }
        for m, month in months.items():
            rows = month["rows"].values()
            parts = {}
            for r in rows:
                for k, v in r["parts"].items():
                    parts[k] = parts.get(k, 0) + v
            marks = {r["mark"] for r in rows}
            worst = next(x for x in ("unknown", "provisional", "sure") if x in marks)
            month["total"] = {
                "left": None if worst == "unknown" else sum(parts.values()), "mark": worst,
                "before_ads": any(r["before_ads"] for r in rows),
                "parts": {k: v for k, v in parts.items() if v},
            }
            month["matches"] = m not in off_months
        return months, bounds, taken

    def make(self):
        rng = self.rng
        files = self.files()
        costs = self.costs()
        _, bounds, taken = self.compute(costs, [])
        answers = []
        for (place, m), (start, end) in sorted(bounds.items()):
            had = taken.get((place, m), 0)
            if self.outside_ads:
                what = "amount"
            else:
                what = rng.choices(["amount", "none", "silent", "half"], [25, 25, 40, 10])[0]
            span = {"place": place, "from": day(start), "to": day(end)}
            if what == "amount":
                if rng.random() < 0.2:
                    # Typed twice: the later answer holds.
                    answers.append({**span, "amount": had + rng.randint(1, 900_000)})
                answers.append({**span, "amount": had + rng.randint(1, 400_000)})
            elif what == "none" and not had:
                answers.append({**span, "no_ads": True})
            elif what == "half" and end > start:
                middle = start + (end - start) // 2
                answers.append({**span, "to": day(middle), "amount": had + rng.randint(1, 90_000)})
        after, _, _ = self.compute(costs, answers)
        out = {"n": self.n, "outside": self.outside_ads, "files": files, "costs": costs,
               "ads": answers, "months": after}
        if self.outside_ads:
            before, _, _ = self.compute(costs, [])
            out["before"] = before
        return out


def main():
    rng = random.Random(SEED)
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 100
    for n in range(count):
        made = Set(rng, n, outside_ads=n % 10 in (1, 4, 7))
        print(json.dumps(made.make(), separators=(",", ":"), ensure_ascii=False))


if __name__ == "__main__":
    print(json.dumps({"forms": {"orders": ORDERS_FORM, "payout": PAYOUT_FORM}},
                     separators=(",", ":")))
    main()
