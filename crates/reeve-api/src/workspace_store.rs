//! Owner-scoped storage contract and single-process in-memory test implementation.
//! Callers authenticate the owner scope. This is not a database adapter or access policy.
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub revision: u64,
    pub state: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checkpoint {
    Started,
    Completed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Conflict,
    Invalid,
    Unavailable,
}

pub trait WorkspaceStore {
    fn read(&self, owner: &str, workspace: &str) -> Result<Option<Workspace>, Error>;
    /// None creates; Some(n) updates only revision n. Both happen atomically.
    fn save(
        &self,
        owner: &str,
        workspace: &str,
        expected: Option<u64>,
        state: &str,
    ) -> Result<Workspace, Error>;
    fn checkpoint(
        &self,
        owner: &str,
        workspace: &str,
        run: &str,
        action: &str,
    ) -> Result<Option<Checkpoint>, Error>;
    fn compare_checkpoint(
        &self,
        owner: &str,
        workspace: &str,
        run: &str,
        action: &str,
        expected: Option<Checkpoint>,
        next: Checkpoint,
    ) -> Result<bool, Error>;
}
type WorkspaceKey = (String, String);
type CheckpointKey = (String, String, String, String);
#[derive(Default)]
struct Data {
    workspaces: BTreeMap<WorkspaceKey, Workspace>,
    checkpoints: BTreeMap<CheckpointKey, Checkpoint>,
}
#[derive(Default)]
pub struct MemoryStore {
    data: Mutex<Data>,
}
fn valid(values: &[&str]) -> Result<(), Error> {
    if values.iter().any(|v| v.trim().is_empty()) {
        Err(Error::Invalid)
    } else {
        Ok(())
    }
}
impl WorkspaceStore for MemoryStore {
    fn read(&self, owner: &str, workspace: &str) -> Result<Option<Workspace>, Error> {
        valid(&[owner, workspace])?;
        Ok(self
            .data
            .lock()
            .map_err(|_| Error::Unavailable)?
            .workspaces
            .get(&(owner.into(), workspace.into()))
            .cloned())
    }
    fn save(
        &self,
        owner: &str,
        workspace: &str,
        expected: Option<u64>,
        state: &str,
    ) -> Result<Workspace, Error> {
        valid(&[owner, workspace])?;
        let mut data = self.data.lock().map_err(|_| Error::Unavailable)?;
        let key = (owner.into(), workspace.into());
        if data.workspaces.get(&key).map(|w| w.revision) != expected {
            return Err(Error::Conflict);
        }
        let revision = expected.unwrap_or(0).checked_add(1).ok_or(Error::Invalid)?;
        let value = Workspace {
            revision,
            state: state.into(),
        };
        data.workspaces.insert(key, value.clone());
        Ok(value)
    }
    fn checkpoint(
        &self,
        owner: &str,
        workspace: &str,
        run: &str,
        action: &str,
    ) -> Result<Option<Checkpoint>, Error> {
        valid(&[owner, workspace, run, action])?;
        Ok(self
            .data
            .lock()
            .map_err(|_| Error::Unavailable)?
            .checkpoints
            .get(&(owner.into(), workspace.into(), run.into(), action.into()))
            .copied())
    }
    fn compare_checkpoint(
        &self,
        owner: &str,
        workspace: &str,
        run: &str,
        action: &str,
        expected: Option<Checkpoint>,
        next: Checkpoint,
    ) -> Result<bool, Error> {
        valid(&[owner, workspace, run, action])?;
        let mut data = self.data.lock().map_err(|_| Error::Unavailable)?;
        let key = (owner.into(), workspace.into(), run.into(), action.into());
        if data.checkpoints.get(&key).copied() != expected {
            return Ok(false);
        }
        if !matches!(
            (expected, next),
            (None, Checkpoint::Started) | (Some(Checkpoint::Started), Checkpoint::Completed)
        ) {
            return Err(Error::Invalid);
        }
        data.checkpoints.insert(key, next);
        Ok(true)
    }
}
