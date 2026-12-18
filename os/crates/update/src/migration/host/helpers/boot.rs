//! Harness at boot, as a 21233 install left it (`harness_at_boot_with`):
//! the product account lingers, its own user manager gets the Tasks
//! store as `HOME` from a drop-in, and the updater records that it did
//! both. All three name the old account or store. Carried both ways with
//! the stores, so the renamed account's manager still starts at boot with
//! a `HOME` that exists, and a return finds the legacy texts again. The
//! manager itself runs Harness and the panes it launched, so the fence
//! stops it with the product ([`manager_unit`]).
use crate::{install::RECORDS, records, regular_file};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

const BAD: &str = "unverified Harness at boot";
const PASSWD: &str = "etc/passwd";
const LINGER: &str = "var/lib/systemd/linger";
const RECORD: &str = "harness-at-boot";
// The two account names and Tasks homes, legacy first.
const ACCOUNTS: [&str; 2] = ["lampos", "pai"];

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Boot {
    drop_in: bool,
    linger: bool,
    record: bool,
}

fn index(forward: bool) -> usize {
    usize::from(forward)
}

// The Tasks store, legacy or renamed. Not a `const`: setup's reset audit
// counts every `/var/lib` constant as a product folder, and these are the
// store's two names, which `private_stores` already pairs.
fn home(forward: bool) -> String {
    format!("/var/lib/{}-tasks", ACCOUNTS[index(forward)])
}

fn drop_in_text(forward: bool) -> String {
    format!("[Service]\nEnvironment=HOME={}\n", home(forward))
}

fn record_text(forward: bool) -> String {
    format!("{} {}\n", ACCOUNTS[index(forward)], home(forward))
}

/// The product account's uid, under either name: the account switch
/// renames it in place and keeps the number.
fn uid(root: &Path) -> Result<Option<u32>, String> {
    let text = match regular_file::read(&root.join(PASSWD), 1 << 20) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|_| BAD)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(BAD.into()),
    };
    let mut found = None;
    for line in text.lines() {
        let mut fields = line.split(':');
        let (Some(name), Some(_), Some(id)) = (fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        if ACCOUNTS.contains(&name) {
            let id = id.parse::<u32>().map_err(|_| BAD)?;
            if found.replace(id).is_some() {
                return Err(BAD.into());
            }
        }
    }
    Ok(found)
}

fn drop_in(root: &Path, uid: u32) -> std::path::PathBuf {
    root.join(format!(
        "etc/systemd/system/user@{uid}.service.d/lamp-home.conf"
    ))
}

fn record(root: &Path) -> std::path::PathBuf {
    root.join(RECORDS.trim_start_matches('/')).join(RECORD)
}

fn linger(root: &Path, forward: bool) -> std::path::PathBuf {
    root.join(LINGER).join(ACCOUNTS[index(forward)])
}

/// Which of the two known texts a file holds, if it exists.
fn text(path: &Path, texts: [&str; 2]) -> Result<Option<bool>, String> {
    match regular_file::read(path, 256) {
        Ok(bytes) if bytes == texts[0].as_bytes() => Ok(Some(false)),
        Ok(bytes) if bytes == texts[1].as_bytes() => Ok(Some(true)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        _ => Err(BAD.into()),
    }
}

fn file(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        _ => Err(BAD.into()),
    }
}

/// Where each part is now: `Some(forward)` for a part present in one
/// layout, `None` for an absent one. Both linger names at once is no
/// layout.
fn state(root: &Path) -> Result<[Option<bool>; 3], String> {
    let drop_in = match uid(root)? {
        Some(uid) => text(
            &drop_in(root, uid),
            [&drop_in_text(false), &drop_in_text(true)],
        )?,
        None => None,
    };
    let record = text(&record(root), [&record_text(false), &record_text(true)])?;
    let linger = match (file(&linger(root, false))?, file(&linger(root, true))?) {
        (false, false) => None,
        (old, false) => Some(!old),
        (false, true) => Some(true),
        (true, true) => return Err(BAD.into()),
    };
    Ok([drop_in, linger, record])
}

impl Boot {
    pub(super) fn is_none(&self) -> bool {
        *self == Self::default()
    }

    fn parts(self) -> [bool; 3] {
        [self.drop_in, self.linger, self.record]
    }

