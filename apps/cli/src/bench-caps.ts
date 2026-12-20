export const TOTAL_CAP_USD = 2.5;
export const FIRST_BASELINE_STOP_USD = 0.3;
export const LLM_RUN_CAP = 30;
export const COST_PER_RUN_STOP_USD = 0.05;

export const benchmarkOverEstimate = (spent: number, last: number) => spent + last > TOTAL_CAP_USD;
export const firstBaselineTooCostly = (arm: string, run: number, fake: boolean, cost: number) =>
  arm === "baseline" && run === 1 && !fake && cost > FIRST_BASELINE_STOP_USD;
export const communityTooManyPlanned = (useLlm: boolean, runs: number) => useLlm && runs * 2 > LLM_RUN_CAP;
export const communityStop = (useLlm: boolean, cost: number | null, calls: number): string | null => {
  let stopped: string | null = null;
  if (useLlm && (cost ?? 0) > COST_PER_RUN_STOP_USD) stopped = `a run cost $${cost?.toFixed(4)} (> $${COST_PER_RUN_STOP_USD})`;
  if (calls >= LLM_RUN_CAP) stopped = `LLM run cap ${LLM_RUN_CAP} reached`;
  return stopped;
};

/** Thrown when a paid model call would start after actual spend has reached the cap. */
export class SpendCapReached extends Error {}

/**
 * Hard cap on actual model spend (BR-020). Call `check()` before every paid model call and `add()` with
 * each call's real cost. No new call starts once spend has reached the cap; a call already in flight can
 * still finish, so the total can pass the cap by at most that one call.
 */
export class SpendGuard {
  spent = 0;
  constructor(readonly capUsd = TOTAL_CAP_USD) {}
  check(): void {
    if (this.spent >= this.capUsd) throw new SpendCapReached(`US$${this.capUsd} cap reached (actual spend $${this.spent.toFixed(4)})`);
  }
  add(usd: number): void {
    this.spent += usd;
  }
}
