//! Run the signed level-16 product transaction without replacing update/current.
//! Selection, authorization and the durable cached inputs belong to the caller.
//! The old installer needs the product lock itself, including for journal undo.
use crate::{
    fixed_copy, install, manifest, migration, own,
    records::{self, Build, Records, State},
    regular_file,
    round::Config,
    world::output_within,
    writer_ready, writer_swap,
};
use std::{fs, io, path::Path, process::Command, time::Duration};

mod inputs;
pub use inputs::Inputs;

const BASE: u64 = 21233;
const COMMIT: &str = "0fc31b4f00d76bf4515e4f5b325a021fb2c1c261";
const SOURCE: &str =
    "https://github.com/autonomous-ai/lampOS/releases/download/lampos-lamp-voice-21233/";
const PIN: &str = "257119e9a4bbb1a9ca087a546d199952a85ca63e42e2005d16f5446731f45821";
const INSTALLER: &str = "3d1c441128e4d10a15ae49760edf2c359e63f6fde0a270bb1d783b7b08b0cdd8";
const SIZE: u64 = 9602800;
const BEFORE: &str = "legacy-21233-before.json";

fn verify(key: &[u8; 32], envelope: &[u8], installer: &[u8]) -> Result<(), String> {
    if manifest::sha256_hex(envelope) != PIN {
        return Err("wrong 21233 envelope".into());
    }
    let (build, _) = manifest::open(envelope, key).map_err(|_| "invalid 21233 signature")?;
    if build.sequence != BASE
        || build.commit != COMMIT
        || build.channel != "lamp-voice"
        || build.files_url != SOURCE
        || build.min_updater != Some(16)
        || !build
            .files
            .iter()
            .any(|f| f.name == own::BINARY && f.size == SIZE && f.sha256 == INSTALLER)
        || installer.len() as u64 != SIZE
        || manifest::sha256_hex(installer) != INSTALLER
    {
        return Err("wrong 21233 release or installer".into());
    }
    Ok(())
}

fn exact(build: &Build) -> bool {
    build.sequence == BASE && build.commit == COMMIT
}

fn settled(state: &State) -> bool {
    state.startup.is_none() && !state.systemd_owed && state.settings_writing.is_empty()
}

fn source(state: &State) -> bool {
    state.installed.as_ref().is_some_and(|b| {
        (1..BASE).contains(&b.sequence) && b.commit.len() == 40 && manifest::is_lower_hex(&b.commit)
    })
}

