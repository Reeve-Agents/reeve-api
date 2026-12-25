import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { describe, expect, it } from "vitest";

// The small window of the app (T-PL-968), run as shipped: what it draws, and what each button says.
const SCRIPT = fs.readFileSync(path.resolve(import.meta.dirname, "../start/note.js"), "utf8");

type Node = { tag: string; textContent: string; press?: () => void; focused?: boolean };

async function show(note: unknown) {
  const answers: unknown[] = [];
  const drawn: Node[] = [];
  let key: (e: { key: string }) => void = () => {};
  const make = (tag: string) => {
    const node = {
      tag,
      textContent: "",
      addEventListener: (_: string, run: () => void) => { (node as Node).press = run; },
      focus: () => { (node as Node).focused = true; },
    };
    return node;
  };
  const document = {
    documentElement: { lang: "" },
    createElement: make,
    getElementById: () => ({ replaceChildren: (...parts: Node[]) => drawn.push(...parts) }),
    addEventListener: (_: string, run: typeof key) => { key = run; },
  };
  const invoke = async (command: string, args?: unknown) => {
    if (command === "note") return note;
    answers.push([command, args]);
  };
  vm.runInNewContext(SCRIPT, { document, window: { __TAURI__: { core: { invoke } } } });
  await new Promise((done) => setTimeout(done, 0));
  return { answers, drawn, document, escape: () => key({ key: "Escape" }) };
}

const QUIT = { language: "id", title: "Keluar dari Reeve?", text: "2 otomatisasi berhenti.", stay: "Biarkan berjalan", quit: "Keluar dari Reeve" };
const buttons = (drawn: Node[]) => drawn.filter((n) => n.tag === "button");

describe("the small window of the app", () => {
  it("puts staying first, with the focus, and quits only on the other button", async () => {
    const seen = await show(QUIT);
    expect(seen.document.documentElement.lang).toBe("id");
    expect(seen.drawn.map((n) => n.textContent)).toEqual([QUIT.title, QUIT.text, QUIT.stay, QUIT.quit]);
    const [stay, quit] = buttons(seen.drawn) as [Node, Node];
    expect([stay.focused, quit.focused]).toEqual([true, undefined]);
    stay.press!();
    seen.escape();
    quit.press!();
    expect(seen.answers).toEqual([false, false, true].map((quit) => ["note_answer", { quit }]));
  });

  it("has one button when there is nothing to choose, and draws nothing without words", async () => {
    const said = await show({ ...QUIT, quit: null });
    expect(buttons(said.drawn)).toHaveLength(1);
    expect((await show(null)).drawn).toEqual([]);
  });
});
