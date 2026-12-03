//! The ROS-style door's services (docs/ros-door.md): the six a client may call
//! by name, each mapped to **door ops, never to sockets** (the kit's own
//! bridge talks to the lamp's sockets; here every call goes through the
//! client's own door session, so its grants, leases, rates, quiet hours and
//! the lamp's safety all apply as for any other op).
//!
//! | service | door op | answer, in the kit's shape |
//! |---|---|---|
//! | `voice/say` | `say` (`sound` for `cue: hum`) | `{"outcome":"spoken"}` once said; `dropped`, `expired`, `refused`, `unsaid` with their `why` |
//! | `body/mood` | `gesture`, `express`, or `move` (with the body lease) | `{"sent":true}`; what became of it is on the `body/gesture` topic |
//! | `body/gaze` | `look` (with the body lease) | `{"sent":true}` |
//! | `light/request` | `light` | `{"sent":true}` |
//! | `think/fast` | `think.fast` | `{"text"}`, or `{"error"}` |
//! | `think/slow` | `agent.task` | `{"task_id","store"}`, then the news on `think/slow/events` |
//!
//! Not exposed, whatever the grant: `lamp/socket`, `memory/call`,
//! `actions/call`, `skills/call`, `tasks/call`, the `apps/*` ones.
//!
//! What the lamp refuses at the moment (muted, paused, asleep, private, quiet
//! hours, busy, a rate, the body's own check, a lease lost) is **an answer**,
//! with the door's `why`, in each service's own shape; what the client did
//! wrong (no grant, the layer off, a bad request) fails the call.
//!
//! The body lease a `look` or a `move` needs is the lamp's to take and renew:
//! taken at the first such call, renewed while calls come, and left to run
//! out by itself `LEASE_FOR` after the last (and the door ends it with the
//! connection). One lost under a call is taken again once.
use serde_json::{Map, Value, json};
use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

pub use super::session::{DoorOps, Router};

/// The services, as the allow-list names them.
pub const NAMES: [&str; 6] = [
    "voice/say",
    "body/mood",
    "body/gaze",
    "light/request",
    "think/fast",
    "think/slow",
];
/// The channel `think/slow`'s news comes on.
pub const EVENTS_TOPIC: &str = "think/slow/events";

/// How long a body lease is asked for at a time.
const LEASE_FOR: Duration = Duration::from_secs(20);
/// A held lease is renewed once less than this is left.
const RENEW_BELOW: Duration = Duration::from_secs(10);
/// The most a `light` is asked for (the door's own).
const LIGHT_MOST_MS: u64 = 30_000;
/// A light with no time given is asked for this long.
const LIGHT_DEFAULT_MS: u64 = 10_000;
/// `think/slow` events held for a client that reads slowly.
const EVENTS_QUEUED: usize = 64;

/// A door reply that is a refusal: its `code`, its `why` and when to try
/// again.
struct Refusal {
    code: String,
    why: String,
    retry_ms: Option<u64>,
}

impl Refusal {
    /// The refusal in `reply`, or none for an `ok` one.
    fn of(reply: &Value) -> Option<Self> {
        if reply.get("ok").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        let error = reply.get("error");
        let text = |key: &str| {
            error
                .and_then(|error| error.get(key))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let code = text("code").unwrap_or_else(|| {
            error
                .and_then(Value::as_str)
                .unwrap_or("unavailable")
                .to_owned()
        });
        Some(Self {
            why: text("why").unwrap_or_else(|| code.clone()),
            retry_ms: error
                .and_then(|error| error.get("retry_ms"))
                .and_then(Value::as_u64),
            code,
        })
    }

    /// The lamp will not do it now, as it is: an answer, not a fault of the
    /// client's.
    fn is_now(&self) -> bool {
        matches!(
            self.code.as_str(),
            "muted"
                | "paused"
                | "asleep"
                | "private"
                | "quiet_hours"
                | "busy"
                | "rate"
                | "refused"
                | "no_lease"
                | "lease_lost"
                | "unavailable"
                | "preparing"
        )
    }

    fn lease_gone(&self) -> bool {
        matches!(self.code.as_str(), "no_lease" | "lease_lost")
    }

    /// As the failure of a call.
    fn failure(&self) -> String {
        format!("{}: {}", self.code, self.why)
    }

    /// As the answer of a service that says `sent`.
    fn not_sent(&self) -> Value {
        let mut answer = json!({"sent": false, "code": self.code, "why": self.why});
        if let Some(ms) = self.retry_ms {
            answer["retry_ms"] = json!(ms);
        }
        answer
    }
}

/// The body lease held for one connection: taken at its first body call,
/// renewed while calls come, and left to run out by itself when they stop
/// (the door also ends it with the connection).
#[derive(Default)]
struct Lease {
    id: Option<String>,
    until: Option<Instant>,
}

struct Inner {
    /// The engine of each task started here, for `store`.
    engines: Mutex<HashMap<String, String>>,
    /// Each connection's lease, by the address of its door (the session
    /// hands the same one to every call of its connection).
    leases: Mutex<HashMap<usize, Arc<tokio::sync::Mutex<Lease>>>>,
    /// Each connection's light claims by owner (`claim.source`).
    lights: Mutex<HashMap<usize, HashMap<String, Held>>>,
    lease_for: Duration,
    renew_below: Duration,
}

/// The services of the door: one for every connection, the connection's own
/// door given with each call.
#[derive(Clone)]
pub struct Services {
    inner: Arc<Inner>,
}

impl Default for Services {
    fn default() -> Self {
        Self::new()
    }
}

/// Which connection a door is.
fn key(ops: &dyn DoorOps) -> usize {
    (ops as *const dyn DoorOps).cast::<()>() as usize
}

impl Services {
    pub fn new() -> Self {
        Self::with_lease(LEASE_FOR, RENEW_BELOW)
    }

    /// With a body lease asked for `lease_for` at a time and renewed once
    /// less than `renew_below` is left.
    pub fn with_lease(lease_for: Duration, renew_below: Duration) -> Self {
        Self {
            inner: Arc::new(Inner {
                engines: Mutex::new(HashMap::new()),
                leases: Mutex::new(HashMap::new()),
                lights: Mutex::new(HashMap::new()),
                lease_for,
                renew_below,
            }),
        }
    }

