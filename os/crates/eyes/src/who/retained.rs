//! The pre-rename gallery is an offline backup. Avoid People::open here:
//! recovery or scoring must not rewrite other people's records on a forget.
use super::*;
use serde_json::Value;
use std::{collections::BTreeSet, fs};

pub(super) fn forget(live: &People, name: &str) -> Result<()> {
    if !live.path.ends_with("var/lib/pai-eyes/people.json") {
        return Ok(());
    }
    let dir = live.path.parent().unwrap().with_file_name("lampos-eyes");
    match fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Ok(m) if m.is_dir() => (),
        _ => return Err("invalid retained gallery directory".into()),
    }
    let file = dir.join("people.json");
    discard_unfinished(&file)?;
    let target = live.people.iter().find(|p| same_name(&p.name, name));
    let id = target.map(|p| {
        p.id.clone()
            .unwrap_or_else(|| pai_msgs::known::person_id(&p.name))
    });
    // A reused name alone must never erase a different stable identity.
    let matches = |other: &str, stored: Option<&str>| match &id {
        Some(id) => stored.map_or_else(|| pai_msgs::known::person_id(other) == *id, |s| s == id),
        None => false,
    };
    // A set-aside record can be the only copy, with no live gallery ID.
    // Never infer identity from a reused name when the keys disagree.
    let ambiguous = std::cell::Cell::new(false);
    let (_, unsearched) = forget_set_aside(&file, |other, _, stored| {
        if matches(other, stored) {
            return true;
        }
        if !same_name(other, name) {
            return false;
        }
        if id.is_none()
            && live.name_id_free(name)
            && stored.is_none_or(|key| key == pai_msgs::known::person_id(name))
        {
            return true;
        }
        ambiguous.set(true);
        false
    })?;
    if ambiguous.get() {
        return Err("ambiguous retained face".into());
    }
    if unsearched > 0 {
        return Err("retained face record unreadable".into());
    }
    // A pending photo has no ID. Confirmation keeps its print and a
    // subsequent rename carries the old name as an alias. An alias alone
    // is not evidence when another person has since taken that name.
    crate::photo::Unconfirmeds::forget_retained(&file, |pending, print| {
        let original = pai_msgs::known::person_id(pending);
        let claims = |p: &Person| {
            same_name(&p.name, pending)
                || p.id.as_ref() == Some(&original)
                || p.aliases.iter().any(|a| same_name(a, pending))
        };
        let Some(person) = target else {
            if same_name(pending, name) && live.people.iter().any(claims) {
                return Err(io::Error::other("pending name already claimed"));
            }
            return Ok(same_name(pending, name));
        };
        if !claims(person) {
            return Ok(false);
        }
        let exact = |p: &Person| p.prints.iter().any(|held| held == print);
        let mut owners = live.people.iter().filter(|p| claims(p) && exact(p));
        if let Some(owner) = owners.next() {
            if owners.next().is_some() {
                return Err(io::Error::other("ambiguous retained photo"));
            }
            return Ok(std::ptr::eq(owner, person));
        }
        // A later enrolment may have replaced all prints. Require both
        // the original by-name ID and an uncontested name in that case.
        if matches(pending, None) && live.people.iter().filter(|p| claims(p)).count() == 1 {
            return Ok(true);
        }
        Err(io::Error::other("unknown retained photo owner"))
    })?;
    File::open(&dir)?.sync_all()?;
    match fs::symlink_metadata(&file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Ok(m) if m.is_file() && m.nlink() == 1 && m.len() <= MOST_FILE_BYTES => (),
        _ => return Err("invalid retained gallery".into()),
    }
    let mut value: Value = serde_json::from_slice(&fs::read(&file)?)?;
    if value["version"] != 1 {
        return Err("unsupported retained gallery".into());
    }
    let list = value["people"]
        .as_array_mut()
        .ok_or("missing retained faces")?;
    // Match the allocation order used by with_stable_ids and the updater.
    // If removing a record frees a base ID, preserve any occupied suffix.
    let mut taken = BTreeSet::new();
    for record in list.iter() {
        if !record["id"].is_null() {
            let key = record["id"].as_str().ok_or("invalid retained ID")?;
            if !pai_msgs::known::is_person_id(key) || !taken.insert(key.to_owned()) {
                return Err("ambiguous retained ID".into());
            }
        }
    }
    let mut changed = false;
    let mut remove = None;
    for (i, record) in list.iter_mut().enumerate() {
        let other = record["name"].as_str().ok_or("invalid retained face")?;
        if record["id"].is_null() {
            let base = pai_msgs::known::person_id(other);
            let ids = taken.iter().map(String::as_str).collect::<Vec<_>>();
            let assigned = pai_msgs::known::unique_id(&base, &ids);
            taken.insert(assigned.clone());
            if assigned != base {
                record["id"] = Value::String(assigned);
            }
        }
        if matches(record["name"].as_str().unwrap(), record["id"].as_str()) {
            remove = Some(i);
        } else if target.is_none()
            && let Some(aliases) = record.get_mut("aliases").and_then(Value::as_array_mut)
        {
            let before = aliases.len();
            aliases.retain(|a| !a.as_str().is_some_and(|s| same_name(s, name)));
            changed |= before != aliases.len();
        }
    }
    if let Some(i) = remove {
        list.remove(i);
        changed = true;
    }
    if changed {
        let (tmp, mut out) = repair_file(&file)?;
        out.write_all(&serde_json::to_vec(&value)?)?;
        out.sync_all()?;
        fs::rename(tmp, &file)?;
    }
    File::open(dir)?.sync_all()?;
    Ok(())
}
