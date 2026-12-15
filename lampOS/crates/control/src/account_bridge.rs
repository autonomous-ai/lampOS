//! The lamp-control half of a built-in app's account call (#10720): a request the door has judged goes out on
//! `app_account/request` and the answer comes back on `app_account/answer`, because only `lamp-cloud` holds the lamp's
//! key and the HTTP client. The bus is lossy, so a call that gets no answer in [`WAIT`] ends `no answer in time`, and the
//! rest is bounded here: calls of one app spaced a second apart (delayed, not refused), at most [`MOST_AT_ONCE`] waiting
//! at once, an answer taken only for the id asked.
use crate::app_account::Made;
use lamp_bus::{Bus, Publisher};
use lamp_msgs::{AppAccountAnswer, AppAccountRequest, MOST_BODY};
use lamp_skills::app_account::Checked;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a call waits for its answer: a little more than `lamp-cloud`'s own ten seconds.
pub const WAIT: Duration = Duration::from_secs(12);
/// The least time between two calls of one app.
pub const EVERY: Duration = Duration::from_secs(1);
/// The most calls waiting at once, all apps together.
pub const MOST_AT_ONCE: usize = 4;

pub struct Bridge {
    bus: Bus,
    out: Mutex<Publisher>,
    boot: u64,
    next: AtomicU64,
    /// Which of the [`MOST_AT_ONCE`] subscriber names are in use: a call holds one while it waits, so a name stays
    /// short (a bus name is at most 32 characters) however many calls the lamp makes.
    slots: Mutex<[bool; MOST_AT_ONCE]>,
    last: Mutex<HashMap<String, Instant>>,
}

/// A subscriber name held for a waiting call, given back when it ends.
struct Slot<'a>(&'a Mutex<[bool; MOST_AT_ONCE]>, usize);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.lock().expect("slots")[self.1] = false;
    }
}

impl Bridge {
    pub fn new(bus: &Bus) -> std::io::Result<Arc<Self>> {
        let out = bus.publisher_declared(
            AppAccountRequest::TOPIC,
            &AppAccountRequest::declaration(),
            "control",
        )?;
        Ok(Arc::new(Self {
            bus: bus.clone(),
            out: Mutex::new(out),
            boot: lamp_ipc::monotonic_us(),
            next: AtomicU64::new(0),
            slots: Mutex::new([false; MOST_AT_ONCE]),
            last: Mutex::new(HashMap::new()),
        }))
    }

    /// How long `app` must wait before its call may start, and the time it will start, noted. The calls of one app
    /// are spaced by [`EVERY`] (delayed, not refused: an app asks for a list and then for an item at once), so one
    /// app is held to about a call a second however fast it asks; a few waiting calls at most.
    fn pace(&self, app: &str) -> Option<Duration> {
        let mut last = self.last.lock().expect("last");
        let now = Instant::now();
        let start = last.get(app).map_or(now, |at| (*at + EVERY).max(now));
        if start.duration_since(now) > EVERY * 3 {
            return None;
        }
        if last.len() > 64 {
            last.retain(|_, at| *at + EVERY > now);
        }
        last.insert(app.to_owned(), start);
        Some(start.duration_since(now))
    }

