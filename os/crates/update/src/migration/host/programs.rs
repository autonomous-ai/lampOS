//! First install under the updater lock, after authenticating the release.
//! The old product and updater stay in place. Only complete, sealed part
//! folders move between the private staging area and their new public names.
use crate::{
    install,
    manifest::{self, Manifest},
    own, rollout, unit,
};
use ring::digest;
use rustix::fs::{self as at, AtFlags, FileType, Mode, OFlags};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs::{File, Permissions},
    io::{self, Read, Seek, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Component, Path},
};

mod assets;
pub(in crate::migration) use assets::check_models;

struct Part<'a> {
    name: String,
    hash: String,
    tree: assets::Tree<'a>,
}

fn plan(build: &Manifest) -> Result<Vec<Part<'_>>, String> {
    rollout::check_policy(build)?;
    let mut signed = BTreeMap::new();
    for file in &build.files {
        if !manifest::is_binary_name(&file.name)
            || file.sha256.len() != 64
            || !manifest::is_lower_hex(&file.sha256)
            || !(1..=manifest::MOST_FILE_BYTES).contains(&file.size)
            || signed.insert(file.name.as_str(), file).is_some()
        {
            return Err("invalid or duplicate signed program".into());
        }
    }
    let required = |name: &str| {
        signed
            .get(name)
            .copied()
            .ok_or_else(|| format!("missing signed program {name}"))
    };
    let mut result = Vec::new();
    for part in install::parts() {
        if part.binary == own::BINARY {
            continue;
        }
        let name = part
            .binary
            .strip_prefix("pai-")
            .ok_or("unexpected product program")?;
        if !manifest::is_token(name)
            || name == "update"
            || part.folder != format!("{}{name}/", unit::RENAMED)
        {
            return Err("unexpected product destination".into());
        }
        let mut files = vec![required(&part.binary)?];
        for &(owner, extras) in install::BESIDE {
            if owner == part.binary {
                for extra in extras {
                    files.push(required(extra)?);
                }
            }
        }
        for &(owner, extras) in install::BESIDE_IF_CARRIED {
            if owner == part.binary {
                files.extend(
                    extras
                        .iter()
                        .filter_map(|&extra| signed.get(extra).copied()),
                );
            }
        }
        result.push(Part {
            name: name.to_owned(),
            hash: files[0].sha256.clone(),
            tree: assets::Tree::new(files),
        });
    }
    for model in &build.models {
        if !manifest::is_model_path(&model.path)
            || model.sha256.len() != 64
            || !manifest::is_lower_hex(&model.sha256)
            || !(1..=manifest::MOST_FILE_BYTES).contains(&model.bytes)
        {
            return Err("invalid signed model".into());
        }
        let (owner, path) = model
            .path
            .strip_prefix(manifest::MODELS_ROOT)
            .and_then(|p| p.split_once('/'))
            .ok_or("invalid model path")?;
        let part = result
            .iter_mut()
            .find(|p| p.name == owner)
            .ok_or("model without a signed program")?;
        part.tree.add(model, path, &part.hash)?;
    }
    Ok(result)
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

// Anchor every lookup to an open directory, including the payload path.
fn directory(parent: &File, name: &OsStr) -> io::Result<File> {
    Ok(File::from(at::openat(
        parent,
        name,
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?))
}

fn anchor(path: &Path) -> io::Result<File> {
    let mut parts = path.components();
    if parts.next() != Some(Component::RootDir) {
        return Err(invalid("expected an absolute path"));
    }
    let mut dir = File::open("/")?;
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(invalid("invalid path"));
        };
        dir = directory(&dir, name)?;
    }
    Ok(dir)
}

fn destination(parent: &File, name: &str, create: bool) -> io::Result<File> {
    destination_at(parent, name, create, None)
}

