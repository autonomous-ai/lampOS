# Agent operator: audio-only diagnostic

This extends the shared #9701 capture runner for #9660 and #9695. The human
operator remains the default. `--operator agent` uses recorded evidence and
never opens a fake terminal or claims a person checked the room. It adds no
product switch, install or lamp write. The PM operates only an approved slot;
Fourth has no lamp and has not run this mode on a device.

This is **observed-boundary audio-only diagnostic** evidence. It is not global
idle, a two-person staged baseline, answer quality, or progress toward either
goal. Every receipt uses `agent-diagnostic-capture/1`, `context_verified:false`
and `eligible_for_goal:false`. The staged KR4 importer refuses this schema.
Keep the Wed 9 Dec two-person run separate. Do not combine their denominators.

## Evidence instead of prompts

The rig records the PM's empty-room report and recording-authorisation reference.
It leaves distance, dBA, placement, facing and physical state `not_measured`.
Participants are `nobody_present_reported`; consent is not invented. The two
microphone/level check fields remain `pending_recorded_preflight` in the rig;
the retained preflight result supplies the evidence separately. Room occupancy
is reported, not measured. Speaker volume is recorded and never changed.

Before any scheduled case, the same player emits one fresh calibration request:
“Hey Lamp, say blue paper kite.” Its pinned file and text are not scored cases.
The continuous 16 kHz recording, ADC frame ledger and retained input/reply crops
must contain the known input waveform and separate reply speech. Full-waveform
normalised correlation must reach 0.55; input and reply RMS must reach 0.001 with
less than 1% clipped samples. A pinned local CPU decoder checks reply speech;
it does not judge correctness. An uncertain or verbatim echo-like reply fails
preflight and stops before cases. These thresholds have only file-level checks,
not room validation. Unclear acoustic evidence is unknown, never a ticked box.

The existing full journal is retained locally. A second read-only follower
projects only state/time fields from the voice session metadata and health.
It exports no transcript, arbitrary reason text, images or PCM. It checks the
kernel boot, systemd invocation, PID/start ticks, metadata sequence, health and
session cycle. Every joined turn carries `session_boot`, turn ID and owner
generation. A restart, new cycle, sequence gap, degraded writer or heartbeat
older than two seconds refuses the join. If the session-boot record has rotated
out, this mode cannot establish a cycle and returns unknown.

The journal's single “heard N words” candidate is joined by time to admission.
This is a diagnostic temporal association, not a transcript or speaker identity.
A reply needs matching provider session, speaker start, final-sample retirement,
owner generation and `turn_finished` with settled/provider-complete, audio seen,
zero playback gaps and the unscored audio-written outcome. First audio must
also appear in the journal within 30 seconds of input end. Completion has a
60-second bound. A generation end, first byte or quiet alone is insufficient.

Before the next ordinary input, the retained prefix must have no unresolved
admission and the recording must contain two quiet seconds. A cancelled owner
with no provider audio, no speaker start and no playback gap is terminal for
this prefix check only; it never becomes a completed answer. Cancellation with
observed output remains unknown. Metadata heartbeats show that the reader is
alive; health is event-sampled and does not prove a fresh writer flush. Neither
this check nor quiet predicts future queued output. This is the narrower
observed boundary approved by the PM, not a live global pending-state claim.

Bare wake readiness may instead use the explicit `call_takes_next` event for
the same cycle and admitted owner. The recorded wake waveform must match and
the 2.5-second carry must still have 0.2 seconds left when the next input begins.
A cancelled/finished wake, expired carry or silence alone cannot admit a turn.
A spoken wake reply uses the ordinary completion check. The event is admission
readiness, not proof that a head or ring moved, and creates no speech timestamp.

The KR4 target retains its 30-second window. A heard input, matching admission,
settled provider completion, recorded input and full window plus the observed
boundary are needed to label it `window_observed_diagnostic`. Otherwise it is
unknown. This does not classify side talk as ignored. Colleague input is followed
by the original 0.5-second gap and the diagnostic boundary check; therefore this
mode's timing is not the two-person staged timing. No facing is staged.

## Shared reply profile and stopping

Both fixed reply playlists and all input clips stay unchanged. The upstream
wake clarification is #9698 at `7d4bed6246`, `PHYSICAL-RUN.md`; its exact file is
retained and hashed. Each slot still has five blocks of 20 IDs. Tool-category
items stay `not_run` because their props, state and restoration cannot be
verified without an observer. Other scenes explicitly remain unmeasured.
Missing wake/context evidence stops the rest of that item's inputs. Keep first
attempts, skips, errors and interrupted requests; never replace them with reruns.

