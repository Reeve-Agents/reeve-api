import { Ledger, type LedgerEntry } from "@reeve/receipts";
import pg from "pg";
import type { Persistence } from "./persistence";
import { Store, type StoreData } from "./store";

/**
 * Hosted Postgres (Supabase, Neon) asks for TLS with `sslmode=require`. Node does not trust their CA by
 * default, so the connection is encrypted without verifying the certificate; `sslmode=disable` (or no
 * sslmode, e.g. a local Docker database) connects without TLS.
 */
function connection(url: string): pg.PoolConfig {
  const u = new URL(url);
  const mode = u.searchParams.get("sslmode");
  u.searchParams.delete("sslmode");
  return { connectionString: u.toString(), ssl: mode && mode !== "disable" ? { rejectUnauthorized: false } : undefined };
}

/**
 * Postgres persistence for a deployed API (DATABASE_URL). Stores and ledgers keep their data in memory
 * and stay synchronous; each workspace is loaded once, on its first request, and every change is
 * written back in order. Run a single replica: two processes would each hold their own copy.
 *
 *   reeve_docs    one row per document: "accounts" (the account index) and "ws:<id>" (a workspace's Store)
 *   reeve_ledger  one row per ledger entry, keyed by (workspace, seq), so each hash chain is append-only
 *
 * Row Level Security is on with no policies: Supabase's public Data API (anon/authenticated keys) cannot
 * read or write these tables. Only this server's database role can.
 *
 * Document snapshots are saved in the background and may be coalesced; a snapshot that failed is kept and retried. `Store.durable()`
 * waits for the latest one (BL-019: the "about to send" mark is stored before a call that cannot be repeated). Ledger rows are different (gate 11,
 * BL-018): a receipt must be stored before anything is sent. `Ledger.durable()` waits for every row, in order,
 * and rejects while the database cannot take one; nothing is dropped, and the next attempt retries from the
 * first row that failed.
 */
/** The few Postgres calls this file makes. `pg.Pool` fits it; tests pass a fake, so they never reach a database. */
export interface PgClient {
  query<T = unknown>(sql: string, params?: unknown[]): Promise<{ rows: T[] }>;
  end(): Promise<void>;
}

export async function openPostgres(url: string, client?: PgClient): Promise<Persistence> {
  const pool: PgClient = client ?? (new pg.Pool({ ...connection(url), max: 4 }) as unknown as PgClient);
  await pool.query(`
    create table if not exists reeve_docs (id text primary key, data jsonb not null, updated_at timestamptz not null default now());
    create table if not exists reeve_ledger (workspace text not null, seq integer not null, entry jsonb not null, at timestamptz not null default now(), primary key (workspace, seq));
    alter table reeve_docs enable row level security;
    alter table reeve_ledger enable row level security;
  `);

  // Document snapshots: one write at a time, in the order the API made them. A failure is logged and the next
  // snapshot replaces it. This queue never holds ledger rows, so a slow or failing snapshot cannot delay a receipt.
  let queue: Promise<unknown> = Promise.resolve();
  const enqueue = (label: string, fn: () => Promise<unknown>) => {
    queue = queue.then(fn).catch((e: unknown) => console.error(`postgres ${label} failed:`, e instanceof Error ? e.message : e));
  };

  // Saves come in bursts; per document, only the latest snapshot needs writing. A snapshot stays in `pending` until it is
  // stored, so a failed write is retried by the next save (or by `docDurable`) instead of being lost.
  const pending = new Map<string, string>();
  const scheduled = new Set<string>();
  const flushDoc = (id: string) => {
    if (scheduled.has(id)) return;
    scheduled.add(id);
    enqueue(`save ${id}`, async () => {
      scheduled.delete(id);
      const json = pending.get(id);
      if (json === undefined) return;
      await pool.query(
        "insert into reeve_docs (id, data, updated_at) values ($1, $2, now()) on conflict (id) do update set data = excluded.data, updated_at = now()",
        [id, json],
      );
      if (pending.get(id) === json) pending.delete(id);
    });
  };
  const saveDoc = (id: string, data: unknown) => {
    pending.set(id, JSON.stringify(data));
    flushDoc(id);
  };
  /** BL-019: wait until the latest snapshot of this document is stored; throws while it cannot be. */
  const docDurable = async (id: string) => {
    for (let attempt = 0; attempt < 2 && pending.has(id); attempt++) {
      flushDoc(id);
      await queue;
    }
    if (pending.has(id)) throw new Error(`postgres snapshot ${id} is not stored`);
  };
  const loadDoc = async <T>(id: string) => (await pool.query<{ data: T }>("select data from reeve_docs where id = $1", [id])).rows[0]?.data ?? null;

  // Ledger rows: kept in order until Postgres has them. A failed row stays first in line, so the stored chain
  // never has a gap. `on conflict do nothing` makes a retry safe when the first attempt did land but its answer was lost.
  const ledgerSinks: Array<() => Promise<void>> = [];
  const ledgerSink = (id: string, entries: LedgerEntry[]) => {
    const backlog: LedgerEntry[] = [];
    let chain: Promise<void> = Promise.resolve();
    const drain = async () => {
      while (backlog.length) {
        const entry = backlog[0]!;
        await pool.query("insert into reeve_ledger (workspace, seq, entry) values ($1, $2, $3) on conflict (workspace, seq) do nothing", [id, entry.seq, JSON.stringify(entry)]);
        backlog.shift();
      }
    };
    const flush = () => {
      const run = chain.then(drain);
      chain = run.catch(() => undefined);
      return run;
    };
    ledgerSinks.push(flush);
    return {
      entries: () => entries,
      write: (entry: LedgerEntry) => {
        entries.push(entry);
        backlog.push(entry);
        // Entries that nothing waits on (approvals, exceptions) still go out at once; a failure here is retried by the next flush.
        flush().catch((e: unknown) => console.error(`postgres ledger ${id}#${entry.seq} not stored yet, will retry:`, e instanceof Error ? e.message : e));
      },
      flush,
    };
  };

  return {
    kind: "postgres",
    loadAccounts: () => loadDoc("accounts"),
    saveAccounts: (data) => saveDoc("accounts", data),
    hasLegacy: async () => (await loadDoc("ws:main")) !== null,
    openWorkspace: async (id) => {
      const doc = `ws:${id}`;
      const initial = await loadDoc<StoreData>(doc);
      const rows = await pool.query<{ entry: LedgerEntry }>("select entry from reeve_ledger where workspace = $1 order by seq", [id]);
      return {
        store: new Store(null, { initial, persist: (data) => saveDoc(doc, data), durable: () => docDurable(doc) }),
        ledger: new Ledger(ledgerSink(id, rows.rows.map((r) => r.entry))),
      };
    },
    /** Wait for every queued write, then close the pool (on shutdown). */
    close: async () => {
      await queue;
      await Promise.all(ledgerSinks.map((flush) => flush().catch((e: unknown) => console.error("postgres ledger rows not stored at shutdown:", e instanceof Error ? e.message : e))));
      await pool.end();
    },
  };
}
