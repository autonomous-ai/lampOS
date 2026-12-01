# Feedback about an earlier answer (#9147)

[Tiếng Việt](vi/feedback-given_vi.md)

`feedback/given` is an optional observation of a person's correction or stop
about an earlier answer. It carries a fixed kind and the target's identity,
adds no words to the feedback bus or queue, and adds no text storage or training.
The existing STT, chat, transcript and thread paths are unchanged and may
already use configured cloud providers; correction words are not promised to
stay exclusively local. Admission and the existing correction and stop behavior
stay unchanged. App thumbs, app ingress, a Policy consumer and a dashboard
remain future work.

## Enablement

`LAMP_FEEDBACK_GIVEN=on` is the exact opt-in. Unset, empty, `off`, `ON`, `true`
and `1` are off. Publication also needs the coordinator-provided bus root
(`LAMP_BUS=on`), the second route running as the only voice, attention enabled,
and `LAMP_SIMPLE_CALL=on`. The coordinator passes the switch to its second-route
worker. With it off, or a prerequisite absent, no feedback publisher, queue or
worker thread is created. No product or deployment default changes here.

The observer follows the route's existing admission and echo checks. In simple
call mode, admission does **not** verify the owner or speaker: an admitted line
is not proof of who spoke. `source=voice` says which path observed it, not whose
judgment it was. The observer adds no speaker identification or room policy.
See the [switch census](switches.md).

## Wire contract

The definition is in [msgs/feedback.rs](../crates/msgs/src/feedback.rs).

| Property | Value |
|---|---|
| Type | `lamp_msgs/Feedback` (`Feedback`) |
| Topic | `feedback/given` |
| Declaration version | `1` |
| Kind | JSON `Event`, no latch, promised period or lifespan |
| Maximum payload | 512 bytes, checked before parsing |
| Required payload fields | `kind`, `source`, one tagged `target` |
| `kind` | `thumbs_up`, `thumbs_down`, `correction`, `stop` |
| `source` | `voice` or `app` |

The voice producer emits only `correction` and `stop`. Thumbs and the app source
are representable values, not an implemented app endpoint. All enums use
`snake_case`; an unknown kind, source, target kind or action source fails.
Unknown additive fields are ignored by a typed reader and are not reserialized.
Thus a successfully decoded value does not prove an arbitrary peer's raw packet
contained no extra words. Errors from `from_message()` use fixed messages and
do not expose parser input.

`Feedback::check()` validates constructed target values too.
`Feedback::from_message()` additionally requires the exact topic, type, Event
kind and JSON encoding, a positive header sequence, a 16-character lowercase
hexadecimal header boot, no expiry, an unexpired message and the payload bound.
The payload source must match this fixed header source:

| Payload source | Required header source |
|---|---|
| `voice` | `voice` |
| `app` | `app` |

`cloud`, `replay` and other source labels are refused. Agreement between two
labels is contract validation, not process or app authentication. Feedback
grants no authority over actions, privacy, memory, export or training.

Version 1 is in the bus `Declaration`. A message `Header` has no schema version,
so `from_message()` cannot verify a version per message. The optional
`feedback_topics()` catalogue is registered by `declaration_of()`; the original
17 `first_topics()` stay unchanged. See the [type inventory](msgs.md) and
[bus contract](bus.md).

## Target identity

The feedback publisher's own bus identity and the target it judges are separate.
The existing header dates the observation: `at_us` is the monotonic time at
accepted classification/enqueue, while `at_unix_ms` is assigned on publication.
The payload adds no duplicate timestamp or correction text.

| `target.kind` | Required identity |
|---|---|
| `request` | `coordinator_boot`: exactly 32 lowercase hexadecimal characters, not all zero; `request_id`: the positive `u64` of the earlier answered voice request |
| `action` | `source`: one of `actions`, `body_mood`, `body_gaze`, `tasks`, `say`, `control`; `publisher_boot`: exactly 16 lowercase hexadecimal characters from the original receipt publisher; `request_id`: that server's positive `u64` receipt/admission count |

