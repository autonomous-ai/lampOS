//! Guard against unclassified stores before using the shared private inventory.
use crate::private_stores::{self, Plan};
use std::{fs, path::Path};

pub fn inspect(root: &Path, secret: &[u8; 32]) -> Result<Plan, String> {
    inspect_with(root, secret, None)
}

/// [`inspect`] without walking any store's contents ([`Plan::layout`]).
pub(super) fn layout(root: &Path, secret: &[u8; 32]) -> Result<Plan, String> {
    classify(Plan::layout(root, false, secret)?, root)
}

fn inspect_with(
    root: &Path,
    secret: &[u8; 32],
    live: Option<private_stores::Live<'_>>,
) -> Result<Plan, String> {
    let plan = match live {
        Some(live) => Plan::inspect_live(root, secret, live)?,
        None => Plan::inspect(root, secret)?,
    };
    classify(plan, root)
}

fn classify(plan: Plan, root: &Path) -> Result<Plan, String> {
    let bad = "unclassified private store";
    // A folder no store names is the old OS's, or one made by hand: never
    // the person's data (#9961). It is left where it is, never moved or
    // refused, and counted in one line without its name.
    let mut left = 0usize;
    for prefix in ["var/lib", "var/lib/lampOS"] {
        let entries = match fs::read_dir(root.join(prefix)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err(bad.into()),
        };
        for entry in entries {
            let name = entry.map_err(|_| bad)?.file_name();
            if prefix == "var/lib" && name.as_encoded_bytes().starts_with(b"lampapp-") {
                let name = name.to_str().ok_or(bad)?;
                let source = format!("var/lib/private/{name}");
                let alias = fs::read_link(root.join(prefix).join(name)).map_err(|_| bad)?;
                if !plan.paths().any(|(old, _)| old == source)
                    || !(alias == Path::new(&format!("private/{name}"))
                        || alias == Path::new(&format!("/{source}")))
                {
                    return Err(bad.into());
                }
                continue;
            }
            if prefix == "var/lib" && !name.as_encoded_bytes().starts_with(b"lampos-") {
                continue;
            }
            let Some(name) = name.to_str() else {
                left += 1;
                continue;
            };
            if matches!(name, "lampos-update" | "lampos-npu" | "lampos-phonon")
                && prefix == "var/lib"
            {
                continue;
            }
            if !private_stores::classified(&format!("{prefix}/{name}")) {
                left += 1;
            }
        }
    }
    if left > 0 {
        eprintln!("lamp-update: left {left} unclassified old folder(s) where they are");
    }
    Ok(plan)
}

/// Both consumers default to PAI_SKILLS_STORE=on. Only the offline copy
/// carries the original file, so a direct install cannot preserve either off.
/// Return true only when both unit defaults must preserve the legacy off.
pub(crate) fn check_store(root: &Path, copies_file: bool) -> Result<bool, String> {
    let why = "verify Store settings before switching cloud and skills management";
    let legacy = root.join("etc/lampOS/skills/store.env");
    let renamed = root.join("etc/pai/skills/store.env");
    // A moved file leaves its old name as the move's link to the new one.
    let path = if crate::private_stores::moved_to_new(root, "etc/lampOS/skills/store.env")
        || (copies_file
            && fs::symlink_metadata(&legacy)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound))
    {
        renamed
    } else {
        legacy
    };
    let bytes = match crate::regular_file::read(&path, 65536) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err(why.into()),
    };
    let text = std::str::from_utf8(&bytes).map_err(|_| why)?;
    let mut settings = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with(';'));
    let setting = settings.next();
    let safe = match setting {
        Some("LAMP_SKILLS_STORE=on" | "PAI_SKILLS_STORE=on") => true,
        Some("PAI_SKILLS_STORE=off" | "LAMP_SKILLS_STORE=off") => copies_file,
        _ => false,
    };
    if !safe || settings.next().is_some() {
        return Err(why.into());
    }
    Ok(setting == Some("LAMP_SKILLS_STORE=off"))
}

pub(super) const STORE_DEFAULTS: [&str; 2] = [
    "pai-cloud.service.d/90-legacy-store.conf",
    "pai-skills-manage@.service.d/90-legacy-store.conf",
];
pub(super) const STORE_OFF: &str = "[Service]\nEnvironment=PAI_SKILLS_STORE=off\n";

