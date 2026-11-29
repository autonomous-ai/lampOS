//! Voice's 16 KiB required-face checkpoint limit over the shared private CAS writer.
//! Blocking I/O must run on the caller's one off-thread executor.

pub use lamp_ipc::private_store::{Digest, Expected, Fault, Snapshot, WriteOutcome};
use std::{io, path::Path};
pub const MAX_BYTES: usize = 16 * 1024;

pub fn load(path: &Path) -> io::Result<Option<Snapshot>> {
    lamp_ipc::private_store::load(path, MAX_BYTES)
}

pub fn replace(path: &Path, expected: Expected, bytes: &[u8]) -> WriteOutcome {
    lamp_ipc::private_store::replace(path, expected, bytes, MAX_BYTES)
}
