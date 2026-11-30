//! Inhibit-only Bus reader. No publishers, device handles or text parsing.
use crate::schedule::{Quiet, REPORTS_MS, STATE_MS};
use lamp_bus::{Bus, Message, Subscriber};
use lamp_msgs::{
    ControlsState, Hand, MicrophonePrivacy, ReportsState, Room, RoomState, TouchState, Voice,
    VoiceState,
};
use std::{
    io,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
enum Kind {
    Voice,
    Room,
    Privacy,
    Reports,
    Activity,
    Hand,
    Controls,
    Touch,
}

struct Watch {
    kind: Kind,
    input: Subscriber,
    last: Option<(String, u64, u64)>,
    lost: (u64, u64, u64, u64),
}

pub struct Observer {
    watches: Vec<Watch>,
    pub quiet: Quiet,
    clock: Option<(u64, u64)>,
    pub reports_choice_us: Option<u64>,
    /// A later yes in the same drain cannot erase an observed withdrawal.
    pub reports_stop_seen: bool,
}

impl Observer {
    pub fn new(bus: &Bus) -> io::Result<Self> {
        let topics = [
            (Kind::Voice, VoiceState::TOPIC, VoiceState::TYPE),
            (Kind::Room, RoomState::TOPIC, RoomState::TYPE),
            (
                Kind::Privacy,
                MicrophonePrivacy::TOPIC,
                MicrophonePrivacy::TYPE,
            ),
            (Kind::Reports, ReportsState::TOPIC, ReportsState::TYPE),
            (Kind::Activity, "voice/heard", lamp_msgs::Speech::TYPE),
            (Kind::Activity, "voice/said", lamp_msgs::Speech::TYPE),
            (
                Kind::Activity,
                lamp_msgs::ControlGesture::TOPIC,
                lamp_msgs::ControlGesture::TYPE,
            ),
            (
                Kind::Activity,
                lamp_msgs::TouchEvent::TOPIC,
                lamp_msgs::TouchEvent::TYPE,
            ),
            (
                Kind::Activity,
                lamp_msgs::HeadPet::TOPIC,
                lamp_msgs::HeadPet::TYPE,
            ),
            (Kind::Hand, Hand::TOPIC, Hand::TYPE),
            (Kind::Controls, ControlsState::TOPIC, ControlsState::TYPE),
            (Kind::Touch, TouchState::TOPIC, TouchState::TYPE),
        ];
        let mut watches = Vec::new();
        for (kind, topic, type_name) in topics {
            watches.push(Watch {
                kind,
                input: bus.subscribe_typed(topic, "scorecard", type_name)?,
                last: None,
                lost: (0, 0, 0, 0),
            });
        }
        Ok(Self {
            watches,
            quiet: Quiet::default(),
            clock: None,
            reports_choice_us: None,
            reports_stop_seen: false,
        })
    }

    /// Bounded draining prevents an active/faulty publisher from monopolizing
    /// collection. Any lost/invalid observation inhibits and restarts the watch.
    pub fn poll(&mut self, mono_us: u64, wall_ms: u64, boot: &str) -> bool {
        let began = Instant::now();
        let ms = mono_us / 1000;
        if let Some((mono, wall)) = self.clock
            && (ms < mono
                || wall_ms < wall
                || ms
                    .saturating_sub(mono)
                    .abs_diff(wall_ms.saturating_sub(wall))
                    > 1000)
        {
            self.quiet.reset();
        }
        self.clock = Some((ms, wall_ms));
        for watch in &mut self.watches {
            for n in 0..128 {
                if began.elapsed() >= Duration::from_millis(5) {
                    // A flooded topic must not delay cancellation or let an
                    // old lease remain valid through a long drain.
                    self.quiet.reset();
                    return false;
                }
                let message = match watch.input.recv(Duration::ZERO) {
                    Ok(Some(message)) => message,
                    Ok(None) => break,
                    Err(_) => {
                        invalidate(&mut self.quiet, watch.kind, ms);
                        break;
                    }
                };
                if n == 127 {
                    invalidate(&mut self.quiet, watch.kind, ms);
                    break;
                }
                let header = &message.header;
                let discontinuous = message.gap != 0
                    || message.publisher_restarted
                    || watch.last.as_ref().is_some_and(|(boot, seq, at)| {
                        boot != &header.boot || header.seq <= *seq || header.at_us < *at
                    });
                if discontinuous {
                    invalidate(&mut self.quiet, watch.kind, ms);
                }
                watch.last = Some((header.boot.clone(), header.seq, header.at_us));
                if !valid(&message, watch.kind, wall_ms) {
                    invalidate(&mut self.quiet, watch.kind, ms);
                    continue;
                }
                match watch.kind {
                    Kind::Voice => self.quiet.voice(
                        message
                            .parse::<VoiceState>()
                            .is_ok_and(|v| v.state == Voice::Resting),
                        ms,
                    ),
                    Kind::Room => self.quiet.room(
                        message
                            .parse::<RoomState>()
                            .is_ok_and(|v| v.state == Room::Quiet),
                        ms,
                    ),
                    Kind::Reports => match message.parse::<ReportsState>() {
                        Ok(value) => {
                            let choice = value.at_s.filter(|s| {
                                (946_684_800..=4_102_444_799).contains(s) && *s <= wall_ms / 1000
                            });
                            if value.share && value.at_s.is_some() && choice.is_none() {
                                self.quiet.reports_unknown();
                                continue;
                            }
                            // A no still stops sharing when the clock cannot
                            // place the saved choice. Only its time is unknown.
                            self.reports_choice_us = choice.map(|s| s * 1_000_000);
                            self.reports_stop_seen |= !value.share;
                            self.quiet.reports(value.share, ms);
                        }
                        _ => self.quiet.reports_unknown(),
                    },
                    Kind::Privacy => {
                        let until =
                            MicrophonePrivacy::from_message(&message, boot, mono_us, wall_ms)
                                .ok()
                                .filter(|lease| lease.permitted)
                                .map(|lease| lease.expires_at_us / 1000);
                        self.quiet.privacy(until);
                    }
                    Kind::Activity => self.quiet.reset(),
                    Kind::Hand => {
                        if !message.parse::<Hand>().is_ok_and(|hand| !hand.pushed) {
                            self.quiet.reset();
                        }
                    }
                    Kind::Controls => {
                        if !message.parse::<ControlsState>().is_ok_and(|state| {
                            (!state.enabled || state.ready)
                                && !state.head_active
                                && state.buttons.iter().all(|b| !b.pressed)
                                && state.base_held_us.is_none_or(|n| n == 0)
                        }) {
                            self.quiet.reset();
                        }
                    }
                    Kind::Touch => {
                        if !message.parse::<TouchState>().is_ok_and(|state| {
                            !state.enabled
                                || state
                                    .sources
                                    .iter()
                                    .all(|s| s.ready && s.active == Some(false))
                        }) {
                            self.quiet.reset();
                        }
                    }
                }
            }
            let statistics = watch.input.statistics();
            let lost = (
                statistics.gaps,
                statistics.expired,
                statistics.wrong_type,
                watch.input.malformed(),
            );
            if lost != watch.lost {
                invalidate(&mut self.quiet, watch.kind, ms);
            }
            watch.lost = lost;
        }
        self.quiet
            .ready(mono_us.saturating_add(began.elapsed().as_micros() as u64) / 1000)
    }
}

fn invalidate(quiet: &mut Quiet, kind: Kind, ms: u64) {
    quiet.reset();
    match kind {
        Kind::Voice => quiet.voice(false, ms),
        Kind::Room => quiet.room(false, ms),
        Kind::Privacy => quiet.privacy(None),
        // Invalid/unknown consent stops collection but is not a new user no.
        Kind::Reports => quiet.reports_unknown(),
        _ => {}
    }
}

fn valid(message: &Message, kind: Kind, wall_ms: u64) -> bool {
    let h = &message.header;
    let age = if matches!(kind, Kind::Reports) {
        REPORTS_MS
    } else {
        STATE_MS
    };
    let source = match kind {
        Kind::Voice | Kind::Room | Kind::Privacy => Some("voice"),
        Kind::Reports => Some("cloud"),
        _ => None,
    };
    !message.expired
        && h.enc == lamp_bus::JSON
        && h.seq > 0
        && h.at_unix_ms <= wall_ms.saturating_add(50)
        && wall_ms.saturating_sub(h.at_unix_ms) < age
        && source.is_none_or(|s| h.source == s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = PathBuf::from(format!(
                "/tmp/sc-o-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            assert!(!root.exists());
            Self(root)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn wall() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    }

    #[test]
    fn a_no_followed_by_yes_in_one_bus_drain_still_requires_cleanup() {
        let fixture = Fixture::new();
        let bus = Bus::new(&fixture.0).unwrap();
        let mut observer = Observer::new(&bus).unwrap();
        let mut publisher = bus
            .publisher_declared(ReportsState::TOPIC, &ReportsState::declaration(), "cloud")
            .unwrap();
        for share in [false, true] {
            publisher
                .publish_json(
                    lamp_bus::monotonic_us(),
                    &ReportsState {
                        share,
                        ..ReportsState::default()
                    },
                )
                .unwrap();
        }
        let now = lamp_bus::monotonic_us();
        assert!(!observer.poll(now, wall(), "fixture"));
        assert!(observer.reports_stop_seen);
        assert!(observer.quiet.reports_enabled(now / 1000));
        // Subscribing did not create a voice or action publisher.
        assert!(bus.publishers(VoiceState::TOPIC).unwrap().is_empty());
    }

    #[test]
    fn malformed_or_foreign_report_state_is_unknown_not_an_explicit_no() {
        for (source, payload) in [
            ("other", serde_json::json!({"share":false,"queued":0})),
            (
                "cloud",
                serde_json::json!({"private_canary":"not-a-report"}),
            ),
        ] {
            let fixture = Fixture::new();
            let bus = Bus::new(&fixture.0).unwrap();
            let mut observer = Observer::new(&bus).unwrap();
            let mut publisher = bus
                .publisher_declared(ReportsState::TOPIC, &ReportsState::declaration(), source)
                .unwrap();
            publisher
                .publish_json(lamp_bus::monotonic_us(), &payload)
                .unwrap();
            let now = lamp_bus::monotonic_us();
            assert!(!observer.poll(now, wall(), "fixture"));
            assert!(!observer.reports_stop_seen);
            assert!(!observer.quiet.reports_stopped(now / 1000));
            assert!(!observer.quiet.reports_enabled(now / 1000));
        }
    }

    #[test]
    fn a_no_with_an_unplaceable_saved_time_still_stops_sharing() {
        let fixture = Fixture::new();
        let bus = Bus::new(&fixture.0).unwrap();
        let mut observer = Observer::new(&bus).unwrap();
        let mut publisher = bus
            .publisher_declared(ReportsState::TOPIC, &ReportsState::declaration(), "cloud")
            .unwrap();
        publisher
            .publish_json(
                lamp_bus::monotonic_us(),
                &ReportsState {
                    share: false,
                    at_s: Some(u64::MAX),
                    ..ReportsState::default()
                },
            )
            .unwrap();
        let now = lamp_bus::monotonic_us();
        assert!(!observer.poll(now, wall(), "fixture"));
        assert!(observer.reports_stop_seen);
        assert!(observer.quiet.reports_stopped(now / 1000));
        assert_eq!(observer.reports_choice_us, None);
    }
}
