# One-clip lamp-bus preflight

This is the first gate for #9711's lamp-side capture, assigned by PM on 8 December.
It checks whether the existing bus carries enough evidence for a later block
profile. It is not the full A/B runner, a device ROW, or a goal result. Tests must
read this exact executable archive before PM uses its command in a quiet slot.
No device, microphone, playback or model operation was performed by Fourth.

The Mac microphone returned digital silence in PM's session. The existing
`speaker/audio` topic is computer audio going into Voice; it is not reply output.
The alternative `speaker1/play` replaces the physical speaker device. Neither is
used. PM chose the existing bus on build **18263 / e448501aa1**: `voice/heard`,
`voice/said`, `voice/exchange`, `voice/timing`, `voice/playout`, `voice/state`,
`voice/turn`, and `mic2/audio`. No mic1, new product tap, route change, service
restart, configuration write or model instrumentation is part of this kit.

## What is retained

One remote `lamp-bus record` subscribes to all eight topics before the Mac plays
one unchanged whole calibration WAV, candidate **0026** from the frozen desk set. The recorder runs
in its own process group, in a fresh private `/var/tmp/fourth-bus-preflight-*`
directory. Before any recorder starts, the helper returns an allocation receipt
with the run, machine/boot/binding, its PID and that directory. The kit carries
release 18263's `lamp-bus` (1,167,248 bytes; SHA-256
`ed8de75d091dffb32e2a95047d8b1b6fe6abe66aa6da29a15ec5faaf1b38ea22`).
The host checks the pinned retained release envelope, decoded manifest and exact
asset bytes, then transfers only that asset over the existing SSH stdin. The
remote helper exclusively creates `lamp-bus` as mode 0600 inside its new private
run directory, checks the exact length, transfer terminator and digest, and only
then grants mode 0500 and invokes that path. It checks the bytes again before
launch. No installed-path assumption, PATH lookup or fallback build is used.
The dry-run also checks the local release files; it does not contact a lamp.

Original files and the staged binary stay there. After the recorder is stopped and its owned
group is checked, the host receives a manifest and bounded file chunks. It checks
exact membership, offsets, sizes and SHA-256. Raw text stays only on the lamp and
operator's computer; published reports contain counts, times and qualifications.

Readiness requires all topic declarations, incoming mic2 blocks, and a recent
resting/listening state. It means subscribed and receiving, not audible or ready
for a successful conversation. The host retains three seconds before the sole
play and sixty seconds after it. No failed input is replayed. The Mac only plays
the clip; no Mac input stream or speech model is opened.

The supplied external build binding is checked before and after. This preflight
is source-audited only for 18263, so another found build refuses. The remote bus
binary comes from the sealed archive's release asset and must match that
release's SHA-256; the existing Voice environment must
already enable `LAMP_BUS`, `LAMP_BUS_AUDIO` and `LAMP_EXPRESSION_OUT`. Missing
publication refuses; the helper enables nothing. Runtime identity, environment
and command-line hashes, kernel boot, clock probes and Mac playback settings are
retained and checked for endpoint continuity. Endpoint checks do not prove no
transient state change occurred between them.

## The sole replacement control

The 04:49 run recorded the input but held the turn back: one heard, one
held-back turn, and no said, exchange or playout. The reply-source result stays
unknown. Input correlation was 0.66125 against the unchanged 0.55 threshold.
Staging, transfer and owned recorder cleanup were observed in that run.

Candidate **0026** is now the sole next control; the concurrent 0005 proposal is
superseded, not a fallback. It is the first candidate in original manifest order
with a short non-tool question and a single-word determinate translation answer.
Earlier distance questions need approximate numeric/unit alternatives. Its prior
shipped wake score was **0.9997**, not a promise of admission or a proved reply.
The WAV is unchanged: **129,332 bytes, 64,644 frames, 16 kHz mono signed 16-bit
PCM, 4.04025 seconds**. Its SHA-256 is
`501cf671861e0e9314ba40ab85075fc7b3fc02a4d25b247b78601e089da6f900`;
PCM SHA-256 is
`ea7f50dd636c0f639fc301f90b284144978f18e82a4320062152b1e6f6e009dd`.
The private selection record retains the original script, prior recording digest,
source manifest hash, original member and reason. No re-render, splice, gain
change or resampling is used. This selected positive control is excluded from
wake accuracy, held-out quality, A/B and goal denominators.

The public command has no clip selector or fallback. It pins the manifest and
WAV/PCM hashes before any SSH, rechecks them immediately before playback, and
retains `calibration.json` plus the clip digest and ID in `play.json`. The audit
requires those exact bindings and the complete input script, with only case,
spacing and ordinary punctuation normalized. The old literal control remains
registered only for offline regression fixtures; old run evidence must be audited
with its original sealed kit. Missing calibration metadata never silently selects
an old control.

