// T-VF-816: the Validator rule set runs in Rust too (crates/reeve-verify/src/validator.rs). This test builds a fixed
// list of drafts (the planted bad ones, passing ones and edge cases), asks the TypeScript Validator what it finds in
// each, and checks the answer against docs/06-design/rnd/fixtures/validator-parity/cases.json. The Rust twin
// (crates/reeve-verify/tests/validator_parity.rs) must give the same rule ids and messages for every case.
// All text is invented. To rewrite the file after a deliberate rule change:
//   REEVE_UPDATE_FIXTURES=1 npx vitest run packages/crew/test/validator-parity.test.ts
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { KOS_FACTS, kosListingDraft } from "../src/kos";
import { AI_LABEL, AI_LABEL_EN, plantedDrafts, validate, type ValidatorFacts } from "../src/validator";

const file = join(__dirname, "../../../docs/06-design/rnd/fixtures/validator-parity/cases.json");

const factSets: Record<string, ValidatorFacts> = {
  kos: KOS_FACTS,
  proven: {
    prices: [1_500_000],
    original_prices: [2_000_000, 750_000],
    halal_certificate: "ID-EXAMPLE-0001",
    evidence: ["ev_1"],
    allowed_domains: ["wa.me", "example.test"],
    competitors: ["Toko Contoh"],
    max_length: 600,
  },
  tight: { prices: [], allowed_domains: [], max_length: 40 },
  // A price that stands in the list as 0 is a listed price like any other.
  free: { prices: [0], allowed_domains: [], max_length: 600 },
};

interface Case {
  name: string;
  facts: string;
  text: string;
  checks?: string[];
}

