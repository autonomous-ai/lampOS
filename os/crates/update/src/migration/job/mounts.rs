//! Check effective per-mount write flags without creating probe files.
use crate::{own, world::output_within};
use std::{fs, path::Path, process::Command, time::Duration};

pub(super) fn pid() -> Result<u32, String> {
    output_within(
        Command::new("/usr/bin/systemctl").args([
            "show",
            "-p",
            "MainPID",
            "--value",
            "lamp-update.service",
        ]),
        Duration::from_secs(10),
    )
    .and_then(|s| s.trim().parse().ok())
    .filter(|id| *id > 1)
    .ok_or("updater not running".into())
}

fn writable(table: &str, path: &str) -> Option<bool> {
    let mut best = None;
    for row in table.lines() {
        let mut fields = row.split_ascii_whitespace();
        let dir = fields.nth(4)?;
        let options = fields.next()?;
        if Path::new(path).starts_with(dir) {
            let write = options.split(',').any(|o| o == "rw");
            if best.is_some_and(|(n, w)| n == dir.len() && w != write) {
                return None;
            }
            if best.is_none_or(|(n, _)| n < dir.len()) {
                best = Some((dir.len(), write));
            }
        }
    }
    best.map(|(_, w)| w)
}

pub(super) fn verify(forward: bool) -> Result<u32, String> {
    let id = pid()?;
    let proc = Path::new("/proc").join(id.to_string());
    let table =
        fs::read_to_string(proc.join("mountinfo")).map_err(|_| "cannot check updater mounts")?;
    for (path, allowed) in [
        ("/opt/pai", forward),
        ("/var/lib/pai/skills", forward),
        ("/var/lib/pai-skills-state", forward),
        ("/var/lib/pai", false),
        ("/opt/lampOS", true),
    ] {
        if writable(&table, path) != Some(allowed) {
            return Err(format!("unexpected updater mount access at {path}"));
        }
    }
    let exe = fs::canonicalize(proc.join("exe")).map_err(|_| "cannot check updater executable")?;
    if pid()? != id
        || !fs::canonicalize(Path::new(own::CURRENT).join(own::BINARY)).is_ok_and(|p| p == exe)
    {
        return Err("updater changed during mount check".into());
    }
    Ok(id)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_specific_mount_is_writable() {
        let rows = "1 0 0:1 / / ro,nosuid - ext4 dev rw\n2 1 0:1 / /var/lib/pai/skills rw,nosuid - ext4 dev rw";
        assert_eq!(writable(rows, "/var/lib/pai"), Some(false));
        assert_eq!(writable(rows, "/var/lib/pai/skills"), Some(true));
        assert_eq!(writable(rows, "/var/lib/pai/skills-other"), Some(false));
        assert_eq!(writable("unreadable", "/"), None);
    }
}
