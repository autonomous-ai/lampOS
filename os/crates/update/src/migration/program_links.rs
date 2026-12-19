//! Names goal 3 (the owner, 19 Dec; PM on #9961 c7857397881): on a moved
//! lamp every old program folder `/opt/lampOS/<name>` leads to its new home
//! `/opt/pai/<name>`, never a stale real copy. A return starts the old
//! programs from those folders, so the old folder is never removed: it is
//! renamed aside in the same folder, `/opt/lampOS/.<name>.before-pai` (one
//! rename, no copy and no space), and a link takes its name. The return
//! takes the link away and renames the folder back before anything old
//! starts. Each step can be cut and run again from where it was.
//!
//! Lamp-update's own folder keeps its names this weekend (PM's ruling,
//! c7847882344), so `update` is never linked here.
use std::{
    fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

/// The old program root, under a lamp's root.
const OLD: &str = "opt/lampOS";

/// The program folders: each product part's, lamp-update's aside, and the
/// models'.
pub fn names() -> Vec<String> {
    let mut names: Vec<String> = crate::install::parts()
        .iter()
        .filter_map(|part| {
            part.folder
                .strip_prefix(crate::unit::RENAMED)?
                .strip_suffix('/')
                .map(str::to_owned)
        })
        .filter(|name| name != "update" && !name.contains('/') && !name.starts_with('.'))
        .collect();
    names.push("models".to_owned());
    names.sort();
    names.dedup();
    names
}

/// Where the old folder `name` is kept while its link stands.
fn aside(old: &Path, name: &str) -> PathBuf {
    old.join(format!(".{name}.before-pai"))
}

/// The link's target, relative so it holds under any root.
fn target(name: &str) -> PathBuf {
    Path::new("../pai").join(name)
}

enum Entry {
    Missing,
    Folder,
    Link(PathBuf),
    Other,
}

fn entry(path: &Path) -> io::Result<Entry> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.file_type().is_symlink() => fs::read_link(path).map(Entry::Link),
        Ok(found) if found.is_dir() => Ok(Entry::Folder),
        Ok(_) => Ok(Entry::Other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Entry::Missing),
        Err(error) => Err(error),
    }
}

fn synced(folder: &Path) {
    let _ = fs::File::open(folder).and_then(|folder| folder.sync_all());
}

/// On a moved lamp: each old program folder whose new home is a real
/// folder renamed aside and linked to it. A line for each change, and for
/// each folder left as it is for a reason; none for one already linked or
/// with no old folder. Never a refusal: what is left is said.
pub fn forward(root: &Path) -> Vec<String> {
    let old = root.join(OLD);
    let mut lines = Vec::new();
    for name in names() {
        let shown = format!("/{OLD}/{name}");
        let (at, kept) = (old.join(&name), aside(&old, &name));
        let new = root.join("opt/pai").join(&name);
        match (entry(&new), entry(&at), entry(&kept)) {
            (Ok(Entry::Folder), Ok(Entry::Link(to)), _) if to == target(&name) => {}
            (Ok(Entry::Folder), Ok(Entry::Missing), Ok(Entry::Missing)) => {}
            (Ok(Entry::Folder), Ok(Entry::Folder), Ok(Entry::Missing)) => {
                let done = fs::rename(&at, &kept).and_then(|()| symlink(target(&name), &at));
                synced(&old);
                lines.push(match done {
                    Ok(()) => format!("{shown} now leads to /opt/pai/{name}; the old folder is kept aside for a return"),
                    Err(error) => format!("{shown} not linked to /opt/pai/{name}: {error}"),
                });
            }
            // Cut between the rename and the link.
            (Ok(Entry::Folder), Ok(Entry::Missing), Ok(Entry::Folder)) => {
                let done = symlink(target(&name), &at);
                synced(&old);
                lines.push(match done {
                    Ok(()) => format!(
                        "{shown} now leads to /opt/pai/{name} (its folder was already aside)"
                    ),
                    Err(error) => format!("{shown} not linked to /opt/pai/{name}: {error}"),
                });
            }
            (Ok(Entry::Folder), Ok(Entry::Folder), Ok(_)) => lines.push(format!(
                "{shown} left a real folder: a folder is already kept aside at {}",
                kept.strip_prefix(root).unwrap_or(&kept).display()
            )),
            (Ok(Entry::Folder), Ok(Entry::Link(_) | Entry::Other), _) => {
                lines.push(format!(
                    "{shown} left as it is: not a folder this move made"
                ));
            }
            (Err(error), _, _) | (_, Err(error), _) | (_, _, Err(error)) => {
                lines.push(format!("{shown} not linked: {error}"));
            }
            // No new home to lead to.
            (Ok(_), _, _) => {}
        }
    }
    lines
}

/// On a return, before anything old starts: each link [`forward`] made
/// taken away and its folder renamed back. A line for each change and each
/// folder left; none where nothing was linked. Never a refusal.
pub fn back(root: &Path) -> Vec<String> {
    let old = root.join(OLD);
    let mut lines = Vec::new();
    for name in names() {
        let shown = format!("/{OLD}/{name}");
        let (at, kept) = (old.join(&name), aside(&old, &name));
        match (entry(&at), entry(&kept)) {
            (Ok(Entry::Link(to)), Ok(Entry::Folder)) if to == target(&name) => {
                let done = fs::remove_file(&at).and_then(|()| fs::rename(&kept, &at));
                synced(&old);
                lines.push(match done {
                    Ok(()) => format!("{shown} is the old folder again"),
                    Err(error) => format!("{shown} not put back: {error}"),
                });
            }
            // Cut between taking the link away and the rename.
            (Ok(Entry::Missing), Ok(Entry::Folder)) => {
                let done = fs::rename(&kept, &at);
                synced(&old);
                lines.push(match done {
                    Ok(()) => format!("{shown} is the old folder again"),
                    Err(error) => format!("{shown} not put back: {error}"),
                });
            }
            (Ok(Entry::Link(to)), Ok(Entry::Missing)) if to == target(&name) => {
                lines.push(format!(
                    "{shown} left a link to /opt/pai/{name}: no old folder is kept aside to put back"
                ));
            }
            (Err(error), _) | (_, Err(error)) => {
                lines.push(format!("{shown} not put back: {error}"));
            }
            (_, Ok(Entry::Missing)) => {}
            (Ok(_), Ok(_)) => lines.push(format!(
                "{shown} left as it is: a folder is kept aside at {}, and {shown} is not this move's link",
                kept.strip_prefix(root).unwrap_or(&kept).display()
            )),
        }
    }
    lines
}

/// [`back`] before anything old starts, each line said. Called at every
/// old start, not only the return's first (#11548's rule; Reviewer 1 on
/// #11623): a retry past that step, or the held way back, must not start the
/// old programs through a link, where `lamp-<part>` is not. An `Err` while a
/// folder this move kept aside is still behind its link, so the return
/// retries instead of starting an old OS without its parts. A link with no
/// folder aside cannot be put back by waiting and does not hold the return.
pub fn back_before_old_starts(root: &Path) -> Result<(), String> {
    for line in back(root) {
        eprintln!("lamp-update: {line}");
    }
    let old = root.join(OLD);
    let behind: Vec<String> = names()
        .into_iter()
        .filter(|name| {
            matches!(entry(&old.join(name)), Ok(Entry::Link(to)) if to == target(name))
                && matches!(entry(&aside(&old, name)), Ok(Entry::Folder))
        })
        .map(|name| format!("/{OLD}/{name}"))
        .collect();
    if behind.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "old program folders still lead to /opt/pai, their own kept aside: {}",
            behind.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests;
