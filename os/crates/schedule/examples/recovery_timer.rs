//! Numeric fixture observation, manager-owned creation and ledger restoration.
use lamp_schedule::{client, engine::MAX_ITEMS, protocol::Request};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

const SOCKET: &str = "/run/lampos-schedule/call.sock";
const BUDGET: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Incomplete {
    Input = 1,
    Transport = 2,
    Snapshot = 3,
    Item = 4,
    Uncertain = 5,
    Platform = 6,
    Storage = 7,
    Generation = 8,
    Busy = 9,
}

struct Intent {
    store: String,
    revision: u64,
    key: String,
    seconds: u64,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct Candidate {
    id: u64,
    delivery: u64,
    due: u64,
}

#[derive(Debug, PartialEq, Eq)]
struct Observation {
    revision: u64,
    candidate: Option<Candidate>,
}

fn hex32(s: &str) -> bool {
    s.len() == 32
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn decimal(s: &str) -> Result<u64, Incomplete> {
    if s.is_empty() || (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|c| c.is_ascii_digit())
    {
        return Err(Incomplete::Input);
    }
    s.parse().map_err(|_| Incomplete::Input)
}

fn arguments(args: &[String]) -> Result<Intent, Incomplete> {
    let [store, revision, key, seconds] = args else {
        return Err(Incomplete::Input);
    };
    let intent = Intent {
        store: store.clone(),
        revision: decimal(revision)?,
        key: key.clone(),
        seconds: decimal(seconds)?,
    };
    if !hex32(store)
        || !hex32(key)
        || !(1..=lamp_schedule::time::MAX_AFTER_SECONDS).contains(&intent.seconds)
    {
        return Err(Incomplete::Input);
    }
    Ok(intent)
}

fn number(v: &Value, key: &str) -> Result<u64, Incomplete> {
    v.get(key)
        .and_then(Value::as_u64)
        .ok_or(Incomplete::Snapshot)
}

fn identity(v: &Value, intent: &Intent) -> Result<u64, Incomplete> {
    if v["ok"] != true || v["store_id"] != intent.store {
        return Err(Incomplete::Snapshot);
    }
    let revision = number(v, "revision")?;
    if revision < intent.revision {
        return Err(Incomplete::Snapshot);
    }
    Ok(revision)
}

fn count(v: &Value) -> Result<usize, Incomplete> {
    let n = number(v, "items")?;
    if n > MAX_ITEMS as u64 {
        return Err(Incomplete::Snapshot);
    }
    Ok(n as usize)
}

fn candidate(item: &Value, intent: &Intent) -> Result<Candidate, Incomplete> {
    let result = Candidate {
        id: number(item, "id")?,
        delivery: number(item, "delivery")?,
        due: number(item, "due_unix_ms")?,
    };
    let created = number(item, "set_unix_ms")?;
    let duration = intent.seconds.checked_mul(1000).ok_or(Incomplete::Item)?;
    if result.id == 0
        || result.delivery != 1
        || result.due == 0
        || item["kind"] != "timer"
        || item["set_by_room"] != true
        || item["snoozed"] != false
        || item.get("repeat") != Some(&Value::Null)
        || number(item, "original_due_unix_ms")? != result.due
        || created.checked_add(duration) != Some(result.due)
        || !matches!(
            item["state"].as_str(),
            Some("scheduled" | "pending" | "waiting_for_clock")
        )
    {
        return Err(Incomplete::Item);
    }
    Ok(result)
}

fn observe(
    intent: &Intent,
    mut rpc: impl FnMut(Request) -> Result<Value, Incomplete>,
) -> Result<Observation, Incomplete> {
    let before = rpc(Request::Status {})?;
    let revision = identity(&before, intent)?;
    let expected = count(&before)?;
    let mut seen = 0;
    let mut after_id = 0;
    let mut found = None;
    // Pages may contain fewer than eight items because of the reply byte cap.
    // Strict ID progress bounds even a one-item page to MAX_ITEMS pages.
    for _ in 0..MAX_ITEMS {
        let page = rpc(Request::ListSet {
            after_id,
            limit: 8,
            pending_only: false,
            asker: None,
        })?;
        if identity(&page, intent)? != revision {
            return Err(Incomplete::Snapshot);
        }
        let items = page["items"].as_array().ok_or(Incomplete::Snapshot)?;
        if items.len() > 8 {
            return Err(Incomplete::Snapshot);
        }
        for item in items {
            let id = number(item, "id")?;
            let key = item["request_id"].as_str().ok_or(Incomplete::Snapshot)?;
            if id <= after_id
                || key.is_empty()
                || key.len() > 64
                || !key
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-.:".contains(&c))
            {
                return Err(Incomplete::Snapshot);
            }
            after_id = id;
            seen += 1;
            if seen > expected {
                return Err(Incomplete::Snapshot);
            }
            if key == intent.key {
                if found.is_some() {
                    return Err(Incomplete::Item);
                }
                found = Some(candidate(item, intent)?);
            }
        }
        match page.get("next_after_id") {
            Some(Value::Null) => {
                let after = rpc(Request::Status {})?;
                if seen != expected
                    || identity(&after, intent)? != revision
                    || count(&after)? != expected
                {
                    return Err(Incomplete::Snapshot);
                }
                // Equality leaves the sole original Set eligible to commit.
                // Even a candidate at equality contradicts the saved guard.
                if revision == intent.revision {
                    return Err(Incomplete::Uncertain);
                }
                return Ok(Observation {
                    revision,
                    candidate: found,
                });
            }
            Some(cursor) if !items.is_empty() && cursor.as_u64() == Some(after_id) => {}
            _ => return Err(Incomplete::Snapshot),
        }
    }
    Err(Incomplete::Snapshot)
}

fn output(result: Result<Observation, Incomplete>) -> (Value, i32) {
    match result {
        Ok(Observation {
            revision,
            candidate: Some(item),
        }) => (
            json!({"version":1,"state":1,"code":0,"revision":revision,"id":item.id,"delivery":item.delivery,"due_unix_ms":item.due}),
            0,
        ),
        Ok(Observation {
            revision,
            candidate: None,
        }) => (
            json!({"version":1,"state":2,"code":0,"revision":revision,"id":0,"delivery":0,"due_unix_ms":0}),
            0,
        ),
        Err(code) => (
            json!({"version":1,"state":0,"code":code as u8,"revision":0,"id":0,"delivery":0,"due_unix_ms":0}),
            3,
        ),
    }
}

fn main() {
    let args: Result<Vec<_>, _> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().map_err(|_| Incomplete::Input))
        .collect();
    if let Ok(args) = &args
        && args.first().map(String::as_str) == Some("prepare-shared")
    {
        let (value, code) = creation::preparation::output(creation::preparation::run(&args[1..]));
        println!("{value}");
        std::process::exit(code);
    }
    let result = args.and_then(|args| {
        if args.first().map(String::as_str) == Some("create") {
            return creation::run(&args[1..]);
        }
        if args.first().map(String::as_str) == Some("restore") {
            return creation::restoration::run(&args[1..], false);
        }
        if args.first().map(String::as_str) == Some("restore-shared") {
            return creation::restoration::run(&args[1..], true);
        }
        arguments(&args).and_then(|intent| {
            if !cfg!(target_os = "linux") {
                return Err(Incomplete::Platform);
            }
            let deadline = Instant::now() + BUDGET;
            observe(&intent, |request| {
                let value = serde_json::to_value(request).map_err(|_| Incomplete::Input)?;
                client::exchange(
                    Path::new(SOCKET),
                    &value,
                    deadline.min(Instant::now() + Duration::from_secs(1)),
                )
                .map_err(|_| Incomplete::Transport)
            })
        })
    });
    let (value, code) = output(result);
    println!("{value}");
    std::process::exit(code);
}

#[path = "recovery_timer/creation.rs"]
mod creation;

#[cfg(test)]
#[path = "recovery_timer/tests.rs"]
mod tests;
