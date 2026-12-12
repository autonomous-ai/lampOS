//! The product's skill folders, as a build carries them (docs/updates.md,
//! "The product's skills"). A round places them, so a lamp gets each
//! build's own and not only those of the updater install left (#2014's P2).
//!
//! `lamp-update manifest` writes every file of each
//! [`PRODUCT_SKILLS`](crate::install::PRODUCT_SKILLS) folder of
//! `lampOS/skills/` but its `tests/` into one file, [`BUNDLE`], listed in
//! the manifest's `files` with its SHA-256 and size as a binary is, so it
//! is signed with the manifest. An updater from before this file fetches
//! only its parts' binaries and passes it over: no field is added to the
//! manifest, which an older updater would refuse whole.
//!
//! Each file is one of three, as #1913 decides: the build's before (its
//! SHA-256 in the state's `settings`, as install or the last round wrote
//! it), the build's now (the bundle), and the lamp's now (the file). A
//! product skill's files are the build's, not the person's (the first
//! builder on #1722, 21 Oct 16:2x): one not already the build's now is
//! written, and one the lamp changed or removed is put back, and said. What
//! is the person's lies outside these folders and is never read or written:
//! the skills turned off (`/var/lib/lampos-skills-state/off`) and a skill's
//! state there, and a folder the bundle does not name (a skill the person
//! installed). The one exception is the core skills turned on on the lamp,
//! kept beside `off` in [`ON`] and written turned on ([`keep_turned_on`]).
use crate::{
    manifest,
    records::{SkillBack, write_whole},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

/// The bundle's name among a build's files.
pub const BUNDLE: &str = "lamp-product-skills";
/// Its format: what this program reads.
pub const FORMAT: &str = "lampos-skills/1";
/// The folder install writes the product skills into, and the only one a
/// round places them in: a lamp-skills unit with another `--dir` (a lamp's
/// own, as lamp-4ace's) is not install's, and is left alone.
pub const FOLDER: &str = "/var/lib/lampOS/skills";
/// The largest bundle read: today's six skills are about 30 KB.
pub const MOST_BYTES: u64 = 1024 * 1024;
/// At most this many files in one bundle.
pub const MOST_FILES: usize = 256;

/// One file of a product skill: its path under [`FOLDER`]
/// (`welcome-back/lights/warm_glow.toml`), and its text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillFile {
    pub path: String,
    pub text: String,
}

/// The product skills of a build.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub format: String,
    /// The skills it carries, by name: a folder of each.
    pub skills: Vec<String>,
    pub files: Vec<SkillFile>,
}

fn invalid(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

/// A skill's name as a folder: lowercase letters, digits and `-`.
fn is_skill_name(name: &str) -> bool {
    manifest::is_token(name)
}

/// A file's path in a skill: plain parts, none hidden, none a test's.
fn is_skill_path(path: &str) -> bool {
    let mut parts = path.split('/');
    let Some(skill) = parts.next() else {
        return false;
    };
    let rest: Vec<&str> = parts.collect();
    path.len() < 256
        && is_skill_name(skill)
        && !rest.is_empty()
        && rest.first() != Some(&"tests")
        && rest.iter().all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        })
}

/// A core pilot's variant beside its `skill.toml`
/// (`lamp_skills::core_agent::OVERLAY`), and its brief
/// (`lamp_skills::core_agent::RUN`), which install's settings carry.
const CORE_VARIANT: &str = "agent.toml";
const CORE_BRIEF: &str = "scripts/agent.py";

