//! Local admission before opening speech-to-text (#9151).
use super::{LinePart, Shared, monotonic_us};
use crate::agent_asks::Since;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
};
use std::time::Duration;
use tokio::sync::{Notify, mpsc};

const POLL: Duration = Duration::from_millis(10);
// A full detector decision can reach the bus after a short line's End.
// Its acoustic timestamp must still belong to the original line.
const FINAL_HEARING_WAIT: Duration = Duration::from_millis(650);
// The accepted onset is at most 2.5 s into the usual start. Five seconds
// covers soft pre-roll, the detector finishing the phrase and its delayed grids.
const MAX_PREFIX_BLOCKS: usize = 500;
const MAX_SAMPLES: usize = MAX_PREFIX_BLOCKS * lamp_audio::CAPTURE_SAMPLES;

pub(super) struct Calls {
    usual_start: bool,
    last: Mutex<Option<Call>>,
}

struct Call {
    since: Since,
    request: u64,
    session: u64,
    privacy: u64,
    began_us: u64,
    shown_us: u64,
    let_out: bool,
}

impl Call {
    fn carries(&self, line: &Line, first: u64) -> bool {
        !self.since.forgotten()
            && self.request < line.request
            && self.session == line.session
            && self.privacy == line.privacy
            && first >= self.began_us
            && first.saturating_sub(self.shown_us)
                <= super::worker::CALL_CARRIES_FOR.as_micros() as u64
    }
}

impl Calls {
    pub(super) fn new() -> Self {
        Self {
            usual_start: std::env::var(super::NAME_START_USUAL_ENVIRONMENT)
                .is_ok_and(|value| value == "on"),
            last: Mutex::new(None),
        }
    }

    pub(super) fn line(
        &self,
        request: u64,
        session: u64,
        privacy: u64,
        words_at_start: u64,
        soft_lead: u64,
        previous: Option<u64>,
    ) -> Line {
        Line {
            previous,
            ..Line::new(
                request,
                session,
                privacy,
                words_at_start,
                if self.usual_start { soft_lead } else { 0 },
            )
        }
    }

    // The existing simple-call rule times its carry from the call it let
    // out. Until the verdict arrives, the local wake still carries a short
    // "Hey Lamp" followed immediately by a pause for the ring.
    pub(super) fn let_out(&self, request: u64, at: u64) {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(call) = last
            .as_mut()
            .filter(|call| call.request == request && !call.let_out && !call.since.forgotten())
        {
            call.shown_us = at;
            call.let_out = true;
        }
    }

    pub(super) fn clear(&self) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

pub(super) struct Line {
    previous: Option<u64>,
    since: Since,
    request: u64,
    session: u64,
    privacy: u64,
    words_at_start: u64,
    name_lead: u64,
    first: AtomicU64,
    last: AtomicU64,
    pending_samples: AtomicUsize,
    called: AtomicBool,
    allowed: AtomicBool,
    withdrawn: AtomicBool,
    withdrawal: Notify,
}

impl Line {
    pub(super) fn new(
        request: u64,
        session: u64,
        privacy: u64,
        words_at_start: u64,
        name_lead: u64,
    ) -> Self {
        Self {
            previous: None,
            since: Since::now(),
            request,
            session,
            privacy,
            words_at_start,
            name_lead,
            first: AtomicU64::new(0),
            last: AtomicU64::new(0),
            pending_samples: AtomicUsize::new(0),
            called: AtomicBool::new(false),
            allowed: AtomicBool::new(false),
            withdrawn: AtomicBool::new(false),
            withdrawal: Notify::new(),
        }
    }

    pub(super) fn interrupted(&self, shared: &Shared) -> Option<super::Carried> {
        if self.inactive() || shared.newer_line_began(self.request) {
            return None;
        }
        let previous = shared
            .cut
            .lock()
            .ok()?
            .take_if(|cut| cut.request < self.request)?;
        // The preceding request was itself admitted, with the same session
        // and microphone authority. Its unsaid words never include this PCM.
        (Some(previous.request) == self.previous
            && previous.at.elapsed() <= super::CARRY_WITHIN
            && shared.words_let_out(&previous)
            && super::cut_said_to_a_person(shared.cut_to_a_person, &previous.text(), "").is_none())
        .then_some(previous)
    }

    pub(super) fn inactive(&self) -> bool {
        self.withdrawn.load(Ordering::Acquire) || self.since.forgotten()
    }

    pub(super) fn admitted(&self) -> bool {
        !self.inactive() && self.allowed.load(Ordering::Acquire)
    }

    pub(super) fn withdraw(&self) {
        self.withdrawn.store(true, Ordering::Release);
        self.withdrawal.notify_waiters();
    }

    pub(super) async fn revoked(&self) {
        // Register before checking. Both the turn and its socket may be
        // blocked, and neither needs a new mic packet to see withdrawal.
        let withdrawn = self.withdrawal.notified();
        if self.inactive() {
            return;
        }
        tokio::select! {
            _ = withdrawn => {},
            _ = self.since.until_forgotten() => {},
        }
    }

    pub(super) fn same_privacy(&self, generation: u64) -> bool {
        self.privacy == generation
    }

    pub(super) fn may_carry(&self, privacy: u64) -> bool {
        self.same_privacy(privacy) && self.admitted()
    }

