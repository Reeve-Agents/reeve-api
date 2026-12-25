#!/usr/bin/env python3
"""T-VF-975: the second computation of the month page.

Written from "Which month money counts in" and the pay rules of
docs/06-design/delivery/INC-5-plan.md, not from the Rust code. It invents 200 months from a fixed
seed: what the owner does, day by day, and what the page of that month and of the next one must then
say. The test `money_attack::two_hundred_months_add_up_a_second_time` gives the same presses to the
program and compares.

    python3 -I scripts/checks/month-page.py > crates/reeve-app/tests/data/month-pages.jsonl

Everything is invented.
"""

import calendar
import datetime
import json
import random

MONTHS = 200
EPOCH = datetime.date(1970, 1, 1)
SUPPLIERS = ["Makmur", "Barokah", "Sentosa", "Lestari", "Abadi", "Cahaya"]
STAFF = ["Dewi", "Joko", "Tini"]
# Two hours after midnight in UTC is 09:00 in Jakarta; 16:59:59 is the last second of its day.
MORNING, LAST_SECOND = 2 * 3600, 16 * 3600 + 59 * 60 + 59


def at(day, late):
    return (day - EPOCH).days * 86_400 + (LAST_SECOND if late else MORNING)


def month_of(day):
    return f"{day.year:04d}-{day.month:02d}"


def amount(r):
    """Mostly ordinary figures, sometimes one rupiah or a very large one."""
    edge = r.random()
    if edge < 0.04:
        return 1
    if edge < 0.06:
        return 100_000_000_000
    return r.randint(1, 4_000) * 500 + r.choice([0, 0, 0, 1])


class World:
    def __init__(self):
        self.marks = []  # (day, amount) of people marked as paid
        self.parts = []  # [day, amount, taken back] of money on what people owe
        self.typed = {}  # number -> [day, amount]
        self.bills = []  # [bill date, total, [[day, amount, taken back]]]
        self.advances = []  # (day, staff, amount)
        self.pay = {}  # month -> {"approved": day, "people": [[pay, taken]], "paid": {staff: day}}

    def open_advance(self, who):
        given = sum(a for _, w, a in self.advances if w == who)
        taken = sum(m["people"][who][1] for m in self.pay.values())
        return given - taken

    def page(self, key, end):
        def inside(day):
            return month_of(day) == key

        came = sum(a for d, a in self.marks if inside(d))
        came += sum(a for d, a, back in self.parts if inside(d) and not back)
        came += sum(a for d, a in self.typed.values() if inside(d))
        bills = sum(a for b in self.bills for d, a, back in b[2] if inside(d) and not back)
        pay_out = sum(
            m["people"][who][0] for m in self.pay.values() for who, d in m["paid"].items() if inside(d)
        )
        advances = sum(a for d, _, a in self.advances if inside(d))
        open_bills = 0
        for date, total, payments in self.bills:
            if date <= end:
                open_bills += total - sum(a for d, a, back in payments if d <= end and not back)
        open_pay = 0
        for m in self.pay.values():
            if m["approved"] <= end:
                for who, (pay, _) in enumerate(m["people"]):
                    paid = m["paid"].get(who)
                    if paid is None or paid > end:
                        open_pay += pay
        owe = 0
        for who in range(len(STAFF)):
            given = sum(a for d, w, a in self.advances if w == who and d <= end)
            taken = sum(m["people"][who][1] for k, m in self.pay.items() if k <= key)
            owe += max(given - taken, 0)
        went_out = bills + pay_out + advances
        return {
            "came_in": came,
            "went_out_bills": bills,
            "went_out_pay": pay_out,
            "went_out_advances": advances,
            "open_bills": open_bills,
            "open_pay": open_pay,
            "staff_owe": owe,
            "went_out": went_out,
            "left": came - went_out,
            "left_if_paid": came - went_out - open_bills - open_pay,
        }