/// The bundle of these skills of `skills` (`lampOS/skills`): every file of
/// each folder but its `tests/` and hidden files, sorted. Each must be text.
/// A skill of `install::PRODUCT_SKILLS_OFF` gets `install::OFF_LINE` above
/// its `skill.toml`, as install writes it.
pub fn make(skills: &Path, names: &[&str]) -> io::Result<Bundle> {
    fn walk(folder: &Path, under: &str, files: &mut Vec<SkillFile>) -> io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{under}/{name}");
            if name.starts_with('.') {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if !under.contains('/') && name == "tests" {
                    continue;
                }
                walk(&entry.path(), &path, files)?;
            } else if kind.is_file() {
                if !is_skill_path(&path) {
                    return Err(invalid(format!("{path} is not a plain path in a skill")));
                }
                let text = String::from_utf8(fs::read(entry.path())?)
                    .map_err(|_| invalid(format!("{path} is not text")))?;
                files.push(SkillFile { path, text });
            } else {
                return Err(invalid(format!("{path} is neither a file nor a folder")));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    for name in names {
        if !is_skill_name(name) {
            return Err(invalid(format!("{name:?} is not a skill's name")));
        }
        let folder = skills.join(name);
        if !folder.join("skill.toml").is_file() {
            return Err(invalid(format!("{} has no skill.toml", folder.display())));
        }
        walk(&folder, name, &mut files)?;
        // A core pilot's brief beside its variant, as install writes it
        // (`install::core_brief!`, lamp-skills' own copy): never a file of
        // the repository's skill folder (the SDK's check, #7862).
        let brief = format!("{FOLDER}/{name}/{CORE_BRIEF}");
        if folder.join(CORE_VARIANT).is_file()
            && let Some((_, text)) = crate::install::SETTINGS
                .iter()
                .find(|(path, _)| *path == brief)
        {
            files.push(SkillFile {
                path: format!("{name}/{CORE_BRIEF}"),
                text: (*text).to_owned(),
            });
        }
        // Installed disabled, as install writes it (install::OFF_LINE).
        if crate::install::PRODUCT_SKILLS_OFF
            .iter()
            .any(|(off, _)| off == name)
        {
            let toml = format!("{name}/skill.toml");
            for file in files.iter_mut().filter(|file| file.path == toml) {
                file.text.insert_str(0, crate::install::OFF_LINE);
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut skills: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    skills.sort();
    let bundle = Bundle {
        format: FORMAT.to_owned(),
        skills,
        files,
    };
    check(&bundle).map_err(invalid)?;
    Ok(bundle)
}

/// The bundle's bytes, as published.
pub fn bytes(bundle: &Bundle) -> io::Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(bundle).map_err(io::Error::other)?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MOST_BYTES {
        return Err(invalid(format!(
            "the product skills are {} bytes, and at most {MOST_BYTES}",
            bytes.len()
        )));
    }
    Ok(bytes)
}

/// A bundle from its bytes, checked: its format, every path plain and in a
/// skill it names, nothing twice, every skill with its skill.toml.
pub fn parse(bytes: &[u8]) -> Result<Bundle, String> {
    if bytes.len() as u64 > MOST_BYTES {
        return Err(format!("{BUNDLE} is too large"));
    }
    let bundle: Bundle = serde_json::from_slice(bytes)
        .map_err(|error| format!("{BUNDLE} cannot be read: {error}"))?;
    check(&bundle)?;
    Ok(bundle)
}

fn check(bundle: &Bundle) -> Result<(), String> {
    if bundle.format != FORMAT {
        return Err(format!("{BUNDLE} is {:?}, not {FORMAT}", bundle.format));
    }
    if bundle.files.len() > MOST_FILES {
        return Err(format!("{BUNDLE} has more than {MOST_FILES} files"));
    }
    let skills: BTreeSet<&str> = bundle.skills.iter().map(String::as_str).collect();
    if skills.len() != bundle.skills.len() || !skills.iter().all(|name| is_skill_name(name)) {
        return Err(format!("{BUNDLE}'s skills are not plain names, once each"));
    }
    let mut paths = BTreeSet::new();
    for file in &bundle.files {
        let skill = file.path.split('/').next().unwrap_or_default();
        if !is_skill_path(&file.path) || !skills.contains(skill) {
            return Err(format!(
                "{:?} is not a path in a skill {BUNDLE} carries",
                file.path
            ));
        }
        if !paths.insert(file.path.as_str()) {
            return Err(format!("{} is in {BUNDLE} twice", file.path));
        }
    }
    for skill in &skills {
        if !paths.contains(format!("{skill}/skill.toml").as_str()) {
            return Err(format!("{BUNDLE} carries {skill} without its skill.toml"));
        }
    }
    Ok(())
}

/// What a file of the bundle needs on this lamp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Written: the lamp has the build's before, or never had it.
    Write,
    /// Written over what the lamp did to it, with what that was.
    PutBack(&'static str),
    /// Already the build's now: only recorded.
    Record,
}

impl Act {
    /// Whether the file is written.
    pub fn writes(&self) -> bool {
        matches!(self, Act::Write | Act::PutBack(_))
    }
}

/// One file, where it goes on the lamp (`/var/lib/lampOS/skills/…`), and
/// what it needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub path: String,
    pub text: String,
    pub sha256: String,
    pub act: Act,
}

fn on_root(root: &Path, path: &str) -> PathBuf {
    root.join(path.trim_start_matches('/'))
}

/// What [`now_sha`] gives a file that can't be one of the build's: never a
/// sha, so it is "changed on this lamp" and put back by the safe writer.
const NOT_A_FILE_OF_ITS_OWN: &str = "not a regular file within its bound";

/// The sha of the file at `path` as the lamp has it now, `None` when it
/// isn't there. A link is followed: what it points at is content that
/// differs, never an error. It is opened without waiting on what is there,
/// and only a regular file of at most [`FILE_MOST`] is read (by `fstat` on
/// the file opened); anything else (a FIFO, a folder, a device, one over the
/// bound, one that can't be opened) is [`NOT_A_FILE_OF_ITS_OWN`], so its
/// step puts the build's file back.
fn now_sha(root: &Path, path: &str) -> io::Result<Option<String>> {
    use std::io::Read;
    let flags =
        rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::CLOEXEC;
    let file = match rustix::fs::open(on_root(root, path), flags, rustix::fs::Mode::empty()) {
        Ok(file) => fs::File::from(file),
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(_) => return Ok(Some(NOT_A_FILE_OF_ITS_OWN.to_owned())),
    };
    if !file.metadata().is_ok_and(|meta| meta.file_type().is_file()) {
        return Ok(Some(NOT_A_FILE_OF_ITS_OWN.to_owned()));
    }
    let mut bytes = Vec::new();
    match file.take(FILE_MOST + 1).read_to_end(&mut bytes) {
        Ok(_) if bytes.len() as u64 <= FILE_MOST => Ok(Some(manifest::sha256_hex(&bytes))),
        _ => Ok(Some(NOT_A_FILE_OF_ITS_OWN.to_owned())),
    }
}

/// What each file of the bundle needs, from the three: the build's before
/// (`recorded`, or `writing` for one install was about to write), the
/// build's now, and the lamp's now. Nothing to do is left out.
pub fn plan(
    root: &Path,
    bundle: &Bundle,
    recorded: &BTreeMap<String, String>,
    writing: &BTreeMap<String, String>,
) -> io::Result<Vec<Step>> {
    let mut steps = Vec::new();
    for file in &bundle.files {
        let path = format!("{FOLDER}/{}", file.path);
        let new = manifest::sha256_hex(file.text.as_bytes());
        let builds =
            |sha: &String| recorded.get(&path) == Some(sha) || writing.get(&path) == Some(sha);
        let act = match now_sha(root, &path)? {
            Some(now) if now == new => (recorded.get(&path) != Some(&new)).then_some(Act::Record),
            Some(now) if builds(&now) => Some(Act::Write),
            Some(_) => Some(Act::PutBack("changed on this lamp")),
            None if recorded.contains_key(&path) => Some(Act::PutBack("removed on this lamp")),
            None => Some(Act::Write),
        };
        if let Some(act) = act {
            steps.push(Step {
                path,
                text: file.text.clone(),
                sha256: new,
                act,
            });
        }
    }
    Ok(steps)
}

/// The most a product skill's file, or [`ON`], is read to: the whole
/// bundle's bound, which no one file of it passes.
const FILE_MOST: u64 = MOST_BYTES;

/// The file's bytes, as one regular file of at most [`FILE_MOST`]
/// (`regular_file`): never through a link (a link is ELOOP, as before) and
/// never waiting on what is there.
fn read_no_link(path: &Path) -> io::Result<Vec<u8>> {
    crate::regular_file::read(path, FILE_MOST)
}

/// The core skills turned on on this lamp, beside lamp-skills' `off` in its
/// `--state-dir`: one name a line, written whole (`write_whole`, 0644) and
/// read never through a link. A lamp without it has none: an updater from
/// before it never reads it, and one after reads its absence as empty.
pub const ON: &str = "/var/lib/lampos-skills-state/on";

/// Whether a `skill.toml` turns its skill on: its top-level `enabled`, true
/// when it has none (lamp-skills' default).
fn says_on(toml: &str) -> bool {
    for line in toml.lines().map(str::trim) {
        if line.starts_with('[') {
            break;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == "enabled"
        {
            return value.split('#').next().unwrap_or_default().trim() != "false";
        }
    }
    true
}

/// A core skill's `skill.toml` as the build ships it, turned on: install's
/// [`OFF_LINE`](crate::install::OFF_LINE) taken off, and a top-level
/// `enabled = false` (the folder's own default) made `true`.
pub fn turned_on(toml: &str) -> String {
    let toml = toml.strip_prefix(crate::install::OFF_LINE).unwrap_or(toml);
    let mut tables = false;
    let mut out = String::with_capacity(toml.len());
    for line in toml.split_inclusive('\n') {
        tables |= line.trim_start().starts_with('[');
        if !tables
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "enabled"
            && value.trim() == "false"
        {
            out.push_str(&line.replacen("false", "true", 1));
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The build's core skill files (`files`: each one's path on the lamp and
/// the build's text) with each core skill turned on on this lamp kept on
/// (the first builder on #2585, 22:24): an update changes what the build
/// ships, not what was chosen on the lamp. A `skill.toml` the build ships
/// off becomes [`turned_on`] when [`ON`] names its skill, or when the lamp's
/// own file turns it on and is not the build's before (`recorded`, or
/// `writing`). A file a build wrote on (a build before shipped the skill
/// on) is the build's, not a choice, and goes off. One the lamp turned off
/// again (changed, and off) leaves [`ON`]. A name in [`ON`] the build no
/// longer carries is dropped, and said once. With `keep`, [`ON`] is
/// written when this changes it (lamp-skills' state folder must be there);
/// without, nothing is (`--apply off`).
pub fn keep_turned_on<'a>(
    root: &Path,
    files: impl IntoIterator<Item = (&'a str, &'a mut String)>,
    recorded: &BTreeMap<String, String>,
    writing: &BTreeMap<String, String>,
    keep: bool,
    say: &mut dyn FnMut(&str),
) -> io::Result<()> {
    let file = on_root(root, ON);
    let was: BTreeSet<String> = match read_no_link(&file) {
        Ok(bytes) => String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::trim)
            .filter(|name| is_skill_name(name))
            .map(str::to_owned)
            .collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeSet::new(),
        Err(error) => return Err(io::Error::new(error.kind(), format!("{ON}: {error}"))),
    };
    let mut on = was.clone();
    let mut carried = BTreeSet::new();
    let mut tomls = Vec::new();
    for (path, text) in files {
        let Some(name) = path
            .strip_prefix(FOLDER)
            .and_then(|rest| rest.strip_prefix('/'))
            .and_then(|rest| rest.strip_suffix("/skill.toml"))
        else {
            continue;
        };
        carried.insert(name.to_owned());
        if says_on(text) {
            continue;
        }
        let now = match read_no_link(&on_root(root, path)) {
            Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            // Not there, a link, or anything but a regular file of its bound
            // (a FIFO, a folder, one too large): no turn-on of the person's to
            // carry, as [`now_sha`] reads it as changed (Reviewer 1's P3 on
            // #10373).
            Err(error)
                if error.kind() == io::ErrorKind::NotFound
                    || error.kind() == io::ErrorKind::InvalidData
                    || error.kind() == io::ErrorKind::FileTooLarge
                    || error.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error()) =>
            {
                None
            }
            Err(error) => return Err(io::Error::new(error.kind(), format!("{path}: {error}"))),
        };
        if let Some(now) = now {
            let sha = manifest::sha256_hex(now.as_bytes());
            let builds = recorded.get(path) == Some(&sha) || writing.get(path) == Some(&sha);
            // A file a build wrote on is the build's, never a choice, even
            // when it is this build turned on (a build before shipped it
            // on): a person's turn-on is [`ON`]'s, or a file not the build's.
            if says_on(&now) && !builds {
                on.insert(name.to_owned());
            } else if !says_on(&now) && !builds {
                on.remove(name);
            }
        }
        tomls.push((name.to_owned(), text));
    }
    for (name, text) in tomls {
        if on.contains(&name) {
            *text = turned_on(text);
        }
    }
    for gone in was.difference(&carried) {
        say(&format!(
            "{gone} is no longer a core skill of this build: its turn-on in {ON} is dropped"
        ));
        on.remove(gone);
    }
    if keep && on != was {
        let lines: String = on.iter().map(|name| format!("{name}\n")).collect();
        if let Err(error) = write_whole(&file, lines.as_bytes(), 0o644) {
            say(&format!(
                "{ON} cannot be written ({error}): the core skills turned on are kept on this time only"
            ));
        }
    }
    Ok(())
}

/// Whether a plan writes anything.
pub fn writes(steps: &[Step]) -> bool {
    steps.iter().any(|step| step.act.writes())
}

/// What each file to be written is before it is: its text (or none, not
/// there), what is to be written, and the folders to be made for it, the
/// deepest first. Read just before the write, and kept in the journal
/// first, so a put-back restores it.
pub fn backs(root: &Path, steps: &[Step]) -> io::Result<Vec<SkillBack>> {
    let mut made_already = BTreeSet::new();
    let mut backs = Vec::new();
    for step in steps.iter().filter(|step| step.act.writes()) {
        let before = match read_no_link(&on_root(root, &step.path)) {
            Ok(bytes) => Some(String::from_utf8(bytes).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} is not text", step.path),
                )
            })?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            // A link where a file was: changed, with nothing of it to keep,
            // so no text behind it reaches the journal (the reviewer on
            // #2585).
            Err(error) if error.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error()) => {
                None
            }
            // Not a regular file (a FIFO, a folder, a device): changed, with
            // nothing of it to keep, as a link (Reviewer 1's P3 on #10373).
            // A regular file over the bound is still an error that stops the
            // round: it is the person's, and it couldn't be kept to put back.
            Err(error) if error.kind() == io::ErrorKind::InvalidData => None,
            Err(error) => {
                return Err(io::Error::new(
                    error.kind(),
                    format!("{}: {error}", step.path),
                ));
            }
        };
        let mut made = Vec::new();
        let mut folder = Path::new(&step.path).parent();
        while let Some(at) = folder {
            let text = at.display().to_string();
            if text.len() <= FOLDER.len() || on_root(root, &text).exists() {
                break;
            }
            if made_already.insert(text.clone()) {
                made.push(text);
            }
            folder = at.parent();
        }
        backs.push(SkillBack {
            path: step.path.clone(),
            before,
            wrote: step.sha256.clone(),
            made,
        });
    }
    Ok(backs)
}

