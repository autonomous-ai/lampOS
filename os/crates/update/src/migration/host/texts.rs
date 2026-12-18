//! Train 7.2 (the owner's "do it all now"): every old root written inside a
//! moved text file is rewritten to its new name after the move, and back
//! before a return renames the stores back. One mapping table, from the
//! rename's own pairs ([`crate::private_stores::candidates`]) plus the
//! three product roots; the updater's own `lampos-update` and
//! `/opt/lampOS/update` paths are never in it.
//!
//! Only the programs' own files are rewritten ([`wanted`]): launchers in
//! `.local/bin`, venv scripts and `pyvenv.cfg`, Hermes's and OpenClaw's
//! configs and its installs' records, and user units: the classes Fifth's
//! five-lamp sweep found (#9961 c7829035215). The person's data (sessions,
//! notes, memories, work, settings, their skills) arrives byte for byte,
//! under the owner's rule; #11523's pointers make an old path in it resolve.
//! Of those, a text file is a regular file of one link, at most [`MOST`]
//! bytes, with no NUL byte.
//! Every folder and file is opened by descriptor, `NOFOLLOW`, on the store's
//! own filesystem; a link is never followed. The rewrite goes to a fresh
//! file beside the original (`O_EXCL`), takes its owner, mode and times, and
//! is renamed over it, so a cut leaves the old or the new bytes, never a
//! mix. Running it again does nothing more, in either direction.
//!
//! Under the owner's rule nothing here refuses a move: a file that can't be
//! read or rewritten (another link to it, too big, an I/O error) is left as
//! it is and counted in one log line. The pointers at the old names cover
//! what is left.
use rustix::{
    fd::{AsFd, OwnedFd},
    fs::{self as rfs, AtFlags, FileType, Mode, OFlags, Timespec, Timestamps},
    io::Errno,
};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

/// The biggest file read for an old root.
const MOST: u64 = 8 * 1024 * 1024;
/// Folders deeper than this are left alone.
const DEPTH: usize = 64;
/// The rewrite's fresh file, beside the original.
const NEXT: &str = ".pai-migration-text";
/// Never rewritten: what a person said (memory), and the signed product
/// skills and apps, whose bytes are pinned by digest (a skills put-back
/// on return keeps a file it finds changed since it wrote it).
const KEPT_AS_SAID: [&str; 3] = ["var/lib/pai-memory", "var/lib/pai/skills", "opt/pai/apps"];
/// Folders never walked: packages and version control, where Fifth's
/// five-lamp sweep (#9961 c7829035215) found no old root, and which are
/// most of a store's files.
const NOT_WALKED: [&str; 2] = ["node_modules", ".git"];

/// The programs' own files an old root is rewritten in, by their place in
/// the store (`rel`, the folders below it): never the person's data.
fn wanted(rel: &[String], name: &str, venv_bin: bool) -> bool {
    let rel: Vec<&str> = rel.iter().map(String::as_str).collect();
    let unit = |n: &str| {
        [".service", ".timer", ".socket", ".path"]
            .iter()
            .any(|e| n.ends_with(e))
    };
    if venv_bin || name == "pyvenv.cfg" || name == "openclaw.json" {
        return true;
    }
    if name.ends_with(".pth") && rel.last() == Some(&"site-packages") {
        return true;
    }
    match rel.as_slice() {
        [".local", "bin"] => return true,
        [".config", "systemd", "user"] => return unit(name),
        [".config", "systemd", "user", drop] => {
            return drop.ends_with(".d") && name.ends_with(".conf");
        }
        _ => (),
    }
    let Some(at) = rel.iter().position(|r| *r == ".hermes") else {
        return false;
    };
    match &rel[at + 1..] {
        [] => [
            "config.yaml",
            "gateway_state.json",
            "shell-hooks-allowlist.json",
        ]
        .contains(&name),
        ["installs", _] => name == "facts.json",
        ["source-checks"] => name.ends_with(".json"),
        ["cache"] => name == "tool_discovery_cache.json",
        _ => false,
    }
}

