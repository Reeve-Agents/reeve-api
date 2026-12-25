// The safe copy of the records (T-UX-964). The recovery code is held in memory only while it is on
// the screen. It is never stored, and once it was written down it is gone from the page.
import { h } from "./ui.js";

const PATH = "/backup";

const button = (c, keep, label, act, main) =>
  h("button", { type: "button", class: main ? "btn btn-main" : "btn", "data-keep": keep, disabled: c.locked, onclick: act }, label);

const refusal = (c, id) => c.problem?.id === id && h("p", { class: "problem", role: "alert" }, c.problem.text);

const field = (c, id, label, attrs) =>
  h("div", { class: "field" }, h("label", { for: id }, label),
    h("input", { id, "data-keep": id, type: "text", autocomplete: "off", spellcheck: "false", ...attrs }));

/** What a box holds, or a refusal in words when it is empty. */
function filled(c, id, box, missing) {
  const written = (c.value(box) || "").trim();
  if (!written) c.refuse(id, missing, box);
  return written;
}

/** Makes a code and keeps it for this screen. */
async function makeCode(c, id, body) {
  const done = await c.send(id, PATH, body, body.owner_code ? ["copy-owner-code"] : []);
  if (done?.code) c.keepCode(done.code);
}

/** "Is this your only Reeve?" */
const question = (c, q) =>
  h("div", { class: "card" },
    h("h2", {}, q.question),
    refusal(c, "only"),
    q.options.map((o) =>
      button(c, o.answer, o.label, () => c.send("only", PATH, { only_reeve: o.answer === "only_reeve_yes" }), o.recommended)));

const later = (c) => button(c, "copy-later", c.w.backup.later, () => c.send("later", PATH, { later: true }));

/** The one thing the day says about the copies, the most urgent first. */
export function backupLine(view, c) {
  if (!view) return null;
  const { w } = c;
  const open = (label) => button(c, "copy-open", label, () => c.go("backup"), true);
  if (view.question) return question(c, view.question);
  if (view.mode === "retired") return h("p", { class: "problem" }, view.message);
  if (view.mode === "late")
    return h("div", { class: "attend stack" }, h("p", {}, view.message), open(w.backup.choose));
  if (view.mode === "off" && view.asks)
    return h("div", { class: "card" }, h("p", {}, view.message), refusal(c, "later"), open(w.backup.setUp), later(c));
  if (view.mode === "needs_code" || view.mode === "needs_typed_back")
    return h("div", { class: "attend stack" }, h("p", {}, w.backup.unfinished), open(w.backup.finish));
  if (view.check_due)
    return h("div", { class: "card" }, h("p", {}, w.backup.monthly), open(w.backup.checkNow));
  return null;
}

/** The code, shown this once. Every group stays on one line. */
function shown(view, c) {
  const { w } = c;
  const groups = c.recovery.split("-");
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, w.backup.yourCode),
    h("p", {}, w.backup.writeItDown),
    h("p", { class: "recovery" }, groups.map((group, i) => h("span", {}, i < groups.length - 1 ? `${group}-` : group))),
    h("p", { class: "attend" }, view.lost_code),
    button(c, "copy-written", w.backup.written, () => c.keepCode(null), true));
}

function folderForm(c, label) {
  const { w } = c;
  const use = () => {
    const folder = filled(c, "folder", "copy-folder", "needFolder");
    if (folder) return c.send("folder", PATH, { folder });
  };
  return [
    field(c, "copy-folder", w.backup.folder, {}),
    h("p", { class: "quiet" }, w.backup.folderHint),
    refusal(c, "folder"),
    button(c, "copy-use-folder", label, use, true),
  ];
}

const more = (keep, label, ...inside) =>
  h("details", { "data-keep": keep }, h("summary", {}, label), h("div", { class: "stack" }, inside));

/** Typing the code to see that it still opens the newest copy. */
function check(c) {
  const { w } = c;
  const run = async () => {
    const code = filled(c, "check", "copy-check", "needRecovery");
    // Gone from the box once it was right. A wrong one stays, to be put right.
    if (code && (await c.send("check", PATH, { check_code: code }))) c.fill("copy-check", "");
  };
  return [
    field(c, "copy-check", w.backup.code, { autocapitalize: "characters" }),
    refusal(c, "check"),
    button(c, "copy-run-check", w.backup.check, run),
  ];
}

