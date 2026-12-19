//! The reviewed name pairs select packaged replacements. Historical static
//! files are inputs to the rollback journal only, never replacement payloads.
use super::graph::Graph;
use crate::{install, manifest, own, rollout};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    os::unix::fs::MetadataExt,
    path::Path,
};

const PAIRS: &str = include_str!("original-units.txt");
const BAD: &str = "unverified product unit inventory";
/// The old names of product units added after build 21233 (#10152: the eyes'
/// camera helper, resident on the bus in place of its socket and template).
/// No lamp has a unit of that name, so the move adds each
/// ([`super::graph::Graph::adding_unit`]): its file and its link into the
/// target, both withdrawn by a return. 21233's camera socket and template
/// have no new unit: the move leaves them as they are, as a round leaves a
/// unit its build no longer carries.
pub(super) const ADDED: &[&str] = &["lamp-eyes-camera-helper.service"];
type Triple = (&'static str, &'static str, &'static str);

pub(super) fn rows() -> Result<Vec<Triple>, String> {
    let mut units: BTreeMap<_, _> = install::PRODUCT
        .iter()
        .copied()
        .filter(|(n, _)| n.starts_with("pai-") || *n == "pai.target" || *n == "pai.slice")
        .collect();
    let mut old = BTreeSet::new();
    let mut result = Vec::new();
    for line in PAIRS.lines() {
        let mut fields = line.split_ascii_whitespace();
        let from = fields.next().ok_or(BAD)?;
        let to = fields.next().ok_or(BAD)?;
        let text = units.remove(to).ok_or(BAD)?;
        if !old.insert(from) || fields.next().is_some() {
            return Err(BAD.into());
        }
        result.push((from, to, text));
    }
    if !units.is_empty() {
        return Err(BAD.into());
    }
    Ok(result)
}

fn carried() -> Result<BTreeMap<&'static str, &'static str>, String> {
    let texts: BTreeMap<_, _> = rows()?
        .into_iter()
        .map(|(_, name, text)| (name, text))
        .collect();
    Ok(texts
        .iter()
        .filter_map(|(&name, &text)| {
            let included = match crate::companion::kind(name) {
                Some(_) => {
                    crate::companion::part(name, text, |id| texts.get(id).copied()).is_some()
                }
                None => {
                    manifest::is_unit_name(name)
                        && (crate::unit::program(text).is_some()
                            || crate::unit::linked(text).is_some())
                }
            };
            included.then_some((name, text))
        })
        .collect())
}

/// Use after signature verification, under the updater lock. This checks
/// version binding, not cohort admission or the final grant after quiet.
pub fn verify_release(build: &manifest::Manifest, running: &[u8]) -> Result<(), String> {
    rollout::check_policy(build)?;
    if !rollout::renamed(build)
        || running.is_empty()
        || !build.files.iter().any(|f| {
            f.name == own::BINARY
                && f.size == running.len() as u64
                && f.sha256 == manifest::sha256_hex(running)
        })
    {
        return Err(BAD.into());
    }
    let models = install::models()?;
    if models.len() != build.models.len()
        || !models.iter().all(|m| {
            build.models.iter().any(|signed| {
                signed.path == m.path && signed.bytes == m.bytes && signed.sha256 == m.sha256
            })
        })
    {
        return Err("model inventory differs from signed updater".into());
    }
    let mut inventory = carried()?;
    for unit in build
        .units
        .iter()
        .filter(|u| u.lamp == manifest::PRODUCT_LAMP)
    {
        let name = unit.on_lamp();
        let text = inventory.remove(name.as_str()).ok_or(BAD)?;
        if unit.size != text.len() as u64 || unit.sha256 != manifest::sha256_hex(text.as_bytes()) {
            return Err(BAD.into());
        }
    }
    if !inventory.is_empty() {
        return Err(BAD.into());
    }
    Ok(())
}

// Check metadata and read through the very same descriptor. Production
// uses / as the root. A disposable fixture uses its own root's owner.
fn original(dir: &std::os::fd::OwnedFd, name: &str, owner: u32) -> Result<Option<String>, String> {
    use rustix::fs::{Mode, OFlags, openat};
    let invalid = || format!("missing or unsafe installed unit {name}");
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = match openat(dir, name, flags, Mode::empty()) {
        Ok(fd) => fs::File::from(fd),
        Err(rustix::io::Errno::NOENT)
            if matches!(name, "lampos.slice" | "lamp-region.path") || ADDED.contains(&name) =>
        {
            return Ok(None);
        }
        Err(_) => return Err(invalid()),
    };
    let meta = file.metadata().map_err(|_| invalid())?;
    if !meta.is_file()
        || meta.uid() != owner
        || meta.mode() & 0o022 != 0
        || meta.len() == 0
        || meta.len() > manifest::MOST_UNIT_BYTES
    {
        return Err(invalid());
    }
    let mut text = String::new();
    file.take(manifest::MOST_UNIT_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|_| invalid())?;
    if text.len() as u64 != meta.len() {
        return Err(invalid());
    }
    Ok(Some(text))
}

pub fn originals(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut errors = Vec::new();
    let units = inspect_originals(root, &mut errors)?;
    match errors.into_iter().next() {
        Some(why) => Err(why),
        None => Ok(units),
    }
}

pub(super) fn inspect_originals(
    root: &Path,
    errors: &mut Vec<String>,
) -> Result<BTreeMap<String, String>, String> {
    let owner = fs::symlink_metadata(root).map_err(|_| BAD)?.uid();
    let dir = pai_bus::files::dir(&root.join("etc/systemd/system")).map_err(|_| BAD)?;
    let mut approved = BTreeMap::new();
    for (from, _, _) in rows()? {
        match original(&dir, from, owner) {
            Ok(Some(text)) => {
                approved.insert(from.into(), text);
            }
            Ok(None) => (),
            Err(why) => errors.push(why),
        }
    }
    Ok(approved)
}

/// Capture only actual activation links, never infer enablement from the
/// packaged `[Install]` sections. Pass the recorded selection back on replay.
pub fn enabled(root: &Path) -> Result<Vec<String>, String> {
    let dir = root.join("etc/systemd/system");
    let names: BTreeSet<_> = rows()?.into_iter().map(|(old, _, _)| old).collect();
    let mut result = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|_| BAD)? {
        let entry = entry.map_err(|_| BAD)?;
        let folder = entry.file_name().into_string().map_err(|_| BAD)?;
        if ![".wants", ".requires", ".upholds"]
            .iter()
            .any(|suffix| folder.ends_with(suffix))
        {
            continue;
        }
        if !entry.file_type().map_err(|_| BAD)?.is_dir() {
            return Err(BAD.into());
        }
        for child in fs::read_dir(entry.path()).map_err(|_| BAD)? {
            let child = child.map_err(|_| BAD)?;
            let name = child.file_name().into_string().map_err(|_| BAD)?;
            if !names.contains(name.as_str()) {
                if folder.starts_with("lampos.target.") {
                    return Err(format!("unknown product activation {name}"));
                }
                continue;
            }
            let dest = fs::read_link(child.path()).map_err(|_| BAD)?;
            if dest != Path::new("..").join(&name)
                && dest != Path::new("/etc/systemd/system").join(&name)
            {
                return Err(BAD.into());
            }
            result.push(format!("{folder}/{name}"));
        }
    }
    result.sort();
    Ok(result)
}

