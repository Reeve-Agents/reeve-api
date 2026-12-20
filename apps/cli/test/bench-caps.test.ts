import { describe, expect, it } from "vitest";
import { SpendCapReached, SpendGuard, TOTAL_CAP_USD, benchmarkOverEstimate, communityStop, communityTooManyPlanned, firstBaselineTooCostly } from "../src/bench-caps";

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
  it("BR-020: the hard spend guard starts no paid call once actual spend reaches US$2.50", () => {
    const guard = new SpendGuard();
    expect(guard.capUsd).toBe(TOTAL_CAP_USD);
    let calls = 0;
    const fakeCall = (usd: number) => {
      guard.check();
      calls++;
      guard.add(usd);
    };
    expect(() => {
      for (let i = 0; i < 100; i++) fakeCall(0.3);
    }).toThrow(SpendCapReached);
    // 9 calls reach $2.70; the 10th never starts. Overshoot is at most the last call.
    expect(calls).toBe(9);
    expect(guard.spent).toBeCloseTo(2.7);
    expect(guard.spent - TOTAL_CAP_USD).toBeLessThan(0.3);
  });
  it("BR-020: the hard spend guard lets calls through below the cap", () => {
    const guard = new SpendGuard(1);
    guard.add(0.99);
    expect(() => guard.check()).not.toThrow();
    guard.add(0.01);
    expect(() => guard.check()).toThrow(SpendCapReached);
  });
});