    /// Call `service` with `request`, a JSON object, through `ops`, the
    /// calling connection's door. `Ok` is the answer, a refusal of the
    /// lamp's included; `Err` is a call that failed, told to the client as a
    /// `serviceCallFailure`.
    pub async fn call(
        &self,
        ops: &dyn DoorOps,
        service: &str,
        request: Value,
    ) -> Result<Value, String> {
        let Value::Object(request) = request else {
            return Err("the request is a JSON object".into());
        };
        match service {
            "voice/say" => self.say(ops, request).await,
            "body/mood" => self.mood(ops, request).await,
            "body/gaze" => self.gaze(ops, request).await,
            "light/request" => self.light(ops, request).await,
            "think/fast" => self.think_fast(ops, request).await,
            "think/slow" => self.think_slow(ops, request).await,
            other => Err(format!("no service {other}")),
        }
    }

    /// `voice/say`: `text` (said as written unless `exact` is false, then the
    /// voice rephrases it) or `cue: "hum"`. The kit's `priority`,
    /// `expires_in_ms`, `quiet` and `skill` are the door's to decide and are
    /// not passed.
    async fn say(&self, ops: &dyn DoorOps, request: Map<String, Value>) -> Result<Value, String> {
        let door = if request.get("cue").and_then(Value::as_str) == Some("hum") {
            json!({"op": "sound", "name": "hum"})
        } else {
            let text = request
                .get("text")
                .and_then(Value::as_str)
                .ok_or("text is the words to say (or cue: \"hum\")")?;
            let mut op = json!({"op": "say", "text": text});
            if request.get("exact").and_then(Value::as_bool) == Some(false) {
                op["rephrase"] = json!(true);
            }
            op
        };
        let reply = ops.op(door).await;
        if let Some(refusal) = Refusal::of(&reply) {
            return if refusal.is_now() {
                let mut answer =
                    json!({"outcome": "refused", "why": refusal.why, "code": refusal.code});
                if let Some(ms) = refusal.retry_ms {
                    answer["retry_ms"] = json!(ms);
                }
                Ok(answer)
            } else {
                Err(refusal.failure())
            };
        }
        let Some(done) = reply.get("done") else {
            return Err("the door gave no outcome for the say".into());
        };
        Ok(outcome_of(done))
    }

    /// `body/mood`: `gesture` (a name), `mood` (a feeling's name, with
    /// `level` 0 to 1) or `move` (`{step_ms, frames}`).
    async fn mood(&self, ops: &dyn DoorOps, request: Map<String, Value>) -> Result<Value, String> {
        if let Some(name) = request.get("gesture") {
            let name = name.as_str().ok_or("gesture is a name")?;
            let reply = ops.op(json!({"op": "gesture", "name": name})).await;
            return sent(&reply);
        }
        if let Some(feeling) = request.get("mood") {
            let feeling = feeling.as_str().ok_or("mood is a name")?;
            let level = request.get("level").and_then(Value::as_f64).unwrap_or(0.5);
            let reply = ops
                .op(json!({"op": "express", "feeling": feeling, "strength": level.clamp(0.0, 1.0)}))
                .await;
            return sent(&reply);
        }
        if let Some(motion) = request.get("move") {
            let (Some(step_ms), Some(frames)) = (
                motion.get("step_ms").and_then(Value::as_u64),
                motion.get("frames").filter(|frames| frames.is_array()),
            ) else {
                return Err("move is {step_ms, frames}".into());
            };
            let reply = self
                .with_body_lease(
                    ops,
                    "body/mood",
                    json!({"op": "move", "step_ms": step_ms, "frames": frames}),
                )
                .await;
            return sent(&reply);
        }
        Err("gesture, mood (with level) or move".into())
    }

    /// `body/gaze`: `face` an object (the lamp looks at the face it sees: it
    /// has no use for the kit's picture coordinates) or `null` (nothing to
    /// look at: nothing sent), or `yaw` and/or `pitch` in degrees.
    async fn gaze(&self, ops: &dyn DoorOps, request: Map<String, Value>) -> Result<Value, String> {
        let at = if request.contains_key("yaw") || request.contains_key("pitch") {
            let degrees = |key: &str| request.get(key).and_then(Value::as_f64).unwrap_or(0.0);
            json!({"yaw": degrees("yaw"), "pitch": degrees("pitch")})
        } else {
            match request.get("face") {
                Some(Value::Object(_)) => json!("face"),
                Some(Value::Null) => return Ok(json!({"sent": true})),
                _ => return Err("face ({x, y, size, turned} or null), or yaw and pitch".into()),
            }
        };
        let reply = self
            .with_body_lease(ops, "body/gaze", json!({"op": "look", "at": at}))
            .await;
        sent(&reply)
    }

    /// `light/request`: the kit's `LightRequest`: `light` `{colour, level}`
    /// (and `pattern`), or `pixels`/`rgb`; `for_ms` for how long (10 s unless
    /// given, 30 s at most). The claim's source, priority and clock are the
    /// door's own: it stamps its own.
    async fn light(&self, ops: &dyn DoorOps, request: Map<String, Value>) -> Result<Value, String> {
        let for_ms = request
            .get("for_ms")
            .and_then(Value::as_u64)
            .unwrap_or(LIGHT_DEFAULT_MS)
            .clamp(1, LIGHT_MOST_MS);
        let op = light_op(&request, for_ms)?;
        sent(&ops.op(op).await)
    }

    /// `think/fast`: `prompt` and optional `system`; the answer is `{"text"}`
    /// or `{"error"}`, as the model gives it.
    async fn think_fast(
        &self,
        ops: &dyn DoorOps,
        request: Map<String, Value>,
    ) -> Result<Value, String> {
        let prompt = request
            .get("prompt")
            .and_then(Value::as_str)
            .ok_or("prompt is the question")?;
        let mut op = json!({"op": "think.fast", "text": prompt});
        if let Some(system) = request.get("system").and_then(Value::as_str) {
            op["system"] = json!(system);
        }
        let reply = ops.op(op).await;
        match Refusal::of(&reply) {
            None => Ok(json!({"text": reply.get("text").cloned().unwrap_or(json!(""))})),
            Some(refusal) if refusal.is_now() => Ok(json!({"error": refusal.why})),
            Some(refusal) => Err(refusal.failure()),
        }
    }

