//! Recover by projecting each whole file back to its original spelling.
//! The keyed receipt covers the complete original snapshot. No password
//! bytes go into updater state or diagnostics, even on an interrupted write.
use super::{Accounts, Direction, Kind, remap, rewrite};
use crate::{migration::copy, records, regular_file};
use ring::hmac;
use rustix::fs::{self as unix, FlockOperation, Mode, OFlags};
use std::{
    fs::{self, File},
    io::{self, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const BAD: &str = "cannot verify local account transaction";
const LIMIT: u64 = 4 * 1024 * 1024;
const FILES: [(&str, Kind); 4] = [
    ("gshadow", Kind::Gshadow),
    ("group", Kind::Group),
    ("shadow", Kind::Shadow),
    ("passwd", Kind::Passwd),
];

fn bytes(db: &Accounts, kind: Kind) -> &[u8] {
    match kind {
        Kind::Gshadow => &db.gshadow,
        Kind::Group => &db.group,
        Kind::Shadow => &db.shadow,
        Kind::Passwd => &db.passwd,
    }
}

pub(in crate::migration) struct Locked {
    dir: PathBuf,
    _lock: File,
    old: Accounts,
    new: Accounts,
    live: Accounts,
    pub(in crate::migration) seal: String,
}

fn trusted(file: &File, owner: u32) -> io::Result<fs::Metadata> {
    let m = file.metadata()?;
    if !m.is_file() || m.uid() != owner || m.mode() & 0o7022 != 0 || m.nlink() != 1 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(m)
}

fn open(path: &Path) -> io::Result<File> {
    unix::open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map(File::from)
    .map_err(Into::into)
}

// Only local files and the product image's dynamic systemd identities are
// supported. Never query a host's NSS on behalf of a mounted image.
pub(in crate::migration) fn check_sources(
    root: &Path,
    systemd_ok: impl Fn(&str) -> bool,
) -> Result<(), String> {
    sources(root, |database| {
        root == Path::new("/") && systemd_ok(database)
    })
}

fn sources(root: &Path, systemd_ok: impl Fn(&str) -> bool) -> Result<(), String> {
    let raw = regular_file::read(&root.join("etc/nsswitch.conf"), 65536).map_err(|_| BAD)?;
    let text = std::str::from_utf8(&raw).map_err(|_| BAD)?;
    for database in ["passwd", "group"] {
        let mut rows = text.lines().filter_map(|line| {
            let (key, value) = line.split('#').next()?.split_once(':')?;
            (key.trim() == database).then_some(value)
        });
        let sources = rows
            .next()
            .ok_or(BAD)?
            .split_whitespace()
            .collect::<Vec<_>>();
        if rows.next().is_some() {
            return Err(BAD.into());
        }
        match sources.as_slice() {
            ["files"] => {}
            ["files", "systemd"] if systemd_ok(database) => {}
            _ => return Err("unverified external account source".into()),
        }
    }
    Ok(())
}

impl Locked {
    pub(in crate::migration) fn load(
        root: &Path,
        key: &[u8; 32],
        initial: bool,
    ) -> Result<Self, String> {
        check_sources(root, crate::world::query::absent_accounts)?;
        let (dir, owner) = Self::directory(root)?;
        // POSIX record lock on the same inode as lckpwdf. Never block a round.
        let path = dir.join(".pwd.lock");
        let flags = OFlags::RDWR | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let mode = Mode::RUSR | Mode::WUSR;
        let lock = match unix::open(&path, flags | OFlags::CREATE | OFlags::EXCL, mode) {
            Ok(fd) => {
                unix::fchmod(&fd, mode).map_err(|_| BAD)?;
                File::from(fd)
            }
            Err(rustix::io::Errno::EXIST) => {
                File::from(unix::open(&path, flags, Mode::empty()).map_err(|_| BAD)?)
            }
            Err(_) => return Err(BAD.into()),
        };
        trusted(&lock, owner).map_err(|_| BAD)?;
        unix::fcntl_lock(&lock, FlockOperation::NonBlockingLockExclusive)
            .map_err(|_| "local account databases busy")?;
        let (old, new, live, seal) = Self::read_accounts(&dir, owner, key, initial)?;
        Ok(Self {
            dir,
            _lock: lock,
            old,
            new,
            live,
            seal,
        })
    }

    // Dry runs have no right to create .pwd.lock. Validate the same files
    // and mapping without constructing a capability to replace accounts.
    pub(in crate::migration) fn inspect(root: &Path) -> Result<(), String> {
        // A snapshot can verify the source list but cannot query the
        // lamp's dynamic identities. The live gate always checks both.
        sources(root, |db| {
            root != Path::new("/") || crate::world::query::absent_accounts(db)
        })?;
        let (dir, owner) = Self::directory(root)?;
        Self::read_accounts(&dir, owner, &[0; 32], true).map(drop)
    }

    fn directory(root: &Path) -> Result<(PathBuf, u32), String> {
        let dir = root.join("etc");
        let owner = fs::metadata(root).map_err(|_| BAD)?.uid();
        let m = fs::symlink_metadata(&dir).map_err(|_| BAD)?;
        if !m.is_dir() || m.uid() != owner || m.mode() & 0o022 != 0 {
            return Err(BAD.into());
        }
        Ok((dir, owner))
    }

    fn read_accounts(
        dir: &Path,
        owner: u32,
        key: &[u8; 32],
        initial: bool,
    ) -> Result<(Accounts, Accounts, Accounts, String), String> {
        let mut tag = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, key));
        tag.update(b"local identity snapshot v1");
        let mut read = |i: usize| -> Result<_, String> {
            let (name, kind) = FILES[i];
            let path = dir.join(name);
            let file = open(&path).map_err(|_| BAD)?;
            let meta = trusted(&file, owner).map_err(|_| BAD)?;
            if matches!(kind, Kind::Shadow | Kind::Gshadow) && meta.mode() & 0o007 != 0 {
                return Err(BAD.into());
            }
            if initial
                && !matches!(fs::symlink_metadata(dir.join(format!(".pai-rename-{name}"))),Err(e) if e.kind()==io::ErrorKind::NotFound)
            {
                return Err(BAD.into());
            }
            let live = regular_file::read(&path, LIMIT).map_err(|_| BAD)?;
            let old = if !initial && let Ok((before, _)) = rewrite(&live, kind, Direction::Reverse)
            {
                before
            } else {
                live.clone()
            };
            tag.update(name.as_bytes());
            tag.update(&meta.mode().to_le_bytes());
            tag.update(&meta.gid().to_le_bytes());
            tag.update(&(old.len() as u64).to_le_bytes());
            tag.update(&old);
            Ok((live, old))
        };
        let (gshadow, g) = read(0)?;
        let (group, b) = read(1)?;
        let (shadow, s) = read(2)?;
        let (passwd, p) = read(3)?;
        let old = Accounts {
            passwd: p,
            group: b,
            shadow: s,
            gshadow: g,
        };
        let new = remap(&old, Direction::Forward)?;
        if remap(&new, Direction::Reverse)? != old {
            return Err(BAD.into());
        }
        let live = Accounts {
            passwd,
            group,
            shadow,
            gshadow,
        };
        for (_, kind) in FILES {
            if bytes(&live, kind) != bytes(&old, kind) && bytes(&live, kind) != bytes(&new, kind) {
                return Err(BAD.into());
            }
        }
        Ok((old, new, live, crate::manifest::hex(tag.sign().as_ref())))
    }

    pub(in crate::migration) fn apply(
        &self,
        forward: bool,
        mut cut: impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        let desired = if forward { &self.new } else { &self.old };
        let owner = fs::metadata(&self.dir).map_err(|_| BAD)?.uid();
        for index in 0..FILES.len() {
            let (name, kind) = FILES[if forward {
                index
            } else {
                FILES.len() - index - 1
            }];
            let path = self.dir.join(name);
            let temp = self.dir.join(format!(".pai-rename-{name}"));
            let current = bytes(&self.live, kind);
            let wanted = bytes(desired, kind);
            if regular_file::read(&path, LIMIT).map_err(|_| BAD)? != current {
                return Err(BAD.into());
            }
            // Only a prefix of the checked replacement may remain after a cut.
            match fs::symlink_metadata(&temp) {
                Ok(_) => {
                    let file = open(&temp).map_err(|_| BAD)?;
                    trusted(&file, owner).map_err(|_| BAD)?;
                    let partial = regular_file::read(&temp, LIMIT).map_err(|_| BAD)?;
                    if !bytes(&self.old, kind).starts_with(&partial)
                        && !bytes(&self.new, kind).starts_with(&partial)
                    {
                        return Err(BAD.into());
                    }
                    fs::remove_file(&temp).map_err(|_| BAD)?;
                    records::sync_folder(&self.dir).map_err(|_| BAD)?;
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => return Err(BAD.into()),
            }
            if current == wanted {
                continue;
            }
            let source = open(&path).map_err(|_| BAD)?;
            let meta = trusted(&source, owner).map_err(|_| BAD)?;
            let mut out = File::from(
                unix::open(
                    &temp,
                    OFlags::WRONLY
                        | OFlags::CREATE
                        | OFlags::EXCL
                        | OFlags::NOFOLLOW
                        | OFlags::CLOEXEC,
                    Mode::RUSR | Mode::WUSR,
                )
                .map_err(|_| BAD)?,
            );
            out.write_all(wanted).map_err(|_| BAD)?;
            copy::finish(&out, &meta, &copy::attributes(&source).map_err(|_| BAD)?)
                .map_err(|_| BAD)?;
            cut()?;
            if regular_file::read(&temp, LIMIT).map_err(|_| BAD)? != wanted
                || regular_file::read(&path, LIMIT).map_err(|_| BAD)? != current
            {
                return Err(BAD.into());
            }
            fs::rename(&temp, &path).map_err(|_| BAD)?;
            records::sync_folder(&self.dir).map_err(|_| BAD)?;
            cut()?;
        }
        for (name, kind) in FILES {
            if regular_file::read(&self.dir.join(name), LIMIT).map_err(|_| BAD)?
                != bytes(desired, kind)
            {
                return Err(BAD.into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn fixture() -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("etc");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("nsswitch.conf"), "passwd: files\ngroup: files\n").unwrap();
        let sample = super::super::tests::sample();
        for (name, kind) in FILES {
            fs::write(dir.join(name), bytes(&sample, kind)).unwrap();
            fs::set_permissions(
                dir.join(name),
                fs::Permissions::from_mode(if name.contains("shadow") {
                    0o640
                } else {
                    0o644
                }),
            )
            .unwrap();
        }
        temp
    }

    #[test]
    fn every_account_boundary_reverses_to_the_same_bytes_and_permissions() {
        for stop in 1..=8 {
            let dir = fixture();
            let root = dir.path();
            let key = [3; 32];
            let initial = Locked::load(root, &key, true).unwrap();
            let mut step = 0;
            assert!(
                initial
                    .apply(true, || {
                        step += 1;
                        if step == stop {
                            Err("cut".into())
                        } else {
                            Ok(())
                        }
                    })
                    .is_err()
            );
            let expected = initial.seal.clone();
            drop(initial);
            let replay = Locked::load(root, &key, false).unwrap();
            assert_eq!(replay.seal, expected);
            replay.apply(false, || Ok(())).unwrap();
            drop(replay);
            let old = Locked::load(root, &key, true).unwrap();
            assert_eq!(old.seal, expected);
            assert!(old.live == super::super::tests::sample());
        }
    }

    #[test]
    fn the_receipt_prevents_rewriting_an_unrelated_edit_and_allows_a_clean_reversal() {
        use crate::migration::transaction;
        let dir = fixture();
        let root = dir.path().canonicalize().unwrap();
        for path in ["var/lib/lampos-update", "var/lib/lampos-control"] {
            fs::create_dir_all(root.join(path)).unwrap();
        }
        transaction::prepare(&root, 17, 0).unwrap();
        assert!(transaction::require_accounts(&root, 17).is_err());
        transaction::accounts(&root, 17, true, true).unwrap();
        transaction::require_accounts(&root, 17).unwrap();
        let passwd = root.join("etc/passwd");
        let new = fs::read(&passwd).unwrap();
        let mut local = new.clone();
        local.extend_from_slice(b"\n# operator\n");
        fs::write(&passwd, &local).unwrap();
        assert!(transaction::put_back(&root, 17).is_err());
        assert_eq!(fs::read(&passwd).unwrap(), local);
        fs::write(&passwd, new).unwrap();
        transaction::put_back(&root, 17).unwrap();
        transaction::put_back(&root, 17).unwrap();
        assert!(Locked::load(&root, &[3; 32], true).unwrap().live == super::super::tests::sample());
    }

    #[test]
    fn unexpected_identity_changes_and_redirected_databases_are_refused() {
        let dir = fixture();
        let root = dir.path();
        let old = Locked::load(root, &[1; 32], true).unwrap();
        old.apply(true, || Ok(())).unwrap();
        let seal = old.seal.clone();
        drop(old);
        let passwd = root.join("etc/passwd");
        let mut file = fs::OpenOptions::new().append(true).open(&passwd).unwrap();
        file.write_all(b"\n# local edit\n").unwrap();
        assert_ne!(seal, Locked::load(root, &[1; 32], false).unwrap().seal);
        let shadow = root.join("etc/shadow");
        fs::remove_file(&shadow).unwrap();
        symlink(&passwd, &shadow).unwrap();
        assert!(Locked::load(root, &[1; 32], false).is_err());
    }
}