This kit also fixes the three #9707 review findings. A target flag requires a
successfully launched player, not merely a requested launch; it does not claim
audibility. Interrupted launched playback stays attempted. Human input is read
incrementally with a 250 ms check bound even on noncanonical TTYs and pipes.
Human wake observation accepts positive readiness (`r`) without invented speech;
context and target turns still need their spoken-reply observations.

The same 50-minute application, 55-minute supervisor and cumulative 10/3/3-second
cleanup bounds apply. Decoder startup has 30 seconds; each decode has at most
20 seconds within the application deadline. It runs one offline worker at nice
10 with two CPU threads. It keeps health checks running while loading/decoding.
No model is downloaded, no test audio is played during host checks, and no
model binary is committed. `decoder-model.json` pins the local dependency.

Use a new private output folder. Retain continuous audio/ADC marks, full journal,
projected metadata, preflight crops, decoder provenance, decisions and before/after
build/clock/speaker receipts, with hashes. An unknown result never becomes a
staged pass. Endpoint continuity still invalidates changed services. Physical
put-back remains unverified in this mode; no automated physical restoration or
physical pass is claimed. The PM must retain any stop or unresolved state.

## Operator handoff and host checks

The new local kit is `agent-scoring-kit-20261207`. Do not overlay it onto the
cleared baseline or the held reply artifact. `kit-lock.json` and the PR's archive
hash identify this kit. The old `protocol/kit-lock.json` describes only its frozen
baseline ancestor; use `agent-protocol/kit-lock.json` for this extension.

Both profiles add `--operator agent --decoder-model LOCAL_MODEL` to the existing
shared runner and bounded supervisor. Use the matching corpus, lock and assets;
the reply profile also needs `--profile reply --sub-block 1..5`. Supply the new
rig template with the trusted machine hash and the approved slot reference.
Do not set `--consent-confirmed` to impersonate human observation. A concrete
operator command is supplied only after Tests clears the exact replacement kit.
This document itself does not authorise a run.

Host gates: the updated suite has 134 shared/profile/agent and retained identity
methods; the 31 unchanged admission methods retain their prior passing gate
(165 methods total). The new set covers state projection, cycle/generation/session
joins, sequence gaps, stale heartbeats, cancellation, carry expiry, recording
coverage, waveform mismatch, preflight refusal, tool skips and score-schema
refusal. Unchanged native reviewer probes additionally pass eight methods and
three finite partial-input modes (canonical TTY, noncanonical TTY and pipe).
The partial-input timeouts were 106.3–109.8 ms without killing a hung process.
All 489 reply clips and the KR4 block assets retain their mapping/hash/PCM checks.

The file-only decoder check took 3.80 seconds to load and 4.24/3.32 seconds to
decode the synthetic response on first/repeated calls. It rejected silence.
An earlier beam-1 short-wake probe hallucinated repetitive text; it was not a
pass. The current path uses whole known-waveform matching for input, beam 5,
no ASR timestamps, one second of decoder padding and a repetition refusal for
reply speech. Decoder output timing is never an acoustic onset measurement.
Real room preflight, lamp execution, first/repeated physical latency, staging
and answer quality remain unverified. Review and operator runs are separate gates.

## Missing-identity correction

Tests held `daea267d45`: three missing provider-session fields could compare equal
as `None`, as could two absent playback owners. All four negative probes were
reproduced, including a diagnostic `completed` result through the real operator.
That old artifact remains held.

The replacement requires a present positive u64 provider-session ID at admission,
provider start and finish, with all three equal. Each playback owner must exist,
have valid boot/turn/generation fields, and match the admitted owner explicitly.
Playback sequence IDs must also be present positive u64 values. No boolean,
float, string, zero, negative, oversized or missing value can supply identity.
An invalid join returns unknown promptly and cannot reach PCM/decoder acceptance.
Missing events still wait only within the existing observation deadline.

The same provider-session validation applies to nonverbal carry and silent
settlement of the KR4 window. The reviewer's five probes are retained byte for
byte as `review_identity_probes.py`; all now pass, including the fully identified
control. Three additional matrix tests cover individual missing/malformed stages,
playback-owner mismatches, sequence types, silent settlement and carry. The
focused identity/operator gate passes 33 methods. No lamp or audio was used.
