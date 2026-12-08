//! Offline owner-level traces. Playback, face evidence and skill outcomes are
//! generated fixtures, not human/device qualification. The real onboarding
//! owner, face worker, private stores, strict wire codec and local touch bus run.

use super::required_face::driver::{Driver, Worker};
use super::required_face_flow::{
    Shared,
    tests::{Generated, Peer},
};
use super::*;
use lamp_msgs::{
    TouchEvent,
    required_face::{Request, Unavailable},
};
use std::{
    cell::Cell,
    os::unix::fs::DirBuilderExt,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const S: u64 = 1_000_000;
const FACE: Framing = Framing {
    size: 0.2,
    x: 0.05,
    y: -0.1,
};
const NOTICE: &str = "I'll learn your face so I know you and keep your memories yours.";
const CLOSER: &str = "Could you scoot a little closer? I'd love a good look at you.";
const TURN: &str = "Now turn your head a little to the left… and to the right. Perfect!";

thread_local! { static CLOCK: Cell<u64> = const { Cell::new(1_760_000_000_000) }; }
fn clock() -> u64 {
    CLOCK.with(Cell::get)
}
fn set_clock(at: u64) {
    CLOCK.with(|c| c.set(1_760_000_000_000 + at / 1_000));
}
fn boot(n: u8) -> BootId {
    BootId::new([n; 16]).unwrap()
}
fn exact(line: &str) -> String {
    said_as_is(line).unwrap()
}
fn instruction(line: &str) -> String {
    format!("(Say only this, nothing before or after it: \"{line}\")")
}

struct Trace {
    root: PathBuf,
    shared: Option<Shared>,
    walk: Option<Onboarding>,
    peer: Arc<Mutex<Peer>>,
    bus: lamp_bus::Bus,
    touches: lamp_bus::Publisher,
    at: u64,
    boot: BootId,
    turn: u64,
    last_spoken: u64,
    notes: Vec<String>,
    near_ended: Option<u64>,
    cut_once: Option<String>,
    cut_always: Option<String>,
    deliveries: Vec<Delivery>,
    permitted: bool,
    light_ready: bool,
    face_hold_samples: usize,
    ordinary_light_grants_during_face: usize,
}

impl Trace {
    fn new() -> Self {
        walk_v2::set_on_for_test(true);
        set_under_way(true);
        let temporary = if cfg!(target_os = "macos") {
            PathBuf::from("/private/tmp")
        } else {
            std::env::temp_dir().canonicalize().unwrap()
        };
        // The real Unix test bus needs a short socket path on macOS.
        let unique = crate::process::boot_text(crate::process::new_boot().unwrap());
        let root = temporary.join(format!("wv2-{}", &unique[..16]));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let journal = root.join("face");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&journal)
            .unwrap();
        let peer = Arc::new(Mutex::new(Peer::default()));
        let worker =
            Worker::start(journal.join("checkpoint.json"), Generated(peer.clone())).unwrap();
        let shared = Arc::new(Mutex::new(super::required_face_flow::ServiceDriver::new(
            Driver::new(required_face::Config { enabled: true }, boot(90), worker),
        )));
        let bus = lamp_bus::Bus::new(root.join("bus")).unwrap();
        let touches = bus
            .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
            .unwrap();
        let mut this = Self {
            root,
            shared: Some(shared),
            walk: None,
            peer,
            bus,
            touches,
            at: S,
            boot: boot(1),
            turn: 0,
            last_spoken: 0,
            notes: Vec::new(),
            near_ended: None,
            cut_once: None,
            cut_always: None,
            deliveries: Vec::new(),
            permitted: true,
            light_ready: true,
            face_hold_samples: 0,
            ordinary_light_grants_during_face: 0,
        };
        this.new_owner();
        this
    }

    fn walk(&self) -> &Onboarding {
        self.walk.as_ref().unwrap()
    }
    fn walk_mut(&mut self) -> &mut Onboarding {
        self.walk.as_mut().unwrap()
    }

    fn new_owner(&mut self) {
        let file = self.root.join("progress.json");
        let owner = storage::ServiceStorage::start(storage::Paths {
            progress: file.clone(),
            checkpoint: self.root.join("privacy-pending.json"),
            mailbox: mailbox_of(&file),
            near_call: self.root.join("near-call.json"),
            room_sounds: self.root.join("room-sounds.json"),
            room_sounds_group: None,
            noticing_by_default: false,
        })
        .unwrap();
        let definition = Arc::new(
            skill::parse(include_str!("../../../../skills/onboarding/skill.toml")).unwrap(),
        );
        let mut walk = Onboarding::with_definition(file, owner.client(), definition);
        walk.fixture_storage = Some(owner);
        walk.set_walk_v2();
        walk.counted = false;
        walk.make_on = true;
        walk.unix_clock = clock;
        walk.set_near_available(true);
        walk.touches = Some(
            self.bus
                .subscribe_typed(TouchEvent::TOPIC, SUBSCRIBER, TouchEvent::TYPE)
                .unwrap(),
        );
        walk.attach_required_face(self.shared.clone(), self.boot, self.at);
        walk.drain_storage_for_test(self.at);
        self.walk = Some(walk);
    }

    fn step(&mut self) {
        self.at += S / 4;
        set_clock(self.at);
        let (at, permitted, light_ready) = (self.at, self.permitted, self.light_ready);
        let quiet_us = at.saturating_sub(self.last_spoken);
        let walk = self.walk_mut();
        walk.drain_storage_for_test(at);
        walk.poll_required_face(at, permitted, light_ready, true);
        let face_phase = walk.committed.walk_v2_name_decided
            && !walk.committed.steps.contains_key(Step::WhoYouAre.name());
        let hold = walk.face_light_hold();
        let note = walk.tick(at, quiet_us, true, false, Some(FACE), true);
        walk.drain_storage_for_test(at);
        if face_phase {
            self.face_hold_samples += 1;
            // This is the owner's ordinary-output permission predicate. The
            // actual ring writer and acknowledgement are tested independently.
            self.ordinary_light_grants_during_face += usize::from(!hold);
        }
        if let Some(note) = note {
            self.play(note, None);
        } else {
            let offer = self
                .walk()
                .pending()
                .invitations
                .into_iter()
                .find(|offer| offer.ready);
            if let Some(offer) = offer {
                let at = self.at;
                if let Some(note) = self.walk_mut().take_invitation(offer.invitation, at) {
                    self.play(note, Some(offer.invitation));
                }
            }
        }
        self.walk_mut().drain_storage_for_test(at);
        std::thread::park_timeout(Duration::from_millis(1));
    }

    fn play(&mut self, note: String, invitation: Option<u64>) {
        self.turn += 1;
        let (boot, turn, at) = (self.boot, self.turn, self.at);
        let cut_once = self.cut_once.as_ref() == Some(&note);
        if cut_once {
            self.cut_once = None;
        }
        let cut = cut_once || self.cut_always.as_ref() == Some(&note);
        let delivery = if cut { Delivery::Cut } else { Delivery::Whole };
        let walk = self.walk_mut();
        let bound = match invitation {
            Some(token) => walk.bind_invitation(token, boot, turn),
            None => walk.bind_opener(boot, turn),
        };
        // Feed the exact generated line through the same name read-back path
        // as the real coordinator, then report actual simulated completion.
        walk.lamp_words(&note);
        walk.lamp_said(at);
        if bound {
            walk.invitation_sounded(boot, turn);
            walk.invitation_finished(boot, turn, delivery, at);
        }
        if invitation.is_some() && delivery == Delivery::Whole {
            self.near_ended = Some(at);
        }
        self.deliveries.push(delivery);
        self.notes.push(note);
        self.last_spoken = at;
    }

    fn until(&mut self, wanted: &str) {
        let until = Instant::now() + Duration::from_secs(8);
        while !self.notes.iter().any(|line| line == wanted) {
            self.step();
            assert!(
                Instant::now() < until,
                "missing approved line {wanted}; trace {:?}",
                &self.notes[self.notes.len().saturating_sub(20)..]
            );
        }
    }

    fn control_row(&mut self, command: &str, at: u64) -> Value {
        self.walk_mut().drain_storage_for_test(at);
        let walk = self.walk();
        let id = walk.committed.walk_id.expect("committed current walk");
        let generation = walk.committed.walk_v2_evidence_generation;
        assert_ne!(id, 0);
        assert_ne!(generation, 0);
        assert_eq!(walk.desired.walk_id, Some(id));
        assert_eq!(walk.desired.walk_v2_evidence_generation, generation);
        json!({"walk":command,"walk_id":id,"evidence_generation":generation})
    }

    fn control(&mut self, command: &str, at: u64) {
        let row = self.control_row(command, at);
        self.walk_mut().apply_mailbox(&row.to_string(), at);
        // Resume must bind to the actually committed post-pause generation,
        // never a desired value whose storage acknowledgement is outstanding.
        self.walk_mut().drain_storage_for_test(at);
    }

    fn name_phase(&mut self, named: bool) {
        self.until(walk_v2::NAME_FIRST);
        let at = self.at;
        if named {
            self.walk_mut().heard("My name is rowan.", at);
            self.until(&exact("rowan, did I get that right?"));
            let at = self.at;
            self.walk_mut().heard("Yes, that's right.", at);
        } else {
            self.control("name_declined", at);
        }
        self.walk_mut().drain_storage_for_test(at);
    }

    fn touch(&mut self) {
        let (_, touches) =
            crate::hand_controls::test_head_touch("generated-boot", lamp_ipc::monotonic_us());
        assert!(!touches.is_empty());
        for (index, touch) in touches.iter().enumerate() {
            self.touches.publish_json(index as u64 + 1, touch).unwrap();
        }
    }

    fn call(&mut self) {
        let end = self.near_ended.expect("whole near invitation");
        set_clock(end + 500_000);
        assert!(
            self.walk_mut()
                .near_text_call(end + 100_000, end + 500_000)
                .is_ok()
        );
    }

    fn evidence(&mut self, make: bool) {
        let mut row = if make {
            json!({"made":"water-reminder", "on":true,
                "description":"Reminds you to drink water every 30 minutes."})
        } else {
            json!({"ok":true})
        };
        let at = self.at;
        self.walk_mut().heard_line(if make {
            "Hey Lamp, remind me to drink water every 30 minutes."
        } else {
            "Hey Lamp, turn blue."
        });
        walk_v2::tool_ran(
            &self.walk().file,
            Some(&self.walk().definition.order),
            if make {
                crate::made_skill::MAKE
            } else {
                "light_colour"
            },
            true,
            &mut row,
        );
        self.walk_mut().drain_storage_for_test(at);
    }

    fn complete(&mut self, named: bool) {
        self.name_phase(named);
        self.until(walk_v2::TOUCH_FIRST);
        assert_eq!(
            self.walk().committed.steps[Step::WhoYouAre.name()].outcome,
            Outcome::Done
        );
        assert!(self.walk().committed.walk_v2_face_receipt.is_some());
        self.touch();
        self.until(&own_line(walk_v2::NEAR_FIRST.to_owned()));
        self.call();
        self.until(walk_v2::TRY_FIRST);
        self.evidence(false);
        self.until(walk_v2::MAKE_FIRST);
        self.evidence(true);
        let done = if named {
            "All done, rowan! Thanks for your patience. There are lots of skills in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!"
        } else {
            "All done! Thanks for your patience. There are lots of skills in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!"
        };
        self.until(&instruction(done));
        for step in walk_v2::WALK {
            assert_eq!(
                self.walk().committed.steps[step.name()].outcome,
                Outcome::Done
            );
        }
        assert_eq!(self.walk().under_way(), Some(false));
        assert!(self.face_hold_samples > 0);
        assert_eq!(self.ordinary_light_grants_during_face, 0);
    }

    fn expected(named: bool) -> Vec<String> {
        let mut lines = vec![
            walk_v2::SIT_FIRST.into(),
            walk_v2::SIT_DONE.into(),
            walk_v2::NAME_FIRST.into(),
        ];
        if named {
            lines.push(exact("rowan, did I get that right?"));
        }
        lines.extend([exact(NOTICE), exact(CLOSER), exact(TURN), exact(if named {
            "Got it, rowan! I'll know you from now on."
        } else { "Got it! I'll know you from now on." }),
            walk_v2::TOUCH_FIRST.into(), walk_v2::TOUCH_DONE.into(),
            own_line(walk_v2::NEAR_FIRST.to_owned()), own_line(walk_v2::NEAR_DONE.to_owned()),
            walk_v2::TRY_FIRST.into(), walk_v2::TRY_DONE.into(), walk_v2::MAKE_FIRST.into(),
            instruction("I made water reminder: it reminds you to drink water every 30 minutes. You can change it any time in the app."),
            instruction(if named { "All done, rowan! Thanks for your patience. There are lots of skills in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!" }
                else { "All done! Thanks for your patience. There are lots of skills in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!" })]);
        lines
    }

    fn assert_approved_script(&self, named: bool) {
        // This trace advances a virtual interaction clock while the real
        // private-store worker flushes. A slow flush may legitimately earn
        // the approved patience line during required face collection.
        let patience = exact("Take your time. Just look my way, like we're chatting.");
        let notice = exact(NOTICE);
        let success = exact(if named {
            "Got it, rowan! I'll know you from now on."
        } else {
            "Got it! I'll know you from now on."
        });
        let mut collecting = false;
        let mut required = Vec::new();
        for line in &self.notes {
            if *line == notice {
                collecting = true;
            } else if *line == success {
                collecting = false;
            }
            if *line == patience {
                assert!(collecting, "patience belongs to required face collection");
            } else {
                required.push(line.clone());
            }
        }
        assert_eq!(required, Self::expected(named));
    }
}