/// Each file written whole, 0644, its folders made 0755, as install writes
/// them. A file that cannot be written stops the rest.
pub fn write(root: &Path, steps: &[Step]) -> Result<Vec<String>, String> {
    let mut wrote = Vec::new();
    for step in steps.iter().filter(|step| step.act.writes()) {
        let at = on_root(root, &step.path);
        let failed = |error: io::Error| format!("{}: {error}", step.path);
        if let Some(parent) = at.parent() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o755)
                .create(parent)
                .map_err(failed)?;
        }
        write_whole(&at, step.text.as_bytes(), 0o644).map_err(failed)?;
        wrote.push(step.path.clone());
    }
    Ok(wrote)
}

/// Each file a round wrote put back as it was, the last first: its text,
/// or gone, and the folders made for it removed if still empty. One the
/// lamp changed again since (no longer what was written) is left, and
/// said. Every file is tried, whatever happens to one.
pub fn restore(root: &Path, backs: &[SkillBack], say: &mut dyn FnMut(&str)) -> Result<(), String> {
    let mut troubles = Vec::new();
    for back in backs.iter().rev() {
        let at = on_root(root, &back.path);
        match now_sha(root, &back.path) {
            Ok(Some(now)) if now == back.wrote => {}
            // Never written (the switch stopped before it), or already
            // put back.
            Ok(None) if back.before.is_none() => {}
            Ok(Some(now))
                if back
                    .before
                    .as_ref()
                    .is_some_and(|text| manifest::sha256_hex(text.as_bytes()) == now) =>
            {
                continue;
            }
            Ok(_) => {
                say(&format!(
                    "kept {}: changed on this lamp since the round wrote it",
                    back.path
                ));
                continue;
            }
            Err(error) => {
                troubles.push(error.to_string());
                continue;
            }
        }
        let result = match &back.before {
            Some(text) => write_whole(&at, text.as_bytes(), 0o644),
            None => match fs::remove_file(&at) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        };
        if let Err(error) = result {
            troubles.push(format!("{} cannot be put back: {error}", back.path));
            continue;
        }
        for folder in &back.made {
            // Only if empty: a folder something else has put a file in
            // since is left.
            let _ = fs::remove_dir(on_root(root, folder));
        }
    }
    if troubles.is_empty() {
        Ok(())
    } else {
        Err(troubles.join("; "))
    }
}

