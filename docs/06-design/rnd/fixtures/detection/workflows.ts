// 20 synthetic workflows (none about rent). Compact on purpose: build() expands each into a full generic Rulebook.
// Records are generated from a fixed seed so every run sees the same data. Names are made up, no real people or emails.
import { Rulebook, type GenericScenario } from "@reeve/core";

type Cond = [field: string, op: string, value: number | string | null];
type Rule = { every: string; match: "all" | "any"; c: Cond[]; tool: string; amount: string | null; once: boolean; text: string };
export type Spec = {
  id: string; type: string; title: string; entity: string; fields: string; rules: Rule[];
  ap?: [string, number][]; nv?: [string, "all" | "any", Cond[]][];
  kpi?: { every: string; agg: "sum" | "count"; f: string | null; c: Cond[]; if: "above" | "below"; th: number };
};
const r = (every: string, c: Cond[], tool: string, amount: string | null, once: boolean, text: string, match: "all" | "any" = "all"): Rule => ({ every, match, c, tool, amount, once, text });
const D = "day", W1 = "week:0", PAID: Cond = ["status", "neq", "paid"];

export const SPECS: Spec[] = [
  // Invoices and bills
  { id: "W01", type: "invoices", title: "Overdue customer invoice email", entity: "Invoice", fields: "id,customer,email,amount:n,due:d,status",
    rules: [r(D, [PAID, ["due", "days_since_gte", 7]], "GMAIL_SEND_EMAIL", "amount", true, "Invoice {id} for {customer} is overdue"), r(D, [PAID, ["due", "days_until_lte", 3]], "GMAIL_SEND_EMAIL", "amount", false, "Invoice {id} is due on {due}")],
    ap: [["*", 5000000]], nv: [["*", "all", [["status", "eq", "disputed"]]]], kpi: { every: W1, agg: "sum", f: "amount", c: [PAID], if: "above", th: 20000000 } },
  { id: "W02", type: "invoices", title: "Supplier bill due soon", entity: "Bill", fields: "id,supplier,amount:n,due:d,status",
    rules: [r(D, [["status", "eq", "open"], ["due", "days_until_lte", 5]], "SLACK_SEND_MESSAGE", "amount", false, "Bill {id} from {supplier} is due on {due}")], ap: [["*", 10000000]], nv: [["*", "all", [["supplier", "eq", "blocked_supplier"]]]] },
  { id: "W03", type: "invoices", title: "Loan installment reminder", entity: "Loan", fields: "id,borrower,installment:n,due:d,status",
    rules: [r(D, [PAID, ["due", "days_until_lte", 2]], "TELEGRAM_SEND_MESSAGE", "installment", false, "Installment {installment} due {due}"), r(D, [PAID, ["due", "days_since_gte", 10]], "GMAIL_SEND_EMAIL", "installment", true, "Installment {id} is 10 days late")],
    ap: [["GMAIL_SEND_EMAIL", 3000000]], nv: [["*", "all", [["borrower", "eq", "blocked_borrower"]]]], kpi: { every: W1, agg: "count", f: null, c: [["status", "eq", "overdue"]], if: "above", th: 3 } },
  { id: "W04", type: "invoices", title: "Expense claim over the limit", entity: "Claim", fields: "id,staff,amount:n,submitted:d,status",
    rules: [r(D, [["status", "eq", "submitted"], ["amount", "gt", 0]], "SLACK_SEND_MESSAGE", "amount", true, "Claim {id} of {amount} is waiting"), r(W1, [["status", "eq", "submitted"], ["submitted", "days_since_gte", 5]], "SLACK_SEND_MESSAGE", null, false, "Claim {id} is 5 days old")], ap: [["*", 1000000]], nv: [["*", "all", [["staff", "eq", "suspended_staff"]]]] },
  // Subscriptions
  { id: "W05", type: "subscriptions", title: "Subscription renewal notice", entity: "Subscription", fields: "id,customer,price:n,renews:d,status",
    rules: [r(D, [["status", "eq", "active"], ["renews", "days_until_lte", 7]], "GMAIL_SEND_EMAIL", "price", true, "Your plan renews on {renews}")], ap: [["*", 2000000]], nv: [["*", "all", [["customer", "eq", "blocked_customer"]]]], kpi: { every: "month:1", agg: "sum", f: "price", c: [["status", "eq", "active"]], if: "below", th: 5000000 } },
  { id: "W06", type: "subscriptions", title: "Trial ending offer", entity: "Trial", fields: "id,customer,ends:d,sessions:n,fee:n,status",
    rules: [r(D, [["status", "eq", "trial"], ["ends", "days_until_lte", 2]], "GMAIL_SEND_EMAIL", "fee", true, "Your trial ends on {ends}"), r(D, [["status", "eq", "trial"], ["sessions", "lt", 3]], "TELEGRAM_SEND_MESSAGE", null, true, "Only {sessions} sessions used")], ap: [["*", 500000]], nv: [["*", "all", [["status", "eq", "cancelled"]]]] },
  { id: "W07", type: "subscriptions", title: "Warranty expiry offer", entity: "Warranty", fields: "id,customer,product,value:n,expires:d,status",
    rules: [r(D, [["status", "neq", "claimed"], ["expires", "days_until_lte", 14]], "GMAIL_SEND_EMAIL", "value", true, "Warranty for {product} ends {expires}")], ap: [["*", 4000000]], nv: [["*", "any", [["status", "eq", "claimed"], ["status", "eq", "void"]]]] },
  // Marketing posts
  { id: "W08", type: "marketing", title: "Publish approved posts", entity: "Post", fields: "id,channel,title,publish:d,budget:n,status",
    rules: [r(D, [["status", "eq", "approved"], ["publish", "days_until_lte", 1]], "INSTAGRAM_CREATE_POST", "budget", true, "Publish {title}")], ap: [["*", 2000000]], nv: [["*", "all", [["channel", "eq", "banned_channel"]]]], kpi: { every: W1, agg: "count", f: null, c: [["status", "eq", "approved"]], if: "below", th: 3 } },
  { id: "W09", type: "marketing", title: "Stale draft chase", entity: "Draft", fields: "id,owner,title,updated:d,cost:n,status",
    rules: [r(W1, [["status", "eq", "draft"], ["updated", "days_since_gte", 5]], "SLACK_SEND_MESSAGE", "cost", false, "Draft {title} is stale")], ap: [["*", 1000000]], nv: [["*", "all", [["owner", "eq", "left_company"]]]], kpi: { every: W1, agg: "count", f: null, c: [["status", "eq", "draft"]], if: "above", th: 4 } },
  { id: "W10", type: "marketing", title: "Lead follow up", entity: "Lead", fields: "id,name,contact,value:n,last_contact:d,stage",
    rules: [r(D, [["stage", "neq", "won"], ["stage", "neq", "lost"], ["last_contact", "days_since_gte", 7]], "WHATSAPP_SEND_MESSAGE", "value", false, "Hi {name}, still interested?"), r("week:3", [["stage", "eq", "proposal"], ["value", "gte", 5000000]], "SLACK_SEND_MESSAGE", "value", false, "Big proposal {id} is open")],
    ap: [["WHATSAPP_SEND_MESSAGE", 20000000]], nv: [["*", "all", [["contact", "eq", "do_not_contact"]]]] },
  { id: "W11", type: "marketing", title: "Review request after delivery", entity: "Order", fields: "id,customer,total:n,delivered:d,review",
    rules: [r(D, [["review", "empty", null], ["delivered", "days_since_gte", 3]], "WHATSAPP_SEND_MESSAGE", "total", true, "How was order {id}?")], nv: [["*", "all", [["customer", "eq", "blocked_customer"]]]], ap: [["*", 8000000]] },
  // Stock alerts
  { id: "W12", type: "stock", title: "Low stock alert", entity: "Item", fields: "id,item,stock:n,unit_cost:n,status",
    rules: [r(D, [["stock", "lt", 10], ["status", "neq", "discontinued"]], "SLACK_SEND_MESSAGE", "unit_cost", false, "{item} is low: {stock} left")], ap: [["*", 2000000]], nv: [["*", "all", [["item", "eq", "recalled_item"]]]], kpi: { every: W1, agg: "count", f: null, c: [["stock", "lt", 10]], if: "above", th: 3 } },
  { id: "W13", type: "stock", title: "Expiring stock markdown", entity: "Batch", fields: "id,item,units:n,value:n,expires:d",
    rules: [r(D, [["units", "gt", 0], ["expires", "days_until_lte", 10]], "GOOGLESHEETS_UPDATE", "value", false, "Mark down {item}, expires {expires}")], ap: [["*", 3000000]], nv: [["*", "all", [["item", "eq", "recalled_item"]]]], kpi: { every: W1, agg: "sum", f: "value", c: [["units", "gt", 0]], if: "above", th: 6000000 } },
  { id: "W14", type: "stock", title: "Reorder request", entity: "Item", fields: "id,item,stock:n,cost:n,supplier_status",
    rules: [r(D, [["stock", "lte", 5], ["supplier_status", "eq", "active"]], "GMAIL_SEND_EMAIL", "cost", true, "Please quote {item}"), r("week:4", [["stock", "eq", 0]], "SLACK_SEND_MESSAGE", null, false, "{item} is out of stock")], ap: [["GMAIL_SEND_EMAIL", 7500000]], nv: [["*", "all", [["item", "eq", "recalled_item"]]]] },
  // Operations and service
  { id: "W15", type: "operations", title: "Ticket response deadline", entity: "Ticket", fields: "id,customer,opened:d,refund:n,priority,status",
    rules: [r(D, [["status", "eq", "open"], ["opened", "days_since_gte", 2], ["priority", "eq", "high"]], "SLACK_SEND_MESSAGE", "refund", false, "Ticket {id} is late"), r(D, [["status", "eq", "open"], ["opened", "days_since_gte", 5]], "SLACK_SEND_MESSAGE", null, true, "Ticket {id} is very late")], ap: [["*", 400000]], nv: [["*", "all", [["customer", "eq", "vip_blocked"]]]], kpi: { every: W1, agg: "count", f: null, c: [["status", "eq", "open"]], if: "above", th: 5 } },
  { id: "W16", type: "operations", title: "Class booking reminder", entity: "Booking", fields: "id,name,class_date:d,paid:n,status",
    rules: [r(D, [["status", "eq", "booked"], ["class_date", "days_until_lte", 1]], "TELEGRAM_SEND_MESSAGE", "paid", false, "Hi {name}, class on {class_date}")], ap: [["*", 300000]], nv: [["*", "all", [["name", "eq", "blocked_name"]]]] },
  { id: "W17", type: "operations", title: "Equipment maintenance due", entity: "Machine", fields: "id,machine,next_service:d,hours:n,repair_cost:n",
    rules: [r("week:0", [["next_service", "days_until_lte", 14]], "SLACK_SEND_MESSAGE", "repair_cost", false, "Service {machine} by {next_service}"), r(D, [["hours", "gte", 500]], "SLACK_SEND_MESSAGE", "repair_cost", true, "{machine} passed 500 hours")], ap: [["*", 6000000]], nv: [["*", "all", [["machine", "eq", "retired_machine"]]]] },
  { id: "W18", type: "operations", title: "Delivery delay notice", entity: "Delivery", fields: "id,customer,promised:d,shipping_fee:n,status",
    rules: [r(D, [["status", "neq", "delivered"], ["promised", "days_since_gte", 1]], "WHATSAPP_SEND_MESSAGE", "shipping_fee", true, "Sorry, order {id} is late")], ap: [["*", 500000]], nv: [["*", "all", [["status", "eq", "returned"]]]] },
  { id: "W19", type: "operations", title: "Appointment no show follow up", entity: "Appointment", fields: "id,client,visit:d,deposit:n,status",
    rules: [r(D, [["status", "eq", "no_show"], ["visit", "days_since_gte", 1]], "WHATSAPP_SEND_MESSAGE", "deposit", true, "We missed you, {client}")], nv: [["*", "all", [["client", "eq", "blocked_client"]]]], ap: [["*", 1500000]] },
  { id: "W20", type: "operations", title: "Contract end reminder", entity: "Contract", fields: "id,staff,ends:d,salary:n,status",
    rules: [r("week:0", [["status", "eq", "active"], ["ends", "days_until_lte", 30]], "GMAIL_SEND_EMAIL", "salary", false, "Contract of {staff} ends {ends}")], ap: [["*", 9000000]], nv: [["*", "all", [["staff", "eq", "resigned_staff"]]]] },
];