/// Characters that continue a path segment: a root followed by one of
/// these is another name (`lampos-hermes-gateway`, `lampos-tasks.old`).
fn continues(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"._-".contains(&b)
}

/// Characters a path is made of, to find where one ends.
fn in_path(b: u8) -> bool {
    continues(b) || b"/+@%~".contains(&b)
}

/// One row of the table: an absolute root each way, and whether the
/// rewritten path must already exist on the side it is written for
/// (`/opt/lampOS`: only where that OS has the file).
struct Row {
    old: String,
    new: String,
    must_exist: bool,
}

fn table(root: &Path) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    for (old, new) in crate::private_stores::candidates(root, true)? {
        rows.push(Row {
            old: format!("/{old}"),
            new: format!("/{new}"),
            must_exist: false,
        });
        // An app's store is reached by its alias beside the private one.
        if let (Some(a), Some(b)) = (
            old.strip_prefix("var/lib/private/"),
            new.strip_prefix("var/lib/private/"),
        ) {
            rows.push(Row {
                old: format!("/var/lib/{a}"),
                new: format!("/var/lib/{b}"),
                must_exist: false,
            });
        }
    }
    for (old, new, must_exist) in [
        ("var/lib/lampOS", "var/lib/pai", false),
        ("etc/lampOS", "etc/pai", false),
        ("opt/lampOS", "opt/pai", true),
    ] {
        rows.push(Row {
            old: format!("/{old}"),
            new: format!("/{new}"),
            must_exist,
        });
    }
    // The longest root first: a store inside a product root wins.
    rows.sort_by_key(|row| std::cmp::Reverse(row.old.len()));
    Ok(rows)
}

/// `text` with each root of `from` side rewritten to the other side's, or
/// `None` when nothing changes.
fn rewrite(text: &[u8], rows: &[Row], root: &Path, forward: bool) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    let mut changed = false;
    let mut i = 0;
    'scan: while i < text.len() {
        if text[i] == b'/' && (i == 0 || !continues(text[i - 1])) {
            for row in rows {
                let (from, to) = if forward {
                    (&row.old, &row.new)
                } else {
                    (&row.new, &row.old)
                };
                let end = i + from.len();
                if !text[i..].starts_with(from.as_bytes())
                    || text.get(end).is_some_and(|&b| continues(b))
                {
                    continue;
                }
                let tail_end = end
                    + text[end..]
                        .iter()
                        .position(|&b| !in_path(b))
                        .unwrap_or(text.len() - end);
                let tail = &text[end..tail_end];
                if row.must_exist && !usable(root, to, tail) {
                    continue;
                }
                out.extend_from_slice(to.as_bytes());
                changed = true;
                i = end;
                continue 'scan;
            }
        }
        out.push(text[i]);
        i += 1;
    }
    changed.then_some(out)
}

/// `/opt`: only a path the other OS has, and never the updater's own.
fn usable(root: &Path, to: &str, tail: &[u8]) -> bool {
    let Ok(tail) = std::str::from_utf8(tail) else {
        return false;
    };
    let tail = tail.trim_end_matches('/');
    if tail.is_empty() || tail == "/update" || tail.starts_with("/update/") || tail.contains("/../")
    {
        return false;
    }
    std::fs::symlink_metadata(root.join(format!("{}{tail}", to.trim_start_matches('/')))).is_ok()
}

#[derive(Default, Debug, PartialEq)]
pub(in crate::migration) struct Count {
    pub rewritten: u64,
    pub skipped: u64,
}