/// `folder` copied into `into` (made afresh), with the plan's writes: the
/// folder as the round would leave it, for the guard to judge before
/// anything of the lamp's is written. Links are copied as links.
pub fn stage(root: &Path, folder: &str, steps: &[Step], into: &Path) -> io::Result<()> {
    fn copy(from: &Path, to: &Path) -> io::Result<()> {
        fs::DirBuilder::new().mode(0o755).create(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let target = to.join(entry.file_name());
            if kind.is_dir() {
                copy(&entry.path(), &target)?;
            } else if kind.is_symlink() {
                std::os::unix::fs::symlink(fs::read_link(entry.path())?, &target)?;
            } else if kind.is_file() {
                fs::copy(entry.path(), &target)?;
            }
        }
        Ok(())
    }
    if fs::symlink_metadata(into).is_ok() {
        fs::remove_dir_all(into)?;
    }
    let from = on_root(root, folder);
    if from.is_dir() {
        copy(&from, into)?;
    } else {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o755)
            .create(into)?;
    }
    for step in steps.iter().filter(|step| step.act.writes()) {
        let rest = step
            .path
            .strip_prefix(folder)
            .unwrap_or(&step.path)
            .trim_start_matches('/');
        let at = into.join(rest);
        if let Some(parent) = at.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(at, &step.text)?;
    }
    Ok(())
}

