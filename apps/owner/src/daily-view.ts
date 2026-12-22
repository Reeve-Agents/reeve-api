/**
 * Native web UI renderer for Reeve's owner daily view (T-UX-906, D-07 Option B, KEP-19).
 *
 * Follows docs/06-design/ux/daily-view-style.md field-by-field using the typed Rust
 * `reeve_control::web_contract::WebView<DailyView>` contract (inc2.v1). Never a PWA (KEP-12).
 */

export type Lang = "english" | "indonesian";

export interface Choice {
  label: string;
  recommended: boolean;
}

export interface DecisionLine {
  version_hash: string;
  question: string;
  summary: string;
  deadline: number;
  can_approve: boolean;
}

export interface AttentionLine {
  text: string;
  receipt_link: string | null;
}

export interface HistoryLine {
  text: string;
  receipt_link: string;
}

export interface Prompt {
  question: string;
  options: Choice[];
}

export interface DailyView {
  owner: string;
  lang: Lang;
  title: string;
  summary_line: string;
  decisions: DecisionLine[];
  activity: HistoryLine[];
  attention: AttentionLine[];
  money_line: string;
  prompt: Prompt | null;
  default_line: string;
}

export interface ErrorPrompt {
  question: string;
  options: Choice[];
  reason: string;
  impact: string;
  risk: string;
  cost: string;
  default_line: string;
  undo_line: string;
}

export type WebView<T> =
  | {
      state: "loading";
      contract_version: string;
      installable_pwa: boolean;
      screen: string;
      lang: Lang;
      message: string;
      cancel_label: string;
      can_approve: boolean;
    }
  | {
      state: "offline";
      contract_version: string;
      installable_pwa: boolean;
      screen: string;
      lang: Lang;
      message: string;
      next_step: string;
      retry_label: string;
      can_approve: boolean;
      stale_note: string | null;
      cached: T | null;
    }
  | {
      state: "error";
      contract_version: string;
      installable_pwa: boolean;
      screen: string;
      lang: Lang;
      kind: string;
      message: string;
      next_step: string;
      retry_label: string | null;
      can_approve: boolean;
      prompt: ErrorPrompt | null;
    }
  | {
      state: "ready";
      contract_version: string;
      installable_pwa: boolean;
      screen: string;
      lang: Lang;
      can_approve: boolean;
      data: T;
    };

export interface DailyShellPayload {
  business_name: string;
  domain: string;
  scopes_restored: number;
  scope_warning: string | null;
  view: WebView<DailyView>;
}

const HEADINGS: Record<Lang, readonly [string, string, string, string]> = {
  english: ["Needs your decision", "Recent activity", "Needs attention", "Money"],
  indonesian: ["Perlu keputusan Anda", "Aktivitas terbaru", "Perlu perhatian", "Uang"],
};

const PROOF_LABEL: Record<Lang, string> = {
  english: "Proof",
  indonesian: "Bukti",
};

const APPROVE_LABEL: Record<Lang, string> = {
  english: "Approve with passkey",
  indonesian: "Setujui dengan passkey",
};

const WAIT_LABEL: Record<Lang, string> = {
  english: "Not yet",
  indonesian: "Belum dulu",
};

const SWITCH_LABEL: Record<Lang, string> = {
  english: "Bahasa ID",
  indonesian: "English",
};

export function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/** Only a receipt address of this app is ever linked: a link is data from outside too. */
function proofLink(href: string | null, text: string): string {
  return /^\/receipts\/[\w.:-]+$/.test(href ?? "")
    ? `<a class="o-foot" href="${escapeHtml(href ?? "")}">${escapeHtml(text)}</a>`
    : "";
}

function formatDeadlineWib(unixSeconds: number, lang: Lang): string {
  const wib = new Date((unixSeconds + 7 * 3600) * 1000);
  const monthsEn = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  const monthsId = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
  const months = lang === "indonesian" ? monthsId : monthsEn;
  const day = wib.getUTCDate();
  const mon = months[wib.getUTCMonth()] ?? "";
  const hh = String(wib.getUTCHours()).padStart(2, "0");
  const mm = String(wib.getUTCMinutes()).padStart(2, "0");
  return `${day} ${mon} ${hh}:${mm} WIB`;
}