/// Every moved store's text files, from old roots to new (`forward`) or
/// back. The stores are under their new names both times.
pub(in crate::migration) fn switch(root: &Path, forward: bool) -> Result<Count, String> {
    let rows = table(root)?;
    let mut count = Count::default();
    let mut tops: Vec<String> = crate::private_stores::candidates(root, true)?
        .into_iter()
        .map(|(_, new)| new)
        .collect();
    tops.sort();
    tops.dedup();
    let mut walked: Vec<&str> = Vec::new();
    for top in &tops {
        // A nested store is walked with its parent.
        if walked
            .iter()
            .any(|w| top.strip_prefix(w).is_some_and(|t| t.starts_with('/')))
            || kept(top)
        {
            continue;
        }
        walked.push(top);
        let (parent, name) = match top.rsplit_once('/') {
            Some(split) => split,
            None => continue,
        };
        let Some(dir) = open_dir(root, parent) else {
            continue;
        };
        let Ok(st) = rfs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW) else {
            continue;
        };
        // A store that is one file is product or person settings: left.
        if FileType::from_raw_mode(st.st_mode) == FileType::Directory
            && let Ok(sub) = rfs::openat(&dir, name, dir_flags(), Mode::empty())
        {
            let at = Walk {
                dev: st.st_dev,
                rows: &rows,
                root,
                forward,
            };
            walk(&sub, &at, &mut Vec::new(), false, &mut count);
        }
    }
    eprintln!(
        "lamp-update: old paths inside moved text files {}: {} rewritten, {} left as they are",
        if forward { "renamed" } else { "put back" },
        count.rewritten,
        count.skipped
    );
    Ok(count)
}

/// A kept folder, or a store inside one.
fn kept(top: &str) -> bool {
    KEPT_AS_SAID
        .iter()
        .any(|k| top == *k || top.strip_prefix(k).is_some_and(|t| t.starts_with('/')))
}

fn dir_flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC
}

/// A folder by its path under `root`, every step `NOFOLLOW`.
fn open_dir(root: &Path, rel: &str) -> Option<OwnedFd> {
    let mut dir = rfs::open(root, dir_flags(), Mode::empty()).ok()?;
    for part in rel.split('/').filter(|p| !p.is_empty()) {
        dir = rfs::openat(&dir, part, dir_flags(), Mode::empty()).ok()?;
    }
    Some(dir)
}

/// What a store's walk keeps the same all the way down.
struct Walk<'a> {
    dev: rfs::Dev,
    rows: &'a [Row],
    root: &'a Path,
    forward: bool,
}

fn walk(dir: &OwnedFd, at: &Walk, rel: &mut Vec<String>, venv_bin: bool, count: &mut Count) {
    if rel.len() > DEPTH {
        count.skipped += 1;
        return;
    }
    let Ok(entries) = rfs::Dir::read_from(dir) else {
        count.skipped += 1;
        return;
    };
    let mut names = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            count.skipped += 1;
            return;
        };
        let name = entry.file_name().to_bytes();
        if name != b"." && name != b".." && name != NEXT.as_bytes() {
            names.push(name.to_vec());
        }
    }
    let before = count.rewritten;
    for name in names {
        let Ok(name) = String::from_utf8(name) else {
            count.skipped += 1;
            continue;
        };
        let Ok(st) = rfs::statat(dir, name.as_str(), AtFlags::SYMLINK_NOFOLLOW) else {
            count.skipped += 1;
            continue;
        };
        match FileType::from_raw_mode(st.st_mode) {
            // Another filesystem is not the store's.
            FileType::Directory if NOT_WALKED.contains(&name.as_str()) => (),
            FileType::Directory if st.st_dev == at.dev => {
                match rfs::openat(dir, name.as_str(), dir_flags(), Mode::empty()) {
                    Ok(sub) => {
                        let venv = name == "bin"
                            && rfs::statat(dir, "pyvenv.cfg", AtFlags::SYMLINK_NOFOLLOW).is_ok();
                        rel.push(name);
                        walk(&sub, at, rel, venv, count);
                        rel.pop();
                    }
                    Err(_) => count.skipped += 1,
                }
            }
            FileType::RegularFile if wanted(rel, &name, venv_bin) => {
                one(dir, &name, at.rows, at.root, at.forward, count)
            }
            _ => (),
        }
    }
    if count.rewritten != before {
        let _ = rfs::fsync(dir);
    }
}