def month_story(r, number):
    start = datetime.date(2027, r.randint(1, 12), 1)
    key = month_of(start)
    last = calendar.monthrange(start.year, start.month)[1]
    end = start.replace(day=last)
    after = end + datetime.timedelta(days=1)
    after_end = after.replace(day=calendar.monthrange(after.year, after.month)[1])
    ops, world = [], World()
    salaries = [r.randint(1, 5_000) * 1_000 for _ in STAFF]
    now = [at(start, False)]

    def press(day, path, body, save=None, late=False):
        now[0] = max(now[0], at(day, late))
        ops.append([now[0], path, body] + ([save] if save else []))

    rents = [r.randint(1, 4_000) * 500 for _ in range(3)]
    for k, rent in enumerate(rents):
        press(start, "/people", {"name": f"Orang {k}", "due_day": 28, "amount": rent})
    for k, name in enumerate(STAFF):
        press(start, "/lists/pay", {"name": name, "number": salaries[k]})

    # The days on which something happens, in order; the first and the last day often.
    days = sorted(r.choice([1, last, last] + list(range(1, last + 1)) * 2) for _ in range(r.randint(8, 22)))
    # The first person owes single amounts; the others are marked as paid, once each.
    unmarked = [1, 2]
    approve_on = r.choice(days)
    approved_late = r.random() < 0.3
    for n, d in enumerate(days):
        day = start.replace(day=d)
        late = d == last and r.random() < 0.5
        now_day = day
        kind = r.choice(["typed", "typed", "bill", "pay_bill", "pay_bill", "owed", "mark", "advance", "change_typed"])
        if kind == "typed":
            a = amount(r)
            number_ = 1 + sum(1 for o in ops if o[1].endswith("/typed"))
            press(now_day, f"/month/{key}/typed", {"note": "Counter sales", "amount": a, "day": str(day)}, late=late)
            world.typed[number_] = [day, a]
        elif kind == "change_typed" and world.typed:
            which = r.choice(sorted(world.typed))
            if r.random() < 0.5:
                press(now_day, f"/month/{key}/typed/{which}", {"remove": True}, late=late)
                del world.typed[which]
            else:
                a = amount(r)
                press(now_day, f"/month/{key}/typed/{which}", {"amount": a}, late=late)
                world.typed[which][1] = a
        elif kind == "bill" and len(world.bills) < len(SUPPLIERS):
            total, b = amount(r), len(world.bills)
            text = (
                f"Supplier: Toko {SUPPLIERS[b]}\nNumber: N-{number}-{b}\nDate: {day}\n"
                f"Due: {day + datetime.timedelta(days=14)}\nBarang {SUPPLIERS[b]}; 1 pcs; {total}"
            )
            press(now_day, "/bills", {"text": text}, save=f"bill{b}", late=late)
            world.bills.append([day, total, []])
        elif kind == "pay_bill" and world.bills:
            b = r.randrange(len(world.bills))
            _, total, payments = world.bills[b]
            open_ = total - sum(a for _, a, back in payments if not back)
            if open_ == 0:
                continue
            a = open_ if r.random() < 0.4 else r.randint(1, open_)
            press(now_day, f"/bills/{{bill{b}}}", {"pay": a}, late=late)
            payments.append([day, a, False])
            if r.random() < 0.2:
                press(now_day, f"/bills/{{bill{b}}}", {"take_back": len(payments)}, late=late)
                payments[-1][2] = True
        elif kind == "owed":
            a = amount(r)
            press(
                now_day,
                "/promises",
                {"person": "K01", "what": f"deposit {n}", "kind": "service", "amount": a, "due": str(after_end)},
                save=f"owed{n}",
                late=late,
            )
            part = a if r.random() < 0.5 else r.randint(1, a)
            press(now_day, f"/promises/{{owed{n}}}", {"came": part}, late=late)
            world.parts.append([day, part, False])
            if r.random() < 0.2:
                press(now_day, f"/promises/{{owed{n}}}", {"take_back": 1}, late=late)
                world.parts[-1][2] = True
        elif kind == "advance":
            who, a = r.randrange(len(STAFF)), r.randint(1, 3_000) * 1_000
            body = {"person": f"pay-{who + 1}", "amount": a, "reason": "Cash given", "date": str(day)}
            press(now_day, "/pay/advances", body, late=late)
            world.advances.append((day, who, a))

        elif kind == "mark" and unmarked:
            k = unmarked.pop()
            press(now_day, f"/people/K0{k + 1}", {"paid": True}, late=late)
            world.marks.append((day, rents[k]))

        if d >= approve_on and key not in world.pay and not approved_late:
            approve(r, world, press, key, day, salaries, late)
        if key in world.pay and r.random() < 0.35:
            left = [w for w in range(len(STAFF)) if w not in world.pay[key]["paid"]]
            if left:
                who = r.choice(left)
                press(day, f"/pay/{key}/paid/pay-{who + 1}", {"paid": True}, late=late)
                world.pay[key]["paid"][who] = day

    # In the next month: the yes that came late, and what is paid only then.
    day = after.replace(day=r.randint(1, 28))
    if key not in world.pay:
        approve(r, world, press, key, day, salaries, False)
    for who in range(len(STAFF)):
        if who not in world.pay[key]["paid"] and r.random() < 0.6:
            press(day, f"/pay/{key}/paid/pay-{who + 1}", {"paid": True})
            world.pay[key]["paid"][who] = day
    # A bill of the next month is no part of this one.
    if len(world.bills) < len(SUPPLIERS) and r.random() < 0.5:
        total, b = amount(r), len(world.bills)
        text = (
            f"Supplier: Toko {SUPPLIERS[b]}\nNumber: N-{number}-{b}\nDate: {day}\n"
            f"Due: {day + datetime.timedelta(days=14)}\nBarang {SUPPLIERS[b]}; 1 pcs; {total}"
        )
        press(day, "/bills", {"text": text}, save=f"bill{b}")
        world.bills.append([day, total, []])
    for b, (_, total, payments) in enumerate(world.bills):
        open_ = total - sum(a for _, a, back in payments if not back)
        if open_ and r.random() < 0.5:
            press(day, f"/bills/{{bill{b}}}", {"pay": open_})
            payments.append([day, open_, False])
    expect = {key: world.page(key, end), month_of(after): world.page(month_of(after), after_end)}
    return {"story": number, "start": at(start, False), "ops": ops, "expect": expect}


