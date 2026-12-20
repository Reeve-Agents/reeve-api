import type { PgClient } from "../src/pg";

/**
 * A stand-in for the Postgres client. It keeps rows in memory and can be told to fail, so tests never reach a
 * real database. `landThenFail` models a lost answer: the row is stored, but the caller sees an error.
 */
export function fakePg() {
  const ledger = new Map<string, Record<string, unknown>>(); // "workspace#seq" -> entry
  const docs = new Map<string, unknown>();
  const state = { failLedger: false, failDocs: false, landThenFail: false, ledgerAttempts: 0, ended: false };
  const client: PgClient = {
    async query<T>(sql: string, params: unknown[] = []) {
      const s = sql.trim().toLowerCase();
      if (s.startsWith("insert into reeve_ledger")) {
        state.ledgerAttempts++;
        const [workspace, seq, entry] = params as [string, number, string];
        if (state.failLedger && !state.landThenFail) throw new Error("connection lost");
        const key = `${workspace}#${seq}`;
        if (!ledger.has(key)) ledger.set(key, JSON.parse(entry));
        if (state.failLedger) throw new Error("connection lost after the row was stored");
        return { rows: [] as T[] };
      }
      if (s.startsWith("insert into reeve_docs")) {
        if (state.failDocs) throw new Error("docs table unavailable");
        docs.set(params[0] as string, JSON.parse(params[1] as string));
        return { rows: [] as T[] };
      }
      if (s.startsWith("select data from reeve_docs")) return { rows: (docs.has(params[0] as string) ? [{ data: docs.get(params[0] as string) }] : []) as T[] };
      if (s.startsWith("select entry from reeve_ledger")) {
        const rows = [...ledger.entries()].filter(([k]) => k.startsWith(`${params[0]}#`)).sort((a, b) => Number(a[0].split("#")[1]) - Number(b[0].split("#")[1]));
        return { rows: rows.map(([, entry]) => ({ entry })) as T[] };
      }
      return { rows: [] as T[] }; // create table / alter table
    },
    async end() {
      state.ended = true;
    },
  };
  /** The stored ledger rows of one workspace, in seq order. */
  const rows = (workspace: string) => [...ledger.entries()].filter(([k]) => k.startsWith(`${workspace}#`)).sort((a, b) => Number(a[0].split("#")[1]) - Number(b[0].split("#")[1])).map(([, e]) => e);
  return { client, state, docs, rows };
}
