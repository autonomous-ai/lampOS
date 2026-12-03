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
//! The body lease a `look` or a `move` needs is the lamp's to take, renew and
//! give back: taken at the first such call, renewed while calls come, given
//! back [`LEASE_IDLE`] after the last (and the door gives it back when the
//! connection closes). One lost under a call is taken again once.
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
const LEASE_FOR: Duration = Duration::from_secs(30);
/// A held lease is renewed once less than this is left.
const RENEW_BELOW: Duration = Duration::from_secs(15);
/// The lease is given back this long after the last body call.
pub const LEASE_IDLE: Duration = Duration::from_secs(10);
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

/// The body lease the services hold for the client.
#[derive(Default)]
struct Lease {
    id: Option<String>,
    until: Option<Instant>,
    /// Counts the body calls: the idle release looks whether it is still the
    /// last.
    last: u64,
}

struct Inner {
    ops: Arc<dyn DoorOps>,
    lease: tokio::sync::Mutex<Lease>,
    /// The engine of each task this connection started, for `store`.
    engines: Mutex<HashMap<String, String>>,
    news: mpsc::Sender<Value>,
    pump: Mutex<Option<mpsc::Receiver<Value>>>,
    idle: Duration,
}

/// The services of one connection.
#[derive(Clone)]
pub struct Services {
    inner: Arc<Inner>,
}

impl Services {
    pub fn new(ops: Arc<dyn DoorOps>) -> Self {
        Self::with_idle(ops, LEASE_IDLE)
    }

    /// With the body lease given back `idle` after the last body call.
    pub fn with_idle(ops: Arc<dyn DoorOps>, idle: Duration) -> Self {
        let (news, own) = mpsc::channel(EVENTS_QUEUED);
        Self {
            inner: Arc::new(Inner {
                ops,
                lease: tokio::sync::Mutex::new(Lease::default()),
                engines: Mutex::new(HashMap::new()),
                news,
                pump: Mutex::new(Some(own)),
                idle,
            }),
        }
    }

    /// Call `service` with `request`, a JSON object. `Ok` is the answer, a
    /// refusal of the lamp's included; `Err` is a call that failed, told to
    /// the client as a `serviceCallFailure`.
    pub async fn call(&self, service: &str, request: Value) -> Result<Value, String> {
        let Value::Object(request) = request else {
            return Err("the request is a JSON object".into());
        };
        match service {
            "voice/say" => self.say(request).await,
            "body/mood" => self.mood(request).await,
            "body/gaze" => self.gaze(request).await,
            "light/request" => self.light(request).await,
            "think/fast" => self.think_fast(request).await,
            "think/slow" => self.think_slow(request).await,
            other => Err(format!("no service {other}")),
        }
    }

    async fn op(&self, request: Value) -> Value {
        self.inner.ops.op(request).await
    }

