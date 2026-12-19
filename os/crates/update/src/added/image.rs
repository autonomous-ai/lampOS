//! Product paths and slices have no executable of their own. They travel
//! inside the signed updater, outside the service attachment format.
use super::{UNITS, wants};
use crate::{install, manifest::Manifest, own, records::Switching, round::Config};
use std::{collections::BTreeMap, fs, io, path::Path};

pub(crate) fn text(name: &str) -> Option<&'static str> {
    if !(name == "pai.slice"
        || name.starts_with("pai-") && (name.ends_with(".slice") || name.ends_with(".path")))
    {
        return None;
    }
    install::PRODUCT
        .iter()
        .find_map(|(unit, text)| (*unit == name).then_some(*text))
}

fn absent(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

pub(crate) fn collect(config: &Config, build: &Manifest, adding: &mut BTreeMap<String, String>) {
    let dir = config.on(&config.units);
    if !crate::rollout::renamed(build)
        || !fs::symlink_metadata(dir.join("pai.target")).is_ok_and(|m| m.is_file())
        || fs::symlink_metadata(dir.join("lampos.target")).is_ok_and(|m| m.is_file())
    {
        return;
    }
    let mut missing = install::PRODUCT
        .iter()
        .filter(|(name, _)| text(name).is_some() && absent(&dir.join(name)))
        .peekable();
    if missing.peek().is_none() {
        return;
    }
    let Some(updater) = build.files.iter().find(|file| file.name == own::BINARY) else {
        return;
    };
    // Checking update/current alone would allow the still-running old
    // process to contribute its own table after a link switch.
    #[cfg(target_os = "linux")]
    let exe = std::path::PathBuf::from("/proc/self/exe");
    #[cfg(not(target_os = "linux"))]
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if !fs::metadata(&exe).is_ok_and(|m| m.len() == updater.size)
        || !crate::round::file_sha256(&exe).is_ok_and(|hash| hash == updater.sha256)
    {
        return;
    }
    for &(name, contents) in missing {
        adding.insert(name.to_owned(), contents.to_owned());
    }
}

// Keep inherited links out of the undo list, including relative links
// left dangling by an older installation.
pub(crate) fn plan(config: &Config, name: &str) -> Result<Vec<String>, String> {
    let contents = text(name).ok_or("unknown image unit")?;
    if !absent(&config.on(&config.units).join(name)) {
        return Err(format!("{name} is no longer absent"));
    }
    if !install::enabled().iter().any(|unit| unit == name) {
        return Ok(Vec::new());
    }
    let mut missing = Vec::new();
    for link in wants(name, contents)? {
        let path = config.on(&link);
        let parent = path.parent().ok_or("missing link parent")?;
        if !absent(parent) && !fs::symlink_metadata(parent).is_ok_and(|m| m.is_dir()) {
            return Err(format!("unsafe enablement folder for {name}"));
        }
        if absent(&path) {
            missing.push(link);
        } else if !points_to(&path, name) {
            return Err(format!("unexpected enablement for {name}"));
        }
    }
    Ok(missing)
}

fn points_to(path: &Path, name: &str) -> bool {
    fs::read_link(path)
        .is_ok_and(|dest| dest == Path::new(UNITS).join(name) || dest == Path::new("..").join(name))
}

pub(crate) fn enabled(config: &Config, name: &str) -> bool {
    text(name).is_some_and(|contents| {
        wants(name, contents).is_ok_and(|links| {
            !links.is_empty() && links.iter().all(|link| points_to(&config.on(link), name))
        })
    })
}

pub(crate) fn installed(path: &Path, contents: &str) -> bool {
    crate::regular_file::read(path, contents.len() as u64)
        .is_ok_and(|bytes| bytes == contents.as_bytes())
}

pub(crate) fn created_link(path: &Path, name: &str) -> bool {
    path.parent()
        .is_some_and(|dir| fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()))
        && fs::read_link(path).is_ok_and(|dest| dest == Path::new(UNITS).join(name))
}