    /// `think/slow`: `{"task"}` to the lamp's agent. The answer is
    /// `{"task_id","store"}`; the news of the task comes on
    /// [`EVENTS_TOPIC`] ([`Services::slow_events`]). `store` is the agent's
    /// name: the lamp numbers its tasks per agent.
    async fn think_slow(
        &self,
        ops: &dyn DoorOps,
        request: Map<String, Value>,
    ) -> Result<Value, String> {
        let task = request
            .get("task")
            .and_then(Value::as_str)
            .filter(|task| !task.trim().is_empty())
            .ok_or("expected {task: string}")?;
        let reply = ops.op(json!({"op": "agent.task", "text": task})).await;
        if let Some(refusal) = Refusal::of(&reply) {
            return Err(refusal.failure());
        }
        let id = match reply.get("task") {
            Some(Value::Number(number)) => number.to_string(),
            Some(Value::String(text)) => text.clone(),
            _ => return Err("the door gave no task number".into()),
        };
        let engine = reply
            .get("engine")
            .and_then(Value::as_str)
            .unwrap_or("lamp")
            .to_owned();
        self.inner
            .engines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.clone(), engine.clone());
        Ok(json!({"task_id": id, "store": engine}))
    }

    /// The news of this connection's slow tasks, as the kit's
    /// `think/slow/events` says it: `{"task_id","store","state",
    /// "completion":"unverified"}`, a working one with its `step`, a finished
    /// one with its `answer` (untrusted text). Made from `ops`' own events
    /// (taken once, as the door gives them); the channel ends with them.
    pub fn slow_events(&self, ops: &dyn DoorOps) -> mpsc::Receiver<Value> {
        let mut door = ops.events();
        let (out, events) = mpsc::channel(EVENTS_QUEUED);
        let inner = self.inner.clone();
        tokio::spawn(async move {
            loop {
                let door_event = tokio::select! {
                    () = out.closed() => return,
                    next = door.recv() => match next {
                        Some(door_event) => door_event,
                        None => return,
                    },
                };
                // Not a task of ours, or not news the kit has: passed over.
                if let Some(next) = inner.mapped(&door_event)
                    && out.send(next).await.is_err()
                {
                    return;
                }
            }
        });
        events
    }

    /// One message published on the command topic `light/request` (the kit's
    /// `lamp.light()` claims its light so): turned into the door's `light`,
    /// fire and forget. `now_us` is the lamp's clock now, the clock the
    /// claim's `until_us` is on. A claim has an owner (`claim.source`); the
    /// door keeps one light for the client, the newest, so an owner's release
    /// gives back the light of another owner still held (the newest left),
    /// and the last release lets the light lapse at once. A refusal (rate,
    /// quiet hours, private ...) is the `Err`, for a status frame, and the
    /// claim is not held.
    pub async fn light_claim(
        &self,
        ops: &dyn DoorOps,
        message: &Value,
        now_us: u64,
    ) -> Result<(), String> {
        let claimed = claim_to_light(message, now_us)?;
        let me = key(ops);
        match claimed {
            Claimed::Set {
                source,
                until_us,
                op,
            } => {
                {
                    let mut lights = self
                        .inner
                        .lights
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    let held = lights.entry(me).or_default();
                    held.retain(|_, claim| claim.until_us > now_us);
                    if !held.contains_key(&source) && held.len() >= MOST_LIGHT_OWNERS {
                        return Err(format!(
                            "{MOST_LIGHT_OWNERS} light owners at once, the most: {source} is one too many"
                        ));
                    }
                    let order = held.values().map(|claim| claim.order).max().unwrap_or(0) + 1;
                    held.insert(
                        source.clone(),
                        Held {
                            until_us,
                            op: op.clone(),
                            order,
                        },
                    );
                }
                let reply = ops.op(op).await;
                if let Some(refusal) = Refusal::of(&reply) {
                    if let Some(held) = self
                        .inner
                        .lights
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .get_mut(&me)
                    {
                        held.remove(&source);
                    }
                    return Err(refusal.failure());
                }
                Ok(())
            }
            Claimed::Release { source } => {
                let next = {
                    let mut lights = self
                        .inner
                        .lights
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    let held = lights.entry(me).or_default();
                    let gone = held.remove(&source);
                    held.retain(|_, claim| claim.until_us > now_us);
                    let newest = held.values().max_by_key(|claim| claim.order).map(|claim| {
                        let mut op = claim.op.clone();
                        op["for_ms"] =
                            json!(((claim.until_us - now_us) / 1000).clamp(1, LIGHT_MOST_MS));
                        op
                    });
                    match (newest, gone) {
                        // Another owner still holds: its light is asked again.
                        (Some(op), _) => Some(op),
                        // The last one let go: its light lapses at once.
                        (None, Some(gone)) => {
                            let mut op = gone.op;
                            op["for_ms"] = json!(1);
                            Some(op)
                        }
                        // Nothing was held by that owner: nothing to give back.
                        (None, None) => None,
                    }
                };
                match next {
                    Some(op) => {
                        let reply = ops.op(op).await;
                        Refusal::of(&reply).map_or(Ok(()), |refusal| Err(refusal.failure()))
                    }
                    None => Ok(()),
                }
            }
        }
    }

    /// The connection's lease, and the others' that have run out forgotten.
    fn lease_of(&self, ops: &dyn DoorOps) -> Arc<tokio::sync::Mutex<Lease>> {
        let now = Instant::now();
        let mut leases = self
            .inner
            .leases
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        leases.retain(|_, cell| {
            Arc::strong_count(cell) > 1
                || cell
                    .try_lock()
                    .map_or(true, |lease| lease.until.is_some_and(|until| until > now))
        });
        leases.entry(key(ops)).or_default().clone()
    }

    /// A door request that needs the body lease, with the lease taken (or
    /// renewed) first. It is never given back by the services: it runs out by
    /// itself `LEASE_FOR` after the last call, and the door ends it with
    /// the connection. A lease the door says is lost is taken again, once.
    async fn with_body_lease(&self, ops: &dyn DoorOps, service: &str, request: Value) -> Value {
        let cell = self.lease_of(ops);
        for attempt in 0..2 {
            if let Err(reply) = self.ensure_lease(ops, &cell, service).await {
                return reply;
            }
            let reply = ops.op(request.clone()).await;
            if attempt == 0 && Refusal::of(&reply).is_some_and(|refusal| refusal.lease_gone()) {
                *cell.lock().await = Lease::default();
                continue;
            }
            return reply;
        }
        unreachable!("the second attempt returns")
    }

