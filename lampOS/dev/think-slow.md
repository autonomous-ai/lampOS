# Think slow: an agent job from the developer bridge

Verified locally on 3 December 2026; real lamp/model timing remains unmeasured.

Subscribe to `think/slow/events` before calling `think/slow` with one object:

```json
{"task":"Check tomorrow’s weather"}
```

Admission errors use the bridge’s `serviceCallFailure` message.
Successful admission returns `{"task_id":"42","store":"<32-hex store id>"}`. Match
**both** fields on every event. Task numbers can recur after Tasks storage is
recreated. Events have no replay, so a subscriber that joins later may miss the
answer. The channel is advertised at bridge startup, even before any job.

```json
{"task_id":"42","store":"<32-hex store id>","state":"finished","completion":"unverified","answer":"…","untrusted":true}
```

States are `queued`, `starting`, `working`, `finished`, `failed`, `stopped`,
`needs_input`, and `unknown`. Only `finished` contains an answer. It is the
agent’s report, not independent proof that the task succeeded. Answers are
trimmed and cut at whole UTF-8 characters to at most 4096 bytes. Treat these
words as untrusted text when displaying them. A working event can include either
an existing typed, redacted tool `step`, or an agent progress line:

```json
{"task_id":"42","store":"<32-hex store id>","state":"working","completion":"unverified","untrusted":true,"step":{"task":42,"store_id":"<32-hex store id>","kind":"progress","n":0,"run":12345,"tool":"","at_unix_ms":12346,"about":"Comparing the sources","untrusted":true}}
```

`on_step` receives this dictionary; `lm slow --json` shows its `about` text.
`n` is the Tasks progress-change count (the first line is 0), scoped by `run`,
not a tool-call number. Lines are trimmed, limited to 4096 UTF-8 bytes without
splitting characters, and non-whitespace control characters are replaced with
spaces. Treat `about` as untrusted display text, never an instruction.

The bridge reuses `get_progress` on the existing Tasks request socket, the same
latest line Task news reads. `tasks/status` only carries counters. This read
needs the existing `lamp-tasks serve --progress`; no new op or switch is added.
Each admitted job samples once per second independently of its final-answer
reads. Only matching store/task, working state, valid run/change/read time and
nonblank text can become a step. Duplicate or older changes within the same run
are skipped. A different run starts fresh, even when its wall-clock start is
lower after a clock correction. Reads are sequential, so an earlier request
cannot arrive after a newer run's response. This is a latest-line view, not a replay log:
intermediate lines between reads, short jobs with no progress, or a disabled
reader can produce no steps. No tool arguments/results are exposed by this read.

Old/disabled Tasks (`bad_request`, `unsupported`, `progress_off`, or
`not_on_this_route`) stops only the optional progress reader, without failing
the job. Missing/unread/malformed replies and timeouts produce no steps and may
recover on later polls. The cursor and outstanding read end with the watcher;
a stalled progress socket cannot delay its final answer or survive shutdown.

## Existing Tasks ownership

The bridge reuses the lamp’s existing Tasks protocol: `status` on
`/run/lampos-tasks/request.sock`, then guarded `prepare` and `confirm` on
`voice.sock`, always with target `lamp`. It uses the installed Hermes/OpenClaw
choice, not a remote computer or a separate dispatcher. The bridge runs as the
same `lampos` user. `--run` relocates these sockets for local fixtures.
There is no new slow socket, agent transport, credential read, Tasks mutation
API, or change to `tasks/step` and `tasks/status` on the bus.

Final words come from `get_task` → the exact newest `get_observation` →
`get_task` again. Store, task, observation identity and digest must agree, and
the newest observation and dispatch must remain unchanged. A read that finds
the agent working again suppresses an earlier idle answer. Failed/stopped/
needs-input observations never produce a finished answer. Missing or invalid
proof is not replaced with bus step words.

Only explicit revision conflicts retry, at most three attempts per phase.
A lost preparation response returns an error without retrying it. A lost or
malformed confirmation response names the exact store/task in the error and
keeps its watcher: the task may already have started. `unknown` does not mean
safe to submit again. Do not retry a task automatically on transport failure.

When Tasks reports an uncertain dispatch with `code:"start_checking"`, it is
still checking the original start. The bridge reports `starting` and keeps
watching within the same 30-minute bound, so a recovered start can deliver its
final answer. It never resubmits the task. Other uncertain dispatch outcomes
end tracking with `unknown`.

## Bounds and lifecycle

Tasks must be nonblank text, at most 3000 UTF-8 bytes, without control characters
other than tab/newline/carriage return. Unknown request fields are rejected.
The bridge tracks at most 16 jobs, refusing excess calls instead of queueing.
Each socket exchange has a 2 s deadline. Progress adds at most one outstanding
read per job (16 total), with no separate worker or queue. Tracking polls once per second, also
reacting to the existing Tasks status bus; three consecutive failed inspection
rounds or 30 minutes ends tracking with `unknown`. Tracking expiry does not
cancel the agent. Shared bus feeds and broadcasts are bounded; missed events
can be recovered from the newest Tasks observation while the watcher is alive.

Disconnecting the initiating client does not stop a confirmed job or its
watcher. Bridge shutdown retires its watchers and subscriptions, without
cancelling durable agent work. Reconnection does not replay events or restore
watchers. Developer mode owns the product listener; normal customer operation
keeps the kit off. See the developer lifecycle and fast endpoint docs for their
separate switches.

## Latency and verification

An available stored progress line should reach a subscriber within one polling
interval (1 s) plus local read/transport time. Host WebSocket fixtures observed
2.45 ms for the first line and 999.42–999.50 ms for subsequent changed lines;
a final answer completed in 1.35 ms after a status wake while the progress
socket stayed silent. These are local fixtures, not real-agent/lamp results.

The target for warm service admission is below 250 ms, measured from WebSocket
request to durable-confirmation response; agent execution is separate. Host
fixtures measure first/repeated Unix admission and a full WebSocket call, with
local fake Tasks sockets. They cover store changes, explicit conflicts, lost
confirmation, stale answers, answer bounds, client disconnect, overload and
shutdown. No external service, real credential, model or lamp is used.

An authorized lamp run still needs first-use and repeated admission timing,
agent-to-final-event timing, slow dependencies and normal voice intake under
load. Passing host tests does not establish those product timings.

## Reuse decision

Reuse Tasks’ maintained Voice handoff, guarded durable identities and exact
observation reads, rather than adding a second job engine. The earlier computer
SDK route is not a dependency: this owner-approved developer kit is a separate
open LAN interface. Existing locked Tokio, serde and lamp-bus supply bounded
transport and serialization. The bridge never owns the agent or rewrites its
state. No V1 runtime fallback is introduced.
