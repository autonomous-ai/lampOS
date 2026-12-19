//! Privileged first switch, independent of the updater service's mount namespace.
//! The preflight and the switch must make the same checks under the same lock.
mod automatic;
mod essentials;
pub mod guard;
pub use automatic::{advance, continue_stable};
mod exits;
mod held;
mod mounts;
mod payload;
mod precheck;
pub use precheck::{precheck, precheck_with};
mod clean;
mod reserve;
mod runtime;
mod skills;
mod starts;
mod switch;
use super::{admission, catalog};
use crate::{
    fetch::Channel,
    fixed_copy, manifest, own,
    records::{Records, State},
    rollout,
    round::Config,
    world::{Disk, Statvfs, Systemd},
};
use std::{fs, io, path::Path};
pub(super) use switch::{ACTIVE, HELD};
pub use switch::{
    cleanup_completed, held_health, migrate, recover_if_abandoned, restore, return_gone,
    return_gone_at,
};

pub(super) fn absent(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

/// A Kept receipt means the switch already carried the boot links. A
/// lookup error must not grant permission to invent a missing link.
/// No need to read the private job on every gateway keeper tick.
pub(crate) fn preserve_boot_links(root: &Path) -> bool {
    let folder = root.join(crate::install::RECORDS.trim_start_matches('/'));
    !absent(&folder.join(switch::KEPT))
}

fn ready(root: &Path, records: &Records) -> Result<State, String> {
    admission::settled(root)?;
    let kept = root.join("var/lib/lamp-journal");
    if !absent(&root.join("var/lib/pai-journal"))
        || (!absent(&kept) && !fs::symlink_metadata(&kept).is_ok_and(|m| m.is_dir()))
    {
        return Err("unexpected image journal layout".into());
    }
    let dir = root.join("etc/systemd/system");
    if !fs::symlink_metadata(dir.join("lampos.target")).is_ok_and(|m| m.is_file())
        || !absent(&dir.join("pai.target"))
        || !absent(&records.folder().join("self.json"))
        || !absent(&records.folder().join("journal.json"))
        || !fs::symlink_metadata(root.join("var/lib/lampos-setup/done")).is_ok_and(|m| m.is_file())
    {
        return Err("need a settled old product with completed setup".into());
    }
    // HAT v2 (#9865): the factory kit's reset stand-in reads BT_3 through the
    // old product's setup paths, which this switch moves, so after it the
    // reset would wipe nothing; the kit's older dev way instead copies its
    // own pins over Controls' at each start through a drop-in, under either
    // unit name. Neither handoff to the renamed Controls is part of this
    // switch yet, so such a lamp keeps its working product.
    if [
        "lamp-hatv2-reset.service",
        "lamp-controls.service.d/zz-hatv2-dev.conf",
        "pai-controls.service.d/zz-hatv2-dev.conf",
    ]
    .iter()
    .any(|unit| !absent(&dir.join(unit)))
    {
        return Err("HAT v2 reset kit present; rename held for its handoff".into());
    }
    let state = records.legacy_state()?;
    if state.installed.is_none()
        || state.startup.is_some()
        || state.systemd_owed
        || !state.settings_writing.is_empty()
    {
        return Err("unfinished product work or missing installed build".into());
    }
    Ok(state)
}

/// The on-disk sequence check alone never grants a migration. The caller
/// also verifies the running bytes, the signed release and the live grant.
pub fn confirmed_bridge(records: &Records, state: &State, sequence: u64) -> Result<(), String> {
    candidate(state, own::confirmed_sequence(records.folder())?, sequence)
}

fn candidate(state: &State, confirmed: u64, sequence: u64) -> Result<(), String> {
    if confirmed != sequence
        || state
            .installed
            .as_ref()
            .is_none_or(|b| b.sequence >= sequence)
        || state.refusal(sequence).is_some()
    {
        return Err("need the newer, confirmed, non-refused bridge".into());
    }
    Ok(())
}

fn release(config: &Config, pin: &str, channel: &mut dyn Channel) -> Result<Vec<u8>, String> {
    if pin.len() != 64 || !manifest::is_lower_hex(pin) {
        return Err("expected the reviewed envelope SHA256".into());
    }
    let mut bytes = Vec::new();
    channel
        .fetch(
            &format!("{}{}", config.channel_url, manifest::ENVELOPE),
            manifest::MOST_ENVELOPE_BYTES,
            &mut bytes,
        )
        .map_err(|_| "cannot read pinned release")?;
    if manifest::sha256_hex(&bytes) != pin {
        return Err("release changed since review".into());
    }
    Ok(bytes)
}

// Check before Records::lock, which can create the lock and previous/.
// Never apply the forward admission floor to an interrupted recovery.
fn check_space(records: &Records, disk: &dyn Disk) -> Result<(), String> {
    if disk
        .free(records.folder())
        .map_err(|_| "cannot check migration free space")?
        < 3_000_000_000
    {
        return Err("migration requires at least 3 GB free".into());
    }
    Ok(())
}

fn forward_lock(records: &Records, disk: &dyn Disk) -> Result<crate::records::Lock, String> {
    check_space(records, disk)?;
    records.lock().map_err(|_| "update lock unavailable".into())
}

/// Check only. No product is staged and no grant or approval is cached.
pub fn check(
    config: &Config,
    pin: &str,
    channel: &mut dyn Channel,
    manager: &mut dyn Systemd,
) -> Result<u64, String> {
    let records = Records::new(config.on(&config.records));
    let _lock = forward_lock(&records, &Statvfs)?;
    let (_, build, _) = review(
        config,
        pin,
        channel,
        manager,
        &records,
        rollout::Purpose::GateCheck,
    )?;
    Ok(build.sequence)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Gate,
    Stable,
}

impl Route {
    fn switch(self) -> rollout::Purpose {
        match self {
            Self::Gate => rollout::Purpose::GateSwitch,
            Self::Stable => rollout::Purpose::StableSwitch,
        }
    }
}

fn review(
    config: &Config,
    pin: &str,
    channel: &mut dyn Channel,
    manager: &mut dyn Systemd,
    records: &Records,
    purpose: rollout::Purpose,
) -> Result<(State, manifest::Manifest, Vec<u8>), String> {
    let state = ready(&config.root, records)?;
    own::recovery_ready(&config.root, manager)?;
    let bytes = release(config, pin, channel)?;
    let (build, _) =
        manifest::open(&bytes, &config.key).map_err(|_| "invalid release signature or manifest")?;
    confirmed_bridge(records, &state, build.sequence)?;
    verify_running(config, &build)?;
    rollout::authorize_for(config, records.folder(), channel, &bytes, purpose)?;
    runtime::admit(&config.root, manager)?;
    Ok((state, build, bytes))
}

fn verify_running(config: &Config, build: &manifest::Manifest) -> Result<(), String> {
    let running = fixed_copy::own_bytes()?;
    let digest = manifest::sha256_hex(&running);
    let current = config.on(own::CURRENT);
    if !fs::read_link(&current).is_ok_and(|t| t.as_os_str() == digest.as_str())
        || !fs::canonicalize(current.join(own::BINARY))
            .is_ok_and(|exe| fs::canonicalize("/proc/self/exe").is_ok_and(|me| me == exe))
    {
        return Err("run the confirmed updater through update/current".into());
    }
    catalog::verify_release(build, &running)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::Build;

    #[test]
    fn a_pending_switch_or_an_ambiguous_layout_never_qualifies() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let records = Records::new(root.join("var/lib/lampos-update"));
        let units = root.join("etc/systemd/system");
        let setup = root.join("var/lib/lampos-setup");
        for dir in [records.folder(), &units, &setup] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(units.join("lampos.target"), "old").unwrap();
        fs::write(setup.join("done"), "").unwrap();
        let state = State {
            installed: Some(Build {
                sequence: 21434,
                commit: "a".repeat(40),
            }),
            ..State::default()
        };
        records.save_state(&state).unwrap();
        let before = ready(root, &records).unwrap();
        assert!(candidate(&before, 21526, 21526).is_ok());
        assert!(candidate(&before, 21526, 21434).is_err());
        assert!(candidate(&before, 21434, 21434).is_err());
        assert!(candidate(&before, 0, 21526).is_err());
        for path in [
            records.folder().join("self.json"),
            records.folder().join("journal.json"),
            units.join("pai.target"),
            root.join("var/lib/pai-journal"),
            root.join("var/lib/lamp-journal"),
            units.join(".lampos-rename-fence"),
            units.join("lamp-hatv2-reset.service"),
            units.join("lamp-controls.service.d/zz-hatv2-dev.conf"),
            units.join("pai-controls.service.d/zz-hatv2-dev.conf"),
        ] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "pending").unwrap();
            assert!(ready(root, &records).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"pending");
            fs::remove_file(path).unwrap();
        }
    }
}
