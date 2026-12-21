import { createHash } from "node:crypto";
import { appendFileSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import { dirname } from "node:path";
import type { Receipt, Verdict } from "@reeve/core";

export function sha256(data: string | Buffer): string {
  return createHash("sha256").update(data).digest("hex");
}

/** Canonical JSON (sorted keys) so the same object always hashes the same. */
export function canonicalJson(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(canonicalJson).join(",")}]`;
  if (value && typeof value === "object") {
    const entries = Object.entries(value as Record<string, unknown>)
      .filter(([, v]) => v !== undefined)
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
    return `{${entries.map(([k, v]) => `${JSON.stringify(k)}:${canonicalJson(v)}`).join(",")}}`;
  }
  return JSON.stringify(value);
}

export function hashFiles(files: Record<string, string>): { root: string; files: Record<string, string> } {
  const hashed: Record<string, string> = {};
  for (const path of Object.keys(files).sort()) hashed[path] = sha256(files[path]!);
  return { root: sha256(canonicalJson(hashed)), files: hashed };
}

export function buildReceipt(input: {
  runId: string;
  rulebook: unknown;
  code: Record<string, string>;
  data: unknown;
  results: unknown;
  verdict: Verdict["status"];
  now?: Date;
}): Receipt {
  const code = hashFiles(input.code);
  const body = {
    run_id: input.runId,
    created_at: (input.now ?? new Date()).toISOString(),
    rulebook_hash: sha256(canonicalJson(input.rulebook)),
    code_hash: code.root,
    data_hash: sha256(canonicalJson(input.data)),
    result_hash: sha256(canonicalJson(input.results)),
    verdict: input.verdict,
    files: code.files,
  };
  return { ...body, receipt_hash: sha256(canonicalJson(body)) };
}

/** Merkle root over leaf hashes (hex). Odd levels duplicate the last node. */
export function merkleRoot(leaves: string[]): string {
  if (leaves.length === 0) return sha256("");
  let level = leaves.map((l) => sha256(Buffer.from(l, "hex")));
  while (level.length > 1) {
    const next: string[] = [];
    for (let i = 0; i < level.length; i += 2) {
      const left = level[i]!;
      const right = level[i + 1] ?? left;
      next.push(sha256(Buffer.concat([Buffer.from(left, "hex"), Buffer.from(right, "hex")])));
    }
    level = next;
  }
  return level[0]!;
}

/** Inclusion proof: sibling hashes from leaf to root, with their side. */
export function merkleProof(leaves: string[], index: number): { sibling: string; side: "left" | "right" }[] {
  let level = leaves.map((l) => sha256(Buffer.from(l, "hex")));
  const proof: { sibling: string; side: "left" | "right" }[] = [];
  let i = index;
  while (level.length > 1) {
    const isRight = i % 2 === 1;
    const siblingIndex = isRight ? i - 1 : i + 1;
    proof.push({ sibling: level[siblingIndex] ?? level[i]!, side: isRight ? "left" : "right" });
    const next: string[] = [];
    for (let j = 0; j < level.length; j += 2) {
      const left = level[j]!;
      const right = level[j + 1] ?? left;
      next.push(sha256(Buffer.concat([Buffer.from(left, "hex"), Buffer.from(right, "hex")])));
    }
    level = next;
    i = Math.floor(i / 2);
  }
  return proof;
}

export function verifyProof(leaf: string, proof: { sibling: string; side: "left" | "right" }[], root: string): boolean {
  let node = sha256(Buffer.from(leaf, "hex"));
  for (const step of proof) {
    const pair = step.side === "left" ? [step.sibling, node] : [node, step.sibling];
    node = sha256(Buffer.concat(pair.map((h) => Buffer.from(h, "hex"))));
  }
  return node === root;
}

/**
 * What the owner decided when it was not a plain yes. An approval entry without `outcome` means
 * approved. Always read `outcome` before treating an approval entry as a yes.
 */
export type ApprovalOutcome = "declined" | "change_requested";

export type LedgerEntry =
  | { kind: "receipt"; seq: number; at: string; receipt_hash: string; run_id: string; verdict: string; score?: number; position?: string; planted?: number; caught?: number; suite_version?: string; prev: string; entry_hash: string }
  | ({ kind: "anchor"; seq: number; prev: string; entry_hash: string } & AnchorBody)
  | { kind: "approval"; seq: number; at: string; rulebook_id: string; receipt_hash: string; credential_id: string; outcome?: ApprovalOutcome; prev: string; entry_hash: string }
  | ({ kind: "operation"; seq: number; prev: string; entry_hash: string } & OperationBody)
  | ({ kind: "decision"; seq: number; prev: string; entry_hash: string } & DecisionBody)
  | ({ kind: "lifecycle"; seq: number; prev: string; entry_hash: string } & LifecycleBody);

/**
 * One agent turn traced in Meko. `trace_hash` commits to what Meko stores for that turn (input,
 * output, reasoning, plan, lookups), so an edit on either side shows up when the two are compared.
 * The entry's own `entry_hash` is the receipt hash written back into the Meko message metadata.
 */
export interface DecisionBody {
  at: string;
  workspace: string;
  run_id: string;
  agent: string;
  conversation_id: string;
  trace_hash: string;
  /** What was decided, in one word ("hold", "charge_fee", "approve", "publish", ...). */
  action?: string;
  /** Action class for the autonomy ladder, e.g. "reminder" or "deposit_bill". */
  action_class?: string;
  /** Who it is about, pseudonymised ("K03", "P1"), so "kenapa saya didenda?" can find it. */
  subject?: string;
}

/**
 * A Merkle root over the receipts so far. `anchor` is where it was published: "local-ledger" (this
 * file only) or a chain name; chain anchors also carry the transaction anyone can look up.
 */
export interface AnchorBody {
  at: string;
  merkle_root: string;
  leaves: number;
  anchor: string;
  chain_id?: number;
  tx?: string;
  from?: string;
  explorer?: string;
}

/** What the Operator did on a payment rail (or refused to do), so the track record covers live runs too. */
export interface OperationBody {
  at: string;
  operation_id: string;
  rail: string;
  event:
    | "invoice_created"
    | "payment_received"
    | "message_logged"
    /** Written and stored BEFORE a message or invoice is handed to a sender (write-ahead). What happened next is the entry that follows. */
    | "send_started"
    | "message_sent"
    /** A message the owner sends from their own WhatsApp: Reeve only made the link (channel "whatsapp_link"), nothing was sent. */
    | "message_prepared"
    /** The owner says they sent a prepared message. Reeve cannot see WhatsApp: this is the owner's word. */
    | "message_sent_by_owner"
    | "reply_received"
    | "reply_actioned"
    | "exception_raised"
    | "refund_issued"
    | "credit_kept"
    | "blocked"
    | "rules_upgraded";
  tenant?: string;
  amount?: number;
  ref?: string;
  /** For message events: how the message travels (e.g. "whatsapp_link"). */
  channel?: string;
  receipt_hash: string;
}

/**
 * A step of a run that is not a rail action: a schedule starting or being skipped, a validator check, the outbox
 * holding a message or taking it back. Rail actions stay `operation` events. Nothing here may carry personal data:
 * `reason` is a short code ("paused", "quiet_hours", "duplicate"), never free text.
 */
export interface LifecycleBody {
  at: string;
  run_id: string;
  event: "schedule_started" | "schedule_skipped" | "validator_passed" | "validator_failed" | "outbox_staged" | "outbox_undone";
  operation_id?: string;
  /** Short code, for example "paused", "quiet_hours" or "duplicate". Never free text. */
  reason?: string;
  receipt_hash?: string;
}

export type LedgerBody =
  | { kind: "receipt"; at: string; receipt_hash: string; run_id: string; verdict: string; score?: number; position?: string; planted?: number; caught?: number; suite_version?: string }
  | ({ kind: "anchor" } & AnchorBody)
  | { kind: "approval"; at: string; rulebook_id: string; receipt_hash: string; credential_id: string; outcome?: ApprovalOutcome }
  | ({ kind: "operation" } & OperationBody)
  | ({ kind: "decision" } & DecisionBody)
  | ({ kind: "lifecycle" } & LifecycleBody);

/**
 * Append-only, hash-chained local ledger (the track record).
 * Each entry commits to the previous entry's hash, so history cannot be rewritten silently.
 * An on-chain anchor (contracts/) will publish the Merkle roots recorded here.
 */
/** Where ledger entries live: a JSONL file by default, or any store that can list and append (e.g. Postgres). */
export interface LedgerBackend {
  entries(): LedgerEntry[];
  write(entry: LedgerEntry): void;
  /**
   * Resolves once every entry written so far is durable, and rejects while one cannot be stored.
   * Absent for stores that are durable as soon as `write` returns (the JSONL file).
   */
  flush?(): Promise<void>;
}

function fileBackend(path: string): LedgerBackend {
  return {
    entries: () =>
      existsSync(path)
        ? readFileSync(path, "utf8")
            .split("\n")
            .filter(Boolean)
            .map((l) => JSON.parse(l) as LedgerEntry)
        : [],
    write: (entry) => {
      mkdirSync(dirname(path), { recursive: true });
      appendFileSync(path, JSON.stringify(entry) + "\n");
    },
  };
}

/**
 * The leaves an anchor commits to: audited run receipts and, since the Meko crew, traced agent
 * decisions (by entry hash). Ledgers from before decisions existed give the same leaves as before.
 */
export function anchorLeaves(entries: LedgerEntry[]): string[] {
  return entries.flatMap((e) => (e.kind === "receipt" ? [e.receipt_hash] : e.kind === "decision" ? [e.entry_hash] : []));
}

export class Ledger {
  private readonly backend: LedgerBackend;

  constructor(target: string | LedgerBackend) {
    this.backend = typeof target === "string" ? fileBackend(target) : target;
  }

  entries(): LedgerEntry[] {
    return this.backend.entries();
  }

  append(body: LedgerBody): LedgerEntry {
    const all = this.entries();
    const last = all[all.length - 1];
    const prev = last ? last.entry_hash : "genesis";
    const seq = last ? last.seq + 1 : 0;
    const withLink = { ...body, seq, prev };
    const entry = { ...withLink, entry_hash: sha256(canonicalJson(withLink)) } as LedgerEntry;
    this.backend.write(entry);
    return entry;
  }

  /**
   * Waits until every appended entry is stored for good. A sender calls this after it appends the receipt and before
   * it hands anything to a recipient (write-ahead, gate 11): if it rejects, nothing is sent.
   */
  async durable(): Promise<void> {
    await this.backend.flush?.();
  }

  /** Recompute the chain; returns the first broken seq or null if intact. */
  verify(): number | null {
    let prev = "genesis";
    for (const e of this.entries()) {
      const { entry_hash, ...rest } = e;
      if (e.prev !== prev || sha256(canonicalJson(rest)) !== entry_hash) return e.seq;
      prev = entry_hash;
    }
    return null;
  }
}
