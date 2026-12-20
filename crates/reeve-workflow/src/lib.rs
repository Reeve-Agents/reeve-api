//! Pure workflow decisions. Callers must persist and atomically enforce run history.
pub mod copy;
pub mod predicates;
pub mod recipe;
pub mod triggers;

pub mod checkpoint;
pub mod checkpoint_file;