/// One file: read, rewrite, replace. Anything odd leaves it as it is.
fn one(dir: &OwnedFd, name: &str, rows: &[Row], root: &Path, forward: bool, count: &mut Count) {
    match replace(dir, name, rows, root, forward) {
        Ok(true) => count.rewritten += 1,
        Ok(false) => (),
        Err(()) => {
            count.skipped += 1;
            let _ = rfs::unlinkat(dir, NEXT, AtFlags::empty());
        }
    }
}

fn replace(
    dir: &OwnedFd,
    name: &str,
    rows: &[Row],
    root: &Path,
    forward: bool,
) -> Result<bool, ()> {
    let fd = rfs::openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| ())?;
    let st = rfs::fstat(&fd).map_err(|_| ())?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Ok(false);
    }
    if st.st_size as u64 > MOST {
        // Too big to be a launcher or a setting: only counted if it holds
        // an old root, which isn't read here.
        return Ok(false);
    }
    let mut text = Vec::with_capacity(st.st_size as usize);
    File::from(fd)
        .take(MOST + 1)
        .read_to_end(&mut text)
        .map_err(|_| ())?;
    if text.contains(&0) {
        return Ok(false);
    }
    let Some(new) = rewrite(&text, rows, root, forward) else {
        return Ok(false);
    };
    // Another name for the same file would keep the old bytes.
    if st.st_nlink != 1 {
        return Err(());
    }
    match rfs::unlinkat(dir, NEXT, AtFlags::empty()) {
        Ok(()) | Err(Errno::NOENT) => (),
        Err(_) => return Err(()),
    }
    let next = rfs::openat(
        dir,
        NEXT,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(|_| ())?;
    let times = Timestamps {
        last_access: Timespec {
            tv_sec: st.st_atime as _,
            tv_nsec: st.st_atime_nsec as _,
        },
        last_modification: Timespec {
            tv_sec: st.st_mtime as _,
            tv_nsec: st.st_mtime_nsec as _,
        },
    };
    let mut file = File::from(next);
    file.write_all(&new).map_err(|_| ())?;
    rfs::fchown(
        file.as_fd(),
        Some(rustix::fs::Uid::from_raw(st.st_uid)),
        Some(rustix::fs::Gid::from_raw(st.st_gid)),
    )
    .map_err(|_| ())?;
    // After the owner: a chown clears set-id bits.
    rfs::fchmod(file.as_fd(), Mode::from_raw_mode(st.st_mode & 0o7777)).map_err(|_| ())?;
    rfs::futimens(file.as_fd(), &times).map_err(|_| ())?;
    file.sync_all().map_err(|_| ())?;
    // Still the file that was read, or nothing is replaced.
    let now = rfs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| ())?;
    if now.st_ino != st.st_ino || now.st_dev != st.st_dev {
        return Err(());
    }
    rfs::renameat(dir, NEXT, dir, name).map_err(|_| ())?;
    Ok(true)
}