function isMoneyUnavailable(moneyLine: string): boolean {
  const lower = moneyLine.toLowerCase();
  return lower.includes("unavailable") || lower.includes("tidak tersedia");
}

function renderReadyDailyView(view: DailyView, forceDisableApprove: boolean): string {
  const [decisionsHeading, activityHeading, attentionHeading, moneyHeading] = HEADINGS[view.lang];
  const proofText = PROOF_LABEL[view.lang];
  const approveText = APPROVE_LABEL[view.lang];
  const waitText = WAIT_LABEL[view.lang];
  const waiting = view.decisions.length > 0 || view.attention.length > 0;

  const parts: string[] = [];

  parts.push(`<h1 class="o-h">${escapeHtml(view.title)}</h1>`);

  if (waiting) {
    parts.push(`<div class="o-notice o-notice--static"><b>${escapeHtml(view.summary_line)}</b></div>`);
  } else {
    parts.push(`<section class="o-card"><p class="o-muted">${escapeHtml(view.summary_line)}</p></section>`);
  }

  if (view.prompt && !forceDisableApprove) {
    const buttons = view.prompt.options
      .map((opt, idx) => {
        const cls = opt.recommended ? "o-btn" : "o-btn o-btn--ghost";
        return `<button type="button" class="${cls}" data-action="prompt" data-index="${idx}">${escapeHtml(opt.label)}</button>`;
      })
      .join("");
    parts.push(
      `<section class="o-card" aria-label="${escapeHtml(view.prompt.question)}"><h2 class="o-h">${escapeHtml(view.prompt.question)}</h2><div class="o-actions">${buttons}</div></section>`
    );
  }

  if (view.decisions.length > 0) {
    const rows = view.decisions
      .map((d) => {
        const enabled = d.can_approve && !forceDisableApprove;
        const disabledAttr = enabled ? "" : " disabled";
        const deadlineLabel = formatDeadlineWib(d.deadline, view.lang);
        return [
          `<li class="o-flag">`,
          `<span class="o-flag__date">${escapeHtml(deadlineLabel)}</span>`,
          `<span class="o-flag__question">${escapeHtml(d.question)}</span>`,
          `<span class="o-flag__opts">${escapeHtml(d.summary)}</span>`,
          `<div class="o-actions">`,
          `<button type="button" class="o-btn" data-action="approve" data-version="${escapeHtml(d.version_hash)}"${disabledAttr}>${escapeHtml(approveText)}</button>`,
          `<button type="button" class="o-btn o-btn--ghost" data-action="decline" data-version="${escapeHtml(d.version_hash)}"${forceDisableApprove ? " disabled" : ""}>${escapeHtml(waitText)}</button>`,
          `</div>`,
          `</li>`,
        ].join("");
      })
      .join("");
    parts.push(
      `<section class="o-card" aria-label="${escapeHtml(decisionsHeading)}"><span class="o-label o-label--signal">${escapeHtml(decisionsHeading)}</span><ul class="o-list">${rows}</ul></section>`
    );
  }

  if (view.attention.length > 0) {
    const rows = view.attention
      .map((a) => {
        const link = proofLink(a.receipt_link, proofText);
        return `<li class="o-flag"><span>${escapeHtml(a.text)}</span>${link}</li>`;
      })
      .join("");
    parts.push(
      `<section class="o-card" aria-label="${escapeHtml(attentionHeading)}"><span class="o-label">${escapeHtml(attentionHeading)}</span><ul class="o-list">${rows}</ul></section>`
    );
  }

  if (view.activity.length > 0) {
    const rows = view.activity
      .map((h) => `<li><span>${escapeHtml(h.text)}</span>${proofLink(h.receipt_link, proofText)}</li>`)
      .join("");
    parts.push(
      `<section class="o-card" aria-label="${escapeHtml(activityHeading)}"><span class="o-label">${escapeHtml(activityHeading)}</span><ul class="o-list">${rows}</ul></section>`
    );
  }

  const moneyClass = isMoneyUnavailable(view.money_line) ? "o-muted" : "o-h";
  parts.push(
    `<section class="o-card" aria-label="${escapeHtml(moneyHeading)}"><span class="o-label">${escapeHtml(moneyHeading)}</span><p class="${moneyClass}">${escapeHtml(view.money_line)}</p></section>`
  );

  parts.push(`<p class="o-foot">${escapeHtml(view.default_line)}</p>`);

  return `<div class="o-stack">${parts.join("")}</div>`;
}