fn destination_at(
    parent: &File,
    name: &str,
    create: bool,
    opt_root: Option<&Path>,
) -> io::Result<File> {
    let dir = match directory(parent, name.as_ref()) {
        Err(e) if create && e.kind() == io::ErrorKind::NotFound => {
            at::mkdirat(parent, name, Mode::RWXU)?;
            let dir = directory(parent, name.as_ref())?;
            dir.set_permissions(Permissions::from_mode(0o755))?;
            dir.sync_all()?;
            parent.sync_all()?;
            dir
        }
        other => other?,
    };
    let meta = dir.metadata()?;
    if meta.uid() != rustix::process::geteuid().as_raw()
        || (meta.mode() & 0o022 != 0
            && !opt_root.is_some_and(|root| {
                name == "opt" && super::super::stock_parent::allowed(root, Path::new("opt"), &meta)
            }))
    {
        return Err(invalid("unsafe program directory"));
    }
    Ok(dir)
}

// Copy and hash the same bounded stream. Re-open independently for the
// installed proof, including mode and hard-link checks on the destination.
fn checked(
    dir: &File,
    file: &manifest::File,
    out: Option<&mut File>,
    required_mode: Option<u32>,
) -> io::Result<()> {
    checked_file(&regular(dir, &file.name)?, file, out, required_mode)
}

// A legacy model, copied into the new layout. 21233's round hard-links an
// unchanged model from the build before or from the model store, so it may
// have more than one link. Its owner and mode are checked, and its bytes are
// hashed against the signed digest while they are copied, with writers
// fenced. The copy keeps the one-link proof.
fn checked_legacy(
    dir: &File,
    file: &manifest::File,
    out: Option<&mut File>,
    mode: u32,
) -> io::Result<()> {
    let input = regular(dir, &file.name)?;
    let meta = input.metadata()?;
    if meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o7777 != mode {
        return Err(invalid("unexpected program metadata"));
    }
    checked_file(&input, file, out, None)
}

fn regular(dir: &File, name: &str) -> io::Result<File> {
    let stat = at::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(invalid("expected a regular program"));
    }
    Ok(File::from(at::openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?))
}

pub(in crate::migration) fn checked_file(
    mut input: &File,
    file: &manifest::File,
    mut out: Option<&mut File>,
    required_mode: Option<u32>,
) -> io::Result<()> {
    input.rewind()?;
    let meta = input.metadata()?;
    if !meta.is_file()
        || meta.len() != file.size
        || required_mode.is_some_and(|mode| {
            meta.nlink() != 1
                || meta.uid() != rustix::process::geteuid().as_raw()
                || meta.mode() & 0o7777 != mode
        })
    {
        return Err(invalid("unexpected program metadata"));
    }
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut stream = input.take(file.size + 1);
    let mut buffer = [0; 32768];
    let mut total = 0;
    loop {
        let n = stream.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hash.update(&buffer[..n]);
        if let Some(writer) = out.as_mut() {
            writer.write_all(&buffer[..n])?;
        }
    }
    if total != file.size || manifest::hex(hash.finish().as_ref()) != file.sha256 {
        return Err(invalid("program differs from signed manifest"));
    }
    Ok(())
}

fn present(parent: &File, name: &str) -> io::Result<bool> {
    match at::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) => Ok(true),
        Err(rustix::io::Errno::NOENT) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn output(dir: &File, name: &str) -> io::Result<File> {
    let file = File::from(at::openat(
        dir,
        name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )?);
    file.set_permissions(Permissions::from_mode(0o600))?;
    Ok(file)
}

fn transfer(from: &File, name: &str, to: &File, target: &str) -> io::Result<()> {
    at::renameat_with(from, name, to, target, at::RenameFlags::NOREPLACE)?;
    to.sync_all()?;
    from.sync_all()
}

fn inspect(parent: &File, part: &Part<'_>) -> io::Result<()> {
    let hash = part.hash.as_str();
    if at::readlinkat(parent, unit::CURRENT, Vec::new())?.as_bytes() != hash.as_bytes() {
        return Err(invalid("current does not name the signed program"));
    }
    part.tree.inspect(parent)
}

const SEAL: &str = "identity";
const PENDING: &str = "pending";
const MAX_INDEX: u64 = 128 * 1024;
const FOREIGN: &str = "unexpected entry in program staging";
type Ids = BTreeMap<String, (u64, u64)>;

