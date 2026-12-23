import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { beforeAll, describe, expect, it } from "vitest";
import { escapeHtml, renderDailyViewHtml, type DailyShellPayload } from "../src/daily-view.js";

const ROOT = path.resolve(import.meta.dirname, "../../..");
const OWNER_CSS = fs.readFileSync(path.join(ROOT, "apps/owner/src/owner.css"), "utf8");
const FRONTEND_HTML = fs.readFileSync(path.join(ROOT, "apps/owner/frontend/index.html"), "utf8");

let ownerAppBin = "";

function buildOwnerAppBinary(): string {
  const output = execFileSync(
    "cargo",
    [
      "build",
      "--locked",
      "-q",
      "-p",
      "reeve-control",
      "--bin",
      "reeve-owner-app",
      "--message-format=json",
    ],
    { cwd: ROOT, encoding: "utf8", timeout: 300_000 }
  );

  for (const line of output.split(/\r?\n/)) {
    if (!line.trim()) {
      continue;
    }
    const msg = JSON.parse(line) as {
      reason?: string;
      target?: { kind?: string[]; name?: string };
      executable?: string | null;
    };
    if (
      msg.reason === "compiler-artifact" &&
      msg.target?.name === "reeve-owner-app" &&
      msg.target.kind?.includes("bin") &&
      msg.executable
    ) {
      return msg.executable;
    }
  }

  throw new Error("cargo build did not report an executable path for reeve-owner-app");
}

function runRustOwnerApp(args: string[]): DailyShellPayload {
  if (!ownerAppBin) {
    throw new Error("reeve-owner-app binary was not built in beforeAll");
  }
  const out = execFileSync(ownerAppBin, args, { cwd: ROOT, encoding: "utf8" });
  return JSON.parse(out) as DailyShellPayload;
}

