//! The public launcher follows the Tasks store. The namespace hook is a
//! separate regular file. Never follow a public link into a writable home.
use super::path;
use crate::harness_install::launcher::{Pinned, Scratch, rewrite};
use crate::{install::HARNESS, records};
use std::{
    fs, io,
    os::unix::fs::{MetadataExt, symlink},
    path::Path,
};

const OLD: &str = "/var/lib/lampos-tasks/.local/bin/harness";
const NEW: &str = "/var/lib/pai-tasks/.local/bin/harness";
const TEMP: &str = ".pai-migration-harness";
const BAD: &str = "unverified public Harness link";

fn target(root: &Path, link: &Path) -> Result<Option<bool>, String> {
    let meta = match fs::symlink_metadata(link) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result.map_err(|_| BAD)?,
    };
    let owner = fs::symlink_metadata(root).map_err(|_| BAD)?;
    if !meta.is_symlink()
        || meta.uid() != owner.uid()
        || meta.gid() != owner.gid()
        || meta.nlink() != 1
    {
        return Err(BAD.into());
    }
    match fs::read_link(link).map_err(|_| BAD)?.as_os_str().to_str() {
        Some(OLD) => Ok(Some(false)),
        Some(NEW) => Ok(Some(true)),
        _ => Err(BAD.into()),
    }
}

pub(super) fn capture(root: &Path) -> Result<bool, String> {
    let link = path(root, HARNESS, false)?;
    if target(root, &link.with_file_name(TEMP))?.is_some() {
        return Err(BAD.into());
    }
    match target(root, &link)? {
        None => Ok(false),
        Some(false) => Ok(true),
        Some(true) => Err(BAD.into()),
    }
}

// A cut can leave a staged link in either direction. Only the opposite
// of the live target is a possible pending rename under the writer fence.
pub(super) fn switch(root: &Path, present: bool, forward: bool) -> Result<(), String> {
    let link = path(root, HARNESS, false)?;
    let temp = link.with_file_name(TEMP);
    let staged = target(root, &temp)?;
    let live = target(root, &link)?;
    if !present {
        return if staged.is_none() && live.is_none() {
            Ok(())
        } else {
            Err(BAD.into())
        };
    }
    let current = live.ok_or(BAD)?;
    if staged == live {
        return Err(BAD.into());
    }
    if current == forward {
        if staged.is_some() {
            fs::remove_file(&temp).map_err(|_| BAD)?;
        }
    } else {
        if staged.is_none() {
            symlink(if forward { NEW } else { OLD }, &temp).map_err(|_| BAD)?;
        }
        if target(root, &temp)? != Some(forward) || target(root, &link)? != live {
            return Err(BAD.into());
        }
        fs::rename(&temp, &link).map_err(|_| BAD)?;
    }
    records::sync_parent(&link).map_err(|_| BAD)?;
    if target(root, &link)? != Some(forward) {
        return Err(BAD.into());
    }
    Ok(())
}

// Keep only the bounded launcher in the private job receipt. Use the same
// descriptor checks for the read as for publication, returning identical
// bytes so there is no write before the store seal has been checked.
pub(in crate::migration::host) fn snapshot(root: &Path) -> Result<String, String> {
    let mut saved = None;
    rewrite(&root.join(&NEW[1..]), Scratch::Reserve, |text| {
        if text
            .lines()
            .any(|line| line.trim_start().starts_with("exec "))
        {
            saved = Some(text.to_owned());
        }
        saved.clone()
    })
    .map_err(|_| BAD)?;
    saved.ok_or_else(|| BAD.into())
}

// Even a version probe can regenerate this installer-owned script.
// Restore just this file before pinning the live tree for the return move.
pub(in crate::migration::host) fn launcher(
    root: &Path,
    original: &str,
    forward: bool,
) -> Result<(), String> {
    let moved = original.replace("/var/lib/lampos-tasks/", "/var/lib/pai-tasks/");
    let result = rewrite(
        &root.join(&NEW[1..]),
        Scratch::Move {
            original,
            moved: &moved,
        },
        |text| {
            if forward {
                (text == original || text == moved).then(|| moved.clone())
            } else {
                Some(original.to_owned())
            }
        },
    )
    .map_err(|_| BAD)?;
    if forward && result == Pinned::Missing {
        return Err(BAD.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_before_publication_can_finish_or_reverse() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let link = path(root, HARNESS, true).unwrap();
        let stage = link.with_file_name(TEMP);
        symlink(OLD, &link).unwrap();
        assert!(capture(root).unwrap());
        for forward in [true, false] {
            let next = if forward { NEW } else { OLD };
            symlink(next, &stage).unwrap();
            switch(root, true, !forward).unwrap();
            assert!(!stage.is_symlink());
            symlink(next, &stage).unwrap();
            for _ in 0..2 {
                switch(root, true, forward).unwrap();
                assert_eq!(fs::read_link(&link).unwrap(), Path::new(next));
                assert!(!stage.is_symlink());
            }
        }
        assert!(capture(root).unwrap());
    }

    #[test]
    fn absent_or_foreign_launcher_is_never_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let link = path(root, HARNESS, true).unwrap();
        assert!(!capture(root).unwrap());
        switch(root, false, true).unwrap();
        assert!(!link.is_symlink());
        symlink(OLD, &link).unwrap();
        assert!(switch(root, false, true).is_err());
        let stage = link.with_file_name(TEMP);
        fs::write(&stage, b"foreign").unwrap();
        assert!(switch(root, true, true).is_err());
        assert_eq!(fs::read(&stage).unwrap(), b"foreign");
        fs::remove_file(&stage).unwrap();
        fs::remove_file(&link).unwrap();
        symlink("/var/lib/lampos-tasks//.local/bin/harness", &link).unwrap();
        assert!(capture(root).is_err());
        assert!(switch(root, true, false).is_err());
    }
}
