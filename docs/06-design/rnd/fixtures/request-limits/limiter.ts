// Prototype per-address limiter for the request-limits spike (T-RD-032). It lives here, not in apps/api:
// nothing in the product changes. One address and one route class share a sliding window log.
export type Window = { sec: number; max: number };
export type Rules = Record<string, Window[]>;

/** The proposal under test (see findings/request-limits.md). Values are a proposal, not a decision. */
export const PROPOSED: Rules = {
  health: [{ sec: 10, max: 30 }],
  read: [{ sec: 10, max: 20 }, { sec: 60, max: 60 }],
  verify: [{ sec: 10, max: 10 }, { sec: 60, max: 30 }],
  ask: [{ sec: 10, max: 3 }, { sec: 60, max: 6 }, { sec: 86_400, max: 30 }],
  authPasskey: [{ sec: 60, max: 10 }, { sec: 3_600, max: 60 }],
  authEmail: [{ sec: 600, max: 3 }, { sec: 86_400, max: 10 }],
};

/** Which route class a public path belongs to (null: not limited here). */
export function classOf(method: string, path: string): string | null {
  if (path === "/api/health") return "health";
  if (path === "/api/meko/public/ask") return "ask";
  if (path.startsWith("/api/auth/email/")) return "authEmail";
  if (path.startsWith("/api/auth/passkey/")) return "authPasskey";
  const m = path.match(/^\/api\/meko\/public\/(status|decisions|report|report\.html|shared)(\/.*)?$/);
  if (!m) return null;
  return m[1] === "decisions" && m[2] ? "verify" : "read";
}

export class Limiter {
  private hits = new Map<string, number[]>();
  refused = 0;
  allowed = 0;
  constructor(
    private rules: Rules = PROPOSED,
    private now: () => number = Date.now,
  ) {}

  /** Seconds to wait when refused, or 0 when the call may go on (and is counted). */
  check(address: string, cls: string): number {
    const wins = this.rules[cls];
    if (!wins) return 0;
    const t = this.now();
    const key = `${cls}|${address}`;
    const log = (this.hits.get(key) ?? []).filter((x) => t - x < Math.max(...wins.map((w) => w.sec)) * 1000);
    for (const w of wins) {
      const inside = log.filter((x) => t - x < w.sec * 1000);
      if (inside.length >= w.max) {
        this.hits.set(key, log);
        this.refused++;
        return Math.max(1, Math.ceil((inside[0]! + w.sec * 1000 - t) / 1000));
      }
    }
    log.push(t);
    this.hits.set(key, log);
    this.allowed++;
    return 0;
  }

  /** Forget addresses that have been quiet for a day, so the table cannot grow without bound. */
  sweep() {
    const t = this.now();
    for (const [k, log] of this.hits) if (!log.length || t - log[log.length - 1]! > 86_400_000) this.hits.delete(k);
  }
  size() {
    return this.hits.size;
  }
}