fn absent(p: &Path) -> bool {
    fs::symlink_metadata(p).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

fn bridge(root: &Path, held: &records::Lock, running: &[u8]) -> Result<u64, String> {
    let folder = held.folder();
    migration::admission::settled(root)?;
    let floor = own::confirmed_sequence(folder)?;
    if floor <= BASE
        || !fs::symlink_metadata(root.join("etc/systemd/system/lampos.target"))
            .is_ok_and(|m| m.is_file())
        || !absent(&root.join("etc/systemd/system/pai.target"))
        || [
            "self.json",
            "migration-kept.json",
            "migration-reversed.json",
        ]
        .iter()
        .any(|name| !absent(&folder.join(name)))
        || !fs::read_link(root.join("opt/lampOS/update/current"))
            .is_ok_and(|t| t.as_os_str() == manifest::sha256_hex(running).as_str())
    {
        return Err("need a confirmed newer updater on the old product".into());
    }
    writer_ready::ready(root, held, running)?;
    Ok(floor)
}

fn interrupted(records: &Records) -> Result<bool, String> {
    let path = records.folder().join("journal.json");
    if absent(&path) {
        return Ok(false);
    }
    if fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
        && matches!(records.journal(), Ok(Some(j)) if exact(&j.build))
    {
        return Ok(true);
    }
    Err("unexpected product journal before 21233".into())
}

// In 21233 the last two writes are save_state and clear_journal. A cut
// between them leaves a new receipt even though recover() rolls back the
// files. Give it the previous product fields and keep the live retry history.
fn prepare(records: &Records, recovery: bool) -> Result<(), String> {
    let mut state = records.legacy_state()?;
    let path = records.folder().join(BEFORE);
    if !recovery {
        if !source(&state) || !settled(&state) || state.refusal(BASE).is_some() {
            return Err("not an eligible source for 21233".into());
        }
        let bytes = serde_json::to_vec(&state).map_err(|_| "cannot encode previous product")?;
        return records::write_whole(&path, &bytes, 0o600)
            .map_err(|_| "cannot keep previous product".into());
    }
    if source(&state) {
        return Ok(());
    }
    let bytes =
        regular_file::read(&path, 16 * 1024 * 1024).map_err(|_| "missing previous product")?;
    let old: State = serde_json::from_slice(&bytes).map_err(|_| "invalid previous product")?;
    if !state.installed.as_ref().is_some_and(exact)
        || !source(&old)
        || state.previous != old.installed
    {
        return Err("21233 rollback receipt mismatch".into());
    }
    state.installed = old.installed;
    state.previous = old.previous;
    state.models = old.models;
    state.models_before = old.models_before;
    state.settings = old.settings;
    state.cut_short = old.cut_short;
    records
        .save_state(&state)
        .map_err(|_| "cannot restore previous product receipt".into())
}
// A 21233 settings change requires the corresponding fixed writer. Use
// the existing locked request and backup/probe protocol with the exact
// signed helper, without repointing update/current to an older updater.
fn writer(lock: &records::Lock, exe: &Path, bytes: &[u8]) -> Result<(), String> {
    let root = Path::new("/");
    if writer_swap::put_back_for_good(lock.folder(), INSTALLER)
        || !fs::symlink_metadata(own::BACK).is_ok_and(|m| m.is_file())
    {
        return Err("fixed settings writer unavailable".into());
    }
    if writer_swap::holds(root, bytes) {
        return Ok(());
    }
    if writer_swap::unproven(root, lock.folder()) {
        return Err("previous settings writer has not settled".into());
    }
    writer_swap::request(lock, bytes, writer_swap::Op::Refresh, records::unix_ms())?;
    let result = output_within(
        Command::new("/usr/bin/systemd-run")
            .args([
                "--wait",
                "--collect",
                "--quiet",
                "--unit=lamp-step-up-writer",
                "--property=RuntimeMaxSec=120",
                "--property=NoNewPrivileges=yes",
                "--property=PrivateNetwork=yes",
                "--property=ProtectSystem=strict",
                "--property=ReadWritePaths=/usr/local/lib/lampos /var/lib/lampos-update",
                "--property=ProtectHome=yes",
                "--property=PrivateTmp=yes",
            ])
            .arg(exe)
            .arg("writer-refresh"),
        Duration::from_secs(130),
    );
    writer_swap::forget(lock.folder());
    if result.is_none()
        || !writer_swap::holds(root, bytes)
        || !writer_swap::done(lock.folder())
            .is_some_and(|done| done.build == INSTALLER && done.synced)
    {
        return Err("cannot verify the 21233 settings writer".into());
    }
    Ok(())
}

fn once(folder: &Path) -> Command {
    let mut cmd = Command::new(folder.join(own::BINARY));
    cmd.env(own::SWITCH, "off")
        .env(crate::apply::SWITCH, "on")
        .args(["once", "--channel-url"])
        .arg(format!("file://{}/", folder.display()))
        .args(["--channel", "lamp-voice", "--apply", "on"]);
    cmd
}

fn success(outcome: Option<&str>, state: &State, recovery: bool) -> bool {
    !recovery
        && settled(state)
        && matches!(
            outcome.map(str::trim),
            Some("switched to build 21233; every part is well" | "up to date: build 21233")
        )
        && state.installed.as_ref().is_some_and(exact)
        && state.refusal(BASE).is_none()
}

/// Called outside the update lock, after the caller has recorded intent.
/// Recovery uses the same pinned installer and does not fetch the feed.
pub fn apply(config: &Config, envelope: &[u8], installer: &[u8]) -> Result<(), String> {
    if config.root != Path::new("/")
        || !config.apply
        || !config.self_switch
        || config.channel != "lamp-voice"
        || config.on(&config.records) != Path::new(install::RECORDS)
    {
        return Err("21233 requires the applying product updater".into());
    }
    verify(&config.key, envelope, installer)?;
    let records = Records::new(config.on(&config.records));
    let lock = records.lock().map_err(|_| "busy updater")?;
    let running = fixed_copy::own_bytes()?;
    let floor = bridge(&config.root, &lock, &running)?;
    let recovery = interrupted(&records)?;
    prepare(&records, recovery)?;
    let dir = tempfile::Builder::new()
        .prefix("step-up-")
        .tempdir_in(records.folder())
        .map_err(|_| "cannot stage 21233")?;
    let exe = dir.path().join(own::BINARY);
    records::write_whole(&exe, installer, 0o700)
        .and_then(|()| records::write_whole(&dir.path().join(manifest::ENVELOPE), envelope, 0o600))
        .map_err(|_| "cannot stage 21233 inputs")?;
    if !recovery {
        writer(&lock, &exe, installer)?;
    }
    drop(lock);
    // The old round has a one-hour quiet bound plus payload transfer and watch.
    let outcome = output_within(&mut once(dir.path()), Duration::from_secs(7200));
    let lock = records.lock().map_err(|_| "busy after 21233")?;
    if bridge(&config.root, &lock, &running)? != floor || interrupted(&records)? {
        return Err("21233 transaction has not settled".into());
    }
    let state = records.legacy_state()?;
    if !success(outcome.as_deref(), &state, recovery) {
        return Err("21233 did not finish healthy".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn build(sequence: u64) -> Build {
        Build {
            sequence,
            commit: if sequence == BASE {
                COMMIT.into()
            } else {
                "a".repeat(40)
            },
        }
    }
    fn product(n: u64) -> State {
        State {
            installed: Some(build(n)),
            ..State::default()
        }
    }

    #[test]
    fn clean_apply_needs_a_known_older_product() {
        let tmp = tempfile::tempdir().unwrap();
        let r = Records::new(tmp.path().to_owned());
        for n in [16293, 17946, 19938, 20540, 20631] {
            r.save_state(&product(n)).unwrap();
            prepare(&r, false).unwrap();
        }
        let mut refused = product(17946);
        refused.refuse(&build(BASE), "bad");
        let mut pending = product(16293);
        pending.systemd_owed = true;
        for state in [
            State::default(),
            product(0),
            product(BASE),
            product(21434),
            refused,
            pending,
        ] {
            r.save_state(&state).unwrap();
            assert!(prepare(&r, false).is_err());
            assert_eq!(r.legacy_state().unwrap(), state);
        }
    }

    #[test]
    fn cut_between_state_save_and_journal_clear_recovers_old_receipt_twice() {
        let tmp = tempfile::tempdir().unwrap();
        let r = Records::new(tmp.path().to_owned());
        let mut old = product(17946);
        old.previous = Some(build(16293));
        old.models.insert("old".into(), "model".into());
        old.settings.insert("skill".into(), "before".into());
        r.save_state(&old).unwrap();
        prepare(&r, false).unwrap();
        let journal = tmp.path().join("journal.json");
        fs::write(
            &journal,
            serde_json::to_vec(&serde_json::json!({"build":build(BASE),"units":[]})).unwrap(),
        )
        .unwrap();
        let mut new = product(BASE);
        new.previous = old.installed.clone();
        new.held_retried.push(111);
        r.save_state(&new).unwrap();
        old.held_retried.push(111);
        for _ in 0..2 {
            assert!(interrupted(&r).unwrap());
            prepare(&r, true).unwrap();
            assert_eq!(r.legacy_state().unwrap(), old);
            assert!(journal.exists());
        }
        new.previous = Some(build(19938));
        r.save_state(&new).unwrap();
        assert!(prepare(&r, true).is_err());
        assert_eq!(r.legacy_state().unwrap(), new);
    }

    #[test]
    fn foreign_or_broken_journal_is_never_dispatched() {
        let tmp = tempfile::tempdir().unwrap();
        let r = Records::new(tmp.path().to_owned());
        assert!(!interrupted(&r).unwrap());
        let journal = tmp.path().join("journal.json");
        let mut wrong = build(BASE);
        wrong.commit = "b".repeat(40);
        for value in [
            serde_json::json!({"build":wrong,"units":[]}),
            serde_json::json!({"build":build(21434),"units":[]}),
            serde_json::json!({}),
        ] {
            fs::write(&journal, value.to_string()).unwrap();
            assert!(interrupted(&r).is_err());
            assert_eq!(fs::read_to_string(&journal).unwrap(), value.to_string());
        }
    }

    #[test]
    fn newer_confirmed_updater_must_still_be_current() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let r = Records::new(root.join("var/lib/lampos-update"));
        let held = r.lock().unwrap();
        let units = root.join("etc/systemd/system");
        fs::create_dir_all(&units).unwrap();
        fs::write(units.join("lampos.target"), "old").unwrap();
        let bytes = b"confirmed updater";
        let digest = manifest::sha256_hex(bytes);
        let dir = root.join("opt/lampOS/update");
        fs::create_dir_all(dir.join(&digest)).unwrap();
        fs::write(dir.join(&digest).join(own::BINARY), bytes).unwrap();
        std::os::unix::fs::symlink(&digest, dir.join("current")).unwrap();
        assert!(bridge(root, &held, bytes).is_err());
        own::remember(r.folder(), 21699).unwrap();
        assert_eq!(bridge(root, &held, bytes).unwrap(), 21699);
        assert!(bridge(root, &held, b"other").is_err());
        fs::write(r.folder().join("self.json"), "pending").unwrap();
        assert!(bridge(root, &held, bytes).is_err());
        assert_eq!(own::confirmed_sequence(r.folder()).unwrap(), 21699);
        assert_eq!(
            fs::read_link(dir.join("current")).unwrap(),
            Path::new(&digest)
        );
    }

    #[test]
    fn once_uses_only_local_envelope_and_cannot_replace_the_updater() {
        let cmd = once(Path::new("/verified"));
        assert_eq!(cmd.get_program(), "/verified/lamp-update");
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                "once",
                "--channel-url",
                "file:///verified/",
                "--channel",
                "lamp-voice",
                "--apply",
                "on"
            ]
        );
        let env = cmd.get_envs().collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(
            env[std::ffi::OsStr::new(own::SWITCH)],
            Some(std::ffi::OsStr::new("off"))
        );
        assert_eq!(
            env[std::ffi::OsStr::new(crate::apply::SWITCH)],
            Some(std::ffi::OsStr::new("on"))
        );
        let ok = Some("switched to build 21233; every part is well\n");
        assert!(success(ok, &product(BASE), false));
        assert!(!success(ok, &product(BASE), true));
        assert!(!success(ok, &product(17946), false));
        assert!(!success(
            Some("switched to build 21233 and kept; held: wait"),
            &product(BASE),
            false
        ));
        assert!(!success(None, &product(BASE), false));
        assert!(verify(&[0; 32], b"fake", b"fake").is_err());
    }
}
