//! Distinguish an ordinary in-layout update from a first switch. A partial
//! or ambiguous installation must never fall through to the "no changes"
//! path, which would acknowledge a release without switching its units.
use std::{fs, io, path::Path};

fn entry(path: &Path) -> Result<Option<fs::Metadata>, &'static str> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("cannot inspect product layout"),
    }
}

pub(crate) fn settled(root: &Path) -> Result<(), &'static str> {
    let records = root.join("var/lib/lampos-update");
    if entry(&records.join(super::job::HELD))?.is_some() {
        return Err("migration held for review");
    }
    if entry(&records.join(super::job::ACTIVE))?.is_some() {
        return Err("migration job in progress");
    }
    if entry(&root.join("etc/systemd/system/.lampos-rename-fence"))?.is_some() {
        return Err("product migration still fenced");
    }
    super::transaction::settled(root)
}

/// A self-updated binary is not proof that product files have moved.
/// A standalone image has neither target. A compatibility alias is safe
/// only when its exact destination is installed and the fence is down.
pub fn updater_only(root: &Path) -> bool {
    let dir = root.join("etc/systemd/system");
    if settled(root).is_err() {
        return true;
    }
    match (
        entry(&dir.join("lampos.target")),
        entry(&dir.join("pai.target")),
    ) {
        (Ok(None), Ok(None)) => {
            // A missing target must not turn a partial product install
            // into a standalone image. The original development layout
            // pins voice in releases/<hash>, even with a managed updater.
            if ["lampos.target.wants", "lampos.slice"]
                .iter()
                .any(|name| !matches!(entry(&dir.join(name)), Ok(None)))
            {
                return true;
            }
            let voice = dir.join("lamp-voice.service");
            let pinned = matches!(entry(&voice), Ok(Some(ref m)) if m.is_file())
                && fs::read_to_string(&voice)
                    .ok()
                    .and_then(|text| crate::unit::program(&text))
                    .is_some_and(|p| {
                        p.builds == "/opt/lampOS/releases/" && p.binary == "lamp-voice"
                    });
            !pinned
                && crate::harness_install::product::product_lamp(root, &dir)
                && ["lamp-voice.service", "lamp-controls.service"]
                    .iter()
                    .any(|name| !matches!(entry(&dir.join(name)), Ok(None)))
        }
        _ => ordinary(&dir, true).is_err(),
    }
}

pub(crate) fn ordinary(dir: &Path, renamed: bool) -> Result<(), &'static str> {
    let target = dir.join("pai.target");
    let old = dir.join("lampos.target");
    let new = entry(&target)?;
    if !renamed {
        return if new.is_none() {
            Ok(())
        } else {
            Err("a legacy release cannot replace a renamed product")
        };
    }
    if !new.is_some_and(|file| file.is_file()) {
        return Err("first product rename requires the migration job");
    }
    if let Some(m) = entry(&old)?
        && !(m.is_symlink()
            && fs::read_link(&old).is_ok_and(|dest| dest == Path::new("pai.target")))
    {
        return Err("ambiguous product targets");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn a_missing_target_does_not_let_a_partial_product_through() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = root.join("etc/systemd/system");
        fs::create_dir_all(&dir).unwrap();
        let update = root.join("opt/lampOS/update");
        fs::create_dir_all(&update).unwrap();
        symlink("a".repeat(64), update.join("current")).unwrap();
        fs::write(
            dir.join("lamp-update.service"),
            "[Service]\nExecStart=/opt/lampOS/update/current/lamp-update serve\n",
        )
        .unwrap();
        let voice = dir.join("lamp-voice.service");
        fs::write(
            &voice,
            "[Service]\nExecStart=/opt/lampOS/voice/current/lamp-voice serve\n",
        )
        .unwrap();
        assert!(updater_only(root));
        fs::write(
            &voice,
            format!(
                "[Service]\nExecStart=/opt/lampOS/releases/{}/lamp-voice serve\n",
                "b".repeat(64)
            ),
        )
        .unwrap();
        assert!(!updater_only(root));
        fs::create_dir(dir.join("lampos.target.wants")).unwrap();
        assert!(updater_only(root));
    }

    #[test]
    fn only_an_installed_target_or_its_exact_alias_allows_an_ordinary_update() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let old = dir.join("lampos.target");
        let new = dir.join("pai.target");
        assert!(ordinary(dir, true).is_err());
        fs::write(&old, "old").unwrap();
        ordinary(dir, false).unwrap();
        assert!(ordinary(dir, true).is_err());
        fs::write(&new, "new").unwrap();
        assert!(ordinary(dir, true).is_err());
        assert!(ordinary(dir, false).is_err());
        fs::remove_file(&old).unwrap();
        ordinary(dir, true).unwrap();
        symlink("wrong.target", &old).unwrap();
        assert!(ordinary(dir, true).is_err());
        fs::remove_file(&old).unwrap();
        symlink("pai.target", &old).unwrap();
        ordinary(dir, true).unwrap();
        fs::remove_file(&new).unwrap();
        symlink("elsewhere", &new).unwrap();
        assert!(ordinary(dir, true).is_err());
    }
}