pub(super) fn validate_activation(
    previous: &[String],
    generated: &[(&str, &str, &str)],
) -> Result<(), String> {
    let mut units: Vec<(&str, &str, &str)> = rows()?;
    units.extend_from_slice(generated);
    let links: Vec<_> = previous.iter().map(String::as_str).collect();
    crate::unit::activation::plan(&units, &links)?;
    Ok(())
}

/// Generated companion units remain the caller's reviewed inputs.
pub fn graph<'a>(
    root: &Path,
    sequence: u64,
    previous: &[String],
    generated: &[(&'a str, &'a str, &'a str)],
) -> Result<Graph<'a>, String> {
    let mut units: Vec<_> = rows()?;
    units.extend_from_slice(generated);
    let links: Vec<_> = previous.iter().map(String::as_str).collect();
    Graph::new(root, sequence, &units, &links)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    #[test]
    fn embedded_and_published_units_and_updater_are_one_release() {
        let binary = b"confirmed updater";
        let mut build: manifest::Manifest = serde_json::from_value(serde_json::json!({
            "schema":1, "channel":"lamp-voice","sequence":19, "commit":"a".repeat(40),
            "files_url":"https://example.org/", "files":[{"name":"lamp-update",
            "size":binary.len(),"sha256":manifest::sha256_hex(binary)}],
            "units":[], "min_updater":17, "rollout_bps":1000
        }))
        .unwrap();
        for (name, text) in carried().unwrap() {
            build.units.push(manifest::Unit {
                lamp: manifest::PRODUCT_LAMP.into(),
                unit: manifest::manifest_name(name),
                sha256: manifest::sha256_hex(text.as_bytes()),
                size: text.len() as u64,
            });
        }
        assert!(verify_release(&build, binary).is_err());
        build.models = install::models().unwrap();
        verify_release(&build, binary).unwrap();
        let mut edited = build.clone();
        edited.models[0].bytes += 1;
        assert!(verify_release(&edited, binary).is_err());
        assert!(verify_release(&build, b"other updater").is_err());
        let mut wrong = build.clone();
        wrong.units[0].size += 1;
        assert!(verify_release(&wrong, binary).is_err());
        build.units.pop();
        assert!(verify_release(&build, binary).is_err());
    }

    #[test]
    fn unsafe_originals_are_refused_without_replacing_them() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let dir = root.join("etc/systemd/system");
        fs::create_dir_all(&dir).unwrap();
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/21233/product");
        for (from, _, _) in rows().unwrap() {
            if ADDED.contains(&from) {
                continue;
            }
            fs::copy(shipped.join(format!("{from}.fixture")), dir.join(from)).unwrap();
        }
        // The camera helper's 21233 socket and template are no original:
        // never read, so never refused or kept (#10152).
        for left in crate::migration::host::tests::LEFT_AS_FOUND {
            fs::copy(shipped.join(format!("{left}.fixture")), dir.join(left)).unwrap();
        }
        let found = originals(&root).unwrap();
        assert_eq!(found.len(), 59);
        assert!(!found.keys().any(|name| name.contains("eyes-camera")));
        use std::os::unix::fs::{PermissionsExt, symlink};
        let name = "lamp-voice.service";
        let path = dir.join(name);
        let descriptor = pai_bus::files::dir(&dir).unwrap();
        let meta = fs::metadata(&path).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert!(original(&descriptor, name, meta.uid() ^ 1).is_err());
        for mode in [0o664, 0o646] {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            assert!(originals(&root).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
            assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, mode);
        }
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        for size in [0, manifest::MOST_UNIT_BYTES + 1] {
            fs::File::create(&path).unwrap().set_len(size).unwrap();
            assert!(originals(&root).is_err());
            assert_eq!(fs::metadata(&path).unwrap().len(), size);
        }
        fs::remove_file(&path).unwrap();
        symlink("lamp-body.service", &path).unwrap();
        assert!(originals(&root).is_err());
        assert_eq!(
            fs::read_link(&path).unwrap(),
            Path::new("lamp-body.service")
        );
    }

    #[test]
    fn the_embedded_product_plans_with_only_the_previously_enabled_links() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let dir = root.join("etc/systemd/system/lampos.target.wants");
        fs::create_dir_all(&dir).unwrap();
        symlink("../lamp-voice.service", dir.join("lamp-voice.service")).unwrap();
        let links = enabled(&root).unwrap();
        assert_eq!(links, ["lampos.target.wants/lamp-voice.service"]);
        graph(&root, 1, &links, &[]).unwrap();
        let unknown = dir.join("lamp-unlisted.service");
        symlink("../lamp-unlisted.service", &unknown).unwrap();
        assert!(enabled(&root).is_err());
        fs::remove_file(unknown).unwrap();
        assert!(
            graph(
                &root,
                1,
                &["unknown.target.wants/lamp-voice.service".into()],
                &[]
            )
            .is_err()
        );
        symlink("../unrelated", dir.join("lamp-eyes.service")).unwrap();
        assert!(enabled(&root).is_err());
    }
}
