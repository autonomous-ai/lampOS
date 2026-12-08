# Direct-call receipts: actions/done

[#9145](https://github.com/autonomous-ai/lampOS/issues/9145) adds optional
observations of six direct socket boundaries. The command, its authorization
and its reply keep their existing meaning. `done` means that the server
accepted/answered the call successfully; it does not establish physical motion,
audible speech, completion of a delegated task or correctness of its result.
[Tiếng Việt](vi/actions-done_vi.md).

The first builder owns the dashboard bridge and its Executive → Actions view,
[separately from this source change](https://github.com/autonomous-ai/lampOS/issues/9145#issuecomment-7282279040).

## Boundaries and switch

`LAMP_ACTIONS_DONE=on` enables reporting. Every other value, including unset
and `ON`, leaves it off. No product unit is changed. The server creates one
reporter outside its command loop and shares it with its existing client
workers. Off creates no publisher, worker or queue and does no extra peer
lookup.

| Server | Boundary | What ends the measurement |
|---|---|---|
| `actions` | `lampos-actions/call.sock` | Final response write attempt |
| `body_mood` | `lampos-body/mood.sock` | Datagram intake decision, including arbitration |
| `body_gaze` | `lampos-body/gaze.sock` | Datagram intake decision, including caller check |
| `tasks` | `lampos-tasks/request.sock` | Final response write attempt, not delegated work completion |
| `say` | `lampos-say/say.sock` | Terminal response attempt; a `begun` notice is not another receipt |
| `control` | `lampos-control/control.sock` | Terminal WebSocket response attempt, including deferred replies |

Body datagrams have no direct reply. An accepted mood, gesture, move or gaze
can still be superseded or inhibited later by the existing motion guards.
Control's initial coverage is its authenticated run socket; its separate
network, agent, app and admin doors are outside these six boundaries. Other
Tasks routes (trusted Voice and app/update) and other direct servers remain
for a later step. Internal calls that bypass a socket
are not counted as socket calls.

## Public contract

[`ActionDone`](../crates/msgs/src/action_done.rs) declares `actions/done` as
`lamp_msgs/ActionDone`, version 1, JSON, `Kind::Event`. It has no retained value,
no promised frequency and at most 512 payload bytes. `action_done_topics()`
and `declaration_of()` find it; the original first-topic inventory is unchanged.

| Field | Meaning |
|---|---|
| `server` | One of the six fixed server codes above, also the bus header source |
| `caller` | Fixed part/class: `voice`, `skills`, `control`, `tasks`, `expression`, `eyes`, `cloud`, `actions`, `addons`, `policy`, `setup`, `body`, `root_helper`, `skill`, `computer`, `unknown` |
| `operation` | A fixed code in that server's v1 vocabulary; `unknown` for unrecognized input |
| `outcome` | `done`, `refused`, `failed` |
| `reason` | Absent for `done`; otherwise one fixed code below |
| `elapsed_us` | Monotonic microseconds from admission to the boundary above |
| `request_id` | Positive server-assigned count, scoped by the bus header's source and boot |

Reasons are `bad_request`, `unknown_operation`, `not_allowed`, `unavailable`,
`busy`, `expired`, `interrupted`, `conflict`, `limit`, `io`, `internal`,
`uncertain`. Mapping is deliberately coarse: error messages never go on this
topic. A write failure is not proof that a mutation did not happen.

`not_allowed` requires a fixed authorization or policy-denial code. Tasks'
`storage` failure becomes `failed/uncertain`, because persistence may already
have changed. Control's coarse `refused`, Say's coarse refusal (which also
covers owner-channel and I/O failures), and unclassified refusal codes use
`refused/uncertain`; private error text is never interpreted to guess a cause.
Failure to write the final reply takes precedence and remains `failed/io`.

```json
{"server":"actions","caller":"voice","operation":"volume_to","outcome":"done","elapsed_us":410,"request_id":1}
```

No arguments, returned content, prompts, speech, images, person identifiers,
skill names, computer labels, caller-provided source strings or arbitrary
request IDs are copied. The server-assigned ID does not change a private
protocol that has no ID or has arbitrary string IDs. Completion order can
differ from ID order across concurrent calls. Keep `(source, boot, request_id)`
together; it is not a global action ID.

`lamp-voice-eval export` counts omitted `actions/done` messages by that fixed
topic in `left-out.json`. It exports none of their payload fields and creates
no receipt replay, even if a recording includes extra fields.

The canonical finite operation vocabulary is `ActionServer::operation`.
For Tasks it includes `remote_default`, `remote_default_clear` and `stop`
(a person's stop of a running agent task, #8995): recognized request codes
that the owner refuses on the public `request.sock` route with `untrusted`,
observed as `refused/not_allowed` after the final reply attempt.
These fixed names add no request content or privilege; trusted Voice,
app and update routes still emit no receipts. A failed final write still
takes precedence as `failed/io`. An older qualification auditor may safely
reject these newly recognized names as invalid; use the auditor built from
the reviewed head when qualifying it, without relaxing validation.
`ActionDone::check` rejects unknown server/operation pairs and inconsistent
outcome/reason pairs. `from_message` also checks type, topic, kind, encoding,
size and source agreement. New enum values are not guessed. Runtime readers
ignore extra fields for additive compatibility; the qualification auditor
below rejects them so an unexpected content field cannot pass its check.

The caller label adds no authority. Existing kernel peer evidence is mapped
only to known unit names. Stream peers are read by syscall; the reporting
worker resolves their unit after the reply. A peer that exits before lookup
may be `unknown`, and this diagnostic lookup is not authentication. Body uses
only credentials already gathered by its caller-caps path; with that path off
its caller is `unknown`, without adding filesystem work to the servo loop.
Control uses `skill` for an authenticated run, never the skill's own name.

## Queue, failure and timing

[`Reporter`](../crates/ipc/src/actions_done.rs) has one queue of **64** receipts
and one worker per enabled socket boundary. Completion only attempts
`try_send`; serialization, discovery, unit resolution and bus I/O run on the
worker. A stalled/full/disconnected publisher loses an observation and updates
a counter; it cannot fail or delay the command's reply. No per-call publisher
worker, retry queue or separate pending-call map is added. Control's ticket
travels in its existing outbox, which remains unbounded; the 64-entry limit
applies to completed receipts awaiting publication. Dropping the reporter does not
join its worker. One non-cloneable ticket submits once; an unfinished ticket
reports `failed/interrupted`, not success.

Events are best effort, not a durable transaction journal. A process kill,
queue overflow, unavailable bus or slow subscriber can lose receipts. Publisher
loss diagnostics are fixed words and counts only. An empty stream does not
mean no commands happened; gaps do not justify a fabricated result.

The host completion-enqueue target is **p99 below 100 µs**. The explicit timing
test covers first/repeated completion with a saturated publisher queue. This
is not end-to-end command, acoustic, motor or lamp-board latency. The first
builder measures board CPU and reads the actual event stream before approval.

## Holder's one-hour check and CPU record

This procedure qualifies the v1 receipt shape on its pinned artifact. It does
not qualify the v2 observation/coverage extension described below.

These commands are for the first builder on lamp-dbda after staging the exact
reviewed head and enabling the switch in the five owning processes. This
builder performs no lamp install, restart, SSH or device action. Keep the
candidate head, binary hashes, build, switch state and the workload in the
local README; keep raw files and SHA-256s locally, never publish private data.

Build the read-only audit on the Linux ARM64 build machine from the same head:

```sh
cd lampOS
cargo build --locked --release -p lamp-msgs --example action_receipts
sha256sum target/release/examples/action_receipts
```

The holder copies that executable with the candidate kit. It only subscribes;
it sends no command and prints no payload, unknown value or parser error text.
Once the approved candidate is running, use a new private evidence directory:

```sh
(
umask 077
evidence=$(mktemp -d /tmp/actions-done-9145.XXXXXX) || exit 2
command -v pidstat > /dev/null || { printf 'cpu_unmeasured=pidstat_missing\n' > "$evidence/status.txt"; exit 2; }
systemctl show -p Id -p MainPID lamp-actions lamp-body lamp-tasks lamp-voice lamp-control > "$evidence/pids-before.txt"
pids=$(sed -n 's/^MainPID=//p' "$evidence/pids-before.txt" | awk '$1 > 0' | paste -sd, -)
test "$(printf '%s\n' "$pids" | awk -F, '{print NF}')" = 5 || { printf 'coverage_incomplete=service_missing\n' > "$evidence/status.txt"; exit 2; }
lamp-bus info actions/done > "$evidence/topic-before.txt"
lamp-bus drops actions/done > "$evidence/drops-before.txt"
pidstat -u -t -p "$pids" 1 3600 > "$evidence/cpu.txt" &
cpu_job=$!
/path/to/reviewed/action_receipts --seconds 3600 > "$evidence/audit.json"
audit_status=$?
wait "$cpu_job"
cpu_status=$?
lamp-bus drops actions/done > "$evidence/drops-after.txt"
systemctl show -p Id -p MainPID lamp-actions lamp-body lamp-tasks lamp-voice lamp-control > "$evidence/pids-after.txt"
printf 'audit_exit=%s cpu_exit=%s\n' "$audit_status" "$cpu_status" > "$evidence/status.txt"
sha256sum "$evidence"/*.txt "$evidence/audit.json" > "$evidence/SHA256SUMS"
printf 'Evidence: %s\n' "$evidence"
)
```

Do not use `set -e`: both statuses and the final records must be retained even
if the audit fails. `pidstat` is from sysstat; if absent, record CPU as unmeasured
and obtain the holder's approved measurement tool, without silently installing
anything. Compare the before/after service PID records; a restart invalidates the CPU
comparison. The audit uses bounded counters and a bus subscriber, with no
stored payload history. It also records malformed, wrong-type, expired and
repeated traffic discarded by that subscriber. Its exit is 0 only with all
six boundaries observed, zero invalid events, zero discarded traffic and zero
observed bus sequence gaps; 1 means those
conditions were not met, and 2 means the audit could not run. It does not
establish that every command had a receipt or that physical actions succeeded.

Each receive uses the same absolute monotonic deadline through
`Subscriber::recv_with_deadline`. Rejected traffic cannot keep its drain
running past that deadline. Unexamined datagrams are left queued or held for
a later receive and are not counted; accounting already started is completed.
The deadline does not preempt a system call or a scheduling delay, so the
reported elapsed time can exceed the requested duration. Ordinary `recv`
callers retain their existing behavior, including zero-timeout draining.

For the whole hour, include ordinary activity covering all six sockets and
success/refusal cases without forcing new actuator behavior merely to fill a
count. Preserve any missing coverage as a gap. Read the interval's fixed
`actions/done:` loss diagnostics and compare bus drop counters; any increased
loss holds complete-coverage claims even if the auditor's observed events are
valid. Retain only synthetic test content if a separate raw capture is needed.

Report CPU as `% of one core`: sum the `actions-done` worker threads in
pidstat, and show the owning processes' totals separately. Worker CPU includes
publication and deferred unit lookup; it excludes the server's enqueue cost.
For total overhead, compare switch-off and switch-on intervals with the same
workload and duration, record both, and state the difference. Do not call an
unmatched process-CPU difference instrumentation overhead. Attach counts,
coverage, invalid/lost events, mean/peak CPU and any restarts to the EVAL;
no lamp measurements are claimed by host tests.


## V2 owner observations and coverage

The default-off v2 slice is stacked on the v1 work in #9168. V1 command
receipts keep their exact shape and meaning. A second, explicitly tagged
record on `actions/done` reports an observation made by the component that
owns the effect. It does not invent a socket call for a physical input,
automatic volume cap or startup restoration. The topic declaration remains
`lamp_msgs/ActionDone` v1 so old/new publishers can coexist. The `record`/`v2`
shape is read by `ActionDoneV2`; the original `ActionDone` reader refuses this
new shape safely, while new readers still accept old command receipts.
The 512-byte payload bound and no-latch Event semantics stay unchanged.

```json
{"record":"observation","server":"actions","v2":{"observation_seq":7,"observed_us":123456789,"origin":"automatic","effect_kind":"volume","effect_result":"no_change","volume_direction":"unchanged","speaker_mute":"unchanged","speech_context":"unknown","stop_phase":"unknown"}}
```

The schema is [action_evidence.rs](../crates/msgs/src/action_evidence.rs).
Only fixed enums, bounded numbers and publisher identity are carried; no raw
volume, command arguments, words, names, client identifiers or error text.
Unknown additive fields are ignored and never reserialized by the typed
reader; a successful decode does not certify an arbitrary peer's raw packet.
Source labels are agreement checks, not authentication.

| Evidence | Contract |
|---|---|
| `observation_seq` | Positive sequence allocated before the lossy queue, scoped to the observation header's `(source, boot)`; separate from v1 request counts and bus publication sequence |
| `observed_us` | Owner observation time, also the event header's `at_us`; both observation and coverage publishers stamp the shared host monotonic `clock` identity |
| `origin` | `physical`, `voice`, `app`, `skill`, `computer`, `automatic`, `unknown`; a fixed path label, not person identification |
| `effect_kind` | `volume`, `microphone_mute`, `microphone_unmute`, `privacy_close`, `privacy_open`, `tap`, `playback_tap`, `touch`, `button_stop`, `strip_slide`, `stop` |
| `effect_result` | `applied`, `no_change`, `unknown`; independent of a command receipt's outcome |
| `volume_direction` | `up`, `down`, `unchanged`, `unknown`, from fresh raw mixer readings, never requested direction or displayed percentage |
| `speaker_mute` | `muted`, `unmuted`, `unchanged`, `unknown`, from raw zero/nonzero transitions |
| `speech_context` | `speaking`, `ended_within_30s`, `outside_window`, `unknown`; only Voice can assert known playback context |
| `stop_phase` | `recognized`, `cancellation_accepted`, `output_stopped`, `unknown`; accepting cancellation does not prove output stopped or acoustic silence |

### Owners and deduplication

- **Actions** alone reports `volume`, including no-ops and automatic changes.
  Control's forwarded `volume` call still has its own v1 command receipt, but
  never another mixer-effect record. Count the Actions observation once; do
  not deduplicate legitimate calls by private IDs, matching text or proximity.
- **Controls** reports accepted physical input recognition: button gestures,
  head Touch/Tap, strip gestures and privacy-slide transitions, in separately
  declared capability scopes. A heartbeat, retained replay, first privacy
  sample or recovery sample is not another physical movement. `button_stop`
  is recognition, not Voice cancellation or microphone permission.
- **Voice** owns `stop` and the distinct `playback_tap` context record, plus
  any supported microphone-mute observations. The physical `tap` and a Voice
  `playback_tap` are different stages, never two physical taps to add together.
  A head Touch followed by Tap must not create two accepted cancellations.
  This slice emits physical stop and head-tap observations only. Spoken
  stops, Control-socket stops, microphone-mute paths and muted waits are not
  covered. The schema vocabulary is broader than the implemented emitters.

Voice marks `speaking` only after validated speaker acceptance of PCM, not
acoustic onset. `ended_within_30s` includes exactly 30,000,000 microseconds
after an observed drained speech segment. Final reply retirement does not
move that segment's end; a later accepted segment starts speaking again.
Startup, missing or inconsistent receipts, clock faults and invalidated
playback remain unknown. Last-words cuts (including the button-sleep line)
and required-face cuts (the bound face is absent or its flow is fenced)
invalidate context immediately, before fallible cancellation or authority
publication: taps and stop acceptance after the cut are `unknown` even before
a discard, reset or cue receipt arrives. The last-words path also covers a
retained drained segment when no reply remains. Recognition recorded before
the cut keeps its pre-cut context, as does ordinary physical cancellation
without a prior cut. Invalidation poisons the supervised cycle: later receipts
or elapsed time cannot restore known
context. A new supervised cycle restarts unknown and needs fresh validated
PCM evidence. Physical cancellation reports
`cancellation_accepted`, never proof of acoustic cessation. Voice declares
`playback_stop` and `speech_context` capabilities but keeps
`source_known=false`: even a clean sequence closure cannot qualify a complete
Voice interval. These observations support positive counts only; missing
events cannot establish that no stop or tap occurred.

Mixer evidence survives a later reply failure: a failed command does not
prove no mutation. Absolute setters and startup restoration need a fresh
baseline when no existing read provides it. Only with reporting on, the
production diagnostic `amixer` baseline probe uses a **20 ms timeout**;
process startup, scheduling and reap can add time. A failed probe yields
unknown evidence and does not fail or retry the original command. Relative
changes reuse existing reads. A cap can make an “up” request actually lower
raw volume; the observation reports what the owner read. Stale caches and
permission-filtered values cannot substitute for the before/after pair.
No extra probe occurs with the switch off. The optional startup probe adds
at most its configured 20 ms wait to the existing five-second restoration
envelope (5.02 seconds total), plus process startup, scheduling and reap.
Board cost remains unmeasured.

### Closing coverage without inventing exposure

`actions/coverage` is optional `lamp_msgs/ActionCoverage` v1, JSON Event,
no latch, at most **768 bytes**. Its payload `version=2` describes this
observation contract. Each owner reporter has one **64-entry** queue and one
worker for observation and coverage publication; no bus/filesystem I/O is
added to the caller. The worker attempts a checkpoint about once a second,
and after draining on orderly reporter drop. It never waits in the caller.

A checkpoint contains fixed `server` and `capabilities`, the observation
`producer_boot` (not the coverage header's own boot), `start_us`, `end_us`,
`terminal_sequence`, cumulative `published`, `queue_dropped`,
`publish_failed`, `rejected`, `coverage_failed`, `source_known` and
`unknown_intervals`. Capability codes are `volume`, `button_gestures`,
`head_gestures`, `strip_gestures`, `privacy_slide`, `playback_stop`,
`speech_context`, `microphone_mute`; only the owning server can declare them.

A closed prefix requires:

```
terminal_sequence = published + queue_dropped + publish_failed + rejected
```

Open tickets and undrained queue items prevent that equality and therefore
prevent a false closing watermark. An abandoned ticket counts as rejected.
A later quiet checkpoint closes the tail after the last received event.
Publication failure, queue loss, rejected observations and source-observation
loss are separate counters. Source knowledge starts false; losing a known
source increments `unknown_intervals`, even if it recovers before publication.
Knowledge and the monotone loss generation share one atomic word; closure
reads that same word on both sides of `end_us` and rejects any change. A
loss paused across the end timestamp, or loss followed by recovery before
the recheck, therefore cannot publish an earlier lossless known prefix.
Source updates make at most **8 compare/exchange attempts**, with no locks,
I/O or waiting for the worker. Contention beyond that budget or reaching
the reserved loss generation **2^63 - 1** permanently disables closures for
that reporter; recovery, including an already pending update, cannot clear
it. Other counter exhaustion also prevents further closures, rather than
wrapping identities. Observation reporting continues with its existing bounds.

A collector needs compatible producer capabilities, clock/epoch continuity,
its own receipt/deduplication history, and a closing checkpoint that covers
the interval's tail. It compares cumulative counter deltas between anchors.
Late subscription, gaps or rejected transport, missing closure, restart,
unsupported capability, source loss or invalid clocks keep the affected
interval unknown. A healthy topic alone proves none of this. These are local
identifiers; exports omit them. Coverage concerns observations through the
named owner paths, not out-of-band actuator changes or unrecognized inputs.

This slice provides **coverage, not an eligible exposure denominator**.
Neither source uptime, command latency nor `end_us - start_us` is exposure.
Consumers must keep `durationSeconds: null` and rate rows unknown until an
independent eligible interval/count is supplied by its owner. Missing v2
records mean unknown, never false or zero. There is no reward or training.

The host reporting-path target remains p99 below **100 microseconds** for
bounded bookkeeping and enqueue. The optional mixer probe is a separate
latency boundary; no acoustic, motor, board CPU or end-to-end latency result
is established by host tests. The v1 `action_receipts` audit below intentionally
refuses v2 observation records; it cannot qualify this extension. Tests'
#9184 consumer owns the counts-only integration and interval qualification.

Both `actions/done` and `actions/coverage` are counted as omitted topics by
`lamp-voice-eval export`; no payload, observation ID, coverage identity,
extra field or replay artifact is exported. Generic raw bus recording is a
separate local opt-in and retains raw packets.
