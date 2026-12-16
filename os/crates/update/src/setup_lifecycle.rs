//! Leave the completed product Setup's phone grace period alone. This is
//! restart selection, never permission for a watched persistent part to stop.
use crate::{install, unit};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

const SETUP: &str = "lamp-setup.service";
const OLD_PRODUCT: &str =
    include_str!("../tests/fixtures/21233/product/lamp-setup.service.fixture");
const PRODUCT: &str = include_str!("../../../deploy/product/pai-setup.service");
const UNIT_DIR: &str = "etc/systemd/system";
const MOST_BYTES: u64 = 16 * 1024;
const MOST_ENTRIES: usize = 128;
// Include higher-precedence control/transient/generated units as well as the
// ordinary product roots. An unfamiliar fragment or override disables this
// exception; this is not a partial implementation of systemd's merge rules.
const ROOTS: &[&str] = &[
    "etc/systemd/system.control",
    "run/systemd/system.control",
    "run/systemd/transient",
    "run/systemd/generator.early",
    UNIT_DIR,
    "etc/systemd/system.attached",
    "run/systemd/system",
    "run/systemd/system.attached",
    "run/systemd/generator",
    "usr/local/lib/systemd/system",
    "usr/lib/systemd/system",
    "lib/systemd/system",
    "run/systemd/generator.late",
];

// Do not follow local overrides through symlinks, including their directories.
// Missing paths are ordinary on a product; unreadable paths are uncertainty.
pub(crate) fn plain(root: &Path, relative: &Path) -> bool {
    let mut path = root.to_owned();
    for part in relative.components() {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => return false,
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return true,
            Err(_) => return false,
        }
    }
    true
}

fn read(root: &Path, relative: &Path) -> Option<String> {
    if !plain(root, relative) {
        return None;
    }
    let flags =
        rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NOCTTY;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits() as i32)
        .open(root.join(relative))
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MOST_BYTES {
        return None;
    }
    let mut text = String::new();
    file.take(MOST_BYTES + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= MOST_BYTES).then_some(text)
}

pub(crate) fn completed(root: &Path, units: &Path, name: &str, before: &str, after: &str) -> bool {
    let (product, prefix, local) = match name {
        SETUP => (OLD_PRODUCT, "lamp-.service.d", "lamp-setup.service.d"),
        "pai-setup.service" => (PRODUCT, "pai-.service.d", "pai-setup.service.d"),
        _ => return false,
    };
    if units != root.join(UNIT_DIR) || !unit::same(before, product) || !unit::same(after, product) {
        return false;
    }
    if !done(root)
        || !read(root, &Path::new(UNIT_DIR).join(name))
            .is_some_and(|text| unit::same(&text, product))
    {
        return false;
    }
    for base in ROOTS {
        // Merged-/usr products have this distribution alias. Its destination
        // is inspected separately; no custom override symlink is followed.
        if *base == "lib/systemd/system"
            && fs::read_link(root.join("lib"))
                .is_ok_and(|to| to == Path::new("usr/lib") || to == Path::new("/usr/lib"))
        {
            continue;
        }
        let fragment = Path::new(base).join(name);
        if *base != UNIT_DIR {
            if !plain(root, &fragment) {
                return false;
            }
            match fs::symlink_metadata(root.join(&fragment)) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                _ => return false,
            }
        }
        let inherited =
            (name == "pai-setup.service").then_some(["lamp-.service.d", "lamp-setup.service.d"]);
        for folder in ["service.d", prefix, local]
            .into_iter()
            .chain(inherited.into_iter().flatten())
        {
            let relative = Path::new(base).join(folder);
            if !plain(root, &relative) {
                return false;
            }
            let entries = match fs::read_dir(root.join(&relative)) {
                Ok(entries) => entries,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(_) => return false,
            };
            for (count, entry) in entries.enumerate() {
                if count >= MOST_ENTRIES {
                    return false;
                }
                let Ok(entry) = entry else { return false };
                if entry.path().extension().is_none_or(|ext| ext != "conf") {
                    continue;
                }
                // Only install's exact, unit-local exit-note hook is known
                // harmless. Conditions, resets and custom service arguments
                // in any other drop-in retain ordinary restart/watch rules.
                if *base != UNIT_DIR
                    || folder != local
                    || entry.file_name() != "exit-note.conf"
                    || !read(root, &relative.join(entry.file_name()))
                        .is_some_and(|text| unit::same(&text, install::EXIT_NOTE))
                {
                    return false;
                }
            }
        }
    }
    // A reset can remove completion while the override directories are read.
    // Observe it again at the restart decision; this is not a reset lock.
    done(root)
}

