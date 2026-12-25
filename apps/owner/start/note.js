// A small window of the app (T-PL-968): the question before Reeve ends, and, once, what closing the
// window means. The words come from the app, which knows what would stand still.
(function () {
  const invoke = (command, args) => window.__TAURI__.core.invoke(command, args);
  const answer = (quit) => invoke("note_answer", { quit });

  function el(tag, text, className) {
    const node = document.createElement(tag);
    node.textContent = text;
    if (className) node.className = className;
    return node;
  }

  function button(text, className, quit) {
    const node = el("button", text, className);
    node.type = "button";
    node.addEventListener("click", () => answer(quit));
    return node;
  }

  invoke("note").then((note) => {
    if (!note) return;
    document.documentElement.lang = note.language;
    const stay = button(note.stay, "choice main middle", false);
    const parts = [el("h1", note.title), el("p", note.text), stay];
    if (note.quit) parts.push(button(note.quit, "choice middle", true));
    document.getElementById("page").replaceChildren(...parts);
    stay.focus();
  });
  // Escape changes nothing, like the first button.
  document.addEventListener("keydown", (e) => { if (e.key === "Escape") answer(false); });
})();