const sched = (s: string) => {
  const [every, n] = s.split(":");
  return { every: every as "day" | "week" | "month", weekday: every === "week" ? Number(n) : null, day_of_month: every === "month" ? Number(n) : null };
};
const cond = ([field, op, value]: Cond) => ({ field, op: op as never, value });

export function build(s: Spec): Rulebook {
  const fields = s.fields.split(",").map((f) => { const [name, t] = f.split(":"); return { name: name!, type: t === "n" ? "number" as const : t === "d" ? "date" as const : "text" as const }; });
  const cards: unknown[] = s.rules.map((x, i) => ({ id: `R${i + 1}`, kind: "rule", type: "generic_rule", title: `${s.title} ${i + 1}`, source_quote: s.title, schedule: sched(x.every), match: x.match, conditions: x.c.map(cond),
    action: { connector: x.tool.split("_")[0]!.toLowerCase(), tool: x.tool, args: [{ name: "text", template: x.text }], amount_field: x.amount }, once_per_record: x.once }));
  let n = s.rules.length;
  for (const [tool, above] of s.ap ?? []) cards.push({ id: `R${++n}`, kind: "constraint", type: "generic_approval", title: `Approval above ${above}`, source_quote: s.title, tool, amount_above: above });
  for (const [tool, match, c] of s.nv ?? []) cards.push({ id: `R${++n}`, kind: "constraint", type: "generic_never", title: "Never send", source_quote: s.title, tool, match, conditions: c.map(cond) });
  if (s.kpi) cards.push({ id: `R${++n}`, kind: "kpi", type: "generic_kpi", title: `${s.title} KPI`, source_quote: s.title, schedule: sched(s.kpi.every), aggregate: s.kpi.agg, field: s.kpi.f, match: "all", conditions: s.kpi.c.map(cond), alert_if: s.kpi.if, threshold: s.kpi.th });
  return Rulebook.parse({ pack: "generic", business_name: `Synthetic ${s.id}`, currency: "IDR", questions: [], assumptions: [],
    data: { entity: s.entity, entity_plural: `${s.entity}s`, key_field: "id", fields, source: { connector: "csv", tool: null } }, cards });
}