    pub(super) fn audio(&self, shared: &Shared, at: u64, size: usize) -> bool {
        if self.inactive() {
            return false;
        }
        if !self.admitted()
            && self
                .pending_samples
                .fetch_add(size, Ordering::Relaxed)
                .saturating_add(size)
                > MAX_SAMPLES
        {
            self.withdraw();
            return false;
        }
        if at == 0 {
            return true;
        }
        let _ = self
            .first
            .compare_exchange(0, at, Ordering::AcqRel, Ordering::Acquire);
        self.last.fetch_max(at, Ordering::Release);
        self.check(shared);
        true
    }

    pub(super) fn call(&self, shared: &Shared) {
        let Some(calls) = &shared.stt_after_call else {
            return;
        };
        if self.inactive() {
            return;
        }
        if !self.called.swap(true, Ordering::AcqRel) {
            let mut last = calls.last.lock().unwrap_or_else(|e| e.into_inner());
            // Privacy withdraws the line before it clears this same lock.
            if self.inactive() {
                return;
            }
            if last.as_ref().is_none_or(|old| old.request < self.request) {
                *last = Some(Call {
                    since: self.since.clone(),
                    request: self.request,
                    session: self.session,
                    privacy: self.privacy,
                    began_us: self.first.load(Ordering::Acquire),
                    shown_us: monotonic_us(),
                    let_out: false,
                });
            }
        }
        self.allowed.store(true, Ordering::Release);
    }

    fn check(&self, shared: &Shared) -> bool {
        let first = self.first.load(Ordering::Acquire);
        if first == 0 || self.called.load(Ordering::Acquire) || self.inactive() {
            return self.admitted();
        }
        let end = self.last.load(Ordering::Acquire).min(
            first
                .saturating_add(self.name_lead)
                .saturating_add(crate::attention::HEY_AT_THE_START_US),
        );
        if shared
            .name_in_line
            .as_ref()
            .is_some_and(|heard| heard((first, end)).is_some())
        {
            self.call(shared);
        } else if !self.admitted() {
            let in_window = crate::follows_on::due(
                true,
                false,
                (self.words_at_start != 0).then_some(self.words_at_start),
                first,
            );
            let carried = shared.stt_after_call.as_ref().is_some_and(|calls| {
                calls
                    .last
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .is_some_and(|call| call.carries(self, first))
            });
            if in_window || carried {
                self.allowed.store(true, Ordering::Release);
            }
        }
        self.admitted()
    }

    /// The queue and this prefix both belong to the current turn's abortable
    /// task. Earlier decisions cannot inherit the samples of an uncalled line.
    pub(super) async fn wait(
        &self,
        shared: &Shared,
        input: &mut mpsc::Receiver<LinePart>,
    ) -> Option<Vec<LinePart>> {
        let mut saved = Vec::new();
        let mut samples = 0_usize;
        let mut poll = tokio::time::interval(POLL);
        poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            if self.check(shared) {
                return Some(saved);
            }
            if self.inactive() {
                drop(saved);
                while input.recv().await.is_some() {}
                return None;
            }
            tokio::select! {
                part = input.recv() => match part {
                    Some(LinePart::Sound(pcm, fresh, at)) => {
                        samples = samples.saturating_add(pcm.len());
                        if samples > MAX_SAMPLES || saved.len() >= MAX_PREFIX_BLOCKS * 2 {
                            self.withdraw();
                            drop(saved);
                            while input.recv().await.is_some() {}
                            return None;
                        }
                        if !pcm.is_empty() {
                            saved.push(LinePart::Sound(pcm, fresh, at));
                        }
                    }
                    Some(LinePart::Pause) => {
                        if matches!(saved.last(), Some(LinePart::Sound(..))) {
                            saved.push(LinePart::Pause);
                        }
                    }
                    None => break,
                },
                _ = poll.tick() => {}
            }
        }
        let deadline = tokio::time::Instant::now() + FINAL_HEARING_WAIT;
        while !self.check(shared) {
            if self.inactive()
                || self.first.load(Ordering::Acquire) == 0
                || tokio::time::Instant::now() >= deadline
            {
                return None;
            }
            poll.tick().await;
        }
        Some(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_carries_only_its_session_and_generation_through_the_last_microsecond() {
        let call = Call {
            since: Since::now(),
            request: 3,
            session: 5,
            privacy: 8,
            began_us: 3_000_000,
            shown_us: 4_000_000,
            let_out: false,
        };
        let same = Line::new(4, 5, 8, 0, 0);
        assert!(call.carries(&same, 19_000_000));
        assert!(!call.carries(&same, 19_000_001));
        assert!(!call.carries(&same, 2_999_999));
        for (request, session, privacy) in [(3, 5, 8), (4, 6, 8), (4, 5, 9)] {
            assert!(!call.carries(&Line::new(request, session, privacy, 0, 0), 5_000_000));
        }
        let calls = Calls::new();
        *calls.last.lock().unwrap() = Some(call);
        calls.let_out(3, 22_000_000); // The original call had a slow final transcript.
        calls.let_out(4, 35_000_000); // Its continuation never renews the 15 s carry.
        calls.let_out(3, 40_000_000); // A repeated judgement cannot renew it either.
        let last = calls.last.lock().unwrap();
        let call = last.as_ref().unwrap();
        assert!(call.carries(&same, 37_000_000));
        assert!(!call.carries(&same, 37_000_001));
    }
}
