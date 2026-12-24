// The only page built into the app (T-PL-961): the one question of the first start, and the words
// when a folder cannot be opened. After that the window shows the program's own screens.
(function () {
  const WORDS = {
    en: {
      hello: "Welcome to Reeve",
      question: "How do you want to start?",
      practice: "Try it with a practice clock",
      recommended: "Recommended",
      practiceSays: "You can skip ahead in time to see what happens.",
      business: "Start for my business",
      businessSays: "Uses today's real date.",
      nothingSent: "Nothing real is sent in either: messages stay in a practice chat inside Reeve.",
      folders: "Each keeps its own folder in your home folder: Reeve-practice or Reeve.",
      stuck: "Reeve could not open",
      again: "Try again",
      choose: "Choose again",
      wait: "Opening…",
    },
    id: {
      hello: "Selamat datang di Reeve",
      question: "Mau mulai bagaimana?",
      practice: "Coba dengan jam latihan",
      recommended: "Disarankan",
      practiceSays: "Anda bisa melompat ke depan untuk melihat apa yang terjadi.",
      business: "Mulai untuk usaha saya",
      businessSays: "Memakai tanggal hari ini.",
      nothingSent:
        "Di kedua pilihan tidak ada yang benar-benar dikirim: pesan tetap di obrolan latihan di dalam Reeve.",
      folders: "Masing-masing punya folder sendiri di folder rumah Anda: Reeve-practice atau Reeve.",
      stuck: "Reeve tidak bisa membuka",
      again: "Coba lagi",
      choose: "Pilih lagi",
      wait: "Membuka…",
    },
  };
  const invoke = (command, args) => window.__TAURI__.core.invoke(command, args);
  const page = document.getElementById("page");
  const state = {
    lang: String(navigator.language || "").startsWith("id") ? "id" : "en",
    // Set only when the owner presses a language button: the program then speaks it too.
    pressed: null,
    problem: null,
    // True while the page is about a folder that could not be opened.
    stuck: false,
    last: "practice",
    busy: false,
  };

  function el(tag, text, className) {
    const node = document.createElement(tag);
    if (text) node.textContent = text;
    if (className) node.className = className;
    return node;
  }

  function button(className, onclick, ...parts) {
    const node = el("button", "", className);
    node.type = "button";
    node.disabled = state.busy;
    node.append(...parts);
    node.addEventListener("click", onclick);
    return node;
  }

  async function choose(kind) {
    state.busy = true;
    state.last = kind;
    draw();
    try {
      await invoke("choose", state.pressed ? { kind, language: state.pressed } : { kind });
    } catch (why) {
      state.busy = false;
      state.problem = why;
      state.stuck = true;
      draw();
    }
  }

  function draw() {
    const w = WORDS[state.lang];
    document.documentElement.lang = state.lang;
    const languages = el("div", "", "languages");
    for (const [lang, name] of [["en", "English"], ["id", "Bahasa Indonesia"]]) {
      const one = button("switch", () => { state.lang = lang; state.pressed = lang; draw(); }, el("span", name));
      one.setAttribute("aria-pressed", String(state.lang === lang));
      languages.append(one);
    }
    const parts = [languages, el("h1", state.stuck ? w.stuck : w.hello)];
    if (state.problem) {
      const words = el("p", state.problem[state.lang] || state.problem.en || String(state.problem), "problem");
      words.setAttribute("role", "alert");
      parts.push(words);
    }
    if (state.stuck) {
      parts.push(
        button("choice main", () => choose(state.last), el("span", w.again)),
        button("choice", () => { state.stuck = false; state.problem = null; draw(); }, el("span", w.choose)),
      );
    } else {
      parts.push(
        el("p", w.question),
        button("choice main", () => choose("practice"),
          el("span", w.recommended, "tag"), el("span", w.practice), el("span", w.practiceSays, "says")),
        button("choice", () => choose("business"),
          el("span", w.business), el("span", w.businessSays, "says")),
        el("p", w.nothingSent),
        el("p", w.folders, "quiet"),
      );
    }
    if (state.busy) parts.push(el("p", w.wait, "quiet"));
    page.replaceChildren(...parts);
  }

  draw();
  invoke("trouble").then((why) => {
    if (!why) return;
    state.problem = why;
    // The language pressed in an earlier run.
    state.lang = why.language || state.lang;
    state.last = why.kind;
    state.stuck = true;
    draw();
  });
})();
