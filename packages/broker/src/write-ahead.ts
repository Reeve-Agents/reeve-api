import type { SendCheckDetails } from "@reeve/core";
import type { OperationBody } from "@reeve/receipts";

/**
 * Write-ahead (gate 11, BR-016, D-09): the receipt for an outgoing message or invoice is written and stored BEFORE
 * the call goes to the sender. If it cannot be stored, nothing is sent, the run stops, and the action stays held.
 */

/** What the owner reads when the ledger cannot take a receipt. */
export const LEDGER_PAUSED = "Reeve could not record this. Paused.";

export class LedgerWriteError extends Error {
  constructor() {
    super(LEDGER_PAUSED);
    this.name = "LedgerWriteError";
  }
}

type Body = Omit<OperationBody, "at" | "operation_id" | "rail" | "receipt_hash">;

/** The part of the deps this needs. `durable` waits until every receipt so far is stored; without it, `record` is the only guarantee. */
export interface WriteAheadDeps {
  record: (body: Body) => void;
  durable?: () => Promise<void>;
  /** Hands the operation record to storage (the same call the operators already make after a change). */
  save?: () => void;
  /** Waits until the latest saved state is stored. Without it, a crash can lose the `sending` mark. */
  savedState?: () => Promise<void>;
}

/**
 * Action keys kept on the operation record so a run that paused can be advanced again without sending twice.
 * `started`: the receipt is stored (a replay waits for it instead of writing a second one); the call may never have been made.
 * `sending`: the call is about to go out and this mark is already stored (BL-019). If the run stops before `done`, nobody knows
 * whether it was delivered. `done`: the action went out (or was settled); replay skips it.
 * All three are cleared when the clock moves on, so they only ever cover one advance.
 */
export interface ActionKeys {
  started?: string[];
  sending?: string[];
  done?: string[];
  sendSnapshots?: Record<string, { call: SendCheckDetails["call"]; ref: string; action?: { date: string; key: string; rule: string; amount?: number } }>;
}

/** What the owner is asked when a send may or may not have gone out. Plain words; the details stay in the receipts. */
export const WAS_IT_SENT = "Was this already sent?";

/** The call for this key was about to go out in an earlier run that never finished it: delivery is unknown. */
export const isUncertain = (keys: ActionKeys, key: string) => !!keys.sending?.includes(key) && !isDone(keys, key);

export const isDone = (keys: ActionKeys, key: string) => !!keys.done?.includes(key);

export function markDone(keys: ActionKeys, key: string) {
  if (!isDone(keys, key)) (keys.done ??= []).push(key);
}

export function clearKeys(keys: ActionKeys) {
  delete keys.started;
  delete keys.sending;
  delete keys.done;
  delete keys.sendSnapshots;
}

/**
 * Record the intent to send under `key`, then wait until it is stored. A retry after a failed store does not append a
 * second receipt for the same action; it only waits for the first one. Any failure is a `LedgerWriteError`.
 */
export async function recordFirst(keys: ActionKeys, deps: WriteAheadDeps, key: string, body: Omit<Body, "event">): Promise<void> {
  try {
    if (!keys.started?.includes(key)) {
      deps.record({ event: "send_started", ...body });
      (keys.started ??= []).push(key);
    }
    await deps.durable?.();
  } catch {
    throw new LedgerWriteError();
  }
}

/**
 * Mark the action as "about to be sent" and wait until that mark is stored. A crash right after the call then leaves a trace,
 * so the replay asks the owner instead of sending a second time. If the mark cannot be stored, nothing is sent and the mark is removed again.
 */
export async function markSending(keys: ActionKeys, deps: WriteAheadDeps, key: string, snapshot?: NonNullable<ActionKeys["sendSnapshots"]>[string]): Promise<void> {
  if (keys.sending?.includes(key)) return;
  if (snapshot) (keys.sendSnapshots ??= {})[key] = structuredClone(snapshot);
  (keys.sending ??= []).push(key);
  try {
    deps.save?.();
    await deps.savedState?.();
  } catch {
    keys.sending = keys.sending.filter((k) => k !== key);
    if (keys.sendSnapshots) delete keys.sendSnapshots[key];
    try {
      deps.save?.();
    } catch {
      /* the original failure is what the owner needs to hear about */
    }
    throw new LedgerWriteError();
  }
}

export type SendCheckChoice = "already_sent" | "send_again";
const HOLD_TTL = 24 * 60 * 60 * 1000;

/** Claim an owner answer before any external call. Missing legacy context fails closed. */
export async function settleSendCheck(
  item: { kind: string; status: "open" | "approved" | "declined" | "noted" | "kept_as_credit" | "refunded"; sendCheck?: SendCheckDetails },
  choice: SendCheckChoice, approved: boolean, keys: ActionKeys, doneKey: string, deps: WriteAheadDeps, now: Date,
): Promise<boolean> {
  if (item.kind !== "send_check" || item.status !== "open") throw new Error("This question is no longer open");
  if (!approved) throw new Error("Owner approval is required");
  if (choice !== "already_sent" && choice !== "send_again") throw new Error("Choose a valid answer");
  const details = item.sendCheck;
  const created = details ? Date.parse(details.createdAt) : NaN;
  if (!details || !Number.isFinite(created) || now.getTime() < created || now.getTime() - created >= HOLD_TTL) {
    item.status = "declined";
    deps.record({ event: "blocked", ref: "Send check expired or has no recoverable details" });
    deps.save?.();
    await deps.durable?.();
    await deps.savedState?.();
    return false;
  }
  if (choice === "send_again" && (!deps.savedState || !deps.durable)) throw new LedgerWriteError();
  item.status = "noted"; // Claims the answer before the first await, preventing repeat clicks in this process.
  deps.record({ event: "message_logged", ref: choice === "already_sent" ? "Owner confirmed the earlier send" : "Owner approved one retry" });
  if (choice === "already_sent") markDone(keys, doneKey);
  deps.save?.();
  await deps.durable?.();
  await deps.savedState?.();
  return choice === "send_again";
}