For 0026 the whole assembled reply must match one of the small frozen affirmative
translation forms in private `bus_calibration.py`. An expected word appearing in
an unrelated, negated, contradictory or questioning answer is insufficient.
Unlisted wording stays unknown, even if it might be a correct answer. This
conservative check is not a general semantic classifier. The private full reply
is retained in `reply.txt`; `semantic-review-required.json` binds its hash, heard
hash, request and calibration and remains pending. PM and Tests must inspect the
complete input/reply privately for meaning and record their finding against those
hashes before qualifying the source. The executable never clears that review:
`source_qualified` stays false and `reply_semantics` stays pending even when
`bus_contract_observed` is returned. Neither that status nor exit 0 permits the
full block by itself. A private review cannot turn a failed executable gate into
a pass; it requires a separately reviewed change if the registered forms missed
valid wording.

All request, terminal, queue-tail, waveform, room-sound and cleanup gates remain.
Play exactly once in a fresh authorized slot at the found build and unchanged
level/route. A changed build requires new source and manifest review first. Held
back again means stop; no retry, alternate candidate or threshold adjustment.

## The source contract

On the second route, `voice/said` publishes sentence pieces with `finished:false`,
then an empty `finished:true` marker. The collector concatenates ordered pieces
for one request. A final packet alone is not the answer. Function-like words and
the announcement can be omitted, and errors/cancellation can leave no final
marker. These are provider words, not a recording of the exact audible reply.

`voice/heard` carries the transcript under the coordinator's most recent input
request. A late transcript is not trusted merely because its number matches.
The preflight requires one matching heard line in the actual clip's clock window,
ordered said text, the answered verdict and exchange, an unchanged expression
session tied to the found Voice invocation, and a clean terminal event. Missing,
conflicting, cancelled or overlapping evidence stays unknown.

