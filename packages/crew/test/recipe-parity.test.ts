// T-AG-807: the Builder compiles confirmed recipes into a Rust candidate (crates/reeve-builder/src/candidate.rs). This test
// asks the TypeScript rent reminder rule (reminderDue in ../src/tagihan.ts, card R2 of fixtures/kos-melati/rulebook.json)
// which days a reminder goes out, and checks the answer against docs/06-design/rnd/fixtures/recipe-parity/cases.json.
// The Rust twin (crates/reeve-builder/tests/recipe_parity.rs) compiles the same recipes and must decide the same on every
// bill and day. Only the clock is faked: every date below is a fixed text, nothing reads the real time.
// To rewrite the file after a deliberate rule change:
//   REEVE_UPDATE_FIXTURES=1 npx vitest run packages/crew/test/recipe-parity.test.ts
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { KOS_RENT_CARDS, kosDueDate, reminderDue, type RentCards } from "../src/tagihan";

const root = join(__dirname, "../../..");
const file = join(root, "docs/06-design/rnd/fixtures/recipe-parity/cases.json");
const rulebook = JSON.parse(readFileSync(join(root, "fixtures/kos-melati/rulebook.json"), "utf8")) as {
  cards: { id: string; type: string; days_after_due?: number[] }[];
};

/** The owner's words for "this many days late", as the recipe condition list understands them. */
const LATE_PHRASE: Record<number, string> = { 1: "1 day late", 3: "3 days late", 10: "10 days late" };
const FROM = -15;
const TO = 20;

const addDays = (date: string, n: number): string => new Date(Date.parse(date) + n * 86_400_000).toISOString().slice(0, 10);

function build() {
  const r2 = rulebook.cards.find((c) => c.id === "R2");
  const rulebookDays = r2?.days_after_due ?? [];
  const sets = [
    { name: "kos-melati rulebook card R2", reminder_days: rulebookDays },
    { name: "one late day and one more", reminder_days: [1, 3] },
  ].map((s) => {
    const cards: RentCards = { ...KOS_RENT_CARDS, reminder_days: s.reminder_days };
    const recipes = s.reminder_days.map((n) => ({
      name: `Reminder day ${n}`,
      conditions: [LATE_PHRASE[n] ?? (() => { throw new Error(`no phrase for day ${n}`); })(), "still unpaid"],
    }));
    const cases = ["2026-11", "2026-12", "2028-02"].flatMap((period) =>
      [false, true].map((paid) => {
        const due = kosDueDate(period);
        const remind_on: number[] = [];
        for (let off = FROM; off <= TO; off++) if (reminderDue({ paid, due }, addDays(due, off), cards)) remind_on.push(off);
        return { due, paid, from: FROM, to: TO, remind_on };
      }),
    );
    return { name: s.name, reminder_days: s.reminder_days, recipes, cases };
  });
  return { note: "Days are counted from the due date: negative is before, positive is late. Written by packages/crew/test/recipe-parity.test.ts.", sets };
}

describe("Recipe candidate parity fixture (T-AG-807)", () => {
  it("matches what the TypeScript reminder rule says today", () => {
    const built = `${JSON.stringify(build(), null, 2)}\n`;
    if (process.env.REEVE_UPDATE_FIXTURES) writeFileSync(file, built);
    expect(readFileSync(file, "utf8")).toBe(built);
  });

  it("uses the same reminder days as the approved rulebook and the live rent cards", () => {
    const [kos] = build().sets;
    expect(kos!.reminder_days).toEqual(KOS_RENT_CARDS.reminder_days);
    for (const c of kos!.cases) expect(c.remind_on).toEqual(c.paid ? [] : kos!.reminder_days);
  });
});
