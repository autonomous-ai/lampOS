# Think slow: an agent job from the developer bridge

Updated 3 December 2026; real lamp/model timing remains unmeasured.

Subscribe to `think/slow/events` before calling `think/slow` with one object:

```json
{"task":"Check tomorrow’s weather"}
```

`say` is an optional JSON boolean, default `false`. Omitted or false returns
text/events without unsolicited Task news. To permit the lamp's normal spoken
news, send `{"task":"Check tomorrow’s weather","say":true}`. This is an opt-in
to the existing quiet/presence and other Task news gates, not a guarantee that
speech will play. It never calls `voice/say` directly. The lamp's working pose
and lights are unchanged. Null, strings and other non-boolean values are refused
before admission, as are unknown fields.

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
words as untrusted text when displaying them. A working event can include the
existing typed, redacted `step`; this cut has no tool argument/result words.
Tasks puts steps on `tasks/step` only for an OpenClaw task, and only with
`PAI_TASKS_STEPS=on` or pai-peek's monitor flag, both off in the product: a
lamp as shipped sends states and the answer, no steps.
A bounded developer-only full-step socket is a follow-up after the fast socket
and product lifecycle work (#9419), if time permits before 3 December noon.

## Existing Tasks ownership

The bridge reuses the lamp’s existing Tasks protocol: `status` on
`/run/pai-tasks/request.sock`, then guarded `prepare` and `confirm` on
`voice.sock`, always with target `lamp`. It uses the installed Hermes/OpenClaw
choice, not a remote computer or a separate dispatcher. The bridge runs as the
same `lampos` user. `--run` relocates these sockets for local fixtures.
There is no new slow socket, agent transport, credential read, Tasks mutation
operation, or change to `tasks/step` and `tasks/status` on the bus.

The bridge prepares each new task with `no_news: !say` (TEAM-2, #9419). Tasks
persists this immutable presentation choice and returns it in list/get-task
metadata. When `no_news` is true, Voice skips unsolicited joined/checking/
failure/completion and progress news: the program owns whether and when to say the result. Ordinary
requests omit the flag (default false), retaining product task news. Stored
answers, bridge events, on-demand reads and execution remain available.
A completed text-only PhysicalAI SDK task can release the lamp's agent pane as soon as
its final observation is stored, without the ordinary 60-second untold-answer wait.
The lamp-owned task's agent may close then too; the answer remains readable,
including after the next spoken task joins the pane. This does not mark speech
as played, cancel working tasks or shorten ordinary spoken tasks' telling wait.
The flag survives Tasks restart and remains set if the program disconnects;
there is no unsolicited speech fallback. Existing tasks without it are not
reclassified.
A PhysicalAI SDK bridge can also run against an older product. Only an explicit `say:true`
request may use the compatibility resend: the exact Tasks parser refusal
(`bad_request`, `Send one bounded JSON object with recognized fields.`) permits
one resend with `no_news` removed and the same guard/request ID. The refusal
occurs before the task owner receives work. The bridge logs that requested
product news may repeat. The legacy attempt is never retried, even on conflict
or a lost reply; other errors and uncertain responses never trigger downgrade.
For omitted/false `say`, that refusal fails admission without resending or
confirming; update Tasks and Voice rather than silently starting a spoken job.
Updated Tasks and Voice are both required for the text-only contract.

Final words come from `get_task` → the exact newest `get_observation` →
`get_task` again. Store, task, observation identity and digest must agree, and
the newest observation and dispatch must remain unchanged. A read that finds
the agent working again suppresses an earlier idle answer. Failed/stopped/
needs-input observations never produce a finished answer. Missing or invalid
proof is not replaced with bus step words.

Apart from the single old-parser compatibility resend, only explicit revision
conflicts retry with a fresh guard, at most three
attempts per phase. A confirmation Tasks answers `uncertain` (its store’s
receipt was late, so it may have committed) is sent again unchanged within
those three, as Voice does, so Tasks gives back the original result if it
committed. A lost preparation response returns an error without retrying it.
A lost or malformed confirmation response, or one still `uncertain` after three
sends, names the exact store/task in the error and keeps its watcher: the task
may already have started. `unknown` does not mean safe to submit again. Do not
retry a task automatically on transport failure.

When Tasks reports an uncertain dispatch with `code:"start_checking"`, it is
still checking the original start. The bridge reports `starting` and keeps
watching within the same 30-minute bound, so a recovered start can deliver its
final answer. It never resubmits the task. Other uncertain dispatch outcomes
end tracking with `unknown`.

## Bounds and lifecycle

Tasks must be nonblank text, at most 3000 UTF-8 bytes, without control characters
other than tab/newline/carriage return. Unknown request fields are rejected.
The bridge tracks at most 16 jobs, refusing excess calls instead of queueing.
Each socket exchange has a 2 s deadline. Tracking polls once per second, also
reacting to the existing Tasks status bus; three consecutive failed inspection
rounds or 30 minutes ends tracking with `unknown`. Tracking expiry does not
cancel the agent. Shared bus feeds and broadcasts are bounded; missed events
can be recovered from the newest Tasks observation while the watcher is alive.

Disconnecting the initiating client does not stop a confirmed job or its
watcher. Bridge shutdown retires its watchers and subscriptions, without
cancelling durable agent work. Reconnection does not replay events or restore
watchers. The OS starts its SDK listener automatically after setup on the lamp’s
own network. The owner can disable SDK access in the app. See
[the fast endpoint](think-fast.md) for the shared setting.

## Latency and verification

Voice checks no-news metadata before every unsolicited offer, including fixed
still-working beats. Each due beat reads get_task once using the existing
1.5-second socket deadline on the progress reader; no worker or polling loop is
added, and voice intake does not wait for that reader. Missing or mismatched
metadata suppresses the beat. The explicit-speech older-parser fallback adds
one prepare exchange with the existing 2 s deadline. The target for warm service
admission remains below 250 ms, measured from WebSocket
request to durable-confirmation response; agent execution is separate. Host
fixtures measure first/repeated Unix admission and a full WebSocket call, with
local fake Tasks sockets. They cover store changes, explicit conflicts, lost
and `uncertain` confirmations, stale answers, answer bounds, client disconnect,
overload and shutdown. No external service, real credential, model or lamp is
used.

An authorized lamp run still needs first-use and repeated admission timing,
agent-to-final-event timing, slow dependencies and normal voice intake under
load. Passing host tests does not establish those product timings.

## Reuse decision

Reuse Tasks’ maintained Voice handoff, guarded durable identities and exact
observation reads, rather than adding a second job engine. The earlier computer
SDK route is not a dependency: this owner-approved PhysicalAI SDK for developers is a separate
open LAN interface. Existing locked Tokio, serde and pai-bus supply bounded
transport and serialization. The bridge never owns the agent or rewrites its
state. No V1 runtime fallback is introduced.
