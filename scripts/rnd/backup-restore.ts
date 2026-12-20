/** Synthetic-only local restore demonstration. Does not connect to a database. */
import { strict as assert } from 'node:assert';
import { copyFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { Ledger, sha256 } from '../../packages/receipts/src/index.js';

const dir = mkdtempSync(join(tmpdir(), 'reeve-synthetic-restore-'));
try {
  const original = join(dir, 'original.jsonl');
  const archive = join(dir, 'archive.jsonl');
  const restored = join(dir, 'restored.jsonl');
  const ledger = new Ledger(original);
  ledger.append({ kind: 'receipt', at: 'synthetic', receipt_hash: sha256('draft'), run_id: 'synthetic-a', verdict: 'pass' });
  ledger.append({ kind: 'receipt', at: 'synthetic', receipt_hash: sha256('review'), run_id: 'synthetic-b', verdict: 'pass' });
  const originalEntries = ledger.entries();
  assert.equal(ledger.verify(), null);
  const expectedHead = originalEntries.at(-1)!.entry_hash;
  const expectedCount = originalEntries.length;
  copyFileSync(original, archive);
  copyFileSync(archive, restored);
  const restoredLedger = new Ledger(restored);
  const entries = restoredLedger.entries();
  assert.equal(restoredLedger.verify(), null);
  assert.equal(entries.length, expectedCount);
  assert.equal(entries.at(-1)?.entry_hash, expectedHead);
  assert.equal(readFileSync(restored, 'utf8'), readFileSync(original, 'utf8'));
  const first = JSON.parse(readFileSync(restored, 'utf8').split('\n')[0]!);
  first.verdict = 'altered';
  writeFileSync(restored, JSON.stringify(first) + '\n' + JSON.stringify(entries[1]) + '\n');
  assert.equal(restoredLedger.verify(), 0);
  console.log(`Synthetic restore: ${expectedCount} entries, verified; changed entry detected.`);
} finally {
  rmSync(dir, { recursive: true, force: true });
}