impl Drop for Trace {
    fn drop(&mut self) {
        drop(self.walk.take());
        if let Some(shared) = self.shared.take() {
            required_face_flow::finish(shared).unwrap();
        }
        walk_v2::set_on_for_test(false);
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}

#[test]
fn named_whole_walk_uses_exact_six_steps_and_approved_script() {
    let mut trace = Trace::new();
    trace.complete(true);
    trace.assert_approved_script(true);
}

#[test]
fn anonymous_whole_walk_uses_no_invented_name_or_optional_steps() {
    let mut trace = Trace::new();
    trace.complete(false);
    assert!(trace.walk().committed.owner.is_none());
    trace.assert_approved_script(false);
}

#[test]
fn cut_once_only_face_cue_cannot_complete_or_repeat_after_pause_and_restart() {
    let mut trace = Trace::new();
    trace.cut_once = Some(exact(CLOSER));
    trace.name_phase(false);
    trace.until(&exact(CLOSER));
    let old_boot = trace.boot;
    let old_turn = trace.turn;
    let at = trace.at;
    let old_resume = trace.control_row("resume", at);
    trace.control("pause", at);
    assert!(trace.walk().committed.walk_v2_paused);
    drop(trace.walk.take());
    trace.boot = boot(2);
    trace.new_owner();
    trace
        .walk_mut()
        .invitation_finished(old_boot, old_turn, Delivery::Whole, at + 1);
    trace
        .walk_mut()
        .apply_mailbox(&old_resume.to_string(), at + 2);
    assert!(trace.walk().voice_paused, "old generation cannot resume");
    trace.control("resume", at + 3);
    assert!(!trace.walk().committed.walk_v2_paused);
    for _ in 0..40 {
        trace.step();
    }
    assert!(
        !trace
            .walk()
            .committed
            .steps
            .contains_key(Step::WhoYouAre.name())
    );
    assert_eq!(
        trace
            .notes
            .iter()
            .filter(|line| **line == exact(CLOSER))
            .count(),
        1
    );
    assert!(!trace.notes.iter().any(|line| line == &exact(TURN)));
    assert_eq!(
        trace
            .peer
            .lock()
            .unwrap()
            .requests
            .iter()
            .filter(|r| matches!(r, Request::Reserve { .. }))
            .count(),
        1
    );
}

#[test]
fn camera_and_ambiguous_face_unavailability_never_end_required_face() {
    for reason in [Unavailable::Camera, Unavailable::Quality] {
        let mut trace = Trace::new();
        trace.peer.lock().unwrap().unavailable = Some(reason);
        trace.name_phase(false);
        trace.until(&exact(required_face_flow::FAULT));
        for _ in 0..40 {
            trace.step();
        }
        assert!(
            !trace
                .walk()
                .committed
                .steps
                .contains_key(Step::WhoYouAre.name())
        );
        assert!(trace.walk().committed.walk_v2_face_receipt.is_none());
        assert!(!trace.notes.iter().any(|line| line == walk_v2::TOUCH_FIRST));
        assert_eq!(trace.ordinary_light_grants_during_face, 0);
    }
}

#[test]
fn stale_skill_generation_cannot_finish_after_pause_and_resume() {
    let mut trace = Trace::new();
    trace.name_phase(false);
    trace.until(walk_v2::TOUCH_FIRST);
    trace.touch();
    trace.until(&own_line(walk_v2::NEAR_FIRST.to_owned()));
    trace.call();
    trace.until(walk_v2::TRY_FIRST);
    let at = trace.at;
    let old_resume = trace.control_row("resume", at);
    let row = json!({"step":"try_skill","outcome":"done","by":"light_colour",
        "walk_id":trace.walk().committed.walk_id,
        "face_target":trace.walk().committed.walk_v2_face_target,
        "evidence_generation":trace.walk().committed.walk_v2_evidence_generation});
    trace.control("pause", at);
    assert!(trace.walk().committed.walk_v2_paused);
    trace
        .walk_mut()
        .apply_mailbox(&old_resume.to_string(), at + 1);
    assert!(trace.walk().voice_paused, "old generation cannot resume");
    trace.control("resume", at + 2);
    assert!(!trace.walk().committed.walk_v2_paused);
    trace.walk_mut().apply_mailbox(&row.to_string(), at + 3);
    trace.walk_mut().drain_storage_for_test(at + 3);
    assert!(
        !trace
            .walk()
            .committed
            .steps
            .contains_key(Step::TrySkill.name())
    );
}

#[test]
fn unanswered_whole_name_prompt_continues_anonymously_without_claiming_decline() {
    let mut trace = Trace::new();
    trace.until(walk_v2::NAME_FIRST);
    assert!(!trace.walk().committed.walk_v2_name_decided);
    trace.until(&exact(NOTICE));
    assert!(trace.walk().committed.walk_v2_name_decided);
    assert!(trace.walk().committed.owner.is_none());
    assert!(
        !trace
            .walk()
            .committed
            .steps
            .contains_key(Step::WhoYouAre.name())
    );
    let records = trace.walk_mut().take_records();
    assert!(
        records
            .iter()
            .any(|r| r["kind"] == "onboarding_name_unanswered")
    );
    assert!(
        !records
            .iter()
            .any(|r| r["kind"] == "onboarding_name_declined")
    );
    assert_eq!(
        trace.notes,
        [
            walk_v2::SIT_FIRST.to_owned(),
            walk_v2::SIT_DONE.to_owned(),
            walk_v2::NAME_FIRST.to_owned(),
            exact(NOTICE)
        ]
    );
}

#[test]
fn cut_name_prompt_starts_no_anonymous_timeout_or_face_capture() {
    let mut trace = Trace::new();
    // Every retry is cut: a later whole retry would correctly arm the
    // optional-name timer, so cutting only the first cannot test silence.
    trace.cut_always = Some(walk_v2::NAME_FIRST.to_owned());
    trace.until(walk_v2::NAME_FIRST);
    for _ in 0..160 {
        trace.step();
    }
    let attempts: Vec<_> = trace
        .notes
        .iter()
        .zip(&trace.deliveries)
        .filter(|(note, _)| note.as_str() == walk_v2::NAME_FIRST)
        .collect();
    assert!(
        attempts.len() >= 2,
        "the cut first ask must be offered again"
    );
    assert!(
        attempts
            .iter()
            .all(|(_, delivery)| **delivery == Delivery::Cut)
    );
    assert!(trace.walk().name_answer_since_us.is_none());
    assert!(!trace.walk().committed.walk_v2_name_decided);
    assert!(!trace.notes.iter().any(|n| n == &exact(NOTICE)));
    assert!(
        !trace
            .peer
            .lock()
            .unwrap()
            .requests
            .iter()
            .any(|r| matches!(r, Request::Reserve { .. } | Request::Begin { .. }))
    );
    assert!(
        !trace
            .walk_mut()
            .take_records()
            .iter()
            .any(|r| r["kind"] == "onboarding_name_unanswered")
    );
}

#[test]
fn one_cut_name_prompt_reoffers_whole_before_starting_anonymous_timer() {
    let mut trace = Trace::new();
    trace.cut_once = Some(walk_v2::NAME_FIRST.to_owned());
    trace.until(walk_v2::NAME_FIRST);
    assert_eq!(trace.deliveries.last(), Some(&Delivery::Cut));
    assert!(trace.walk().name_answer_since_us.is_none());
    assert!(!trace.walk().committed.walk_v2_name_decided);
    for _ in 0..160 {
        trace.step();
        if trace.walk().name_answer_since_us.is_some() {
            break;
        }
    }
    let since = trace
        .walk()
        .name_answer_since_us
        .expect("whole retry arms name timer");
    assert_eq!(since, trace.at);
    let attempts: Vec<_> = trace
        .notes
        .iter()
        .zip(&trace.deliveries)
        .filter(|(note, _)| note.as_str() == walk_v2::NAME_FIRST)
        .map(|(_, delivery)| *delivery)
        .collect();
    assert_eq!(attempts, [Delivery::Cut, Delivery::Whole]);
    for _ in 0..80 {
        trace.step();
    }
    assert!(
        !trace.walk().committed.walk_v2_name_decided,
        "twenty seconds is short of the thirty-second window"
    );
    assert!(!trace.notes.iter().any(|note| note == &exact(NOTICE)));
    trace.until(&exact(NOTICE));
    assert!(trace.walk().committed.walk_v2_name_decided);
    assert!(trace.at.saturating_sub(since) >= 30 * S);
}
