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
    pub(crate) fn estimate(own_voice: bool, other_voice: bool, in_view: bool) -> Self {
        match (own_voice, other_voice, in_view) {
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

pub(crate) const REMOVE_IN_APP: &str = "In the app, open the lamp's list of faces, choose your name, and remove both your face and your memories.";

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

/// The setup owner remains readable without a fresh match. A fallback
/// carries no proof of presence and cannot authorize a deletion.
pub(crate) fn private_context(
    scope: crate::memory_scope::ScopeSnapshot,
) -> crate::memory_scope::ScopeSnapshot {
    if !crate::person::private_room() {
        return scope;
    }
    let owners = crate::person::owner_ids();
    let matched = scope
        .person()
        .filter(|id| owners.iter().any(|known| known == id));
    match (matched, owners.first()) {
        // A short gap carries the last match but supplies no new evidence.
        // Keep the same owner's note without naming them during the gap.
        (Some(id), _) if scope.held() => crate::memory_scope::ScopeSnapshot::lamp_line_of(id),
        (None, Some(owner)) => crate::memory_scope::ScopeSnapshot::lamp_line_of(owner),
        _ => scope,
    }
}

pub(crate) fn requested(words: Option<&str>) -> bool {
    words.is_some_and(remember::asked::asks_to_keep)
}

/// Resolve one explicit request before any generic hold. Poll the lookup
/// only for a new spoken ask. A failed lookup cannot fall through to a
/// last-entry deletion. The dispatcher checks the lease again at write time.
pub(crate) async fn before_forget(
    name: &str,
    args: &Value,
    lease: Option<&ScopeLease>,
    spoken: Option<&str>,
    already_ran: bool,
    lookup: impl std::future::Future<Output = Option<Value>>,
) -> Option<Value> {
    match name {
        remember::REMEMBER if remember::corrects(name, args) && !requested(spoken) => {
            Some(json!({"remembered":false,"error":"Save only on an explicit request."}))
        }
        remember::FORGET_EVERYTHING => Some(json!({"error":"Choose one memory to forget."})),
        remember::FORGET if !lease.is_some_and(|scope| scope.agreed_forget(args)) => {
            if !already_ran
                && spoken.is_some_and(remember::asks_to_forget)
                && let Some(question) = lookup.await
            {
                return Some(question);
            }
            Some(json!({"error":"No confirmed memory ID."}))
        }
        _ => None,
    }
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
    fn private_context_is_not_proof_of_presence_or_consent() {
        use crate::memory_scope::{RequestKey, RequestScope, ScopeSnapshot};
        crate::person::set_private_room_for_test(Some(true));
        let key = RequestKey {
            worker: lamp_turn_owner::BootId::new([31; 16]).unwrap(),
            session: 31,
            request: 701,
        };
        for admitted in [
            ScopeSnapshot::of("A"),
            ScopeSnapshot::sticky_of("A"),
            ScopeSnapshot::held_of("A"),
        ] {
            let request = RequestScope::new(key, admitted);
            let lease = request.lease();
            lease.keep_private_context();
            assert_eq!(
                lease.scope().unwrap().note_person(),
                Some(remember::person_id("A").as_str())
            );
            assert!(lease.sticky_held() && lease.forgets_need_mouth());
            assert!(!lease.in_view_by_one_face() && !lease.theirs_for_a_yes());
            assert!(!crate::services::alone_in(Some(1), lease.sticky_held()));
            lease.narrow_to_room();
            lease.keep_private_context();
            assert!(lease.scope().unwrap().person().is_none());
        }
        crate::person::set_private_room_for_test(None);
    }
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

    #[tokio::test]
    async fn only_a_fresh_spoken_ask_resolves_a_forget() {
        let args = json!({"source_id":7});
        for (words, ran) in [
            (None, false),
            (Some("yes"), false),
            (Some("forget my bicycle"), true),
        ] {
            let result = before_forget(remember::FORGET, &args, None, words, ran, async {
                panic!("unexpected lookup")
            })
            .await
            .unwrap();
            assert!(result.get("error").is_some());
        }
        let words = Some("Lamp, forget my bicycle.");
        let failed = before_forget(remember::FORGET, &args, None, words, false, async { None })
            .await
            .unwrap();
        assert!(failed.get("error").is_some());
        let question = json!({"held":"Forget the bicycle?"});
        assert_eq!(
            before_forget(remember::FORGET, &args, None, words, false, async {
                Some(question.clone())
            })
            .await,
            Some(question.clone())
        );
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