def approve(r, world, press, key, day, salaries, late):
    """Lines that take advances off, then the yes."""
    people = []
    for who, salary in enumerate(salaries):
        bonus = r.choice([0, 0, r.randint(1, 500) * 1_000])
        cut = r.choice([0, 0, r.randint(1, 500) * 500])
        cut = min(cut, salary)
        for kind, a in (("bonus", bonus), ("cut", cut)):
            if a:
                line = {"add_line": {"kind": kind, "amount": a, "reason": "Agreed"}}
                press(day, f"/pay/{key}/person/pay-{who + 1}", line, late=late)
        earned = salary + bonus - cut
        asked = 0
        if world.open_advance(who) > 0 and r.random() < 0.7:
            asked = world.open_advance(who)
            line = {"add_line": {"kind": "advance", "amount": asked, "reason": "Take it off"}}
            press(day, f"/pay/{key}/person/pay-{who + 1}", line, late=late)
        taken = min(asked, earned)
        people.append([earned - taken, taken])
    press(day, "approve", {"month": key}, late=late)
    world.pay[key] = {"approved": day, "people": people, "paid": {}}


if __name__ == "__main__":
    rng = random.Random(975)
    for number in range(MONTHS):
        print(json.dumps(month_story(rng, number), separators=(",", ":")))
