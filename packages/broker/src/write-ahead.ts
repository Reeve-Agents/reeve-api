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
}

/**
 * Action keys kept on the operation record so a run that paused can be advanced again without sending twice.
 * `started`: the receipt exists, the send is not confirmed (a replay waits for it instead of writing a second one). `done`: the action went out (or was settled); replay skips it.
 * Both are cleared when the clock moves on, so they only ever cover one advance.
 */
export interface ActionKeys {
  started?: string[];
  done?: string[];
}

export const isDone = (keys: ActionKeys, key: string) => !!keys.done?.includes(key);

export function markDone(keys: ActionKeys, key: string) {
  if (!isDone(keys, key)) (keys.done ??= []).push(key);
}

export function clearKeys(keys: ActionKeys) {
  delete keys.started;
  delete keys.done;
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
