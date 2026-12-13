//! Generation closure and guarded reconciliation of the fixture ledger.
use super::*;
use std::os::fd::AsFd;

pub(super) fn shared_lock(path: &Path, input: &impl AsFd) -> Result<File, Incomplete> {
    let held: File = rustix::io::fcntl_dupfd_cloexec(input, 0)
        .map_err(|_| Incomplete::Storage)?
        .into();
    regular(&held, false)?;
    let current = lock_file(path, false)?;
    let inherited = held.metadata().map_err(|_| Incomplete::Storage)?;
    let expected = current.metadata().map_err(|_| Incomplete::Storage)?;
    if (inherited.dev(), inherited.ino()) != (expected.dev(), expected.ino()) {
        return Err(Incomplete::Storage);
    }
    // Duplication preserves the caller's open file description. Reasserting its
    // exclusive flock neither releases it nor acquires a second description.
    unix::flock(&held, FlockOperation::NonBlockingLockExclusive).map_err(|_| Incomplete::Busy)?;
    Ok(held)
}

fn retained(outcome: &Outcome) -> Option<Candidate> {
    match outcome {
        Outcome::Owned {
            id,
            delivery,
            due_unix_ms,
        }
        | Outcome::Cancelling {
            id,
            delivery,
            due_unix_ms,
            ..
        }
        | Outcome::Done {
            id,
            delivery,
            due_unix_ms,
            ..
        } if *id > 0 => Some(Candidate {
            id: *id,
            delivery: *delivery,
            due: *due_unix_ms,
        }),
        _ => None,
    }
}

fn finish(
    store: &mut impl Persistence,
    ledger: &mut Ledger,
    index: usize,
    item: Option<Candidate>,
    completed_revision: u64,
) -> Result<(), Incomplete> {
    let item = item.unwrap_or(Candidate {
        id: 0,
        delivery: 0,
        due: 0,
    });
    ledger.records[index].outcome = Outcome::Done {
        id: item.id,
        delivery: item.delivery,
        due_unix_ms: item.due,
        completed_revision,
    };
    save(store, ledger)
}

fn restore(
    store: &mut impl Persistence,
    generation: &str,
    mut rpc: impl FnMut(Request) -> Result<Value, Incomplete>,
) -> Result<Observation, Incomplete> {
    // Missing history is not an empty completed ledger.
    if store.load().map_err(|_| Incomplete::Storage)?.is_none() {
        return Err(Incomplete::Storage);
    }
    let mut ledger = load(store, generation)?;
    for index in 0..ledger.records.len() {
        let record = ledger.records[index].clone();
        if matches!(record.outcome, Outcome::Done { .. }) {
            continue;
        }
        let intent = Intent {
            store: record.store.clone(),
            key: record.key.clone(),
            revision: record.revision,
            seconds: record.seconds,
        };
        let observation = observe(&intent, &mut rpc)?;
        if matches!(record.outcome, Outcome::Cancelling { cancel_revision, .. }
            if observation.revision < cancel_revision)
        {
            return Err(Incomplete::Snapshot);
        }
        let old = retained(&record.outcome);
        let Some(item) = observation.candidate else {
            finish(store, &mut ledger, index, old, observation.revision)?;
            continue;
        };
        if old.is_some_and(|old| old != item) {
            return Err(Incomplete::Item);
        }

        // The candidate is re-read at the same revision immediately before the
        // cancellation intent. The guard then covers every later change.
        let get = rpc(Request::Get { id: item.id })?;
        let revision = identity(&get, &intent)?;
        let current = &get["item"];
        if revision != observation.revision
            || current["request_id"] != intent.key
            || number(current, "id")? != item.id
            || number(current, "delivery")? != item.delivery
            || number(current, "due_unix_ms")? != item.due
        {
            return Err(Incomplete::Item);
        }
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|_| Incomplete::Storage)?;
        let key: String = random.iter().map(|b| format!("{b:02x}")).collect();
        ledger.records[index].outcome = Outcome::Cancelling {
            id: item.id,
            delivery: item.delivery,
            due_unix_ms: item.due,
            cancel_revision: revision,
            cancel_key: key.clone(),
        };
        save(store, &ledger)?;
        let reply = rpc(Request::Cancel {
            guard: Guard {
                store_id: intent.store.clone(),
                revision,
                request_id: key,
            },
            id: item.id,
            asker: None,
        })?;
        if identity(&reply, &intent)? != revision.checked_add(1).ok_or(Incomplete::Snapshot)?
            || reply["cancelled"] != true
            || number(&reply, "id")? != item.id
            || number(&reply, "delivery")? != item.delivery
        {
            return Err(Incomplete::Snapshot);
        }
        let after = observe(&intent, &mut rpc)?;
        if after.candidate.is_some() || after.revision <= revision {
            return Err(Incomplete::Item);
        }
        finish(store, &mut ledger, index, Some(item), after.revision)?;
    }
    // A repeated restoration still checks the current store history. User
    // activity after a recorded completion is never cancelled as a new fixture.
    let mut revision = 0;
    if !ledger.records.is_empty() {
        let status = rpc(Request::Status {})?;
        for record in &ledger.records {
            let intent = Intent {
                store: record.store.clone(),
                key: record.key.clone(),
                revision: record.revision,
                seconds: record.seconds,
            };
            revision = identity(&status, &intent)?;
            if !matches!(record.outcome, Outcome::Done { completed_revision, .. }
                if revision >= completed_revision)
            {
                return Err(Incomplete::Snapshot);
            }
        }
    }
    Ok(Observation {
        revision,
        candidate: None,
    })
}