describe("T-UX-906 daily view style and contract parity", () => {
  beforeAll(() => {
    ownerAppBin = buildOwnerAppBinary();
  }, 300_000);
  it("keeps every reeve-web owner palette, typography, and size token from daily-view-style.md", () => {
    const requiredTokens = [
      "--o-bg: #000b16;",
      "--o-fill: #001f3f;",
      "--o-fill-2: #012a52;",
      "--o-neutral: #2a3b52;",
      "--o-label: #f6f7ed;",
      "--o-label-2: rgba(246, 247, 237, 0.66);",
      "--o-sep: rgba(246, 247, 237, 0.12);",
      "--o-accent: #dbe64c;",
      "--o-on-accent: #001f3f;",
      "--o-blue: #1e488f;",
      "--o-blue-text: #a9c1f2;",
      "--o-teal: #00545f;",
      "--o-bad: #c2413a;",
      "--o-bad-text: #ff9b94;",
      "#00101f",
      "#ffd9d9",
      "#3a1418",
      "#7d8a9c",
      '"Inter Tight", system-ui, sans-serif',
      '"JetBrains Mono", ui-monospace, monospace',
      "max-width: 560px;",
      "gap: 20px;",
      "border-radius: 14px;",
      "border-radius: 999px;",
      "min-height: 48px;",
      "min-height: 52px;",
      "outline: 3px solid var(--o-accent);",
    ];
    for (const token of requiredTokens) {
      expect(OWNER_CSS).toContain(token);
      expect(FRONTEND_HTML).toContain(token);
    }

    const requiredClasses = [
      ".owner",
      ".owner__bar",
      ".owner__biz",
      ".owner__main",
      ".owner__empty",
      ".owner__error",
      ".o-stack",
      ".o-card",
      ".o-label",
      ".o-label--signal",
      ".o-h",
      ".o-muted",
      ".o-foot",
      ".o-notice",
      ".o-list",
      ".o-flag",
      ".o-flag__date",
      ".o-flag__opts",
      ".o-actions",
      ".o-btn",
      ".o-btn--ghost",
      ".o-btn:disabled",
    ];
    for (const cls of requiredClasses) {
      expect(OWNER_CSS).toContain(cls);
      expect(FRONTEND_HTML).toContain(cls);
    }
  });

  it("never acts as a PWA (KEP-12)", () => {
    const lower = FRONTEND_HTML.toLowerCase();
    expect(lower).not.toContain('rel="manifest"');
    expect(lower).not.toContain("serviceworker");
    expect(lower).not.toContain("apple-mobile-web-app-capable");
  });

  it("renders synthetic busy day from Rust reeve-owner-app in English and Indonesian", () => {
    for (const [langFlag, expected] of [
      [
        "en",
        {
          title: "Your day",
          hDec: "Needs your decision",
          hAtt: "Needs attention",
          hAct: "Recent activity",
          hMon: "Money",
          proof: "Proof",
          approve: "Approve with passkey",
          wait: "Not yet",
          biz: "Mawar Boarding House",
        },
      ],
      [
        "id",
        {
          title: "Hari Anda",
          hDec: "Perlu keputusan Anda",
          hAtt: "Perlu perhatian",
          hAct: "Aktivitas terbaru",
          hMon: "Uang",
          proof: "Bukti",
          approve: "Setujui dengan passkey",
          wait: "Belum dulu",
          biz: "Kost Mawar",
        },
      ],
    ] as const) {
      const payload = runRustOwnerApp(["--day-json", "--lang", langFlag]);
      expect(payload.view.installable_pwa).toBe(false);
      expect(payload.view.state).toBe("ready");
      if (payload.view.state !== "ready") {
        throw new Error("expected ready");
      }

      const html = renderDailyViewHtml(payload);
      expect(html).toContain(`<div class="owner" data-lang="${payload.view.lang}">`);
      expect(html).toContain(`<span class="owner__biz">${expected.biz}</span>`);
      expect(html).toContain(`<h1 class="o-h">${expected.title}</h1>`);
      expect(html).toContain(`<div class="o-notice o-notice--static"><b>${payload.view.data.summary_line}</b></div>`);
      expect(html).toContain(expected.hDec);
      expect(html).toContain("o-label o-label--signal");
      expect(html).toContain("o-flag__date");
      expect(html).toContain("o-flag__opts");
      expect(html).toContain(expected.approve);
      expect(html).toContain(expected.wait);
      expect(html).toContain(expected.hAtt);
      expect(html).toContain(expected.hAct);
      expect(html).toContain(`>${expected.proof}</a>`);
      expect(html).toContain(expected.hMon);
      expect(html).toContain(`<p class="o-h">${payload.view.data.money_line}</p>`);
      expect(html).toContain(`<p class="o-foot">${payload.view.data.default_line}</p>`);

      // Field order matches daily-view-style.md: title -> notice -> prompt -> decisions -> attention -> activity -> money -> default_line.
      const order = [
        escapeHtml(expected.title),
        escapeHtml(payload.view.data.summary_line),
        escapeHtml(payload.view.data.prompt?.question ?? ""),
        escapeHtml(expected.hDec),
        escapeHtml(expected.hAtt),
        escapeHtml(expected.hAct),
        escapeHtml(expected.hMon),
        escapeHtml(payload.view.data.default_line),
      ];
      let prev = -1;
      for (const piece of order) {
        const idx = html.indexOf(piece);
        expect(idx).toBeGreaterThan(prev);
        prev = idx;
      }
    }
  });

  it("omits empty sections on quiet day and uses muted class for unavailable money", () => {
    const quiet = runRustOwnerApp(["--day-json", "--lang", "en", "--mode", "quiet"]);
    const quietHtml = renderDailyViewHtml(quiet);
    expect(quietHtml).toContain('<section class="o-card"><p class="o-muted">Nothing needs you today.</p></section>');
    expect(quietHtml).not.toContain("o-notice");
    expect(quietHtml).not.toContain("Needs your decision");
    expect(quietHtml).not.toContain("Needs attention");
    expect(quietHtml).not.toContain("Recent activity");

    const unavail = runRustOwnerApp(["--day-json", "--lang", "id", "--mode", "unavailable"]);
    const unavailHtml = renderDailyViewHtml(unavail);
    expect(unavailHtml).toContain('<p class="o-muted">Saldo: tidak tersedia saat ini</p>');
    expect(unavailHtml).not.toContain("Rp0");
  });

  it("shows unreadable scope warning when book_at_start fails closed on corrupt file", () => {
    const tmp = path.join(os.tmpdir(), `reeve-bad-scopes-${Date.now()}.json`);
    fs.writeFileSync(tmp, "{bad json", "utf8");
    try {
      const payload = runRustOwnerApp(["--day-json", "--lang", "id", "--scopes", tmp]);
      expect(payload.scopes_restored).toBe(0);
      expect(payload.scope_warning).toBeTruthy();
      const html = renderDailyViewHtml(payload);
      expect(html).toContain('<p class="owner__error" role="alert">');
      expect(html).toContain(payload.scope_warning!);
    } finally {
      fs.unlinkSync(tmp);
    }
  });

  it("disables approvals in offline/non-approvable states and escapes HTML safely", () => {
    const payload = runRustOwnerApp(["--day-json", "--lang", "en"]);
    if (payload.view.state !== "ready") {
      throw new Error("expected ready");
    }
    const offline: DailyShellPayload = {
      ...payload,
      business_name: `<script>alert("xss")</script>`,
      view: {
        state: "offline",
        contract_version: "inc2.v1",
        installable_pwa: false,
        screen: "daily_view",
        lang: "english",
        message: "You are offline. Nothing was approved or sent.",
        next_step: "Wait for a connection before approving or changing anything.",
        retry_label: "Try again",
        can_approve: false,
        stale_note: "Showing saved information from earlier. It may be out of date.",
        cached: payload.view.data,
      },
    };
    const html = renderDailyViewHtml(offline);
    expect(html).not.toContain("<script>");
    expect(html).toContain("&lt;script&gt;alert(&quot;xss&quot;)&lt;/script&gt;");
    expect(html).toContain("disabled");
  });

  it("renders loading and session-expired error states with can_approve false", () => {
    const loadingHtml = renderDailyViewHtml({
      business_name: "Mawar Boarding House",
      domain: "Boarding house",
      scopes_restored: 0,
      scope_warning: null,
      view: {
        state: "loading",
        contract_version: "inc2.v1",
        installable_pwa: false,
        screen: "daily_view",
        lang: "english",
        message: "Loading your day...",
        cancel_label: "Cancel",
        can_approve: false,
      },
    });
    expect(loadingHtml).toContain('class="owner__empty"');
    expect(loadingHtml).toContain("Loading your day...");

    const errHtml = renderDailyViewHtml({
      business_name: "Kost Mawar",
      domain: "Rumah kos",
      scopes_restored: 0,
      scope_warning: null,
      view: {
        state: "error",
        contract_version: "inc2.v1",
        installable_pwa: false,
        screen: "daily_view",
        lang: "indonesian",
        kind: "session_expired",
        message: "Sesi Anda berakhir. Tidak ada yang disetujui atau dikirim.",
        next_step: "Masuk lagi untuk melanjutkan.",
        retry_label: "Coba lagi",
        can_approve: false,
        prompt: {
          question: "Masuk lagi?",
          options: [
            { label: "Masuk", recommended: true },
            { label: "Nanti dulu", recommended: false },
          ],
          reason: "Sesi Anda sudah berakhir.",
          impact: "Anda dapat melanjutkan tinjauan.",
          risk: "Rendah.",
          cost: "Gratis",
          default_line: "Tidak ada yang berubah.",
          undo_line: "Tutup layar masuk.",
        },
      },
    });
    expect(errHtml).toContain('class="owner__error" role="alert"');
    expect(errHtml).toContain("Masuk lagi?");
    expect(errHtml).toContain('class="o-btn"');
  });

  it("wires Tauri 2 shell in apps/owner/src-tauri to book_at_start and non-PWA frontendDist", () => {
    const tauriConf = JSON.parse(
      fs.readFileSync(path.join(ROOT, "apps/owner/src-tauri/tauri.conf.json"), "utf8")
    ) as { productName: string; build: { frontendDist: string } };
    expect(tauriConf.productName).toBe("Reeve");
    expect(tauriConf.build.frontendDist).toBe("../frontend");

    const tauriLib = fs.readFileSync(path.join(ROOT, "apps/owner/src-tauri/src/lib.rs"), "utf8");
    expect(tauriLib).toContain("start_from_file");
    expect(tauriLib).toContain("get_daily_view");
    expect(tauriLib).toContain('WebviewUrl::App("index.html".into())');
  });
});