    fn slot(&self) -> Option<Slot<'_>> {
        let mut slots = self.slots.lock().expect("slots");
        let free = slots.iter().position(|taken| !taken)?;
        slots[free] = true;
        Some(Slot(&self.slots, free))
    }

    /// `checked`, made for `app`: the backend's status and its JSON as bytes, or why not.
    pub async fn call(self: &Arc<Self>, app: &str, checked: &Checked) -> Made {
        let Some(slot) = self.slot() else {
            return Err("the lamp is busy with account calls: try again in a moment".into());
        };
        let Some(wait) = self.pace(app) else {
            return Err("too many account calls at once: try again in a moment".into());
        };
        tokio::time::sleep(wait).await;
        let request = AppAccountRequest {
            id: format!(
                "{}-{}",
                self.boot,
                self.next.fetch_add(1, Ordering::Relaxed)
            ),
            app: app.to_owned(),
            method: checked.method.to_owned(),
            path: checked.path.clone(),
        };
        let me = self.clone();
        let index = slot.1;
        let finished = tokio::task::spawn_blocking(move || {
            let _held = Slot(&me.slots, index);
            me.round_trip(&request, index)
        });
        std::mem::forget(slot);
        finished
            .await
            .map_err(|_| "the account call broke off".to_owned())?
    }

    /// Subscribes before it asks, so the answer cannot arrive unheard, then waits for the answer to this id only.
    fn round_trip(&self, request: &AppAccountRequest, slot: usize) -> Made {
        let name = format!("control_acct_{slot}");
        let mut answers = self
            .bus
            .subscribe_typed(AppAccountAnswer::TOPIC, &name, AppAccountAnswer::TYPE)
            .map_err(|_| "the lamp's account calls are not on".to_owned())?;
        self.out
            .lock()
            .expect("out")
            .publish_json(lamp_ipc::monotonic_us(), request)
            .map_err(|_| "the lamp's account calls are not on".to_owned())?;
        let until = Instant::now() + WAIT;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            let Ok(Some(message)) = answers.recv(left.min(Duration::from_millis(250))) else {
                continue;
            };
            let Ok(answer) = message.parse::<AppAccountAnswer>() else {
                continue;
            };
            if answer.id != request.id {
                continue;
            }
            if let Some(why) = answer.why {
                return Err(why);
            }
            let bytes = if answer.body.is_null() {
                Vec::new()
            } else {
                serde_json::to_vec(&answer.body).map_err(|_| "the answer is not JSON".to_owned())?
            };
            if bytes.len() > MOST_BODY {
                return Err("the answer is too large".into());
            }
            return Ok((answer.status, bytes));
        }
        Err("no answer in time".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bus(tag: &str) -> Bus {
        let dir = std::env::temp_dir().join(format!("lampos-bridge-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Bus::new(dir).unwrap()
    }

    fn checked(path: &str) -> Checked {
        Checked {
            method: "GET",
            path: path.into(),
            body: None,
        }
    }

    /// A stand-in for lamp-cloud: answers each request with `answer(request)` until the test ends.
    fn cloud(bus: &Bus, answer: fn(&AppAccountRequest) -> Option<AppAccountAnswer>) {
        let mut requests = bus
            .subscribe_typed(
                AppAccountRequest::TOPIC,
                "fake_cloud",
                AppAccountRequest::TYPE,
            )
            .unwrap();
        let mut out = bus
            .publisher_declared(
                AppAccountAnswer::TOPIC,
                &AppAccountAnswer::declaration(),
                "cloud",
            )
            .unwrap();
        std::thread::spawn(move || {
            while let Ok(message) = requests.recv(Duration::from_secs(5)) {
                if let Some(request) = message.and_then(|m| m.parse::<AppAccountRequest>().ok())
                    && let Some(reply) = answer(&request)
                {
                    let _ = out.publish_json(lamp_ipc::monotonic_us(), &reply);
                }
            }
        });
    }

    #[tokio::test]
    async fn a_call_goes_out_and_the_answer_for_its_id_comes_back() {
        let bus = bus("ok");
        cloud(&bus, |request| {
            assert_eq!(
                (request.app.as_str(), request.path.as_str()),
                ("radio-drama", "/radio-drama/series")
            );
            Some(AppAccountAnswer {
                id: request.id.clone(),
                status: 200,
                body: serde_json::json!({"series": []}),
                why: None,
            })
        });
        let bridge = Bridge::new(&bus).unwrap();
        let (status, bytes) = bridge
            .call("radio-drama", &checked("/radio-drama/series"))
            .await
            .unwrap();
        assert_eq!(status, 200);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            serde_json::json!({"series": []})
        );
    }

    #[tokio::test]
    async fn a_reason_from_cloud_comes_back_as_the_error_and_a_strangers_answer_is_ignored() {
        let bus = bus("why");
        cloud(&bus, |request| {
            // First an answer for another id, which must be ignored, then the real one.
            Some(AppAccountAnswer {
                id: format!("{}-not", request.id),
                status: 200,
                body: serde_json::json!({"forged": true}),
                why: None,
            })
        });
        let mut other = bus
            .publisher_declared(
                AppAccountAnswer::TOPIC,
                &AppAccountAnswer::declaration(),
                "cloud2",
            )
            .unwrap();
        let bridge = Bridge::new(&bus).unwrap();
        let asked = tokio::spawn({
            let bridge = bridge.clone();
            async move {
                bridge
                    .call("radio-drama", &checked("/radio-drama/series"))
                    .await
            }
        });
        tokio::time::sleep(Duration::from_millis(500)).await;
        let _ = other.publish_json(
            lamp_ipc::monotonic_us(),
            &AppAccountAnswer {
                id: format!("{}-0", bridge.boot),
                status: 0,
                body: serde_json::Value::Null,
                why: Some("no connection".into()),
            },
        );
        assert_eq!(asked.await.unwrap(), Err("no connection".to_owned()));
    }

    #[tokio::test]
    async fn an_apps_calls_are_spaced_not_refused_and_four_slots_are_all_there_are() {
        let bus = bus("pace");
        let bridge = Bridge::new(&bus).unwrap();
        assert_eq!(bridge.pace("radio-drama"), Some(Duration::ZERO));
        let second = bridge.pace("radio-drama").unwrap();
        assert!(second > Duration::from_millis(800) && second <= EVERY);
        assert!(bridge.pace("another") == Some(Duration::ZERO));
        // A fourth queued call of one app is too many.
        let _ = bridge.pace("radio-drama");
        let _ = bridge.pace("radio-drama");
        assert!(bridge.pace("radio-drama").is_none());
        let held: Vec<_> = (0..MOST_AT_ONCE).map(|_| bridge.slot().unwrap()).collect();
        assert!(bridge.slot().is_none());
        let busy = bridge.call("third", &checked("/radio-drama/series")).await;
        assert!(busy.unwrap_err().contains("busy"));
        drop(held);
        assert!(bridge.slot().is_some());
    }
}