    /// Before the switch every part present must be in its legacy form.
    pub(super) fn capture(root: &Path) -> Result<Self, String> {
        let [drop_in, linger, record] = state(root)?;
        if [drop_in, linger, record].contains(&Some(true)) {
            return Err(BAD.into());
        }
        Ok(Self {
            drop_in: drop_in.is_some(),
            linger: linger.is_some(),
            record: record.is_some(),
        })
    }

    /// Cut-safe in both directions: a part already in the requested form is
    /// left alone. Forward, only the captured parts are ever written.
    ///
    /// A return goes by what is there now, not by what was captured: the
    /// owner may have turned Harness at boot off or on after the switch,
    /// and a return is the safety net, so it never refuses for that. A part
    /// removed stays removed; one added is put in its legacy form.
    pub(super) fn switch(self, root: &Path, forward: bool) -> Result<(), String> {
        let now = state(root)?;
        let parts = if forward {
            for (captured, part) in self.parts().into_iter().zip(now) {
                if captured != part.is_some() {
                    return Err(BAD.into());
                }
            }
            self.parts()
        } else {
            now.map(|part| part.is_some())
        };
        if let (true, Some(from)) = (parts[0], now[0])
            && from != forward
        {
            let uid = uid(root)?.ok_or(BAD)?;
            records::write_whole(&drop_in(root, uid), drop_in_text(forward).as_bytes(), 0o644)
                .map_err(|_| BAD)?;
        }
        if let (true, Some(from)) = (parts[1], now[1])
            && from != forward
        {
            let to = linger(root, forward);
            fs::rename(linger(root, from), &to)
                .and_then(|()| records::sync_parent(&to))
                .map_err(|_| BAD)?;
        }
        if let (true, Some(from)) = (parts[2], now[2])
            && from != forward
        {
            records::write_whole(&record(root), record_text(forward).as_bytes(), 0o644)
                .map_err(|_| BAD)?;
        }
        if state(root)?
            .iter()
            .zip(parts)
            .any(|(part, present)| *part != present.then_some(forward))
        {
            return Err(BAD.into());
        }
        Ok(())
    }
}

/// The product account's own user manager, when Harness was set to start
/// at boot under either layout. Stopped and held with the product writers:
/// it runs Harness's daemon and the agents it launched, which write in the
/// stores being moved (setup's reset stops it for the same reason, #6343).
pub(in crate::migration) fn manager_unit(root: &Path) -> Result<Option<String>, String> {
    let Some(uid) = uid(root)? else {
        return Ok(None);
    };
    let [drop_in, linger, _] = state(root)?;
    Ok((drop_in.is_some() || linger.is_some()).then(|| format!("user@{uid}.service")))
}

/// The manager to start again after a switch or a return, as a boot would:
/// only when the account now lingers under its current name.
pub(in crate::migration) fn lingering_manager(root: &Path) -> Result<Option<String>, String> {
    let Some(unit) = manager_unit(root)? else {
        return Ok(None);
    };
    let passwd = regular_file::read(&root.join(PASSWD), 1 << 20).map_err(|_| BAD)?;
    let text = String::from_utf8(passwd).map_err(|_| BAD)?;
    let current = ACCOUNTS
        .iter()
        .position(|name| text.lines().any(|l| l.split(':').next() == Some(name)))
        .ok_or(BAD)?;
    Ok(file(&linger(root, current == 1))?.then_some(unit))
}

/// Harness's own user units (`harness service install`), in the Tasks
/// store at `.config/systemd/user`. Harness writes the caller's
/// `ADAPTER_DATA_DIR` and `HARNESS_ENV_FILE`, and its launcher, as absolute
/// paths, so after the move they name the old store. Kept like the
/// launcher: the originals in the receipt, translated after the move,
/// put back byte for byte before a return seals the live tree.
pub(in crate::migration) mod units {
    use rustix::{
        fd::OwnedFd,
        fs::{self as rfs, AtFlags, Mode, OFlags},
        io::Errno,
    };
    use std::{
        collections::BTreeMap,
        fs::File,
        io::{Read, Write},
        os::unix::fs::{MetadataExt, PermissionsExt},
        path::Path,
    };

    const BAD: &str = "unverified Harness user unit";
    const STORE: &str = "var/lib/pai-tasks";
    const FOLDERS: [&str; 3] = [".config", "systemd", "user"];
    const NEXT: &str = ".pai-migration-unit";
    const MOST: u64 = 64 * 1024;

