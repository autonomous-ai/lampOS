//! Installed static units covered by the updater binary itself. Require
//! its exact signed hash even for targets and slices outside the ordinary
//! channel's service attachments. Never approve arbitrary local unit text.
use super::graph::Graph;
use crate::{install, manifest, own, regular_file, rollout};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

// SHA-256s of os/deploy/product at ce53b5ad06^, plus the product folder of the
// workspace as it was at 0fc31b4f00 where different. Keep the complete,
// unnormalized bytes.
const PINS: &str = include_str!("original-units.txt");
const BAD: &str = "unverified product unit inventory";
type Triple = (&'static str, &'static str, &'static str);

fn rows() -> Result<Vec<(Triple, Vec<&'static str>)>, String> {
    let mut units: BTreeMap<_, _> = install::PRODUCT
        .iter()
        .copied()
        .filter(|(n, _)| n.starts_with("pai-") || *n == "pai.target" || *n == "pai.slice")
        .collect();
    let mut old = BTreeSet::new();
    let mut result = Vec::new();
    for line in PINS.lines() {
        let mut fields = line.split_ascii_whitespace();
        let from = fields.next().ok_or(BAD)?;
        let to = fields.next().ok_or(BAD)?;
        let text = units.remove(to).ok_or(BAD)?;
        let hashes: Vec<_> = fields.collect();
        if !old.insert(from)
            || hashes.is_empty()
            || hashes
                .iter()
                .any(|h| h.len() != 64 || !manifest::is_lower_hex(h))
        {
            return Err(BAD.into());
        }
        result.push(((from, to, text), hashes));
    }
    if !units.is_empty() {
        return Err(BAD.into());
    }
    Ok(result)
}

fn carried() -> Result<BTreeMap<&'static str, &'static str>, String> {
    let texts: BTreeMap<_, _> = rows()?
        .into_iter()
        .map(|((_, name, text), _)| (name, text))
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

/// A clean, complete product profile only. A partial image or local unit
/// edits need their own reviewed inputs. Recheck the map at graph staging.
pub fn originals(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let dir = root.join("etc/systemd/system");
    let mut approved = BTreeMap::new();
    for ((from, _, _), hashes) in rows()? {
        let data = regular_file::read(&dir.join(from), manifest::MOST_UNIT_BYTES)
            .map_err(|_| format!("missing or unsafe installed unit {from}"))?;
        if !hashes.contains(&manifest::sha256_hex(&data).as_str()) {
            return Err(format!("unrecognized installed unit {from}"));
        }
        approved.insert(from.into(), String::from_utf8(data).map_err(|_| BAD)?);
    }
    Ok(approved)
}

/// Capture only actual activation links, never infer enablement from the
/// packaged `[Install]` sections. Pass the recorded selection back on replay.
pub fn enabled(root: &Path) -> Result<Vec<String>, String> {
    let dir = root.join("etc/systemd/system");
    let names: BTreeSet<_> = rows()?.into_iter().map(|((old, _, _), _)| old).collect();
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

/// Generated companion units remain the caller's reviewed inputs.
pub fn graph<'a>(
    root: &Path,
    sequence: u64,
    previous: &[String],
    generated: &[(&'a str, &'a str, &'a str)],
) -> Result<Graph<'a>, String> {
    let mut units: Vec<_> = rows()?.into_iter().map(|(t, _)| t).collect();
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
    fn a_local_edit_is_never_approved_by_reading_it_back() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let dir = root.join("etc/systemd/system");
        fs::create_dir_all(&dir).unwrap();
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/21233/product");
        for ((from, _, _), _) in rows().unwrap() {
            fs::copy(shipped.join(format!("{from}.fixture")), dir.join(from)).unwrap();
        }
        assert_eq!(originals(&root).unwrap().len(), 61);
        let name = "lamp-voice.service";
        fs::write(dir.join(name), "local").unwrap();
        assert_eq!(
            originals(&root).unwrap_err(),
            format!("unrecognized installed unit {name}")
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
        symlink("../unrelated", dir.join("lamp-eyes.service")).unwrap();
        assert!(enabled(&root).is_err());
    }
}
