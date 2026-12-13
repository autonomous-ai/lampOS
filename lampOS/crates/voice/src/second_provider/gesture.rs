//! A single nod offered only to the experimental loopback chat.
//! Expression owns movement. Delivery never means a nod was performed.
use lamp_bus::Bus;
use lamp_msgs::{
    ClockStamp, ExpressionGesture, ExpressionGestureRequest as Request, ExpressionState, Voice,
    VoiceEvent, VoiceTiming,
};
use std::sync::{Arc, Mutex};

pub(super) const NAME: &str = "gesture";

#[derive(PartialEq, Eq, Clone)]
struct Turn {
    voice: String,
    planner: String,
    clock: String,
    number: u64,
}

#[derive(Default)]
struct State {
    through: u64,
    sequence: u64,
    grant: Option<(Turn, String)>,
}

pub(super) struct Port {
    bus: Bus,
    state: Mutex<State>,
}

pub(super) struct Offer(Arc<Port>, Turn);

impl Offer {
    /// Only a response to a request which actually carried this tool
    /// can authorize it. The relay and unrelated calls have no offer.
    pub(super) fn received(&self, calls: &[super::net::ToolCall]) {
        if let Some(call) = calls.iter().find(|c| c.name == NAME)
            && !call.id.is_empty()
            && call.id.len() <= 256
            && call.args == serde_json::json!({"name":"nod"})
            && let Ok(mut state) = self.0.state.lock()
            && self.1.number > state.through
        {
            state.grant = Some((self.1.clone(), call.id.clone()));
        }
    }
}

impl Port {
    pub(super) fn new(bus: Bus) -> Self {
        Self {
            bus,
            state: Mutex::default(),
        }
    }

    fn current(&self, now: u64) -> Option<Turn> {
        let v = self.bus.latest(VoiceTiming::TOPIC).ok()??;
        let e = self.bus.latest(ExpressionState::TOPIC).ok()??;
        if v.expired
            || e.expired
            || v.header.source != Request::SOURCE
            || e.header.source != ExpressionState::SOURCE
            || v.header.type_name.as_deref() != Some(VoiceTiming::TYPE)
            || e.header.type_name.as_deref() != Some(ExpressionState::TYPE)
        {
            return None;
        }
        let voice: VoiceTiming = serde_json::from_slice(&v.payload).ok()?;
        let planner: ExpressionState = serde_json::from_slice(&e.payload).ok()?;
        voice.check().ok()?;
        planner.check().ok()?;
        if !planner.enabled
            || planner.says_asleep()
            || voice.turn == 0
            || voice.turn != voice.request
            || planner.turn != Some(voice.turn)
            || planner.request != Some(voice.request)
            || !matches!(voice.state, Voice::Thinking | Voice::Speaking)
            || !matches!(voice.event, VoiceEvent::State | VoiceEvent::Scheduled)
            || voice.stamp.clock_id != planner.stamp.clock_id
            || now.checked_sub(voice.stamp.at_us)? >= 500_000
            || now.checked_sub(planner.stamp.at_us)? >= ExpressionState::LASTS_US
            || !self
                .bus
                .subscribers(Request::TOPIC)
                .ok()?
                .iter()
                .any(|s| s.listening && s.socket.starts_with("expression."))
        {
            return None;
        }
        Some(Turn {
            voice: voice.session_id,
            planner: e.header.boot,
            clock: voice.stamp.clock_id,
            number: voice.turn,
        })
    }

    pub(super) fn offer(self: &Arc<Self>, now: u64) -> Option<Offer> {
        let turn = self.current(now)?;
        (turn.number > self.state.lock().ok()?.through).then(|| Offer(self.clone(), turn))
    }

    pub(super) fn declare(self: &Arc<Self>, tools: &mut Vec<lamp_gemini::Tool>) {
        if tools.len() < super::MAX_TOOLS
            && !tools.iter().any(|t| t.name == NAME)
            && self.offer(lamp_ipc::monotonic_us()).is_some()
        {
            tools.push(lamp_gemini::Tool {
                name: NAME.into(),
                description:"Request one small nod during this spoken reply. Continue answering. Movement is not guaranteed.".into(),
                parameters:Some(serde_json::json!({"type":"object","properties":{"name":{"type":"string","enum":["nod"]}},"required":["name"],"additionalProperties":false})),
                silent:false,
            });
        }
    }

    pub(super) fn retire(&self, through: u64) {
        if let Ok(mut state) = self.state.lock() {
            state.through = state.through.max(through);
            state.grant.take_if(|(turn, _)| turn.number <= through);
        }
    }

