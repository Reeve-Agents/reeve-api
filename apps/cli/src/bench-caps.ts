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
