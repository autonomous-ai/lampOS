//! One first-audio decision for the coordinator. The coordinator serializes
//! capture and dispatch. Its turn numbers increase within this session.
//! Once playback starts the normal interruption path owns the rest.
use super::{Controller, Reply, SessionState, Snapshot, cancel_reply, sleep_line_quiet_hours};
use crate::task_news::{AFTER_LAMP_US, LAMP_TAIL_US, PAUSE_US, QUIET_US};

pub(crate) fn reminder_quiet(
    now_us: u64,
    cycle_started_us: u64,
    last_speech_us: u64,
    last_capture_us: Option<u64>,
) -> bool {
    last_capture_us.is_some_and(|captured| {
        now_us
            .checked_sub(captured)
            .is_some_and(|age| age <= crate::coordinator::INPUT_LEASE_US)
    }) && now_us
        .checked_sub(last_speech_us.max(cycle_started_us))
        .is_some_and(|age| age >= PAUSE_US)
}

/// The quiet since the last turn a say at `priority` waits for.
pub(crate) fn quiet_for(priority: u8) -> u64 {
    if priority >= crate::say::URGENT_FROM {
        PAUSE_US
    } else {
        QUIET_US
    }
}

/// Whether it is quiet enough now (`now_us`) to tell news: [`QUIET_US`]
/// since the last talk: the lamp's words, a person's, or any speech (`last_turn_us`); or, `at_pause`,
/// the first pause: [`PAUSE_US`] since the turn, with nobody heard speaking
/// for as long (`speech_paused`, as the coordinator judges it for a
/// reminder), and, unless anyone's speech (`last_speech_us`) was heard past
/// the tail of the lamp's own words (`lamp_spoke_us`, [`LAMP_TAIL_US`]),
/// [`AFTER_LAMP_US`] since them.
pub fn quiet_for_news(
    at_pause: bool,
    now_us: u64,
    last_turn_us: u64,
    lamp_spoke_us: Option<u64>,
    last_speech_us: u64,
    speech_paused: bool,
) -> bool {
    let since_turn = now_us.saturating_sub(last_turn_us);
    if !at_pause {
        return since_turn >= QUIET_US;
    }
    let after_the_lamp = lamp_spoke_us.is_none_or(|spoke| {
        spoke.saturating_add(LAMP_TAIL_US) < last_speech_us
            || now_us.saturating_sub(spoke) >= AFTER_LAMP_US
    });
    speech_paused && since_turn >= PAUSE_US && after_the_lamp
}

#[derive(Default)]
pub struct Arbiter {
    speaking: bool,
    last_voice_us: u64,
    superseded: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Answer,
    Reminder,
    News,
    Unasked,
}

impl Reply {
    fn speech_source(&self) -> Source {
        // A ticket may make a sound unsolicited, but never promotes a
        // lamp-written invitation to an answer. Due alarms keep their slot.
        if self.reminder.is_some() {
            Source::Reminder
        } else if !self.news.is_empty() {
            Source::News
        } else if self.source == Source::Answer && self.say.as_ref().is_some_and(|t| t.unasked()) {
            Source::Unasked
        } else {
            self.source
        }
    }

    pub(super) fn may_begin(
        &self,
        arbiter: &Arbiter,
        snapshot: Snapshot,
    ) -> std::result::Result<(), &'static str> {
        let source = self.speech_source();
        let night = matches!(source, Source::Unasked | Source::News) && sleep_line_quiet_hours();
        arbiter.may_start(
            self.owner.turn(),
            source,
            snapshot.playback().is_some(),
            night,
        )
    }
}

pub(super) fn dispatch_unless_held<T>(
    held: bool,
    dispatch: impl FnOnce() -> super::Result<Option<T>>,
) -> super::Result<Option<T>> {
    if held { Ok(None) } else { dispatch() }
}

impl Arbiter {
    /// A candidate depends on the current generation. Keep its authority
    /// until admission settles, without ever dispatching a displaced answer.
    /// A due line selected before speech resumed keeps its receipt and audio.
    pub(super) fn hold(&self, reply: Option<&Reply>, pending: bool, now_us: u64) -> bool {
        reply.is_some_and(|r| {
            r.awaiting_start()
                && self.superseded == Some(r.owner.turn())
                && (pending
                    || (matches!(r.speech_source(), Source::News | Source::Reminder)
                        && (self.speaking || now_us.saturating_sub(self.last_voice_us) < PAUSE_US)))
        })
    }

    /// Revoke the grant before the first packet can leave the coordinator.
    pub(super) fn cancel_denied(
        &self,
        owner: &mut Controller,
        reply: &mut Option<Reply>,
        trace: &mut SessionState,
        snapshot: Snapshot,
        pending: bool,
    ) -> super::Result<bool> {
        if let Some(current) = reply.as_ref()
            && current.awaiting_start()
            && !pending
            && (current.has_speaker_chunk() || current.notice.has_chunk())
            && let Err(why) = current.may_begin(self, snapshot)
        {
            cancel_reply(owner, reply, trace, why)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Observe the echo-filtered microphone, including blocks before a
    /// complete line can be admitted. Only a closed input can be superseded.
    /// Keep the turn number even if the person finishes before audio arrives.
    pub fn observe(&mut self, at_us: u64, speaking: bool, waiting: Option<u64>) {
        self.speaking = speaking;
        if speaking {
            self.last_voice_us = at_us;
            if let Some(turn) = waiting {
                self.superseded = Some(turn);
            }
        }
    }

    /// A denial is terminal for this turn. The coordinator cancels its
    /// output grant and drops its queued samples before dispatch.
    pub fn may_start(
        &self,
        turn: u64,
        source: Source,
        playing: bool,
        quiet_hours: bool,
    ) -> Result<(), &'static str> {
        if self.speaking {
            return Err("person_speaking");
        }
        if self.superseded == Some(turn) && !matches!(source, Source::Reminder | Source::News) {
            return Err("newer_line");
        }
        if playing {
            return Err("playback_in_progress");
        }
        // A requested alarm retains its due time, including at night.
        if quiet_hours && matches!(source, Source::News | Source::Unasked) {
            return Err("quiet_hours");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Arbiter, Source::*};

    #[test]
    fn person_speaking_blocks_even_a_due_reminder() {
        let mut a = Arbiter::default();
        a.observe(0, true, None);
        for source in [Answer, Reminder, News, Unasked] {
            assert_eq!(a.may_start(1, source, false, false), Err("person_speaking"));
        }
    }

    #[test]
    fn newer_line_still_wins_after_silence() {
        let mut a = Arbiter::default();
        a.observe(0, true, Some(7));
        a.observe(1, false, Some(7));
        assert_eq!(a.may_start(7, Answer, false, false), Err("newer_line"));
        assert!(a.may_start(8, Answer, false, false).is_ok());
    }

    #[test]
    fn playback_owns_the_speaker() {
        assert_eq!(
            Arbiter::default().may_start(3, Answer, true, false),
            Err("playback_in_progress")
        );
    }

    #[test]
    fn quiet_hours_allow_requested_audio_only() {
        let a = Arbiter::default();
        for source in [Unasked, News] {
            assert_eq!(a.may_start(1, source, false, true), Err("quiet_hours"));
        }
        for source in [Answer, Reminder] {
            assert!(a.may_start(1, source, false, true).is_ok());
        }
    }
}
