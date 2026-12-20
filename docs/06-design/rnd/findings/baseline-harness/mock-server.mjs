// Serves the built reeve-web (dist/) plus a tiny synthetic /api, so the owner app opens signed in.
// Synthetic data only: no real account, no network calls out. Usage: node mock-server.mjs <dist-dir> [port]
import { createServer } from "node:http";
import { readFile, stat } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { gzipSync } from "node:zlib";

const root = process.argv[2];
const port = Number(process.argv[3] ?? 4173);
if (!root) throw new Error("usage: node mock-server.mjs <dist-dir> [port]");

const types = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css", ".json": "application/json", ".webmanifest": "application/manifest+json", ".png": "image/png", ".svg": "image/svg+xml" };
const compressible = new Set([".html", ".js", ".mjs", ".css", ".json", ".webmanifest", ".svg"]);

// Synthetic answers. The account is a pseudonym; nothing here is a real person.
const api = {
  "/api/auth/me": { account: { id: "acc-test", name: "Test owner", email: null, passkeys: 1 }, emailLogin: false },
  "/api/health": { llm: "sample", sandbox: "local", passkeys: 1, ledgerIntact: true },
  "/api/ledger": { intact: true, merkleRoot: null, entries: [] },
  "/api/rulebooks": [],
  "/api/packs": [],
  "/api/providers": { providers: [], default: "" },
};

createServer(async (req, res) => {
  const url = new URL(req.url, "http://x");
  if (url.pathname.startsWith("/api/")) {
    const body = api[url.pathname] ?? { error: "not found" };
    res.writeHead(url.pathname in api ? 200 : 404, { "content-type": "application/json", "cache-control": "no-store" });
    return res.end(JSON.stringify(body));
  }
  let file = join(root, normalize(url.pathname));
  if (!file.startsWith(root)) return res.writeHead(403).end();
  try {
    if ((await stat(file)).isDirectory()) file = join(file, "index.html");
  } catch {
    file = join(root, "index.html"); // single-page app fallback
  }
  try {
    let data = await readFile(file);
    const ext = extname(file);
    const headers = { "content-type": types[ext] ?? "application/octet-stream" };
    // Production hosting serves compressed text; do the same so download size is the wire size.
    if (compressible.has(ext) && /\bgzip\b/.test(req.headers["accept-encoding"] ?? "")) {
      data = gzipSync(data, { level: 9 });
      headers["content-encoding"] = "gzip";
    }
    res.writeHead(200, headers).end(data);
  } catch {
    res.writeHead(404).end();
  }
}).listen(port, "127.0.0.1", () => console.log(`mock server on http://127.0.0.1:${port}`));
