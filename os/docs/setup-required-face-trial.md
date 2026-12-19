# Default-off setup trial, #8971

This is the Monday trial of the one `PAI_ONBOARDING_WALK_V2` walk. The product
owner's trial approval is not approval to merge, put it on a train, enable it by
default or install it on another lamp. The designated lamp holder installs the
authorized, gate-passing build. The first builder's 29 November 15:34 decision
permits the two reads to run alongside this isolated trial, with no merge or
train before them. This branch performs no device access or installation.

The first builder restored the unasked, repeating trial at 08:47 on 30 November
and cancelled the 09:00 run. That incident counts as zero attended attempts.
The earlier trial authorization is not permission to reinstall this correction:
the next matched build needs fresh review, passing gates and the lamp holder's
authorization before another run.

The authoritative script and behavior are in [onboarding.md](onboarding.md#the-walk-lamp-leads-by-voice-8971-pai_onboarding_walk_v2).
Capture/refresh from Fourth's later proposal is outside this build. No new
voice-quality lesson, extra spoken turn cue or passive recording is enabled.

## Before the lamp holder starts

Record the PR head, exact installed binary SHA256 values, lamp model/board,
model files and SHA256 values, camera mode, software flags and test operator in
a local trial README. Keep the original service settings and state files for
rollback. Never overwrite or delete the legacy gallery to make the trial pass.
The v2 sidecar is separate, and the old gallery is read-only while v2 is on.
The configured lamp must remain quiet with no person, an unknown face or a
service restart until the participant explicitly asks to start/redo setup and
confirms. Do not remove the product setup-done marker to bypass this check.
Only a real first-run setup with that marker authoritatively absent may begin
automatically; the trial kit requires the marker to exist.
For the attended entry, say "Hey Lamp, redo the setup.", wait for its
start-over question, then say "Yes." The phrase alone must leave setup idle.
No extra mailbox write, deleted progress file or removed setup-done marker is
part of this entry. Completed legacy progress receives its quiet control binding
from Voice's bounded storage worker. The normal endpoint's proof includes its
final microphone block, so the speech worker can match the entire input span.

Use only consenting team members. The operator obtains agreement before the
trial: “I agree to this local setup trial and the storage of my face templates
on this team lamp. I can stop or ask to forget them at any time.” This is an
operator consent record, not an additional product script. A name is optional.
Real faces, templates, person IDs, raw traces and individual scores stay local.
Only aggregate results and redacted failure descriptions go on GitHub.

Use Eyes, Cloud and Voice from the same explicitly reviewed, pinned build.
The next correction requires both updated Eyes and Voice: the original-bank
verification contract cannot be repaired by replacing Voice alone. Record the
actual CI checkout, artifact and each binary's SHA256. Eyes and Voice need the exact existing
`PAI_ONBOARDING_WALK_V2=on`; Voice also needs `PAI_ONBOARDING=on`, its installed
onboarding skill and its normal private progress path. Eyes uses its existing
`--recogniser` and `--people` arguments and answers on the bus's `eyes/who` (it keeps
who is known in memory and answers it there, #10152; `--who-socket` is taken and ignored; a `--known-file` from an older unit is ignored). Voice's
`PAI_EYES_WHO_SOCKET` must be set (its on-switch for the eyes: it asks them on its
bus root's `eyes/who`, not at that path, #10152). Keep the existing camera-permission
route (always on since 11 Dec, no switch) and the actual Controls/ring workers.
`PAI_MAKE_SKILL=on` and the normal skill/dependency services are needed for the
last two exercises. Cloud needs its existing app-onboarding gate to advertise
and forward the new six-step contract. No second setup switch or legacy face-save tool substitutes.
Use the Second voice route with the tracked `--turn-taking duplex` or
`v1-baseline` policy. Retry and explicit setup controls require correlated
outside-playback input evidence; uncorrelated Live or untracked `vad-only`
cannot authorize them. The current product unit uses `duplex`.

The production local RPC admits only the kernel-qualified root process belonging
to `pai-voice.service`; arbitrary shell clients do not qualify. Missing models,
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
   and the three-second quiet gate allow speech. Its own playback never retries.
   A person's proved "Hey Lamp, try again" requests a fresh attempt after
   cancellation, surviving a busy lock; it never replays the old cue.
   Fault offers consume a durable allowance before speech, with at most two per
   attempt across failed binds/restarts, then a quiet pause until a new request.
   Test delayed echoes, no response and 875 repeated poll opportunities.
   A decline still blocks recovery after cancellation fails or privacy changes;
   a new explicit retry or confirmed redo is needed.
   No fresh face means no capture, face speech or accepted completion; remove
   the face before dispatch and again before a pending success receipt.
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
   cannot accept a late completion from the old walk. The original admitted
   person must match the face step's durable target; another known person,
   missing target or stale target-bearing mailbox row cannot complete a step.
7. Pause/restart, worker loss, an uncertain write and explicit retry cannot
   duplicate a once-only cue or a committed identity. Anonymous forget requires
   the same admitted stable person and a durable erase receipt. Its setup
   notification must also match the original walk generation, retained face
   receipt and stable identity; an unbound or delayed notification cannot reset
   a different walk. Forget erases the target's v2 templates, spares, receipts
   and reservation, canonical v1 identity and matching searchable set-aside
   records. Interrupted erasure remains journaled and unavailable until durable
   recovery completes; unrelated source drift is refused. Success removes the
   transient matching hashes. External retained copies still require the
   approved operator erasure procedure below. App erasure is followed by
   authenticated, exact-target Voice checkpoint reconciliation. This separate
   correction needs both privacy reads before any switch-on decision.

Recognition against the complete v2 gallery uses SFace score at least **0.395**,
including imported identities, per First's [29 November setting](https://github.com/autonomous-ai/physical-ai/issues/8971#issuecomment-7254559663).
Record this bar in the trial README; the switch-off legacy reader stays at 0.363.
Enrollment verification still requires at least 0.50 and margin at least
0.15 against the best other known identity. An imported person's first setup
and redo verify against the immutable original 1–5 v1 prints at revision zero,
never just the new attempt's own coverage. A sidecar with previously overwritten
imported anchors is refused; retain it for operator review against the pinned
v1 source rather than silently migrating or resetting it. The size/yaw gate is 48 native eye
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
For person-requested retry, separately record original input capture bounds,
the correlated input receipt, old attempt cancellation and fresh-notice
availability. The generated host target from proved-input-handler return to
that availability is two seconds while eligible;
it does not measure when the fresh notice becomes audible.
Measure presence loss to cancelled face speech/capture separately. The existing
face bus is judged within 700 ms at read time and cached for up to 250 ms;
these software limits are not a measured camera-to-silence latency.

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
An explicit participant request to forget is an exception to retention. The
product owner [confirmed the erasure policy on 30 November](https://github.com/autonomous-ai/physical-ai/pull/9013#issuecomment-7267794462).
The lamp holder stops the trial and uses the product's durable forget flow for
active v2 and canonical v1 state, then removes that person's identifying records
from every retained trial copy, including baseline, interrupted-copy and
posttrial state. Check active state and retained copies for names, IDs,
receipts, logs and additive metadata as well as descriptors. The product
operation preserves opaque root additive metadata and does not search external
copies; the holder must inspect those explicitly.

The privacy reads at `0bcd7c0279` also identify existing scope limits: the
trial does not open the separate pre-trial unconfirmed-photo store or run its
expiry, and face removal does not erase the independent owner voice print.
Those records need the approved broader erasure procedure. Never turn the
trial off to recover from a pending v2 erasure: the legacy reader does not
honour that journal and could expose records whose removal reported failure.
Finish the erasure under the corrected v2 writer before considering rollback.
If Voice's scrub, fresh-setup activation or final acknowledgement fails, its
setup lease remains held until Voice restarts. A restart retries the durable
recovery; an unresolved storage conflict still blocks completion. A failed
inventory query alone retries on the normal maintenance cadence.
Mailbox lock acquisition waits at most 500 ms for contention, then refuses
work without bypassing the lock. This does not bound filesystem open/fsync
stalls; those operations remain on the blocking workers.

The app's existing face-removal request now reaches the same erasure writer,
only through the authenticated Cloud service. It needs no fresh face or camera
grant, while Voice's typed forget retains its existing proof rules. Neither a
queued erase nor a storage failure is a successful removal. Unsearchable
set-aside records leave a pending obligation and withhold readiness.

Voice reconciles its saved setup target through an authenticated, complete
Eyes inventory read, including anonymous setup and a closed camera. A missing
name, timeout or absent reservation is not proof of erasure. The query and
target must match, authority/revision cannot regress, and local setup,
cancellation generation, receipt and checkpoint must remain unchanged. Legacy
`owner_gone` cannot bypass the receipt-bound guard. The existing service worker
checks on a 10-second cadence with a 500 ms socket deadline; app acknowledgement
does not mean that this later Voice transaction has already finished.

Reply workers maintain separate read-only presence caches on their existing
background thread. Bound v2 owners need authenticated exact-target presence,
a matching checkpoint and an observed stable ID matching that target. Older
unbound setups may use the legacy name list, even without a v2 checkpoint;
that path has no erasure authority. Name and ID travel together to face-owner
consumers. Unknown/cold/conflicting owner state cannot authorize anonymous
attachment fallback. Independent typed-name trust is unchanged. Presence
comes before auxiliary list calls, then the thread sleeps 10 s: the 500 ms
bound or 3 s legacy exchange plus two possible 3 s auxiliary calls means a
socket-only cycle up to 16.5 s or 19 s. Disk stalls remain off the reply loop
but are not time-bounded. Measure freshness and contention on the lamp before
switch-on; host tests do not qualify that behavior.

Checkpoint cleanup holds setup, clears its face-derived owner/names, target,
receipt and WhoYouAre completion, and leaves it paused. A transient schema-2
marker binds crash recovery to the exact before/after setup digests. Those
digests and the progress token are retired after durable cleanup; the final
marker contains no face identity or proof. Conflicts or failed writes keep the
hold. Older readers refuse this marker. The independent typed name and owner
voice print remain outside this face-target operation. See
[the runtime contract](onboarding.md#required-face-checkpoint-erasure).

The product stays off pending the correction's separate red/green evidence and
two exact-head privacy reads. The holder must still complete the approved
broader erasure procedure; app removal is not a claim of forgetting everywhere.

The pending erasure journal contains only sanitized surviving canonical data
and hashed matching obligations, purged after successful completion. Recovery
accepts the recorded before/after source digests and preserves the other
identities. Unrelated source changes remain refused. Old per-person tombstone
sidecars remain refused without automatic migration; remove their identifying
records through the reviewed operator procedure.

Retain only aggregate results and a non-identifying erasure record: when, which
copies and the operator role, with no identity or template. Never restore an
erased snapshot or run the old restore command against a pre-erasure baseline.
Review a replacement baseline and its hashes before another authorized run.
These are operator steps; the kit does not automatically search or erase copies.
Do not upload real face files or embeddings. This walk itself stores templates,
receipts and bounded metadata; it does not implement the later raw video/audio
capture plan. Do not silently start recording to fill that gap.

The report decides whether the owner can finish the approved walk naturally,
which failure paths need repair, and what device/physical-presence evidence is
still missing. It cannot establish 95% recognition or sensor qualification.
Record the owner's decision before changing deployment scope.

For rollback, the lamp holder restores the saved settings/build and turns off
`PAI_ONBOARDING_WALK_V2` for both services. Retain the v2 sidecar and checkpoints
locally as evidence; never feed them into the legacy writer or delete them as
cleanup. The explicit forget exception above takes precedence; ordinary restore
is prohibited when it would reinstate erased data. If the legacy walk writes
an owner while the final erased checkpoint marker remains, re-enabling v2
holds with an erased-marker setup conflict on every boot. Leave v2 off until
an explicit recovery procedure is reviewed; deleting the marker or restoring
erased identity is not a workaround. No rollback command is executed by this
branch.

The [operator kit](setup-walk-trial-kit.md) prepares private backups and a
runtime-only trial using explicitly supplied reviewed binaries. Its restore
command retains trial state before reinstating the saved baseline. The kit's
local mock tests do not authorize or demonstrate an on-lamp installation.