// Only an addition can reference these names. It never owns an executable
// link, and may have inherited some or all of the install links.
pub(crate) fn valid_addition(entry: &Switching) -> bool {
    let Some(contents) = text(&entry.unit) else {
        return false;
    };
    let Some(added) = &entry.added else {
        return false;
    };
    added.image_stage.as_deref().is_some_and(valid_stage)
        && !entry.was_active
        && entry.link.is_none()
        && added.link.is_none()
        && wants(&entry.unit, contents).is_ok_and(|mut allowed| {
            added.wants.iter().all(|link| {
                let Some(i) = allowed.iter().position(|path| path == link) else {
                    return false;
                };
                allowed.swap_remove(i);
                true
            })
        })
}

// Keep a second name for each published inode until the journal clears.
// linkat without SYMLINK_FOLLOW links the symlink itself. It never replaces
// a local winner and its inode cannot be recycled while the stage exists.
const PREFIX: &str = ".lamp-update-image-";

fn valid_stage(name: &str) -> bool {
    name.strip_prefix(PREFIX).is_some_and(|suffix| {
        suffix.len() == 12 && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

pub(crate) fn stage(
    config: &Config,
    name: &str,
    added: &mut crate::records::Added,
) -> io::Result<tempfile::TempDir> {
    use crate::records::{sync_folder, write_whole};
    use std::os::unix::fs::PermissionsExt;
    let dir = config.on(UNITS);
    let stage = tempfile::Builder::new()
        .prefix(PREFIX)
        .rand_bytes(12)
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(&dir)?;
    let contents = text(name).ok_or_else(|| io::Error::other("unknown image unit"))?;
    write_whole(&stage.path().join("unit"), contents.as_bytes(), 0o644)?;
    for i in 0..added.wants.len() {
        std::os::unix::fs::symlink(
            Path::new(UNITS).join(name),
            stage.path().join(i.to_string()),
        )?;
    }
    sync_folder(stage.path())?;
    sync_folder(&dir)?;
    added.image_stage = Some(
        stage
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
    );
    Ok(stage)
}

fn directory(config: &Config, added: &crate::records::Added) -> Option<std::path::PathBuf> {
    let name = added
        .image_stage
        .as_deref()
        .filter(|name| valid_stage(name))?;
    let dir = config.on(UNITS).join(name);
    fs::symlink_metadata(&dir)
        .is_ok_and(|m| m.is_dir())
        .then_some(dir)
}

pub(crate) fn publish(
    config: &Config,
    name: &str,
    added: &crate::records::Added,
) -> io::Result<()> {
    use rustix::fs::{AtFlags, CWD, linkat};
    let stage = directory(config, added).ok_or_else(|| io::Error::other("missing image stage"))?;
    let place = |source: &str, dest: &Path| -> io::Result<()> {
        let folder = dest
            .parent()
            .ok_or_else(|| io::Error::other("missing unit folder"))?;
        fs::create_dir_all(folder)?;
        if !fs::symlink_metadata(folder)?.is_dir() {
            return Err(io::Error::other("invalid unit folder"));
        }
        linkat(CWD, stage.join(source), CWD, dest, AtFlags::empty())?;
        crate::records::sync_folder(folder)
    };
    for (i, link) in added.wants.iter().enumerate() {
        place(&i.to_string(), &config.on(link))?;
    }
    place("unit", &config.on(UNITS).join(name))
}

pub(crate) fn owns(config: &Config, added: &crate::records::Added, path: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Some(dir) = directory(config, added) else {
        return false;
    };
    let key = added
        .wants
        .iter()
        .position(|link| link == path)
        .map_or_else(|| "unit".into(), |i| i.to_string());
    let Ok(source) = fs::symlink_metadata(dir.join(key)) else {
        return false;
    };
    fs::symlink_metadata(config.on(path))
        .is_ok_and(|dest| (dest.dev(), dest.ino()) == (source.dev(), source.ino()))
}

pub(crate) fn clear(config: &Config, added: &crate::records::Added) {
    if let Some(dir) = directory(config, added) {
        for i in 0..added.wants.len() {
            let _ = fs::remove_file(dir.join(i.to_string()));
        }
        let _ = fs::remove_file(dir.join("unit"));
        let _ = fs::remove_dir(dir);
    }
}