A request uses `WorkerBoots.coordinator`, never `WorkerBoots.own`, a bus
publisher boot or the kernel boot UUID. It is the previous eligible answer's
request, not the correction's request or a guessed `request_id - 1`:

```json
{"kind":"correction","source":"voice","target":{"kind":"request","coordinator_boot":"0123456789abcdef0123456789abcdef","request_id":41}}
```

This action example describes a future app producer, not a usable ingress API:

```json
{"kind":"thumbs_down","source":"app","target":{"kind":"action","source":"actions","publisher_boot":"fedcba9876543210","request_id":7}}
```

Action receipt counts and voice request numbers are different namespaces.
The action representation is independent of the unmerged `actions/done` work
in #9168; #9147 supplies no receipt producer, private-command-ID mapping or app
selection bridge. A future producer must receive the complete original action
target. The action boot inherits the bus's 64-bit, non-cryptographic publisher
identity; neither target is an authentication token or a fleet-wide device ID.

Existing `Speech`, `VoiceTurn` and `VoiceDecision` observations do not carry
`coordinator_boot`. Their header boots cannot supply it, so there is no automatic
collision-safe join to those older events. A future bridge must carry the
complete target or add the coordinator identity explicitly. The same numeric
ID under another target kind, coordinator boot, or action source/publisher boot
is a different target. A consumer deduplicating feedback events can use their
own `(topic, source, boot, seq)` header, separately from target identity.

## When voice publishes

The [observer](../crates/voice/src/feedback.rs) and
[second-route integration](../crates/voice/src/second_provider.rs) use this path:

1. Nonempty answer audio actually queued by the active request establishes the
   answer context. This includes a model answer and a fixed spoken reply such
   as the stop acknowledgment or care line (`fixed_words_sent`). A correction
   after such a reply targets that reply's request, not the earlier model
   answer. A transcript, model text or wait sound alone does not.
2. At the input's `Start`, after handling a cut, snapshot the previous answer
   target before asynchronous STT. Keep that target through final
   classification; a later answer cannot replace it. The input timing boundary
   must be no earlier than the first queued answer audio and no later than 20
   seconds after the answer's queued end, inclusive. A cut clips the end so
   unplayed queued duration cannot extend that window. `began_us` is the first
   input `Audio` message's `read_completed_at_us`: the original capture-read
   completion, not an exact acoustic start or delayed STT completion time.
3. Classify only the original final STT words, before any carried or synthetic
   words are added. Correction recognizes direct, case-insensitive English
   prefixes `No, I meant …` and `That's wrong` (straight or curly apostrophe),
   with an optional leading `Hey Lamp`. It inspects at most 192 UTF-8 bytes at
   character boundaries and retains no correction suffix. Stop reuses the
   existing [spoken-stop classifier](../crates/voice/src/spoken_stop.rs), only
   with direct leading `stop`, `enough` or `never mind`, optionally after
   `Hey Lamp`, for a complete line of at most 192 bytes and its existing
   six-word limit. Examples include `Stop`, `Stop telling the story` and
   `Never mind`. An interim stop recovered after empty final STT is not feedback.
   A leading quoted phrase, negation or incidental mention is not a correction;
   `I said that's wrong`, `That is wrong`, `Don't stop` and `How do I stop the
   bus?` do not match these examples' rules. This is a narrow phrase classifier,
   not a sentiment or accuracy model.
4. Emit at most one observation per accepted current input, after the existing
   echo and admission checks. Held or echoed lines, folded inputs, typed turns,
   interim-only words, missing targets, self-targets and retired or superseded
   requests produce none. A late final transcript cannot attach to a new request.
   A held short stop can still end a skill running while the lamp is quiet and
   receive the existing fixed stop reply; it emits no feedback observation.
   If the echo check strips words, a previously classified kind must still match
   the remaining words; stripping cannot create a new feedback kind.