    pub(super) fn send(&self, request: u64, id: &str, now: u64) -> Option<()> {
        let mut state = self.state.lock().ok()?;
        let (turn, _) = state
            .grant
            .take_if(|(turn, call)| turn.number == request && call == id)?;
        if request <= state.through || self.current(now)? != turn {
            return None;
        }
        // Consume before publication. An uncertain send is never replayed.
        state.through = request;
        state.sequence = state.sequence.checked_add(1)?;
        let event = Request {
            stamp: ClockStamp {
                clock_id: turn.clock,
                at_us: now,
                sequence: state.sequence,
            },
            session_id: turn.voice,
            expression_session_id: turn.planner,
            turn: request,
            request,
            name: ExpressionGesture::Nod,
            valid_until_us: now.checked_add(Request::MAX_US)?,
        };
        event.check().ok()?;
        let mut out = self
            .bus
            .publisher_declared(Request::TOPIC, &Request::declaration(), Request::SOURCE)
            .ok()?;
        out.publish_json(now, &event).ok()?;
        out.subscribers()
            .iter()
            .any(|s| s.socket.starts_with("expression.") && s.delivered > 0)
            .then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::second_provider::net::{ChatEvent, Message, ToolCall};
    use crate::second_provider::services::{
        Net, Services,
        tests::{SSE, config_at, stub},
    };
    use lamp_bus::{Publisher, Subscriber};
    use lamp_ipc::monotonic_us;
    use serde_json::json;
    use std::{path::PathBuf, time::Duration};

    struct Desk {
        root: PathBuf,
        port: Arc<Port>,
        v: Publisher,
        e: Publisher,
        sub: Subscriber,
        voice: VoiceTiming,
        planner: ExpressionState,
    }
    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
    impl Desk {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let root = PathBuf::from(format!(
                "/tmp/nod-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir(&root).unwrap();
            let bus = Bus::new(&root).unwrap();
            let sub = bus
                .subscribe_typed(Request::TOPIC, "expression", Request::TYPE)
                .unwrap();
            let v = bus
                .publisher_declared(VoiceTiming::TOPIC, &VoiceTiming::declaration(), "voice")
                .unwrap();
            let e = bus
                .publisher_declared(
                    ExpressionState::TOPIC,
                    &ExpressionState::declaration(),
                    "expression",
                )
                .unwrap();
            let stamp = ClockStamp {
                clock_id: "boot".into(),
                at_us: monotonic_us(),
                sequence: 1,
            };
            let voice = VoiceTiming {
                stamp: stamp.clone(),
                session_id: "v1".into(),
                turn: 7,
                request: 7,
                state: Voice::Thinking,
                event: VoiceEvent::State,
                first_audio_us: None,
                accepting_input: false,
            };
            let planner = ExpressionState {
                stamp,
                enabled: true,
                turn: Some(7),
                request: Some(7),
                behaviours: vec![],
                missing: vec![],
                warnings: vec![],
                body: false,
                light: false,
                asleep: Some(false),
            };
            let mut this = Self {
                root,
                port: Arc::new(Port::new(bus)),
                v,
                e,
                sub,
                voice,
                planner,
            };
            this.refresh();
            this
        }
        fn refresh(&mut self) {
            let now = monotonic_us();
            self.voice.stamp.at_us = now;
            self.planner.stamp.at_us = now;
            self.v.publish_json(now, &self.voice).unwrap();
            self.e.publish_json(now, &self.planner).unwrap();
        }
        fn grant(&self, args: serde_json::Value) {
            self.port
                .offer(monotonic_us())
                .unwrap()
                .received(&[ToolCall {
                    id: "a".into(),
                    name: NAME.into(),
                    args,
                    extra: None,
                }]);
        }
        fn empty(&mut self) {
            assert!(self.sub.recv(Duration::from_millis(5)).unwrap().is_none());
        }
    }
    #[test]
    fn replay_rejects_stale_wrong_turn_cancelled_restarted_and_inactive_requests() {
        for why in [
            "stale",
            "other",
            "cancel",
            "voice",
            "planner",
            "disabled",
            "sleep",
            "interrupted",
            "finished",
            "clock",
            "mute",
            "no_listener",
        ] {
            let mut d = Desk::new();
            d.grant(json!({"name":"nod"}));
            match why {
                "stale" => (),
                "other" => d.planner.turn = Some(9),
                "cancel" => d.port.retire(7),
                "voice" => d.voice.session_id = "v2".into(),
                "planner" => {
                    d.e = d
                        .port
                        .bus
                        .publisher_declared(
                            ExpressionState::TOPIC,
                            &ExpressionState::declaration(),
                            "expression",
                        )
                        .unwrap()
                }
                "disabled" => d.planner.enabled = false,
                "sleep" => d.planner.asleep = Some(true),
                "interrupted" => {
                    d.voice.state = Voice::Listening;
                    d.voice.event = VoiceEvent::Interrupted;
                }
                "finished" => {
                    d.voice.state = Voice::Resting;
                    d.voice.event = VoiceEvent::Finished;
                }
                "clock" => d.planner.stamp.clock_id = "other".into(),
                "mute" => d.voice.state = Voice::Resting,
                "no_listener" => {
                    d.sub = d
                        .port
                        .bus
                        .subscribe_typed(Request::TOPIC, "observer", Request::TYPE)
                        .unwrap()
                }
                _ => unreachable!(),
            }
            d.refresh();
            let now = monotonic_us() + if why == "stale" { 500_000 } else { 0 };
            assert!(d.port.send(7, "a", now).is_none(), "{why}");
            d.empty();
        }
    }

    #[test]
    fn replay_requires_the_offered_call_and_exact_arguments() {
        let mut d = Desk::new();
        for args in [
            json!({}),
            json!({"name":"nod","angle":1}),
            json!({"name":"tilt"}),
        ] {
            d.grant(args);
            assert!(d.port.send(7, "a", monotonic_us()).is_none());
        }
        d.grant(json!({"name":"nod"}));
        assert!(d.port.send(8, "a", monotonic_us()).is_none());
        assert!(d.port.send(7, "different", monotonic_us()).is_none());
        d.empty();
    }

    #[tokio::test]
    async fn loopback_stream_grants_one_request_and_never_an_actuator_command() {
        use crate::second_config::{DEEPSEEK_BASE_URL_ENV, LOOPBACK_SERVICES_ENV};
        use futures_util::StreamExt;
        let mut d = Desk::new();
        let delta = json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","type":"function","function":{"name":"gesture","arguments":"{\"name\":\"nod\"}"}}]},"finish_reason":"tool_calls"}]});
        let adapter = stub(
            "authorization: Bearer loopback-test",
            vec![(
                "/v1/chat/completions",
                Some((
                    SSE,
                    format!("data: {delta}\n\ndata: [DONE]\n\n").into_bytes(),
                )),
            )],
        )
        .await;
        let relay = stub("original", vec![]).await;
        let mut config = config_at("nod", "original", &relay.url, "x");
        config.hosted.deepseek_base_url = Some(relay.url.clone());
        let plain = Net::new(config.clone(), Arc::new(Vec::new)).unwrap();
        plain.bind_gesture(Some(&d.root));
        let text = [Message::user("synthetic")];
        assert_eq!(plain.declares(&text, &[], NAME), Some(false));
        assert!(!plain.request_nod(7, "a"));
        let config = config
            .with_environment(|name| match name {
                LOOPBACK_SERVICES_ENV => Some("on".into()),
                DEEPSEEK_BASE_URL_ENV => Some(format!("{}/v1", adapter.url).into()),
                _ => None,
            })
            .unwrap();
        let net = Net::new(config, Arc::new(Vec::new))
            .unwrap()
            .chatting_with_deepseek("original")
            .unwrap();
        net.bind_gesture(Some(&d.root));
        let net = crate::second_provider::LettingGo(Arc::new(net));
        d.refresh();
        assert_eq!(net.declares(&text, &[], NAME), Some(true));
        assert_eq!(net.declares(&text, &[NAME], NAME), Some(false));
        assert!(!net.request_nod(7, "a"));
        let mut stream = net.chat(text.to_vec());
        let mut called = false;
        while let Some(event) = stream.next().await {
            if let ChatEvent::ToolCalls(calls) = event.unwrap() {
                assert_eq!(calls[0].name, NAME);
                called = true;
            }
        }
        assert!(called);
        d.refresh();
        assert!(net.request_nod(7, "a"));
        assert!(!net.request_nod(7, "a"));
        assert_eq!(net.declares(&text, &[], NAME), Some(false));
        let wire = d.sub.recv(Duration::from_millis(100)).unwrap().unwrap();
        let event: Request = serde_json::from_slice(&wire.payload).unwrap();
        event.check().unwrap();
        assert_eq!(event.expression_session_id, d.e.boot());
        assert_eq!(event.session_id, "v1");
        assert_eq!(event.turn, 7);
        assert_eq!(event.valid_until_us, wire.header.at_us + Request::MAX_US);
        d.empty();
        assert!(relay.seen().is_empty());
    }
}
