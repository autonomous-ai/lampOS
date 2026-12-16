//! A read-only check between stopping all writers and admitting either graph.
//! The enclosing tree verifier checks every file and its metadata. This second
//! check binds rows, tier ownership and face prints to each separate scope.
//! Do not call the product constructors here: they can import, rotate or repair.

use crate::manifest::hex;
use ring::hmac;
use rusqlite::{Connection, OpenFlags, types::ValueRef};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

type Check<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof {
    // Keys are transaction-specific HMACs, never directory names or person IDs.
    scopes: BTreeMap<String, Account>,
    days: Option<String>,
    mirror: Option<String>,
    faces: Option<String>,
}

impl Proof {
    /// Compare a live service after its first boot, never a copy transaction.
    /// Days::open reapplies the FTS5 secure-delete option. This can change
    /// search_data with identical person rows. Report that physical change
    /// separately. Presence, all scope receipts, tiers and face links must
    /// still agree. Commit, backup and withdrawal always use full equality.
    pub fn check_after_boot(&self, live: &Self) -> Result<bool, &'static str> {
        if self.days.is_some() != live.days.is_some() {
            return Err("days database presence changed");
        }
        let mut logical = live.clone();
        logical.days.clone_from(&self.days);
        if self != &logical {
            return Err("per-person, tier or face proof changed across reboot");
        }
        Ok(self.days != live.days)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Account {
    kept: u64,
    exchanges: u64,
    observations: u64,
    inactive: u64,
    related: u64,
    legacy_kept: u64,
    legacy_exchanges: u64,
    tier_records: u64,
    tier_facts: u64,
    prints: u64,
    digest: String,
}

struct Inventory {
    key: hmac::Key,
    rows: BTreeMap<String, (Account, hmac::Context)>,
}

// Length-prefix every field, including scope and table. Distinguish byte
// strings from text, integers from floats, and absent values from empty ones.
fn field(mac: &mut hmac::Context, bytes: &[u8]) {
    mac.update(&(bytes.len() as u64).to_be_bytes());
    mac.update(bytes);
}

impl Inventory {
    fn scope(&mut self, id: &str) -> Check<&mut (Account, hmac::Context)> {
        if !(1..=32).contains(&id.len())
            || !id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        {
            return Err("invalid memory scope".into());
        }
        let mut name = hmac::Context::with_key(&self.key);
        field(&mut name, b"scope");
        field(&mut name, id.as_bytes());
        let token = hex(name.sign().as_ref());
        Ok(self.rows.entry(token).or_insert_with(|| {
            let mut mac = hmac::Context::with_key(&self.key);
            field(&mut mac, b"personal store");
            field(&mut mac, id.as_bytes());
            (Account::default(), mac)
        }))
    }

    fn digest(&self, kind: &str, path: &Path) -> Check<String> {
        let mut mac = hmac::Context::with_key(&self.key);
        field(&mut mac, kind.as_bytes());
        let mut reader = regular(path)?;
        let mut buffer = [0; 16384];
        loop {
            let n = reader.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            mac.update(&buffer[..n]);
        }
        Ok(hex(mac.sign().as_ref()))
    }
}

fn regular(path: &Path) -> Check<File> {
    if !path.symlink_metadata()?.is_file() {
        return Err("expected regular file".into());
    }
    Ok(File::options()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)?)
}

fn directory(path: &Path) -> Check<bool> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        _ => Err("expected real directory".into()),
    }
}

fn present(path: &Path) -> Check<bool> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        _ => Err("expected regular file".into()),
    }
}