    /// The lease held and fresh, taken or renewed as it needs; or the door's
    /// refusal of it, as the call's reply.
    async fn ensure_lease(
        &self,
        ops: &dyn DoorOps,
        cell: &tokio::sync::Mutex<Lease>,
        service: &str,
    ) -> Result<(), Value> {
        let mut lease = cell.lock().await;
        let for_ms = u64::try_from(self.inner.lease_for.as_millis()).unwrap_or(20_000);
        if let (Some(id), Some(until)) = (lease.id.clone(), lease.until) {
            let left = until.saturating_duration_since(Instant::now());
            if left > self.inner.renew_below {
                return Ok(());
            }
            if left > Duration::ZERO {
                let renewed = ops
                    .op(json!({"op": "lease.renew", "lease": id, "for_ms": for_ms}))
                    .await;
                if Refusal::of(&renewed).is_none() {
                    lease.until = Some(Instant::now() + self.inner.lease_for);
                    return Ok(());
                }
            }
            *lease = Lease::default();
        }
        let taken = ops
            .op(json!({"op": "lease.take", "parts": ["body"], "for_ms": for_ms, "why": format!("ros: {service}")}))
            .await;
        if Refusal::of(&taken).is_some() {
            return Err(taken);
        }
        let Some(id) = taken.get("lease").and_then(Value::as_str) else {
            return Err(
                json!({"ok": false, "error": {"code": "unavailable", "why": "the door gave no lease"}}),
            );
        };
        lease.id = Some(id.to_owned());
        lease.until = Some(Instant::now() + self.inner.lease_for);
        Ok(())
    }
}

impl Inner {
    /// A door event of a task as the kit's `think/slow/events` says it.
    fn mapped(&self, door: &Value) -> Option<Value> {
        let kind = door.get("ev")?.as_str()?;
        let id = match door.get("task")? {
            Value::Number(number) => number.to_string(),
            Value::String(text) => text.clone(),
            _ => return None,
        };
        let engine = self
            .engines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .cloned()?;
        match kind {
            "task.progress" => {
                let mut step = Map::new();
                for key in ["task", "n", "kind", "tool", "args", "result", "ok"] {
                    if let Some(value) = door.get(key) {
                        step.insert(key.into(), value.clone());
                    }
                }
                step.insert("store_id".into(), json!(engine));
                step.insert("untrusted".into(), json!(true));
                let mut working = event(&id, &engine, "working");
                working["untrusted"] = json!(true);
                working["step"] = Value::Object(step);
                Some(working)
            }
            "task.done" => {
                let state = door.get("state").and_then(Value::as_str)?;
                let mut done = event(&id, &engine, state);
                let result = door.get("result").cloned();
                match (state, result) {
                    ("finished", Some(answer)) => {
                        done["answer"] = answer;
                        done["untrusted"] = json!(true);
                    }
                    ("failed" | "stopped", Some(why)) => done["error"] = why,
                    _ => {}
                }
                self.engines
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&id);
                Some(done)
            }
            _ => None,
        }
    }
}

/// One kit `think/slow/events` message.
fn event(id: &str, store: &str, state: &str) -> Value {
    json!({"task_id": id, "store": store, "state": state, "completion": "unverified"})
}

/// A say's `done` as the voice's outcome line.
fn outcome_of(done: &Value) -> Value {
    let how = done.get("how").and_then(Value::as_str).unwrap_or("");
    let why = done.get("why").and_then(Value::as_str);
    let with_why = |outcome: &str, why: Option<&str>| match why {
        Some(why) => json!({"outcome": outcome, "why": why}),
        None => json!({"outcome": outcome}),
    };
    match how {
        "finished" => json!({"outcome": "spoken"}),
        "dropped" | "cut_short" => match why {
            Some("expired") => json!({"outcome": "expired"}),
            Some(why) if why.starts_with("refused") => with_why(
                "refused",
                Some(
                    why.trim_start_matches("refused")
                        .trim_start_matches(':')
                        .trim(),
                ),
            ),
            Some(why) if why.starts_with("dropped") => with_why(
                "dropped",
                Some(
                    why.trim_start_matches("dropped")
                        .trim_start_matches(':')
                        .trim(),
                ),
            ),
            Some(why) if how == "cut_short" => with_why("dropped", Some(why)),
            _ => with_why("unsaid", why),
        },
        _ => with_why("unsaid", why),
    }
}

/// Light owners one connection may hold at once.
const MOST_LIGHT_OWNERS: usize = 16;

/// A light claim held for its owner.
struct Held {
    until_us: u64,
    /// The door's `light` op that asked for it.
    op: Value,
    order: u64,
}

/// A kit light claim, as the door has it.
#[derive(Debug, PartialEq)]
pub enum Claimed {
    /// A light to ask the door for, held by `source` until `until_us` on the
    /// lamp's clock.
    Set {
        source: String,
        until_us: u64,
        op: Value,
    },
    /// `source` gives its light back (`light.on` false, or its time is up).
    Release { source: String },
}

/// The kit's `LightRequest` as published on `light/request`: `{claim:
/// {source, priority, clock_id, until_us}, light: {on, colour, level},
/// pattern?, fade_ms?, pixels?}` as a door `light` op for what is left of
/// `until_us` at `now_us` (the lamp's clock; at most 30 s, at least 1 ms), or
/// the release of its owner. The claim's `priority` and `clock_id` are the
/// door's to decide and are not passed.
pub fn claim_to_light(message: &Value, now_us: u64) -> Result<Claimed, String> {
    let message = message
        .as_object()
        .ok_or("a light claim is a JSON object")?;
    let claim = message
        .get("claim")
        .and_then(Value::as_object)
        .ok_or("claim is {source, priority, clock_id, until_us}")?;
    let source = claim
        .get("source")
        .and_then(Value::as_str)
        .filter(|source| !source.is_empty() && source.len() <= 96)
        .ok_or("claim.source names the light's owner")?
        .to_owned();
    let until_us = claim
        .get("until_us")
        .and_then(Value::as_u64)
        .ok_or("claim.until_us is when the light lapses, on the lamp's clock")?;
    let off = message
        .get("light")
        .and_then(|light| light.get("on"))
        .and_then(Value::as_bool)
        == Some(false);
    if off || until_us <= now_us {
        return Ok(Claimed::Release { source });
    }
    let for_ms = ((until_us - now_us) / 1000).clamp(1, LIGHT_MOST_MS);
    let op = light_op(message, for_ms)?;
    Ok(Claimed::Set {
        source,
        until_us,
        op,
    })
}