/// Whether the first update after setup (#6284) leaves `name` unrestarted:
/// it is setup's unit, setup is done, and the unit it would run still skips
/// itself once setup is done. Unlike [`completed`], its text need not be
/// this build's: a first update runs right after setup, inside its phone
/// grace period, and between the lamp's image and the newest build setup's
/// unit may differ (lamp-e82d, 12 Nov: `LAMP_FIRST_UPDATE=on` added to it,
/// the restart stopped setup and its condition skipped the start, and the
/// build was put back as not well).
pub(crate) fn first_update_leaves(root: &Path, name: &str, unit: &str) -> bool {
    let condition = match name {
        SETUP => "ConditionPathExists=!/var/lib/lampos-setup/done",
        "pai-setup.service" => "ConditionPathExists=!/var/lib/pai-setup/done",
        _ => return false,
    };
    done(root) && unit.lines().any(|line| line.trim() == condition)
}

pub(crate) fn done(root: &Path) -> bool {
    let marker = if root.join(UNIT_DIR).join("pai.target").is_file() {
        Path::new("var/lib/pai-setup/done")
    } else {
        Path::new("var/lib/lampos-setup/done")
    };
    plain(root, marker) && fs::symlink_metadata(root.join(marker)).is_ok_and(|meta| meta.is_file())
}

/// A fixed-property query, not a systemd unit parser. Loaded aliases may
/// survive filesystem changes; their drop-ins must not escape the file check.
pub(crate) fn manager_matches(root: &Path, name: &str, text: &str) -> bool {
    let alias = root.join(UNIT_DIR).join(SETUP);
    let migrated = name == "pai-setup.service"
        && plain(root, Path::new(UNIT_DIR))
        && fs::read_link(alias).is_ok_and(|to| to == Path::new(name));
    properties_match(name, text, migrated)
}

fn properties_match(name: &str, text: &str, migrated: bool) -> bool {
    if text.len() > MOST_BYTES as usize {
        return false;
    }
    let mut seen = std::collections::BTreeSet::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            return false;
        };
        if !seen.insert(key) {
            return false;
        }
        let matches = match key {
            "Id" => value == name,
            "Names" => {
                value == name
                    || (migrated
                        && matches!(
                            value,
                            "pai-setup.service lamp-setup.service"
                                | "lamp-setup.service pai-setup.service"
                        ))
            }
            "LoadState" => value == "loaded",
            "FragmentPath" => value == format!("/etc/systemd/system/{name}"),
            "DropInPaths" => {
                value.is_empty() || value == format!("/etc/systemd/system/{name}.d/exit-note.conf")
            }
            _ => false,
        };
        if !matches {
            return false;
        }
    }
    seen.len() == 5
}

#[cfg(test)]
mod tests {
    use super::*;
    const PROPERTIES: &str = "Id=lamp-setup.service\nNames=lamp-setup.service\nLoadState=loaded\nFragmentPath=/etc/systemd/system/lamp-setup.service\nDropInPaths=\n";

