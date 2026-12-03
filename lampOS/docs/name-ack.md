# Silent acknowledgement of the lamp's name

#9315 is a default-off experiment: a small head lift and ring brightening
after a sufficiently confident name hearing. It adds no sound, model call,
speech-to-text request or camera inference. The existing 2.5 s name carry,
its same-speaker checks and the decision to speak only after an isolated
call's carry expires are unchanged. This is attention feedback, not proof
that words were admitted, a person identified or an answer prepared.

`LAMP_NAME_ACK_NONVERBAL=on` is required on Expression, Body and Voice.
Expression also requires `LAMP_NAME_ACK_SCORE`, a finite number greater
than zero and at most one. There is **no default score**. A missing or
invalid score produces no new cue. No product unit enables the experiment.
The score must be qualified for the actual pinned name model using the
meeting and desk acceptance replays before any authorized switch-on; a
number in a synthetic regression is not an operating recommendation.
The requirement is at most one false physical perk per hour, with the
fraction of genuine calls perked reported beside it for both models.

Expression reads the existing `name/heard` observations. A hearing must
arrive less than 100 ms after publication, have total name-onset age at most
1,500 ms including delivery time, and meet the explicit score bar. An onset
that cannot be represented on the local clock is rejected. It requires fresh retained input
in Resting or Listening, fresh joints, and no privacy mute, held turn,
offline state, concentration, pause, sleep or active lamp playback. No
waiting cue is saved for readiness to return. A new voice session/turn,
stop, cancellation or loss of those conditions clears it.
Loss is latched during intake/control draining, even when readiness returns
before the next rendered frame. Fresh joints after a stall cannot revive
an envelope whose required evidence expired in the meantime.
Neither publication nor hearing onset may precede the relevant boundary:
a completed hearing that began before that interruption cannot start a fresh
cue after readiness returns, even if it is published after restoration. Live planning additionally requires a complete, fresh,
permitted `voice/privacy` lease bound to the current controller session.
An open physical switch alone, software denial, an expired lease or no
privacy publisher cannot authorize the new cue. Legacy night/head-touch
privacy compatibility is unchanged.

The name publisher uses a private process clock, so the existing adapter
uses wall-clock age for this event. The new cue additionally rejects
future stamps, gaps, publisher restarts and sources other than `name`.
That extra filter does not discard observations from the existing night path.
This is a completed hearing, potentially up to 800 ms after its first
threshold crossing; it is not the early `name/rising` signal. Neither
that earlier signal nor rounded completed-peak logs qualify a score bar
or prove the 300 ms acoustic-end target.

The envelope eases in over 100 ms, holds 200 ms, then eases out over
300 ms. It adds at most -0.035 radians of head pitch (a small lift), without
authored yaw, roll or arm movement. It coalesces repeat hearings for
2,500 ms from the accepted hearing. Body applies its existing expression
leases, clamps, speed/load/thermal limits and motion arbitration. With the
experiment on, Body does not subscribe to the old unscored name-glance
path, even if the new score is missing. Off preserves that old path.

Name observations contain no acoustic bearing. Existing valid gaze remains
responsible for any turn toward a visible target; a face alone is not proof
that it called. Without a justified target the new cue is a lift, never a
guessed yaw or search. Existing settled-sight checks are unchanged.

`ExpressionBody.name_ack` and `ExpressionLight.name_ack` are optional finite
0..1 envelopes. The lift is **not** included in ordinary body offsets, so
an older Body reader cannot apply it. Body's opted-in consumer independently
checks current microphone permission, voice identity and expiry before
adding pitch after local pause, sleep, unplug and control-lease arbitration.
The servo loop reports whether gesture arbitration and mechanical guards
allowed it; a suppressed step consumes the cue before the next intake. This
local feedback includes a stall first detected in that same step, before
another cue can change the target used to release its hold. It is not
serialized. Existing motion limits still apply.
Old publishers omit it and old readers ignore it; absent means no new cue.
Normal face, brightness and lasting light setting remain unchanged. The
dedicated Voice ring consumer applies only this optional cue under fresh
matching voice and output authority, lease expiry, privacy, user light-off,
brightness/flash limits and higher-priority ring indications. A published
plan is not a physical-output receipt. Nothing in the field grants input,
speaker, memory or light-write authority.
After a cancellation, an ordinary envelope must be issued after the
cancellation boundary under valid authority before a later cue can start.
A cached ordinary frame cannot rearm output; a zero-amplitude active cue
is not an ordinary frame.

With the experiment on, Voice publishes Expression timing under its current
controller boot identity. The ring requires that exact identity in both
the timing and light lease, then checks its own authority channel. Off
keeps the invocation/restart session naming. After a finished conversation,
fresh resting readiness may acknowledge a new call; it cannot replay the
completed turn's cue. A publisher restart requires a fresh ring reader.
The ring reader performs two bounded plan reads every 20 ms off its render
loop. With head touch enabled it also reads the head state and latches each
observed hold, even when release arrives before rendering. Actual face
priority (including hand feedback) consumes the cue at both render paths.
Body has a separate three-read worker for the body plan,
voice progress and microphone permission. Neither output loop performs
filesystem I/O for the cue or waits on a mutex. A stalled reader's cached
plan is rejected after 60 ms, and Body also checks the microphone lease's
at-most-50-ms expiry at output. Each process permits at most one of its cue
readers. Drop signals it without waiting for filesystem I/O, and replacement
is refused until it actually exits. A publisher/controller/planner restart
fences the reader for its lifetime, including delayed old-identity frames.

The acceptance target is visible ring change **and head-motion onset within
300 ms of the acoustic end of a call**, not completion of a turn. Report
detection receipt, planner frame, applied ring/servo command and optical
onset separately. The component budgets are at most 1 ms extra planner work
per tick and 100 ms receipt-to-first-applied-output. All are targets until
measured on the lamp, including cold/repeated use and slow/dead dependencies.
Electrical power and motor noise are unmeasured. State is constant size;
the cue reuses the existing 20 ms planner and bounded ring delivery.

Use paired off/on trials with isolated calls and follow-up questions at
0, 0.3, 1.2 and 2.4 s; include repeats, two people/no face, TV/echo,
slow cloud, muted/night and inhibited motors. Report p50/p90, both-cues-
within-300-ms fraction, misses and false cues/hour, eligible and total
denominators, and direction correctness when a target exists. Ask whether
the person noticed acknowledgement before repeating and record naturalness
and repeats. Keep KR3 as question-end to audible answer onset; isolated
bare-call replies are a separate cohort. Do not claim a 2.2 s speech saving.
Additional talking-over, lost carried questions and unwanted movements are
bad moments. A real-voice desk session is required before enabling.

[Vietnamese](vi/name-ack_vi.md). See [Expression](expression.md),
[Body](body.md) and [the switches](switches.md).