fn only(dir: &File, allowed: impl Fn(&[u8]) -> bool) -> io::Result<()> {
    for entry in at::Dir::read_from(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_bytes();
        if name != b"." && name != b".." && !allowed(name) {
            return Err(invalid(FOREIGN));
        }
    }
    Ok(())
}

fn leaf(dir: &File, name: &str, mode: u32, max: u64) -> io::Result<File> {
    let stat = at::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(invalid(FOREIGN));
    }
    let file = File::from(at::openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let m = file.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != rustix::process::geteuid().as_raw()
        || (m.mode() & 0o7777 != 0o600 && m.mode() & 0o7777 != mode)
        || m.len() > max
    {
        return Err(invalid(FOREIGN));
    }
    Ok(file)
}

fn record(ids: &mut Ids, name: String, file: &File) -> io::Result<()> {
    let m = file.metadata()?;
    ids.insert(name, (m.dev(), m.ino()));
    Ok(())
}

// All names come from the signed plan. Collect device and inode even for
// empty files so a torn copy can be distinguished from a local replacement.
fn inventory(
    work: &File,
    parts: &[Part<'_>],
    live: Option<&File>,
    sealed: bool,
) -> io::Result<Ids> {
    only(work, |name| {
        name == SEAL.as_bytes()
            || (!sealed && name == PENDING.as_bytes())
            || parts.iter().any(|p| p.name.as_bytes() == name)
    })?;
    let mut ids = Ids::new();
    record(&mut ids, ".".into(), work)?;
    for part in parts {
        let parent = if present(work, &part.name)? {
            work
        } else if let Some(dir) = live {
            dir
        } else {
            continue;
        };
        let dir = destination(parent, &part.name, false)?;
        part.tree
            .inventory(&dir, &part.name, &mut ids, sealed, true)?;
        let hash = part.hash.as_str();
        if present(&dir, unit::CURRENT)? {
            if at::readlinkat(&dir, unit::CURRENT, Vec::new())?.as_bytes() != hash.as_bytes() {
                return Err(invalid(FOREIGN));
            }
            let st = at::statat(&dir, unit::CURRENT, AtFlags::SYMLINK_NOFOLLOW)?;
            if st.st_nlink != 1 || st.st_uid != rustix::process::geteuid().as_raw() {
                return Err(invalid(FOREIGN));
            }
            ids.insert(
                format!("{}/current", part.name),
                (dir.metadata()?.dev(), st.st_ino),
            );
        }
    }
    Ok(ids)
}

fn check_seal(work: &File, claim: &str, actual: &Ids, partial: bool) -> io::Result<()> {
    let seal = leaf(work, SEAL, 0o600, MAX_INDEX)?;
    let (owner, saved): (String, Ids) = serde_json::from_reader(seal.take(MAX_INDEX + 1))?;
    if owner != claim
        || (!partial && saved.len() != actual.len())
        || actual.iter().any(|(name, id)| saved.get(name) != Some(id))
    {
        return Err(invalid("product program inventory changed"));
    }
    Ok(())
}

fn remove(dir: &File, name: &str, flags: AtFlags) -> io::Result<()> {
    if present(dir, name)? {
        at::unlinkat(dir, name, flags)?;
    }
    Ok(())
}

// Called only with no public candidates, under the updater lock. Check the
// entire tree before any deletion. Keep the seal until all its children
// are durably gone so another cut during removal can resume from a subset.
fn cleanup(base: &File, parts: &[Part<'_>], pending: &str, claim: &str) -> io::Result<()> {
    if !present(base, claim)? {
        return if present(base, pending)? {
            Err(invalid(FOREIGN))
        } else {
            Ok(())
        };
    }
    leaf(base, claim, 0o600, 0)?;
    if present(base, pending)? {
        let work = destination(base, pending, false)?;
        if work.metadata()?.mode() & 0o7777 != 0o700 {
            return Err(invalid(FOREIGN));
        }
        let sealed = present(&work, SEAL)?;
        let ids = inventory(&work, parts, None, sealed)?;
        if sealed {
            check_seal(&work, claim, &ids, true)?;
        } else if present(&work, PENDING)? {
            leaf(&work, PENDING, 0o600, MAX_INDEX)?;
        }
        for part in parts {
            if !present(&work, &part.name)? {
                continue;
            }
            let dir = destination(&work, &part.name, false)?;
            remove(&dir, unit::CURRENT, AtFlags::empty())?;
            part.tree.cleanup(&dir)?;
            remove(&work, &part.name, AtFlags::REMOVEDIR)?;
        }
        work.sync_all()?;
        remove(&work, if sealed { SEAL } else { PENDING }, AtFlags::empty())?;
        work.sync_all()?;
        remove(base, pending, AtFlags::REMOVEDIR)?;
        base.sync_all()?;
    }
    remove(base, claim, AtFlags::empty())?;
    base.sync_all()
}

// Reserve exactly one private slot for this signed build. Record all empty
// inodes before writing a single byte of any payload, including on ENOSPC.
fn reserve(base: &File, parts: &[Part<'_>], pending: &str, claim: &str) -> io::Result<File> {
    output(base, claim)?.sync_all()?;
    base.sync_all()?;
    at::mkdirat(base, pending, Mode::RWXU)?;
    base.sync_all()?;
    let work = destination(base, pending, false)?;
    work.set_permissions(Permissions::from_mode(0o700))?;
    for part in parts {
        let parent = destination(&work, &part.name, true)?;
        let hash = part.hash.as_str();
        part.tree.reserve(&parent)?;
        at::symlinkat(hash, &parent, unit::CURRENT)?;
        parent.sync_all()?;
    }
    let ids = inventory(&work, parts, None, false)?;
    let bytes = serde_json::to_vec(&(claim, ids))?;
    if bytes.len() as u64 > MAX_INDEX {
        return Err(invalid("program inventory too large"));
    }
    let mut seal = output(&work, PENDING)?;
    seal.write_all(&bytes)?;
    seal.sync_all()?;
    transfer(&work, PENDING, &work, SEAL)?;
    Ok(work)
}

fn fill(
    base: &File,
    parts: &[Part<'_>],
    pending: &str,
    claim: &str,
    copy: impl FnOnce(&File) -> io::Result<()>,
) -> io::Result<()> {
    if let Err(error) = reserve(base, parts, pending, claim).and_then(|work| copy(&work)) {
        cleanup(base, parts, pending, claim)?;
        return Err(error);
    }
    Ok(())
}

fn intent(build: &Manifest) -> io::Result<String> {
    Ok(format!(
        ".intent-{}",
        manifest::sha256_hex(&serde_json::to_vec(build)?)
    ))
}

#[derive(Clone, Copy)]
enum Payload<'a> {
    Directory(&'a File),
    Anonymous(&'a BTreeMap<String, File>),
}

#[derive(Clone, Copy)]
enum Step<'a> {
    Stage(Payload<'a>, u64),
    Verify,
    Restore,
}

fn replay(root: &Path, build: &Manifest, parts: &[Part<'_>], step: Step<'_>) -> io::Result<()> {
    let create = matches!(step, Step::Stage(..));
    let anchored = anchor(root)?;
    if matches!(step, Step::Restore) && !present(&anchored, "opt")? {
        return Ok(());
    }
    let opt = destination_at(&anchored, "opt", create, Some(root))?;
    if matches!(step, Step::Restore) && !present(&opt, "pai")? {
        return Ok(());
    }
    let base = destination(&opt, "pai", create)?;
    let slot = format!(".programs-{}", build.sequence);
    let claim = intent(build)?;
    let pending = format!(".copy-{}", build.sequence);
    if !present(&base, &slot)? {
        if matches!(step, Step::Verify) {
            return Err(invalid("missing program inventory"));
        }
        for part in parts {
            if present(&base, &part.name)? {
                return Err(invalid("program without an inventory"));
            }
        }
        cleanup(&base, parts, &pending, &claim)?;
        let Step::Stage(payload, keep_free) = step else {
            return Ok(());
        };
        // The download may live on a different filesystem. Count each
        // installed file (including companions) once on its actual volume.
        let space = at::fstatvfs(&base)?;
        let available = space.f_bavail.saturating_mul(space.f_frsize);
        capacity(parts, keep_free, available)?;
        fill(&base, parts, &pending, &claim, |work| {
            for part in parts {
                part.tree
                    .populate(&destination(work, &part.name, false)?, payload, &opt)?;
            }
            Ok(())
        })?;
        if let Err(error) = transfer(&base, &pending, &base, &slot) {
            // A rename can have succeeded even if its following sync failed.
            if !present(&base, &slot)? {
                cleanup(&base, parts, &pending, &claim)?;
            }
            return Err(error);
        }
    }
    if present(&base, &pending)? {
        return Err(invalid(FOREIGN));
    }
    leaf(&base, &claim, 0o600, 0)?;
    let work = destination(&base, &slot, false)?;
    if work.metadata()?.mode() & 0o7777 != 0o700 {
        return Err(invalid("unsafe program inventory"));
    }
    let ids = inventory(&work, parts, Some(&base), true)?;
    check_seal(&work, &claim, &ids, false)?;
    let mut moves = Vec::new();
    for part in parts {
        let staged = present(&work, &part.name)?;
        if staged == present(&base, &part.name)? || (staged && matches!(step, Step::Verify)) {
            return Err(invalid("missing or ambiguous product program"));
        }
        let dir = destination(if staged { &work } else { &base }, &part.name, false)?;
        // A broken binary must not prevent withdrawal of its own directory.
        if !matches!(step, Step::Restore) {
            inspect(&dir, part)?;
        }
        if matches!(
            (step, staged),
            (Step::Stage(..), true) | (Step::Restore, false)
        ) {
            moves.push(part.name.as_str());
        }
    }
    let (from, to) = match step {
        Step::Verify => return Ok(()),
        Step::Stage(..) => (&work, &base),
        Step::Restore => (&base, &work),
    };
    for name in moves {
        transfer(from, name, to, name)?;
    }
    if matches!(step, Step::Restore) {
        transfer(&base, &slot, &base, &pending)?;
        cleanup(&base, parts, &pending, &claim)?;
    }
    Ok(())
}

fn capacity(parts: &[Part<'_>], keep_free: u64, available: u64) -> io::Result<()> {
    let required = parts
        .iter()
        .try_fold(keep_free, |size, part| part.tree.required(size));
    if required.is_none_or(|n| n > available) {
        return Err(io::Error::new(
            io::ErrorKind::StorageFull,
            "insufficient destination space for programs and models",
        ));
    }
    Ok(())
}

/// Caller supplies the directory containing the authenticated release's binaries.
pub fn stage(root: &Path, build: &Manifest, files: &Path) -> Result<(), String> {
    let dir = anchor(files).map_err(|e| format!("open program directory: {e}"))?;
    replay(
        root,
        build,
        &plan(build)?,
        Step::Stage(Payload::Directory(&dir), 0),
    )
    .map_err(|e| format!("stage programs: {e}"))
}

pub(in crate::migration) fn stage_with_reserve(
    root: &Path,
    build: &Manifest,
    files: &BTreeMap<String, File>,
    keep_free: u64,
) -> Result<(), String> {
    replay(
        root,
        build,
        &plan(build)?,
        Step::Stage(Payload::Anonymous(files), keep_free),
    )
    .map_err(|e| format!("stage programs: {e}"))
}

pub fn verify(root: &Path, build: &Manifest) -> Result<(), String> {
    replay(root, build, &plan(build)?, Step::Verify).map_err(|e| format!("verify programs: {e}"))
}

/// Withdraw under the lock after stopping the new writers. A subsequent
/// attempt must copy every byte again from the authenticated release.
pub fn restore(root: &Path, build: &Manifest) -> Result<(), String> {
    replay(root, build, &plan(build)?, Step::Restore).map_err(|e| format!("withdraw programs: {e}"))
}

#[cfg(test)]
pub(in crate::migration) mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink, path::PathBuf};

    pub(in crate::migration) fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf, Manifest) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let files = root.join("files");
        fs::create_dir(&files).unwrap();
        let mut names: Vec<_> = install::parts()
            .into_iter()
            .map(|part| part.binary)
            .collect();
        for (_, extras) in install::BESIDE.iter().chain(install::BESIDE_IF_CARRIED) {
            names.extend(extras.iter().map(|name| (*name).to_owned()));
        }
        let build = Manifest {
            schema: manifest::SCHEMA,
            channel: "test".into(),
            sequence: 17,
            commit: "1".repeat(40),
            files_url: "file:///fixtures/".into(),
            files: names
                .into_iter()
                .map(|name| {
                    if name != own::BINARY {
                        fs::write(files.join(&name), &name).unwrap();
                    }
                    manifest::File {
                        sha256: manifest::sha256_hex(name.as_bytes()),
                        size: name.len() as u64,
                        name,
                    }
                })
                .collect(),
            units: vec![],
            min_updater: Some(rollout::LEVEL),
            rollout_bps: Some(rollout::FIRST_WAVE),
            models: vec![],
            settings: vec![],
            image: vec![],
            reset_plan: None,
        };
        (tmp, root, files, build)
    }

    #[test]
    fn stages_product_and_companions_but_never_the_updater() {
        let (_tmp, root, files, build) = fixture();
        stage(&root, &build, &files).unwrap();
        verify(&root, &build).unwrap();
        for (owner, name) in [
            ("body", "pai-body-measure"),
            ("body", "pai-body-mood"),
            ("voice", "pai-turn-end"),
            ("voice", "pai-same-voice"),
        ] {
            assert_eq!(
                fs::read(root.join(format!("opt/pai/{owner}/current/{name}"))).unwrap(),
                name.as_bytes()
            );
        }
        assert!(!root.join("opt/lampOS").exists());
        assert!(!root.join("opt/pai/update").exists());
        stage(&root, &build, &files).unwrap();
        verify(&root, &build).unwrap();
    }

    #[test]
    fn rejects_unsafe_names_duplicates_and_missing_required_workers() {
        let (_tmp, root, files, mut build) = fixture();
        let mut extra = build.files[0].clone();
        build.files.push(extra.clone());
        assert!(stage(&root, &build, &files).is_err());
        build.files.pop();
        extra.name = "pai-../escape".into();
        build.files.push(extra);
        assert!(stage(&root, &build, &files).is_err());
        build.files.pop();
        build.files.retain(|f| f.name != "pai-turn-end");
        assert!(stage(&root, &build, &files).is_err());
        assert!(!root.join("opt").exists());
    }

    #[test]
    fn rejects_substituted_bytes_and_redirects_before_any_link() {
        for fault in [
            "bad digest",
            "bad size",
            "leaf link",
            "source redirect",
            "destination redirect",
            "existing current",
        ] {
            let (_tmp, root, files, build) = fixture();
            let worker = files.join("pai-turn-end");
            let current = root.join("opt/pai/voice/current");
            match fault {
                "bad digest" => fs::write(&worker, b"pai-turn-enX").unwrap(),
                "bad size" => fs::write(&worker, b"bad").unwrap(),
                "leaf link" => {
                    fs::rename(&worker, files.join("real")).unwrap();
                    symlink("real", &worker).unwrap();
                }
                "source redirect" => {
                    fs::rename(&files, root.join("real")).unwrap();
                    symlink("real", &files).unwrap();
                }
                "destination redirect" => symlink(&files, root.join("opt")).unwrap(),
                "existing current" => {
                    fs::create_dir_all(current.parent().unwrap()).unwrap();
                    symlink("untouched", &current).unwrap();
                }
                _ => unreachable!(),
            }
            assert!(stage(&root, &build, &files).is_err(), "{fault}");
            if fault == "existing current" {
                assert_eq!(fs::read_link(current).unwrap(), Path::new("untouched"));
            } else {
                assert!(!current.is_symlink());
            }
            assert!(!root.join("opt/pai/body/current").is_symlink());
        }
    }

    #[test]
    fn a_cut_between_programs_can_resume_or_withdraw_twice() {
        let (_tmp, root, files, build) = fixture();
        let base = root.join("opt/pai");
        let work = base.join(".programs-17");
        let old = root.join("opt/lampOS/voice");
        fs::create_dir_all(&old).unwrap();
        symlink("kept", old.join("current")).unwrap();
        restore(&root, &build).unwrap();
        stage(&root, &build, &files).unwrap();
        fs::rename(base.join("voice"), work.join("voice")).unwrap();
        assert!(verify(&root, &build).is_err());
        stage(&root, &build, &files).unwrap();
        verify(&root, &build).unwrap();
        fs::rename(base.join("body"), work.join("body")).unwrap();
        restore(&root, &build).unwrap();
        restore(&root, &build).unwrap();
        for part in plan(&build).unwrap() {
            assert!(!base.join(&part.name).exists());
            assert!(!work.exists());
        }
        assert_eq!(
            fs::read_link(old.join("current")).unwrap(),
            Path::new("kept")
        );
        stage(&root, &build, &files).unwrap();
        verify(&root, &build).unwrap();
    }

    #[test]
    fn a_substituted_directory_or_release_cannot_move_any_program() {
        let (_tmp, root, files, build) = fixture();
        let base = root.join("opt/pai");
        stage(&root, &build, &files).unwrap();
        let mut other = build.clone();
        other.commit = "2".repeat(40);
        assert!(restore(&root, &other).is_err());
        assert!(verify(&root, &other).is_err());
        fs::rename(base.join("voice"), base.join("original")).unwrap();
        fs::create_dir(base.join("voice")).unwrap();
        fs::write(base.join("voice/local"), b"keep").unwrap();
        assert!(restore(&root, &build).is_err());
        assert_eq!(fs::read(base.join("voice/local")).unwrap(), b"keep");
        assert!(base.join("body/current").is_symlink());
        let seal = base.join(".programs-17/identity");
        fs::rename(&seal, base.join("seal")).unwrap();
        symlink("../seal", &seal).unwrap();
        fs::rename(base.join("voice"), base.join("saved")).unwrap();
        fs::rename(base.join("original"), base.join("voice")).unwrap();
        assert!(restore(&root, &build).is_err());
        assert!(verify(&root, &build).is_err());
        assert!(base.join("body/current").is_symlink());
    }

    #[test]
    fn a_damaged_program_can_be_withdrawn_but_never_republished() {
        let (_tmp, root, files, build) = fixture();
        let voice = root.join("opt/pai/voice");
        stage(&root, &build, &files).unwrap();
        fs::write(voice.join("current/pai-turn-end"), b"bad").unwrap();
        assert!(verify(&root, &build).is_err());
        restore(&root, &build).unwrap();
        assert!(!voice.exists());
        assert!(!root.join("opt/pai/body").exists());
        stage(&root, &build, &files).unwrap();
        verify(&root, &build).unwrap();
        assert_eq!(
            fs::read(voice.join("current/pai-turn-end")).unwrap(),
            b"pai-turn-end"
        );
    }

    #[test]
    fn a_full_disk_during_copy_cleans_the_partial_file_before_retry() {
        let (_tmp, root, files, build) = fixture();
        let base = root.join("opt/pai");
        fs::create_dir_all(&base).unwrap();
        let claim = intent(&build).unwrap();
        let parts = plan(&build).unwrap();
        let error = fill(&anchor(&base).unwrap(), &parts, ".copy-17", &claim, |_| {
            fs::write(base.join(".copy-17/voice/current/pai-turn-end"), b"partial")?;
            Err(io::ErrorKind::StorageFull.into())
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
        assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
        stage(&root, &build, &files).unwrap();
        verify(&root, &build).unwrap();
    }

    #[test]
    fn cuts_before_the_seal_during_copy_and_during_cleanup_recover() {
        let (_tmp, root, files, build) = fixture();
        let base = root.join("opt/pai");
        fs::create_dir_all(&base).unwrap();
        let anchor = anchor(&base).unwrap();
        let claim = intent(&build).unwrap();
        let parts = plan(&build).unwrap();
        let pending = base.join(".copy-17");
        for cut in ["intent", "index", "copy", "cleanup"] {
            if cut == "intent" {
                output(&anchor, &claim).unwrap();
            } else {
                reserve(&anchor, &parts, ".copy-17", &claim).unwrap();
                match cut {
                    "index" => {
                        fs::rename(pending.join(SEAL), pending.join(PENDING)).unwrap();
                        fs::write(pending.join(PENDING), b"partial index").unwrap();
                    }
                    "copy" => {
                        fs::write(pending.join("voice/current/pai-turn-end"), b"partial").unwrap()
                    }
                    "cleanup" => {
                        fs::remove_file(pending.join("voice/current/pai-turn-end")).unwrap()
                    }
                    _ => unreachable!(),
                }
            }
            restore(&root, &build).unwrap();
            restore(&root, &build).unwrap();
            assert_eq!(fs::read_dir(&base).unwrap().count(), 0, "{cut}");
        }
        stage(&root, &build, &files).unwrap();
        verify(&root, &build).unwrap();
    }

    #[test]
    fn cleanup_refuses_unowned_scratch_redirects_and_substitutions() {
        let (_tmp, root, files, build) = fixture();
        let base = root.join("opt/pai");
        let pending = base.join(".copy-17");
        fs::create_dir_all(&pending).unwrap();
        assert!(restore(&root, &build).is_err());
        assert!(stage(&root, &build, &files).is_err());
        fs::remove_dir(&pending).unwrap();
        let parts = plan(&build).unwrap();
        reserve(
            &anchor(&base).unwrap(),
            &parts,
            ".copy-17",
            &intent(&build).unwrap(),
        )
        .unwrap();
        let other = pending.join("unrelated");
        fs::write(&other, b"keep").unwrap();
        assert!(restore(&root, &build).is_err());
        assert_eq!(fs::read(&other).unwrap(), b"keep");
        fs::remove_file(other).unwrap();
        let path = pending.join("voice/current/pai-turn-end");
        fs::rename(&path, root.join("saved")).unwrap();
        symlink(files.join("pai-turn-end"), &path).unwrap();
        assert!(restore(&root, &build).is_err());
        assert_eq!(
            fs::read(files.join("pai-turn-end")).unwrap(),
            b"pai-turn-end"
        );
        fs::remove_file(&path).unwrap();
        fs::write(&path, b"keep").unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
        assert!(restore(&root, &build).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"keep");
        assert!(pending.join("body/current").is_symlink());
    }

    #[test]
    fn postboot_rechecks_links_modes_and_companion_bytes() {
        let (_tmp, root, files, mut build) = fixture();
        build.files.retain(|f| f.name != "pai-same-voice");
        stage(&root, &build, &files).unwrap();
        verify(&root, &build).unwrap();
        let current = root.join("opt/pai/voice/current");
        let unsigned = current.join("pai-same-voice");
        fs::write(&unsigned, b"pai-same-voice").unwrap();
        assert!(verify(&root, &build).is_err());
        fs::remove_file(unsigned).unwrap();
        let target = fs::read_link(&current).unwrap();
        fs::rename(&current, root.join("kept-link")).unwrap();
        symlink(current.parent().unwrap().join(&target), &current).unwrap();
        assert!(verify(&root, &build).is_err());
        fs::remove_file(&current).unwrap();
        fs::rename(root.join("kept-link"), &current).unwrap();
        verify(&root, &build).unwrap();
        let worker = current.join("pai-turn-end");
        fs::set_permissions(&worker, Permissions::from_mode(0o644)).unwrap();
        assert!(verify(&root, &build).is_err());
        fs::set_permissions(&worker, Permissions::from_mode(0o755)).unwrap();
        fs::write(&worker, b"pai-turn-enX").unwrap();
        assert!(verify(&root, &build).is_err());
    }
}