// All three stores use journal_mode=DELETE. A pending journal must be
// resolved by the old service first. Immutable avoids creating WAL/SHM files.
pub(crate) fn database(path: &Path) -> Check<Connection> {
    for suffix in ["-journal", "-wal", "-shm"] {
        let mut other = path.as_os_str().to_owned();
        other.push(suffix);
        if present(Path::new(&other))? {
            return Err("database awaiting recovery".into());
        }
    }
    if !present(path)? || path.metadata()?.len() == 0 {
        return Err("empty database".into());
    }
    let absolute = path.canonicalize()?;
    let raw = absolute.to_str().ok_or("invalid database path")?;
    let escaped = raw
        .replace('%', "%25")
        .replace('?', "%3F")
        .replace('#', "%23");
    let db = Connection::open_with_flags(
        format!("file:{escaped}?immutable=1"),
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;")?;
    if db.query_row("PRAGMA quick_check(1)", [], |row| row.get::<_, String>(0))? != "ok"
        || db.prepare("PRAGMA foreign_key_check")?.exists([])?
    {
        return Err("inconsistent database".into());
    }
    Ok(db)
}

fn rows(inv: &mut Inventory, db: &Connection, table: &str, select: &str) -> Check<()> {
    let mut statement = db.prepare(select)?;
    let columns = statement.column_count();
    let mut records = statement.query([])?;
    while let Some(row) = records.next()? {
        let id = row.get::<_, String>(0)?;
        let (account, mac) = inv.scope(&id)?;
        if table == "entries" {
            // SELECT person, kind, active, * FROM entries ...
            match (row.get::<_, String>(1)?.as_str(), row.get::<_, i64>(2)?) {
                (_, 0) => account.inactive += 1,
                ("kept", 1) => account.kept += 1,
                ("exchange", 1) => account.exchanges += 1,
                ("observation", 1) => account.observations += 1,
                _ => return Err("unsupported record".into()),
            }
        } else {
            account.related += 1;
        }
        field(mac, table.as_bytes());
        mac.update(&(columns as u64).to_be_bytes());
        for column in 0..columns {
            match row.get_ref(column)? {
                ValueRef::Null => mac.update(b"N"),
                ValueRef::Text(v) => {
                    mac.update(b"T");
                    field(mac, v);
                }
                ValueRef::Blob(v) => {
                    mac.update(b"B");
                    field(mac, v);
                }
                ValueRef::Integer(v) => {
                    mac.update(b"I");
                    mac.update(&v.to_be_bytes());
                }
                ValueRef::Real(v) => {
                    mac.update(b"R");
                    mac.update(&v.to_bits().to_be_bytes());
                }
            }
        }
    }
    Ok(())
}

fn days(inv: &mut Inventory, path: &Path) -> Check<String> {
    let db = database(path)?;
    if db.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))? > 1 {
        return Err("unsupported memory version".into());
    }
    rows(
        inv,
        &db,
        "people",
        "SELECT person,* FROM people ORDER BY rowid",
    )?;
    rows(
        inv,
        &db,
        "entries",
        "SELECT person,kind,active,* FROM entries ORDER BY rid",
    )?;
    // Optional tables accumulated over several releases. Include row links
    // using their owning entry, even when the row has no person column.
    for table in [
        "sessions",
        "jobs",
        "follow_ups",
        "event_days",
        "follow_up_offers",
        "speakers",
        "origins",
        "said_again",
        "nightly_items",
        "nightly_jobs",
        "nightly_weeks",
        "summary_jobs",
        "summaries",
        "nightly_forgets",
        "nightly_nights",
        "roles",
        "service_records",
        "service_records_forgot",
        "service_contacts",
        "app_facts",
        "history_unsent",
        "sources",
        "replacements",
    ] {
        if !db.table_exists(None, table)? {
            continue;
        }
        let select = match table {
            "history_unsent" => "SELECT scope,* FROM history_unsent ORDER BY rowid".into(),
            "sources" | "replacements" | "speakers" | "origins" | "said_again" | "app_facts"
            | "event_days" => {
                let key = match table {
                    "sources" => "child",
                    "replacements" => "newer",
                    _ => "rid",
                };
                format!(
                    "SELECT e.person,t.* FROM {table} t LEFT JOIN entries e ON e.rid=t.{key} ORDER BY t.rowid"
                )
            }
            _ => format!("SELECT person,* FROM {table} ORDER BY rowid"),
        };
        rows(inv, &db, table, &select)?;
    }
    // Global settings, the search index and future columns are also covered.
    inv.digest("days", path)
}

