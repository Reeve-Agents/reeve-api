import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The safe copy (T-UX-964), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { backup, backupLine } = await load("backup.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
// What is read aloud or seen: the words, and everything a box or an attribute holds.
const everything = (node: Node) =>
  all(node).map((n) => [...Object.values(n.attrs).filter((v) => typeof v === "string"), ...n.children.filter((c) => typeof c !== "object")].join(" ")).join(" ");
const find = (screen: Node, keep: string) => all(screen).find((n) => n.tag === "button" && n.attrs["data-keep"] === keep);

const working = example("backup");
const late = example("backup-late");
const made = example("backup-code");
const CODE: string = made.en.code;

function context(lang = "en", answer: unknown = true) {
  const sent: [string, unknown][] = [];
  const box: Record<string, string> = {};
  const c = {
    sent,
    box,
    answer,
    w: WORDS[lang],
    recovery: null as string | null,
    problem: null,
    locked: false,
    value: (name: string) => box[name],
    fill: (name: string, value: string) => void (box[name] = value),
    send: async (_id: string, where: string, body: unknown) => (sent.push([where, body]), c.answer),
    refuse: (_id: string, word: string) => void sent.push(["refuse", word]),
    keepCode: (value: string | null) => void (c.recovery = value),
    go: (name: string) => void sent.push(["go", name]),
  };
  return c;
}

const press = async (c: ReturnType<typeof context>, screen: Node, keep: string) => {
  const found = find(screen, keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};

const off = { ...working.en, mode: "off", folder: null, asks: true, copies: [], codes: [] };

describe("the safe copy", () => {
  it("says before the first copy that a lost code opens nothing, and sends the folder", async () => {
    const c = context();
    const screen = backup(off, c) as Node;
    expect(everything(screen)).toContain(off.lost_code);
    await press(c, screen, "copy-use-folder");
    c.box["copy-folder"] = " /tmp/copies ";
    await press(c, screen, "copy-use-folder");
    await press(c, screen, "copy-later");
    expect(c.sent).toEqual([["refuse", "needFolder"], ["/backup", { folder: "/tmp/copies" }], ["/backup", { later: true }]]);
  });

  it("shows the code once, and nothing of it is left after it was written down", async () => {
    for (const lang of ["en", "id"]) {
      const c = context(lang, made[lang]);
      const view = { ...off, mode: "needs_code", asks: false };
      await press(c, backup(view, c) as Node, "copy-make");
      expect(c.recovery).toBe(CODE);
      const screen = backup({ ...view, mode: "needs_typed_back" }, c) as Node;
      const groups = all(screen).filter((n) => n.tag === "span").map((n) => n.children.join(""));
      expect(groups.join("")).toBe(CODE);
      // No box to type it back while it is still in sight.
      expect(all(screen).some((n) => n.tag === "input")).toBe(false);
      await press(c, screen, "copy-written");
      const after = everything(backup({ ...view, mode: "needs_typed_back" }, c) as Node);
      for (const group of CODE.split("-")) expect(after).not.toContain(group);
      expect(after).toContain(WORDS[lang].backup.start);
    }
  });

  it("takes the code typed back, and empties the box of the monthly check only when it was right", async () => {
    const c = context();
    c.box["copy-typed"] = CODE;
    await press(c, backup({ ...off, mode: "needs_typed_back" }, c) as Node, "copy-type-back");
    const due = { ...working.en, check_due: true };
    c.box["copy-check"] = CODE;
    c.answer = false;
    await press(c, backup(due, c) as Node, "copy-run-check");
    expect(c.box["copy-check"]).toBe(CODE);
    c.answer = true;
    await press(c, backup(due, c) as Node, "copy-run-check");
    expect(c.box["copy-check"]).toBe("");
    expect(c.sent).toEqual([["/backup", { typed_back: CODE }], ["/backup", { check_code: CODE }], ["/backup", { check_code: CODE }]]);
  });

  it("says when the last copy worked, and makes a new code only with the owner code", async () => {
    const c = context("en", made.en);
    const screen = backup(working.en, c) as Node;
    expect(everything(screen)).toContain(working.en.last_worked.text);
    await press(c, screen, "copy-now");
    await press(c, screen, "copy-new-code");
    c.box["copy-owner-code"] = "482915";
    await press(c, screen, "copy-new-code");
    expect(c.sent).toEqual([["/backup", { now: true }], ["refuse", "needCode"], ["/backup", { new_code: true, owner_code: "482915" }]]);
    expect(c.recovery).toBe(CODE);
  });

  it("puts one thing on the day, and nothing while the copies work", async () => {
    const c = context();
    expect(backupLine(working.en, c)).toBeNull();
    const line = backupLine({ ...late.en, question: null }, c) as Node;
    expect(everything(line)).toContain(late.en.message);
    await press(c, line, "copy-open");
    const asked = backupLine(late.en, c) as Node;
    await press(c, asked, "only_reeve_no");
    expect(c.sent).toEqual([["go", "backup"], ["/backup", { only_reeve: false }]]);
    expect(everything(backupLine(off, c) as Node)).toContain(WORDS.en.backup.setUp);
    expect(backupLine({ ...off, asks: false }, c)).toBeNull();
  });
});
