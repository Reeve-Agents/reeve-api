import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { anchorLeaves, Ledger } from "@reeve/receipts";
import { expect, it } from "vitest";
import { FakeMeko, MekoWorkspace } from "../src/index";

it("BR-016: counts an audit receipt as an anchor leaf but not as a public decision", async () => {
  const ledger = new Ledger(join(mkdtempSync(join(tmpdir(), "reeve-count-")), "ledger.jsonl"));
  const ws = await MekoWorkspace.open(new FakeMeko(), { workspace: "fixture", ledger, env: {} });
  const agent = await ws.run("fixture-run").agent("builder", "Fixture");
  await agent.decide({ input: "example", output: { ok: true }, reasoning: "fixture", action: "compile" });
  ledger.append({ kind: "receipt", at: "2026-01-01T00:00:00Z", receipt_hash: "fixture-audit-receipt", run_id: "fixture-run", verdict: "pass" });
  expect(anchorLeaves(ledger.entries())).toHaveLength(2);
  expect(ws.decisions()).toHaveLength(1);
});
