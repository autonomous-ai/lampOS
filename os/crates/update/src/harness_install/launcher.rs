//! Harness's launcher written in Harness's own pinned shape after an
//! install, while pai-tasks holds Harness's updates (#5493; docs/tasks.md,
//! "Harness held at its pinned version").
//!
//! From Harness's maintainers: self-update is read only from the process's
//! environment (`ADAPTER_UPDATE_DISABLE`), an env file only when
//! `HARNESS_ENV_FILE` is set there, and `harness logout` or `start` restarts
//! the daemon from the caller's environment. Harness's installer with
//! `--no-updates` exports the hold before the launcher's `exec` line, and
//! Harness's own updates rewrite only that line, so the preamble stays. A
//! Harness command run by hand then holds its updates too. pai-tasks writes
//! the same at its start, for lamps installed before this
//! (crates/tasks/src/hold.rs, `pin_at_start`).
//!
//! On a lamp whose updater follows the lamp-voice feed (a dev or beta lamp,
//! the canary for Harness's releases, #6300) the hold is lifted: the
//! launcher's preamble is taken out instead, as pai-tasks does at its
//! start. Which lamp that is, is decided in `pai_msgs::harness_hold`, for
//! both.
use crate::install::{HARNESS_HOME, Runner};
use pai_msgs::harness_hold::{
    DATA_DIR, HARNESS_DATA, HarnessHold, REFUSE_UPDATE, harness_hold, home_moved_line,
    with_data_line,
};
use rustix::{
    fs::{self as rfs, AtFlags, Mode, OFlags},
    io::Errno,
};
use std::{
    fs,
    io::{self, Read, Write},
    os::{
        fd::OwnedFd,
        unix::fs::{MetadataExt, PermissionsExt},
    },
    path::Path,
};

/// The variable Harness's daemon holds its updates by.
const DISABLE: &str = "ADAPTER_UPDATE_DISABLE";
/// The variable naming the one file Harness loads.
const ENV_FILE: &str = "HARNESS_ENV_FILE";
/// Harness's launcher, under Harness's home.
pub const LAUNCHER: &str = ".local/bin/harness";
/// The file pai-tasks writes the hold in, in Harness's home.
pub const HOLD_FILE: &str = "harness-hold.env";
/// The temporary file the launcher is written through, beside it.
const NEXT: &str = ".harness.lampos-pin";

/// lamp-update's own `ExecStart`, as systemd has it loaded, which names
/// the feed this lamp follows (`pai_msgs::harness_hold::feed`): one
/// `systemctl show` through `run`. `None` (the hold kept) when it fails.
pub fn own_exec_start(run: &mut Runner) -> Option<String> {
    let argv = [
        "systemctl",
        "show",
        "lamp-update.service",
        "--property=ExecStart",
        "--value",
    ]
    .map(str::to_owned);
    run(&argv).ok().filter(|text| !text.trim().is_empty())
}

/// `text`, a Harness launcher, in Harness's pinned shape: every
/// `export ADAPTER_UPDATE_DISABLE=` and `export HARNESS_ENV_FILE=` line
/// before its first `exec` line taken out, then `export
/// ADAPTER_UPDATE_DISABLE=true`, `export HARNESS_ENV_FILE=<env_file>` and
/// the line refusing `harness update` (`REFUSE_UPDATE`, #5957) put just
/// before it, that line taken out first too. The `exec` line and every
/// other line are kept as they are, so a launcher already pinned comes back
/// byte for byte. `None` when there is no `exec` line. The same text as
/// pai-tasks' own.
pub fn pinned_launcher(text: &str, env_file: &str, data: &str) -> Option<String> {
    shaped(text, Some(env_file), data)
}

/// `text`, a Harness launcher, with the hold taken out (#6300): the same
/// lines as [`pinned_launcher`] takes out, none put back. `None` when there
/// is no `exec` line. The same text as pai-tasks' own.
pub fn unpinned_launcher(text: &str, data: &str) -> Option<String> {
    shaped(text, None, data)
}