/// Whether `folder` can be written by this program: a file made and removed
/// in it. A round run under a unit from before #2014's P2 cannot
/// (`ProtectSystem=strict` without the skills folder in `ReadWritePaths`).
pub fn writable(root: &Path, folder: &str) -> io::Result<()> {
    let at = on_root(root, folder);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o755)
        .create(&at)?;
    let probe = at.join(".lamp-update-probe");
    fs::write(&probe, b"")?;
    fs::remove_file(&probe)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle(files: &[(&str, &str)]) -> Bundle {
        let mut skills: Vec<String> = files
            .iter()
            .map(|(path, _)| path.split('/').next().unwrap().to_owned())
            .collect();
        skills.dedup();
        Bundle {
            format: FORMAT.into(),
            skills,
            files: files
                .iter()
                .map(|(path, text)| SkillFile {
                    path: (*path).into(),
                    text: (*text).into(),
                })
                .collect(),
        }
    }

    #[test]
    fn only_plain_paths_in_the_skills_it_names_are_taken() {
        let good = bundle(&[("dance/skill.toml", "a"), ("dance/lights/x.toml", "b")]);
        assert!(parse(&bytes(&good).unwrap()).is_ok());
        for wrong in [
            bundle(&[("dance/skill.toml", "a"), ("dance/../x", "b")]),
            bundle(&[("dance/skill.toml", "a"), ("dance/.hidden", "b")]),
            bundle(&[("dance/skill.toml", "a"), ("dance/tests/t.toml", "b")]),
            bundle(&[("dance/skill.toml", "a"), ("dance/skill.toml", "b")]),
            bundle(&[("Dance/skill.toml", "a")]),
            bundle(&[("dance/SKILL.md", "a")]),
        ] {
            assert!(parse(&bytes(&wrong).unwrap()).is_err(), "{wrong:?}");
        }
        let mut other = good.clone();
        other.files[0].path = "reminders/skill.toml".into();
        assert!(parse(&bytes(&other).unwrap()).is_err());
        other = good;
        other.format = "lampos-skills/2".into();
        assert!(parse(&bytes(&other).unwrap()).is_err());
    }

    #[test]
    fn each_file_is_one_of_three() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let put = |path: &str, text: &str| {
            let at = on_root(root, path);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, text).unwrap();
        };
        let sha = |text: &str| manifest::sha256_hex(text.as_bytes());
        let p = |rest: &str| format!("{FOLDER}/{rest}");
        put(&p("a/skill.toml"), "old");
        put(&p("b/skill.toml"), "mine");
        put(&p("c/skill.toml"), "new");
        put(&p("e/skill.toml"), "old");
        let recorded = BTreeMap::from([
            (p("a/skill.toml"), sha("old")),
            (p("b/skill.toml"), sha("old")),
            (p("d/skill.toml"), sha("old")),
        ]);
        let writing = BTreeMap::from([(p("e/skill.toml"), sha("old"))]);
        let new = bundle(&[
            ("a/skill.toml", "new"),
            ("b/skill.toml", "new"),
            ("c/skill.toml", "new"),
            ("d/skill.toml", "new"),
            ("e/skill.toml", "new"),
            ("f/skill.toml", "new"),
        ]);
        let acts: Vec<(String, Act)> = plan(root, &new, &recorded, &writing)
            .unwrap()
            .into_iter()
            .map(|step| (step.path, step.act))
            .collect();
        assert_eq!(
            acts,
            [
                (p("a/skill.toml"), Act::Write),
                (p("b/skill.toml"), Act::PutBack("changed on this lamp")),
                (p("c/skill.toml"), Act::Record),
                (p("d/skill.toml"), Act::PutBack("removed on this lamp")),
                (p("e/skill.toml"), Act::Write),
                (p("f/skill.toml"), Act::Write),
            ]
        );
    }

    #[test]
    fn what_is_written_is_put_back_and_a_file_changed_since_is_left() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let at = |rest: &str| on_root(root, &format!("{FOLDER}/{rest}"));
        fs::create_dir_all(at("a")).unwrap();
        fs::write(at("a/skill.toml"), "old").unwrap();
        fs::write(at("a/SKILL.md"), "old").unwrap();
        let new = bundle(&[
            ("a/skill.toml", "new"),
            ("a/SKILL.md", "new"),
            ("f/lights/x.toml", "new"),
            ("f/skill.toml", "new"),
        ]);
        let recorded = BTreeMap::from([
            (
                format!("{FOLDER}/a/skill.toml"),
                manifest::sha256_hex(b"old"),
            ),
            (format!("{FOLDER}/a/SKILL.md"), manifest::sha256_hex(b"old")),
        ]);
        let steps = plan(root, &new, &recorded, &BTreeMap::new()).unwrap();
        let backs = backs(root, &steps).unwrap();
        write(root, &steps).unwrap();
        assert_eq!(fs::read_to_string(at("f/lights/x.toml")).unwrap(), "new");
        // The lamp changes one file after the round wrote it.
        fs::write(at("a/SKILL.md"), "the lamp's").unwrap();
        let mut said = Vec::new();
        restore(root, &backs, &mut |line| said.push(line.to_owned())).unwrap();
        assert_eq!(fs::read_to_string(at("a/skill.toml")).unwrap(), "old");
        assert_eq!(fs::read_to_string(at("a/SKILL.md")).unwrap(), "the lamp's");
        assert!(!at("f").exists(), "the folder made for f is left");
        assert!(
            said.iter().any(|line| line.contains("a/SKILL.md")),
            "{said:?}"
        );
        // Twice is the same as once.
        restore(root, &backs, &mut |_| {}).unwrap();
        assert_eq!(fs::read_to_string(at("a/skill.toml")).unwrap(), "old");
    }

    /// The Store's key a build ships beside the skills (#3692,
    /// `install::STORE_KEY_SETTING`) is no product skill's file: the plan
    /// never names it, the guard's staged folder keeps it, and writing and
    /// putting back the skills leave it as it was.
    #[test]
    fn the_stores_key_beside_the_skills_is_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let key = on_root(root, crate::install::STORE_KEY_SETTING);
        assert_eq!(key.parent().unwrap(), on_root(root, FOLDER));
        fs::create_dir_all(key.parent().unwrap()).unwrap();
        fs::write(&key, "the build's key\n").unwrap();
        let new = bundle(&[("a/skill.toml", "new")]);
        let steps = plan(root, &new, &BTreeMap::new(), &BTreeMap::new()).unwrap();
        assert!(
            steps
                .iter()
                .all(|step| step.path != crate::install::STORE_KEY_SETTING)
        );
        let staged = root.join("staged");
        stage(root, FOLDER, &steps, &staged).unwrap();
        assert_eq!(
            fs::read_to_string(staged.join("store-key.pub")).unwrap(),
            "the build's key\n"
        );
        let backs = backs(root, &steps).unwrap();
        write(root, &steps).unwrap();
        restore(root, &backs, &mut |_| {}).unwrap();
        assert_eq!(fs::read_to_string(&key).unwrap(), "the build's key\n");
    }

    /// The reviewer on #2585: a core skill's file that is now a link is
    /// changed with nothing to keep: what it points at never reaches the
    /// journal, and the build's file replaces the link, not its target.
    #[test]
    fn a_link_in_place_of_a_core_file_is_put_back_and_never_read() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let at = |rest: &str| on_root(root, &format!("{FOLDER}/{rest}"));
        fs::create_dir_all(at("a")).unwrap();
        let secret = root.join("secret");
        fs::write(&secret, "not the skill's").unwrap();
        std::os::unix::fs::symlink(&secret, at("a/skill.toml")).unwrap();
        let recorded = BTreeMap::from([(
            format!("{FOLDER}/a/skill.toml"),
            manifest::sha256_hex(b"old"),
        )]);
        let steps = plan(
            root,
            &bundle(&[("a/skill.toml", "new")]),
            &recorded,
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(steps[0].act, Act::PutBack("changed on this lamp"));
        let backs = backs(root, &steps).unwrap();
        assert_eq!(backs[0].before, None);
        write(root, &steps).unwrap();
        assert!(
            !fs::symlink_metadata(at("a/skill.toml"))
                .unwrap()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(at("a/skill.toml")).unwrap(), "new");
        assert_eq!(fs::read_to_string(&secret).unwrap(), "not the skill's");
    }

    /// A FIFO, or a link to a folder, at a bundle path: planned as changed on
    /// this lamp (put back by the safe writer), at once, never waited on.
    #[test]
    fn a_fifo_or_a_link_to_a_folder_at_a_core_file_is_put_back_without_waiting() {
        for kind in ["fifo", "folder link"] {
            let folder = tempfile::tempdir().unwrap();
            let root = folder.path();
            let at = |rest: &str| on_root(root, &format!("{FOLDER}/{rest}"));
            fs::create_dir_all(at("a")).unwrap();
            if kind == "fifo" {
                assert!(
                    std::process::Command::new("mkfifo")
                        .arg(at("a/skill.toml"))
                        .status()
                        .unwrap()
                        .success()
                );
            } else {
                fs::create_dir(root.join("elsewhere")).unwrap();
                std::os::unix::fs::symlink(root.join("elsewhere"), at("a/skill.toml")).unwrap();
            }
            let recorded = BTreeMap::from([(
                format!("{FOLDER}/a/skill.toml"),
                manifest::sha256_hex(b"old"),
            )]);
            let began = std::time::Instant::now();
            let steps = plan(
                root,
                &bundle(&[("a/skill.toml", "new")]),
                &recorded,
                &BTreeMap::new(),
            )
            .unwrap();
            assert!(
                began.elapsed() < std::time::Duration::from_secs(1),
                "{kind}"
            );
            assert_eq!(steps[0].act, Act::PutBack("changed on this lamp"), "{kind}");
            // Nothing of it to keep, as a link (Reviewer 1's P3 on #10373),
            // and the build's file takes its place.
            let backs = backs(root, &steps).unwrap();
            assert_eq!(backs[0].before, None, "{kind}");
            write(root, &steps).unwrap();
            assert_eq!(
                fs::read_to_string(at("a/skill.toml")).unwrap(),
                "new",
                "{kind}"
            );
        }
    }

    /// A regular file at a core file's place too large to keep stops the
    /// round before anything is written: it is the person's, and it couldn't
    /// be put back.
    #[test]
    fn a_core_file_too_large_to_keep_stops_the_round_and_is_left() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let at = |rest: &str| on_root(root, &format!("{FOLDER}/{rest}"));
        fs::create_dir_all(at("a")).unwrap();
        let big = "x".repeat(FILE_MOST as usize + 1);
        fs::write(at("a/skill.toml"), &big).unwrap();
        let recorded = BTreeMap::from([(
            format!("{FOLDER}/a/skill.toml"),
            manifest::sha256_hex(b"old"),
        )]);
        let steps = plan(
            root,
            &bundle(&[("a/skill.toml", "new")]),
            &recorded,
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(steps[0].act, Act::PutBack("changed on this lamp"));
        assert_eq!(
            backs(root, &steps).unwrap_err().kind(),
            io::ErrorKind::FileTooLarge
        );
        assert_eq!(fs::read_to_string(at("a/skill.toml")).unwrap(), big);
    }

    /// The bundle CI makes from `lampOS/skills` is, file for file, what
    /// install writes from `install::SETTINGS`: a lamp gets the same
    /// product skills from a round as from an install of that build. And
    /// the settings a build carries name none of them, so a file has one
    /// writer at the switch, the round (docs/updates.md, "Settings and
    /// tmpfiles"); the Store's key beside them is added on its own.
    #[test]
    fn the_bundle_of_the_repository_is_what_install_writes() {
        let skills = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
        let made = make(&skills, crate::install::PRODUCT_SKILLS).unwrap();
        let from_bundle: BTreeMap<String, String> = made
            .files
            .iter()
            .map(|file| (format!("{FOLDER}/{}", file.path), file.text.clone()))
            .collect();
        let from_install: BTreeMap<String, String> = crate::install::SETTINGS
            .iter()
            .filter(|(path, _)| path.starts_with(&format!("{FOLDER}/")))
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect();
        assert_eq!(from_bundle, from_install);
        // The core pilots' briefs (#7862): in the bundle as install writes
        // them, lamp-skills' own words, and in no folder of the repository.
        assert_eq!(CORE_VARIANT, lamp_skills::core_agent::OVERLAY);
        assert_eq!(CORE_BRIEF, lamp_skills::core_agent::RUN);
        let briefs: Vec<&String> = from_bundle
            .keys()
            .filter(|path| path.ends_with(&format!("/{CORE_BRIEF}")))
            .collect();
        assert_eq!(briefs.len(), 9, "{briefs:?}");
        for path in briefs {
            let name = path.split('/').nth_back(2).unwrap();
            let pilot = lamp_skills::core_agent::pilot(name).unwrap();
            assert_eq!(from_bundle[path], lamp_skills::core_agent::script(pilot));
            assert!(!skills.join(name).join(CORE_BRIEF).exists(), "{name}");
        }
        assert!(bytes(&made).unwrap().len() < MOST_BYTES as usize);
        let carried: Vec<String> = crate::install::product_settings()
            .into_iter()
            .map(|setting| setting.path)
            .filter(|path| path.starts_with(&format!("{FOLDER}/")))
            .collect();
        assert!(carried.is_empty(), "{carried:?}");
    }

    /// A skill a build shipped on and the next build ships off (a lamp that
    /// took a build with its switch on, then one listing it in
    /// `PRODUCT_SKILLS_OFF`): the file the build wrote is the build's, not
    /// a person's choice, so it ends off. A person's turn-on (named in
    /// [`ON`]) and a file turned on by hand stay on through the same
    /// update; a file changed on the lamp and off stays as it is.
    #[test]
    fn only_a_persons_turn_on_outlives_the_build_turning_a_skill_off() {
        let off = format!("{}name = \"x\"\n", crate::install::OFF_LINE);
        let shipped_on = turned_on(&off);
        let path = format!("{FOLDER}/x/skill.toml");
        let run = |lamp_file: &str, recorded_sha: Option<&str>, on_names: &str| {
            let folder = tempfile::tempdir().unwrap();
            let root = folder.path();
            let at = on_root(root, &path);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(&at, lamp_file).unwrap();
            let on_file = on_root(root, ON);
            fs::create_dir_all(on_file.parent().unwrap()).unwrap();
            fs::write(&on_file, on_names).unwrap();
            let recorded: BTreeMap<String, String> = recorded_sha
                .map(|sha| (path.clone(), sha.to_owned()))
                .into_iter()
                .collect();
            let mut text = off.clone();
            keep_turned_on(
                root,
                [(path.as_str(), &mut text)],
                &recorded,
                &BTreeMap::new(),
                true,
                &mut |_| {},
            )
            .unwrap();
            (says_on(&text), fs::read_to_string(&on_file).unwrap())
        };
        let build_on = manifest::sha256_hex(shipped_on.as_bytes());
        // The build before wrote it on, and no one chose it: off.
        assert_eq!(
            run(&shipped_on, Some(&build_on), ""),
            (false, String::new())
        );
        // A person turned it on (the app's turn-on, kept in ON even when
        // its file was already on): on.
        assert_eq!(
            run(&shipped_on, Some(&build_on), "x\n"),
            (true, "x\n".into())
        );
        // Turned on by hand, not the build's file: on, and kept in ON.
        assert_eq!(run(&shipped_on, None, ""), (true, "x\n".into()));
        // Changed on the lamp and off: left as it is, out of ON.
        let edited = format!("{off}# mine\n");
        assert_eq!(run(&edited, Some(&build_on), "x\n"), (false, String::new()));
    }
}
