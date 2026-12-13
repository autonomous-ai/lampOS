//! The manager-owned fixture creation transaction and retained ledger.
use super::*;
use lamp_schedule::{engine::Persistence, protocol::Guard, store::Store, time::When};
use rustix::fs::{self as unix, AtFlags, FlockOperation, Mode, OFlags};
use serde::{Deserialize, Serialize};
use std::{fs::File, io::Read, os::unix::fs::MetadataExt, path::Component};

const STAGE: &str = "/var/lib/ee9784-ab/receipts";
const LOCK: &str = "/run/ee9784-ab-putback.lock";
const LABEL: &str = "Time to drink some water.";
const SECONDS: u64 = 450;
const LIMIT: usize = 64;

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Ledger {
    version: u8,
    generation: String,
    records: Vec<Record>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Record {
    store: String,
    key: String,
    revision: u64,
    seconds: u64,
    outcome: Outcome,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
enum Outcome {
    Pending,
    Owned {
        id: u64,
        delivery: u64,
        due_unix_ms: u64,
    },
    Cancelling {
        id: u64,
        delivery: u64,
        due_unix_ms: u64,
        cancel_revision: u64,
        cancel_key: String,
    },
    Done {
        id: u64,
        delivery: u64,
        due_unix_ms: u64,
        completed_revision: u64,
    },
}

fn load(store: &impl Persistence, generation: &str) -> Result<Ledger, Incomplete> {
    let mut ledger = match store.load().map_err(|_| Incomplete::Storage)? {
        None => Ledger {
            version: 2,
            generation: generation.into(),
            records: Vec::new(),
        },
        Some(bytes) if bytes.len() <= 65536 => {
            serde_json::from_slice(&bytes).map_err(|_| Incomplete::Storage)?
        }
        Some(_) => return Err(Incomplete::Storage),
    };
    if !matches!(ledger.version, 1 | 2)
        || ledger.generation != generation
        || ledger.records.len() > LIMIT
    {
        return Err(Incomplete::Storage);
    }
    let mut keys = std::collections::BTreeSet::new();
    for record in &ledger.records {
        if !hex32(&record.store)
            || !hex32(&record.key)
            || record.seconds != SECONDS
            || !keys.insert(&record.key)
            || (ledger.version == 1
                && !matches!(record.outcome, Outcome::Pending | Outcome::Owned { .. }))
        {
            return Err(Incomplete::Storage);
        }
        match &record.outcome {
            Outcome::Pending => {}
            Outcome::Owned {
                id,
                delivery,
                due_unix_ms,
            } => {
                if *id == 0 || *delivery != 1 || *due_unix_ms == 0 {
                    return Err(Incomplete::Storage);
                }
            }
            Outcome::Cancelling {
                id,
                delivery,
                due_unix_ms,
                cancel_revision,
                cancel_key,
            } => {
                if *id == 0
                    || *delivery != 1
                    || *due_unix_ms == 0
                    || *cancel_revision <= record.revision
                    || !hex32(cancel_key)
                {
                    return Err(Incomplete::Storage);
                }
            }
            Outcome::Done {
                id,
                delivery,
                due_unix_ms,
                completed_revision,
            } => {
                if *completed_revision <= record.revision
                    || (!(*id == 0 && *delivery == 0 && *due_unix_ms == 0)
                        && (*id == 0 || *delivery != 1 || *due_unix_ms == 0))
                {
                    return Err(Incomplete::Storage);
                }
            }
        }
    }
    ledger.version = 2;
    Ok(ledger)
}

fn save(store: &mut impl Persistence, ledger: &Ledger) -> Result<(), Incomplete> {
    let bytes = serde_json::to_vec(ledger).map_err(|_| Incomplete::Storage)?;
    if bytes.len() > 65536 {
        return Err(Incomplete::Storage);
    }
    store.commit(&bytes).map_err(|_| Incomplete::Storage)
}

fn create(
    store: &mut impl Persistence,
    generation: &str,
    key: &str,
    mut rpc: impl FnMut(Request) -> Result<Value, Incomplete>,
) -> Result<Observation, Incomplete> {
    if !hex32(generation) || !hex32(key) {
        return Err(Incomplete::Input);
    }
    let mut ledger = load(store, generation)?;
    if ledger.records.len() >= LIMIT
        || ledger
            .records
            .iter()
            .any(|r| r.key == key || !matches!(r.outcome, Outcome::Owned { .. }))
    {
        return Err(Incomplete::Storage);
    }
    let status = rpc(Request::Status {})?;
    let store_id = status["store_id"]
        .as_str()
        .filter(|s| hex32(s))
        .ok_or(Incomplete::Snapshot)?;
    let intent = Intent {
        store: store_id.into(),
        revision: number(&status, "revision")?,
        key: key.into(),
        seconds: SECONDS,
    };
    identity(&status, &intent)?;
    // Each retained owned operation committed strictly after its saved guard.
    // A lower/equal current revision cannot belong to that continuing history.
    if ledger
        .records
        .iter()
        .any(|r| r.store != intent.store || r.revision >= intent.revision)
    {
        return Err(Incomplete::Storage);
    }
    ledger.records.push(Record {
        store: intent.store.clone(),
        key: key.into(),
        revision: intent.revision,
        seconds: SECONDS,
        outcome: Outcome::Pending,
    });
    // The exact guard and operation key are durable before the sole Set write.
    save(store, &ledger)?;
    let reply = rpc(Request::Set {
        guard: Guard {
            store_id: intent.store.clone(),
            revision: intent.revision,
            request_id: key.into(),
        },
        text: LABEL.into(),
        when: When::After { seconds: SECONDS },
        person: None,
    })?;
    let revision = identity(&reply, &intent)?;
    if intent.revision.checked_add(1) != Some(revision) {
        return Err(Incomplete::Snapshot);
    }
    let expected = Candidate {
        id: number(&reply, "id")?,
        delivery: number(&reply, "delivery")?,
        due: number(&reply, "due_unix_ms")?,
    };
    let observation = observe(&intent, rpc)?;
    if observation.candidate.as_ref() != Some(&expected) {
        return Err(Incomplete::Item);
    }
    ledger
        .records
        .last_mut()
        .ok_or(Incomplete::Storage)?
        .outcome = Outcome::Owned {
        id: expected.id,
        delivery: expected.delivery,
        due_unix_ms: expected.due,
    };
    save(store, &ledger)?;
    Ok(observation)
}

fn directory(path: &Path, private: bool) -> Result<File, Incomplete> {
    if !path.is_absolute() {
        return Err(Incomplete::Storage);
    }
    let mut held = File::open("/").map_err(|_| Incomplete::Storage)?;
    for component in path.components() {
        let name = match component {
            Component::RootDir => continue,
            Component::Normal(name) => name,
            _ => return Err(Incomplete::Storage),
        };
        held = unix::openat(
            &held,
            name,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map(File::from)
        .map_err(|_| Incomplete::Storage)?;
        let meta = held.metadata().map_err(|_| Incomplete::Storage)?;
        let uid = rustix::process::geteuid().as_raw();
        // Root-owned sticky /tmp ancestors are allowed for isolated host tests;
        // all operations within the private stage remain serialized by its lock.
        if (meta.uid() != 0 && meta.uid() != uid)
            || (meta.mode() & 0o022 != 0 && !(meta.uid() == 0 && meta.mode() & 0o1000 != 0))
        {
            return Err(Incomplete::Storage);
        }
    }
    let meta = held.metadata().map_err(|_| Incomplete::Storage)?;
    if private
        && (meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o7777 != 0o700)
    {
        return Err(Incomplete::Storage);
    }
    Ok(held)
}

fn regular(file: &File, private: bool) -> Result<(), Incomplete> {
    let meta = file.metadata().map_err(|_| Incomplete::Storage)?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o022 != 0
        || (private && meta.mode() & 0o7777 != 0o600)
    {
        return Err(Incomplete::Storage);
    }
    Ok(())
}

fn lock(path: &Path) -> Result<File, Incomplete> {
    let file = lock_file(path, true)?;
    unix::flock(&file, FlockOperation::NonBlockingLockExclusive).map_err(|_| Incomplete::Busy)?;
    Ok(file)
}

fn lock_file(path: &Path, create: bool) -> Result<File, Incomplete> {
    let parent = directory(path.parent().ok_or(Incomplete::Storage)?, false)?;
    let mut flags = OFlags::RDWR | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    if create {
        flags |= OFlags::CREATE;
    }
    let file: File = unix::openat(
        &parent,
        path.file_name().ok_or(Incomplete::Storage)?,
        flags,
        Mode::from_bits_retain(0o600),
    )
    .map_err(|_| Incomplete::Storage)?
    .into();
    regular(&file, false)?;
    Ok(file)
}

fn generation(stage: &File, expected: &str) -> Result<(), Incomplete> {
    if !hex32(expected) {
        return Err(Incomplete::Input);
    }
    match unix::statat(stage, "closed", AtFlags::SYMLINK_NOFOLLOW) {
        Err(rustix::io::Errno::NOENT) => {}
        _ => return Err(Incomplete::Generation),
    }
    matching_generation(stage, expected)
}

fn matching_generation(stage: &File, expected: &str) -> Result<(), Incomplete> {
    if !hex32(expected) {
        return Err(Incomplete::Input);
    }
    let file: File = unix::openat(
        stage,
        "generation",
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| Incomplete::Generation)?
    .into();
    regular(&file, true)?;
    let mut bytes = Vec::new();
    file.take(35)
        .read_to_end(&mut bytes)
        .map_err(|_| Incomplete::Generation)?;
    if bytes != format!("{expected}\n").as_bytes() {
        return Err(Incomplete::Generation);
    }
    Ok(())
}

#[path = "preparation.rs"]
pub(super) mod preparation;

#[path = "restoration.rs"]
pub(super) mod restoration;

fn run_at(
    stage_path: &Path,
    lock_path: &Path,
    gen_id: &str,
    key: &str,
    rpc: impl FnMut(Request) -> Result<Value, Incomplete>,
) -> Result<Observation, Incomplete> {
    if !hex32(gen_id) || !hex32(key) {
        return Err(Incomplete::Input);
    }
    let _lock = lock(lock_path)?;
    let stage = directory(stage_path, true)?;
    generation(&stage, gen_id)?;
    // Store supplies a private directory, exclusive ownership, SQLite FULL
    // commits and directory sync. A failed commit ends this invocation.
    let _intents = directory(&stage_path.join("intents"), true)?;
    let mut store = Store::open(&stage_path.join("intents")).map_err(|_| Incomplete::Storage)?;
    if store.load().map_err(|_| Incomplete::Storage)?.is_none() {
        return Err(Incomplete::Storage);
    }
    create(&mut store, gen_id, key, rpc)
}

pub(super) fn run(args: &[String]) -> Result<Observation, Incomplete> {
    let [generation, key] = args else {
        return Err(Incomplete::Input);
    };
    if !cfg!(target_os = "linux") || !rustix::process::geteuid().is_root() {
        return Err(Incomplete::Platform);
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    run_at(
        Path::new(STAGE),
        Path::new(LOCK),
        generation,
        key,
        |request| {
            let value = serde_json::to_value(request).map_err(|_| Incomplete::Input)?;
            client::exchange(
                Path::new(SOCKET),
                &value,
                deadline.min(Instant::now() + Duration::from_secs(5)),
            )
            .map_err(|_| Incomplete::Transport)
        },
    )
}

#[cfg(test)]
#[path = "creation_tests.rs"]
mod tests;
