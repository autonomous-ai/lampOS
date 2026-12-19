//! Names goal 3 for the settings (the PM's ruling, #9961 c7860464150): on
//! a moved lamp each old name under `/etc/lampOS` leads to its new home
//! under `/etc/pai`. While a return is possible the old files stay real:
//! they are the return's copy. Once the lamp has taken an ordinary update
//! after its move, no return can run (`job::return_gone`), and each old
//! file whose new twin is a real file becomes a link to it, in one rename.
//! An old name with nothing there gets a link too. It runs in the settings
//! writer (`lamp-update-back apply`, at a switch), the one unit that may
//! write `/etc`: a round's sandbox can't. An old file with no new
//! twin stays as it is. Each step is one rename or one link, so a cut
//! leaves either the old file or the link, and the next round goes on.
//!
//! The updater still reads some old names itself, with links refused, and
//! keeps them until after customers move (the PM's ruling, c7847882344;
//! Names goal 6). Those are never linked here, nor any folder that holds
//! one, so the updater never reads a setting through a link.
use std::{
    fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

/// The old settings root and the new one, under a lamp's root.
const OLD: &str = "etc/lampOS";
const NEW: &str = "etc/pai";

/// Old names lamp-update itself reads, or keeps on purpose, under
/// `/etc/lampOS`: never linked. `skills/store.env` holds the Store-off
/// protection the move leaves in place.
pub const KEPT: [&str; 7] = [
    "update",
    "update.env",
    "models.env",
    "setup/auto-update-off",
    "skills/store-key.pub",
    "skills/store.env",
    "sysstat-on",
];

/// How deep under `/etc/pai` names are looked at.
const DEPTH: usize = 6;

/// A link being made in place of an old file, before its rename.
const MAKING: &str = ".pai-link";

/// `rel` is a kept name, or below one.
fn kept(rel: &str) -> bool {
    KEPT.iter()
        .any(|k| rel == *k || rel.strip_prefix(k).is_some_and(|r| r.starts_with('/')))
}

/// `rel` is a folder that holds a kept name.
fn holds_kept(rel: &str) -> bool {
    KEPT.iter()
        .any(|k| k.strip_prefix(rel).is_some_and(|r| r.starts_with('/')))
}

/// The link's text at `/etc/lampOS/<rel>`: relative, so it holds under any
/// root.
pub fn target(rel: &str) -> PathBuf {
    let up = "../".repeat(rel.split('/').count());
    PathBuf::from(format!("{up}pai/{rel}"))
}

#[derive(Debug, PartialEq, Eq)]
enum Entry {
    Missing,
    File,
    Folder,
    Link(PathBuf),
    Other,
}

fn entry(path: &Path) -> io::Result<Entry> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Ok(Entry::Link(fs::read_link(path)?)),
        Ok(meta) if meta.is_dir() => Ok(Entry::Folder),
        Ok(meta) if meta.is_file() => Ok(Entry::File),
        Ok(_) => Ok(Entry::Other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Entry::Missing),
        Err(error) => Err(error),
    }
}

/// An old file replaced by its link in one rename: the link is made beside
/// it first, under a name no product reads.
fn replace(old: &Path, to: &Path) -> io::Result<()> {
    let name = old
        .file_name()
        .ok_or_else(|| io::Error::other("no name"))?
        .to_string_lossy();
    let making = old.with_file_name(format!(".{name}{MAKING}"));
    if let Err(error) = fs::remove_file(&making)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    symlink(to, &making)?;
    fs::rename(&making, old)
}

/// Makes each old settings name lead to its new home. Call only once no
/// return can run. One line for each name linked, and for each left with
/// the reason; nothing for a lamp already done.
pub fn forward(root: &Path) -> Vec<String> {
    let mut said = Vec::new();
    match entry(&root.join(OLD)) {
        Ok(Entry::Folder) => {}
        Ok(Entry::Missing) => return said,
        Ok(_) => {
            said.push(format!(
                "/{OLD} is not a folder: its settings are left as they are"
            ));
            return said;
        }
        Err(error) => {
            said.push(format!(
                "/{OLD} not read ({error}): its settings are left as they are"
            ));
            return said;
        }
    }
    if entry(&root.join(NEW)).ok() != Some(Entry::Folder) {
        return said;
    }
    walk(root, "", 0, &mut said);
    said
}