/// Text files under the moved stores that still name an old root, for the
/// tests: what [`switch`] would rewrite now.
#[cfg(test)]
pub(in crate::migration) fn left(root: &Path) -> Vec<String> {
    let rows = table(root).unwrap();
    let mut found = Vec::new();
    for (_, new) in crate::private_stores::candidates(root, true).unwrap() {
        let top = root.join(&new);
        if kept(&new) {
            continue;
        }
        let mut stack = vec![top.clone()];
        while let Some(path) = stack.pop() {
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                if path
                    .file_name()
                    .is_some_and(|n| NOT_WALKED.iter().any(|w| n == *w))
                {
                    continue;
                }
                for entry in std::fs::read_dir(&path).unwrap() {
                    stack.push(entry.unwrap().path());
                }
            } else if meta.is_file() {
                let parent = path.parent().unwrap();
                let rel: Vec<String> = parent
                    .strip_prefix(&top)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                let venv = parent.file_name().is_some_and(|n| n == "bin")
                    && parent.parent().unwrap().join("pyvenv.cfg").exists();
                let name = path.file_name().unwrap().to_string_lossy();
                if !wanted(&rel, &name, venv) {
                    continue;
                }
                let text = std::fs::read(&path).unwrap();
                if !text.contains(&0) && rewrite(&text, &rows, root, true).is_some() {
                    found.push(path.strip_prefix(root).unwrap().display().to_string());
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    fn put(root: &Path, rel: &str, text: &[u8]) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn get(root: &Path, rel: &str) -> Vec<u8> {
        fs::read(root.join(rel)).unwrap()
    }

    /// A lamp after the renames: old paths still inside the moved files.
    fn moved() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let root = &tmp.path().canonicalize().unwrap();
        put(
            root,
            "var/lib/pai-hermes/.local/bin/hermes",
            b"#!/bin/sh\nexec /var/lib/lampos-hermes/.hermes/hermes-agent/venv/bin/hermes \"$@\"\n",
        );
        put(
            root,
            "var/lib/pai-hermes/.hermes/hermes-agent/venv/bin/hermes",
            b"#!/var/lib/lampos-hermes/.hermes/hermes-agent/venv/bin/python\nimport sys\n",
        );
        put(
            root,
            "var/lib/pai-hermes/.hermes/hermes-agent/venv/pyvenv.cfg",
            b"home = /var/lib/lampos-hermes/.local/share/uv/python/cpython-3.11/bin\n",
        );
        put(
            root,
            "var/lib/pai-hermes/.hermes/config.yaml",
            b"skills:\n  external_dirs:\n  - \"/var/lib/lampOS/skills\"\nkey: /var/lib/lampos-hermes-gateway/api-key\n",
        );
        put(
            root,
            "var/lib/pai-openclaw/state/openclaw.json",
            b"{\"extraDirs\":[\"/var/lib/lampOS/skills\"],\"cfg\":\"/etc/lampOS/robot.toml\",\"keep\":\"/var/lib/lampos-update/x\",\"other\":\"/var/lib/lampos-hermes-x/y\",\"deep\":\"/srv/var/lib/lampos-tasks\"}\n",
        );
        put(
            root,
            "var/lib/pai-tasks/.config/systemd/user/harnessd.service",
            b"ExecStart=/var/lib/lampos-tasks/.local/bin/harness daemon\nPATH=/opt/lampOS/bin:/opt/lampOS/gone:/opt/lampOS/update/bin\n",
        );
        fs::create_dir_all(root.join("opt/pai/bin")).unwrap();
        // A database (NUL bytes) and what a person said stay as they are.
        put(
            root,
            "var/lib/pai-tasks/runs.sqlite3",
            b"SQLite format 3\0/var/lib/lampos-tasks/x",
        );
        put(
            root,
            "var/lib/pai/skills/dance/SKILL.md",
            b"run /var/lib/lampOS/skills/dance/go.sh\n",
        );
        put(
            root,
            "var/lib/pai-openclaw/npm/node_modules/x/package.json",
            b"{\"p\":\"/var/lib/lampos-openclaw/npm\"}\n",
        );
        put(
            root,
            "var/lib/pai-memory/everyone/kept.jsonl",
            b"{\"said\":\"my files are in /var/lib/lampos-tasks\"}\n",
        );
        for rel in PERSONS {
            put(
                root,
                rel,
                b"said: /var/lib/lampos-tasks/work and /etc/lampOS/x\n",
            );
        }
        tmp
    }

    /// The person's data, tests-9674's list (#11522 c7830104178): never
    /// rewritten.
    const PERSONS: [&str; 12] = [
        "var/lib/pai-claude/.claude/projects/p/0b1c.jsonl",
        "var/lib/pai-codex/.codex/sessions/2026/rollout-x.jsonl",
        "var/lib/pai-hermes/.hermes/sessions/session_1.json",
        "var/lib/pai-hermes/.hermes/memories/MEMORY.md",
        "var/lib/pai-openclaw/state/agents/main/sessions/s.jsonl",
        "var/lib/pai-openclaw/state/workspace/MEMORY.md",
        "var/lib/pai-tasks/work/garden/notes.md",
        "var/lib/pai-tasks/work/garden/config.yaml",
        "var/lib/pai-tasks/work/garden/bin/run.sh",
        "var/lib/pai-schedule/reminders.json",
        "var/lib/pai-seen/everyone/log.jsonl",
        "var/lib/pai/skills-dev/mine/SKILL.md",
    ];

    #[test]
    fn every_old_root_in_a_moved_text_file_is_renamed_and_put_back_byte_for_byte() {
        let tmp = moved();
        let root = &tmp.path().canonicalize().unwrap();
        let script = "var/lib/pai-hermes/.local/bin/hermes";
        fs::set_permissions(root.join(script), fs::Permissions::from_mode(0o751)).unwrap();
        let mtime = fs::metadata(root.join(script)).unwrap().modified().unwrap();
        let mut before = Vec::new();
        for rel in [
            script,
            "var/lib/pai-hermes/.hermes/hermes-agent/venv/bin/hermes",
            "var/lib/pai-hermes/.hermes/hermes-agent/venv/pyvenv.cfg",
            "var/lib/pai-hermes/.hermes/config.yaml",
            "var/lib/pai-openclaw/state/openclaw.json",
            "var/lib/pai-tasks/.config/systemd/user/harnessd.service",
            "var/lib/pai-tasks/runs.sqlite3",
            "var/lib/pai-memory/everyone/kept.jsonl",
            "var/lib/pai/skills/dance/SKILL.md",
            "var/lib/pai-openclaw/npm/node_modules/x/package.json",
        ]
        .into_iter()
        .chain(PERSONS)
        {
            before.push((rel, get(root, rel)));
        }
        assert!(!left(root).is_empty());
        let count = switch(root, true).unwrap();
        assert_eq!(
            count,
            Count {
                rewritten: 6,
                skipped: 0
            }
        );
        // After the move, no program's file names an old root, and the
        // person's data is as it was.
        assert_eq!(left(root), Vec::<String>::new());
        for (rel, bytes) in &before {
            if PERSONS.contains(rel) {
                assert_eq!(&get(root, rel), bytes, "{rel}");
            }
        }
        assert!(kept("var/lib/pai/skills/store.env") && !kept("var/lib/pai/skills-dev"));
        assert_eq!(
            get(root, "var/lib/pai/skills/dance/SKILL.md"),
            b"run /var/lib/lampOS/skills/dance/go.sh\n"
        );
        assert_eq!(
            get(root, script),
            b"#!/bin/sh\nexec /var/lib/pai-hermes/.hermes/hermes-agent/venv/bin/hermes \"$@\"\n"
        );
        assert_eq!(
            get(root, "var/lib/pai-hermes/.hermes/config.yaml"),
            b"skills:\n  external_dirs:\n  - \"/var/lib/pai/skills\"\nkey: /var/lib/pai-hermes-gateway/api-key\n"
        );
        assert_eq!(
            get(root, "var/lib/pai-openclaw/state/openclaw.json"),
            b"{\"extraDirs\":[\"/var/lib/pai/skills\"],\"cfg\":\"/etc/pai/robot.toml\",\"keep\":\"/var/lib/lampos-update/x\",\"other\":\"/var/lib/lampos-hermes-x/y\",\"deep\":\"/srv/var/lib/lampos-tasks\"}\n"
        );
        // /opt only where the new OS has it, and never the updater's own.
        assert_eq!(
            get(root, "var/lib/pai-tasks/.config/systemd/user/harnessd.service"),
            b"ExecStart=/var/lib/pai-tasks/.local/bin/harness daemon\nPATH=/opt/pai/bin:/opt/lampOS/gone:/opt/lampOS/update/bin\n"
        );
        let meta = fs::metadata(root.join(script)).unwrap();
        assert_eq!(meta.permissions().mode() & 0o7777, 0o751);
        assert_eq!(meta.modified().unwrap(), mtime);
        // Again after a cut: nothing more.
        assert_eq!(switch(root, true).unwrap(), Count::default());
        // The return puts every byte back; the /opt row goes back only
        // where the old OS has the file.
        fs::create_dir_all(root.join("opt/lampOS/bin")).unwrap();
        switch(root, false).unwrap();
        for (rel, bytes) in before {
            assert_eq!(get(root, rel), bytes, "{rel}");
        }
        assert!(
            !root
                .join("var/lib/pai-hermes/.local/bin")
                .join(NEXT)
                .exists()
        );
    }

    #[test]
    fn a_link_another_name_or_another_filesystem_is_never_followed_or_rewritten() {
        let tmp = moved();
        let root = &tmp.path().canonicalize().unwrap();
        let outside = root.join("outside.conf");
        fs::write(&outside, "x=/var/lib/lampos-tasks\n").unwrap();
        let bin = root.join("var/lib/pai-tasks/.local/bin");
        fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink(&outside, bin.join("linked")).unwrap();
        std::os::unix::fs::symlink(root.join("var"), bin.join("linked-dir")).unwrap();
        let twice = bin.join("twice");
        fs::write(&twice, "x=/var/lib/lampos-tasks\n").unwrap();
        fs::hard_link(&twice, bin.join("twice-again")).unwrap();
        let count = switch(root, true).unwrap();
        assert_eq!(count.rewritten, 6);
        // Both names of the hard link are left, and counted.
        assert_eq!(count.skipped, 2);
        assert_eq!(fs::read(&outside).unwrap(), b"x=/var/lib/lampos-tasks\n");
        assert_eq!(fs::read(&twice).unwrap(), b"x=/var/lib/lampos-tasks\n");
        assert_eq!(
            left(root),
            [
                "var/lib/pai-tasks/.local/bin/twice",
                "var/lib/pai-tasks/.local/bin/twice-again"
            ]
        );
    }

    #[test]
    fn whole_roots_only_and_the_longest_first() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let rows = table(&base).unwrap();
        let go = |s: &str| {
            rewrite(s.as_bytes(), &rows, &base, true)
                .map(|v| String::from_utf8(v).unwrap())
                .unwrap_or_else(|| s.to_owned())
        };
        assert_eq!(go("/var/lib/lampos-hermes"), "/var/lib/pai-hermes");
        assert_eq!(
            go("a:/var/lib/lampos-hermes-gateway/k"),
            "a:/var/lib/pai-hermes-gateway/k"
        );
        assert_eq!(
            go("/var/lib/lampos-hermes.old/x"),
            "/var/lib/pai-hermes.old/x"
        );
        assert_eq!(go("/var/lib/lampos-hermesX"), "/var/lib/lampos-hermesX");
        assert_eq!(go("/var/lib/lampos-update/k"), "/var/lib/lampos-update/k");
        assert_eq!(go("x/var/lib/lampos-tasks"), "x/var/lib/lampos-tasks");
        assert_eq!(go("'/etc/lampOS/robot.toml'"), "'/etc/pai/robot.toml'");
        assert_eq!(go("/etc/lampos/decisions.key"), "/etc/pai/decisions.key");
        assert_eq!(go("/var/lib/lampOS"), "/var/lib/pai");
    }
}