fn tiers(inv: &mut Inventory, root: &Path) -> Check<Option<String>> {
    if !directory(root)? {
        return Ok(None);
    }
    let mirror = root.join("mirror.sqlite3");
    let result = if present(&mirror)? {
        let db = database(&mirror)?;
        rows(
            inv,
            &db,
            "tier map",
            "SELECT scope,* FROM map ORDER BY rowid",
        )?;
        rows(
            inv,
            &db,
            "tier nights",
            "SELECT scope,* FROM nights ORDER BY rowid",
        )?;
        Some(inv.digest("mirror", &mirror)?)
    } else {
        None
    };
    for item in fs::read_dir(root)? {
        let item = item?;
        let name = item.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".sqlite3")) else {
            continue;
        };
        let path = item.path();
        if path == mirror {
            continue;
        }
        let db = database(&path)?;
        let owner: String = db.query_row("SELECT owner FROM meta WHERE one=1", [], |r| r.get(0))?;
        if owner != id {
            return Err("tier owner mismatch".into());
        }
        let key_path = root.join(format!("{id}.sqlite3.forget-key"));
        let mut key = [0; 32];
        let mut file = regular(&key_path)?;
        if file.metadata()?.len() != 32 {
            return Err("invalid tier key".into());
        }
        file.read_exact(&mut key)?;
        let check: String = db.query_row(
            "SELECT value FROM settings WHERE name='fingerprint_key_check'",
            [],
            |r| r.get(0),
        )?;
        if hex(hmac::sign(
            &hmac::Key::new(hmac::HMAC_SHA256, &key),
            b"memory-tiers fingerprint key check v1",
        )
        .as_ref())
            != check
        {
            return Err("tier key mismatch".into());
        }
        let digest = inv.digest("tier", &path)?;
        let (account, mac) = inv.scope(id)?;
        account.tier_records = db.query_row("SELECT count(*) FROM records", [], |r| r.get(0))?;
        account.tier_facts =
            db.query_row("SELECT count(*) FROM facts WHERE active=1", [], |r| {
                r.get(0)
            })?;
        field(mac, b"tier");
        field(mac, digest.as_bytes());
        field(mac, &key);
    }
    Ok(result)
}

fn legacy(inv: &mut Inventory, memory: &Path) -> Check<()> {
    for item in fs::read_dir(memory)? {
        let item = item?;
        if item.file_type()?.is_symlink() {
            return Err("unexpected link".into());
        }
        if !item.file_type()?.is_dir() || item.file_name() == "memory-tiers.d" {
            continue;
        }
        let name = item.file_name();
        let id = name.to_str().ok_or("invalid directory")?;
        let (account, mac) = inv.scope(id)?;
        let mut files = fs::read_dir(item.path())?.collect::<Result<Vec<_>, _>>()?;
        files.sort_by_key(|e| e.file_name());
        for file in files {
            let name = file.file_name();
            let name = name.to_str().ok_or("invalid filename")?;
            let kept = name == "kept.jsonl";
            let journal = name.starts_with("journal-") && name.ends_with(".jsonl");
            if !(kept || journal) {
                continue;
            }
            field(mac, name.as_bytes());
            let reader = regular(&file.path())?;
            if reader.metadata()?.len() > 64 * 1024 * 1024 {
                return Err("oversized import".into());
            }
            for line in BufReader::new(reader).split(b'\n') {
                let line = line?;
                field(mac, &line);
                if line.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                let value: serde_json::Value = serde_json::from_slice(&line)?;
                if value["id"]
                    .as_u64()
                    .is_none_or(|id| id == 0 || id >= i64::MAX as u64)
                    || value["at_unix_ms"].as_u64().is_none()
                {
                    return Err("invalid legacy record".into());
                }
                if kept && value["text"].is_string() {
                    account.legacy_kept += 1;
                } else if !kept && value["heard"].is_string() && value["said"].is_string() {
                    account.legacy_exchanges += 1;
                } else {
                    return Err("invalid legacy record".into());
                }
            }
        }
    }
    Ok(())
}

