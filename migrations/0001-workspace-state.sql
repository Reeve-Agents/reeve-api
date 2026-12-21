-- NOT APPLIED. Awaiting Hans. RLS has no policies, so application access is denied.
BEGIN;
CREATE TABLE reeve_workspace_state (
    owner_scope text NOT NULL,
    workspace_key text NOT NULL,
    revision bigint NOT NULL CHECK (revision >= 1),
    state jsonb NOT NULL,
    PRIMARY KEY (owner_scope, workspace_key)
);
ALTER TABLE reeve_workspace_state ENABLE ROW LEVEL SECURITY;
ALTER TABLE reeve_workspace_state FORCE ROW LEVEL SECURITY;
CREATE TABLE reeve_workspace_checkpoints (
    owner_scope text NOT NULL,
    workspace_key text NOT NULL,
    run_key text NOT NULL,
    action_key text NOT NULL,
    state text NOT NULL CHECK (state IN ('started', 'completed')),
    PRIMARY KEY (owner_scope, workspace_key, run_key, action_key)
);
ALTER TABLE reeve_workspace_checkpoints ENABLE ROW LEVEL SECURITY;
ALTER TABLE reeve_workspace_checkpoints FORCE ROW LEVEL SECURITY;
COMMIT;
