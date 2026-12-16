//! pai-npu's answers to `npu/infer` (docs/npu.md, "Ops and answers"),
//! the private call pai-control asks on the bus (`crate::services`):
//!
//! - `{"op":"pose","client":"c_…"}`, the JPEG attached →
//!   `{"ok":true,"pose":{"score","keypoints":[{"x","y","score"}…17]}|null,
//!   "width","height","model","ms":{"decode","npu","post","total"}}`, or
//!   `{"ok":false,"code","why","retry_ms"?}` with `code` one of `private`,
//!   `rate`, `busy`, `preparing`, `unavailable`, `bad_request`.
//! - `{"op":"status"}` → what the service has (`Service::status`).
//!
//! Only pai-control.service as `pai` may ask (`NpuInfer::CALLERS`, the
//! kernel naming each caller), so an app reaches `pose` only through
//! pai-control, whose grant check comes first.
use crate::service::{Conditions, Service};
use pai_msgs::{BoardHeat, HeatLevel};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc, time::Instant};

/// The longest client name taken.
pub(crate) const MOST_CLIENT: usize = 64;

/// The answer to one ask: its body, and the JPEG attached to it, if any.
pub fn answer(
    service: &Arc<Service>,
    asked: &Value,
    jpeg: Option<&[u8]>,
    now: Instant,
    conditions: &dyn Fn() -> Conditions,
) -> Value {
    let bad = |why: &str| json!({"ok": false, "code": "bad_request", "why": why});
    match asked["op"].as_str() {
        Some("status") => service.status(),
        Some(crate::service::POSE) => {
            let Some(client) = asked["client"]
                .as_str()
                .filter(|client| !client.is_empty() && client.len() <= MOST_CLIENT)
            else {
                return bad("client: the asker's id");
            };
            let Some(jpeg) = jpeg else {
                return bad("jpeg: a JPEG attached");
            };
            match service.pose(client, jpeg, now, conditions) {
                Ok(answer) => answer,
                Err(refused) => refused.json(),
            }
        }
        _ => bad("op: pose or status"),
    }
}

/// The lamp's privacy and the board's heat, from the bus under `root`:
/// private when the microphone's privacy lease says so (as pai-control's
/// watch reads `voice/privacy`), or when the bus can't be read; the heat
/// ok when none is said or it has run out (`BoardHeat`'s own rule).
pub fn conditions(root: &Path) -> Conditions {
    let Ok(bus) = pai_bus::Bus::new(root) else {
        return Conditions {
            private: true,
            heat: HeatLevel::Ok,
        };
    };
    let private = match bus.latest(pai_msgs::MicrophonePrivacy::TOPIC) {
        Ok(None) => false,
        Ok(Some(message)) => serde_json::from_slice::<Value>(&message.payload)
            .map_or(true, |payload| {
                payload["permitted"] == false || payload["physical_muted"] == true
            }),
        Err(_) => true,
    };
    let heat = match bus.latest(BoardHeat::TOPIC) {
        Ok(Some(message)) if !message.expired => {
            serde_json::from_slice::<BoardHeat>(&message.payload)
                .ok()
                .filter(|heat| heat.check().is_ok())
                .map_or(HeatLevel::Ok, |heat| heat.level)
        }
        _ => HeatLevel::Ok,
    };
    Conditions { private, heat }
}

/// A pose-using app installed under `apps`: the model is fetched now, not
/// at the app's first ask. A lamp with no such app fetches nothing. Whether
/// one is installed.
pub fn apps_tick(service: &Arc<Service>, apps: &Path, now: Instant) -> bool {
    let uses = crate::apps::any_uses(apps, crate::service::POSE);
    if uses {
        let _ = service.prepare(now);
    }
    uses
}