The audit validates the pinned `VoiceTiming::check()` and `VoicePlayout::check()`
contracts. Per-topic expression sequences must increase without a replay or gap.
Each inner `stamp.at_us` must equal its bus header's `at_us`: the pinned producer
passes the same `now_us` to both. A `finished` event must report resting/listening,
follow the heard line, final said marker and all published playout evidence, and
have no later same-turn live state, schedule or audio publication. Finished
heartbeats may repeat. A terminal heartbeat at or after the retained queue tail
is also required; the first terminal may precede a future-dated queue interval's
end. This conservative observation is not a measurement of acoustic completion.
See pinned [message checks](https://github.com/autonomous-ai/lampOS/blob/e448501aa1f4f426e023c7977011ab317f361da9/lampOS/crates/msgs/src/expression.rs#L377)
and [producer timing/publication](https://github.com/autonomous-ai/lampOS/blob/e448501aa1f4f426e023c7977011ab317f361da9/lampOS/crates/voice/src/expression_out.rs#L211).

Each raw topic preserves its own publisher boot and sequence. Different topics
can have different publisher IDs; they are not forced equal. Source, declaration,
encoding, complete PCM, audio/message sequence gaps, clock regressions, changed
publishers and truncated records are checked. `voice/state` and mic2 have no
request number; their joins use continuity and bounded clock windows. The mic2
stamps are publisher stamps, not independently measured ADC boundaries.

The mic2 waveform must match the known whole input. Mic2 is after the echo
canceller. Sound after the matched playout interval is reported as temporal room
sound only: it does not identify the sound's source or transcribe the reply.
Silence there leaves that proof unknown; it is not a zero-latency or silent-reply
success. The quiet-office requirement remains.

## Timing names and limits

PM's 03:01 decision removed the first-text requirement. The later A/B report must
keep these measurements separate, with eligible and missing counts per arm:

| Field | Actual boundary |
| --- | --- |
| `first_answer_audio_ms` | Line end to the provider's first answer audio handed to the coordinator; the main figure |
| Scheduled first-sample time from `voice/timing` | Absolute machine-monotonic prediction; a latency needs a separately proven input-end origin on that clock |
| `chat_first_ms` | Line end to the first successful round-one chat event, including non-text events |
| Mic2 sound presence | Clock-joined room sound after output evidence, with no acoustic-onset or word-identity claim |

`voice/playout` includes queue-derived intervals and intervals foretold up to
200 ms ahead. It is not raw output PCM or measured acoustic onset. First-text is
not reconstructed from first-event time. Absolute scheduled timestamps are never
percentiled as latencies. The same build/route does not prove equal downstream
queue or device delay in the two arms. This one-clip preflight reports raw fields
and unknowns, not p50/p90 from a one-turn sample.

Pinned source evidence and the PM decisions are on #9711 comments 7494272651,
7494208781 and 7494393091. Tests' boundary review is comment 7494407629.

## Bounds, checks and remaining work

Host upload and remote receipt each have a twenty-second cooperative deadline;
the host validates the allocation and staged receipts before waiting for ready.
The binary is sent as fixed-length raw stdin bytes plus a fixed terminator, not
as a large shell argument. A partial, wrong-sized, changed or timed-out upload
cannot reach recorder launch or clip playback. Binary writes stay inside the
private diagnostic directory; no product executable, service or configuration
is installed.

Remote subscription readiness targets ten seconds, checked after the readiness
predicate. A late successful predicate can pass; the host separately limits its
ready-frame wait to twenty seconds. Preliminary freshness rejects old stamps but
does not reject future wall stamps; it is not clock proof. The recorder requests
90 seconds and cumulative owned cleanup of 1/3/3 seconds plus a 0.2-second reap.
Each topic is capped at 16 MiB. The final manifest is sent first with a ten-second
write bound. File transfer then checks a 30-second budget between sends, each of
which has ten seconds; the final `done` send has another ten seconds. Thus the
last chunk and `done` can extend transfer to 50 seconds after the manifest.
These are cooperative I/O deadlines, not interruption of a stuck filesystem.
The host worker uses a 170-second deadline;
its outer owned-group supervisor stops it at 180 seconds, then has the cleared
10/3/3-second cleanup plus 0.2-second reap. Disconnect, stop, signal and audit
failure trigger cleanup. A missing remote cleanup receipt stays unverified.

An early allocation receipt now preserves the private remote location before
staging or recording. Staging failures retain a remote error receipt and leave
partial bytes non-executable. Once recorder launch is attempted, an error never
proves cleanup; the lifecycle result is still required. Connection failure before
the allocation is received can still leave location/cleanup unverified. The kit
does not automatically delete private recordings or the staged binary. PM keeps
them for review and decides their removal separately.

PM's first actual attempt stopped before recording/playback because the release
manifest's bus asset was not installed at `/opt/lampOS/bus/current/lamp-bus`.
[Retained failure and assignment](https://github.com/autonomous-ai/lampOS/pull/9711#issuecomment-7495673733).
That failed attempt is preserved; this staging replacement needs its own exact
read and a separately authorized new attempt. It does not establish publication.

Host tests use synthetic bus files and mocked service/transport dependencies.
Native process tests cover normal exit, owned descendants, disconnect, deadline,
audit failure and restored signal handlers. The exact archive retains the native
host gate and unchanged independent
terminal probes. The latter reproduce three false successes on the first archive;
the corrected audit rejects all three and retains the positive control. See the
sealed host logs: **199 native methods pass in 20.372 seconds** at nice 10;
all four unchanged terminal probes pass (the preceding staging revision). Offline plans, including local release
verification, take 131.666 ms on first use and 126.061–126.877 ms on repeats
(process start to parsed plan). These are host-only measurements, not remote
staging or reply latency.
New host checks cover release provenance, partial/changed/oversized input,
transfer deadlines/backpressure, exclusive staging, early recovery receipts and
refusal before any clip. The ARM64 asset is inspected and copied, never executed
on this Mac. The 04:49 run subsequently demonstrated staging, capture, transfer and owned
cleanup on the target. Reply publication and this replacement control remain
unverified. The replacement host gate passes **211 tests in 19.425 seconds**, plus all
four unchanged independent terminal probes in 0.179 seconds. These cover the
whole 0026 join, wrong/negated/unrelated/questioning replies, wrong input, changed
asset/manifest, calibration/play binding, waveform absence and cancellation.
The offline plan takes **91.034 ms first use, 89.878/89.322 ms repeated**, measured
from process start to parsed JSON, within the 200 ms host target. The expected
recording duration grows by 1.943 seconds for the longer unchanged clip; it
remains within the existing 90/170/180-second recorder/worker/supervisor budgets.
These are host-only checks, not live response latency. The archive identity is
posted in the exact-head READ ASK; they do not authorize a device run.

After Tests reads the kit, PM runs [OPERATOR.md](OPERATOR.md). The raw preflight
and independent review decide whether this source is adequate. The full agent
block integration must preserve the earlier metadata/provider ownership and
cancellation checks; this preflight does not replace or waive them. A new block
profile and helper v4 still need their own exact reads before the 9 December run.
No `bus_contract_observed` status is a ROW or goal PASS. The prior #9715/#9722
archives remain immutable. Python and audio remain local under Fourth's role;
only protocol and hash locks are committed. Lock paths are relative to the
executable archive root: committed docs map to `bus-preflight-protocol/` there.

[Tóm tắt tiếng Việt](README.vi.md)