const rng = (seed: number) => () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
export const SEED = 20261221, RECORDS = 12;
const START = Date.parse("2026-11-02T00:00:00Z");
const dayStr = (off: number) => new Date(START + off * 86400000).toISOString().slice(0, 10);

/** 12 records per workflow, with values placed just below, on and just above every threshold in the rulebook; one in ten numbers is missing. */
export function scenario(s: Spec, rb: Rulebook, idx: number): GenericScenario {
  const rand = rng(SEED + idx), pick = <T,>(a: T[]) => a[Math.floor(rand() * a.length)]!;
  const conds = rb.cards.flatMap((c) => ("conditions" in c ? c.conditions : []));
  const limits = rb.cards.flatMap((c) => (c.type === "generic_approval" ? [c.amount_above] : []));
  const amountFields = new Set(rb.cards.flatMap((c) => (c.type === "generic_rule" && c.action.amount_field ? [c.action.amount_field] : [])));
  const pool = (name: string, type: string): (string | number)[] => {
    const mine = conds.filter((c) => c.field === name);
    if (type === "date") return [0, -2, 5, 20, ...mine.flatMap((c) => { const v = Number(c.value); return c.op === "days_since_gte" ? [-(v - 1), -v, -(v + 1)] : [v - 1, v, v + 1]; })].map(dayStr);
    if (type === "number") return [0, 100000, ...mine.flatMap((c) => [Number(c.value) - 1, Number(c.value), Number(c.value) + 1]), ...(amountFields.has(name) ? limits.flatMap((l) => [l - 1, l, l + 1, l * 2]) : [])];
    return [...mine.map((c) => String(c.value)), "other"];
  };
  const fields = rb.data!.fields;
  const records = Array.from({ length: RECORDS }, (_, i) => Object.fromEntries(fields.map((f) => {
    if (f.name === "id") return ["id", `${s.id}-${String(i + 1).padStart(2, "0")}`];
    const p = pool(f.name, f.type);
    if (f.type === "number" && rand() < 0.1) return [f.name, null];
    return [f.name, f.type === "text" && !conds.some((c) => c.field === f.name) ? `${f.name}-${i + 1}` : pick(p)];
  })));
  const textFields = fields.filter((f) => f.type === "text" && conds.some((c) => c.field === f.name));
  const updates = textFields.length ? Array.from({ length: 3 }, () => { const f = pick(textFields); return { day: 1 + Math.floor(rand() * 20), key: String(pick(records).id), field: f.name, value: String(pick(pool(f.name, "text"))) }; }) : [];
  return { pack: "generic", start_date: "2026-11-02", days: 30, key_field: "id", records, updates };
}