fn faces(inv: &mut Inventory, path: &Path) -> Check<String> {
    let mut data = Vec::new();
    regular(path)?.take(256 * 1024 + 1).read_to_end(&mut data)?;
    if data.len() > 256 * 1024 {
        return Err("oversized gallery".into());
    }
    let gallery: serde_json::Value = serde_json::from_slice(&data)?;
    let people = gallery["people"].as_array().ok_or("missing people")?;
    if gallery["version"].as_u64() != Some(1) || people.len() > 20 {
        return Err("unsupported gallery".into());
    }
    // Stable IDs already on disk have priority. Keep the legacy suffix
    // allocation identical to Eyes::with_stable_ids, even when a renamed
    // person and a new enrollment started with the same display name.
    let mut known = BTreeSet::new();
    for person in people {
        if let Some(id) = person["id"].as_str()
            && (!pai_msgs::known::is_person_id(id) || !known.insert(id.to_owned()))
        {
            return Err("ambiguous face association".into());
        }
    }
    let mut names = BTreeSet::new();
    let mut links = hmac::Context::with_key(&inv.key);
    field(&mut links, b"face links");
    field(&mut links, &data);
    for person in people {
        let name = person["name"].as_str().ok_or("missing name")?;
        let prints = person["prints"].as_array().ok_or("missing prints")?;
        let id = match &person["id"] {
            serde_json::Value::Null => {
                let taken = known.iter().map(String::as_str).collect::<Vec<_>>();
                let key = pai_msgs::known::unique_id(&pai_msgs::known::person_id(name), &taken);
                known.insert(key.clone());
                key
            }
            serde_json::Value::String(id) => id.clone(),
            _ => return Err("invalid person key".into()),
        };
        if !names.insert(name.to_lowercase())
            || !(1..=40).contains(&name.chars().count())
            || name.split_whitespace().collect::<Vec<_>>().join(" ") != name
            || !name.starts_with(char::is_alphabetic)
            || !name
                .chars()
                .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’'))
            || !matches!(
                person["tell_visits"],
                serde_json::Value::Null | serde_json::Value::Bool(_)
            )
            // Eyes decodes this optional score as f32. A malformed score
            // would cause the first open to repair the gallery without this face.
            || serde_json::from_value::<Option<f32>>(person["familiar"].clone())
                .map_or(true, |score| score.is_some_and(|v| !v.is_finite()))
            || person.get("aliases").is_some_and(|v| {
                v.as_array()
                    .is_none_or(|names| names.iter().any(|name| !name.is_string()))
            })
            || person["added_unix_s"].as_u64().is_none()
            || !(1..=5).contains(&prints.len())
            || prints.iter().any(|p| {
                p.as_array().is_none_or(|v| {
                    v.len() != 128
                        || v.iter()
                            .any(|x| x.as_f64().is_none_or(|y| !(y as f32).is_finite()))
                })
            })
        {
            return Err("ambiguous face association".into());
        }
        let (account, mac) = inv.scope(&id)?;
        account.prints = prints.len() as u64;
        field(&mut links, id.as_bytes());
        field(mac, b"enrollment");
        field(mac, &serde_json::to_vec(person)?);
    }
    Ok(hex(links.sign().as_ref()))
}

/// Caller holds the writer barrier over both trusted roots until comparison.
/// A new random secret is shared only between the checks of this transaction.
pub fn inspect(memory: &Path, eyes: &Path, secret: &[u8; 32]) -> Result<Proof, String> {
    // No OS/SQL/JSON diagnostic or file name can escape this boundary.
    inspect_private(memory, eyes, secret).map_err(|_| "per-person verification failed".into())
}

fn inspect_private(memory: &Path, eyes: &Path, secret: &[u8; 32]) -> Check<Proof> {
    let mut inv = Inventory {
        key: hmac::Key::new(hmac::HMAC_SHA256, secret),
        rows: BTreeMap::new(),
    };
    let mut proof = Proof {
        scopes: BTreeMap::new(),
        days: None,
        mirror: None,
        faces: None,
    };
    if directory(memory)? {
        let database = memory.join("memory-days.sqlite3");
        if present(&database)? {
            proof.days = Some(days(&mut inv, &database)?);
        }
        legacy(&mut inv, memory)?;
        proof.mirror = tiers(&mut inv, &memory.join("memory-tiers.d"))?;
    }
    if directory(eyes)? {
        let gallery = eyes.join("people.json");
        if present(&gallery)? {
            proof.faces = Some(faces(&mut inv, &gallery)?);
        }
    }
    for (token, (mut account, mac)) in inv.rows {
        account.digest = hex(mac.sign().as_ref());
        proof.scopes.insert(token, account);
    }
    Ok(proof)
}

#[cfg(test)]
mod tests;
