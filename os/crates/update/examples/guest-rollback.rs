//! Disposable ARM64 guest only. Exercise the offline switch up to a forced
//! fault, then reverse it while both product graphs are still fenced.
//! Not shipped, no forward commit and no changes to ordinary admission.
#[path = "guest/common.rs"]
mod common;
use common::{Guest, SERVICE, mounts, proof};
use pai_update::{migration::catalog, world::Systemd};
use std::{fs, path::Path};

// Only name static bench paths. Never dump unit contents, account names,
// store contents or the private transaction record.
fn diagnose(sequence: u64) {
    for path in [
        "/opt/pai",
        "/var/lib/pai/skills",
        "/var/lib/pai-skills-state",
    ] {
        if !fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
            eprintln!("grant_roots: missing or non-directory {path}");
        }
    }
    let dir = Path::new("/etc/systemd/system");
    let work = dir.join(format!(".lampos-units-{sequence}"));
    for folder in [work.with_extension("pending"), work] {
        if let Ok(entries) = fs::read_dir(&folder) {
            let count = entries.flatten().count();
            eprintln!("graph stage {} has {count} entries", folder.display());
        }
    }
}

fn main() -> Result<(), String> {
    let root = Path::new("/");
    let mut guest = Guest::open()?;
    let (secret, before) = guest.fresh()?;
    let build = &guest.build;
    let previous = catalog::enabled(root)?;
    let approved = catalog::originals(root)?;
    let graph = catalog::graph(root, build.sequence, &previous, &[])?;
    let manager = &mut guest.manager;
    let old = mounts(0, false)?;
    let observed = (|| -> Result<u32, String> {
        graph.prepare(&approved, 256 * 1024 * 1024, manager)?;
        if proof("pai", &secret)? != before || proof("lampos", &secret)? != before {
            return Err("private proof mismatch before forced failure".into());
        }
        manager.restart(SERVICE)?;
        mounts(old, true)
    })();
    if observed.is_err() {
        diagnose(build.sequence);
    }
    eprintln!("forced withdrawal before commit, observation {observed:?}");
    graph.finish(false, manager)?;
    let active = observed?;
    mounts(active, false)?;
    if proof("lampos", &secret)? != before
        || catalog::originals(root)? != approved
        || catalog::enabled(root)? != previous
    {
        return Err("original stores or service graph changed".into());
    }
    eprintln!("forced reversal verified, no forward commit");
    Ok(())
}