    fn flags() -> OFlags {
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC
    }

    /// The old root as a whole path segment only: never `lampos-tasks-x`.
    pub(in crate::migration) fn translate(text: &str) -> String {
        translate_to(text, true)
    }

    /// One store's root to the other's, as a whole path segment only.
    fn translate_to(text: &str, forward: bool) -> String {
        let (old, new) = (super::home(!forward), super::home(forward));
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(&old) {
            let after = &rest[at + old.len()..];
            let whole = !after
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
            out.push_str(&rest[..at]);
            out.push_str(if whole { &new } else { &old });
            rest = after;
        }
        out.push_str(rest);
        out
    }

    // Never through a link: the store is the account's own.
    fn folder(root: &Path) -> Result<Option<OwnedFd>, String> {
        folder_at(root, &FOLDERS)
    }

    fn folder_at(root: &Path, parts: &[&str]) -> Result<Option<OwnedFd>, String> {
        let mut dir = match rfs::open(
            root.join(STORE),
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(Errno::NOENT) => return Ok(None),
            Err(_) => return Err(BAD.into()),
        };
        for &part in parts {
            dir = match rfs::openat(
                &dir,
                part,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            ) {
                Ok(fd) => fd,
                Err(Errno::NOENT) => return Ok(None),
                Err(_) => return Err(BAD.into()),
            };
        }
        Ok(Some(dir))
    }