/// In both shapes, `export ADAPTER_DATA_DIR=<data>` just before the `exec`
/// line, any earlier one taken out (#7906), so every Harness command, by
/// hand too, and a daemon it starts keep Harness's home in `~/.harness`.
fn shaped(text: &str, env_file: Option<&str>, data: &str) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let exec = lines
        .iter()
        .position(|line| line.trim_start().starts_with("exec "))?;
    let mut pinned = String::with_capacity(text.len() + 96);
    for line in &lines[..exec] {
        let line_text = line.trim();
        if line_text.starts_with(&format!("export {DISABLE}="))
            || line_text.starts_with(&format!("export {ENV_FILE}="))
            || line_text.starts_with(&format!("export {DATA_DIR}="))
            || line_text == REFUSE_UPDATE
        {
            continue;
        }
        pinned.push_str(line);
    }
    if let Some(env_file) = env_file {
        pinned.push_str(&format!("export {DISABLE}=true\n"));
        pinned.push_str(&format!("export {ENV_FILE}={env_file}\n"));
        pinned.push_str(REFUSE_UPDATE);
        pinned.push('\n');
    }
    pinned.push_str(&format!("export {DATA_DIR}={data}\n"));
    for line in &lines[exec..] {
        pinned.push_str(line);
    }
    Some(pinned)
}

/// What [`pin`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Pinned {
    /// Written in the pinned shape.
    Written,
    /// Already in it: nothing written.
    Kept,
    /// No launcher there: nothing written, none made.
    Missing,
}

/// The folders between Harness's home and its launcher, and the launcher's
/// own name: [`LAUNCHER`] in parts.
const BIN: [&str; 2] = [".local", "bin"];
const NAME: &str = "harness";

/// The most of a launcher read or pinned: 64 KiB. Harness's own launcher is a
/// few hundred bytes (a shebang, maybe two exports, one `exec` line), so a
/// bigger one is not Harness's; it is left as it is, so a launcher made huge
/// cannot make root read it all into memory (a security read's P3 on #5647).
pub(crate) const MAX_LAUNCHER: u64 = 64 * 1024;

/// The launcher at `launcher` (`<home>/`[`LAUNCHER`]) written in the pinned
/// shape with `env_file`, whole: through a file beside it, with its mode
/// (executable) and owner (Harness's user, not root), then renamed over it.
/// One already pinned is not written; a missing one is not made. An error,
/// with the launcher unchanged, when it is not a plain file, has a second
/// hard link, is not owned by its bin folder's owner, is over
/// [`MAX_LAUNCHER`], has no `exec` line, or cannot be written.
///
/// This runs as root in a folder Harness's user owns, so nothing there is
/// opened through a link (the Reviewer-lead on #5624): `.local` and `bin`
/// are opened without following one, and the launcher is opened, checked
/// (fstat), read and its mode and owner taken through that one open file;
/// the temporary file is made new (`O_CREAT|O_EXCL|O_NOFOLLOW`) in that
/// folder after any name left there is unlinked, written and given its mode
/// and owner through its own open file, and renamed in the same folder.
pub fn pin(launcher: &Path, env_file: &str) -> Result<Pinned, String> {
    write_shaped(launcher, Some(env_file))
}

/// The launcher at `launcher` with the hold taken out
/// ([`unpinned_launcher`], #6300), written as [`pin`] writes it, with the
/// same checks: one with no hold is not written, a missing one not made.
pub fn unpin(launcher: &Path) -> Result<Pinned, String> {
    write_shaped(launcher, None)
}

fn write_shaped(launcher: &Path, env_file: Option<&str>) -> Result<Pinned, String> {
    let data = format!("{HARNESS_HOME}/{HARNESS_DATA}");
    rewrite(launcher, Scratch::Installer, |text| {
        shaped(text, env_file, &data)
    })
}

pub(crate) const MOVE_NEXT: &str = ".pai-migration-launcher";

pub(crate) enum Scratch<'a> {
    Installer,
    Reserve,
    Move { original: &'a str, moved: &'a str },
}