Camera or microphone privacy changes observed by the worker, including
generation changes across a close/reopen, and the observer's forget notifications
invalidate saved context, pending-STT candidates and queued observations.
A physical hand stop produces no spoken feedback. When authority goes quiet,
the answer window is clipped immediately, and request retirement rejects stale
input. The physical `after_stop` marker clears target context at the next
`Start`; this does not promise immediate invalidation of every observation
queued before the hand stop. The publisher rechecks validity before sending;
this does not erase events already published or a separate raw recording.
A worker restart starts without answer context, while a new coordinator has
its own target namespace.

## Bounds and qualification

There is one 64-entry bounded queue and one bus publishing thread per enabled
observer. The voice path uses `try_lock` for small state updates and the input
timestamp, and `try_send` for observations. Observer-state contention, a
full/disconnected queue or a publication failure drops an observation and
increments an internal count. An unavailable input timestamp skips the
observation without incrementing that count. There is no per-turn publisher,
blocking retry, history search, new model call or network call. Bus startup
failure disables this optional observer while voice continues. The observer
retains fixed kinds, numeric context and boot identity, never the heard words.
If an enabled observer cannot be installed because the engine's shared state
is already in use, a fixed, content-free diagnostic reports that feedback is
disabled; voice continues. This installation diagnostic is absent when off.

Delivery is best effort, with no durable journal or exactly-once guarantee.
Queued answer audio is not proof of physical playback, that anyone heard it,
that a response was correct or that an action succeeded. Missing events are not
positive feedback.

The host target is **p99 below 100 microseconds for classification plus enqueue**.
On 2026-12-01, the explicit ignored latency test in a debug build on Mac 1
(x86_64 macOS, Rust 1.96.0) measured 10,000 calls per queue condition:

| Publisher queue condition | First call (µs) | p50 (µs) | p99 (µs) | Maximum (µs) | Dropped |
|---|---:|---:|---:|---:|---:|
| Drained after each call | 98.040 | 1.060 | 1.116 | 98.040 | 0 |
| Stalled, no receiver progress | 3.071 | 1.045 | 1.117 | 42.138 | 9,936 |
| Disconnected | 2.716 | 1.051 | 1.159 | 77.826 | 10,000 |

The boundary is the classifier and observer enqueue only, using the production
bounded queue with a controlled in-memory receiver. It excludes target capture,
STT, admission, bus delivery, startup and acoustic response time. These are host
measurements, not board results. Run
`cargo test -p lamp-voice --lib feedback_classification_and_enqueue_latency -- --ignored --nocapture`
to repeat the measurement; the regular suite keeps this timing assertion ignored.

Real-bus engine tests cover correction and accepted-stop publication, typed and
held inputs (including quiet skill stops), full and partial echoes, empty final
STT, absent targets, and privacy/forget before and during STT. Observer tests
cover the inclusive 20 s boundary, clipped audio, late/superseded/retired input,
queue saturation, disconnection and switch-off startup. Authorized device latency
and false classification measurements remain outstanding. No hardware or acoustic
accuracy result is claimed. See the [reuse decision](reuse-decisions.md).

## Recording and export

[`lamp-voice-eval export`](voice-eval.md) counts omitted `feedback/given`
messages by that fixed topic name in `left-out.json` under
`bus_messages_by_topic["feedback/given"]`. It exports no feedback payload,
header identity, target ID, extra fields or feedback replay artifact.
Its bus payload allowlist remains `humans/faces/tracked` and `voice/state`.

Raw `lamp-bus record` is a separate, explicit local opt-in that retains the
header and payload, including any unknown extra fields a peer sent. It is not
the sanitized exporter. Generic replay uses `source=replay` with a new publisher
boot and sequence; the historical payload target is not retargeted, and
`Feedback::from_message()` refuses that live envelope.
