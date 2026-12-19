# Rollback

**In short:** go back to the last version that worked, then find out why. Never "fix forward" in production under pressure without Hans.

| Part | How to roll back |
|---|---|
| API on CreateOS | Wake the previous deployment in the dashboard and put the broken one to sleep (one container at a time on the free plan) |
| Web or landing on Vercel | Promote the previous deployment in Vercel |
| Runtime | Pin the `runtime/` submodule back to the previous commit and redeploy the API |
| Database schema | Run the `.down.sql` written with the change ([migrations](../04-data/migrations.md)); ask Hans first |
| Data | Never edit production rows by hand. The ledger is append-only; a bad entry is corrected by a new entry |

After a rollback:

1. Tell Hans what broke, what was rolled back, and what users saw.
2. Open a bug in the [backlog](../status/backlog.md) with steps to reproduce.
3. Add a regression test before the fix ships again.
4. Write it in the day's report under `status/reports/`.
