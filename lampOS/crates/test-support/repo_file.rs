//! Files of the repository around `lampOS/` (`robots/`, `hal/`, `scripts/`)
//! that tests read at run time, never by `include_str!`, so a lampOS-only
//! copy still builds and runs them (#9220). One copy, included by `#[path]`
//! in each crate whose tests read them.

use std::path::PathBuf;

/// The repository root, `lampOS/`'s parent, from the crate's manifest folder:
/// `CARGO_MANIFEST_DIR` at run time (nextest's `--workspace-remap` sets it in
/// CI), else the build's. Every crate is at `lampOS/crates/<name>`.
pub fn root() -> PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from)
        .join("../../..")
}

/// `relative` under the repository root, or None in a lampOS-only copy, with
/// the reason said; the caller's test then returns. CI has the whole
/// repository, so a missing one fails there.
pub fn path(relative: &str) -> Option<PathBuf> {
    let path = root().join(relative);
    if path.exists() {
        return Some(path);
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{} is missing in CI",
        path.display()
    );
    eprintln!(
        "skipped: {} is not in this copy (lampOS without the repository root)",
        path.display()
    );
    None
}
