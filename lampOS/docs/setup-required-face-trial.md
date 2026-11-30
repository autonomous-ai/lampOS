# Default-off setup trial, #8971

This is the Monday trial of the one `LAMP_ONBOARDING_WALK_V2` walk. The product
owner's trial approval is not approval to merge, put it on a train, enable it by
default or install it on another lamp. The designated lamp holder installs the
authorized, gate-passing build. The first builder's 29 November 15:34 decision
permits the two reads to run alongside this isolated trial, with no merge or
train before them. This branch performs no device access or installation.

The authoritative script and behavior are in [onboarding.md](onboarding.md#the-walk-lamp-leads-by-voice-8971-lamp_onboarding_walk_v2).
Capture/refresh from Fourth's later proposal is outside this build. No new
voice-quality lesson, extra spoken turn cue or passive recording is enabled.

## Before the lamp holder starts

Record the PR head, exact installed binary SHA256 values, lamp model/board,
model files and SHA256 values, camera mode, software flags and test operator in
a local trial README. Keep the original service settings and state files for
rollback. Never overwrite or delete the legacy gallery to make the trial pass.
The v2 sidecar is separate, and the old gallery is read-only while v2 is on.

Use only consenting team members. The operator obtains agreement before the
trial: “I agree to this local setup trial and the storage of my face templates
on this team lamp. I can stop or ask to forget them at any time.” This is an
operator consent record, not an additional product script. A name is optional.
Real faces, templates, person IDs, raw traces and individual scores stay local.
Only aggregate results and redacted failure descriptions go on GitHub.

Use the explicitly reviewed, pinned set of Eyes, Cloud and Voice binaries. The
30 November P1-b trial correction changes Voice only; First's approved Eyes and
Cloud pins stay fixed. Record each binary's source and SHA256 separately rather
than attributing a mixed bundle to one build. Eyes and Voice need the exact existing
`LAMP_ONBOARDING_WALK_V2=on`; Voice also needs `LAMP_ONBOARDING=on`, its installed
onboarding skill and its normal private progress path. Eyes uses its existing
`--recogniser`, `--people`, `--who-socket` and `--known-file` arguments. Voice's
`LAMP_EYES_WHO_SOCKET` must name that endpoint. Keep the existing camera-permission
route enabled (`LAMP_CAMERA_FOLLOWS_EYES=on`) and the actual Controls/ring workers.
`LAMP_MAKE_SKILL=on` and the normal skill/dependency services are needed for the
last two exercises. Cloud needs its existing app-onboarding gate to advertise
and forward the new six-step contract. No second setup switch or legacy face-save tool substitutes.

The production local RPC admits only the kernel-qualified root process belonging
to `lamp-voice.service`; arbitrary shell clients do not qualify. Missing models,
permissions, ownership, socket or storage are failures to report, not reasons to
relax the checks. A desktop simulation cannot qualify this device caller.

## Record every planned run

Freeze the run list before looking at outcomes. At minimum use two consenting
people, named and anonymous variants, ordinary desk distance, daylight and
lamplight; retain a case for every combination. Include one additional person
in the gallery before testing the match-margin path. Repeat a first use and a
warm use separately. Report counts with all planned cases, including unknown,
incomplete, stopped, unavailable and storage failure; do not drop them from the
denominator. This small trial is not a 95% qualification sample.

For each run the operator records the six public outcomes, original capture and
playback timestamps where available, and these checkpoints:

1. The optional name can be declined without pausing. A wrong name can be
   corrected at readback. An unanswered whole prompt continues anonymously
   after 30 seconds and a quiet gap; a cut prompt cannot trigger that timer.
   The resulting identity remains stable without a name.
2. The ring blank completes before the face notice. No ordinary ring/light
   output occurs during the face phase, including a ring worker restart.
   Privacy and stop still work. The GPIO privacy worker refuses the internal
   `RingHold` command; only the ring worker issues `RingHeld` receipts.
3. Notice, closer and the one combined turn sentence finish wholly before their
   respective anchors count. Closer is at most once per attempt. Slow progress
   may get the approved patience line; it cannot become success by timeout.
   Fully delivered playback with a gap counts as whole. A cut cue stays
   incomplete and offers the approved fault line once after current permission
   and the three-second quiet gate allow speech. "Hey Lamp, try again" starts
   a fresh attempt after cancellation; it does not replay the old cue.
4. Face learning keeps 8–10 anchors and three fresh verification observations.
   The success line follows a durable gallery receipt; `who_you_are` ends only
   when that line finishes wholly. Two faces, native faces below 48 eye pixels,
   clipped detections, stale frames, a cut cue or failed verification do not pass.
5. Touch needs the actual head event. The first accepted strict `Hey Lamp`
   finishes the call lesson; three misses produce the approved fallback and an
   incomplete outcome. Existing acoustic calibration stays unchanged.
6. Requested blue succeeds before try-skill completes. A refused, unapproved,
   unlinked or merely staged make remains incomplete. For a delayed make, its
   exact news must play wholly before actual activation. Cancellation or redo
   cannot accept a late completion from the old walk.
7. Pause/restart, worker loss, an uncertain write and explicit retry cannot
   duplicate a once-only cue or a committed identity. Anonymous forget requires
   the same admitted stable person and a durable erase receipt. Its setup
   notification must also match the original walk generation, retained face
   receipt and stable identity; an unbound or delayed notification cannot reset
   a different walk. An imported
   legacy identity may return unavailable; it must never claim it was forgotten.

Recognition against the complete v2 gallery uses SFace score at least **0.395**,
including imported identities, per First's [29 November setting](https://github.com/autonomous-ai/lampOS/issues/8971#issuecomment-7254559663).
Record this bar in the trial README; the switch-off legacy reader stays at 0.363.
Enrollment verification still requires at least 0.50 and margin at least
0.15 against the best other known identity. The size/yaw gate is 48 native eye
pixels, YuNet 0.85, front within 15 degrees, sides 15–40 degrees, and closer
size at least 1.4 times the seated anchor. All are frozen trial settings. No
threshold fitting is allowed on these trial outcomes.

First confirmed the trial lamp's actual `camera open, 1280 by 960` journal on
29 November and retained the 48-native-pixel floor. YuNet's 320-by-256 canvas
contains a 320-by-240 image at that mode: 48 native equals 12 working pixels.
Record the actual open mode and the two `required-face size` journal lines:
the first accepted `Seat` and `Closer` native eye separations, original capture
times and decoded frame dimensions. These are local numeric measurements, not
physical distance estimates. The earlier 14–21 working-pixel desk observation
maps to 56–84 native pixels, but has no recorded distance. Measure the actual
seat distance separately during the attended run; do not label it 0.8 m from
pixel counts alone. If a phase never accepts an anchor, retain that missing
measurement and its failure reason rather than inventing a size.

## Timing and limits

Record first use and warm observations separately, with exact start/end events:
blank command to actual blank acknowledgement; whole cue end to first admitted
fresh frame; last required verification capture to durable receipt; durable
receipt to success playback; and success playback to committed public step.
Keep the per-stage durations alongside total elapsed time. A queued command,
host replay duration or generated trace cannot be reported as physical readiness.
For an interrupted face cue, record cut receipt, renewed speech eligibility,
fault-line offer and actual audible onset separately. The generated test's
four-second cut-to-offer target includes three seconds of quiet on the host clock;
speech, privacy closure and unavailable output can defer eligibility. Measure
audible recovery on the lamp; do not report the host test as acoustic latency.

The interaction loop submits bounded local work. Face RPC timeout is 500 ms;
ring hold acknowledgement has a one-second hard wait; long-make activation
acknowledgement has a ten-second bound. These are fault bounds, not measured
response-time claims. Eyes' existing socket reader and synchronous recognition
can still affect frame latency. Report actual board measurements before making
a device latency claim; do not infer them from Mac tests.

`trial_cue` records only **challenge response observed**. It is not liveness or
spoof resistance: a moved print or display can follow the cues. Freeze and test
held/curved prints, screens/replay and real-person negatives separately before
physical-presence qualification or any default-on decision. No calibrated blur
or speaking-face gate is asserted by this build.

## Retention, decision and rollback

Keep every trial artifact locally, with a README and SHA256 manifest. Preserve
failed and interrupted runs and the original gallery/sidecar/checkpoint state.
Do not upload real face files or embeddings. This walk itself stores templates,
receipts and bounded metadata; it does not implement the later raw video/audio
capture plan. Do not silently start recording to fill that gap.

The report decides whether the owner can finish the approved walk naturally,
which failure paths need repair, and what device/physical-presence evidence is
still missing. It cannot establish 95% recognition or sensor qualification.
Record the owner's decision before changing deployment scope.

For rollback, the lamp holder restores the saved settings/build and turns off
`LAMP_ONBOARDING_WALK_V2` for both services. Retain the v2 sidecar and checkpoints
locally as evidence; never feed them into the legacy writer or delete them as
cleanup. No rollback command is executed by this branch.

The [operator kit](setup-walk-trial-kit.md) prepares private backups and a
runtime-only trial using explicitly supplied reviewed binaries. Its restore
command retains trial state before reinstating the saved baseline. The kit's
local mock tests do not authorize or demonstrate an on-lamp installation.