    #[test]
    fn migrated_setup_accepts_only_the_verified_alias_and_checks_inherited_overrides() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let units = root.join(UNIT_DIR);
        let setup = "pai-setup.service";
        fs::create_dir_all(&units).unwrap();
        fs::write(units.join(setup), PRODUCT).unwrap();
        fs::write(units.join("pai.target"), "").unwrap();
        fs::create_dir_all(root.join("var/lib/pai-setup")).unwrap();
        fs::write(root.join("var/lib/pai-setup/done"), "").unwrap();
        let props = |names: &str| {
            PROPERTIES
                .replace("lamp-", "pai-")
                .replace("Names=pai-setup.service", &format!("Names={names}"))
        };
        let pair = props("pai-setup.service lamp-setup.service");
        assert!(!manager_matches(root, setup, &pair));
        std::os::unix::fs::symlink("other.service", units.join(SETUP)).unwrap();
        assert!(!manager_matches(root, setup, &pair));
        fs::remove_file(units.join(SETUP)).unwrap();
        std::os::unix::fs::symlink(setup, units.join(SETUP)).unwrap();
        assert!(manager_matches(root, setup, &pair));
        assert!(manager_matches(
            root,
            setup,
            &props("lamp-setup.service pai-setup.service")
        ));
        assert!(!manager_matches(
            root,
            setup,
            &props("lamp-setup.service pai-setup.service extra.service")
        ));
        assert!(!manager_matches(
            root,
            setup,
            &pair.replace("Id=pai-", "Id=lamp-")
        ));
        assert!(!manager_matches(
            root,
            setup,
            &pair.replace("DropInPaths=", "DropInPaths=/custom.conf")
        ));
        for folder in ["lamp-.service.d", "lamp-setup.service.d"] {
            assert!(completed(root, &units, setup, PRODUCT, PRODUCT));
            fs::create_dir_all(units.join(folder)).unwrap();
            let extra = units.join(folder).join("override.conf");
            fs::write(&extra, "[Unit]\nConditionPathExists=\n").unwrap();
            assert!(!completed(root, &units, setup, PRODUCT, PRODUCT));
            fs::remove_file(extra).unwrap();
        }
    }

    fn without_alias(name: &str, text: &str) -> bool {
        properties_match(name, text, false)
    }

    #[test]
    fn manager_identity_requires_the_exact_loaded_product_with_known_dropins() {
        assert!(without_alias(SETUP, PROPERTIES));
        let renamed = PROPERTIES.replace("lamp-", "pai-");
        assert!(without_alias("pai-setup.service", &renamed));
        assert!(!without_alias("pai-setup.service", PROPERTIES));
        assert!(!without_alias(SETUP, &renamed));
        assert!(without_alias(
            SETUP,
            &PROPERTIES.replace(
                "DropInPaths=",
                "DropInPaths=/etc/systemd/system/lamp-setup.service.d/exit-note.conf"
            )
        ));
        for (old, new) in [
            ("Id=lamp-setup.service", "Id=bootstrap.service"),
            (
                "Names=lamp-setup.service",
                "Names=lamp-setup.service bootstrap.service",
            ),
            (
                "Names=lamp-setup.service",
                "Names=bootstrap.service lamp-setup.service",
            ),
            ("LoadState=loaded", "LoadState=not-found"),
            (
                "FragmentPath=/etc/systemd/system/lamp-setup.service",
                "FragmentPath=/custom/lamp-setup.service",
            ),
            (
                "DropInPaths=",
                "DropInPaths=/etc/systemd/system/bootstrap.service.d/override.conf",
            ),
            ("Names=lamp-setup.service", "Names=lamp-setup\\x2eservice"),
        ] {
            assert!(
                !without_alias(SETUP, &PROPERTIES.replace(old, new)),
                "{new}"
            );
        }
    }

    #[test]
    fn incomplete_duplicate_or_malformed_manager_records_are_unknown() {
        assert!(!without_alias(SETUP, ""));
        for line in PROPERTIES.lines() {
            assert!(!without_alias(
                SETUP,
                &PROPERTIES.replace(&format!("{line}\n"), "")
            ));
            assert!(!without_alias(SETUP, &format!("{PROPERTIES}{line}\n")));
        }
        assert!(!without_alias(SETUP, &format!("{PROPERTIES}Future=yes\n")));
        assert!(!without_alias(
            SETUP,
            &format!("{PROPERTIES}not a property\n")
        ));
        assert!(!without_alias(
            SETUP,
            &format!("{PROPERTIES}\n{PROPERTIES}")
        ));
    }
}