// A power cut may leave a short write, including an empty root-owned
// file before fchown. Never consume an installer scratch file on return.
impl Scratch<'_> {
    fn prepare(&self, dir: &OwnedFd) -> io::Result<&'static str> {
        if matches!(self, Self::Installer) {
            return Ok(NEXT);
        }
        let file = match rfs::openat(
            dir,
            MOVE_NEXT,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Err(Errno::NOENT) => return Ok(MOVE_NEXT),
            result => fs::File::from(result?),
        };
        let bad = || io::Error::other("unexpected launcher scratch");
        let Self::Move { original, moved } = self else {
            return Err(bad());
        };
        let meta = file.metadata()?;
        if !meta.is_file()
            || meta.nlink() != 1
            || meta.len() > MAX_LAUNCHER
            || (meta.uid() != 0 && meta.uid() != rfs::fstat(dir)?.st_uid)
        {
            return Err(bad());
        }
        let mut bytes = Vec::new();
        file.take(MAX_LAUNCHER + 1).read_to_end(&mut bytes)?;
        if !original.as_bytes().starts_with(&bytes) && !moved.as_bytes().starts_with(&bytes) {
            return Err(bad());
        }
        rfs::unlinkat(dir, MOVE_NEXT, AtFlags::empty())?;
        rfs::fsync(dir)?;
        Ok(MOVE_NEXT)
    }
}

/// Reuse the bounded, descriptor-relative launcher writer for a fenced home move.
pub(crate) fn rewrite(
    launcher: &Path,
    scratch: Scratch<'_>,
    shape: impl FnOnce(&str) -> Option<String>,
) -> Result<Pinned, String> {
    let said = |error: &dyn std::fmt::Display| format!("{}: {error}", launcher.display());
    let home = launcher
        .ancestors()
        .nth(3)
        .filter(|_| launcher.ends_with(LAUNCHER))
        .ok_or_else(|| said(&format!("not at <home>/{LAUNCHER}")))?;
    let dir = match bin_folder(home) {
        Ok(dir) => dir,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Pinned::Missing),
        Err(error) => return Err(said(&error)),
    };
    let next = scratch.prepare(&dir).map_err(|error| said(&error))?;
    let file = match rfs::openat(
        &dir,
        NAME,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fs::File::from(fd),
        Err(Errno::NOENT) => return Ok(Pinned::Missing),
        Err(Errno::LOOP) => {
            return Err(said(
                &"a link, left as it is (its target not read or written)",
            ));
        }
        Err(error) => return Err(said(&io::Error::from(error))),
    };
    let metadata = file.metadata().map_err(|error| said(&error))?;
    if !metadata.is_file() {
        return Err(said(&"not a plain file"));
    }
    let bin_uid = rfs::fstat(&dir)
        .map_err(|error| said(&io::Error::from(error)))?
        .st_uid;
    if let Some(why) = refused(metadata.nlink(), metadata.uid(), bin_uid) {
        return Err(said(&why));
    }
    if let Some(why) = too_big(metadata.len()) {
        return Err(said(&why));
    }
    // Bounded again while reading, for a launcher that grew after the fstat.
    let mut text = String::new();
    let read = (&file)
        .take(MAX_LAUNCHER + 1)
        .read_to_string(&mut text)
        .map_err(|error| said(&error))?;
    if let Some(why) = too_big(read as u64) {
        return Err(said(&why));
    }
    drop(file);
    let pinned = shape(&text).ok_or_else(|| said(&"no exec line"))?;
    if let Some(why) = too_big(pinned.len() as u64) {
        return Err(said(&why));
    }
    if pinned == text {
        return Ok(Pinned::Kept);
    }
    let written = write_next(&dir, next, pinned.as_bytes(), &metadata)
        .and_then(|()| rfs::renameat(&dir, next, &dir, NAME).map_err(io::Error::from));
    if let Err(error) = written {
        if next == NEXT {
            let _ = rfs::unlinkat(&dir, NEXT, AtFlags::empty());
        }
        return Err(said(&error));
    }
    rfs::fsync(&dir).map_err(|error| said(&error))?;
    Ok(Pinned::Written)
}