/// The door's `light` op for a kit light request (`light` `{colour, level}` and
/// `pattern`, or `pixels`, or `rgb`), asked for `for_ms`.
fn light_op(request: &Map<String, Value>, for_ms: u64) -> Result<Value, String> {
    let mut op = json!({"op": "light", "for_ms": for_ms});
    if let Some(pixels) = request.get("pixels") {
        op["pixels"] = hex_pixels(pixels).ok_or("pixels are lists of [r, g, b] of 0 to 255")?;
        for key in ["brightness", "fade_ms"] {
            if let Some(value) = request.get(key) {
                op[key] = value.clone();
            }
        }
    } else if let Some(rgb) = request.get("rgb") {
        op["rgb"] = rgb.clone();
        for key in ["brightness", "fade_ms"] {
            if let Some(value) = request.get(key) {
                op[key] = value.clone();
            }
        }
    } else {
        let light = request
            .get("light")
            .and_then(Value::as_object)
            .ok_or("light is {on, colour, level}")?;
        if light.get("on").and_then(Value::as_bool) == Some(false) {
            return Err(
                "a light is asked for with a colour and a level, and lapses by itself".into(),
            );
        }
        let colour = light
            .get("colour")
            .and_then(Value::as_str)
            .ok_or("light.colour is one of the ten colours")?;
        op["colour"] = json!(colour);
        op["level"] = light.get("level").cloned().unwrap_or(json!(3));
        let pattern = request
            .get("pattern")
            .and_then(|pattern| pattern.as_str().or_else(|| pattern.get("kind")?.as_str()));
        if let Some(pattern) = pattern {
            op["pattern"] = json!(pattern);
        }
    }
    Ok(op)
}

/// A `body/mood`, `body/gaze` or `light/request` answer: `{"sent":true}`,
/// or the lamp's refusal as `{"sent":false,"code","why"}`, or the call
/// failing for a client's fault.
fn sent(reply: &Value) -> Result<Value, String> {
    match Refusal::of(reply) {
        None => Ok(json!({"sent": true})),
        Some(refusal) if refusal.is_now() => Ok(refusal.not_sent()),
        Some(refusal) => Err(refusal.failure()),
    }
}

/// The kit's pixels (`[r, g, b]` each) as the door's `#rrggbb`.
fn hex_pixels(pixels: &Value) -> Option<Value> {
    let hex: Option<Vec<String>> = pixels
        .as_array()?
        .iter()
        .map(|pixel| {
            let rgb = pixel.as_array()?;
            let [r, g, b] = rgb.as_slice() else {
                return None;
            };
            let byte = |value: &Value| u8::try_from(value.as_u64()?).ok();
            Some(format!("#{:02x}{:02x}{:02x}", byte(r)?, byte(g)?, byte(b)?))
        })
        .collect();
    hex.map(|hex| json!(hex))
}

/// The session's router: one for the whole door, the calling connection's own
/// `ops` given with each call.
impl Router for Services {
    fn call<'a>(
        &'a self,
        ops: &'a dyn DoorOps,
        service: &'a str,
        request: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>> {
        Box::pin(Services::call(self, ops, service, request))
    }

    fn slow_events(&self, ops: &dyn DoorOps) -> Option<mpsc::Receiver<Value>> {
        Some(Services::slow_events(self, ops))
    }

