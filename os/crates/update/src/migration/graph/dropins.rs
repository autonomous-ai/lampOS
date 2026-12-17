//! Only the reviewed product settings may cross the alias boundary.
use super::{Action, Graph, plain};
use crate::{install, manifest, regular_file};
use std::{fs, io, path::Path};

pub(super) const OLD: &str = "lamp-skills-manage@.service.d/store.conf";
const NEW: &str = "pai-skills-manage@.service.d/store.conf";
const BAD: &str = "unreviewed local systemd override";

pub(super) fn stock(path: &Path) -> bool {
    // 21233's install-only setting. It is not part of the signed store.env.
    regular_file::read(path, manifest::MOST_UNIT_BYTES).is_ok_and(|bytes| {
        manifest::sha256_hex(&bytes)
            == "4fb0b8e2d396c1498a411fe2e3056e520b96ac44f33046ea4ae0253d86595cca"
    })
}

// A drop-in the image laid down, by exact path and bytes in any variant's
// catalog. Changed bytes are a local override.
pub(crate) fn image_dropin(path: &str, file: &Path) -> bool {
    static SHIPPED: std::sync::OnceLock<Option<crate::image::Shipped>> = std::sync::OnceLock::new();
    let Some(shipped) = SHIPPED
        .get_or_init(|| crate::image::shipped_from(crate::image::SHIPPED).ok())
        .as_ref()
    else {
        return false;
    };
    let listed: Vec<_> = shipped
        .values()
        .filter_map(|paths| paths.get(path))
        .collect();
    if listed.is_empty() {
        return false;
    }
    regular_file::read(file, manifest::MOST_UNIT_BYTES).is_ok_and(|bytes| {
        let sha = manifest::sha256_hex(&bytes);
        listed.iter().any(|shas| shas.contains(&sha))
    })
}

fn applies(dir: &str, unit: &str) -> bool {
    let Some((stem, kind)) = unit.rsplit_once('.') else {
        return false;
    };
    if dir == kind || dir == unit {
        return true;
    }
    let Some((base, suffix)) = dir.rsplit_once('.') else {
        return false;
    };
    suffix == kind
        && ((base.ends_with('-') && stem.starts_with(base))
            || (stem.ends_with('@') && base.starts_with(stem)))
}

