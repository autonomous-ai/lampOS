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
one existing calibration clip: “Hey Lamp, say blue paper kite.” The recorder runs
in its own process group, in a fresh private `/var/tmp/fourth-bus-preflight-*`
directory. Original files stay there. After the recorder is stopped and its owned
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
binary must match that release's SHA-256, and the existing Voice environment must
already enable `LAMP_BUS`, `LAMP_BUS_AUDIO` and `LAMP_EXPRESSION_OUT`. Missing
publication refuses; the helper enables nothing. Runtime identity, environment
and command-line hashes, kernel boot, clock probes and Mac playback settings are
retained and checked for endpoint continuity. Endpoint checks do not prove no
transient state change occurred between them.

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

Remote subscription readiness has a ten-second limit. The recorder has a
90-second limit and cumulative owned cleanup of 1/3/3 seconds plus a 0.2-second
reap. Each topic is capped at 16 MiB. Final transfer has a 30-second budget and a
ten-second non-draining-write bound. The host worker uses a 170-second deadline;
its outer owned-group supervisor stops it at 180 seconds, then has the cleared
10/3/3-second cleanup plus 0.2-second reap. Disconnect, stop, signal and audit
failure trigger cleanup. A missing remote cleanup receipt stays unverified.

Host tests use synthetic bus files and mocked service/transport dependencies.
Native process tests cover normal exit, owned descendants, disconnect, deadline,
audit failure and restored signal handlers. The full inherited gate and new gates pass **178 methods in 18.951 seconds**
at nice 10. The exact archive retains that host evidence. Device bus availability,
actual request/reply publication and target-Linux cleanup remain unverified.

After Tests reads the kit, PM runs [OPERATOR.md](OPERATOR.md). The raw preflight
and independent review decide whether this source is adequate. The full agent
block integration must preserve the earlier metadata/provider ownership and
cancellation checks; this preflight does not replace or waive them. A new block
profile and helper v4 still need their own exact reads before the 9 December run.
No `bus_contract_observed` status is a ROW or goal PASS. The prior #9715/#9722
archives remain immutable. Python and audio remain local under Fourth's role;
only protocol and hash locks are committed.

[Tóm tắt tiếng Việt](README.vi.md)
