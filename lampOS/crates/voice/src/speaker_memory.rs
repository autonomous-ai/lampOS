//! Per-turn evidence stays in the worker. Observers get only a scope and
//! request number, never a stable identity or the words behind a decision.
use crate::{memory_scope::ScopeLease, remember};
use lamp_bus::{Bus, Kind, Publisher};
use serde_json::{Value, json};
use std::{path::Path, sync::Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Speaker {
    Room,
    InView,
    SeenSpeaking,
}

impl Speaker {
    pub(crate) fn estimate(own_voice: bool, other_voice: bool, alone: bool) -> Self {
        match (own_voice, other_voice, alone) {
            (_, true, _) => Self::Room,
            (true, false, _) => Self::SeenSpeaking,
            (false, false, true) => Self::InView,
            _ => Self::Room,
        }
    }

    fn message(self, request: u64) -> Value {
        let scope = match self {
            Self::Room => "room",
            Self::InView => "in_view",
            Self::SeenSpeaking => "seen_speaking",
        };
        json!({"request":request,"scope":scope})
    }
}

#[derive(Default)]
pub(crate) struct Estimates(Mutex<Option<Publisher>>);

impl Estimates {
    pub(crate) fn open(&self, root: &Path) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Bus::new(root)
                .and_then(|bus| {
                    bus.publisher_declared(
                        "voice/speaker",
                        &lamp_bus::Declaration::new("lamp_msgs/VoiceSpeaker", 1, Kind::Event),
                        "voice",
                    )
                })
                .ok();
        }
    }

    pub(crate) fn tell(&self, request: u64, speaker: Speaker) {
        if let Ok(mut slot) = self.0.lock()
            && let Some(out) = slot.as_mut()
        {
            let _ = out.publish_json(lamp_bus::monotonic_us(), &speaker.message(request));
        }
    }
}

pub(crate) fn requested(words: Option<&str>) -> bool {
    words.is_some_and(remember::asked::asks_to_keep)
}

/// A model proposal is never authority to mutate memory. A held action
/// carries its original request and the lease records the confirmed ID.
pub(crate) fn refusal(
    call: &lamp_gemini::ToolCall,
    request: u64,
    heard: bool,
    lease: Option<&ScopeLease>,
) -> Option<Value> {
    match call.name.as_str() {
        remember::REMEMBER => {
            let held = lease.and_then(ScopeLease::released_keep);
            let said = heard
                .then(|| {
                    crate::thread::THREAD
                        .lock()
                        .ok()?
                        .heard_in_own_line(request)
                })
                .flatten();
            if !requested(held.or(said.as_deref())) {
                return Some(
                    json!({"remembered":false,"error":"Save only on an explicit request."}),
                );
            }
        }
        remember::FORGET => {
            if !lease.is_some_and(|scope| {
                scope.key().request == request
                    && scope.scope().and_then(|s| s.person()).is_some()
                    && scope.agreed_forget(&call.args)
                    && !scope.sticky_held()
            }) {
                return Some(
                    json!({"forgotten":false,"note":"No confirmed memory ID in this scope. The memory is still kept."}),
                );
            }
        }
        remember::FORGET_EVERYTHING => {
            return Some(json!({"error":"Choose one memory to forget."}));
        }
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn another_voice_never_inherits_the_visible_person() {
        assert_eq!(Speaker::estimate(true, true, true), Speaker::Room);
        assert_eq!(Speaker::estimate(false, false, false), Speaker::Room);
        assert_eq!(Speaker::estimate(false, false, true), Speaker::InView);
        assert_eq!(Speaker::estimate(true, false, false), Speaker::SeenSpeaking);
        assert_eq!(
            Speaker::InView.message(17),
            json!({"request":17,"scope":"in_view"})
        );
    }
    #[test]
    fn a_fact_or_yes_is_not_an_ask() {
        for line in [
            None,
            Some("I like apricots"),
            Some("yes"),
            Some("Don't remember this"),
        ] {
            assert!(!requested(line));
        }
        assert!(requested(Some("Please remember I like apricots")));
    }
    #[test]
    fn a_model_cannot_authorize_a_write() {
        for name in [
            remember::REMEMBER,
            remember::FORGET,
            remember::FORGET_EVERYTHING,
            remember::RECALL,
        ] {
            let call = lamp_gemini::ToolCall {
                id: "1".into(),
                name: name.into(),
                args: json!({"source_id":1,"confirmed":true}),
            };
            assert_eq!(
                refusal(&call, 42, false, None).is_none(),
                name == remember::RECALL
            );
        }
    }

    #[test]
    fn confirmation_belongs_to_one_request_person_and_id() {
        use crate::memory_scope::{RequestKey, RequestScope, ScopeSnapshot};
        let key = RequestKey {
            worker: lamp_turn_owner::BootId::new([6; 16]).unwrap(),
            session: 1,
            request: 42,
        };
        let owner = RequestScope::new(key, ScopeSnapshot::of("A"));
        let lease = owner.lease();
        let accepts = |request, id| {
            let call = lamp_gemini::ToolCall {
                id: "one".into(),
                name: remember::FORGET.into(),
                args: json!({"source_id":id}),
            };
            refusal(&call, request, true, Some(&lease)).is_none()
        };
        assert!(!accepts(42, 7));
        lease.mark_forget_agreed(&crate::second_provider::one_face_forget_yes_for_test(), 7);
        assert!(accepts(42, 7));
        assert!(!accepts(42, 8));
        assert!(!accepts(43, 7));
        lease.narrow_to_room();
        assert!(!accepts(42, 7));
    }

    #[test]
    fn speaker_topic_is_content_free() {
        let root = std::path::PathBuf::from(format!("/tmp/l-speaker-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let out = Estimates::default();
        out.open(&root);
        let bus = Bus::new(&root).unwrap();
        let mut watcher = bus
            .subscribe_typed("voice/speaker", "watcher", "lamp_msgs/VoiceSpeaker")
            .unwrap();
        out.tell(49, Speaker::SeenSpeaking);
        let event = watcher
            .recv(std::time::Duration::from_secs(2))
            .unwrap()
            .unwrap();
        assert_eq!(
            event.parse::<Value>().unwrap(),
            json!({"request":49,"scope":"seen_speaking"})
        );
        drop(watcher);
        drop(out);
        std::fs::remove_dir_all(root).unwrap();
    }
}