function renderNonReady(view: Exclude<WebView<DailyView>, { state: "ready" }>): string {
  if (view.state === "loading") {
    return `<div class="owner__empty" role="status"><p>${escapeHtml(view.message)}</p><button type="button" class="o-btn o-btn--ghost" data-action="cancel">${escapeHtml(view.cancel_label)}</button></div>`;
  }
  if (view.state === "offline") {
    const banner = `<p class="owner__error" role="alert">${escapeHtml(view.message)} ${escapeHtml(view.next_step)}</p>`;
    const stale = view.stale_note ? `<p class="o-muted">${escapeHtml(view.stale_note)}</p>` : "";
    const cachedHtml = view.cached ? renderReadyDailyView(view.cached, true) : "";
    return `<div class="o-stack">${banner}${stale}${cachedHtml}<button type="button" class="o-btn o-btn--ghost" data-action="retry">${escapeHtml(view.retry_label)}</button></div>`;
  }
  if (view.kind === "session_expired" && !view.prompt) {
    return `<div class="owner__empty" role="status"><p>${escapeHtml(view.message)}</p><p class="o-muted">${escapeHtml(view.next_step)}</p></div>`;
  }
  const errorBox = `<p class="owner__error" role="alert">${escapeHtml(view.message)} ${escapeHtml(view.next_step)}</p>`;
  const promptCard = view.prompt
    ? `<section class="o-card"><h2 class="o-h">${escapeHtml(view.prompt.question)}</h2><p class="o-muted">${escapeHtml(view.prompt.reason)}</p><div class="o-actions">${view.prompt.options
        .map((o, i) => `<button type="button" class="${o.recommended ? "o-btn" : "o-btn o-btn--ghost"}" data-action="error-prompt" data-index="${i}">${escapeHtml(o.label)}</button>`)
        .join("")}</div><p class="o-foot">${escapeHtml(view.prompt.default_line)}</p></section>`
    : "";
  return `<div class="o-stack">${errorBox}${promptCard}</div>`;
}

/** Render the full `.owner` shell HTML for `payload` in English or Indonesian. */
export function renderDailyViewHtml(payload: DailyShellPayload, statusMessage?: string): string {
  const lang = payload.view.lang;
  if (payload.view.installable_pwa) {
    throw new Error("KEP-12 violation: installable_pwa must remain false");
  }

  const warningHtml = payload.scope_warning
    ? `<p class="owner__error" role="alert">${escapeHtml(payload.scope_warning)}</p>`
    : "";

  const mainHtml =
    payload.view.state === "ready"
      ? renderReadyDailyView(payload.view.data, !payload.view.can_approve)
      : renderNonReady(payload.view);

  const statusHtml = statusMessage
    ? `<p class="o-foot" role="status" aria-live="polite">${escapeHtml(statusMessage)}</p>`
    : "";

  return [
    `<div class="owner" data-lang="${escapeHtml(lang)}">`,
    `<header class="owner__bar">`,
    `<div class="owner__title">`,
    `<span class="owner__brand">REEVE</span>`,
    `<span class="owner__biz">${escapeHtml(payload.business_name)}</span>`,
    `<span class="owner__domain">${escapeHtml(payload.domain)}</span>`,
    `</div>`,
    `<button type="button" class="owner__switch" data-action="toggle-lang">${escapeHtml(SWITCH_LABEL[lang])}</button>`,
    `</header>`,
    warningHtml,
    `<main class="owner__main">${mainHtml}${statusHtml}</main>`,
    `</div>`,
  ].join("");
}