pub(super) fn require_store_defaults(root: &Path) -> Result<(), String> {
    if check_store(root, true)? {
        for name in STORE_DEFAULTS {
            let path = root.join("etc/systemd/system").join(name);
            if crate::regular_file::read(&path, 4096).ok().as_deref() != Some(STORE_OFF.as_bytes())
            {
                return Err("missing legacy Store off protection".into());
            }
        }
    }
    Ok(())
}

/// After reboot require the precise cloud override if and only if the
/// retained setting calls for it. Verify both consumers' shipped bytes.
pub fn verify_store_override(root: &Path, loaded: bool) -> Result<(), String> {
    if check_store(root, true)? != loaded {
        return Err("unexpected or missing Store override".into());
    }
    require_store_defaults(root)
}

pub fn preflight(root: &Path, secret: &[u8; 32]) -> Result<Plan, String> {
    preflight_with(root, secret, None)
}

/// [`preflight`] as a live check reads it: a store still being written
/// only by processes the switch stops is said, not refused
/// ([`Plan::inspect_live`]). Never the switch's: its plan has no seal for
/// those stores.
pub(crate) fn preflight_live(
    root: &Path,
    secret: &[u8; 32],
    live: private_stores::Live<'_>,
) -> Result<Plan, String> {
    preflight_with(root, secret, Some(live))
}

/// [`preflight`] for a move by rename in place: no store is walked.
pub(super) fn preflight_layout(root: &Path, secret: &[u8; 32]) -> Result<Plan, String> {
    preflight_plan(layout(root, secret)?, root)
}

fn preflight_with(
    root: &Path,
    secret: &[u8; 32],
    live: Option<private_stores::Live<'_>>,
) -> Result<Plan, String> {
    preflight_plan(inspect_with(root, secret, live)?, root)
}

