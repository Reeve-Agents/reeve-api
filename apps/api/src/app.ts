import { createHash, timingSafeEqual } from "node:crypto";
import { classifierFor, completerOf, drafterFor } from "./operator-llm";
import {
  generateAuthenticationOptions,
  generateRegistrationOptions,
  verifyAuthenticationResponse,
  verifyRegistrationResponse,
} from "@simplewebauthn/server";
import { Hono } from "hono";
import { parseSop } from "@reeve/builder";
import { prepareAudit } from "@reeve/auditor";
import { contactsFromRecords, markPreparedSent, minimarketPack, type SupplierContacts, withPayments, GenericOperator, LedgerWriteError, NeedsPasskeyError, newGenericOperation, newOperation, Operator, OperatorError, type GenericOperation, type GenericOperationRecord, type OperationRecord, type RentOperationRecord } from "@reeve/broker";
import { AppCatalog, inferFields, parseCsv, type ConnectorRegistry } from "@reeve/connectors";
import { compareRuns, diffRulebooks, packOf, PackId, Rulebook, validateRulebook, type AnyScenario, type StockScenario, type Tenant } from "@reeve/core";
import { PACKS } from "@reeve/core/packs";
import { CardConversionError, costUsd, fxRate, LLMOutputError, LLMRefusalError, UnknownProviderError, type LLMUsage, type ProviderRegistry, type UsagePhase } from "@reeve/llm";
import { genericScenario, rentScenario, repoRoot, runAttempt, runOperate, tenantsFromRecords } from "@reeve/pipeline";
import { RailConfigError, SubAccountRequiredError, WebhookVerificationError, type PaymentRail, type RailEntry } from "@reeve/rails";
import type { ChainAnchor } from "@reeve/anchor";
import { anchorLeaves, type Ledger, merkleRoot, sha256 } from "@reeve/receipts";
import type { Sandbox } from "@reeve/sandbox";
import { dueTarget, memoOf, schedulerView, type Scheduled, type SchedulerConfig } from "./scheduler";
import { newId, type DatasetRecord, type RulebookRecord, type RunRecord, type Store, type UsageRecord } from "./store";
import { summarize } from "./usage";

export interface AppDeps {
  store: Store;
  /** Every SOP parser the server can use (Claude tiers, OpenAI-compatible services, the offline sample). */
  providers: ProviderRegistry;
  sandbox: Sandbox;
  ledger: Ledger;
  /** The simulated month each pack is audited against. */
  scenario: (pack: PackId) => AnyScenario;
  defaultSop: (pack: PackId) => string;
  /** Payment rails the broker can bill on (keys stay here; the studio sees only which are set up). */
  rails: RailEntry[];
  /** Who the Operator bills. Until a tenant CSV import exists, the sample business's tenants. */
  tenants: (pack: PackId) => Tenant[];
  /** Where generic rules read records and send actions: Composio, MCP servers, a log. */
  connectors: ConnectorRegistry;
  /** The sample records for a generic SOP (Bimbel Cerdas), seeded as dataset "sample". */
  sampleDataset?: () => Omit<DatasetRecord, "id" | "createdAt">;
  rp: { id: string; name: string; origin: string };
  /** Composio's public list of apps the owner can connect (defaults to the live catalog). */
  apps?: Pick<AppCatalog, "search">;
  /** Publishes ledger Merkle roots on a testnet (proof only). Off when no anchor wallet is set up. */
  anchor?: Pick<ChainAnchor, "chainName" | "chain" | "address" | "anchor" | "verify"> | null;
  /** Called when the owner adds a passkey here, so the account layer can sign them in with it too. */
  onPasskeyAdded?: (credentialId: string) => void;
  /** The business clock: advances every running operation on its own. Off unless enabled (REEVE_SCHEDULER=on). */
  scheduler?: SchedulerConfig;
  /** Lets the default LLM word outgoing messages and read tenants' replies (REEVE_OPERATOR_LLM=on). Sends tenant names and amounts to that provider. */
  operatorLlm?: boolean;
  /** Provider id for that wording and reading (REEVE_OPERATOR_MODEL). Default anthropic:claude-haiku-5-5; the default Opus/Sonnet is never used for it. */
  operatorModel?: string;
  /** Secret Telegram sends in x-telegram-bot-api-secret-token on webhook calls (TELEGRAM_WEBHOOK_SECRET). Unset: the Telegram webhook is off. */
  telegramWebhookSecret?: string;
  /** This workspace's id, written on every cost-meter record. */
  account?: string;
  /** Where REEVE_USD_IDR and REEVE_PRICE_OVERRIDES are read from (default process.env). */
  env?: NodeJS.ProcessEnv;
}

const CHALLENGE_TTL_MS = 5 * 60_000;
const SEND_CHECK_WORDING = {
  en: { question: "Was this already sent?", already_sent: "Yes, it was sent", send_again: "No, send again" },
  id: { question: "Apakah ini sudah terkirim?", already_sent: "Ya, sudah terkirim", send_again: "Belum, kirim lagi" },
};

/** The deliberate Builder defect for "inject a bug", one per pack. */
const INJECTED_BUG = { "rent-collection": "ignore_tenure_grace", minimarket: "ignore_markdown_floor", generic: "ignore_never_rules" } as const;