function newCode(c) {
  const { w } = c;
  const make = () => {
    const owner_code = filled(c, "new-code", "copy-owner-code", "needCode");
    if (owner_code) return makeCode(c, "new-code", { new_code: true, owner_code });
  };
  return [
    h("p", { class: "quiet" }, w.backup.newCodeWhy),
    field(c, "copy-owner-code", w.code, { type: "password", inputmode: "numeric" }),
    refusal(c, "new-code"),
    button(c, "copy-new-code", w.backup.newCode, make),
  ];
}

/** The folder is there and the code was typed back: where the copies stand. */
function running(view, c) {
  const { w } = c;
  const late = view.mode === "late";
  return [
    h("p", { class: late ? "attend" : null }, view.message),
    view.question && question(c, view.question),
    view.warning && h("p", { class: "attend" }, view.warning),
    h("dl", { class: "facts" },
      h("dt", {}, w.backup.lastWorked), h("dd", {}, view.last_worked ? view.last_worked.text : w.backup.never),
      view.next_copy && [h("dt", {}, w.backup.next), h("dd", {}, view.next_copy.text)],
      h("dt", {}, w.backup.folder), h("dd", { class: "path" }, view.folder)),
    refusal(c, "now"),
    button(c, "copy-now", w.backup.now, () => c.send("now", PATH, { now: true })),
    late ? h("div", { class: "card" }, folderForm(c, w.backup.choose)) : more("copy-change", w.backup.change, folderForm(c, w.backup.useFolder)),
    view.check_due
      ? h("div", { class: "card" }, h("p", {}, w.backup.monthly), check(c))
      : more("copy-checking", w.backup.checkTitle, check(c)),
    view.copies.length > 0 && more("copy-kept", `${w.backup.kept} (${view.copies.length})`,
      h("ul", { class: "plain" }, view.copies.map((copy) => h("li", { class: "line" }, h("small", {}, copy.at.text), h("span", {}, `${copy.kb} KB`))))),
    more("copy-codes", w.backup.codes,
      h("ul", { class: "plain" }, view.codes.map((code) => h("li", { class: "line" }, h("span", {}, code.words)))),
      newCode(c)),
    h("p", { class: "quiet" }, view.lost_code),
  ];
}

function steps(view, c) {
  const { w } = c;
  // Said before the first copy, and before there is a code.
  const lost = h("p", { class: "attend" }, view.lost_code);
  if (view.mode === "retired") return [h("p", { class: "problem" }, view.message)];
  if (view.mode === "off")
    return [h("p", {}, view.message), lost, folderForm(c, w.backup.useFolder), view.asks && [refusal(c, "later"), later(c)]];
  if (view.mode === "needs_code")
    return [
      h("p", {}, view.message), lost, view.warning && h("p", { class: "attend" }, view.warning),
      refusal(c, "make"),
      button(c, "copy-make", w.backup.showCode, () => makeCode(c, "make", { make_code: true }), true),
      more("copy-change", w.backup.change, folderForm(c, w.backup.useFolder)),
    ];
  if (view.mode === "needs_typed_back") {
    const back = () => {
      const typed_back = filled(c, "typed", "copy-typed", "needRecovery");
      // Once it is right, this box is gone with what was in it.
      if (typed_back) return c.send("typed", PATH, { typed_back });
    };
    return [
      h("p", {}, view.message), lost,
      field(c, "copy-typed", w.backup.code, { autocapitalize: "characters" }),
      refusal(c, "typed"),
      button(c, "copy-type-back", w.backup.start, back, true),
      h("p", { class: "quiet" }, w.backup.notWritten),
      refusal(c, "make"),
      button(c, "copy-make", w.backup.another, () => makeCode(c, "make", { make_code: true })),
    ];
  }
  return running(view, c);
}

export function backup(view, c) {
  if (c.recovery) return shown(view, c);
  return h("section", { class: "stack" }, h("h1", { tabindex: "-1" }, c.w.screen.backup), steps(view, c),
    // What does not work yet is said, so that nobody counts on it.
    view.mode !== "retired" && h("p", { class: "quiet" }, c.w.backup.noRestore));
}
