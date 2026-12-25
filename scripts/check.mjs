// `npm run check`: every repo check in one go. Exit 1 if any check fails.
import { run as docs } from "./checks/check-docs.mjs";
import { run as freshness } from "./checks/check-docs-freshness.mjs";
import { run as rules } from "./checks/check-business-rules.mjs";
import { run as env } from "./checks/check-env.mjs";
import { run as secrets } from "./checks/check-secrets.mjs";
import { run as tracker } from "./checks/check-tracker.mjs";
import { run as design } from "./checks/check-design.mjs";
import { run as cards } from "./checks/check-cards.mjs";

const results = [docs(), freshness(), rules(), env(), secrets(), tracker(), design(), cards()];
const failed = results.filter((ok) => !ok).length;
console.log(failed ? `\n${failed} check(s) failed.` : "\nAll checks passed.");
process.exit(failed ? 1 : 0);