export function createApp(rawDeps: AppDeps) {
  // Payment tools (XENDIT_CREATE_INVOICE, STRIPE_CREATE_INVOICE, MOCK_CREATE_INVOICE) join the connector registry, on the same rails the rent pack bills on.
  const deps: AppDeps = { ...rawDeps, connectors: withPayments(rawDeps.connectors, rawDeps.rails, (id) => railFor(id)) };
  const { store, ledger } = deps;
  const app = new Hono().basePath("/api");

  // ── Cost meter: every model call's tokens, from the provider's own usage block, tagged with where it happened. ──
  const env = deps.env ?? process.env;
  const recordUsage = (phase: UsagePhase, u: LLMUsage, tags: { rulebookId?: string; operationId?: string } = {}): UsageRecord => {
    const rec: UsageRecord = {
      id: newId("use"),
      at: new Date().toISOString(),
      phase,
      provider: u.provider,
      model: u.model,
      inputTokens: u.inputTokens,
      outputTokens: u.outputTokens,
      cacheWriteTokens: u.cacheWriteTokens,
      cacheReadTokens: u.cacheReadTokens,
      usd: costUsd(u, env),
      ...(tags.rulebookId ? { rulebookId: tags.rulebookId } : {}),
      ...(tags.operationId ? { operationId: tags.operationId } : {}),
      ...(deps.account ? { account: deps.account } : {}),
    };
    (store.data.usage ??= []).push(rec);
    store.save();
    return rec;
  };
  /**
   * A Builder call's usage is written the moment the reply is in (so tokens spent on a refused or unusable reply
   * are counted too); the rulebook it produced does not have an id yet, so `tag` adds it afterwards.
   */
  const builderMeter = () => {
    const mine: UsageRecord[] = [];
    return {
      onUsage: (u: LLMUsage) => void mine.push(recordUsage("builder_compile", u)),
      tag: (rulebookId: string) => {
        for (const r of mine) r.rulebookId = rulebookId;
        if (mine.length) store.save();
      },
    };
  };

  // One sandbox job at a time (CreateOS Free plan: 1 concurrent sandbox).
  let queue: Promise<void> = Promise.resolve();
  const enqueue = (job: () => Promise<void>) => {
    queue = queue.then(job).catch(() => undefined);
    return queue;
  };

  // The sandbox runs one job at a time, but nothing else (messages, models, rails) waits on it.
  let sandboxGate: Promise<unknown> = Promise.resolve();
  const sandboxed = <T>(job: () => Promise<T>): Promise<T> => {
    const result = sandboxGate.then(job, job);
    sandboxGate = result.catch(() => undefined);
    return result;
  };

  app.onError((err, c) => {
    if (err instanceof LLMRefusalError || err instanceof CardConversionError || err instanceof LLMOutputError) return c.json({ error: err.message }, 422);
    if (err instanceof UnknownProviderError) return c.json({ error: err.message }, 400);
    console.error(err);
    return c.json({ error: err.message }, 500);
  });

  app.get("/health", (c) =>
    c.json({ llm: deps.providers.defaultId, sandbox: deps.sandbox.name, passkeys: store.data.passkeys.length, ledgerIntact: ledger.verify() === null }),
  );

  const packParam = (value: string | undefined) => PackId.safeParse(value ?? "rent-collection");

  app.get("/fixtures/sop", (c) => {
    const pack = packParam(c.req.query("pack"));
    if (!pack.success) return c.json({ error: `unknown pack ${c.req.query("pack")}` }, 400);
    return c.json({ pack: pack.data, sop: deps.defaultSop(pack.data) });
  });

  // What the studio's pickers offer: business types (domain packs) and SOP parsers. No keys, only whether each is set up.
  app.get("/packs", (c) =>
    c.json([
      ...PACKS.map((p) => ({ id: p.id, domain: p.domain, example: p.example, entity: p.entity })),
      { id: "generic", domain: "Any SOP", example: "your own spreadsheet and apps", entity: { one: "Record", many: "Records" } },
    ]),
  );
  app.get("/connectors", (c) => c.json(deps.connectors.list()));

  // ── Every app the owner could connect (Composio's catalog), and a sign-in link per app. ──
  const apps = deps.apps ?? new AppCatalog();

  app.get("/apps", async (c) => {
    const limit = Math.min(Number(c.req.query("limit") ?? 24) || 24, 100);
    const offset = Math.max(Number(c.req.query("offset") ?? 0) || 0, 0);
    try {
      const page = await apps.search(c.req.query("q") ?? "", limit, offset);
      return c.json({ ...page, canConnect: deps.connectors.canConnectApps() });
    } catch (err) {
      return c.json({ error: err instanceof Error ? err.message : String(err) }, 502);
    }
  });

  // Which of these apps the owner has an active account for (no side effects).
  app.get("/apps/status", async (c) => {
    const slugs = (c.req.query("slugs") ?? "").split(",").map((x) => x.trim().toLowerCase()).filter((x) => /^[a-z0-9_]+$/.test(x)).slice(0, 50);
    try {
      return c.json(await deps.connectors.appStatus(slugs));
    } catch (err) {
      return c.json({ error: err instanceof Error ? err.message : String(err) }, 502);
    }
  });

  // Start connecting one app: returns Composio's sign-in link for the owner to open (valid about 10 minutes).
  app.post("/apps/:slug/connect", async (c) => {
    const slug = c.req.param("slug").toLowerCase();
    if (!/^[a-z0-9_]+$/.test(slug)) return c.json({ error: "bad app slug" }, 400);
    if (!deps.connectors.canConnectApps()) return c.json({ error: "no Composio key: set COMPOSIO_API_KEY in reeve/.env" }, 409);
    try {
      const r = await deps.connectors.connectApp(slug);
      return c.json({ slug, ...r, expiresInMinutes: 10 });
    } catch (err) {
      return c.json({ error: err instanceof Error ? err.message : String(err) }, 502);
    }
  });

  // ── Owners' records for generic SOPs ──
  if (deps.sampleDataset && !store.data.datasets.sample) {
    store.data.datasets.sample = { id: "sample", createdAt: new Date().toISOString(), ...deps.sampleDataset() };
    store.save();
  }
  const datasetSummary = ({ records, ...d }: DatasetRecord) => ({ ...d, count: records.length });
  app.get("/datasets", (c) => c.json(Object.values(store.data.datasets).map(datasetSummary)));
  app.get("/datasets/:id", (c) => {
    const d = store.data.datasets[c.req.param("id")];
    return d ? c.json(d) : c.json({ error: "not found" }, 404);
  });
  app.post("/datasets", async (c) => {
    const { name, csv } = await c.req.json<{ name?: string; csv?: string }>();
    if (!csv || csv.length > 2_000_000) return c.json({ error: "a CSV (under 2 MB) is required" }, 400);
    const records = parseCsv(csv);
    if (records.length === 0) return c.json({ error: "the CSV has no rows under its header" }, 400);
    const id = newId("ds");
    store.data.datasets[id] = { id, name: name?.trim() || "Uploaded sheet", records, fields: inferFields(records), createdAt: new Date().toISOString() };
    store.save();
    return c.json(datasetSummary(store.data.datasets[id]!), 201);
  });

  // Records straight from a connected app's read tool: a sheet range, a Notion database, a ClickUp list, ...
  app.post("/datasets/connector", async (c) => {
    const body = await c.req.json<{ name?: string; connector?: string; tool?: string; args?: Record<string, unknown> }>();
    if (!body.tool) return c.json({ error: "tool is required (e.g. GOOGLESHEETS_VALUES_GET)" }, 400);
    let records;
    try {
      records = await deps.connectors.readRecords(body.connector ?? "", body.tool, body.args ?? {});
    } catch (err) {
      return c.json({ error: err instanceof Error ? err.message : String(err) }, 502);
    }
    if (records.length === 0) return c.json({ error: `${body.tool} returned no rows Reeve could read` }, 422);
    const id = newId("ds");
    store.data.datasets[id] = {
      id,
      name: body.name?.trim() || body.tool,
      records,
      fields: inferFields(records),
      source: { connector: body.connector ?? "", tool: body.tool, args: body.args ?? {} },
      createdAt: new Date().toISOString(),
    };
    store.save();
    return c.json(datasetSummary(store.data.datasets[id]!), 201);
  });

  /** Field names, types and category labels only: never names, phones or emails. */
  const hintsFor = (datasetId: string | undefined) => {
    const d = datasetId ? store.data.datasets[datasetId] : undefined;
    return { fields: d?.fields ?? [], connectors: deps.connectors.list().map((x) => x.label) };
  };
  const checkTools = (rb: Rulebook) =>
    deps.connectors.check(rb.cards.flatMap((card) => (card.type === "generic_rule" ? [{ rule: card.id, connector: card.action.connector, tool: card.action.tool, args: card.action.args.map((a) => a.name) }] : [])));

  /** The month a rulebook is audited against: its pack's sample, or for a generic SOP the owner's records. */
  /** The owner's tenants for a rent rulebook with its own data (re-read from the app when it came from one). */
  const tenantsOf = async (rb: RulebookRecord | undefined): Promise<Tenant[]> => {
    const d = rb?.datasetId ? store.data.datasets[rb.datasetId] : undefined;
    if (!rb || packOf(rb.rulebook) !== "rent-collection" || !d) return deps.tenants("rent-collection");
    if (d.source) {
      d.records = await deps.connectors.readRecords(d.source.connector, d.source.tool, d.source.args);
      store.save();
    }
    const { tenants, problems } = tenantsFromRecords(d.records);
    if (problems.length) throw new OperatorError(`the tenant data has problems: ${problems.slice(0, 3).join("; ")}`);
    return tenants;
  };

  const scenarioFor = (rb: RulebookRecord): AnyScenario => {
    if (packOf(rb.rulebook) === "rent-collection" && rb.datasetId && store.data.datasets[rb.datasetId]) {
      return rentScenario(tenantsFromRecords(store.data.datasets[rb.datasetId]!.records).tenants);
    }
    if (packOf(rb.rulebook) !== "generic") return deps.scenario(packOf(rb.rulebook));
    const d = store.data.datasets[rb.datasetId ?? "sample"];
    if (!d) throw new OperatorError(`dataset ${rb.datasetId} is gone; upload the records again`);
    return genericScenario(rb.rulebook, d.records, d.updates ?? []);
  };
  app.get("/providers", (c) => c.json({ default: deps.providers.defaultId, providers: deps.providers.list() }));

  // Phase 1: SOP → rule cards, for the chosen pack, by the chosen model
  app.post("/sops", async (c) => {
    const body = await c.req.json<{ text?: string; pack?: string; provider?: string; datasetId?: string }>();
    const text = body.text;
    if (!text || text.trim().length < 20) return c.json({ error: "SOP text is required" }, 400);
    const pack = packParam(body.pack);
    if (!pack.success) return c.json({ error: `unknown pack ${body.pack}` }, 400);
    const generic = pack.data === "generic";
    // Rent collection can bill the owner's own tenants (a sheet, a CSV, any app); without a dataset it uses the sample.
    const rentData = pack.data === "rent-collection" && body.datasetId ? body.datasetId : undefined;
    const datasetId = generic ? (body.datasetId ?? "sample") : rentData;
    if (datasetId && !store.data.datasets[datasetId]) return c.json({ error: `unknown dataset ${datasetId}` }, 400);
    if (rentData) {
      const { problems } = tenantsFromRecords(store.data.datasets[rentData]!.records);
      if (problems.length) return c.json({ error: `these rows are not tenants yet: ${problems.slice(0, 4).join("; ")}` }, 400);
    }
    const provider = deps.providers.get(body.provider || undefined);
    const meter = builderMeter();
    const metered = { onUsage: meter.onUsage };
    let parsed = await parseSop(provider, text, pack.data, generic ? hintsFor(datasetId) : undefined, metered);
    let toolChecks = generic ? await checkTools(parsed.rulebook) : undefined;
    // Build time: if the model named a tool no connected service has (or left out what it needs), look up
    // the real tools for those rules on the connected services and let it try once more with them.
    const gaps = toolChecks?.filter((t) => t.status === "not_found" || t.status === "missing_args") ?? [];
    if (generic && gaps.length) {
      const titles = gaps.map((g) => parsed.rulebook.cards.find((c) => c.id === g.rule)?.title ?? g.tool);
      const found = (await Promise.all(titles.map((t) => deps.connectors.suggestTools(t, 4)))).flat();
      const tools = [...new Map(found.map((t) => [t.slug, t])).values()];
      if (tools.length) {
        const retry = await parseSop(provider, text, pack.data, { ...hintsFor(datasetId), tools }, metered);
        const retryChecks = await checkTools(retry.rulebook);
        const bad = (cs: typeof retryChecks) => cs.filter((t) => t.status === "not_found" || t.status === "missing_args").length;
        if (bad(retryChecks) < gaps.length) {
          parsed = retry;
          toolChecks = retryChecks;
        }
      }
    }
    const id = newId("rb");
    meter.tag(id);
    store.data.rulebooks[id] = {
      id,
      sop: text,
      rulebook: parsed.rulebook,
      issues: parsed.issues,
      provider: parsed.provider,
      status: "draft",
      createdAt: new Date().toISOString(),
      ...(generic ? { datasetId, toolChecks } : rentData ? { datasetId: rentData } : {}),
    };
    store.save();
    return c.json(store.data.rulebooks[id], 201);
  });

  app.get("/rulebooks", (c) =>
    c.json(
      Object.values(store.data.rulebooks)
        .sort((a, b) => b.createdAt.localeCompare(a.createdAt))
        .map(({ sop: _sop, ...rest }) => rest),
    ),
  );

  /** A rulebook with, for a revision, what changed from its parent and what that does to the month. */
  const withRevision = (rb: RulebookRecord) => {
    const lineage: string[] = [];
    for (let p = rb.parentId; p && store.data.rulebooks[p]; p = store.data.rulebooks[p]!.parentId) lineage.push(p);
    const parent = rb.parentId ? store.data.rulebooks[rb.parentId] : undefined;
    if (!parent) return { ...rb, lineage };
    const before = parent.lastRunId ? store.data.runs[parent.lastRunId]?.results?.simulation : undefined;
    const after = rb.lastRunId ? store.data.runs[rb.lastRunId]?.results?.simulation : undefined;
    return {
      ...rb,
      lineage,
      diff: diffRulebooks(parent.rulebook, rb.rulebook),
      impact: before && after ? compareRuns(before, after) : null,
    };
  };

  app.get("/rulebooks/:id", (c) => {
    const rb = store.data.rulebooks[c.req.param("id")];
    return rb ? c.json(withRevision(rb)) : c.json({ error: "not found" }, 404);
  });

  // Phase 4, Maintain: a new version of a rulebook, from a revised SOP (read by a model) or edited cards.
  // It goes through the same audit and needs its own passkey approval; the old version keeps running until then.
  app.post("/rulebooks/:id/revisions", async (c) => {
    const parent = store.data.rulebooks[c.req.param("id")];
    if (!parent) return c.json({ error: "not found" }, 404);
    const body = await c.req.json<{ text?: string; rulebook?: unknown; provider?: string }>();
    const pack = packOf(parent.rulebook);
    const meter = builderMeter();
    let rulebook: Rulebook;
    let provider: string;
    if (body.rulebook !== undefined) {
      const parsed = Rulebook.safeParse(body.rulebook);
      if (!parsed.success) return c.json({ error: `invalid rulebook: ${parsed.error.issues[0]?.message ?? "schema"}` }, 400);
      if (packOf(parsed.data) !== pack) return c.json({ error: "a revision cannot change the business type" }, 400);
      rulebook = parsed.data;
      provider = "edited by the owner";
    } else {
      if (!body.text || body.text.trim().length < 20) return c.json({ error: "the revised SOP text is required" }, 400);
      const parsed = await parseSop(deps.providers.get(body.provider || undefined), body.text, pack, pack === "generic" ? hintsFor(parent.datasetId) : undefined, { onUsage: meter.onUsage });
      rulebook = parsed.rulebook;
      provider = parsed.provider;
    }
    const diff = diffRulebooks(parent.rulebook, rulebook);
    if (diff.length === 0) {
      meter.tag(parent.id); // the model was still called: the cost belongs to the version it was asked about
      return c.json({ error: "no rule changed in this revision" }, 409);
    }
    const id = newId("rb");
    meter.tag(id);
    store.data.rulebooks[id] = {
      id,
      sop: body.text ?? parent.sop,
      rulebook,
      issues: validateRulebook(rulebook),
      provider,
      status: "draft",
      createdAt: new Date().toISOString(),
      parentId: parent.id,
      ...(pack === "generic" ? { datasetId: parent.datasetId, toolChecks: await checkTools(rulebook) } : {}),
    };
    store.save();
    return c.json(withRevision(store.data.rulebooks[id]!), 201);
  });

  // Phase 2: compile + audit in one sandbox job (async; poll GET /runs/:id)
  app.post("/rulebooks/:id/runs", async (c) => {
    const rb = store.data.rulebooks[c.req.param("id")];
    if (!rb) return c.json({ error: "not found" }, 404);
    const body = await c.req.json<{ injectBug?: boolean }>().catch(() => ({}) as { injectBug?: boolean });
    const run: RunRecord = { id: newId("run"), rulebookId: rb.id, injectBug: Boolean(body.injectBug), status: "queued", createdAt: new Date().toISOString(), log: [] };
    store.data.runs[run.id] = run;
    rb.lastRunId = run.id;
    if (rb.status === "approved") rb.status = "draft"; // any new run needs a fresh approval
    store.save();

    void enqueue(async () => {
      const started = Date.now();
      const say = (line: string) => {
        run.log.push({ ms: Date.now() - started, line });
        store.save();
      };
      run.status = "running";
      run.startedAt = new Date().toISOString();
      run.backend = deps.sandbox.name;
      say(`queued job for rulebook ${rb.id} on ${deps.sandbox.name}`);
      try {
        const attempt = await runAttempt({
          repoRoot,
          rulebook: rb.rulebook,
          scenario: scenarioFor(rb),
          sandbox: deps.sandbox,
          runId: run.id,
          bugs: run.injectBug ? [INJECTED_BUG[packOf(rb.rulebook)]] : [],
          onLog: say,
        });
        run.rulesPy = attempt.compiled.files["rules.py"];
        run.sandboxId = attempt.run.sandboxId;
        run.results = attempt.results;
        run.verdict = attempt.verdict;
        run.receipt = attempt.receipt;
        const entry = ledger.append({ kind: "receipt", at: attempt.receipt.created_at, receipt_hash: attempt.receipt.receipt_hash, run_id: run.id, verdict: attempt.verdict.status });
        run.ledgerSeq = entry.seq;
        const receipts = anchorLeaves(ledger.entries());
        const root = merkleRoot(receipts);
        const anchor = ledger.append({ kind: "anchor", at: new Date().toISOString(), merkle_root: root, leaves: receipts.length, anchor: "local-ledger" });
        say(`receipt ${attempt.receipt.receipt_hash.slice(0, 16)}… → ledger #${entry.seq}; merkle root ${root.slice(0, 16)}… → ledger #${anchor.seq}`);
        say(`auditor verdict: ${attempt.verdict.status.toUpperCase()}`);
        rb.status = attempt.verdict.status === "pass" ? "audited" : "draft";
        run.status = "done";
      } catch (err) {
        run.status = "error";
        run.error = err instanceof Error ? err.message : String(err);
        say(`error: ${run.error}`);
      } finally {
        run.finishedAt = new Date().toISOString();
        store.save();
      }
    });
    return c.json(run, 202);
  });

  app.get("/runs/:id", (c) => {
    const run = store.data.runs[c.req.param("id")];
    return run ? c.json(run) : c.json({ error: "not found" }, 404);
  });

  app.get("/ledger", (c) => {
    const entries = ledger.entries();
    const lastAnchor = [...entries].reverse().find((e) => e.kind === "anchor");
    return c.json({ intact: ledger.verify() === null, entries: entries.slice(-50).reverse(), merkleRoot: lastAnchor?.kind === "anchor" ? lastAnchor.merkle_root : null });
  });

  // ── On-chain anchor: the ledger's Merkle root published on a testnet, so anyone can check it. ──

  app.get("/anchor", (c) => {
    const a = deps.anchor;
    if (!a) return c.json({ configured: false, setup: "run `npm run anchor:wallet`, fund the printed address from the testnet faucet, restart the API" });
    const explorer = a.chain.blockExplorers?.default.url;
    return c.json({ configured: true, chain: a.chainName, chainId: a.chain.id, address: a.address, explorer: explorer ? `${explorer}/address/${a.address}` : null });
  });

  app.post("/ledger/anchor", async (c) => {
    if (!deps.anchor) return c.json({ error: "no anchor wallet: run `npm run anchor:wallet`, fund the address from the testnet faucet, restart the API" }, 409);
    const receipts = anchorLeaves(ledger.entries());
    if (receipts.length === 0) return c.json({ error: "no receipts to anchor yet" }, 409);
    const root = merkleRoot(receipts);
    let published;
    try {
      published = await deps.anchor.anchor(root, receipts.length);
    } catch (err) {
      return c.json({ error: `anchor failed: ${err instanceof Error ? err.message : String(err)}` }, 502);
    }
    const entry = ledger.append({
      kind: "anchor",
      at: new Date().toISOString(),
      merkle_root: root,
      leaves: receipts.length,
      anchor: published.chain,
      chain_id: published.chainId,
      tx: published.tx,
      from: published.from,
      explorer: published.explorer,
    });
    return c.json(entry, 201);
  });

  // Check an anchor two ways: the root still matches the receipts before it, and the chain carries that root.
  app.get("/ledger/anchors/:seq/verify", async (c) => {
    const seq = Number(c.req.param("seq"));
    const entries = ledger.entries();
    const entry = entries.find((e) => e.seq === seq);
    if (!entry || entry.kind !== "anchor") return c.json({ error: "no anchor entry at that position" }, 404);
    const receipts = anchorLeaves(entries.filter((e) => e.seq < seq));
    const local = merkleRoot(receipts.slice(0, entry.leaves)) === entry.merkle_root && ledger.verify() === null;
    if (!entry.tx) return c.json({ seq, local, onChain: null, reason: "anchored in the local ledger only" });
    if (!deps.anchor || deps.anchor.chainName !== entry.anchor) return c.json({ error: `this API has no ${entry.anchor} anchor wallet to read with` }, 409);
    try {
      const onChain = await deps.anchor.verify(entry.tx as `0x${string}`, entry.merkle_root);
      return c.json({ seq, local, onChain, tx: entry.tx, explorer: entry.explorer });
    } catch (err) {
      return c.json({ error: `could not read the chain: ${err instanceof Error ? err.message : String(err)}` }, 502);
    }
  });

  // Owner passkey (WebAuthn). Mera's PRF-derived vault keys layer on top of this later.
  app.get("/passkeys", (c) => c.json({ registered: store.data.passkeys.length > 0, count: store.data.passkeys.length }));

  app.post("/passkeys/register/options", async (c) => {
    const options = await generateRegistrationOptions({
      rpName: deps.rp.name,
      rpID: deps.rp.id,
      userName: "owner",
      userDisplayName: "Business owner",
      userID: Buffer.from(store.data.ownerUserId, "base64url"),
      attestationType: "none",
      excludeCredentials: store.data.passkeys.map((p) => ({ id: p.id, transports: p.transports })),
      authenticatorSelection: { residentKey: "preferred", userVerification: "required" },
    });
    store.data.challenges.registration = { challenge: options.challenge, at: Date.now() };
    store.save();
    return c.json(options);
  });

  app.post("/passkeys/register/verify", async (c) => {
    const pending = store.data.challenges.registration;
    if (!pending || Date.now() - pending.at > CHALLENGE_TTL_MS) return c.json({ error: "registration expired, start again" }, 400);
    const { response } = await c.req.json<{ response: Parameters<typeof verifyRegistrationResponse>[0]["response"] }>();
    const result = await verifyRegistrationResponse({
      response,
      expectedChallenge: pending.challenge,
      expectedOrigin: deps.rp.origin,
      expectedRPID: deps.rp.id,
      requireUserVerification: true,
    });
    delete store.data.challenges.registration;
    if (!result.verified) {
      store.save();
      return c.json({ error: "passkey could not be verified" }, 400);
    }
    const cred = result.registrationInfo.credential;
    store.data.passkeys.push({ id: cred.id, publicKey: Buffer.from(cred.publicKey).toString("base64url"), counter: cred.counter, transports: cred.transports, createdAt: new Date().toISOString() });
    store.save();
    deps.onPasskeyAdded?.(cred.id);
    return c.json({ registered: true, count: store.data.passkeys.length });
  });

  // Phase 2 → 3: the owner approves exactly the audited run. The WebAuthn challenge commits to its receipt hash.
  app.post("/rulebooks/:id/approve/options", async (c) => {
    const rb = store.data.rulebooks[c.req.param("id")];
    if (!rb) return c.json({ error: "not found" }, 404);
    const run = rb.lastRunId ? store.data.runs[rb.lastRunId] : undefined;
    if (!run || run.status !== "done" || run.verdict?.status !== "pass" || !run.receipt) {
      return c.json({ error: "only a rulebook whose latest run passed the Auditor can be approved" }, 409);
    }
    if (store.data.passkeys.length === 0) return c.json({ error: "register the owner's passkey first" }, 409);
    const nonce = crypto.getRandomValues(new Uint8Array(16));
    const challenge = createHash("sha256").update(run.receipt.receipt_hash).update(nonce).digest();
    const options = await generateAuthenticationOptions({
      rpID: deps.rp.id,
      challenge: new Uint8Array(challenge),
      userVerification: "required",
      allowCredentials: store.data.passkeys.map((p) => ({ id: p.id, transports: p.transports })),
    });
    store.data.challenges.approvals[rb.id] = { challenge: options.challenge, receiptHash: run.receipt.receipt_hash, runId: run.id, at: Date.now() };
    store.save();
    return c.json({ options, receiptHash: run.receipt.receipt_hash });
  });

  app.post("/rulebooks/:id/approve/verify", async (c) => {
    const rb = store.data.rulebooks[c.req.param("id")];
    if (!rb) return c.json({ error: "not found" }, 404);
    const pending = store.data.challenges.approvals[rb.id];
    if (!pending || Date.now() - pending.at > CHALLENGE_TTL_MS) return c.json({ error: "approval expired, start again" }, 400);
    if (rb.lastRunId !== pending.runId) return c.json({ error: "a newer run exists; approve that one" }, 409);
    const { response } = await c.req.json<{ response: Parameters<typeof verifyAuthenticationResponse>[0]["response"] }>();
    const passkey = store.data.passkeys.find((p) => p.id === response.id);
    if (!passkey) return c.json({ error: "unknown passkey" }, 400);
    const result = await verifyAuthenticationResponse({
      response,
      expectedChallenge: pending.challenge,
      expectedOrigin: deps.rp.origin,
      expectedRPID: deps.rp.id,
      credential: { id: passkey.id, publicKey: new Uint8Array(Buffer.from(passkey.publicKey, "base64url")), counter: passkey.counter, transports: passkey.transports },
      requireUserVerification: true,
    });
    delete store.data.challenges.approvals[rb.id];
    if (!result.verified) {
      store.save();
      return c.json({ error: "passkey could not be verified" }, 400);
    }
    passkey.counter = result.authenticationInfo.newCounter;
    const entry = ledger.append({ kind: "approval", at: new Date().toISOString(), rulebook_id: rb.id, receipt_hash: pending.receiptHash, credential_id: passkey.id });
    rb.status = "approved";
    store.supersedeAncestors(rb.id);
    rb.approval = { at: entry.at, credentialId: passkey.id, receiptHash: pending.receiptHash, ledgerSeq: entry.seq };
    store.save();
    return c.json(rb);
  });

  // ── Phase 3: Run. The broker bills on a real payment rail (test mode) what the approved rules decide. ──

  const railCache = new Map<string, PaymentRail>();
  const railFor = (id: string): PaymentRail => {
    const entry = deps.rails.find((r) => r.info.id === id);
    if (!entry) throw new OperatorError(`unknown rail ${id}`);
    if (!entry.info.available) throw new OperatorError(`${entry.info.label} is not set up: add ${entry.info.setup} to reeve/.env`);
    let rail = railCache.get(id);
    if (!rail) railCache.set(id, (rail = withMerchantAccount(entry.create(), () => store.data.railAccounts?.[id])));
    return rail;
  };

  /**
   * Reeve never holds a merchant's money. A rail that bills per merchant (Xendit xenPlatform) is called with this
   * workspace owner's own sub-account on every invoice, lookup, refund and payout; with none connected it refuses
   * (SubAccountRequiredError, in Indonesian) before any request leaves.
   */
  const withMerchantAccount = (rail: PaymentRail, account: () => string | undefined): PaymentRail => {
    if (!rail.perMerchantAccount) return rail;
    const ctx = () => ({ account: account() });
    return {
      name: rail.name,
      testMode: rail.testMode,
      perMerchantAccount: true,
      createInvoice: (req) => rail.createInvoice(req, ctx()),
      getInvoice: (invoiceId) => rail.getInvoice(invoiceId, ctx()),
      refund: (invoice, amount, key) => rail.refund(invoice, amount, key, ctx()),
      ...(rail.simulatePayment ? { simulatePayment: (invoiceId: string) => rail.simulatePayment!(invoiceId, ctx()) } : {}),
      ...(rail.payout ? { payout: (req: Parameters<NonNullable<PaymentRail["payout"]>>[0]) => rail.payout!(req, ctx()) } : {}),
      parseWebhook: (raw, headers) => rail.parseWebhook(raw, headers),
    };
  };

  /** Everything the Operator needs for one operation, re-checked on every call. */
  const operatorFor = (op: OperationRecord, onLog?: (line: string) => void) => {
    const rb = store.data.rulebooks[op.rulebookId];
    const run = rb?.lastRunId ? store.data.runs[rb.lastRunId] : undefined;
    if (rb?.status === "superseded") throw new OperatorError("the rules were revised and the revision approved: switch this run to the new rules first");
    if (!rb || rb.status !== "approved" || rb.approval?.receiptHash !== op.receiptHash || !run?.rulesPy || run.receipt?.receipt_hash !== op.receiptHash) {
      throw new OperatorError("this operation's rulebook is no longer the approved one; start a new run from the approved rulebook");
    }
    const rulesPy = run.rulesPy;
    // The sandbox runs exactly the code the Auditor passed and the owner approved.
    if (sha256(rulesPy) !== run.receipt.files["rules.py"]) throw new OperatorError("rules.py does not match the approved receipt");
    const constraintsJson = prepareAudit(rb.rulebook, rulesPy).files["constraints.json"]!;
    // The roster snapshot taken when this run started; runs from before that change fall back to the sample.
    const roster = op.tenants.every((t) => t.rent !== undefined && t.move_in) ? (op.tenants as Tenant[]) : deps.tenants(packOf(rb.rulebook));
    return new Operator(op, rb.rulebook, roster, {
      rail: railFor(op.rail),
      runRules: (scenario) => sandboxed(() => runOperate({ repoRoot, rulesPy, constraintsJson, scenario, sandbox: deps.sandbox, onLog })),
      record: (b) => ledger.append({ kind: "operation", at: new Date().toISOString(), operation_id: op.id, rail: op.rail, receipt_hash: op.receiptHash, ...b }),
      durable: () => ledger.durable(),
      savedState: () => store.durable(),
      save: () => store.save(),
      // Bills, reminders and notices go out through the same connector registry the generic pack uses.
      send: (call) => deps.connectors.execute(call.connector, call.tool, call.args),
      ...llmHooks({ rulebookId: op.rulebookId, operationId: op.id }),
    });
  };

  /** Drafting and reply reading, only when switched on and the default provider can complete text. Each call's tokens go to the cost meter under `tags`. */
  const llmHooks = (tags: { rulebookId: string; operationId: string }) => {
    let complete: ReturnType<typeof completerOf> = null;
    try {
      // Cheap by default: Haiku-class, never the default Opus/Sonnet. Another model only when the owner names one.
      let provider: ReturnType<typeof deps.providers.get> | undefined;
      try {
        provider = deps.providers.get(deps.operatorModel ?? "anthropic:claude-haiku-5-5");
      } catch {
        const fallback = deps.providers.get();
        provider = deps.operatorModel || !/^anthropic:claude-(opus|sonnet)/.test(fallback.name) ? fallback : undefined;
      }
      complete = completerOf(provider, deps.operatorLlm === true, (phase, u) => recordUsage(phase, u, tags));
    } catch {
      complete = null;
    }
    return complete ? { draft: drafterFor(complete), classify: classifierFor(complete) } : {};
  };

  const operationError = (c: { json: (b: unknown, s: 400 | 403 | 404 | 409 | 502) => Response }, err: unknown) => {
    if (err instanceof NeedsPasskeyError) return c.json({ error: err.message, needsPasskey: true }, 403);
    if (err instanceof OperatorError || err instanceof RailConfigError || err instanceof LedgerWriteError) return c.json({ error: err.message }, 409);
    return c.json({ error: `rail error: ${err instanceof Error ? err.message : String(err)}` }, 502);
  };

  // `account` says whether this owner has connected their own sub-account on a per-merchant rail (the id itself stays server-side).
  app.get("/rails", (c) => c.json(deps.rails.map((r) => ({ ...r.info, ...(r.info.id === "xendit" ? { perMerchantAccount: true, accountConnected: !!store.data.railAccounts?.xendit } : {}) }))));

  // The owner's own Xendit xenPlatform sub-account (user id). Invoices are made on it with `for-user-id`, so the money
  // settles there and never in Reeve's balance. https://docs.xendit.co/docs/accepting-payments-for-sub-accounts
  app.get("/rails/xendit/account", (c) => c.json({ connected: !!store.data.railAccounts?.xendit, accountId: store.data.railAccounts?.xendit ?? null }));
  app.put("/rails/xendit/account", async (c) => {
    const { accountId } = await c.req.json<{ accountId?: unknown }>().catch(() => ({ accountId: undefined }));
    const id = typeof accountId === "string" ? accountId.trim() : "";
    if (!/^[A-Za-z0-9_-]{8,64}$/.test(id)) return c.json({ error: "accountId must be your Xendit sub-account id (the user id from xenPlatform), 8-64 letters or digits" }, 400);
    store.data.railAccounts = { ...store.data.railAccounts, xendit: id };
    store.save();
    return c.json({ connected: true, accountId: id });
  });
  app.delete("/rails/xendit/account", (c) => {
    if (Object.values(store.data.operations).some((o) => o.rail === "xendit" && o.invoices.some((i) => i.status === "open"))) return c.json({ error: "open Xendit bills still belong to this account; settle or expire them first" }, 409);
    if (store.data.railAccounts) delete store.data.railAccounts.xendit;
    store.save();
    return c.json({ connected: false, accountId: null });
  });

  const schedulerCfg: SchedulerConfig = deps.scheduler ?? { enabled: false, daySeconds: 86_400, tickMs: 60_000, maxFailures: 3 };
  /** The operation as the studio sees it: the stored record plus where the scheduler's clock stands. */
  // Expiry is swept on reads, owner decisions and scheduler ticks; an offline process cannot update storage.
  const expireSendChecks = async (op: OperationRecord | GenericOperationRecord, nowMs = Date.now()) => {
    const items = "held" in op ? op.held : op.exceptions;
    let changed = false;
    for (const item of items) {
      if (item.kind !== "send_check" || item.status !== "open" || !item.sendCheck) continue;
      const created = Date.parse(item.sendCheck.createdAt);
      if (!Number.isFinite(created) || nowMs - created < 24 * 60 * 60 * 1000) continue;
      item.status = "declined"; // Claim synchronously before awaiting storage.
      ledger.append({ kind: "operation", at: new Date(nowMs).toISOString(), operation_id: op.id, rail: "held" in op ? "connectors" : op.rail, receipt_hash: op.receiptHash, event: "blocked", ref: "Unanswered send check expired" });
      changed = true;
    }
    if (changed) { await ledger.durable(); store.save(); await store.durable(); }
  };
  const withScheduler = (op: OperationRecord | GenericOperationRecord) => ({ ...op, scheduler: schedulerView(op as Scheduled<typeof op>, schedulerCfg, Date.now()) });

  app.get("/scheduler", (c) => c.json({ enabled: schedulerCfg.enabled, daySeconds: schedulerCfg.daySeconds, tickMs: schedulerCfg.tickMs }));

  app.get("/operations", async (c) => {
    const ops = [...Object.values(store.data.operations), ...Object.values(store.data.genericOperations)].sort((a, b) => b.createdAt.localeCompare(a.createdAt)).slice(0, 20);
    try { for (const op of ops) await expireSendChecks(op); } catch (err) { return operationError(c, err); }
    return c.json(ops.map(withScheduler));
  });

  app.get("/operations/:id", async (c) => {
    const op = store.data.operations[c.req.param("id")] ?? store.data.genericOperations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    try { await expireSendChecks(op); } catch (err) { return operationError(c, err); }
    return c.json(withScheduler(op));
  });

  // The owner says they sent a prepared WhatsApp message from their own phone. Reeve cannot see WhatsApp, so this is the
  // owner's word, written on the ledger as such. Marking the same message again changes nothing (`changed` is false).
  app.post("/operations/:id/messages/:messageId/sent", (c) => {
    const rent = store.data.operations[c.req.param("id")] as RentOperationRecord | undefined;
    const op = rent ?? (store.data.genericOperations[c.req.param("id")] as GenericOperation | undefined);
    if (!op) return c.json({ error: "not found" }, 404);
    if (!op.prepared?.some((m) => m.id === c.req.param("messageId"))) return c.json({ error: "no such prepared message" }, 404);
    const now = new Date();
    const { message, changed } = markPreparedSent(op.prepared, c.req.param("messageId"), {
      now,
      record: (b) => ledger.append({ kind: "operation", at: now.toISOString(), operation_id: op.id, rail: rent ? rent.rail : "connectors", receipt_hash: op.receiptHash, ...b }),
      save: () => store.save(),
    });
    return c.json({ message, operation: op, changed });
  });

  // ── Cost meter: what the model calls cost (tokens and price from the providers' own numbers), against the steps plain code ran. ──
  const usageOf = (q: { rulebookId?: string; operationId?: string; month?: string }) =>
    summarize(store.data.usage ?? [], [...Object.values(store.data.operations), ...Object.values(store.data.genericOperations)], q, new Date(), fxRate(env));

  // Whole workspace, or narrowed with ?rulebookId= and/or ?operationId=; ?month=YYYY-MM picks the month (default: this month, Jakarta time).
  app.get("/usage", (c) => {
    const month = c.req.query("month");
    if (month && !/^\d{4}-(0[1-9]|1[0-2])$/.test(month)) return c.json({ error: "month must look like 2026-11" }, 400);
    return c.json(usageOf({ rulebookId: c.req.query("rulebookId") || undefined, operationId: c.req.query("operationId") || undefined, month: month || undefined }));
  });

  app.get("/rulebooks/:id/usage", (c) => {
    if (!store.data.rulebooks[c.req.param("id")]) return c.json({ error: "not found" }, 404);
    return c.json(usageOf({ rulebookId: c.req.param("id") }));
  });

  // Start a run of the approved rulebook on a rail. Nothing is billed until the clock advances.
  app.post("/rulebooks/:id/operations", async (c) => {
    const rb = store.data.rulebooks[c.req.param("id")];
    if (!rb) return c.json({ error: "not found" }, 404);
    if (rb.status !== "approved" || !rb.approval) return c.json({ error: "only a rulebook the owner approved with a passkey can run" }, 409);
    if (packOf(rb.rulebook) === "generic") {
      const op = newGenericOperation({ id: newId("op"), rulebookId: rb.id, receiptHash: rb.approval.receiptHash, datasetId: rb.datasetId ?? "sample", startDate: new Date().toISOString().slice(0, 10) });
      store.data.genericOperations[op.id] = op;
      store.save();
      return c.json(op, 201);
    }
    if (packOf(rb.rulebook) === "minimarket") {
      // Purchase orders go to suppliers through the connector registry (Telegram / Gmail, or the log for a supplier without a contact).
      type SupplierBody = Record<string, { telegram_chat_id?: unknown; email?: unknown; whatsapp?: unknown }>;
      const body = await c.req.json<{ suppliers?: SupplierBody }>().catch(() => ({}) as { suppliers?: SupplierBody });
      const suppliers: Record<string, { telegram_chat_id?: string; email?: string; whatsapp?: string }> = {};
      for (const [id, v] of Object.entries(body.suppliers ?? {})) {
        const telegram = typeof v?.telegram_chat_id === "string" || typeof v?.telegram_chat_id === "number" ? String(v.telegram_chat_id).trim() : "";
        const email = typeof v?.email === "string" ? v.email.trim() : "";
        const whatsapp = typeof v?.whatsapp === "string" || typeof v?.whatsapp === "number" ? String(v.whatsapp).trim() : "";
        if (telegram || email || whatsapp) suppliers[id] = { ...(telegram ? { telegram_chat_id: telegram } : {}), ...(email ? { email } : {}), ...(whatsapp ? { whatsapp } : {}) };
      }
      const op = { ...newGenericOperation({ id: newId("op"), rulebookId: rb.id, receiptHash: rb.approval.receiptHash, datasetId: "sample", startDate: deps.scenario("minimarket").start_date }), suppliers };
      store.data.genericOperations[op.id] = op;
      store.save();
      return c.json(op, 201);
    }
    if (packOf(rb.rulebook) !== "rent-collection") return c.json({ error: "this rulebook's pack cannot run on a rail yet" }, 409);
    const run = rb.lastRunId ? store.data.runs[rb.lastRunId] : undefined;
    if (!run?.receipt || run.receipt.receipt_hash !== rb.approval.receiptHash) return c.json({ error: "the approved run is missing" }, 409);
    const { rail } = await c.req.json<{ rail?: string }>().catch(() => ({ rail: undefined }));
    try {
      // A per-merchant rail needs the owner's own account before a run can even start.
      if (railFor(rail ?? "mock").perMerchantAccount && !store.data.railAccounts?.[rail ?? "mock"]) throw new SubAccountRequiredError(rail === "xendit" ? "Xendit" : (rail ?? ""));
    } catch (err) {
      return operationError(c, err);
    }
    let roster: Tenant[];
    try {
      roster = await tenantsOf(rb);
    } catch (err) {
      return operationError(c, err);
    }
    const firstInvoice = run.results?.simulation.events.find((e) => e.type === "invoice")?.date;
    const op = newOperation({
      id: newId("op"),
      rulebookId: rb.id,
      receiptHash: rb.approval.receiptHash,
      rail: rail ?? "mock",
      startDate: firstInvoice ?? deps.scenario("rent-collection").start_date,
      tenants: roster,
      // Telegram chat ids / emails from the owner's tenant sheet (rows line up with the roster); none for the sample.
      contacts: (() => {
        const ds = rb.datasetId ? store.data.datasets[rb.datasetId] : undefined;
        return ds && ds.records.length === roster.length ? contactsFromRecords(ds.records, roster.map((t) => t.id)) : {};
      })(),
    });
    store.data.operations[op.id] = op;
    store.save();
    return c.json(op, 201);
  });

  // Move Reeve's business clock forward: the approved rules run in the sandbox, then the broker bills.
  app.post("/operations/:id/advance", async (c, next) => {
    if (store.data.genericOperations[c.req.param("id")]) return next();
    const op = store.data.operations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    if (op.status === "running") return c.json({ error: "this operation is already running" }, 409);
    const { to } = await c.req.json<{ to?: string }>().catch(() => ({ to: undefined }));
    if (!to || !/^\d{4}-\d{2}-\d{2}$/.test(to)) return c.json({ error: "to (YYYY-MM-DD) is required" }, 400);
    let operator: Operator;
    try {
      operator = operatorFor(op, (line) => op.log.push({ at: new Date().toISOString(), line }));
    } catch (err) {
      return operationError(c, err);
    }
    op.status = "running";
    delete op.error;
    store.save();
    void enqueue(async () => {
      try {
        await operator.advance(to);
        op.status = "idle";
      } catch (err) {
        op.status = "error";
        op.error = err instanceof Error ? err.message : String(err);
      } finally {
        store.save();
      }
    });
    return c.json(op, 202);
  });

  // Phase 4: move a live run onto the approved revision. The clock, bills and payments stay; from the next
  // business day on, the new rules decide. Past days are not re-billed.
  app.post("/operations/:id/upgrade", (c) => {
    const op = store.data.operations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    if (op.status === "running") return c.json({ error: "wait for the current step to finish" }, 409);
    let rb = store.data.rulebooks[op.rulebookId];
    while (rb?.supersededBy && store.data.rulebooks[rb.supersededBy]) rb = store.data.rulebooks[rb.supersededBy];
    if (!rb || rb.id === op.rulebookId || rb.status !== "approved" || !rb.approval) return c.json({ error: "there is no newer approved version of these rules" }, 409);
    const from = op.rulebookId;
    op.rulebookId = rb.id;
    op.receiptHash = rb.approval.receiptHash;
    op.log.push({ at: new Date().toISOString(), line: `switched to the approved revision ${rb.id} (was ${from}); the new rules decide from the next business day` });
    ledger.append({ kind: "operation", at: new Date().toISOString(), operation_id: op.id, rail: op.rail, receipt_hash: op.receiptHash, event: "rules_upgraded", ref: `${from}→${rb.id}` });
    store.save();
    return c.json(op);
  });

  // Ask the rail which bills are paid (local runs have no public webhook URL).
  app.post("/operations/:id/refresh", async (c) => {
    const op = store.data.operations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    try {
      const paid = await operatorFor(op).refresh();
      return c.json({ paid, operation: op });
    } catch (err) {
      return operationError(c, err);
    }
  });

  // A tenant's reply to one of our messages. The Operator reads its intent and does only what the approved rules allow; the rest waits for the owner.
  app.post("/operations/:id/replies", async (c) => {
    const op = store.data.operations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    const body = await c.req.json<{ tenant?: string; text?: string }>().catch(() => ({}) as { tenant?: string; text?: string });
    if (!body.tenant || !body.text?.trim()) return c.json({ error: "tenant and text are required" }, 400);
    try {
      return c.json(await operatorFor(op).handleReply(body.tenant, body.text), 201);
    } catch (err) {
      return operationError(c, err);
    }
  });

  app.post("/operations/:id/replies/:replyId/resolve", (c) => {
    const op = store.data.operations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    try {
      return c.json(operatorFor(op).resolveReply(c.req.param("replyId")));
    } catch (err) {
      return operationError(c, err);
    }
  });

  // Telegram bot webhook: a tenant's message goes to the operation whose tenant has that chat id. Off unless TELEGRAM_WEBHOOK_SECRET is set.
  app.post("/webhooks/telegram", async (c) => {
    const secret = deps.telegramWebhookSecret;
    if (!secret) return c.json({ error: "the Telegram webhook is not configured (set TELEGRAM_WEBHOOK_SECRET)" }, 409);
    const sent = Buffer.from(c.req.header("x-telegram-bot-api-secret-token") ?? "");
    const want = Buffer.from(secret);
    if (sent.length !== want.length || !timingSafeEqual(sent, want)) return c.json({ error: "bad secret token" }, 401);
    const update = await c.req.json<{ message?: { chat?: { id?: number | string }; text?: string } }>().catch(() => ({}) as { message?: { chat?: { id?: number | string }; text?: string } });
    const chat = update.message?.chat?.id;
    const text = update.message?.text;
    if (chat === undefined || !text) return c.json({ ignored: true });
    for (const op of Object.values(store.data.operations) as RentOperationRecord[]) {
      const tenant = Object.entries(op.contacts ?? {}).find(([, ct]) => ct.telegram_chat_id && String(ct.telegram_chat_id) === String(chat))?.[0];
      if (!tenant) continue;
      try {
        const reply = await operatorFor(op).handleReply(tenant, text);
        return c.json({ ok: true, reply: reply.id, action: reply.action, status: reply.status });
      } catch (err) {
        return operationError(c, err);
      }
    }
    return c.json({ ignored: true });
  });

  // Test mode: pay one bill as the tenant would (Stripe test card; Xendit after a channel was picked).
  app.post("/operations/:id/invoices/:invoiceId/simulate-payment", async (c) => {
    const op = store.data.operations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    try {
      await operatorFor(op).simulatePayment(c.req.param("invoiceId"));
      return c.json(op);
    } catch (err) {
      return operationError(c, err);
    }
  });

  // A bank transfer the owner saw outside the rail; paying twice this way shows the overpayment rule.
  app.post("/operations/:id/transfers", async (c) => {
    const op = store.data.operations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    const { tenant, amount } = await c.req.json<{ tenant?: string; amount?: number }>();
    try {
      operatorFor(op).recordTransfer(String(tenant), Number(amount));
      return c.json(op, 201);
    } catch (err) {
      return operationError(c, err);
    }
  });

  app.post("/operations/:id/exceptions/:exId/keep", async (c) => {
    const op = store.data.operations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    try {
      operatorFor(op).keepCredit(c.req.param("exId"));
      return c.json(op);
    } catch (err) {
      return operationError(c, err);
    }
  });

  // A refund within the rulebook's limit: no passkey. Above it, use /refund/options + /refund/verify.
  app.post("/operations/:id/exceptions/:exId/refund", async (c) => {
    const op = store.data.operations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    try {
      await operatorFor(op).refund(c.req.param("exId"), false);
      return c.json(op);
    } catch (err) {
      return operationError(c, err);
    }
  });

  app.post("/operations/:id/exceptions/:exId/refund/options", async (c) => {
    const op = store.data.operations[c.req.param("id")];
    const ex = op?.exceptions.find((x) => x.id === c.req.param("exId"));
    if (!op || !ex) return c.json({ error: "not found" }, 404);
    if (ex.status !== "open") return c.json({ error: `already ${ex.status}` }, 409);
    if (store.data.passkeys.length === 0) return c.json({ error: "register the owner's passkey first" }, 409);
    // The challenge commits to this operation, this exception and this amount.
    const nonce = crypto.getRandomValues(new Uint8Array(16));
    const challenge = createHash("sha256").update(`${op.id}|${ex.id}|${ex.tenant}|${ex.amount}`).update(nonce).digest();
    const options = await generateAuthenticationOptions({
      rpID: deps.rp.id,
      challenge: new Uint8Array(challenge),
      userVerification: "required",
      allowCredentials: store.data.passkeys.map((p) => ({ id: p.id, transports: p.transports })),
    });
    store.data.challenges.refunds[`${op.id}:${ex.id}`] = { challenge: options.challenge, amount: ex.amount, at: Date.now() };
    store.save();
    return c.json({ options, amount: ex.amount, tenant: ex.tenant });
  });

  app.post("/operations/:id/exceptions/:exId/refund/verify", async (c) => {
    const op = store.data.operations[c.req.param("id")];
    const ex = op?.exceptions.find((x) => x.id === c.req.param("exId"));
    if (!op || !ex) return c.json({ error: "not found" }, 404);
    const key = `${op.id}:${ex.id}`;
    const pending = store.data.challenges.refunds[key];
    if (!pending || Date.now() - pending.at > CHALLENGE_TTL_MS || pending.amount !== ex.amount) return c.json({ error: "refund approval expired, start again" }, 400);
    const { response } = await c.req.json<{ response: Parameters<typeof verifyAuthenticationResponse>[0]["response"] }>();
    const passkey = store.data.passkeys.find((p) => p.id === response.id);
    if (!passkey) return c.json({ error: "unknown passkey" }, 400);
    const result = await verifyAuthenticationResponse({
      response,
      expectedChallenge: pending.challenge,
      expectedOrigin: deps.rp.origin,
      expectedRPID: deps.rp.id,
      credential: { id: passkey.id, publicKey: new Uint8Array(Buffer.from(passkey.publicKey, "base64url")), counter: passkey.counter, transports: passkey.transports },
      requireUserVerification: true,
    });
    delete store.data.challenges.refunds[key];
    store.save();
    if (!result.verified) return c.json({ error: "passkey could not be verified" }, 400);
    passkey.counter = result.authenticationInfo.newCounter;
    try {
      await operatorFor(op).refund(ex.id, true);
      return c.json(op);
    } catch (err) {
      return operationError(c, err);
    }
  });

  // ── Generic runs: the approved rules' tool calls go out through the connector registry. ──

  const genericOperatorFor = (op: GenericOperationRecord) => {
    const rb = store.data.rulebooks[op.rulebookId];
    const run = rb?.lastRunId ? store.data.runs[rb.lastRunId] : undefined;
    if (!rb || rb.status !== "approved" || rb.approval?.receiptHash !== op.receiptHash || !run?.rulesPy || run.receipt?.receipt_hash !== op.receiptHash) {
      throw new OperatorError("this run's rulebook is no longer the approved one; start a new run from the approved rulebook");
    }
    const rulesPy = run.rulesPy;
    if (sha256(rulesPy) !== run.receipt.files["rules.py"]) throw new OperatorError("rules.py does not match the approved receipt");
    const constraintsJson = prepareAudit(rb.rulebook, rulesPy).files["constraints.json"]!;
    return new GenericOperator(op, rb.rulebook, {
      runRules: (scenario) => sandboxed(() => runOperate({ repoRoot, rulesPy, constraintsJson, scenario, sandbox: deps.sandbox, onLog: (line) => op.log.push({ at: new Date().toISOString(), line }) })),
      execute: (connector, tool, args) => deps.connectors.execute(connector, tool, args),
      ...(packOf(rb.rulebook) === "minimarket" ? { pack: minimarketPack(deps.scenario("minimarket") as StockScenario, (op as GenericOperationRecord & { suppliers?: SupplierContacts }).suppliers ?? {}) } : {}),
      // A dataset read from an app is read again on every step, so the rules see today's rows.
      records: async () => {
        const d = store.data.datasets[op.datasetId];
        if (!d) throw new OperatorError(`dataset ${op.datasetId} is gone`);
        if (!d.source) return d.records;
        d.records = await deps.connectors.readRecords(d.source.connector, d.source.tool, d.source.args);
        store.save();
        return d.records;
      },
      record: (b) => ledger.append({ kind: "operation", at: new Date().toISOString(), operation_id: op.id, rail: "connectors", receipt_hash: op.receiptHash, ...b }),
      durable: () => ledger.durable(),
      savedState: () => store.durable(),
      save: () => store.save(),
    });
  };

  app.post("/operations/:id/advance", async (c) => {
    const op = store.data.genericOperations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    if (op.status === "running") return c.json({ error: "this run is already running" }, 409);
    const { to } = await c.req.json<{ to?: string }>().catch(() => ({ to: undefined }));
    if (!to || !/^\d{4}-\d{2}-\d{2}$/.test(to)) return c.json({ error: "to (YYYY-MM-DD) is required" }, 400);
    let operator: GenericOperator;
    try {
      operator = genericOperatorFor(op);
    } catch (err) {
      return operationError(c, err);
    }
    op.status = "running";
    delete op.error;
    store.save();
    void enqueue(async () => {
      try {
        await operator.advance(to);
        op.status = "idle";
      } catch (err) {
        op.status = "error";
        op.error = err instanceof Error ? err.message : String(err);
      } finally {
        store.save();
      }
    });
    return c.json(op, 202);
  });

  app.post("/operations/:id/held/:hid/decline", (c) => {
    const op = store.data.genericOperations[c.req.param("id")];
    if (!op) return c.json({ error: "not found" }, 404);
    try {
      genericOperatorFor(op).decline(c.req.param("hid"));
      return c.json(op);
    } catch (err) {
      return operationError(c, err);
    }
  });

  // Sending an action above the rulebook's limit: the passkey challenge commits to that exact action.
  app.post("/operations/:id/held/:hid/approve/options", async (c) => {
    const op = store.data.genericOperations[c.req.param("id")];
    const h = op?.held.find((x) => x.id === c.req.param("hid"));
    if (!op || !h) return c.json({ error: "not found" }, 404);
    if (h.status !== "open" || h.kind !== "approval_request") return c.json({ error: "nothing to approve" }, 409);
    if (store.data.passkeys.length === 0) return c.json({ error: "register the owner's passkey first" }, 409);
    const nonce = crypto.getRandomValues(new Uint8Array(16));
    const challenge = createHash("sha256").update(`${op.id}|${h.id}|${h.tool}|${JSON.stringify(h.args)}|${h.amount}`).update(nonce).digest();
    const options = await generateAuthenticationOptions({
      rpID: deps.rp.id,
      challenge: new Uint8Array(challenge),
      userVerification: "required",
      allowCredentials: store.data.passkeys.map((p) => ({ id: p.id, transports: p.transports })),
    });
    store.data.challenges.refunds[`${op.id}:${h.id}`] = { challenge: options.challenge, amount: h.amount ?? 0, at: Date.now() };
    store.save();
    return c.json({ options, amount: h.amount, tool: h.tool });
  });

  app.post("/operations/:id/held/:hid/approve/verify", async (c) => {
    const op = store.data.genericOperations[c.req.param("id")];
    const h = op?.held.find((x) => x.id === c.req.param("hid"));
    if (!op || !h) return c.json({ error: "not found" }, 404);
    const key = `${op.id}:${h.id}`;
    const pending = store.data.challenges.refunds[key];
    if (!pending || Date.now() - pending.at > CHALLENGE_TTL_MS) return c.json({ error: "approval expired, start again" }, 400);
    const { response } = await c.req.json<{ response: Parameters<typeof verifyAuthenticationResponse>[0]["response"] }>();
    const passkey = store.data.passkeys.find((p) => p.id === response.id);
    if (!passkey) return c.json({ error: "unknown passkey" }, 400);
    const result = await verifyAuthenticationResponse({
      response,
      expectedChallenge: pending.challenge,
      expectedOrigin: deps.rp.origin,
      expectedRPID: deps.rp.id,
      credential: { id: passkey.id, publicKey: new Uint8Array(Buffer.from(passkey.publicKey, "base64url")), counter: passkey.counter, transports: passkey.transports },
      requireUserVerification: true,
    });
    delete store.data.challenges.refunds[key];
    store.save();
    if (!result.verified) return c.json({ error: "passkey could not be verified" }, 400);
    passkey.counter = result.authenticationInfo.newCounter;
    try {
      await genericOperatorFor(op).approve(h.id, true);
      return c.json(op);
    } catch (err) {
      return operationError(c, err);
    }
  });

  // The owner approves the selected answer and the exact preserved action with a passkey.
  const sendCheckTarget = (operationId: string, itemId: string) => {
    const generic = store.data.genericOperations[operationId];
    const held = generic?.held.find((h) => h.id === itemId && h.kind === "send_check");
    if (generic && held) return { item: held, resolve: (choice: "already_sent" | "send_again") => genericOperatorFor(generic).resolveSendCheck(itemId, choice, true) };
    const operation = store.data.operations[operationId];
    const exception = operation?.exceptions.find((ex) => ex.id === itemId && ex.kind === "send_check");
    if (operation && exception) return { item: exception, resolve: (choice: "already_sent" | "send_again") => operatorFor(operation).resolveSendCheck(itemId, choice, true) };
    return null;
  };
  const sendCheckBinding = (operationId: string, itemId: string, item: { status: string; sendCheck?: unknown }, choice: string) =>
    createHash("sha256").update(JSON.stringify({ operationId, itemId, item, choice })).digest("hex");

  app.get("/operations/:id/send-check/:itemId", async (c) => {
    const operationId = c.req.param("id"), itemId = c.req.param("itemId");
    const target = sendCheckTarget(operationId, itemId);
    if (!target) return c.json({ error: "not found" }, 404);
    const current = store.data.genericOperations[operationId] ?? store.data.operations[operationId];
    try { if (current) await expireSendChecks(current); } catch (err) { return operationError(c, err); }
    return c.json({ status: target.item.status, wording: SEND_CHECK_WORDING });
  });

  app.post("/operations/:id/send-check/:itemId/options", async (c) => {
    const operationId = c.req.param("id"), itemId = c.req.param("itemId");
    const target = sendCheckTarget(operationId, itemId);
    const { choice } = await c.req.json<{ choice?: string }>().catch(() => ({ choice: undefined }));
    if (!target) return c.json({ error: "not found" }, 404);
    const current = store.data.genericOperations[operationId] ?? store.data.operations[operationId];
    try { if (current) await expireSendChecks(current); } catch (err) { return operationError(c, err); }
    if (target.item.status !== "open") return c.json({ error: "This question is no longer open" }, 409);
    if (choice !== "already_sent" && choice !== "send_again") return c.json({ error: "Choose an answer" }, 400);
    if (store.data.passkeys.length === 0) return c.json({ error: "Register the owner's passkey first" }, 409);
    const binding = sendCheckBinding(operationId, itemId, target.item, choice);
    const nonce = crypto.getRandomValues(new Uint8Array(16));
    const challenge = createHash("sha256").update(binding).update(nonce).digest();
    const options = await generateAuthenticationOptions({ rpID: deps.rp.id, challenge: new Uint8Array(challenge), userVerification: "required", allowCredentials: store.data.passkeys.map((p) => ({ id: p.id, transports: p.transports })) });
    store.data.challenges.refunds[`send-check:${operationId}:${itemId}`] = { challenge: options.challenge, amount: 0, at: Date.now(), binding, choice };
    store.save();
    return c.json({ options, choice, wording: SEND_CHECK_WORDING });
  });

  app.post("/operations/:id/send-check/:itemId/verify", async (c) => {
    const operationId = c.req.param("id"), itemId = c.req.param("itemId");
    const key = `send-check:${operationId}:${itemId}`;
    const target = sendCheckTarget(operationId, itemId);
    const pending = store.data.challenges.refunds[key];
    if (!target) return c.json({ error: "not found" }, 404);
    if (!pending?.choice || !pending.binding || Date.now() - pending.at > CHALLENGE_TTL_MS || pending.binding !== sendCheckBinding(operationId, itemId, target.item, pending.choice)) return c.json({ error: "Approval expired or the action changed" }, 400);
    const { response } = await c.req.json<{ response: Parameters<typeof verifyAuthenticationResponse>[0]["response"] }>();
    const passkey = store.data.passkeys.find((p) => p.id === response.id);
    if (!passkey) return c.json({ error: "unknown passkey" }, 400);
    if (store.data.challenges.refunds[key] !== pending) return c.json({ error: "Approval already used" }, 409);
    delete store.data.challenges.refunds[key]; // Consume before verification so parallel requests cannot reuse it.
    store.save();
    const result = await verifyAuthenticationResponse({ response, expectedChallenge: pending.challenge, expectedOrigin: deps.rp.origin, expectedRPID: deps.rp.id, credential: { id: passkey.id, publicKey: new Uint8Array(Buffer.from(passkey.publicKey, "base64url")), counter: passkey.counter, transports: passkey.transports }, requireUserVerification: true });
    if (!result.verified) return c.json({ error: "passkey could not be verified" }, 400);
    if (pending.binding !== sendCheckBinding(operationId, itemId, target.item, pending.choice)) return c.json({ error: "The action changed" }, 409);
    passkey.counter = result.authenticationInfo.newCounter;
    try { return c.json({ item: await target.resolve(pending.choice) }); } catch (err) { return operationError(c, err); }
  });

  // Rail webhooks: verified with the rail's secret, matched to the operation that sent the bill.
  app.post("/webhooks/:rail", async (c) => {
    const id = c.req.param("rail");
    const raw = await c.req.text();
    const headers: Record<string, string> = {};
    c.req.raw.headers.forEach((v, k) => (headers[k.toLowerCase()] = v));
    let event;
    try {
      event = railFor(id).parseWebhook(raw, headers);
    } catch (err) {
      if (err instanceof WebhookVerificationError) return c.json({ error: err.message }, 400);
      return operationError(c, err);
    }
    if (!event) return c.json({ ignored: true });
    for (const op of Object.values(store.data.operations).filter((o) => o.rail === id)) {
      if (!op.invoices.some((i) => i.invoiceId === event.invoiceId)) continue;
      // A bill settled in someone else's sub-account (or one that names none) is not this owner's money: reject it.
      if (railFor(id).perMerchantAccount && (!event.account || event.account !== store.data.railAccounts?.[id])) {
        return c.json({ error: "this event's sub-account does not match the owner of the operation; ignored" }, 403);
      }
      try {
        operatorFor(op).handleEvent(event);
      } catch (err) {
        return operationError(c, err);
      }
      return c.json({ received: true, operation: op.id });
    }
    return c.json({ ignored: true, reason: "no operation sent this bill" });
  });

  // ── The scheduler: advances every operation up to its business date, the same way the manual endpoints do. ──

  // Operations advance independently: one slow operation (many messages, a slow model) never holds up the others,
  // and an operation is never advanced twice at once. Only the sandbox itself is single-file (see `sandboxed`).
  const inFlight = new Set<string>();
  /** One pass over the operations as they are now (new ones are picked up on the next pass). Returns the ids advanced. */
  const schedulerTick = async (nowMs = Date.now()): Promise<string[]> => {
    const ops: Scheduled<OperationRecord | GenericOperationRecord>[] = [...Object.values(store.data.operations), ...Object.values(store.data.genericOperations)];
    for (const op of ops) await expireSendChecks(op, nowMs);
    const results = await Promise.all(ops.map((op) => (inFlight.has(op.id) ? null : scheduleOne(op, nowMs))));
    return results.filter((id): id is string => !!id);
  };

  const scheduleOne = async (op: Scheduled<OperationRecord | GenericOperationRecord>, nowMs: number): Promise<string | null> => {
    inFlight.add(op.id);
    try {
      {
        const memo = memoOf(op);
        // A manual advance since the pause means someone is looking at it again.
        if (memo.paused && memo.pausedAt !== op.clock) Object.assign(memo, { paused: false, failures: 0, pausedAt: undefined });
        const to = dueTarget(op, schedulerCfg, nowMs);
        if (!to) return null;
        const generic = "kind" in op && op.kind === "generic";
        let run: (to: string) => Promise<unknown>;
        try {
          if (generic) {
            const operator = genericOperatorFor(op as GenericOperationRecord);
            run = (d) => operator.advance(d);
          } else {
            const operator = operatorFor(op as OperationRecord, (line) => op.log.push({ at: new Date().toISOString(), line }));
            run = (d) => operator.advance(d);
          }
        } catch (err) {
          // The approved rulebook is gone or superseded: nothing to run until the owner acts.
          Object.assign(memo, { lastError: err instanceof Error ? err.message : String(err), paused: true, pausedAt: op.clock });
          store.save();
          return null;
        }
        op.status = "running";
        delete op.error;
        store.save();
        let failure: unknown;
        try {
          await run(to);
        } catch (err) {
          failure = err ?? new Error("advance failed");
        }
        if (failure === undefined) {
          op.status = "idle";
          memo.failures = 0;
          delete memo.lastError;
          memo.lastAdvanceAt = new Date().toISOString();
          memo.lastTarget = to;
          store.save();
          return op.id;
        } else {
          const message = failure instanceof Error ? failure.message : String(failure);
          op.status = "error";
          op.error = message;
          memo.lastError = message;
          memo.failures += 1;
          // Retried on the next tick; after maxFailures in a row it waits for the owner.
          if (memo.failures >= schedulerCfg.maxFailures) Object.assign(memo, { paused: true, pausedAt: op.clock });
        }
        store.save();
      }
    } finally {
      inFlight.delete(op.id);
    }
    return null;
  };
  if (schedulerCfg.enabled) setInterval(() => { void schedulerTick().catch(() => console.error("Scheduler could not complete this pass.")); }, schedulerCfg.tickMs).unref();

  return Object.assign(app, { schedulerTick });
}
