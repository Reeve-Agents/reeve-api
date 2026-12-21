-- NOT APPLIED. Awaiting Hans. This destroys all rows in both tables.
BEGIN;
DROP TABLE reeve_workspace_checkpoints;
DROP TABLE reeve_workspace_state;
COMMIT;