fn preflight_plan(plan: Plan, root: &Path) -> Result<Plan, String> {
    check_store(root, true)?;
    for (old, _) in plan.paths() {
        match old {
            "etc/lampOS/robot.toml" | "etc/lampOS/ROBOT.md" => {
                pai_robot_file::RobotFile::read(&root.join("etc/lampOS/robot.toml"))
                    .map_err(|_| "invalid legacy robot profile pair")?;
            }
            "etc/lampOS/sysstat-on" | "etc/lampOS/skills/store-key.pub"
                if !root.join(old).is_file() =>
            {
                return Err("invalid legacy configuration file".into());
            }
            _ => (),
        }
    }
    private_stores::empty_destination(root)?;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::{create_dir_all, write},
        os::unix::fs::symlink,
    };

    /// The Lead's rule (#9961): a moved Store setting leaves its old name as
    /// the move's link, and the check reads the moved file through it,
    /// whichever caller asks. Any other link at the old name is refused.
    #[test]
    fn a_moved_store_setting_is_read_at_its_new_name_through_the_moves_link() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        create_dir_all(root.join("etc/lampOS/skills")).unwrap();
        create_dir_all(root.join("etc/pai/skills")).unwrap();
        write(
            root.join("etc/pai/skills/store.env"),
            "LAMP_SKILLS_STORE=off\n",
        )
        .unwrap();
        let old = root.join("etc/lampOS/skills/store.env");
        symlink("../../pai/skills/store.env", &old).unwrap();
        assert!(check_store(root, true).unwrap());
        // A direct install cannot keep an off, as with the file unmoved.
        assert!(check_store(root, false).is_err());
        write(
            root.join("etc/pai/skills/store.env"),
            "PAI_SKILLS_STORE=on\n",
        )
        .unwrap();
        assert!(!check_store(root, false).unwrap());
        std::fs::remove_file(&old).unwrap();
        symlink("/etc/pai/skills/store.env", &old).unwrap();
        assert!(check_store(root, true).is_err());
    }

    fn fixture() -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        create_dir_all(root.join("var/lib")).unwrap();
        (tmp, root)
    }

    #[test]
    fn store_conflicts_stop_before_either_consumer_can_enable_installs() {
        let (_tmp, root) = fixture();
        let dir = root.join("etc/lampOS/skills");
        create_dir_all(&dir).unwrap();
        write(dir.join("store-key.pub"), b"factory").unwrap();
        for text in [
            "LAMP_SKILLS_STORE=off\nPAI_SKILLS_STORE=on",
            "LAMP_SKILLS_STORE='off'",
            "PAI_SKILLS_STORE=off\nPAI_SKILLS_STORE=on",
        ] {
            write(dir.join("store.env"), text).unwrap();
            assert!(preflight(&root, &[1; 32]).is_err_and(|e| e.contains("Store")));
        }
        for text in [
            "LAMP_SKILLS_STORE=off",
            "# product\nLAMP_SKILLS_STORE=on\n",
            "PAI_SKILLS_STORE=off",
        ] {
            write(dir.join("store.env"), text).unwrap();
            let plan = preflight(&root, &[1; 32]).unwrap();
            assert!(
                plan.paths()
                    .any(|(_, new)| new == "etc/pai/skills/store-key.pub")
            );
        }
    }

    #[test]
    fn present_stores_only_with_one_root_per_tree_and_the_old_backup_untouched() {
        let (_tmp, root) = fixture();
        let lib = root.join("var/lib");
        for dir in [
            "lampos-memory",
            "lampos-update",
            "lampOS/voice/mute",
            "lampOS/skills",
            "lampos-skills-state",
            "lampos-npu",
            "lampos-phonon",
            "systemd",
        ] {
            create_dir_all(lib.join(dir)).unwrap();
        }
        write(lib.join("lampos-update/state.json"), b"old").unwrap();
        write(lib.join("lampOS/voice/mute/record.json"), b"old").unwrap();
        let plan = preflight(&root, &[7; 32]).unwrap();
        assert_eq!(
            plan.paths().collect::<Vec<_>>(),
            [
                ("var/lib/lampOS/skills", "var/lib/pai/skills"),
                ("var/lib/lampOS/voice", "var/lib/pai/voice"),
                ("var/lib/lampos-memory", "var/lib/pai-memory"),
                ("var/lib/lampos-skills-state", "var/lib/pai-skills-state"),
            ]
        );
        assert!(lib.join("lampOS/voice/mute/record.json").exists());
        assert!(!lib.join("pai").exists());
    }

    #[test]
    fn an_invalid_dynamic_name_blocks_the_whole_plan() {
        let path = "private/lampapp-INVALID";
        let (_tmp, root) = fixture();
        create_dir_all(root.join("var/lib/lampos-memory")).unwrap();
        create_dir_all(root.join("var/lib").join(path)).unwrap();
        assert!(!preflight(&root, &[7; 32]).err().unwrap().contains(path));
    }

    #[test]
    fn an_unclassified_old_folder_is_left_out_of_the_plan() {
        for path in ["lampos-unclassified", "lampOS/.private"] {
            let (_tmp, root) = fixture();
            create_dir_all(root.join("var/lib/lampos-memory")).unwrap();
            create_dir_all(root.join("var/lib").join(path)).unwrap();
            let plan = preflight(&root, &[7; 32]).unwrap();
            assert!(plan.paths().all(|(old, _)| !old.contains(path)));
        }
    }

    #[test]
    fn only_the_service_managers_public_alias_can_point_to_an_app() {
        let (_tmp, root) = fixture();
        let link = root.join("var/lib/lampapp-calendar");
        symlink("private/lampapp-calendar", &link).unwrap();
        assert!(preflight(&root, &[3; 32]).is_err());
        create_dir_all(root.join("var/lib/private/lampapp-calendar")).unwrap();
        assert!(preflight(&root, &[3; 32]).is_ok());
        symlink(
            "private/lampapp-calendar",
            root.join("var/lib/lampapp-other"),
        )
        .unwrap();
        assert!(preflight(&root, &[3; 32]).is_err());
    }

    #[test]
    fn no_link_can_stand_in_for_a_store_or_its_parent_or_child() {
        for path in [
            "lampos-memory",
            "lampOS",
            "lampOS/voice",
            "pai",
            "pai-memory",
        ] {
            let (_tmp, root) = fixture();
            let link = root.join("var/lib").join(path);
            create_dir_all(link.parent().unwrap()).unwrap();
            symlink(&root, link).unwrap();
            assert!(preflight(&root, &[7; 32]).is_err());
        }
        // A link inside a store is never followed and never the person's
        // data: left out, not refused (the owner's rule, #9961).
        let (_tmp, root) = fixture();
        let link = root.join("var/lib/lampOS/voice/nested");
        create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&root, link).unwrap();
        assert!(preflight(&root, &[7; 32]).is_ok());
    }

    #[test]
    fn an_existing_destination_is_never_assumed_to_be_ours() {
        for path in ["pai/voice", "pai-memory"] {
            let (_tmp, root) = fixture();
            create_dir_all(root.join("var/lib/lampOS/voice")).unwrap();
            create_dir_all(root.join("var/lib/lampos-memory")).unwrap();
            create_dir_all(root.join("var/lib").join(path)).unwrap();
            assert!(preflight(&root, &[7; 32]).is_err());
        }
    }
}
