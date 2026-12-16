//! The cloud backend's place (#9388): a hosted memory (Supermemory, mem0)
//! reached through the relay with the lamp's own key, which keeps its own
//! vectors. Not connected yet: every call says so. A real client replaces
//! this file, and `LAMP_MEMORY_SEMANTIC_BACKEND=cloud` picks it; no caller
//! changes.
use super::Semantic;
use crate::{
    days::{Error, Result},
    store::Person,
};
use rusqlite::Connection;

pub struct Cloud;

fn unavailable() -> Error {
    Error::new("unavailable", "the cloud memory is not connected yet")
}

impl Semantic for Cloud {
    fn name(&self) -> &'static str {
        "cloud"
    }

    fn index(&mut self, _: &Connection, _: &Person, _: u64, _: &str) -> Result<()> {
        Err(unavailable())
    }

    fn forget(&mut self, _: &Connection, _: &Person, _: &[u64]) -> Result<()> {
        Err(unavailable())
    }

    fn find(
        &mut self,
        _: &Connection,
        _: &Person,
        _: &str,
        _: usize,
        _: bool,
    ) -> Result<Vec<(u64, f32)>> {
        Err(unavailable())
    }
}