/// Why a plain-file launcher is not pinned (two security reads' P3 on
/// #5624): a second hard link (another name for the same file, which the
/// rename would part from it) or an owner other than its bin folder's
/// (Harness's user). `None` when it may be pinned.
pub(crate) fn refused(nlink: u64, uid: u32, bin_uid: u32) -> Option<String> {
    if nlink != 1 {
        return Some(format!("hard-linked ({nlink} names), left as it is"));
    }
    (uid != bin_uid)
        .then(|| format!("owned by uid {uid}, not the bin folder's owner {bin_uid}, left as it is"))
}

/// Why a launcher of `bytes` is not read or pinned: over [`MAX_LAUNCHER`].
fn too_big(bytes: u64) -> Option<String> {
    (bytes > MAX_LAUNCHER).then(|| format!("{bytes} bytes, over the 64 KiB cap, left as it is"))
}

/// `<home>/.local/bin`, opened as a folder, neither `.local` nor `bin`
/// through a link. `home` itself is root's path to Harness's home.
fn bin_folder(home: &Path) -> io::Result<OwnedFd> {
    let mut dir = rfs::open(
        home,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    for part in BIN {
        dir = rfs::openat(
            &dir,
            part,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|error| match error {
            Errno::LOOP | Errno::NOTDIR => {
                io::Error::other(format!("{part} is not a plain folder (a link?)"))
            }
            error => io::Error::from(error),
        })?;
    }
    Ok(dir)
}

/// Write the staged launcher with the live owner and executable mode.
fn write_next(dir: &OwnedFd, name: &str, bytes: &[u8], was: &fs::Metadata) -> io::Result<()> {
    let mut mode = was.mode() & 0o7777;
    if mode & 0o100 == 0 {
        mode = 0o755;
    }
    write_new(dir, name, bytes, was, mode)
}

/// Create exclusively. Migration reserves its own name before writing.
fn write_new(
    dir: &OwnedFd,
    name: &str,
    bytes: &[u8],
    was: &fs::Metadata,
    mode: u32,
) -> io::Result<()> {
    if name != MOVE_NEXT {
        match rfs::unlinkat(dir, name, AtFlags::empty()) {
            Ok(()) | Err(Errno::NOENT) => {}
            Err(error) => return Err(error.into()),
        }
    }
    let fd = rfs::openat(
        dir,
        name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )?;
    let mut file = fs::File::from(fd);
    file.write_all(bytes)?;
    let now = file.metadata()?;
    if (now.uid(), now.gid()) != (was.uid(), was.gid()) {
        std::os::unix::fs::fchown(&file, Some(was.uid()), Some(was.gid()))?;
    }
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    file.sync_all()
}

/// The temporary file `harness-hold.env` is written through, beside it.
const HOLD_NEXT: &str = ".harness-hold.lampos-update";

/// What [`data_line_in_hold_file`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum HoldFile {
    /// The line added or set: the file written.
    Written,
    /// The line already there, last: nothing written.
    Kept,
    /// No file there: nothing written, none made.
    Missing,
}

