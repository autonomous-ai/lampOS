//! Admit only observations made in this uninterrupted privacy generation.
//! The lease is consumed locally. No controller or tracking ID is published.
use super::*;

#[derive(PartialEq, Eq)]
pub(super) struct Generation {
    controller: String,
    publisher: String,
    microphone: u64,
    mute_publisher: String,
}

impl Sample<'_> {
    pub(super) fn permission(&mut self, v: &mut MindState) -> Option<(Generation, Time)> {
        let (mt, m) = self.get(VoiceMute::TOPIC, VoiceMute::TYPE, "voice", 3000)?;
        let mute = m.parse::<VoiceMute>().ok()?;
        mute.check().ok()?;
        v.mic_muted = mt.fact(mute.muted);
        let (_, p) = self.get(
            MicrophonePrivacy::TOPIC,
            MicrophonePrivacy::TYPE,
            "voice",
            50,
        )?;
        let lease = MicrophonePrivacy::from_message(
            &p,
            self.clock.boot?,
            self.clock.now_us,
            self.clock.now_unix_ms,
        )
        .ok()?;
        let t = Time {
            at: lease.observed_us,
            until: lease.expires_at_us,
        };
        v.slide = lease.physical_muted.and_then(|closed| {
            t.fact(if closed {
                SlideState::Closed
            } else {
                SlideState::Open
            })
        });
        if mute.muted || !lease.permitted {
            return None;
        }
        Some((
            Generation {
                controller: lease.controller_boot,
                publisher: lease.session_id,
                microphone: lease.microphone_generation,
                mute_publisher: m.header.boot,
            },
            // The lease starts at issue, not the older slide acquisition.
            // Both mute and lease coverage must overlap the previous pass.
            Time {
                at: lease.stamp.at_us.max(mt.at),
                until: t.until.min(mt.until),
            },
        ))
    }

    pub(super) fn room(
        &mut self,
        v: &mut MindState,
        since: u64,
        permit: Time,
        personal: PersonalState,
    ) {
        // Keep the original observation time, not the permit's acquisition.
        let allowed = |t: Time| {
            (t.at >= since).then_some(Time {
                until: t.until.min(permit.until),
                ..t
            })
        };
        if let Some((t, faces)) = read!(self, Faces, "eyes", 5000)
            && faces.check().is_ok()
            && let Some(t) = allowed(t)
        {
            v.people_in_view = u8::try_from(faces.faces.len()).ok().and_then(|n| t.fact(n));
            if faces.faces.iter().all(|f| f.facing.is_some()) {
                v.facing_lamp = u8::try_from(
                    faces
                        .faces
                        .iter()
                        .filter(|f| f.facing == Some(true))
                        .count(),
                )
                .ok()
                .and_then(|n| t.fact(n));
            }
        }
        if let Some((t, p)) = read!(self, RoomPresence, "eyes", 3000)
            && p.check().is_ok()
            && let Some(t) = allowed(t)
        {
            v.someone = t.fact(p.someone);
        }
        if let Some((t, r)) = read!(self, RoomState, "voice", 3000)
            && let Some(t) = allowed(t)
            && r.state != Room::Unknown
        {
            v.room = t.fact(r.state);
        }
        if let Some((t, a)) = read!(self, PersonActivity, "voice", 300)
            && a.check().is_ok()
            && let Some(t) = self.stamped(t, &a.stamp, 300).and_then(allowed)
        {
            v.someone_talking = t.fact(a.speaking);
        }
        if let Some((t, r)) = read!(self, RoomSound, "ears", 300)
            && !r.own_voice
            && r.check().is_ok()
            && let Some(t) = allowed(t)
        {
            v.level_db = t.fact(r.level_db);
            v.floor_db = r.floor_db.and_then(|n| t.fact(n));
        }
        if let Some((t, s)) = read!(self, SoundClasses, "ears", 1500)
            && s.check_at(self.clock.now_us).is_ok()
            && let SoundClasses::Scored {
                window,
                scores,
                own_voice: OwnVoiceEvidence::Clear,
                ..
            } = s
            && window.start_us >= since
            && let Some(t) = allowed(t.both(Time {
                at: window.end_us,
                until: window.end_us.saturating_add(SOUND_RESULT_AGE_US),
            }))
        {
            v.speech = t.fact(scores.speech >= crate::SPEECH_SCORE);
            v.music = t.fact(scores.music >= crate::SPEECH_SCORE);
        }
        if personal == PersonalState::Include {
            if let Some((t, f)) = read!(self, HumanFamiliar, "eyes", 5000)
                && let Some(t) = allowed(t)
                && f.level.is_some()
                && let Some(people) = v.people_in_view.filter(|n| n.value > 0)
            {
                v.recognised = t
                    .both(Time {
                        at: people.observed_us,
                        until: people.valid_until_us,
                    })
                    .fact(true);
            }
            if let Some((t, a)) = read!(self, RoomActivity, "eyes", 3000)
                && a.check().is_ok()
                && let Some(t) = allowed(t)
            {
                v.activity = t.fact(a.state);
            }
            if let Some((t, d)) = read!(self, HumanDoing, "lamp_seen", 90_000)
                && d.check().is_ok()
                && let Some(t) = allowed(t)
            {
                v.last_doing = t.fact(d.last);
                v.drank_s_ago = t.fact(d.drank_s_ago);
                v.ate_s_ago = t.fact(d.ate_s_ago);
                v.break_s_ago = t.fact(d.break_s_ago);
            }
        }
    }

    pub(super) fn conversation(&mut self, v: &mut MindState, w: &World, since: u64, permit: Time) {
        let Some((t, state)) = read!(self, VoiceState, "voice", 3000) else {
            return;
        };
        let now = self.clock.now_us;
        let start = since.max(w.voice_gone_at.unwrap_or(0));
        let t = Time {
            until: t.until.min(permit.until),
            ..t
        };
        if t.at < start {
            return;
        }
        v.voice_state = t.fact(state.state);
        let fresh = |at: u64, span: u64| {
            (at >= start && at <= now && now - at < span).then_some(t.both(Time {
                at,
                until: at.saturating_add(span),
            }))
        };
        let turn = state.state != Voice::Resting;
        let end = w
            .words_end_at
            .and_then(|at| fresh(at, crate::WINDOW_US).map(|when| (at, when)));
        let carry = w.called_at.and_then(|at| fresh(at, crate::CALL_CARRIES_US));
        v.conversation_open = if turn {
            t.fact(true)
        } else if let Some((_, when)) = end {
            when.fact(true)
        } else if let Some(when) = carry {
            when.fact(true)
        } else {
            t.fact(false)
        };
        if let Some((at, when)) = end
            && state.state != Voice::Speaking
        {
            let elapsed = (now - at) / 1000;
            v.window_left_ms = when.fact(WorldState::WINDOW_MS.saturating_sub(elapsed as u32));
            v.lamp_last_spoke_ms_ago = when.fact(elapsed);
            v.lamp_last_spoke_kind = w.words_kind.and_then(|kind| when.fact(kind));
        }
        if let Some(when) = w
            .another_voice_at
            .and_then(|at| fresh(at, crate::VOICES_US))
        {
            v.voices_recent = when.fact(2);
        } else if let Some(when) = w.line_heard_at.and_then(|at| fresh(at, crate::VOICES_US)) {
            v.voices_recent = when.fact(1);
        }
        if let Some((at, verdict)) = w.verdict
            && let Some(when) = fresh(at, crate::VERDICT_US)
        {
            v.talking_to = match verdict {
                TurnVerdict::Answered => when.fact(TalkingTo::Lamp),
                TurnVerdict::HeldBack => v
                    .people_in_view
                    .filter(|n| n.value >= 2)
                    .or_else(|| v.voices_recent.filter(|n| n.value >= 2))
                    .and_then(|n| {
                        when.both(Time {
                            at: n.observed_us,
                            until: n.valid_until_us,
                        })
                        .fact(TalkingTo::EachOther)
                    }),
            };
        }
    }
}