    fn name_ok(name: &str) -> bool {
        name.ends_with(".service")
            && !name.starts_with('.')
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"@._-".contains(&b))
    }

    fn read(dir: &OwnedFd, name: &str) -> Result<Option<(String, std::fs::Metadata)>, String> {
        let file = match rfs::openat(dir, name, flags(), Mode::empty()) {
            Ok(fd) => File::from(fd),
            Err(Errno::NOENT) => return Ok(None),
            Err(_) => return Err(BAD.into()),
        };
        let meta = file.metadata().map_err(|_| BAD)?;
        let owner = rfs::fstat(dir).map_err(|_| BAD)?.st_uid;
        if !meta.is_file() || meta.nlink() != 1 || meta.uid() != owner || meta.len() > MOST {
            return Err(BAD.into());
        }
        let mut text = String::new();
        file.take(MOST + 1)
            .read_to_string(&mut text)
            .map_err(|_| BAD)?;
        if text.len() as u64 > MOST {
            return Err(BAD.into());
        }
        Ok(Some((text, meta)))
    }

    // Exclusive, beside, the folder owner's file, renamed over the unit.
    fn write(dir: &OwnedFd, name: &str, text: &str, mode: u32) -> Result<(), String> {
        let st = rfs::fstat(dir).map_err(|_| BAD)?;
        match rfs::unlinkat(dir, NEXT, AtFlags::empty()) {
            Ok(()) | Err(Errno::NOENT) => (),
            Err(_) => return Err(BAD.into()),
        }
        let fd = rfs::openat(
            dir,
            NEXT,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(|_| BAD)?;
        let mut file = File::from(fd);
        (|| {
            file.write_all(text.as_bytes())?;
            std::os::unix::fs::fchown(&file, Some(st.st_uid), Some(st.st_gid))?;
            file.set_permissions(std::fs::Permissions::from_mode(mode))?;
            file.sync_all()
        })()
        .map_err(|_| BAD)?;
        rfs::renameat(dir, NEXT, dir, name).map_err(|_| BAD)?;
        rfs::fsync(dir).map_err(|_| BAD.into())
    }

    fn names(dir: &OwnedFd) -> Result<Vec<String>, String> {
        let mut names = Vec::new();
        for entry in rfs::Dir::read_from(dir).map_err(|_| BAD)? {
            let entry = entry.map_err(|_| BAD)?;
            let name = entry.file_name().to_str().map_err(|_| BAD)?.to_owned();
            if name_ok(&name) {
                names.push(name);
            }
        }
        Ok(names)
    }

    /// Harness's runtime folders, old layout and new, under its home.
    const RUNTIMES: [&[&str]; 2] = [
        &[".local", "state", "harness", "runtime"],
        &[".harness", "runtime"],
    ];
    /// The markers each name a runtime by its absolute path under Harness's
    /// home. The CLI trusts a Node only under its home's runtime: one left
    /// naming the old home makes it fall back to `harnessd` itself, and
    /// every daemon start then writes the clients' hooks again (case 8 E).
    const MARKERS: [&str; 3] = ["current-node", "current-tmux", "current-grid"];

    /// Before the first start, each way: a marker naming the other home is
    /// rewritten, whole segment only, mode and owner kept. A marker that is
    /// not a plain file of the folder's owner is Harness's own business: it
    /// is skipped with a line, never followed and never a refusal.
    pub(in crate::migration) fn markers(root: &Path, forward: bool) -> Result<(), String> {
        for parts in RUNTIMES {
            let Some(dir) = folder_at(root, parts).unwrap_or_else(|_| {
                eprintln!(
                    "lamp-update: Harness's runtime folder {} skipped",
                    parts.join("/")
                );
                None
            }) else {
                continue;
            };
            for name in MARKERS {
                let Ok(found) = read(&dir, name) else {
                    eprintln!("lamp-update: Harness's runtime marker {name} skipped");
                    continue;
                };
                if let Some((text, meta)) = found {
                    let moved = translate_to(&text, forward);
                    if moved != text {
                        write(&dir, name, &moved, meta.mode() & 0o7777)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// After the move, before anything starts: each unit naming the old
    /// store, by name, as found.
    pub(in crate::migration) fn snapshot(root: &Path) -> Result<BTreeMap<String, String>, String> {
        let mut saved = BTreeMap::new();
        let Some(dir) = folder(root)? else {
            return Ok(saved);
        };
        for name in names(&dir)? {
            if let Some((text, _)) = read(&dir, &name)?
                && translate(&text) != text
            {
                saved.insert(name, text);
            }
        }
        Ok(saved)
    }

    /// Forward: the original or its translation becomes the translation.
    /// Return: the original over whatever Harness wrote meanwhile; a unit
    /// the owner removed stays removed; and a unit Harness wrote after the
    /// switch (the owner turned Harness at boot on) is translated back, so
    /// the old product's manager finds a home that exists (Builder 3).
    pub(in crate::migration) fn switch(
        root: &Path,
        saved: &BTreeMap<String, String>,
        forward: bool,
    ) -> Result<(), String> {
        if forward && saved.is_empty() {
            return Ok(());
        }
        // A return finds what the owner left: Harness's units, or none.
        let dir = match folder(root)? {
            Some(dir) => dir,
            None if !forward => return Ok(()),
            None => return Err(BAD.into()),
        };
        for (name, original) in saved {
            if !name_ok(name) {
                return Err(BAD.into());
            }
            let moved = translate(original);
            let now = read(&dir, name)?;
            let want = if forward { &moved } else { original };
            match now {
                Some((text, _)) if text == *want => continue,
                Some((text, meta)) if !forward || text == *original => {
                    write(&dir, name, want, meta.mode() & 0o7777)?
                }
                None if !forward => (),
                _ => return Err(BAD.into()),
            }
        }
        if !forward {
            for name in names(&dir)? {
                if saved.contains_key(&name) {
                    continue;
                }
                if let Some((text, meta)) = read(&dir, &name)? {
                    let back = translate_to(&text, false);
                    if back != text {
                        write(&dir, &name, &back, meta.mode() & 0o7777)?;
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const UID: u32 = 996;

    fn lamp(account: &str) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("etc")).unwrap();
        fs::write(
            root.join(PASSWD),
            format!("root:x:0:0::/root:/bin/sh\n{account}:x:{UID}:{UID}::/nonexistent:/usr/sbin/nologin\n"),
        )
        .unwrap();
        tmp
    }

    // 21233's harness_at_boot_with, byte for byte.
    fn harness_at_boot(root: &Path) {
        let drop = drop_in(root, UID);
        fs::create_dir_all(drop.parent().unwrap()).unwrap();
        fs::write(&drop, "[Service]\nEnvironment=HOME=/var/lib/lampos-tasks\n").unwrap();
        fs::create_dir_all(root.join(LINGER)).unwrap();
        fs::write(root.join(LINGER).join("lampos"), "").unwrap();
        let rec = record(root);
        fs::create_dir_all(rec.parent().unwrap()).unwrap();
        fs::write(&rec, "lampos /var/lib/lampos-tasks\n").unwrap();
    }

    fn rename_account(root: &Path, from: &str, to: &str) {
        let text = fs::read_to_string(root.join(PASSWD)).unwrap();
        fs::write(
            root.join(PASSWD),
            text.replace(&format!("{from}:"), &format!("{to}:")),
        )
        .unwrap();
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn harness_at_boot_switches_and_returns_byte_for_byte() {
        let tmp = lamp("lampos");
        let root = tmp.path();
        harness_at_boot(root);
        let boot = Boot::capture(root).unwrap();
        assert_eq!(boot.parts(), [true; 3]);
        assert_eq!(
            manager_unit(root).unwrap().as_deref(),
            Some("user@996.service")
        );
        rename_account(root, "lampos", "pai");
        boot.switch(root, true).unwrap();
        assert_eq!(
            read(&drop_in(root, UID)),
            "[Service]\nEnvironment=HOME=/var/lib/pai-tasks\n"
        );
        assert!(root.join(LINGER).join("pai").is_file());
        assert!(!root.join(LINGER).join("lampos").exists());
        assert_eq!(read(&record(root)), "pai /var/lib/pai-tasks\n");
        assert_eq!(
            lingering_manager(root).unwrap().as_deref(),
            Some("user@996.service")
        );
        // A cut after the switch repeats it harmlessly.
        boot.switch(root, true).unwrap();
        rename_account(root, "pai", "lampos");
        boot.switch(root, false).unwrap();
        let fresh = lamp("lampos");
        harness_at_boot(fresh.path());
        for path in [
            drop_in(root, UID),
            record(root),
            root.join(LINGER).join("lampos"),
        ] {
            let same = fresh.path().join(path.strip_prefix(root).unwrap());
            assert_eq!(fs::read(&path).unwrap(), fs::read(same).unwrap());
        }
        assert!(!root.join(LINGER).join("pai").exists());
        assert_eq!(Boot::capture(root).unwrap(), boot);
        assert_eq!(
            lingering_manager(root).unwrap().as_deref(),
            Some("user@996.service")
        );
    }

    #[test]
    fn a_cut_between_parts_finishes_either_way() {
        for forward in [true, false] {
            let tmp = lamp("lampos");
            let root = tmp.path();
            harness_at_boot(root);
            let boot = Boot::capture(root).unwrap();
            // Only the drop-in was written before the cut.
            records::write_whole(&drop_in(root, UID), drop_in_text(true).as_bytes(), 0o644)
                .unwrap();
            boot.switch(root, forward).unwrap();
            assert_eq!(state(root).unwrap(), [Some(forward); 3]);
        }
    }

    #[test]
    fn no_harness_at_boot_changes_nothing() {
        let tmp = lamp("lampos");
        let root = tmp.path();
        let boot = Boot::capture(root).unwrap();
        assert_eq!(boot, Boot::default());
        assert_eq!(manager_unit(root).unwrap(), None);
        boot.switch(root, true).unwrap();
        boot.switch(root, false).unwrap();
        assert!(!root.join(LINGER).exists());
        assert!(!root.join("etc/systemd").exists());
    }

    #[test]
    fn unknown_or_already_renamed_shapes_are_refused() {
        type Edit<'a> = (&'a str, &'a dyn Fn(&Path));
        let edits: [Edit; 4] = [
            ("edited drop-in", &|root| {
                fs::write(drop_in(root, UID), "[Service]\nEnvironment=HOME=/home/x\n").unwrap()
            }),
            ("new drop-in before the switch", &|root| {
                fs::write(drop_in(root, UID), drop_in_text(true)).unwrap()
            }),
            ("both linger names", &|root| {
                fs::write(root.join(LINGER).join("pai"), "").unwrap()
            }),
            ("other record", &|root| {
                fs::write(record(root), "lampos /home/x\n").unwrap()
            }),
        ];
        for (what, edit) in edits {
            let tmp = lamp("lampos");
            harness_at_boot(tmp.path());
            edit(tmp.path());
            assert_eq!(
                Boot::capture(tmp.path()).err().as_deref(),
                Some(BAD),
                "{what}"
            );
        }
    }

    #[test]
    fn a_part_that_appears_or_vanishes_after_capture_is_refused() {
        let tmp = lamp("lampos");
        let root = tmp.path();
        harness_at_boot(root);
        let boot = Boot::capture(root).unwrap();
        fs::remove_file(record(root)).unwrap();
        assert!(boot.switch(root, true).is_err());
        assert_eq!(read(&drop_in(root, UID)), drop_in_text(false));
    }

    #[test]
    fn harness_user_units_follow_the_store_and_come_back_byte_for_byte() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = root.join("var/lib/pai-tasks/.config/systemd/user");
        fs::create_dir_all(&dir).unwrap();
        let unit = "[Service]\nExecStart=/var/lib/lampos-tasks/.local/bin/harness daemon\nEnvironment=ADAPTER_DATA_DIR=/var/lib/lampos-tasks/.harness/cli/data\nEnvironment=HARNESS_ENV_FILE=/var/lib/lampos-tasks/harness-hold.env\nEnvironment=OTHER=/var/lib/lampos-tasks-x\n";
        fs::write(dir.join("harnessd.service"), unit).unwrap();
        fs::set_permissions(
            dir.join("harnessd.service"),
            fs::Permissions::from_mode(0o640),
        )
        .unwrap();
        fs::write(
            dir.join("plain.service"),
            "[Service]\nExecStart=/bin/true\n",
        )
        .unwrap();
        fs::create_dir(dir.join("default.target.wants")).unwrap();
        let saved = units::snapshot(root).unwrap();
        assert_eq!(saved.keys().collect::<Vec<_>>(), ["harnessd.service"]);
        units::switch(root, &saved, true).unwrap();
        let moved = fs::read_to_string(dir.join("harnessd.service")).unwrap();
        assert!(!moved.contains("/var/lib/lampos-tasks/"));
        assert!(moved.contains("ADAPTER_DATA_DIR=/var/lib/pai-tasks/.harness/cli/data"));
        assert!(
            moved.contains("OTHER=/var/lib/lampos-tasks-x"),
            "a look-alike stays"
        );
        let meta = fs::metadata(dir.join("harnessd.service")).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o640);
        // Repeated after a cut, then Harness rewrites it; a return restores.
        units::switch(root, &saved, true).unwrap();
        fs::write(dir.join("harnessd.service"), "[Service]\nExecStart=/x\n").unwrap();
        assert!(units::switch(root, &saved, true).is_err());
        units::switch(root, &saved, false).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("harnessd.service")).unwrap(),
            unit
        );
        assert!(!dir.join(".pai-migration-unit").exists());
    }

    #[test]
    fn a_linked_unit_folder_or_unit_is_never_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let elsewhere = root.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(
            elsewhere.join("x.service"),
            "ExecStart=/var/lib/lampos-tasks/x\n",
        )
        .unwrap();
        let config = root.join("var/lib/pai-tasks/.config/systemd");
        fs::create_dir_all(&config).unwrap();
        std::os::unix::fs::symlink(&elsewhere, config.join("user")).unwrap();
        assert!(units::snapshot(root).is_err());
        fs::remove_file(config.join("user")).unwrap();
        fs::create_dir(config.join("user")).unwrap();
        std::os::unix::fs::symlink(elsewhere.join("x.service"), config.join("user/x.service"))
            .unwrap();
        assert!(units::snapshot(root).is_err());
    }

    #[test]
    fn a_return_after_the_owner_turns_harness_at_boot_off_or_on_never_refuses() {
        // Off on the new product: `harness_off` took all three away.
        let tmp = lamp("lampos");
        let root = tmp.path();
        harness_at_boot(root);
        let boot = Boot::capture(root).unwrap();
        boot.switch(root, true).unwrap();
        fs::remove_file(drop_in(root, UID)).unwrap();
        fs::remove_file(linger(root, true)).unwrap();
        fs::remove_file(record(root)).unwrap();
        boot.switch(root, false).unwrap();
        assert_eq!(state(root).unwrap(), [None; 3]);
        assert_eq!(Boot::capture(root).unwrap(), Boot::default());
        // On on the new product, on a lamp captured without it.
        let tmp = lamp("pai");
        let root = tmp.path();
        let none = Boot::default();
        let drop = drop_in(root, UID);
        fs::create_dir_all(drop.parent().unwrap()).unwrap();
        fs::write(&drop, drop_in_text(true)).unwrap();
        fs::create_dir_all(root.join(LINGER)).unwrap();
        fs::write(linger(root, true), "").unwrap();
        fs::create_dir_all(record(root).parent().unwrap()).unwrap();
        fs::write(record(root), record_text(true)).unwrap();
        none.switch(root, false).unwrap();
        assert_eq!(state(root).unwrap(), [Some(false); 3]);
        // A unit folder the owner removed is no refusal either.
        let saved = BTreeMap::from([(
            "harnessd.service".to_owned(),
            "x=/var/lib/lampos-tasks\n".to_owned(),
        )]);
        units::switch(root, &saved, false).unwrap();
        // Nor a unit removed from a folder that is still there: it stays
        // removed (Builder 4).
        let dir = root.join("var/lib/pai-tasks/.config/systemd/user");
        fs::create_dir_all(&dir).unwrap();
        units::switch(root, &saved, false).unwrap();
        assert!(!dir.join("harnessd.service").exists());
    }

    #[test]
    fn a_unit_harness_wrote_after_the_switch_is_translated_back_on_return() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = root.join("var/lib/pai-tasks/.config/systemd/user");
        fs::create_dir_all(&dir).unwrap();
        // Captured without Harness at boot: nothing saved.
        let none = units::snapshot(root).unwrap();
        assert!(none.is_empty());
        units::switch(root, &none, true).unwrap();
        // The owner turns it on under the new product.
        let written = "[Service]\nExecStart=/var/lib/pai-tasks/.local/bin/harness daemon\nEnvironment=ADAPTER_DATA_DIR=/var/lib/pai-tasks/.harness/cli/data\nEnvironment=OTHER=/var/lib/pai-tasks-x\n";
        fs::write(dir.join("harnessd.service"), written).unwrap();
        fs::write(
            dir.join("plain.service"),
            "[Service]\nExecStart=/bin/true\n",
        )
        .unwrap();
        units::switch(root, &none, false).unwrap();
        let back = fs::read_to_string(dir.join("harnessd.service")).unwrap();
        assert!(back.contains("ExecStart=/var/lib/lampos-tasks/.local/bin/harness daemon"));
        assert!(back.contains("ADAPTER_DATA_DIR=/var/lib/lampos-tasks/.harness/cli/data"));
        assert!(
            back.contains("OTHER=/var/lib/pai-tasks-x"),
            "a look-alike stays"
        );
        assert_eq!(
            fs::read_to_string(dir.join("plain.service")).unwrap(),
            "[Service]\nExecStart=/bin/true\n"
        );
        // Repeated after a cut: nothing more to do.
        units::switch(root, &none, false).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("harnessd.service")).unwrap(),
            back
        );
    }

    #[test]
    fn harness_runtime_markers_follow_the_home_both_ways() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let home = root.join("var/lib/pai-tasks");
        let new = home.join(".local/state/harness/runtime");
        let old = home.join(".harness/runtime");
        fs::create_dir_all(&new).unwrap();
        fs::create_dir_all(&old).unwrap();
        let node = "/var/lib/lampos-tasks/.local/state/harness/runtime/node-v24.22.2-linux-arm64/bin/node\n";
        fs::write(new.join("current-node"), node).unwrap();
        fs::write(new.join("current-tmux"), "/var/lib/lampos-tasks-x/tmux\n").unwrap();
        fs::write(old.join("current-node"), "node-1\n").unwrap();
        fs::set_permissions(new.join("current-node"), fs::Permissions::from_mode(0o600)).unwrap();
        units::markers(root, true).unwrap();
        assert_eq!(
            fs::read_to_string(new.join("current-node")).unwrap(),
            node.replace("lampos-tasks", "pai-tasks")
        );
        assert_eq!(
            fs::metadata(new.join("current-node"))
                .unwrap()
                .permissions()
                .mode()
                & 0o7777,
            0o600
        );
        assert_eq!(
            fs::read_to_string(new.join("current-tmux")).unwrap(),
            "/var/lib/lampos-tasks-x/tmux\n"
        );
        assert_eq!(
            fs::read_to_string(old.join("current-node")).unwrap(),
            "node-1\n"
        );
        // Again after a cut: nothing more to do.
        units::markers(root, true).unwrap();
        units::markers(root, false).unwrap();
        assert_eq!(fs::read_to_string(new.join("current-node")).unwrap(), node);
        // A linked marker is skipped, never followed, and never refuses.
        let elsewhere = root.join("elsewhere");
        fs::write(&elsewhere, node).unwrap();
        fs::remove_file(new.join("current-node")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, new.join("current-node")).unwrap();
        units::markers(root, true).unwrap();
        assert_eq!(fs::read_to_string(&elsewhere).unwrap(), node);
        // No Harness at all: nothing to do.
        let bare = tempfile::tempdir().unwrap();
        units::markers(bare.path(), true).unwrap();
    }
}