/// Whether [`forward`] has a link or a folder to make: read only, as a
/// round may look (its sandbox can't write `/etc`). What `forward` would
/// leave and say is not pending.
pub fn pending(root: &Path) -> bool {
    entry(&root.join(OLD)).ok() == Some(Entry::Folder)
        && entry(&root.join(NEW)).ok() == Some(Entry::Folder)
        && due(root, "", 0)
}

fn due(root: &Path, under: &str, depth: usize) -> bool {
    let Ok(read) = fs::read_dir(root.join(NEW).join(under)) else {
        return false;
    };
    let names: Vec<String> = read
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.into_iter().any(|name| {
        let rel = if under.is_empty() {
            name
        } else {
            format!("{under}/{name}")
        };
        if kept(&rel) {
            return false;
        }
        match (
            entry(&root.join(OLD).join(&rel)),
            entry(&root.join(NEW).join(&rel)),
        ) {
            (Ok(Entry::Missing), Ok(Entry::Folder | Entry::File | Entry::Link(_))) => true,
            (Ok(Entry::File), Ok(Entry::File)) => true,
            (Ok(Entry::Folder), Ok(Entry::Folder)) => {
                depth + 1 < DEPTH && due(root, &rel, depth + 1)
            }
            _ => false,
        }
    })
}

fn walk(root: &Path, under: &str, depth: usize, said: &mut Vec<String>) {
    let folder = root.join(NEW).join(under);
    let Ok(read) = fs::read_dir(&folder) else {
        said.push(format!("/{NEW}/{under} not read: its old names are left"));
        return;
    };
    let mut names: Vec<String> = read
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    for name in names {
        let rel = if under.is_empty() {
            name
        } else {
            format!("{under}/{name}")
        };
        if kept(&rel) {
            continue;
        }
        let old = root.join(OLD).join(&rel);
        let new = root.join(NEW).join(&rel);
        let to = target(&rel);
        let (Ok(found), Ok(home)) = (entry(&old), entry(&new)) else {
            said.push(format!("/{OLD}/{rel} not read: left as it is"));
            continue;
        };
        match (found, home) {
            (Entry::Link(at), _) if at == to => {}
            (Entry::Link(_), _) => said.push(format!(
                "/{OLD}/{rel} is a link this update did not make: left"
            )),
            // A folder that holds a kept name is never one link: its other
            // names are linked one by one.
            (Entry::Missing, Entry::Folder) if holds_kept(&rel) => {
                if let Err(error) = fs::create_dir(&old) {
                    said.push(format!("/{OLD}/{rel} not made ({error}): left"));
                } else if depth + 1 < DEPTH {
                    walk(root, &rel, depth + 1, said);
                }
            }
            (Entry::Missing, Entry::Folder | Entry::File | Entry::Link(_)) => {
                match symlink(&to, &old) {
                    Ok(()) => said.push(format!("/{OLD}/{rel} now leads to /{NEW}/{rel}")),
                    Err(error) => said.push(format!("/{OLD}/{rel} not linked ({error})")),
                }
            }
            (Entry::Folder, Entry::Folder) => {
                if depth + 1 < DEPTH {
                    walk(root, &rel, depth + 1, said);
                }
            }
            (Entry::File, Entry::File) => match replace(&old, &to) {
                Ok(()) => said.push(format!(
                    "/{OLD}/{rel} now leads to /{NEW}/{rel}: no return needs the old copy"
                )),
                Err(error) => said.push(format!("/{OLD}/{rel} not linked ({error}): left")),
            },
            (Entry::Missing, _) => {}
            (_, _) => said.push(format!(
                "/{OLD}/{rel} and /{NEW}/{rel} are not the same kind: left as they are"
            )),
        }
    }
}

#[cfg(test)]
mod tests;