impl Graph<'_> {
    /// Record the return value in the outer journal. Do not rediscover
    /// presence from the live tree after the first rename.
    pub fn check_dropins(&self) -> Result<bool, String> {
        self.scan_dropins(|_| false)
    }

    pub(in crate::migration) fn scan_dropins(
        &self,
        parked: impl Fn(&str) -> bool,
    ) -> Result<bool, String> {
        let mut store = false;
        for tree in ["etc/systemd/system", "run/systemd/system"] {
            let dir = self.fence.root.join(tree);
            let entries = match fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(_) => return Err(BAD.into()),
            };
            plain(&dir)?;
            for item in entries {
                let item = item.map_err(|_| BAD)?;
                let filename = item.file_name();
                let Some(base) = filename.to_str().ok_or(BAD)?.strip_suffix(".d") else {
                    continue;
                };
                if !applies(base, "lamp-skills-manage@.service")
                    && !applies(base, "pai-skills-manage@.service")
                    && !self
                        .actions
                        .iter()
                        .any(|(name, _)| !name.contains('/') && applies(base, name))
                {
                    continue;
                }
                plain(&item.path())?;
                for file in fs::read_dir(item.path()).map_err(|_| BAD)? {
                    let file = file.map_err(|_| BAD)?;
                    let name = file.file_name();
                    let name = name.to_str().ok_or(BAD)?;
                    if !name.ends_with(".conf") {
                        continue;
                    }
                    let path = format!("{base}.d/{name}");
                    if tree == "etc/systemd/system" {
                        if parked(&path) {
                            continue;
                        }
                        if path == OLD && stock(&file.path()) {
                            store = true;
                            continue;
                        }
                        // Every old lamp ships the image's own drop-ins, and
                        // the store move carries classified ones. Both stay.
                        let full = format!("/{tree}/{path}");
                        if image_dropin(&full, &file.path())
                            || crate::private_stores::classified(&full[1..])
                        {
                            continue;
                        }
                        // Staging separately pins the bytes of every exit hook.
                        if name == "exit-note.conf"
                            && self
                                .actions
                                .iter()
                                .any(|(p, a)| p == &path && matches!(a, Action::Save))
                        {
                            continue;
                        }
                    }
                    return Err(format!("{BAD} in /{tree}/{base}.d"));
                }
            }
        }
        Ok(store)
    }

    pub(super) fn recheck_dropins(&self) -> Result<(), String> {
        if self.actions.iter().any(|(p, _)| p == NEW)
            && self.check_dropins()? != self.actions.iter().any(|(p, _)| p == OLD)
        {
            return Err(BAD.into());
        }
        Ok(())
    }

    /// Store is installed separately from manifest settings. Withdraw the
    /// alias's EnvironmentFile and restore its original inode on reversal.
    pub fn with_store_dropin(mut self, present: bool) -> Self {
        let mut changes = Vec::new();
        if present {
            changes.push((OLD.into(), Action::Save));
        }
        let (_, text) = install::STORE_SETTINGS
            .iter()
            .find(|(p, _)| p.strip_prefix(install::UNITS) == Some(NEW))
            .expect("installed Store drop-in");
        changes.push((NEW.into(), Action::File(text)));
        let grant = self.actions.len() - 1;
        self.actions.splice(grant..grant, changes);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migration::fence::tests::Manager;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn store_alias_is_replaced_and_restored_without_shadowing_the_new_setting() {
        for present in [false, true] {
            let (_tmp, graph, approved, dir) = super::super::tests::fixture();
            let old = dir.join(OLD);
            let new = dir.join(NEW);
            let text = include_str!("../../../../../deploy/product/settings/store.conf");
            let legacy = text
                .replace("pai-skills-", "lamp-skills-")
                .replace("/etc/pai/", "/etc/lampOS/");
            let inode = present.then(|| {
                fs::create_dir_all(old.parent().unwrap()).unwrap();
                fs::write(&old, &legacy).unwrap();
                old.metadata().unwrap().ino()
            });
            assert_eq!(graph.check_dropins().unwrap(), present);
            let graph = graph.with_store_dropin(present);
            let mut manager = Manager::default();
            graph.prepare(&approved, 0, &mut manager).unwrap();
            assert!(!old.exists());
            assert_eq!(fs::read_to_string(&new).unwrap(), text);
            graph.finish(true, &mut manager).unwrap();
            graph.restore_verified(&mut manager, || Ok(())).unwrap();
            assert!(!new.exists());
            assert_eq!(old.metadata().ok().map(|m| m.ino()), inode);
            if present {
                assert_eq!(fs::read_to_string(old).unwrap(), legacy);
            }
        }
    }

    #[test]
    fn edited_or_overlapping_overrides_stop_before_copy() {
        for name in [
            OLD,
            NEW,
            "lamp-voice.service.d/local.conf",
            "pai-voice.service.d/local.conf",
            "pai-skills-manage@one.service.d/local.conf",
            "lamp-.service.d/local.conf",
            "service.d/local.conf",
        ] {
            let (_tmp, graph, approved, dir) = super::super::tests::fixture();
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let bytes = "[Service]\nEnvironment=PAI_SKILLS_STORE=on\n";
            fs::write(&path, bytes).unwrap();
            let other = dir.join(if name == OLD { NEW } else { OLD });
            fs::create_dir_all(other.parent().unwrap()).unwrap();
            let opposite = "[Service]\nEnvironment=PAI_SKILLS_STORE=off\n";
            if name == NEW {
                fs::write(&other, opposite).unwrap();
            }
            let graph = graph.with_store_dropin(false);
            assert!(
                graph
                    .prepare(&approved, 0, &mut Manager::default())
                    .unwrap_err()
                    .contains(BAD)
            );
            assert_eq!(fs::read_to_string(path).unwrap(), bytes);
            if name == NEW {
                assert_eq!(fs::read_to_string(other).unwrap(), opposite);
            }
            assert!(!graph.work.exists());
        }
    }
}