/// `ADAPTER_DATA_DIR=<HARNESS_HOME>/.harness/cli/data` ensured in the
/// `harness-hold.env` pai-tasks wrote in `home` (#7906), every other line
/// kept, with pai-tasks' own line (`pai_msgs::harness_hold::with_data_line`),
/// so a daemon started from that file before the new pai-tasks writes it
/// again (a reboot right after an install of Harness 0.6.72) still skips
/// the move of `~/.harness`. A missing file is not made: pai-tasks writes
/// it whole at its start. Root writing in a folder Harness's user owns, it
/// is done as [`pin`] writes the launcher: nothing opened through a link,
/// a plain file of one name owned by the folder's owner and under
/// [`MAX_LAUNCHER`], written new beside it with its owner and mode (0600)
/// and renamed over it.
pub fn data_line_in_hold_file(home: &Path) -> Result<HoldFile, String> {
    let at = home.join(HOLD_FILE);
    let said = |error: &dyn std::fmt::Display| format!("{}: {error}", at.display());
    let dir = rfs::open(
        home,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|error| said(&io::Error::from(error)))?;
    let file = match rfs::openat(
        &dir,
        HOLD_FILE,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fs::File::from(fd),
        Err(Errno::NOENT) => return Ok(HoldFile::Missing),
        Err(Errno::LOOP) => return Err(said(&"a link, left as it is")),
        Err(error) => return Err(said(&io::Error::from(error))),
    };
    let metadata = file.metadata().map_err(|error| said(&error))?;
    if !metadata.is_file() {
        return Err(said(&"not a plain file"));
    }
    let home_uid = rfs::fstat(&dir)
        .map_err(|error| said(&io::Error::from(error)))?
        .st_uid;
    if let Some(why) = refused(metadata.nlink(), metadata.uid(), home_uid) {
        return Err(said(&why));
    }
    let mut text = String::new();
    let read = (&file)
        .take(MAX_LAUNCHER + 1)
        .read_to_string(&mut text)
        .map_err(|error| said(&error))?;
    if let Some(why) = too_big(read as u64) {
        return Err(said(&why));
    }
    drop(file);
    let data = format!("{HARNESS_HOME}/{HARNESS_DATA}");
    let next = with_data_line(&text, &data);
    if next == text {
        return Ok(HoldFile::Kept);
    }
    let written = write_new(&dir, HOLD_NEXT, next.as_bytes(), &metadata, 0o600)
        .and_then(|()| rfs::renameat(&dir, HOLD_NEXT, &dir, HOLD_FILE).map_err(io::Error::from));
    if let Err(error) = written {
        let _ = rfs::unlinkat(&dir, HOLD_NEXT, AtFlags::empty());
        return Err(said(&error));
    }
    Ok(HoldFile::Written)
}

/// After an install: Harness's launcher under `root` pinned to
/// `<HARNESS_HOME>/harness-hold.env`, and one line said; on the canary
/// (lamp-update follows the lamp-voice feed, #6300), the hold taken out of
/// it instead.
pub fn after_install(root: &Path, run: &mut Runner, say: &mut dyn FnMut(&str)) {
    // Harness's home moved to the XDG folders after all (#7906): one fixed
    // line; nothing is moved back.
    if let Some(line) = home_moved_line(&root.join(HARNESS_HOME.trim_start_matches('/'))) {
        say(&line);
    }
    // Harness's data folder in the env file pai-tasks wrote (#7906), held
    // or not, so a daemon started from it before pai-tasks starts again
    // keeps Harness's home in `~/.harness`.
    let home = root.join(HARNESS_HOME.trim_start_matches('/'));
    match data_line_in_hold_file(&home) {
        Ok(HoldFile::Written) => say(&format!(
            "{DATA_DIR} set in {HARNESS_HOME}/{HOLD_FILE} (Harness's home kept in ~/.harness)"
        )),
        Ok(HoldFile::Kept | HoldFile::Missing) => {}
        Err(why) => say(&format!("{DATA_DIR} not set in {HOLD_FILE}: {why}")),
    }
    let launcher = home.join(LAUNCHER);
    let hold = harness_hold(own_exec_start(run).as_deref());
    if hold == HarnessHold::Lifted {
        match unpin(&launcher) {
            Ok(Pinned::Written) => say(
                "Harness's launcher unpinned: this lamp follows the lamp-voice feed, the canary for Harness's releases (#6300)",
            ),
            Ok(Pinned::Kept) => say(
                "Harness's launcher not pinned: this lamp follows the lamp-voice feed, the canary for Harness's releases (#6300)",
            ),
            Ok(Pinned::Missing) => say(&format!(
                "no Harness launcher at {HARNESS_HOME}/{LAUNCHER}: left alone"
            )),
            Err(why) => say(&format!("Harness's launcher not unpinned: {why}")),
        }
        return;
    }
    let env_file = format!("{HARNESS_HOME}/{HOLD_FILE}");
    match pin(&launcher, &env_file) {
        Ok(Pinned::Written) => say(&format!(
            "Harness's launcher pinned ({DISABLE}=true and {ENV_FILE}={env_file} exported before its exec line)"
        )),
        Ok(Pinned::Kept) => say("Harness's launcher already pinned"),
        Ok(Pinned::Missing) => say(&format!(
            "no Harness launcher at {HARNESS_HOME}/{LAUNCHER}: left alone"
        )),
        Err(why) => say(&format!("Harness's launcher not pinned: {why}")),
    }
}
