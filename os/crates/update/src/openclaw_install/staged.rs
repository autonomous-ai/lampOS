//! Prepare a complete replacement while the gateway serves from its existing home.

use super::*;
use crate::records::sync_parent;

/// A sibling of the live home, on the same filesystem and outside its namespace.
pub(super) const STAGE: &str = "/var/lib/pai-openclaw.next";
const INTERRUPTED: &str = "/var/lib/pai-openclaw.interrupted";

pub(super) struct Staged {
    pub(super) path: PathBuf,
    identity: String,
    clean_on_drop: bool,
}

fn metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn remove(path: &Path) -> io::Result<()> {
    match metadata(path)? {
        Some(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Some(_) => fs::remove_file(path),
        None => Ok(()),
    }
}

// These markers live in root-owned /var/lib, outside both lampos-owned homes.
// Each ties permission to discard to a particular directory.
fn directory_id(meta: &fs::Metadata) -> String {
    format!("openclaw-stage {} {}\n", meta.dev(), meta.ino())
}

fn marked(marker: &Path, dir: &fs::Metadata) -> io::Result<bool> {
    let id = directory_id(dir);
    match metadata(marker)? {
        Some(meta)
            if dir.is_dir()
                && meta.is_file()
                && meta.uid() == rustix::process::geteuid().as_raw()
                && meta.mode() & 0o777 == 0o600
                && meta.len() == id.len() as u64 =>
        {
            Ok(fs::read(marker)? == id.as_bytes())
        }
        _ => Ok(false),
    }
}

fn forget_marker(marker: &Path) -> io::Result<()> {
    match fs::remove_file(marker) {
        Ok(()) => sync_parent(marker),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Keep one interrupted generation. Write its identity before moving it so
/// verified cleanup can still recognize it across a cut at either operation.
fn preserve(path: &mut PathBuf) -> io::Result<()> {
    let backup = path.with_extension("interrupted");
    if metadata(&backup)?.is_some() {
        return Err(io::Error::new(
            ErrorKind::AlreadyExists,
            format!("{INTERRUPTED} is already occupied; {STAGE} remains in place"),
        ));
    }
    let id = directory_id(&fs::symlink_metadata(&*path)?);
    write_whole(
        &backup.with_extension("interrupted-id"),
        id.as_bytes(),
        0o600,
    )?;
    rustix::fs::renameat_with(
        rustix::fs::CWD,
        &*path,
        rustix::fs::CWD,
        &backup,
        rustix::fs::RenameFlags::NOREPLACE,
    )?;
    *path = backup;
    sync_parent(path)
}

/// The updater round only asks the one-shot; the one-shot owns cleanup.
pub(super) fn pending(root: &Path) -> bool {
    let stage = on(root, STAGE);
    if fs::symlink_metadata(&stage).is_ok_and(|meta| meta.is_dir() || meta.is_symlink())
        || fs::symlink_metadata(stage.with_extension("preparing")).is_ok()
    {
        return true;
    }
    let backup = on(root, INTERRUPTED);
    let receipt = backup.with_extension("interrupted-id");
    if fs::symlink_metadata(&receipt).is_err() {
        return false;
    }
    match metadata(&backup) {
        Ok(Some(meta)) => marked(&receipt, &meta).unwrap_or(false),
        Ok(None) => true,
        Err(_) => false,
    }
}

/// Under the install lock, reclaim interrupted preparation before measuring
/// free space. A stage past begin_switch (or from an older installer) can
/// contain the only prior Node or npm and must survive a fresh attempt.
pub(super) fn before_space_check(root: &Path, say: &mut dyn FnMut(&str)) -> io::Result<()> {
    let mut path = on(root, STAGE);
    let marker = path.with_extension("preparing");
    match metadata(&path)? {
        Some(meta) if meta.is_symlink() || marked(&marker, &meta)? => {
            remove(&path)?;
            say("OpenClaw's abandoned preparation reclaimed before checking free space");
        }
        Some(meta) if meta.is_dir() => {
            make_room(root, say)?;
            preserve(&mut path)?;
            say(&format!(
                "OpenClaw's interrupted package switch preserved at {INTERRUPTED}"
            ));
        }
        Some(_) => {
            return Err(io::Error::other(format!(
                "{STAGE} is not a staging directory"
            )));
        }
        None => (),
    }
    forget_marker(&marker)
}

/// A newer interrupted switch supersedes the generation kept at
/// [`INTERRUPTED`] by an earlier one, so a failed or rolled-back try never
/// blocks the next (c0a4, #9007: "already occupied" on every Install). A
/// `node` or `npm` the live home lacks is first moved back from it, into
/// the empty name only; then it is removed. The live home's own trees are
/// never touched, and the caller holds the install lock, so no switch runs.
fn make_room(root: &Path, say: &mut dyn FnMut(&str)) -> io::Result<()> {
    let backup = on(root, INTERRUPTED);
    let receipt = backup.with_extension("interrupted-id");
    let Some(meta) = metadata(&backup)? else {
        return Ok(());
    };
    if meta.is_dir() {
        let live = on(root, PLACE);
        for name in ["node", "npm"] {
            if metadata(&live.join(name))?.is_none()
                && metadata(&backup.join(name))?.is_some_and(|tree| tree.is_dir())
            {
                rustix::fs::renameat_with(
                    rustix::fs::CWD,
                    backup.join(name),
                    rustix::fs::CWD,
                    live.join(name),
                    rustix::fs::RenameFlags::NOREPLACE,
                )?;
                sync_parent(&live.join(name))?;
                say(&format!(
                    "OpenClaw's missing {PLACE}/{name} restored from {INTERRUPTED}"
                ));
            }
        }
    }
    remove(&backup)?;
    forget_marker(&receipt)?;
    sync_parent(&backup)?;
    say(&format!(
        "OpenClaw's earlier interrupted generation at {INTERRUPTED} removed: a newer one takes its place"
    ));
    Ok(())
}

/// Only after the one-shot has verified current pins and the live gateway.
pub(super) fn after_verified(root: &Path) -> io::Result<()> {
    // The previous one-shot may have died after an exchange but before
    // fsync on the live dirfd. Keep its old tree until these names are durable.
    crate::records::sync_folder(&on(root, PLACE))?;
    let path = on(root, STAGE);
    if metadata(&path)?.is_some_and(|meta| meta.is_dir() || meta.is_symlink()) {
        remove(&path)?;
    }
    let backup = on(root, INTERRUPTED);
    let receipt = backup.with_extension("interrupted-id");
    match metadata(&backup)? {
        Some(meta) if marked(&receipt, &meta)? => {
            remove(&backup)?;
            forget_marker(&receipt)?;
        }
        None => forget_marker(&receipt)?,
        Some(_) => (),
    }
    forget_marker(&path.with_extension("preparing"))?;
    sync_parent(&path)
}

impl Drop for Staged {
    fn drop(&mut self) {
        if self.clean_on_drop
            && !std::thread::panicking()
            && fs::symlink_metadata(&self.path)
                .is_ok_and(|meta| directory_id(&meta) == self.identity)
            && remove(&self.path).is_ok()
        {
            let _ = forget_marker(&self.path.with_extension("preparing"));
        }
    }
}

impl Staged {
    fn create(path: PathBuf) -> io::Result<Self> {
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        let identity = directory_id(&fs::symlink_metadata(&path)?);
        let stage = Self {
            path,
            identity,
            clean_on_drop: true,
        };
        write_whole(
            &stage.path.with_extension("preparing"),
            stage.identity.as_bytes(),
            0o600,
        )?;
        Ok(stage)
    }

    /// Durably revoke permission to discard this directory before stopping
    /// the gateway. A power cut at any subsequent exchange leaves it unmarked.
    pub(super) fn begin_switch(&self) -> io::Result<()> {
        let marker = self.path.with_extension("preparing");
        let current = fs::symlink_metadata(&self.path)?;
        if directory_id(&current) != self.identity || !marked(&marker, &current)? {
            return Err(io::Error::other(
                "staged directory does not match its preparation marker",
            ));
        }
        fs::remove_file(marker)?;
        sync_parent(&self.path)
    }

    /// A rollback I/O error may leave the prior runtime here. Keep it
    /// outside the scratch name so another attempt cannot discard it.
    pub(super) fn retain(&mut self) -> io::Result<PathBuf> {
        self.clean_on_drop = false;
        preserve(&mut self.path)?;
        Ok(self.path.clone())
    }
}

type Failure = (&'static str, String);

/// Persist the extracted Node, npm and their directory entries on the
/// lamp's staging filesystem while the old gateway is still serving.
#[cfg(target_os = "linux")]
fn persist_tree(path: &Path) -> io::Result<()> {
    let directory = fs::File::open(path)?;
    Ok(rustix::fs::syncfs(directory)?)
}

/// Local validation on platforms without Linux's per-filesystem sync.
#[cfg(not(target_os = "linux"))]
fn persist_tree(path: &Path) -> io::Result<()> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            persist_tree(&entry.path())?;
        } else if kind.is_file() {
            fs::File::open(entry.path())?.sync_all()?;
        }
    }
    crate::records::sync_folder(path)
}

/// Keep the usual namespace and its canonical paths. Only the directory
/// mounted as OpenClaw's home changes. Refuse to run if the template changes.
fn staging_script() -> Result<String, Failure> {
    let script = ns_text(Shown::default());
    let bind = "mount --bind \"$H\" \"$S/h\"";
    if script.matches(bind).count() != 1 {
        return Err((
            "entry",
            "OpenClaw's namespace has no unique home bind".into(),
        ));
    }
    Ok(script.replacen(bind, &format!("mount --bind {STAGE} \"$S/h\""), 1))
}

/// The caller holds the install lock. Nothing here changes the live home,
/// entry points, config, token or service. before_space_check has already
/// cleared the staging name; refuse to overwrite anything left there.
pub(super) fn prepare(
    root: &Path,
    uid: &str,
    gid: &str,
    run: &mut Runner,
    say: &mut dyn FnMut(&str),
    kit: &Kit,
) -> Result<Staged, Failure> {
    let stage =
        Staged::create(on(root, STAGE)).map_err(|error| ("serve", format!("{STAGE}: {error}")))?;

    // Write the root-owned inputs before handing the fresh home to lampos.
    let npm = stage.path.join("npm");
    fs::create_dir(&npm).map_err(|error| ("serve", format!("{STAGE}/npm: {error}")))?;
    for (name, text) in [
        ("package.json", MANIFEST),
        ("package-lock.json", kit.lockfile),
    ] {
        write_whole(&npm.join(name), text.as_bytes(), 0o644)
            .map_err(|error| ("serve", format!("{STAGE}/npm/{name}: {error}")))?;
    }
    for (subdir, mode) in [
        ("/node", "0755"),
        ("/npm", "0755"),
        ("/state", "0700"),
        ("", "0700"),
    ] {
        let folder = format!("{STAGE}{subdir}");
        run(&["install", "-d", "-o", USER, "-g", USER, "-m", mode, &folder].map(str::to_owned))
            .map_err(|why| ("serve", format!("{folder} not made {USER}'s: {why}")))?;
    }

    let downloads = Downloads::make()
        .map_err(|error| ("serve", format!("no folder for the fetched files: {error}")))?;
    let node = downloads.file("node.tar.gz");
    fetch_checked(run, kit.node_url, &node, &|bytes| {
        let hash = crate::manifest::sha256_hex(bytes);
        (hash == kit.node_sha256)
            .then_some(())
            .ok_or_else(|| format!("sha256 {hash}, expected {}", kit.node_sha256))
    })
    .map_err(|(code, why)| (code, format!("Node {}: {why}", kit.node_version)))?;
    let dest = format!("{STAGE}/node");
    run(&as_lampos(&[
        "tar",
        "-xzf",
        &node.to_string_lossy(),
        "-C",
        &dest,
        "--strip-components=1",
        "--no-same-owner",
    ]))
    .map_err(|why| (long_error(&why), format!("Node not unpacked: {why}")))?;
    let node_version = node_version_at(root, &stage.path.join("node/include/node/node_version.h"));
    if let Some(found) = &node_version
        && !node_supported(found)
    {
        return Err((
            "old_node",
            format!(
                "the Node unpacked is {found}, below what OpenClaw runs on (>=24.16.0 <25 or >=26.1.0)"
            ),
        ));
    }
    if node_version.as_deref() != Some(kit.node_version) {
        return Err((
            "version",
            format!(
                "the Node unpacked is {}, expected {}",
                node_version.as_deref().unwrap_or("unknown"),
                kit.node_version
            ),
        ));
    }

    let script = downloads.file("staged-openclaw-ns");
    write_whole(&script, staging_script()?.as_bytes(), 0o755)
        .map_err(|error| ("entry", format!("staging namespace: {error}")))?;
    let script = script.to_string_lossy();
    let started = std::time::Instant::now();
    // PrivateTmp can be mounted noexec. The trusted shell reads the script
    // before it overlays /tmp; no executable is launched from that mount.
    run(&in_namespace_at(uid, gid, true, &[&script], "/bin/sh"))
        .map_err(|why| (long_error(&why), format!("npm ci: {why}")))?;
    say(&format!(
        "OpenClaw's staged package installed by npm ci from the pinned lockfile in {} s",
        started.elapsed().as_secs()
    ));

    let modules = npm.join("node_modules");
    if !modules.join(".bin/openclaw").is_file() {
        return Err(("installer", "no staged .bin/openclaw after npm ci".into()));
    }
    for name in ["openclaw", SEARXNG_PACKAGE] {
        let actual = package_version_at(root, &modules.join(name).join("package.json"));
        if actual.as_deref() != Some(kit.version) {
            return Err((
                "version",
                format!(
                    "the staged {name} version is {}, expected {}",
                    actual.as_deref().unwrap_or("unknown"),
                    kit.version
                ),
            ));
        }
    }
    let version = run(&in_namespace_at(
        uid,
        gid,
        false,
        &[&script, "--version"],
        "/bin/sh",
    ))
    .map_err(|why| {
        (
            "installer",
            format!("the staged OpenClaw does not run: {why}"),
        )
    })?;
    if !holds(
        root,
        &format!("{STAGE}/npm/package-lock.json"),
        kit.lockfile,
    ) {
        return Err((
            "installer",
            "staged package-lock.json changed during install".into(),
        ));
    }
    persist_tree(&stage.path)
        .map_err(|error| ("serve", format!("persist staged OpenClaw files: {error}")))?;
    say(&format!(
        "OpenClaw runs in staging: {}",
        version.lines().next().unwrap_or("").trim()
    ));
    Ok(stage)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(on(root.path(), PLACE)).unwrap();
        root
    }

    /// An exited process runs none of the active stage's cleanup.
    fn interrupted(mut stage: Staged) {
        stage.clean_on_drop = false;
    }

    #[test]
    fn staging_mounts_the_sibling_as_home_before_running_the_pinned_commands() {
        let text = staging_script().unwrap();
        // The old names a move leaves (#9961), shown inside too; not in 21233.
        let old_names = "# A moved folder's old name, a link on the lamp (#9961), is shown here too: launchers name it as text.\n\
            for n in \"$H\" \"$W\"; do on=${n#/var/lib/}; on=${on%%/*}; case $on in pai-?*) [ -L \"/var/lib/lampos-${on#pai-}\" ] || ln -s \"$on\" \"/var/lib/lampos-${on#pai-}\" || fail \"old name of $n not shown\" ;; esac; done; unset n on\n\
            if [ -n \"$K\" ]; then mkdir /var/lib/lampOS && ln -s ../pai/skills /var/lib/lampOS/skills || fail \"old name of $K not shown\"; fi\n";
        assert_eq!(text.matches(old_names).count(), 1, "{text}");
        let text = text.replacen(old_names, "", 1);
        // Keep the 21233 script pinned byte for byte outside the renamed paths and IDs.
        let expected = include_str!("../../tests/fixtures/21233/openclaw-stage.fixture")
            .replace("/etc/lampOS", "/etc/pai")
            .replace("/var/lib/lampos-openclaw", "/var/lib/pai-openclaw")
            .replace(
                "/var/lib/lampos-tasks/harnesses/lamp-tasks",
                "/var/lib/pai-tasks/harnesses/pai-tasks",
            )
            .replace("/var/lib/lampOS/skills", "/var/lib/pai/skills")
            .replace("/usr/local/lib/lampos/ns-bin", "/usr/local/lib/pai/ns-bin")
            .replace("LAMP_NS_UID", "PAI_NS_UID")
            .replace("LAMP_NS_GID", "PAI_NS_GID");
        assert_eq!(text, expected);
        let bind = text
            .find(&format!("mount --bind {STAGE} \"$S/h\""))
            .unwrap();
        let hide = text.find("none /var/lib ||").unwrap();
        let show = text.find("mount --move \"$S/h\" \"$H\"").unwrap();
        let npm = text.find(NPM_CI_MODE).unwrap();
        assert!(bind < hide && hide < show && show < npm);
        assert!(text.contains(&format!("H={PLACE} ")));
        assert!(!text.contains("mount --bind \"$H\" \"$S/h\""));
        assert!(text.ends_with(RUN_LINE));
    }

    #[test]
    fn a_stale_stage_symlink_is_removed_without_following_it_into_the_live_home() {
        let tmp = fixture();
        let live = on(tmp.path(), PLACE);
        fs::write(live.join("serving"), b"old").unwrap();
        let leftover = on(tmp.path(), STAGE);
        std::os::unix::fs::symlink(&live, &leftover).unwrap();
        before_space_check(tmp.path(), &mut |_| {}).unwrap();
        assert_eq!(fs::read(live.join("serving")).unwrap(), b"old");
        assert!(!leftover.exists());
    }

    #[test]
    fn a_cut_during_preparation_reclaims_space_before_the_next_install() {
        let tmp = fixture();
        let root = tmp.path();
        let path = on(root, STAGE);
        let stage = Staged::create(path.clone()).unwrap();
        fs::write(stage.path.join("partial"), b"unfinished npm").unwrap();
        interrupted(stage);
        assert!(pending(root));
        before_space_check(root, &mut |_| {}).unwrap();
        assert!(!path.exists());
        assert!(!on(root, INTERRUPTED).exists());
        assert!(!pending(root));
        let again = Staged::create(path).unwrap();
        drop(again);
        assert!(!pending(root));
    }

    #[test]
    fn cuts_during_switch_preserve_old_files_and_a_newer_cut_supersedes_the_older() {
        let tmp = fixture();
        let root = tmp.path();
        let path = on(root, STAGE);
        let live = on(root, PLACE);
        let backup = on(root, INTERRUPTED);
        fs::write(live.join("node"), b"new node").unwrap();
        fs::write(live.join("npm"), b"old npm").unwrap();
        let stage = Staged::create(path.clone()).unwrap();
        stage.begin_switch().unwrap();
        fs::write(stage.path.join("node"), b"only old node").unwrap();
        interrupted(stage);
        assert!(Staged::create(path.clone()).is_err());
        before_space_check(root, &mut |_| {}).unwrap();
        let first_receipt = fs::read(backup.with_extension("interrupted-id")).unwrap();
        assert_eq!(fs::read(backup.join("node")).unwrap(), b"only old node");
        assert_eq!(fs::read(live.join("npm")).unwrap(), b"old npm");
        assert!(pending(root));

        let mut next = Staged::create(path.clone()).unwrap();
        next.begin_switch().unwrap();
        fs::write(path.join("node"), b"second old node").unwrap();
        assert_eq!(next.retain().unwrap_err().kind(), ErrorKind::AlreadyExists);
        drop(next);
        // #9007: the newer cut takes the one kept place, so the next try
        // goes on; the live home is left as it is.
        before_space_check(root, &mut |_| {}).unwrap();
        let receipt = backup.with_extension("interrupted-id");
        assert_ne!(fs::read(&receipt).unwrap(), first_receipt);
        assert!(marked(&receipt, &fs::symlink_metadata(&backup).unwrap()).unwrap());
        assert_eq!(fs::read(backup.join("node")).unwrap(), b"second old node");
        assert!(!path.exists());
        assert_eq!(fs::read(live.join("node")).unwrap(), b"new node");
        assert_eq!(fs::read(live.join("npm")).unwrap(), b"old npm");
        assert!(pending(root));

        let unrelated = backup.with_extension("recovery-444");
        fs::write(&unrelated, b"manual evidence").unwrap();
        fs::write(live.join("npm"), b"working npm").unwrap();
        after_verified(root).unwrap();
        assert!(!pending(root));
        assert!(!backup.exists() && !path.exists());
        assert_eq!(fs::read(live.join("npm")).unwrap(), b"working npm");
        assert_eq!(fs::read(unrelated).unwrap(), b"manual evidence");
    }

    #[test]
    fn a_tree_the_live_home_lacks_is_moved_back_before_the_older_generation_goes() {
        let tmp = fixture();
        let root = tmp.path();
        let live = on(root, PLACE);
        let backup = on(root, INTERRUPTED);
        fs::create_dir(live.join("node")).unwrap();
        fs::write(live.join("node/version"), b"live node").unwrap();
        for name in ["node", "npm"] {
            fs::create_dir_all(backup.join(name)).unwrap();
            fs::write(backup.join(name).join("version"), b"kept").unwrap();
        }
        let path = on(root, STAGE);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("newer"), b"newer cut").unwrap();
        before_space_check(root, &mut |_| {}).unwrap();
        assert_eq!(fs::read(live.join("node/version")).unwrap(), b"live node");
        assert_eq!(fs::read(live.join("npm/version")).unwrap(), b"kept");
        assert_eq!(fs::read(backup.join("newer")).unwrap(), b"newer cut");
        assert!(!backup.join("node").exists() && !path.exists());
    }

    #[test]
    fn a_replaced_stage_or_backup_cannot_inherit_the_original_receipt() {
        let tmp = fixture();
        let root = tmp.path();
        let path = on(root, STAGE);
        let backup = on(root, INTERRUPTED);
        let stage = Staged::create(path.clone()).unwrap();
        let original = path.with_extension("saved");
        fs::rename(&path, &original).unwrap();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("node"), b"irreplaceable").unwrap();
        assert!(stage.begin_switch().is_err());
        drop(stage);
        before_space_check(root, &mut |_| {}).unwrap();
        assert_eq!(fs::read(backup.join("node")).unwrap(), b"irreplaceable");
        let receipt = backup.with_extension("interrupted-id");
        let saved_receipt = fs::read(&receipt).unwrap();
        fs::rename(&backup, path.with_extension("retained")).unwrap();
        fs::create_dir(&backup).unwrap();
        fs::write(backup.join("unrelated"), b"keep").unwrap();
        after_verified(root).unwrap();
        assert!(!pending(root));
        assert_eq!(fs::read(backup.join("unrelated")).unwrap(), b"keep");
        assert_eq!(fs::read(receipt).unwrap(), saved_receipt);
    }

    #[test]
    fn receipt_is_recoverable_on_either_side_of_the_backup_rename() {
        let tmp = fixture();
        let root = tmp.path();
        let path = on(root, STAGE);
        let backup = on(root, INTERRUPTED);
        let receipt = backup.with_extension("interrupted-id");
        let mut stage = Staged::create(path.clone()).unwrap();
        stage.begin_switch().unwrap();
        let id = directory_id(&fs::symlink_metadata(&path).unwrap());
        write_whole(&receipt, id.as_bytes(), 0o600).unwrap();
        assert!(pending(root));
        assert!(!backup.exists());
        assert_eq!(stage.retain().unwrap(), backup);
        drop(stage);
        assert!(pending(root));
        assert!(marked(&receipt, &fs::symlink_metadata(&backup).unwrap()).unwrap());
        let live = on(root, PLACE);
        fs::remove_dir(&live).unwrap();
        assert!(after_verified(root).is_err());
        assert!(backup.is_dir() && receipt.is_file());
        fs::create_dir(&live).unwrap();
        after_verified(root).unwrap();
        assert!(!backup.exists());
        // A cut after removing the directory still leaves a reclaimable receipt.
        write_whole(&receipt, id.as_bytes(), 0o600).unwrap();
        assert!(pending(root));
        after_verified(root).unwrap();
        assert!(!receipt.exists() && !pending(root));
    }

    #[test]
    fn persistence_flushes_a_nested_tree_with_links_and_reports_missing_storage() {
        let tmp = fixture();
        let path = on(tmp.path(), STAGE);
        let nested = path.join("npm/node_modules/openclaw");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("package.json"), b"{}").unwrap();
        std::os::unix::fs::symlink("missing", nested.join("unused")).unwrap();
        persist_tree(&path).unwrap();
        assert_eq!(
            persist_tree(&path.join("missing")).unwrap_err().kind(),
            ErrorKind::NotFound
        );
    }
}