    fn command<'a>(
        &'a self,
        ops: &'a dyn DoorOps,
        topic: &'a str,
        message: Value,
        now_us: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move {
            match topic {
                "light/request" => self.light_claim(ops, &message, now_us).await,
                other => Err(format!("{other}: no such command")),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A door that answers from a table and records what it was asked.
    #[derive(Default)]
    struct Fake {
        asked: Mutex<Vec<Value>>,
        /// Replies by op name; the last one repeats. An op not here is `ok`.
        replies: Mutex<HashMap<String, Vec<Value>>>,
        events: Mutex<Option<mpsc::Receiver<Value>>>,
    }

    impl Fake {
        fn answer(&self, op: &str, replies: Vec<Value>) {
            self.replies.lock().unwrap().insert(op.into(), replies);
        }

        fn refuse(&self, op: &str, code: &str, why: &str) {
            self.answer(
                op,
                vec![json!({"ok": false, "error": {"code": code, "why": why}})],
            );
        }

        fn ops(&self) -> Vec<String> {
            self.asked
                .lock()
                .unwrap()
                .iter()
                .map(|request| request["op"].as_str().unwrap().to_owned())
                .collect()
        }

        fn asked(&self, op: &str) -> Vec<Value> {
            self.asked
                .lock()
                .unwrap()
                .iter()
                .filter(|request| request["op"] == op)
                .cloned()
                .collect()
        }
    }

    impl DoorOps for Fake {
        fn op(&self, request: Value) -> Pin<Box<dyn Future<Output = Value> + Send + '_>> {
            Box::pin(async move {
                let op = request["op"].as_str().unwrap().to_owned();
                self.asked.lock().unwrap().push(request);
                let mut replies = self.replies.lock().unwrap();
                match replies.get_mut(&op) {
                    Some(list) if list.len() > 1 => list.remove(0),
                    Some(list) => list[0].clone(),
                    None if op == "lease.take" => json!({"ok": true, "lease": "l_1"}),
                    None => json!({"ok": true}),
                }
            })
        }

        fn events(&self) -> mpsc::Receiver<Value> {
            self.events
                .lock()
                .unwrap()
                .take()
                .unwrap_or_else(|| mpsc::channel(1).1)
        }
    }

    async fn next_news(news: &mut mpsc::Receiver<Value>) -> Value {
        tokio::time::timeout(Duration::from_secs(2), news.recv())
            .await
            .expect("news within 2 s")
            .expect("the news goes on")
    }

    /// The services, and the door of one connection to call them through.
    struct Door(Arc<Fake>, Services);

    fn services(fake: &Arc<Fake>) -> Door {
        Door(
            fake.clone(),
            Services::with_lease(Duration::from_millis(300), Duration::from_millis(200)),
        )
    }

    async fn call(door: &Door, name: &str, request: Value) -> Result<Value, String> {
        door.1.call(&*door.0, name, request).await
    }

    #[tokio::test]
    async fn say_answers_spoken_once_the_door_says_it_is_finished() {
        let fake = Arc::new(Fake::default());
        fake.answer(
            "say",
            vec![json!({"ok": true, "done": {"how": "finished"}})],
        );
        let said = call(&services(&fake), "voice/say", json!({"text": "Hi"})).await;
        assert_eq!(said, Ok(json!({"outcome": "spoken"})));
        assert_eq!(fake.asked("say"), [json!({"op": "say", "text": "Hi"})]);
        // Not exact: the voice rephrases it.
        let _ = call(
            &services(&fake),
            "voice/say",
            json!({"text": "Hi", "exact": false}),
        )
        .await;
        assert_eq!(fake.asked("say")[1]["rephrase"], json!(true));
        // The hum cue is the door's `sound`.
        let _ = call(&services(&fake), "voice/say", json!({"cue": "hum"})).await;
        assert_eq!(fake.asked("sound"), [json!({"op": "sound", "name": "hum"})]);
    }

    #[tokio::test]
    async fn say_gives_the_voices_own_word_when_it_was_not_said() {
        let fake = Arc::new(Fake::default());
        let door = services(&fake);
        for (done, outcome) in [
            (
                json!({"how": "dropped", "why": "expired"}),
                json!({"outcome": "expired"}),
            ),
            (
                json!({"how": "dropped", "why": "refused: the lamp is muted"}),
                json!({"outcome": "refused", "why": "the lamp is muted"}),
            ),
            (
                json!({"how": "dropped", "why": "dropped: another was asked"}),
                json!({"outcome": "dropped", "why": "another was asked"}),
            ),
            (
                json!({"how": "cut_short", "why": "ended: by conversation"}),
                json!({"outcome": "dropped", "why": "ended: by conversation"}),
            ),
        ] {
            fake.answer("say", vec![json!({"ok": true, "done": done})]);
            assert_eq!(
                call(&door, "voice/say", json!({"text": "Hi"})).await,
                Ok(outcome)
            );
        }
    }

    #[tokio::test]
    async fn a_say_the_lamp_refuses_is_refused_with_the_doors_why() {
        for (code, why) in [
            ("muted", "the lamp is muted"),
            ("quiet_hours", "quiet hours until 07:00"),
            ("busy", "someone is talking with the lamp"),
            ("rate", "too many says"),
        ] {
            let fake = Arc::new(Fake::default());
            fake.refuse("say", code, why);
            let said = call(&services(&fake), "voice/say", json!({"text": "Hi"}))
                .await
                .unwrap();
            assert_eq!(said["outcome"], "refused", "{code}");
            assert_eq!(said["why"], why, "{code}");
            assert_eq!(said["code"], code);
        }
        // A client's own fault is a failed call.
        let fake = Arc::new(Fake::default());
        fake.refuse("say", "no_grant", "the pairing lacks speak");
        let said = call(&services(&fake), "voice/say", json!({"text": "Hi"})).await;
        assert_eq!(said, Err("no_grant: the pairing lacks speak".into()));
        assert!(
            call(&services(&fake), "voice/say", json!({}))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn mood_is_sent_for_a_gesture_a_feeling_and_a_move_and_a_move_holds_the_body() {
        let fake = Arc::new(Fake::default());
        let door = services(&fake);
        assert_eq!(
            call(&door, "body/mood", json!({"gesture": "nod"})).await,
            Ok(json!({"sent": true}))
        );
        assert_eq!(
            fake.asked("gesture"),
            [json!({"op": "gesture", "name": "nod"})]
        );
        assert_eq!(
            call(&door, "body/mood", json!({"mood": "glad", "level": 7.0})).await,
            Ok(json!({"sent": true}))
        );
        assert_eq!(fake.asked("express")[0]["strength"], json!(1.0));
        assert!(
            !fake.ops().contains(&"lease.take".to_string()),
            "a gesture needs no lease"
        );
        let frames = json!([[0, 0, 0, 0, 0], [0, 0, 15, 0, 0], [0, 0, 0, 0, 0]]);
        assert_eq!(
            call(
                &door,
                "body/mood",
                json!({"move": {"step_ms": 500, "frames": frames}})
            )
            .await,
            Ok(json!({"sent": true}))
        );
        assert_eq!(
            fake.ops().iter().filter(|op| *op == "lease.take").count(),
            1
        );
        assert_eq!(fake.asked("move")[0]["step_ms"], json!(500));
    }

    #[tokio::test]
    async fn the_body_lease_is_taken_once_held_for_the_calls_and_left_to_run_out() {
        let fake = Arc::new(Fake::default());
        let door = services(&fake);
        for _ in 0..3 {
            let _ = call(&door, "body/gaze", json!({"yaw": 10, "pitch": -5})).await;
        }
        assert_eq!(
            fake.asked("lease.take").len(),
            1,
            "taken once, held for the calls"
        );
        assert_eq!(
            fake.asked("look")[0],
            json!({"op": "look", "at": {"yaw": 10.0, "pitch": -5.0}})
        );
        assert_eq!(fake.asked("lease.take")[0]["parts"], json!(["body"]));
        // The lease says what asked for it, as the owner's app shows it.
        assert_eq!(fake.asked("lease.take")[0]["why"], json!("ros: body/gaze"));
        // Idle past its time the lease runs out by itself, and is taken
        // again for the next: never given back by the services.
        tokio::time::sleep(Duration::from_millis(400)).await;
        let _ = call(&door, "body/gaze", json!({"face": {"x": 0.1, "y": 0.0}})).await;
        assert_eq!(fake.asked("lease.take").len(), 2);
        assert!(fake.asked("lease.release").is_empty());
        assert_eq!(fake.asked("look")[3]["at"], json!("face"));
        assert_eq!(
            call(&door, "body/gaze", json!({"face": null})).await,
            Ok(json!({"sent": true}))
        );
        assert_eq!(fake.asked("look").len(), 4, "no face: nothing to look at");
    }

    #[tokio::test]
    async fn a_lease_lost_under_a_call_is_taken_again_once_and_a_second_loss_is_the_answer() {
        let fake = Arc::new(Fake::default());
        fake.answer(
            "look",
            vec![
                json!({"ok": false, "error": {"code": "lease_lost", "why": "your lease on the body ended: private"}}),
                json!({"ok": true}),
            ],
        );
        let door = services(&fake);
        assert_eq!(
            call(&door, "body/gaze", json!({"yaw": 5})).await,
            Ok(json!({"sent": true}))
        );
        assert_eq!(
            fake.asked("lease.take").len(),
            2,
            "taken again after the loss"
        );
        // Lost again: the lamp's answer, with its why.
        let fake = Arc::new(Fake::default());
        fake.refuse(
            "look",
            "lease_lost",
            "your lease on the body ended: private",
        );
        let answer = call(&services(&fake), "body/gaze", json!({"yaw": 5}))
            .await
            .unwrap();
        assert_eq!(answer["sent"], false);
        assert_eq!(answer["code"], "lease_lost");
        assert_eq!(answer["why"], "your lease on the body ended: private");
    }

    #[tokio::test]
    async fn a_body_the_lamp_will_not_move_now_is_not_sent_with_its_why() {
        for (code, why) in [
            (
                "busy",
                "your lease on the body is suspended while someone talks to the lamp",
            ),
            ("quiet_hours", "quiet hours"),
            ("refused", "pitch past its window"),
            ("rate", "too fast"),
        ] {
            let fake = Arc::new(Fake::default());
            fake.refuse("gesture", code, why);
            let answer = call(&services(&fake), "body/mood", json!({"gesture": "nod"}))
                .await
                .unwrap();
            assert_eq!(answer["sent"], false, "{code}");
            assert_eq!(answer["why"], why);
            // Taking the lease refused: the same, for a look.
            let fake = Arc::new(Fake::default());
            fake.refuse("lease.take", code, why);
            let answer = call(&services(&fake), "body/gaze", json!({"yaw": 1}))
                .await
                .unwrap();
            assert_eq!(answer["sent"], false, "{code}");
            assert_eq!(answer["why"], why);
            assert!(fake.asked("look").is_empty());
        }
    }

    #[tokio::test]
    async fn a_light_is_asked_for_with_its_time_and_pixels_are_made_hex() {
        let fake = Arc::new(Fake::default());
        let door = services(&fake);
        let asked = json!({
            "claim": {"source": "x", "priority": "skill", "clock_id": "c", "until_us": 1},
            "light": {"on": true, "colour": "blue", "level": 4},
            "pattern": {"kind": "breathe"},
        });
        assert_eq!(
            call(&door, "light/request", asked).await,
            Ok(json!({"sent": true}))
        );
        assert_eq!(
            fake.asked("light"),
            [
                json!({"op": "light", "colour": "blue", "level": 4, "pattern": "breathe", "for_ms": 10_000})
            ]
        );
        let _ = call(
            &door,
            "light/request",
            json!({"pixels": [[255, 0, 16]], "brightness": 50, "for_ms": 999_999}),
        )
        .await;
        let second = &fake.asked("light")[1];
        assert_eq!(second["pixels"], json!(["#ff0010"]));
        assert_eq!(second["for_ms"], json!(30_000));
        assert!(
            call(&door, "light/request", json!({"light": {"on": false}}))
                .await
                .is_err()
        );
        // The lamp's private, quiet or busy light is not sent, with its why.
        fake.refuse("light", "quiet_hours", "quiet hours");
        let answer = call(
            &door,
            "light/request",
            json!({"light": {"on": true, "colour": "red", "level": 1}}),
        )
        .await
        .unwrap();
        assert_eq!(answer["sent"], false);
        assert_eq!(answer["why"], "quiet hours");
    }

    fn claim(source: &str, until_us: u64, light: Value) -> Value {
        json!({
            "claim": {"source": source, "priority": "skill", "clock_id": "c", "until_us": until_us},
            "light": light,
        })
    }

    #[test]
    fn a_kit_claim_becomes_a_door_light_for_what_is_left_of_its_time() {
        let on = json!({"on": true, "colour": "blue", "level": 4});
        let mut message = claim("skill:a", 5_000_000, on.clone());
        message["pattern"] = json!({"kind": "breathe"});
        assert_eq!(
            claim_to_light(&message, 2_000_000),
            Ok(Claimed::Set {
                source: "skill:a".into(),
                until_us: 5_000_000,
                op: json!({"op": "light", "colour": "blue", "level": 4, "pattern": "breathe", "for_ms": 3000}),
            })
        );
        // More than the door's 30 s is 30 s; less than a millisecond is 1.
        let Ok(Claimed::Set { op, .. }) = claim_to_light(&claim("a", 900_000_000, on.clone()), 0)
        else {
            panic!("a set");
        };
        assert_eq!(op["for_ms"], json!(30_000));
        let Ok(Claimed::Set { op, .. }) =
            claim_to_light(&claim("a", 1_000_500, on.clone()), 1_000_000)
        else {
            panic!("a set");
        };
        assert_eq!(op["for_ms"], json!(1));
        // Pixels are the door's #rrggbb.
        let mut pixels = claim("a", 2_000_000, json!({"on": true}));
        pixels["pixels"] = json!([[255, 0, 16]]);
        let Ok(Claimed::Set { op, .. }) = claim_to_light(&pixels, 1_000_000) else {
            panic!("a set");
        };
        assert_eq!(op["pixels"], json!(["#ff0010"]));
    }

    #[test]
    fn a_claim_whose_time_is_up_or_that_says_off_is_its_owners_release() {
        let on = json!({"on": true, "colour": "red", "level": 2});
        assert_eq!(
            claim_to_light(&claim("a", 1_000_000, on.clone()), 1_000_000),
            Ok(Claimed::Release { source: "a".into() })
        );
        assert_eq!(
            claim_to_light(&claim("a", 1, on), 9_000_000),
            Ok(Claimed::Release { source: "a".into() })
        );
        assert_eq!(
            claim_to_light(&claim("a", 9_000_000, json!({"on": false})), 1),
            Ok(Claimed::Release { source: "a".into() })
        );
        for bad in [
            json!("x"),
            json!({"light": {"on": true, "colour": "red"}}),
            json!({"claim": {"until_us": 5}, "light": {"on": true, "colour": "red"}}),
            json!({"claim": {"source": "a"}, "light": {"on": true, "colour": "red"}}),
            json!({"claim": {"source": "", "until_us": 5}, "light": {"on": true, "colour": "red"}}),
            claim("a", 9_000_000, json!({"on": true})),
        ] {
            assert!(claim_to_light(&bad, 1).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn each_owner_has_its_light_and_a_release_gives_back_the_one_that_is_left() {
        let fake = Arc::new(Fake::default());
        let door = services(&fake);
        let red = json!({"on": true, "colour": "red", "level": 2});
        let blue = json!({"on": true, "colour": "blue", "level": 4});
        let say = |d: &Door, m: Value, now: u64| {
            let (fake, services) = (d.0.clone(), d.1.clone());
            async move { services.light_claim(&*fake, &m, now).await }
        };
        assert_eq!(
            say(&door, claim("a", 11_000_000, red), 1_000_000).await,
            Ok(())
        );
        assert_eq!(
            say(&door, claim("b", 21_000_000, blue), 2_000_000).await,
            Ok(())
        );
        let lights = fake.asked("light");
        assert_eq!(lights.len(), 2);
        assert_eq!(lights[0]["colour"], "red");
        assert_eq!(lights[1]["colour"], "blue");
        assert_eq!(lights[1]["for_ms"], json!(19_000));
        // The newer owner lets go at 3 s: the older's light is asked again,
        // for what is left of it.
        let off = json!({"on": false});
        assert_eq!(
            say(&door, claim("b", 21_000_000, off.clone()), 3_000_000).await,
            Ok(())
        );
        let lights = fake.asked("light");
        assert_eq!(lights.len(), 3);
        assert_eq!(lights[2]["colour"], "red");
        assert_eq!(lights[2]["for_ms"], json!(8000));
        // The last lets go: its light lapses at once (1 ms), as it was.
        assert_eq!(
            say(&door, claim("a", 11_000_000, off.clone()), 4_000_000).await,
            Ok(())
        );
        let lights = fake.asked("light");
        assert_eq!(lights.len(), 4);
        assert_eq!(
            (lights[3]["colour"].clone(), lights[3]["for_ms"].clone()),
            (json!("red"), json!(1))
        );
        // One that held nothing gives back nothing.
        assert_eq!(
            say(&door, claim("never", 11_000_000, off), 5_000_000).await,
            Ok(())
        );
        assert_eq!(fake.asked("light").len(), 4);
    }

    #[tokio::test]
    async fn a_claim_the_lamp_refuses_is_the_error_and_is_not_held() {
        let fake = Arc::new(Fake::default());
        fake.refuse("light", "quiet_hours", "quiet hours until 07:00");
        let door = services(&fake);
        let red = json!({"on": true, "colour": "red", "level": 2});
        let refused = door
            .1
            .light_claim(&*door.0, &claim("a", 11_000_000, red), 1_000_000)
            .await;
        assert_eq!(refused, Err("quiet_hours: quiet hours until 07:00".into()));
        // Not held: its release asks for nothing.
        let off = claim("a", 11_000_000, json!({"on": false}));
        assert_eq!(door.1.light_claim(&*door.0, &off, 2_000_000).await, Ok(()));
        assert_eq!(fake.asked("light").len(), 1);
        // And no more than 16 owners at once.
        let fake = Arc::new(Fake::default());
        let door = services(&fake);
        for n in 0..MOST_LIGHT_OWNERS {
            let on = json!({"on": true, "colour": "red", "level": 1});
            let message = claim(&format!("o{n}"), 11_000_000, on);
            assert_eq!(
                door.1.light_claim(&*door.0, &message, 1_000_000).await,
                Ok(())
            );
        }
        let on = json!({"on": true, "colour": "red", "level": 1});
        let message = claim("one-more", 11_000_000, on);
        assert!(
            door.1
                .light_claim(&*door.0, &message, 1_000_000)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn think_fast_answers_text_or_the_error() {
        let fake = Arc::new(Fake::default());
        fake.answer("think.fast", vec![json!({"ok": true, "text": "Hello"})]);
        let door = services(&fake);
        assert_eq!(
            call(
                &door,
                "think/fast",
                json!({"prompt": "hi", "system": "be brief"})
            )
            .await,
            Ok(json!({"text": "Hello"}))
        );
        assert_eq!(
            fake.asked("think.fast"),
            [json!({"op": "think.fast", "text": "hi", "system": "be brief"})]
        );
        fake.refuse("think.fast", "rate", "one a second");
        assert_eq!(
            call(&door, "think/fast", json!({"prompt": "hi"})).await,
            Ok(json!({"error": "one a second"}))
        );
        fake.refuse("think.fast", "no_grant", "no grant yet");
        assert!(
            call(&door, "think/fast", json!({"prompt": "hi"}))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn think_slow_answers_its_task_and_tells_the_news_as_the_kit_does() {
        let fake = Arc::new(Fake::default());
        fake.answer(
            "agent.task",
            vec![json!({"ok": true, "task": 7, "engine": "openclaw"})],
        );
        let (door_events, events) = mpsc::channel(8);
        *fake.events.lock().unwrap() = Some(events);
        let door = services(&fake);
        let mut news = door.1.slow_events(&*door.0);
        assert_eq!(
            call(&door, "think/slow", json!({"task": "tidy my downloads"})).await,
            Ok(json!({"task_id": "7", "store": "openclaw"}))
        );
        assert_eq!(
            fake.asked("agent.task"),
            [json!({"op": "agent.task", "text": "tidy my downloads"})]
        );
        door_events
            .send(json!({"ev": "task.progress", "task": 7, "n": 1, "kind": "call", "tool": "files.list", "args": "~/Downloads"}))
            .await
            .unwrap();
        door_events
            .send(json!({"ev": "task.done", "task": 7, "state": "finished", "result": "Moved 14 files."}))
            .await
            .unwrap();
        let working = next_news(&mut news).await;
        assert_eq!(
            (working["task_id"].clone(), working["store"].clone()),
            (json!("7"), json!("openclaw"))
        );
        assert_eq!(working["state"], "working");
        assert_eq!(working["step"]["tool"], "files.list");
        assert_eq!(working["completion"], "unverified");
        let done = next_news(&mut news).await;
        assert_eq!(done["state"], "finished");
        assert_eq!(done["answer"], "Moved 14 files.");
        assert_eq!(done["untrusted"], true);
        // A task of nobody here is not told.
        door_events
            .send(json!({"ev": "task.done", "task": 99, "state": "finished"}))
            .await
            .unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(100), news.recv())
                .await
                .is_err()
        );
        // The door refuses (rate, off, unavailable): the call fails with why.
        fake.refuse("agent.task", "rate", "one task a minute");
        assert_eq!(
            call(&door, "think/slow", json!({"task": "again"})).await,
            Err("rate: one task a minute".into())
        );
        assert!(
            call(&door, "think/slow", json!({"task": "  "}))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn the_session_calls_the_services_through_its_router() {
        let fake = Arc::new(Fake::default());
        fake.answer(
            "say",
            vec![json!({"ok": true, "done": {"how": "finished"}})],
        );
        let router: Arc<dyn Router> = Arc::new(Services::new());
        let ops: &dyn DoorOps = &*fake;
        let said = router.call(ops, "voice/say", json!({"text": "Hi"})).await;
        assert_eq!(said, Ok(json!({"outcome": "spoken"})));
        let failed = router.call(ops, "lamp/socket", json!({})).await;
        assert!(failed.is_err());
    }

    #[tokio::test]
    async fn no_other_service_is_answered() {
        let fake = Arc::new(Fake::default());
        let door = services(&fake);
        for name in [
            "lamp/socket",
            "memory/call",
            "actions/call",
            "skills/call",
            "tasks/call",
            "apps/deploy",
            "apps/list",
        ] {
            assert!(call(&door, name, json!({})).await.is_err(), "{name}");
        }
        assert!(fake.ops().is_empty(), "nothing reached the door");
        assert!(
            call(&services(&fake), "voice/say", json!("not an object"))
                .await
                .is_err()
        );
    }
}