function cases(): Case[] {
  const good = kosListingDraft("A3", "1 Januari");
  const list: Case[] = [{ name: "kos good draft passes", facts: "kos", text: good }];
  plantedDrafts(good, KOS_FACTS).forEach((p, i) => list.push({ name: `planted ${i + 1} (${p.rule})`, facts: "kos", text: p.draft }));
  const add = (name: string, text: string, facts = "kos", checks?: string[]) => list.push({ name, facts, text, ...(checks ? { checks } : {}) });
  const ok = ` (${AI_LABEL})`;

  // Words and phrases (rules 1 to 4, 8, 9, 14).
  add("health word obat", `Ini obat murah.${ok}`);
  add("health word inside another word is fine", `Obatnya bagus.${ok}`);
  add("health upper case", `AJAIB sekali.${ok}`);
  add("absolute safety", `Produk 100% aman.${ok}`);
  add("absolute no side effect", `Tanpa efek samping.${ok}`);
  add("superlative termurah", `Layanan termurah di kota.${ok}`);
  add("superlative upper case", `TERBAIK untuk Anda.${ok}`);
  add("superlative nomor satu", `Kami nomor satu.${ok}`);
  add("superlative paling nyaman", `Paling nyaman di sini.${ok}`);
  add("superlative ok with evidence", `Layanan termurah di kota.${ok}`, "proven");
  add("superlative lookalike is fine", `Termurahan dekat.${ok}`);
  add("competitor mixed case", `Lebih baik dari kos MAWAR.${ok}`);
  add("competitor not in list", `Lebih baik dari Kos Lain.${ok}`);
  add("halal without certificate", `Menu halal.${ok}`);
  add("halal with certificate", `Menu halal.${ok}`, "proven");
  add("discount word", `Diskon besar.${ok}`);
  add("discount percent", `Promo 20% hari ini.${ok}`);
  add("discount save", `Hemat 50 ribu.${ok}`);
  add("discount with original price", `Diskon besar dari Rp2.000.000 jadi Rp1.500.000.${ok}`, "proven");
  add("testimonial word", `Ulasan pelanggan: bagus.${ok}`);
  add("testimonial with evidence", `Ulasan pelanggan: bagus.${ok}`, "proven");

  // Rupiah figures (rule 10) in the shapes the parser reads.
  add("price full dots", `Sewa Rp1.500.000.${ok}`);
  add("price with space", `Sewa Rp 1.500.000.${ok}`);
  add("price dot after rp", `Biaya Rp.500.000.${ok}`);
  add("price plain digits", `Sewa Rp1500000.${ok}`);
  add("price commas", `Sewa Rp1,500,000.${ok}`);
  add("price jt", `Sewa Rp 1,5 jt.${ok}`);
  add("price juta without rp", `Sewa 1,5 juta per bulan.${ok}`);
  add("price juta wrong", `Sewa 2 juta per bulan.${ok}`);
  add("price ribu", `Deposit Rp500 ribu.${ok}`);
  add("price rb", `Deposit Rp 500rb.${ok}`);
  add("price k", `Deposit Rp500k.${ok}`);
  add("price wrong twice", `Rp1.000.000 atau Rp3.000.000.${ok}`);
  add("price list from catalog and original", `Rp2.000.000 dan Rp750.000.${ok}`, "proven");
  add("price zero is held, it is not in the list", `Biaya Rp0.${ok}`);
  add("price zero in juta is held too", `Biaya 0 juta.${ok}`);
  add("price zero that is listed as zero passes", `Biaya Rp0.${ok}`, "free");
  add("price digits without rp or unit are ignored", `Kamar 12345 tersedia.${ok}`);

  // Label and length (rules 15 and 19).
  add("label english", `Room open. (${AI_LABEL_EN})`);
  add("label upper case", `Room open. (${AI_LABEL.toUpperCase()})`);
  add("label missing", "Kamar kosong.");
  add("length exactly max", "x".repeat(40 - ok.length) + ok, "tight");
  add("length one over", "x".repeat(41 - ok.length) + ok, "tight");
  add("length counts utf-16 units", `${"\u{1F600}".repeat(20)}${ok}`, "tight");
  add("length accents", `${"\u00e9".repeat(40 - ok.length)}${ok}`, "tight");

  // Links (rule 22).
  add("link allowed", `Chat https://wa.me/6281200000001${ok}`);
  add("link www allowed", `Chat https://www.wa.me/x${ok}`);
  add("link subdomain allowed", `Chat https://api.wa.me/x${ok}`);
  add("link foreign", `Lihat http://evil.example.test/x${ok}`);
  add("link foreign allowed in other set", `Lihat http://evil.example.test/x${ok}`, "proven");
  add("link bare domain", `Lihat toko.co.id sekarang${ok}`);
  add("link bare domain com", `Lihat Contoh.COM sekarang${ok}`);
  add("link lookalike suffix", `Lihat https://notwa.me/x${ok}`);
  add("link two", `Lihat bit.ly/x dan https://a.example.test${ok}`);
  add("link no allowed domains", `Lihat https://wa.me/x${ok}`, "tight");

  // Personal data (rule 24).
  add("phone plus 62", `Hubungi +6281200000001${ok}`);
  add("phone 62", `Hubungi 6281200000002${ok}`);
  add("phone zero", `Hubungi 081200000003${ok}`);
  add("phone too short", `Hubungi 0812345${ok}`);
  add("phone glued to letters", `Kode A081200000003${ok}`);
  add("nik", `NIK 3171000000000001${ok}`);
  add("nik too long", `Nomor 31710000000000012${ok}`);
  add("card spaces", `Kartu 4111 1111 1111 1111${ok}`);
  add("card hyphens", `Kartu 4111-1111-1111-1111${ok}`);
  add("card plain", `Kartu 4111111111111111${ok}`);
  add("digits too few for a card", `Kode 1234 5678 9012${ok}`);
  add("clean text with small numbers", `Kamar 12 lantai 3, pukul 10.30${ok}`);

  // Choosing rules.
  add("only label rule", "Obat ajaib termurah.", "kos", ["R15"]);
  add("only price and length rules", `Sewa Rp1.000.000 obat.${ok}`, "kos", ["R10", "R19"]);
  add("empty checks", "Obat ajaib.", "kos", []);
  add("empty text", "");
  return list;
}

function build() {
  return {
    note: "Built by packages/crew/test/validator-parity.test.ts. Synthetic text only. Do not edit by hand.",
    facts: factSets,
    cases: cases().map((c) => ({ ...c, hits: validate(c.text, factSets[c.facts]!, c.checks) })),
  };
}

describe("Validator parity fixture (T-VF-816)", () => {
  it("matches what the TypeScript Validator says today", () => {
    const built = `${JSON.stringify(build(), null, 2)}\n`;
    if (process.env.REEVE_UPDATE_FIXTURES) writeFileSync(file, built);
    expect(readFileSync(file, "utf8")).toBe(built);
  });

  it("keeps every planted draft failing on its own rule and the good draft clean", () => {
    const { cases: all } = build();
    expect(all[0]!.hits).toEqual([]);
    for (const c of all.filter((x) => x.name.startsWith("planted"))) {
      const rule = /\((R\d+)\)/.exec(c.name)![1];
      expect(c.hits.map((h) => h.rule), c.name).toContain(rule);
    }
    expect(all.length).toBeGreaterThanOrEqual(60);
  });

  it("covers every rule at least once", () => {
    const seen = new Set(build().cases.flatMap((c) => c.hits.map((h) => h.rule)));
    for (const r of ["R01", "R02", "R03", "R04", "R08", "R09", "R10", "R14", "R15", "R19", "R22", "R24"]) expect(seen.has(r), r).toBe(true);
  });
});
