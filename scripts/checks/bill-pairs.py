#!/usr/bin/env python3
"""The auditor's check of T-CN-971: a second computation of the bill checks over 200 pairs.

Written from "Checks of a bill" and "Rules, each with an example" of
docs/06-design/delivery/INC-5-plan.md. It invents an earlier bill and a new one and says which
checks the new one must get. The test `audit_inc5::two_hundred_pairs_of_bills_get_the_checks_of_the
_plan` gives the same bills to the program.

    python3 -I scripts/checks/bill-pairs.py > crates/reeve-app/tests/data/bill-pairs.jsonl

The plan calls a bill with the same date, total and lines "the same bill twice"; the program may
name it `twice` or `looks_same`. Everything is invented.
"""

import datetime
import json
import random

PAIRS = 200
TODAY = datetime.date(2027, 3, 16)
# How the new price stands to the old one, in ten thousandths.
PRICES = [10_000, 10_500, 10_999, 11_000, 11_001, 12_900, 15_000, 19_999, 20_000, 20_001, 30_000, 5_000, 5_001, 9_000]
ITEMS = ["Tepung", "Gula", "Ragi", "Telur"]


def line_total(milli, price):
    """Quantity in thousandths times price, half up, for each line."""
    return (milli * price + 500) // 1000


def quantity(milli, unit):
    whole, part = divmod(milli, 1000)
    text = f"{whole}" if part == 0 else f"{whole},{part // 100}"
    return f"{text} {unit}"


def words(supplier, number, part, date, lines, written_total):
    return {
        "supplier": supplier,
        "number": number,
        "part": part,
        "bill_date": str(date),
        "due": str(date + datetime.timedelta(days=30)),
        "total": "" if written_total is None else str(written_total),
        "lines": [
            {
                "what": name,
                "quantity": quantity(milli, unit),
                "price": str(price),
                "total": "" if written is None else str(written),
            }
            for name, milli, unit, price, written in lines
        ],
    }


def pair(r, n):
    supplier = "Toko Makmur"
    old_date = TODAY - datetime.timedelta(days=r.randint(12, 40))
    name = r.choice(ITEMS)
    milli = r.choice([1000, 2000, 4000, 2500, 12500])
    # A multiple of 10.000, so that every ratio above is a whole number of rupiah.
    price = r.randint(2, 40) * 10_000
    old_lines = [(name, milli, "kg", price, None)]
    old_total = line_total(milli, price)

    same_supplier = r.random() < 0.85
    if same_supplier:
        new_supplier = r.choice(["Toko Makmur", "toko makmur", "TOKO  MAKMUR", "TokoMakmur"])
    else:
        new_supplier = "Warung Sentosa Jaya"

    kind = r.choice(["price"] * 6 + ["again", "number", "unit", "item", "part", "total", "date"])
    old_number, old_part = "N-1", ""
    number, part = "N-2", ""
    date = TODAY - datetime.timedelta(days=r.randint(0, 4))
    unit, item, new_price, new_milli = "kg", name, price, milli
    line_off = total_off = 0

    if kind == "price":
        new_price = price * r.choice(PRICES) // 10_000
        # Another quantity, so that the totals do not happen to be equal.
        new_milli = r.choice([3000, 7000, 1500])
    elif kind == "number":
        number = r.choice(["N-1", "n 1", "N1"])
        new_milli = r.choice([3000, 7000])
    elif kind == "again":
        date, number = old_date, "N-9"
    elif kind == "unit":
        unit, new_milli = "sack", 3000
    elif kind == "item":
        item, new_milli = "Garam Halus", 3000
    elif kind == "part":
        old_number, old_part = "N-7", r.choice(["1 of 2", "1 of 2", ""])
        number, part = "N-7" if r.random() < 0.7 else "N-8", "2 of 2"
        new_milli = 3000
    elif kind == "total":
        new_milli = milli * r.choice([3, 4]) if r.random() < 0.6 else milli * 3 - 500
    elif kind == "date":
        date = TODAY + datetime.timedelta(days=r.randint(1, 30)) if r.random() < 0.5 else TODAY - datetime.timedelta(days=r.randint(401, 500))
        new_milli = 3000

    if kind in ("price", "unit", "item") and r.random() < 0.3:
        if r.random() < 0.5:
            line_off = r.choice([-2, -1, 1, 2])
        else:
            total_off = r.choice([-2, -1, 1, 2])

    computed = line_total(new_milli, new_price)
    written_line = computed + line_off if line_off else None
    kept = computed + line_off if abs(line_off) == 1 else computed
    written_total = kept + total_off if total_off else None
    new_lines = [(item, new_milli, unit, new_price, written_line)]

    # ---- what the plan says ----
    codes, either = set(), []
    if abs(line_off) > 1 or abs(total_off) > 1:
        codes.add("sum_off")
    if kind == "date":
        codes.add("date_off")
    part_missing = part == "2 of 2" and not (
        same_supplier and number == old_number and old_part == "1 of 2"
    )
    if part_missing:
        codes.add("part_missing")
    if not same_supplier:
        codes.add("new_supplier")
    else:
        key = lambda s: "".join(c for c in s.lower() if c.isalnum())
        old_n = 1 if not old_part else int(old_part[0])
        new_n = 1 if not part else int(part[0])
        same_number = key(number) == key(old_number)
        if same_number and (new_n, part[-1:]) == (old_n, old_part[-1:]):
            codes.add("twice")
        elif kind == "again":
            either = ["twice", "looks_same"]
        elif same_number and bool(part) != bool(old_part):
            either = ["looks_same"]
        if computed >= 3 * old_total:
            codes.add("total_far_off")
        if item != name:
            codes.add("new_item")
        elif unit != "kg":
            codes.add("unit_changed")
        elif new_price >= 2 * price or 2 * new_price <= price:
            codes.add("far_off")
        elif new_price * 10_000 >= price * 11_000:
            codes.add("price_up")
    percent = None
    if "price_up" in codes:
        tenths = (new_price - price) * 1000 // price
        percent = f"{tenths // 10}.{tenths % 10}%"
    return {
        "pair": n,
        "old": words(supplier, old_number, old_part, old_date, old_lines, None),
        "new": words(new_supplier, number, part, date, new_lines, written_total),
        "codes": sorted(codes),
        "either": either,
        "percent": percent,
    }


if __name__ == "__main__":
    rng = random.Random(971)
    for n in range(PAIRS):
        print(json.dumps(pair(rng, n), separators=(",", ":")))
