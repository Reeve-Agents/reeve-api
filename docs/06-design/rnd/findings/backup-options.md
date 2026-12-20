# Hosted data backup options

Checked 2026-12-20. No production system was accessed. Rp0 candidates use existing equipment or free allowances only; none guarantees free operation at any scale. The restore exercise below is local synthetic data, not a hosted database restore.

| Option | Public cost and limits | Restore test result and limits |
|---|---|---|
| Local export and copy to existing storage | PostgreSQL dump tools are included with PostgreSQL; local disk costs no new subscription when already available. Supabase recommends off-site exports for its free tier. Rp0 candidate if capacity exists. [PostgreSQL](https://www.postgresql.org/docs/current/app-pgdump.html), [Supabase](https://supabase.com/docs/guides/platform/backups). | Synthetic local file copy and receipt-chain restore passed below. A database export, import and restore have not been tested. An offline copy alone is not off-site. |
| Supabase Pro daily database backup | From $25/month, seven days of daily backups; overages and additional services can cost extra. Not Rp0. [Pricing](https://supabase.com/pricing), [backups](https://supabase.com/docs/guides/platform/backups). | Not tested. The provider describes database backups; object storage contents need separate protection. |
| Cloudflare R2 Standard object storage | 10 GB-month, 1 million Class A and 10 million Class B requests/month free; egress free. Overages are billed. Rp0 candidate within every free limit and eligibility conditions. [Pricing](https://developers.cloudflare.com/r2/pricing/). | Not tested. Upload and download need integration and tested access; no cloud backup was created. |
| Restic to existing disk or supported storage | Restic is free and open source; storage and operations may cost money. Rp0 candidate with existing storage. [Restic](https://restic.net/). | Not tested. It is a separate backup tool, not the local copy exercise below. |

## Synthetic local restore, Rp0

From the repository root, run `npx tsx scripts/rnd/backup-restore.ts`. It creates a new temporary directory, writes two synthetic receipts through the actual `Ledger`, copies the JSONL file to a backup and then a separate restore, checks the restored bytes, entry count and remembered head, and runs the existing `Ledger.verify()` method. It also changes a restored entry and checks that the verifier flags the change. Temporary files are removed when the script exits. Observed on 2026-12-20: **2 entries restored and verified; changed entry detected**.

The remembered count and head are separate in memory for this experiment. Real recovery needs a trusted independently stored checkpoint, consistent database snapshots and workspace data, appropriate access controls, encryption and tested off-site copies. The verifier alone can accept a valid but incomplete chain, so the count and head must be checked against a trusted checkpoint. This experiment did not test PostgreSQL export, hosted storage, object files, schedules, encryption, restoration to a running service, or any production data. A full hosted restore drill remains [AWAITING DATA: approved isolated test environment and synthetic database].