    /// `voice/say`: `text` (said as written unless `exact` is false, then the
    /// voice rephrases it) or `cue: "hum"`. The kit's `priority`,
    /// `expires_in_ms`, `quiet` and `skill` are the door's to decide and are
    /// not passed.
    async fn say(&self, request: Map<String, Value>) -> Result<Value, String> {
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
        let reply = self.op(door).await;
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
    async fn mood(&self, request: Map<String, Value>) -> Result<Value, String> {
        if let Some(name) = request.get("gesture") {
            let name = name.as_str().ok_or("gesture is a name")?;
            let reply = self.op(json!({"op": "gesture", "name": name})).await;
            return sent(&reply);
        }
        if let Some(feeling) = request.get("mood") {
            let feeling = feeling.as_str().ok_or("mood is a name")?;
            let level = request.get("level").and_then(Value::as_f64).unwrap_or(0.5);
            let reply = self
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
                .with_body_lease(json!({"op": "move", "step_ms": step_ms, "frames": frames}))
                .await;
            return sent(&reply);
        }
        Err("gesture, mood (with level) or move".into())
    }

    /// `body/gaze`: `face` an object (the lamp looks at the face it sees: it
    /// has no use for the kit's picture coordinates) or `null` (nothing to
    /// look at: nothing sent), or `yaw` and/or `pitch` in degrees.
    async fn gaze(&self, request: Map<String, Value>) -> Result<Value, String> {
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
        let reply = self.with_body_lease(json!({"op": "look", "at": at})).await;
        sent(&reply)
    }

    /// `light/request`: the kit's `LightRequest`: `light` `{colour, level}`
    /// (and `pattern`), or `pixels`/`rgb`; `for_ms` for how long (10 s unless
    /// given, 30 s at most). The claim's source, priority and clock are the
    /// door's own: it stamps its own.
    async fn light(&self, request: Map<String, Value>) -> Result<Value, String> {
        let for_ms = request
            .get("for_ms")
            .and_then(Value::as_u64)
            .unwrap_or(LIGHT_DEFAULT_MS)
            .clamp(1, LIGHT_MOST_MS);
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
        sent(&self.op(op).await)
    }

    /// `think/fast`: `prompt` and optional `system`; the answer is `{"text"}`
    /// or `{"error"}`, as the model gives it.
    async fn think_fast(&self, request: Map<String, Value>) -> Result<Value, String> {
        let prompt = request
            .get("prompt")
            .and_then(Value::as_str)
            .ok_or("prompt is the question")?;
        let mut op = json!({"op": "think.fast", "text": prompt});
        if let Some(system) = request.get("system").and_then(Value::as_str) {
            op["system"] = json!(system);
        }
        let reply = self.op(op).await;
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
    async fn think_slow(&self, request: Map<String, Value>) -> Result<Value, String> {
        let task = request
            .get("task")
            .and_then(Value::as_str)
            .filter(|task| !task.trim().is_empty())
            .ok_or("expected {task: string}")?;
        let reply = self.op(json!({"op": "agent.task", "text": task})).await;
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
        let _ = self.inner.news.try_send(event(&id, &engine, "queued"));
        Ok(json!({"task_id": id, "store": engine}))
    }

    /// The news of this connection's slow tasks, as the kit's
    /// `think/slow/events` says it: `{"task_id","store","state",
    /// "completion":"unverified"}`, a working one with its `step`, a finished
    /// one with its `answer` (untrusted text). Taken once; the channel ends
    /// with the door's events.
    pub fn slow_events(&self) -> Option<mpsc::Receiver<Value>> {
        let mut own = self
            .inner
            .pump
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        let mut door = self.inner.ops.events();
        let (out, events) = mpsc::channel(EVENTS_QUEUED);
        let inner = self.inner.clone();
        tokio::spawn(async move {
            let mut door_open = true;
            loop {
                let next = tokio::select! {
                    biased;
                    () = out.closed() => return,
                    own_next = own.recv() => match own_next {
                        Some(next) => next,
                        None => return,
                    },
                    door_next = door.recv(), if door_open => match door_next {
                        Some(door_event) => match inner.mapped(&door_event) {
                            Some(next) => next,
                            // Not a task of ours, or not news the kit has.
                            None => continue,
                        },
                        None => {
                            door_open = false;
                            continue;
                        }
                    },
                };
                if out.send(next).await.is_err() {
                    return;
                }
            }
        });
        Some(events)
    }

    /// A door request that needs the body lease, with the lease taken (or
    /// renewed) first and, once the call is over, given back after the idle
    /// time. A lease the door says is lost is taken again, once.
    async fn with_body_lease(&self, request: Value) -> Value {
        for attempt in 0..2 {
            if let Err(reply) = self.ensure_lease().await {
                return reply;
            }
            let reply = self.op(request.clone()).await;
            if attempt == 0 && Refusal::of(&reply).is_some_and(|refusal| refusal.lease_gone()) {
                *self.inner.lease.lock().await = Lease::default();
                continue;
            }
            self.release_later().await;
            return reply;
        }
        unreachable!("the second attempt returns")
    }

    /// The lease held and fresh, taken or renewed as it needs; or the door's
    /// refusal of it, as the call's reply.
    async fn ensure_lease(&self) -> Result<(), Value> {
        let mut lease = self.inner.lease.lock().await;
        let for_ms = u64::try_from(LEASE_FOR.as_millis()).unwrap_or(30_000);
        if let (Some(id), Some(until)) = (lease.id.clone(), lease.until) {
            let left = until.saturating_duration_since(Instant::now());
            if left > RENEW_BELOW {
                return Ok(());
            }
            let renewed = self
                .op(json!({"op": "lease.renew", "lease": id, "for_ms": for_ms}))
                .await;
            if Refusal::of(&renewed).is_none() {
                lease.until = Some(Instant::now() + LEASE_FOR);
                return Ok(());
            }
            *lease = Lease::default();
        }
        let taken = self
            .op(json!({"op": "lease.take", "parts": ["body"], "for_ms": for_ms, "why": "ros-style program"}))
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
        lease.until = Some(Instant::now() + LEASE_FOR);
        Ok(())
    }

    /// Give the lease back once no body call has come for the idle time.
    async fn release_later(&self) {
        let last = {
            let mut lease = self.inner.lease.lock().await;
            lease.last += 1;
            lease.last
        };
        let inner = self.inner.clone();
        tokio::spawn(async move {
            tokio::time::sleep(inner.idle).await;
            let mut lease = inner.lease.lock().await;
            if lease.last != last {
                return;
            }
            if let Some(id) = lease.id.take() {
                lease.until = None;
                let _ = inner
                    .ops
                    .op(json!({"op": "lease.release", "lease": id}))
                    .await;
            }
        });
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

/// The session's router: the services of this connection. `ops` is the
/// connection's own door ([`Services::new`] was given the same one: the lease
/// the services hold must be given back through it after the call is over).
impl Router for Services {
    fn call<'a>(
        &'a self,
        _ops: &'a dyn DoorOps,
        service: &'a str,
        request: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>> {
        Box::pin(Services::call(self, service, request))
    }

    fn slow_events(&self) -> Option<mpsc::Receiver<Value>> {
        Services::slow_events(self)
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

    fn services(fake: &Arc<Fake>) -> Services {
        Services::with_idle(fake.clone(), Duration::from_millis(50))
    }

    async fn call(services: &Services, name: &str, request: Value) -> Result<Value, String> {
        services.call(name, request).await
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
    async fn the_body_lease_is_taken_once_renewed_never_doubled_and_given_back_when_idle() {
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
        // Idle: given back (50 ms in this test).
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert_eq!(
            fake.asked("lease.release"),
            [json!({"op": "lease.release", "lease": "l_1"})]
        );
        // And taken again for the next.
        let _ = call(&door, "body/gaze", json!({"face": {"x": 0.1, "y": 0.0}})).await;
        assert_eq!(fake.asked("lease.take").len(), 2);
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
        let mut news = door.slow_events().expect("the news, once");
        assert!(door.slow_events().is_none());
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
        let queued = next_news(&mut news).await;
        assert_eq!(queued["state"], "queued");
        assert_eq!(
            (queued["task_id"].clone(), queued["store"].clone()),
            (json!("7"), json!("openclaw"))
        );
        let working = next_news(&mut news).await;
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
        let router: Arc<dyn Router> = Arc::new(services(&fake));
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
            services(&fake)
                .call("voice/say", json!("not an object"))
                .await
                .is_err()
        );
    }
}
