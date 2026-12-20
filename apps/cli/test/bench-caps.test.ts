import { describe, expect, it } from "vitest";
import { benchmarkOverEstimate, communityStop, communityTooManyPlanned, firstBaselineTooCostly } from "../src/bench-caps";

describe("BR-020: benchmark and community stop checks", () => {
  it("BR-020: stops before a run when the prior-cost estimate exceeds the budget", () => {
    const fakeCalls: number[] = [];
    for (const spent of [2, 2.3, 2.4]) {
      if (benchmarkOverEstimate(spent, 0.2)) break;
      fakeCalls.push(spent);
    }
    expect(fakeCalls).toEqual([2, 2.3]);
    expect(benchmarkOverEstimate(2.3, 0.2)).toBe(false);
    expect(firstBaselineTooCostly("baseline", 1, false, 0.31)).toBe(true);
    expect(firstBaselineTooCostly("baseline", 1, true, 0.31)).toBe(false);
  });
  it("BR-020: stops community runs at 30 calls and after an expensive run", () => {
    expect(communityTooManyPlanned(true, 16)).toBe(true);
    expect(communityTooManyPlanned(true, 15)).toBe(false);
    let calls = 0;
    while (calls < 50) {
      calls++;
      if (communityStop(true, 0.01, calls)) break;
    }
    expect(calls).toBe(30);
    expect(communityStop(true, 0.051, 1)).toContain("a run cost");
    expect(communityStop(true, 0.05, 1)).toBeNull();
  });
});
