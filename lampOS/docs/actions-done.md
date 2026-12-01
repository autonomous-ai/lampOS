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
For Tasks it includes `remote_default` and `remote_default_clear`: recognized
request codes that the owner refuses on the public `request.sock` route with
`untrusted`, observed as `refused/not_allowed` after the final reply attempt.
These two fixed names add no request content or privilege; trusted Voice,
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