fn close(stage: &File, generation: &str) -> Result<(), Incomplete> {
    matching_generation(stage, generation)?;
    let file: File = unix::openat(
        stage,
        "closed",
        OFlags::RDWR | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::from_bits_retain(0o600),
    )
    .map_err(|_| Incomplete::Storage)?
    .into();
    regular(&file, false)?;
    if file.metadata().map_err(|_| Incomplete::Storage)?.len() != 0 {
        return Err(Incomplete::Generation);
    }
    file.sync_all().map_err(|_| Incomplete::Storage)?;
    stage.sync_all().map_err(|_| Incomplete::Storage)
}

fn run_at(
    stage_path: &Path,
    lock_path: &Path,
    generation: &str,
    rpc: impl FnMut(Request) -> Result<Value, Incomplete>,
) -> Result<Observation, Incomplete> {
    if !hex32(generation) {
        return Err(Incomplete::Input);
    }
    let held = lock(lock_path)?;
    run_locked(stage_path, generation, held, rpc)
}

fn run_locked(
    stage_path: &Path,
    generation: &str,
    _held: File,
    rpc: impl FnMut(Request) -> Result<Value, Incomplete>,
) -> Result<Observation, Incomplete> {
    let stage = directory(stage_path, true)?;
    close(&stage, generation)?;
    // Do not create an absent ledger while restoring an existing generation.
    let _directory = directory(&stage_path.join("intents"), true)?;
    let mut store = Store::open(&stage_path.join("intents")).map_err(|_| Incomplete::Storage)?;
    restore(&mut store, generation, rpc)
}

pub(crate) fn run(args: &[String], shared: bool) -> Result<Observation, Incomplete> {
    let [generation] = args else {
        return Err(Incomplete::Input);
    };
    if !cfg!(target_os = "linux") || !rustix::process::geteuid().is_root() {
        return Err(Incomplete::Platform);
    }
    if !hex32(generation) {
        return Err(Incomplete::Input);
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    let rpc = |request| {
        let value = serde_json::to_value(request).map_err(|_| Incomplete::Input)?;
        client::exchange(
            Path::new(SOCKET),
            &value,
            deadline.min(Instant::now() + Duration::from_secs(2)),
        )
        .map_err(|_| Incomplete::Transport)
    };
    if shared {
        let held = shared_lock(Path::new(LOCK), &std::io::stdin())?;
        run_locked(Path::new(STAGE), generation, held, rpc)
    } else {
        run_at(Path::new(STAGE), Path::new(LOCK), generation, rpc)
    }
}

#[cfg(test)]
#[path = "restoration_tests.rs"]
mod tests;
