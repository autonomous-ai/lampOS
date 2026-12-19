# The lamp's memory

`pai-memory` (`crates/memory`) keeps what the lamp remembers from one day to
the next: a journal of every exchange it took part in (what it was asked, as
the provider wrote it down, what it answered, and when) and the things it was
asked to keep ("remember that I take my coffee black"). It is decision 12 of
[brain-build.md](brain-build.md). Memory is one person's: what nobody known
says is under the person id `everyone` ("said in this room"), what someone
the eyes know says is under theirs (since #764, "Each person's own" below),
and no request gives one person's memory in answer to another's.

**What exists and what we take.** Keep the raw journal as evidence, use
SQLite FTS5 for ranked keyword retrieval, and let a separate model propose
small observations with explicit source links. The studies behind that
choice are recorded below. The implementation and public retrieval
comparison are in [memory-days.md](memory-days.md) and
[memory-evaluation.md](memory-evaluation.md).

Health reporting reuses the existing `Diagnostic` message and its one-second
cadence, as Actions does. It keeps V1 telemetry's
separation of delivery failures from component failures, with one worker
instead of synchronous publication in the request loop. The source review is
in [reuse-decisions.md](reuse-decisions.md#memory-health-task-28-2026-10-14).

**Two modes.** The JSONL mode described first below remains the default.
`--memory-days` enables the new store and request extensions. Its current
host results and First's lamp runs are in [memory-days.md](memory-days.md).
The optional health report below changes no Voice caller or deployment,
and configures no model.

Task 29 adds an optional Voice client for ranked results, frozen notes with
provenance, linked journalling and a background conversation-end receipt.
It requires `PAI_MEMORY_DAYS=on` in the provider worker as well as the
existing Memory socket. The coordinator forwards only that exact switch
value to the provider role; the complete gate remains pending. Its Mac client
timings are in [the task 29 evidence](verification/memory-voice-host-20261014/README.md).
See [the client contract and played scenes](memory-days.md#opt-in-voice-client-task-29).

## Memory services

With `--bus-root`, pai-memory serves three bus names alongside the existing
sockets. The same loop owns the store, health counters and `memory/forgot`
notifications. Callers that still use sockets need no changes.

| Service | Type stem | Allowed unit and user | Body |
|---|---|---|---|
| `memory/remember` | `pai_msgs/Remember` | pai-voice.service as root | A private `remember` request |
| `memory/recall` | `pai_msgs/Recall` | pai-voice.service as root | A private `recall` request |
| `memory/forget` | `pai_msgs/Forget` | pai-voice.service as root | `forget`, `forget_last`, `forget_all`, `forget_person` or `forget_said` |
| `memory/forget` | same | pai-cloud.service as pai | Only `forget_person` with a known person ID |
| `memory/forget` | same | pai-control.service as pai | Only `forget_app_facts` with an installed app source |

Use the socket request fields inside the service body. For the two private
services, `op` may be omitted and must match the service if present. Only
the server receives these requests and replies go directly to the caller.
Public `done` receipts contain no memory text. The ordinary forget service
requires an explicit `op`. Send identifiers only. Its reply omits history
continuation tokens. Cloud and Control use the same strict two-field checks
as the narrow socket, each for its own operation.

Use a fresh opaque `call_id` per call and reuse it on retries. Within the bus
server's retained history a repeated write returns the previous outcome
without another mutation or notification. The cache is local to the running
server. Socket requests and bus writes invalidate retained recall replies so
a retry cannot recover text that was forgotten. A failed call returns an
error code. The caller's unit and UID come from the kernel.

## The process

Its own process, so that the lamp talks on, without recalling earlier days,
when this one has stopped, hung or crashed. Others ask over a Unix stream
socket and never read its files.

    pai-memory --dir ABSOLUTE_DIR --socket ABSOLUTE_SOCKET_PATH [--keep-days N] [--utc-offset-minutes M | --zone system|NAME] [--memory-days] [--bus-root ABSOLUTE_DIR]

`--dir` is made with mode 0700 if missing, `--socket` with mode 0600, and a
socket file nobody answers on is replaced. A relative path, an unknown option
or a `--dir` its group or everyone can enter exits with 2 and says why; an
answered socket or a `--dir` another `pai-memory` has open exits with 1. Once
the store is open a file `ready`, holding `ready` and a newline, is kept
beside the socket.

One connection is served at a time. A client has two seconds to send a whole
request line and two to take its answer, or it is dropped; a silent open
connection makes the next client wait, so close when you have your answer.
Each request is logged in one line (op, person, outcome, counts), never with a
word of what was said or kept. The process registers no signal handler:
SIGTERM ends it where it stands. A successful write is synced before its
request is answered, but the socket and `ready` stay until the next start
clears them or systemd removes the runtime directory.

### Shared application startup

The binary includes one private application body from `src/application.rs`.
Its entrypoint accepts a reporter factory; ordinary `pai-memory` supplies
`Reporter::start`. The factory is called only for an explicit `--bus-root`,
after the actual socket bind and before opening the store, with the same
bus root and Legacy/Days source as before. With reporting absent, or if
socket ownership fails, it is never called.

The shared body keeps log-relay installation before argument parsing,
private-directory validation, readiness, request serving, error handling
and bounded reporter shutdown in their original order. This internal seam
lets a later explicit fixture reuse startup without duplicating Memory's
application logic; this step adds no fixture executable or clock mode.

## Optional health reports

`--bus-root ABSOLUTE_DIR` enables one `pai_msgs/Diagnostic` on `diagnostics`
each second, named `memory`. Without this flag, even `PAI_BUS_ROOT` does
nothing: there is no reporting thread, counter initialization or bus I/O,
and the journal says so once at start, after the socket is taken and no
reporter was made: `pai-memory: health reports off: no --bus-root`.
Both store modes support the flag. Add `--expect memory` to Health's existing
command when enabling it; [health.md](health.md#memory-reports) explains what
the aggregate can show.

The report is `ok` when serving without an observed fault. It is `warn` after
a typed storage failure, a count-read failure, an answer over its budget, or
a server/store-open failure after taking the socket. Invalid requests, empty
results, a full kept list, an unconfigured model and clients disconnecting
are not storage failures. A storage warning persists until a successful
`append`, `append_linked` or `remember`; a read or a no-op deletion cannot
prove writing works. A count warning clears on a successful count read.
Messages contain fixed descriptions only, with no paths, people or memory
text. Internal Days corruption currently classified as `bad_request` is not
automatically promoted to a storage warning.

| Value | Meaning |
|---|---|
| `exchanges`, `kept` | Retained records across all people; observations, jobs and session snapshots are excluded. `unknown` means no trustworthy count is available |
| `counts_age_ms` | Age of the accepted count snapshot, or `unknown`. A busy legacy store can retain an older count |
| `answered` | Complete request lines whose handler returned, including refusals; excludes oversized lines rejected by the framing layer |
| `recent_answers`, `recent_seconds` | Answers completed in the current monotonic second and the previous 59 seconds; a fixed 60-bucket window |
| `slowest_answer_ms`, `slowest_note_ms`, `slowest_call_ms` | Largest completed handler duration in that window, with three decimal places; `none` if that class has no observation |
| `active_answer_ms` | Elapsed duration of a request still being handled, or `none` |
| `note_budget_ms`, `call_budget_ms` | 300 and 1500. Equality is allowed; greater than the budget warns |
| `timing` | The boundary described below, also carried in the report |

The note class is `kept` or `session_open`; other complete lines use the
1.5-second service budget. Voice's explicit calls use 1.5 seconds, but its
background append writer has a different deadline: this service rule does
not claim every caller waits 1.5 seconds. Timing starts after a complete
request line arrives, before classifying/parsing it, and ends when its
serialized answer exists. It includes store maintenance and durable writes.
It excludes connection queueing, request transfer, the health counter read,
logging and response delivery. It therefore does not prove Voice's total
deadline was met. An active handler over budget also warns, even if it never
finishes. Completed slow-answer warnings age out with their bucket.

One worker owns publisher construction, retries, publication and legacy
count scans. The socket owner writes fixed atomic state; it never locks or
waits for that worker. A legacy count is accepted only when no request
overlapped its scan. The scan streams one line at a time, at most 64 KiB;
larger lines make counts unknown and warn, without changing the store's
existing reader or files. This assumes the store's single owner; external
file edits are not fenced. Scanning a large store can delay reports and
compete for disk bandwidth, but never creates another worker or queues
requests for it.

Days enables a TEMP count table and TEMP triggers on its owning connection,
initialized once before readiness. They follow the same transactions,
rollbacks and deletions as the records; reading the two totals after an
answer takes constant work. No second database reader holds a lock against
the writer. No durable schema changes, second database or persistent health
records are created. Reopening without `--bus-root` creates none of these
counters.
Both counting methods assume the service is the only writer; editing its
files or database from another process bypasses that ownership contract.

Nothing is reported before the ready file is written. A store-open failure
after socket ownership gets one best-effort final warning. Invalid arguments,
private-directory validation and refusal of an already owned socket still
exit before reporting; this avoids a rejected second process speaking for
the real owner. A missing/unusable bus does not stop Memory. The worker
retries once per reporting cycle and logs delivery failure/recovery separately;
Health detects missing or stale reports. There is no catch-up queue.
Shutdown waits at most 100 ms for the worker. Filesystem calls cannot be
cancelled, so a held worker can outlive that wait until its call returns or
the process exits; it is never replaced. SIGTERM behavior is unchanged.
An already blocked publication can finish with its earlier snapshot; a final
warning is not guaranteed, and Health's missing/stale detection remains
necessary.

### Reporter scheduling in local fixtures

`Reporter::start_with_schedule` accepts an explicit `ReportSchedule` with a
pure, nondecreasing `Instant` source and an interruptible wait. It uses that
same source for the publisher's cadence, installed before the first presence
write. Ordinary `Reporter::start` keeps the host clock and `park_timeout`;
both paths keep the one-second period, original clock sample positions and
100 ms shutdown wait. State's request latency and count-age measurements
remain on their real clock. No process-wide clock or CLI mode is installed.

The schedule's wait must use the worker's thread park token so the existing
shutdown `unpark` wakes it, including a wake before parking. Observations must
remain local and nonblocking. `CycleComplete` follows the real count scan,
snapshot, optional publication and failure/recovery log decision; its
publication outcome records only whether that call returned success or
failure, or was not attempted. `WaitChecked` reports a positive remaining
wait after the deadline check. It does not prove that the thread has parked.
Neither observation acknowledges Event delivery, a flushed downstream log,
publisher cleanup or worker exit. A controller must account for those real
participants separately before advancing time or claiming evidence.

The newer-database set-aside fixture uses that explicit schedule too. It
still receives a real warning report naming the kept file, checks its
original bytes and completes a memory write; a controller acknowledgement
alone cannot satisfy it. The rule-acknowledgement fixture holds the real
store's committed answer until Voice's original 1.5-second call returns
unsuccessfully, then releases it immediately. Its release token also drops
before the fixture joins its worker during an assertion unwind. A ten-second
host watchdog fails a stuck fixture; it is not the release condition.
Joining a failed worker propagates its failure on the normal path and
avoids a second panic during an existing assertion unwind. Rule listing,
unlinked-journal rejection, forgetting and empty recall checks remain.

## Forgets told on the bus (`memory/forgot`)

With `--bus-root`, each `forget_all` that was done is told on
`memory/forgot` (`pai_msgs::MemoryForgot`), so the lamp's other parts let
what they keep under that person go too (the first builder, 10:5x on #2467).
A `forget_person` that was done is told the same way, with the person's id
([Forgetting a person](#forgetting-a-person)). That covers a forget asked by
the app (pai-cloud's `faces.rs`) and one asked by voice
(`forget_everything`).
- **What it says:** the person's id only (`p-…`, `r-…` for their rules,
  `everyone` for the room's), or no person for a forget of every person.
  Never a name or anything kept: a forget of any other id memory takes (a
  slug a caller chose, such as a name) is done but never told
  (`MemoryForgot::check`, the reviewer's P3 1 on #2488).
- **When:** after the asker has its answer, so a forget never waits for the
  bus, and whether or not the asker took the answer, since the forget was
  done either way.
- **Not told:** a refused forget, a `forget_last`, a forget of one thing,
  and every other request.
- **A bus that can't be written to:** the journal says "a forget could not be
  told on the bus (memory/forgot)", and the publisher is made again at the
  next forget. Without `--bus-root`, nothing is told.
- With `PAI_CONVERSATION_SUMMARY=on`, the
  second route's conversation thread and running notes
  ([Talk notes](#talk-notes-and-the-running-summary)): a forget of a person,
  the room's or every person's drops them all and any note being made, as a
  voice-tool forget does, looked at every half second off any turn's path
  (`conversation_summary::memory_forgot`, the reviewer-lead's P2 on #4479).
- **Tests:** `tests/forgot.rs` (the real server with a bus: a person's
  forget, every person's, and four that aren't told, one of them an id
  memory doesn't make), and each protocol's
  `only_a_forget_all_that_was_done_says_whose`.

## Local forgets and account history

Voice no longer uploads exchanges or sends account deletion requests.
Old settings for either operation have no effect, even when both are set.
Forgetting on the lamp removes local data. It does not delete any copies
previously uploaded by an older build.

### Historical protocol (#7771)

The following describes the older account integration for interpreting
existing files and tests. The current voice worker starts neither service.

- **What memory says:** with `--memory-days`, the answer to `forget`,
  `forget_last`, `forget_all`, `forget_said` and `exchanges_forget` names the
  exchanges it removed, by scope, each by its turn id on the account:
  `"exchanges":{"p-…":["0a1b2c3d.p-…:4","0a1b2c3d.p-…:6"],
  "everyone":["0a1b2c3d.everyone:3"]}`. Ids only, never words. A known person's `forget_all`
  leaves their own out (the voice deletes that person's whole history), so
  it names only the room's lines it took with them; the room's own
  `forget_all` names its ids. Every removed id is told: at most 100 in the
  answer, which then says `"exchanges_more":true` and
  `"exchanges_token":"<16 hex>"`, and the rest paged by
  `{"op":"forgot_exchanges","token":…}` (900 a page, `"more"` while some
  remain). Each forget's rest is kept in RAM under its own token until paged
  out, so a forget between never replaces another's; at most 8 wait (the
  oldest is let go past it). A token not kept (no token, paged out, let go,
  or from before the memory restarted: tokens are each open store's own
  random base and a count) is refused `rest_gone`, never answered with another forget's
  ids. Nothing removed, no field. The legacy store names none.
- **The turn id** is `<epoch>.<scope>:<id>`, made only by
  `pai_msgs::history_turn_id`. The epoch is the store's own, 8 hex
  characters in its `settings` (`history_epoch`, in the 0600 database),
  minted when the store is made (or first opened by a build with epochs)
  and again by a forget everything of every person (`forget_all` with
  `"person":null`). A reset makes a new store, so a new epoch. Exchange ids
  start again at 1 in a new store; the epoch keeps a turn id given after a
  wipe from ever naming a turn deleted before it (the account keeps the ids
  it deleted). What a wipe removed is told under the old epoch.
  `{"op":"history_epoch"}` answers `{"ok":true,"epoch":…}`, for the turn's
  save to make the same id.
- **For the save** ([memory-days.md](memory-days.md)):
  `{"op":"history_issued"}` answers the epoch and each scope's last id given,
  `{"ok":true,"epoch":…,"issued":{"<scope>":<id>}}`, never a word;
  `{"op":"exchanges_after","person":…,"after":N,"limit":L}` answers that
  scope's exchanges after id N, oldest first (at most L, 20 by default and
  100 at most, about 48 KiB of text), as `{"ok":true,"exchanges":[{"id",
  "at_unix_ms","heard","said"}],"more":bool}`, for a restart to send what was
  handed to the sender and never taken.
- **What the voice queues** (the second route's worker, `history_forget`):
  for a known person's forget everything, `{"all":true,"person":<their p-
  id>}`; for every other forget, `{"ids":[…]}` of the turn ids named, as
  memory told them (one not of that form, or of another scope, is let
  go). The person key is memory's own scope id: a known
  person's `p-` id, `""` for the room's. A forget never deletes more of the
  account's history than the lamp forgot: a whole-history delete is a known
  person's forget everything only, and never sent without a person, but
  the lamp's whole history (below). Only memory's forgets and their pages
  are read (the list shared in `pai_msgs::MEMORY_FORGETS_TELLING_EXCHANGES`).
  A page that can't be read or is refused (`rest_gone`) is read again from
  what the memory kept (below).
- **The lamp's whole history** (the first builder's privacy read on #8125,
  item 2): a forget of every person's memory, or a memory found wiped at a
  start (a reset: the store's epoch differs from the one kept on the queue
  at the last start, `history_forget::epoch_seen`; a forget of everyone
  keeps the new epoch with it, so it is not taken for a second wipe), queues
  one delete of the lamp's whole history, every person's and the room's,
  sent before anything else (`Call::Lamp`, body
  `{"all":true,"every_person":true}` on the same delete call,
  `WHOLE_LAMP_BODY`; Backend3's server, 18:26 on #8125: it removes this
  lamp's turns and actions for every person, nothing of the owner's other
  lamps, works with the account's history switch off, and refuses a later
  save stamped at or before it). Until it is done, the save sends nothing.
- **A forget is never let go, and holds the save** (item 1): while a forget
  is in the worker's hands, owed a read again (a hand-off that failed, a
  start whose read failed, read again every 5 s, `RECOVER_AGAIN`), or its
  delete waits on the queue (that person's ids or whole history, or the
  lamp's), the save sends no turn it could reach
  (`history_forget::holds`, looked at again every 1 s,
  `history_send::GATE_AGAIN`). A turn already on the wire when a forget
  covering it came (by id, a forget everything, or one naming no ids) is
  let land, and once its POST answers, its id is queued for delete
  (`history_forget::delete_posted`, the Reviewer-lead's must-fix on #8091).
- **Nothing is sent while the privacy switch is closed** (item 3): the
  save and the delete each send only while the voice's own
  `voice/privacy` lease is valid and permits (`history_privacy`, open for
  50 ms after each lease, renewed every 10 ms); closed, stale or unread,
  both queues wait, looked at again every 1 s
  (`net::history::PRIVACY_AGAIN`, `GATE_AGAIN`). A turn said just before
  the switch closed goes only after it opens.
- **Never on the reply's way:** "forgotten" follows the lamp's own delete, as
  before. On the voice's way the answer's ids are only held from the save
  (`history_send::deleting`, in memory) and the answer handed to one worker
  thread (`history_forget::Worker::hand`, at most 256 waiting, never
  blocking; past it, journalled and read again below; a worker that has stopped is
  journalled as stopped and started again once). The worker, in the order
  the forgets were answered, writes the queue (fsync) and reads the rest's
  pages by its token, each page's ids held from the save too, so neither
  the SD card nor a page read is paid before the reply or its deadline. On
  a clean stop (`pai-voice`'s `main`, after its run) the worker is given
  at most 2 s (`DRAIN_WITHIN`) to write what it holds, pages cut short;
  what it still holds is journalled as a count, and both are read again at
  the next start (below).
- **Nothing lost to a restart or a crash** (the first builder's switch-on
  condition on #8086): with the switch on, each of the five forgets is sent
  to the memory with `"history_unsent":true` (`history_forget::asking`), and
  the memory keeps what it removed in its `history_unsent` table, in the
  forget's own transaction (no commit of its own, so no sync more before the
  reply): each turn id, or one row for a known person's whole history, never
  a word, never let go but by the voice's done. The answer says the rows' range (`"unsent":[from,to]`). Once the
  worker has every id of that forget on its queue file (its told ids and
  every page of its rest), it says them done
  (`{"op":"history_unsent_done","from","to"}`) and the memory lets them go.
  What it never said done (a forget in the hand-off at a crash or a stop, one
  not handed, a page not read, a rest let go or lost to the memory's
  restart) is read again: at the second route's start
  (`history_forget::recover_at_start`, the worker's first job, before any
  forget handed after), and after the next job when one was not handed or
  could not all be queued. It is read oldest first,
  `{"op":"history_unsent","after":N}`, at most 900 rows a page and 64 pages
  at once; each page's ids are held from the save, written to the queue,
  and only then said done up to the page's last row. A page not written is
  never said done. Read twice is harmless: the queue is a set and the server
  takes a turn already gone as done. Without the field nothing is kept, as
  before. The queue is a file
  in the voice's state folder
  (`/var/lib/pai/voice/history-forget.json`, 0600, synced with its
  folder), kept across a restart, its memory epoch kept beside it
  (`history-forget.epoch`) so a queue file found corrupt (journalled,
  started again empty) still sees a wipe; every read again owed (a
  hand-off missed, not only a start) checks the epoch too, at most 20,000 ids (past it, the known person with the most
  waiting is coalesced into their whole history, never the room's, whose
  turns past it are kept, never let go; each journalled as a count). It is
  sent in the
  background with the lamp's key in `x-api-key`, 100 ids a call, and only
  to the lamp's own cloud API (`https://campaign-api.autonomous.ai`); with
  any other base, nothing is sent and the forgets wait on the lamp.
- **Done or kept:** a 2xx answer is done (`deleted` and `missing`, `missing`
  meaning already gone; `deleted_count`; `{"enabled":false}`, the account
  keeps no history). A 400 is let go. No answer, 5xx and any other status
  keep the call, tried again after 5 s, doubling to 15 minutes. The journal
  says counts only.
- **Not covered yet:** the app's removal of a person (`forget_person`, asked
  by pai-cloud) and a forget on the Live route.
- **Tests:** `history_forget`'s (among them
  `two_forgets_in_a_row_each_send_their_own_rest`,
  `a_stale_rest_is_never_sent_for_another_forget`,
  `the_forget_turn_does_no_disk_or_page_on_the_voice_path`,
  `a_stopped_worker_is_started_again`,
  `a_clean_stop_drains_what_the_worker_holds`,
  `a_forget_lost_to_a_restart_is_queued_at_the_next_start`,
  `a_forget_said_done_is_never_queued_again`,
  `recovery_keeps_order_and_says_done_only_what_it_wrote`) and
  `second_provider::net::history`'s (a fake server, among them
  `a_forget_lost_to_a_restart_reaches_the_server_after_start`,
  `a_forget_while_the_server_is_down_reaches_it_after_a_restart`,
  `nothing_is_sent_while_the_switch_is_closed_and_the_lamps_history_goes_first`),
  `history_forget`'s `a_reset_deletes_the_lamps_whole_history`,
  `a_waiting_forget_holds_the_turns_it_could_reach` and
  `turns_posted_before_a_forget_came_are_queued_for_delete`, `history_send`'s
  `a_turn_said_just_before_the_switch_closes_is_sent_only_after_it_opens`,
  `a_turn_waits_while_its_scopes_forget_has_not_reached_the_account` and
  `a_post_in_flight_when_a_forget_naming_no_ids_came_is_deleted_after`,
  `history_unsent`'s (a real store, reopened), and `days_protocol`'s
  `a_forget_names_the_exchanges_it_removed_by_scope_and_id` and
  `each_forgets_rest_is_kept_under_its_own_token`.

## Forgetting a person

The app's removal of a person (pai-cloud's `face.remove` with `entirely`,
[cloud.md](cloud.md)) forgets them entirely, not only their face. Memory
gives the app one narrow call for it and no read access.
The same removal can be run by hand on the lamp, as root, with no app:
`pai-cloud face-remove NAME` asks the main socket for each id
([cloud.md](cloud.md), "The faces it knows"). A user who can't open that
socket is refused before the eyes forget anything.

- **The request:** `{"op":"forget_person","person":ID}`. With
  `--memory-days`, `Days::forget_person` erases the person's entries and
  every rule in their `r-` scope in **one SQLite transaction**, the same
  erase as `forget_all` of each: entries, their search rows, links,
  follow-ups, jobs, session notes (emptied and invalidated), and the
  skipped count; a set-aside newer database goes too (#2067). In the same
  transaction their id comes off every room line they were seen saying
  (`speakers`), so no one later remembered by
  the same name takes those lines over; the lines stay, as they did before
  that table (reviewer-three's P2 on #3213). The person's
  row keeps its id high-water mark, so a stale reference never names a new
  entry. The legacy store removes the person's directory, then the `r-`
  one's; asking again finishes a removal a failure stopped half way. Such
  a half-done removal answers a disk error, so `memory/forgot` isn't told
  until the retry that finishes it; the app's retry still reaches memory
  with the face already gone (pai-cloud asks by the name's id).
- **The narrow socket:** `--forget-socket ABSOLUTE_SOCKET_PATH
  --forget-group NAME` (both or neither; off unless set) opens a second
  socket beside the main one, mode 0660 and owned by group `NAME`, looked up
  in `/etc/group` at the start. One that can't be made (an unknown group,
  or a group memory's own user can't give the socket, EPERM) is logged as
  `the forget socket is not open` and left out: memory still serves its
  own socket, and an app removal answers that memory was kept. So memory's
  user must be in that group too, as pai-cloud's. The product unit opens
  it at `/run/pai-memory/forget.sock` for `pai`, pai-cloud's group,
  which memory's user is in (A8, #6852). The main socket stays
  0600. A line on it must be exactly
  `{"op":"forget_person","person":ID}`, those two keys and an id of the
  shape above, or `{"op":"forget_app_facts","source":"app:<name>"}`, those
  two keys and an installed app's source (pai-control's remove of an app,
  #7415 C166, [memory-days.md](memory-days.md); another source is
  `bad_source`); it is re-encoded before the store sees it
  (`protocol::narrow`). Anything else (`recall`, `search`, `kept`, `status`,
  `forget_all`, an extra key, non-JSON) is
  `{"ok":false,"error":"not_allowed",...}`, and a bad id `bad_person`,
  without the store being asked anything. Both sockets are served by the
  one loop, a request at a time.
- With `--bus-root`, each request on the narrow socket that produces an
  answer also produces a numeric `memory/forget_calls` event. Timing starts
  when the server has a whole line or an overlong request and ends after
  the reply write attempt. Idle waits and incomplete requests dropped
  without an answer are excluded. A failed write takes precedence over
  the operation result and cannot tell you whether data changed.
  The shared `pai_ipc::service_call` worker publishes in order from a
  bounded queue of 64. A full queue, shutdown or bus failure can lose
  events. When the worker drains again it logs the number of queue drops.
  Never infer a successful deletion or a complete count from this
  best-effort feed. See [the message fields](msgs.md).
- **Told:** a `forget_person` that was done is told on `memory/forgot` with
  the person's `p-` id, as a `forget_all` of that id is
  ([below](#forgets-told-on-the-bus-memoryforgot)). Its rules scope went in
  the same request and is not told apart. A refused one is not told.
- **Not done here:** the household's `room_sounds` consent is not removed,
  and `memory/rules` is not published again.
- **Tests:** `tests/forget_person.rs` (a real Days server and the legacy
  store: nothing left for the person or their rules scope, another person's
  and the room's unchanged; the narrow socket's refusals, modes and bus
  telling), and the protocols' `forget_person` unit tests.

### The owner's face and typed name (#7501, `PAI_OWNER_LINK`)

On a lamp set up before onboarding kept an `owner` (29 Oct), or whose
owner's face was saved outside "who you are", the owner is the typed name
alone (`person::by_default_owner`, `person::owner_ids`). When the owner's
face is kept under another name (the face name), its memory id is not one
of the owner's, so the lamp treats one person as two: the name is held back
("a known face that isn't theirs"), services read nothing in full outside
the private room, and the owner's own "forget everything" under the face
name leaves the typed name, place, voice print, tasks and every service
record and contact under the typed name's id
(`remember::owner_forgets_rows_of`). Seen on lamp-06c1 (build 13706).

With `PAI_OWNER_LINK=on` (off unless set, in no product unit; the second
route only) the owner links the two by their own words. Their "I'm <the
typed name>", which a known face giving another name already sends as
`remember_my_face` (`PAI_NAMES_RENAME_ASKED`), is taken as the link in
place of a rename (`owner_link::taken`, `tools::run_call_with_scope`'s
face route): the face name is posted as the owner
(`onboarding::owner_linked`), and from the next owner refresh (within
`OWNER_EVERY`, 10 s) `owner_ids` holds both ids. The name is then given, the
owner's services reach both, and their forget everything clears the rows
under both ids. Only when all of these hold (`owner_link::judge`), else the
call goes on to the face paths as before and the journal says why, with no
name:

- a typed name, and no owner kept: set once, never over one;
- the typed name in their own words this turn (`known_faces::said_by_them`);
- the known face seen saying the line, alone in it and not by voice only
  (`services::seen_saying_owner`); the private room grants nothing here;
- the line's own scope that face's: never the room's, another person's, a
  held one, one by the one-face rule, or one carried;
- the one face in view (`known_faces::most_faces_lately`);
- in the owner's enrolled voice, when they have a print
  (`services::owners_voice_now`).

Nothing is ever linked silently: the eyes keep no record of which face "who
you are" saved, and the only face they know may be a guest's. A face
forgotten drops the link as any owner (`known_faces::refresh_owner`), and a
redo or a reset clears it.

Whatever the switch, the voice says once a run, when the eyes first answer
their names, `pai-voice: owner: typed name only, no face linked (N known
faces; PAI_OWNER_LINK on|off)` when a typed name has no owner kept and no
known face is kept under it (`owner_link::startup_line`), with no name, so
the lamps in this state can be counted. Tests: `owner_link::tests`,
`person::tests::the_owners_face_under_another_name_is_theirs_only_once_linked`,
`remember::tests::the_owners_face_forgets_the_typed_names_rows_only_once_linked`,
`onboarding::tests::the_owners_face_linked_is_kept_once_and_never_over_an_owner`.
Not shown on a lamp yet: the row on lamp-06c1 (link, then a forget
everything that leaves nothing of either name).

## On the disk

This layout is the default. Enabling `--memory-days` imports it into one
private SQLite database, then removes the imported files before serving.
The conversion is one way: later starts on that directory require the flag.
Read the [migration and durability contract](memory-days.md#storage-and-migration)
before using an existing store.

    <dir>/<person>/journal-YYYY-MM-DD.jsonl   {"id":1,"at_unix_ms":1791892800000,"heard":"...","said":"..."}
    <dir>/<person>/kept.jsonl                 {"id":2,"at_unix_ms":1791892800000,"text":"..."}

With `PAI_MEMORY_TIERS` set (off unless set; the product sets `shadow`), `<dir>/memory-tiers.d/` holds
the tiered store beside Days ([below](#the-tiered-store-beside-days-pai_memory_tiers)).
Its dot keeps it from ever being read as a person's directory. A
`--memory-days` start with the switch off removes one left there.

Directories are 0700, files 0600. A person id is `[a-z0-9_-]{1,32}`; anything
else is refused before it is near a path. The day is the local day of
`at_unix_ms`, `--utc-offset-minutes` east of UTC (default 0; 420 for UTC+7),
the same all year. `--zone system` (or `--zone America/New_York`) takes the
zone's offset at each moment instead, so a day under summer time turns at
local midnight too (#820). `system` follows `/etc/localtime`, which setup
points at the home's zone, and takes up a new zone at the next request, with
no restart; a change that cannot be read keeps the last zone. The two flags
together, or an unknown zone, end the start; never a silent UTC. The start line
says `zone=` in place of `utc_offset_minutes=`.
Ids rise for each person across both files, and after a restart go on from the
highest on the disk. A line is added with one `write` and `sync_data`; a
removal writes the file anew beside the old one and renames it into place. A
line that does not read as an entry, such as one a power cut stopped in, is
skipped and counted (`skipped_lines`), and the rest of the file is used.

## Requests

One JSON object on a line, answered by one on a line: `"ok":true` and the
result, or `"ok":false`, an `"error"` (`bad_json`, `bad_request`, `unknown_op`,
`too_long`, `bad_person`, `bad_day`, `bad_time`, `empty`, `storage`) and a
`"message"`. A refusal never ends the connection. Each takes an optional
`"person"`, `everyone` if left out.

    {"op":"append","at_unix_ms":1791892800000,"heard":"How do I take my coffee?","said":"Black."}
    {"op":"remember","person":"mai","at_unix_ms":1791892800000,"text":"takes her coffee black"}
    {"op":"kept","max_bytes":2000}
    {"op":"recall","query":"coffee","day":null,"limit":8,"max_bytes":4096}
    {"op":"forget_last","kind":"kept"}
    {"op":"forget_all","person":null}
    {"op":"forget_person","person":"p-0123456789abcdef"}
    {"op":"status"}

- `append`, `remember`: `{"ok":true,"id":3}`. `heard` or `said` may be left out.
- `kept`: `entries` of `{id, at_unix_ms, text}`, the newest that fit in
  `max_bytes` of text, oldest first; the Days store adds `on`
  (`YYYY-MM-DD`) to a kept thing with an event day, as search does, so the
  voice tells that day apart from when it was said (#3987). With `"observations":true` (the Days
  store's, #3113) the person's current observations are listed too, by the
  same ids, for a forget by name; the legacy store ignores it.
- `recall`: `entries` of `{"kind":"exchange", id, at_unix_ms, heard, said}` or
  `{"kind":"kept", id, at_unix_ms, text}`, oldest first. With `day`
  (`YYYY-MM-DD`): that local day's exchanges. With `query`: what in the kept
  list and the journal has any of its words as a whole word, whatever the
  case; more of the words rank first, then the newer. With both: that day's
  exchanges that match. With neither: the newest exchanges. The Days store
  adds `on` (`YYYY-MM-DD`) to a kept entry with an event day, as `kept`
  does (#3987); the voice tells it as `event_on` beside today.
- `forget_last` removes the entry with the person's highest id, of either kind:
  `{"ok":true,"removed":{"kind":"kept","id":2,"at_unix_ms":1791892800000}}` or
  `"removed":null`. Which entry, never its text. With `"kind"` (`kept` or
  `exchange`) it is the highest of that kind, whatever came after it:
  "forget what I asked you to remember" means the last kept thing. Any
  other `kind` is `bad_request`.

  **"Forget that" right after a follow-up** (the first builder, 03:29;
  with `PAI_MEMORY_THREADS`, no switch of its own). When the lamp has
  just asked a person about a follow-up (`follow_up_asked`), a bare
  forget (no `about`, no `source_id`) from that same person in either of
  their next two lines, and within 60 s of the ask (`HELD_FORGET_FOR`),
  sends `{"op":"forget","id":<the follow-up's id>}`
  instead of `forget_last`, whether the follow-up was kept by `remember`
  or by the end-of-talk pass as an observation, so it goes with its
  follow-up, offer and event rows. The lamp's ask and the person's reply,
  journalled before the forget, cite the follow-up the session was shown,
  so the store's targeted walk takes those that carry the named fact's
  words; a turn only shown it stays ([memory-days.md](memory-days.md),
  the targeted forget). The evidence exchange goes, and the end-of-talk
  pass is given none of what went. Reading the slot waits for the voice's context rather
  than failing on a busy one. The voice logs the id only, never the
  words. Before the `forget`, #3113's older-memory probe (the
  `kept` listing with `observations`) is sent: an older pai-memory, which
  could take another kept thing citing the same exchange, refuses it, and
  the voice then sends no forget and answers as a refused named forget
  does ("I couldn't forget that just now"), keeping the slot (Second's
  second P2 on #3130). It is let go only once the store confirms a forget of theirs:
  one the store refuses, or whose answer is lost, leaves it and gives
  back its line of their two, so their next retry within the 60 s
  forgets the same id again and never falls to `forget_last` of another kept thing (Second's
  P2 on #3130). Another person's or the room's forget is their own
  `forget_last` and leaves it. A third line, 60 s past the ask, a
  `remember` of theirs after the ask (the newer kept thing is then
  "that"), a session closing, a session opening for another person or
  nobody known, or a confirmed forget of theirs leave `forget_last` as
  before. A session opening for the same person within the bound keeps
  it: an attempted forget makes the second route ask its note again, and
  that refresh opens the next session before their retry, which must
  still forget the same id (Second on #3130). `forgotten: true` is told only when the
  store removed something. The one picker decides it:
  `remember::bare_forget_target` fills `Recent::asked`, and `pick_forget`
  returns `ForgetPick::Asked(id)` for a bare forget only; a forget that
  names a thing still picks what it names. Tests:
  `voice::forget_that_right_after_a_follow_up_forgets_the_entry_it_was_about`,
  `voice::forget_that_with_no_follow_up_asked_still_forgets_the_newest_kept_line`,
  `voice::forget_that_after_a_follow_up_leaves_nothing_of_its_conversation`,
  `voice::a_follow_up_forget_preserves_an_unrelated_keep_with_shared_evidence`,
  `voice::a_refused_follow_up_forget_survives_the_next_turn_note_refresh`,
  and `remember::tests` `a_bare_forget_in_their_next_two_lines_forgets_the_follow_up_asked`,
  `a_refused_forget_of_the_follow_up_is_retried_by_id_never_forget_last`,
  `a_refused_forget_leaves_the_slot_and_another_s_forget_is_forget_last`,
  `a_bare_forget_past_a_minute_of_the_ask_is_forget_last`,
  `another_speaker_s_bare_forget_never_takes_the_follow_up_asked`,
  `a_remember_after_the_ask_makes_the_bare_forget_forget_last`,
  `a_session_change_lets_the_follow_up_asked_go`,
  `with_threads_off_a_bare_forget_is_forget_last` and
  `pick_forget_takes_the_follow_up_asked_only_for_a_bare_forget`.
- `forget_all` empties one person's directory, unreadable lines included:
  `{"ok":true,"removed":14}`. With `"person":null`, everyone's; every other
  request but `status` refuses `null`.
- `forget_person` empties one person the eyes know and their rules scope
  (`r-` for `p-`) together: `{"ok":true,"removed":14,"rules":2}`, counts
  only. It takes only an id of `pai_msgs::known::is_person_id`'s shape
  (`p-` and 16 hex digits, maybe `-N`); the room, an `r-` scope, `null` or
  any other id is `bad_person` ([Forgetting a person](#forgetting-a-person)).
- `status`: `people`, each `{person, exchanges, kept, bytes, oldest_day,
  newest_day, skipped_lines}`, everyone's unless one is named.

### Additional requests with `--memory-days`

Voice's `recall` description asks the model to call it before saying it
does not remember a person's own preference, such as their favourite
drink, unless the answer is already in the conversation
(`remember::RECALL_OWN_PREFERENCE`; lamp-06c1, 26 Oct: P09 answered "I don't
know" with no call, P40 called it and said black coffee). Words for the
model, not a guarantee; memory still searches only the asker's scope.

Since #4339's third long run on lamp-06c1 (30 Oct: 3 recalls in 96 turns,
four "I don't have anything" answers about the person's own life while the
fact was kept, observed or in a talk note), the same words cover their own
life too: plans, people, work and what they talked about. Recall is "not
for what you still see of this talk"
(`remember::RECALL_NOT_FOR`); it said "not for this conversation" before,
which kept the model from asking for a long talk's earlier part, now in a
talk note. The spoken turn says it as well, after the memory's calls
(`worker::RECALL_BEFORE_NOT_KNOWING`): before saying it doesn't know or
remember something about their own life, call recall first, say "I don't
remember" only if it finds nothing, and use what it finds only to answer
what they asked (never recited unasked). A joke, a fact, the time or small
talk asks nothing first, so an ordinary turn has no recall round before its
first audio. Talk notes stay recall-only: none is shown at a session's
start. `probe-tools ... --recall` measures the rule against the words
before it on the real model ([second-voice.md](second-voice.md)).

A known person's recall whose words ask only about themself ("myself",
"what I told you about me", "về tôi", "bản thân"; every word in
`remember::ABOUT_THEMSELF`, one of them "me", "myself", "mine", "mình",
"tôi", "bản" or "thân", and no day or span) is also told their kept things,
first: voice asks their `kept` list (`NOTE_BYTES`) after the search and puts
at most six that the search did not give before its entries, marked theirs
(`remember::about_themself`, `kept_as_found`). Without it, "what have I told
you about myself this week?" matched only their small talk and was answered
"nothing much about yourself" though they had six kept things (lamp-06c1, 28
Oct night, R2). Any other word asks as before.

A known person's recall that found lines and none of theirs (no item
`theirs`, no service record) says so in its answer's `own`
(`remember::OWN_NONE`, #11510, both the Days and the legacy memory): nothing
in their own memory matches, the found lines are the room's (said near the
lamp, not known to be theirs), and if they asked what they said or did, say
plainly you don't remember, never that they didn't say it, and never retell
these as theirs. The room's lines stay, labelled as the room's as before (a
room line can still answer a question that is not about them), within the
same one tool answer: the marker is decided on what is left as the answer is
cut to fit (`fit_found`), so a line of theirs cut off the end (a talk note,
told after the room's lines) never leaves the room's told without it, and it
is left out of a lone item it would push over the bound. It is words for the model, not a rule on the question's
words. Before, on lamp-52e6 (PROD 21434, 18 Dec 09:11), the owner asked what
they had asked the agent the day before; their own search found 0 and the
room's 10, and the model spoke a ~15 s answer from the room's lines.

An asker nobody could place (no known face or name) is told nothing kept by
`recall` when their line has a word about themself
(`remember::names_the_asker`: "my", "mine", "myself", "me", or "I", "I'm",
"I'd", "I've", "I'll", and "im"/"ive" as speech to text writes them (not "im
lặng", "quiet"), as the asker but not in "can/could/may I ask"; "của tôi",
"tôi", "mình", "em", "tớ" or "tao" as I; not "ta" or "con", common words in
other senses), whatever else it says. "I'll", "im", "ive", "tớ" and "tao"
count only with `PAI_MEMORY_HITS_JOURNAL` or `PAI_MEMORY_HITS_TOLD` on
(#9624, carried by #9623); off, the rule is as before. The turn's hits use
the same word rule (#9624). A line with no such word
is told nothing kept either, unless it asks about the room or someone else
(`remember::asks_about_room_or_other`): a word of the room's ("room",
"office", "here", "we", "our", "us", "team", "meeting", "wifi"/"wi-fi";
"phòng", "ở đây", "chúng ta", "nhóm"), a pronoun for someone else ("he",
"she", "they", "his", "her", "their", "him", "them"; "anh ấy", "chị ấy",
"cô ấy", "ông ấy", "bà ấy", "họ"), or a name (a capitalised word after a
sentence's first word, other than "I", "Lamp" or "Hey"). The line is the one
voice held for the spoken request; a spoken request whose line is not
known (the thread busy, or nothing held) counts as about themself (it fails
closed). A call with no request is no voice asking (a typed text from the
app, whose memory is the room's by design, or a direct caller), and this
does not apply to it. Such a recall does not ask the memory.
Its answer's note (`remember::UNPLACED_SELF_NOTE`, 215 bytes, only in that
answer) says to tell them it can't tell who is asking and to ask their name
or a look at their face, never anything said in the room or anyone else's
as theirs. With `PAI_MEMORY_UNPLACED_NO_ASK` (#9695) the note is
`remember::unplaced_no_ask::NOTE` (259 bytes): the same rule, but the model
says in a few words that it doesn't have that to tell them and asks nothing,
neither their name nor to see their face. The journal says so in a line with
no word of the ask. A room
ask from them ("what's the meeting room called?") is answered from the
room's memory as before. A turn's hits never tell them a verbatim journal
line, whatever they ask (#9623, with `PAI_MEMORY_HITS_JOURNAL` or
`PAI_MEMORY_HITS_TOLD`); their kept things are as here. The session note with nobody known adds
`remember::UNPLACED_ROOM_RULE` (99 bytes) after the room's rule: never tell
these as the asker's own, and if they ask about themself, say you can't
tell who is asking. Before, on lamp-4ace's 8327 round, an unplaced "how do
I take my coffee?" was told "someone here said you take it green tea",
another scene's room note (#4196). This is words for the model in the note,
and a hard stop in `recall`.

**The sole enrolled owner** (`PAI_MEMORY_UNPLACED_SOLE_OWNER=on`, off by
default and in the product unit; Leo's ruling of 9 Nov, "loosen checks that
protect little: one private room, one owner", restated by the Lead on 7 Dec):
when the eyes know exactly one person and that person is the owner
(`remember::sole_owner`: the eyes' own list, `known_faces::names_kept`, and
`known_faces::owner_snapshot`, read again for each request), a spoken line
nobody placed is the owner's private room, so its `recall` and `remember` run
in the owner's scope, ahead of the hard stop above and of
`PAI_MEMORY_PERSONAL_NEEDS_FACE`'s refusal. The turn's memory hits and a
don't-know's recall read the owner's kept things, and the session note with
nobody known tells the model to call recall for a themself-ask
(`remember::SOLE_OWNER_ROOM_RULE`) in place of `UNPLACED_ROOM_RULE`. It never
applies to a guest line (#8903), a line a face was seen saying (an unplaced
face is an unknown one), a call with no request (typed app text), two or more
enrolled, the eyes' names not read yet or no owner known: those keep the
stop above. Forgets and the room's exchanges stay the room's. The text sent
to the model is read with the switch: with it on, an unplaced asker's session
note keeps the room's kept things (`PAI_MEMORY_HITS_TOLD`'s strip is for a
room where the asker could be someone else). The switch reaches the second
worker through its environment list (`process.rs`).

The lamp is personal to its owner; the person is who the face says (rulings 9 Nov, 5 Dec, 9 Dec); a leak means one recognised person getting another's private lines.

Decided behaviour, not a gap (Leo, 9 Nov and 7 Dec; the privacy concern
dropped, leaks report-only): with the owner away or the camera off, a visitor
the eyes cannot place is taken as the owner. Their `remember` is kept in the
owner's scope, and the owner's kept things can be told to them. The rule
needs no face placed and exactly one enrolled face in the eyes' list, the
owner's. A person exists only by an enrolled face: a guest's kept things are
the room's rows marked as a guest's (#8639), not a person, so they do not
count. A seen unknown face or a guest line still stops it.

**A line of theirs no face was seen speaking, in their conversation going
on** (`PAI_CONVERSATION_CARRIES=on`, #4339): with `PAI_PERSON_SCOPE_SEEN`
such a line was the room's, so one turn of a known person's talk lost it
(lamp-3e83, 29 Oct: the chat saw 16, then 4, then 16 messages, and the lamp
asked its question again). It now stays that conversation's when the newest
exchange before it is theirs and began within 45 s (or is the room's, named
for their face alone in view with no face seen speaking it, their mouth
read speaking in at least one look, and no other voice known; that opens it for a keep only, held for their seen yes, the
line itself told as the room's), and the eyes saw through
it with no face but theirs in view, and their face was in view through it
or within 5 s before it began (`CARRY_UNSEEN_WITHIN`; an empty view from the
start, or their face gone longer, and it is the room's, as before #4339: the
pai-memory owner's decision on #4479). It is read as a gap-held scope
(`ScopeSnapshot::held`): their thread and exchanges as they stood, no memory
note, hits, recall, keep, forget or yes, and it is never journalled. So the
rule above still holds: an asker nobody placed reaches none of anyone's saved
memory. A face seen speaking it, another face in view, a 45 s quiet, another
person's exchange between, or no look through it, and it is the room's as
before. A line admitted as the room's, nobody named for it (lamp-06c1, 29
Oct: 5 of 68 turns with the person in view throughout), is carried into the
known person's conversation going on by the same rule. A carried line's
exchange is told in the thread but never given to the running summary or a
talk note (below). With `PAI_CARRIED_LINES_KEEP_TALK=on` (in the product) it
still keeps that person's memory conversation going: the writer's 45 s idle
gap counts from it, so a run of carried lines no longer ends their talk
mid-way and drops its earlier piece (lamp-06c1, 5 Nov); nothing of it is
stored. Risk, accepted: someone off camera, with no other sign,
within those 5 s, is answered inside the conversation going on and hears
what was said in it and its running summary.

**A silent face doesn't count** (`PAI_CONVERSATION_CARRIES_PAST_SILENT=on`,
#4339, the pai-memory owner's decision on 30 Oct): on lamp-3e83 on 30 Oct
(build 8899) the known face was in view on the dropped lines but almost
never alone (30 looks, none with one face, the known face in all 30), so
the carry above held on 4 lines and one conversation went line by line to
the person's thread or the room's. With this switch, "no other face in
view through it" becomes **no other face seen speaking it, and no other
voice in the conversation**: the eyes still must have looked through the
line (`SpeakingFaces::looked_between`), and the other voice is the rule's
own sign of another person, the one the cut words' join keeps
(`Heeding::another_person`: a line in another voice than the
conversation's, a print under `same_voice::DIFFERENT_BELOW` against it, or
two faces seen speaking one line; cleared when a line is judged with no
conversation going on). It is read as the line is heard and once more after
the rule has judged the line's own voice; shown by then, the line is the
room's before anything is told. A line the rule skipped (held as a short
sound, empty, or the lamp's own echo) has no voice of its own judged, so the
sign is the line before's: such a line is not carried, the room's before
anything is told or kept. Only where the rule keeps that sign
(`PAI_JOIN_CUT_WORDS` or `PAI_SECOND_NAME_CARRIES`, both on in the
product) and the same-voice check runs (its printer started, the lamp's
only voice, and either `PAI_SPOKEN_TO` or
`PAI_MEMORY_FOLLOWS_FACE` on): without either,
nothing could show another voice, so the switch does nothing, any other
face in view keeps a line the room's as before, and the journal says once
at start which is missing (`Engine::carrying_past_silent_where_heard`). The
rest stands: nobody else named, their exchange within 45 s, their face in
view through it or within 5 s before it. A second face seen speaking it,
or another voice, keeps it the room's. Risk, accepted by the pai-memory
owner: **a silent guest sitting by hears the person's thread on a carried
line** (its exchanges and running summary, never their saved memory).

**A track never brings back a name the eyes removed** (#9112, carried over
from #9134). A box keeping its id is no proof it is still the same person:
the next sitter can take the chair without the eyes seeing a gap. Once the
eyes drop the name, the track alone cannot reopen that person's thread or
grant access to their memory. A fresh match can name a person on the same
track.

**The room's lines of the same conversation** (`PAI_CONVERSATION_ROOM_LINES_TOLD=on`,
#4339): a line still split off to the room's thread was unknown to the
person's next turn (lamp-3e83, 30 Oct: a web search answered in the room's
thread, then "I've lost the thread" to their own question about it). With
this switch, a known person's turn is given the room's exchanges of the
same conversation among its own, each person's line marked
`(said in the room)` (`worker::SAID_IN_THE_ROOM`;
`Thread::recent_with_room_lines`). The same conversation: back from now over
their exchanges and the room's only, each within 45 s of the next
(`GOING_ON_FOR`), another person's exchange, or a room's line kept for
another person by the one-face rule, ending it; every room's line of
it is told, those before their own first exchange in it too (#11506, the
memory owner's decision on 18 Dec: on lamp-52e6 the owner's face was placed
on the seventh line of a talk, the history fell from 18 messages to 9, and
"what was the first question?" lost the six room exchanges before it). A
room's line of an earlier conversation, or one before another person's
exchange, stays out. Within the chat's window
(`HISTORY_EXCHANGES`, 12, and `HISTORY_WITHIN`, 600 s), in RAM only: this
is the turn's history, and nothing is moved into their saved memory
unless the voice and face attribution rules move it
(`thread::tests::room_lines_told_to_a_person_are_their_conversations_only`,
`worker::recent_turn_tests::a_face_placed_after_six_room_exchanges_is_told_them`,
`worker::recent_turn_tests::a_room_line_of_an_earlier_conversation_stays_out`). One way only: a
turn of the room's, or an unplaced voice's (#4196/#4207), is never given a
person's lines, and a person's turn is never given another person's. The
thread text, the running summary and talk notes stay each scope's own: the
room's lines are never folded into the person's. A room's line whose keep
was written in their memory by the one-face rule
(`PAI_PERSON_SCOPE_ONE_FACE`, `remember::run_one_face_keep`,
`Thread::kept_for`) is told in their later turns too, marked the same,
whatever conversation it was in: their history is never older than their
memory (lamp-06c1, 5 Nov, the bike lock: the correction to 315 was the
room's line, and her next turn, told her own thread's 486, said 486;
`thread::tests::a_one_face_keep_on_a_rooms_line_is_told_in_their_later_turns`,
`tools::tests::a_one_face_keep_marks_its_rooms_line_as_kept_for_her`). Any forget drops them with
the rest (`Thread::forget`). Built in memory under the thread's one lock, in
the same read as before: no new I/O on the reply's path. Part of the "said
aloud" risk, accepted: a line narrowed to the room's because another voice
spoke it (`Heeding::another_person`, or the second look after the rule)
still reaches the person's turn, marked `(said in the room)`: a guest's
words, said aloud beside them, are told to the person's turn; never into
their running summary, talk note or saved memory.

**The lamp's own lines** (`PAI_CONVERSATION_LAMP_LINES_TOLD=on`, #9364):
what the lamp began itself, a skill's say (a wellbeing nudge), a reminder or
task news, is a written turn kept as the room's, so a known person who asked
"what did you just say?" right after a nudge was told nothing (the product
owner, 2 Dec): the nudge came before their own first line. With this
switch their turn is also given those lines, whenever said within the
chat's window (12 exchanges, 600 s), each as the words said aloud only,
never its note, marked `(said in the room)` (`thread::RoomTold::lamps`): a
note says more than was said and may be another person's, task news the
agent's answer, a reminder its text (the fifth reader's HOLD on #9392). A
reminder's note is told in full to its creator's turn alone, when
`PAI_SERVICE_RECORDS_REMINDERS` followed who set it
(`reminder_rows::creator`); every other line is tied to no one and told as
its words only, inside the person's own conversation too. A reminder said and an
agent's answer said as an add-on's quoted line are kept as the lamp's own
lines too, their words their note; off, a quoted line is kept for no turn,
as before (#2675). They were said aloud to whoever was there. Nothing else changes: another person's own lines are
never told, the room's spoken talk outside their conversation stays as
above, and the scopes' running summaries and talk notes stay their own.

**With `PAI_LAMP_LINES_OWNER` too** (#9373, "The lamp's own lines" below):
a line it admits in the owner's scope is not the room's, so it is the
owner's own exchange, told back to the owner's turn once, as their own
(note and words), and to no other person's turn. `worker::keep_written`
keeps each note under the one scope its answer has (`lamp_line`, from
`lamp_lines_owner::of`), so neither switch drops the other's note. A
reminder another known person set is never the owner's (#9373): it stays
the room's line above, its words told to the owner and its note to its
creator alone. One in the owner's scope keeps its note only when the owner
set it (`reminder_rows::creator`), not for an unknown creator. An agent's
quoted answer is never the owner's, so it stays the room's line above. Test:
`worker::tests::both_switches_keep_the_lamps_lines_in_the_owners_scope_and_tell_them_back`.

**Only faces at the desk are other faces** (`PAI_FACES_AT_DESK_ONLY=on`,
on in the product, [eyes.md](eyes.md), "Who counts as someone at the
lamp"): for the one face in view, no other face and alone in view below,
a face under 0.6 of the reference face's height or under 0.70 sure is
nobody at the lamp. On lamp-3e83 (#4584) 30 looks had none with one face,
and on lamp-a0ae (2 Nov) far faces 0.02 to 0.06 wide came and went beside
the owner. Such a face is still tracked, and still read speaking.

**A face turned away and back is still theirs** (`PAI_FACE_REFOUND=on`
with `PAI_FACE_KNOWN_HOLD=on`, both on in the product's eyes, the
re-found face since the memory owner's call, C65; [eyes.md](eyes.md), "The
followed id"): a face back on a new passing id is recognised at its first
look, not up to 2 s later, and the eyes say which lost id it follows, so a
line across the turn is one face's ([second-voice.md](second-voice.md)).
Their name moves to the new id only by a print read as theirs (at least
0.363 to the eyes' own print of them); before that print the line waits up
to 1 s past its end, then is the room's. Someone else sitting where they
were is never given their memory on the link alone.

**A line of theirs no face was seen speaking, their face the one face in
view** (`PAI_PERSON_SCOPE_ONE_FACE=on`, on in the product; the launch
testers' item 1 on #3997): on lamp-220c on 30 Oct the owner's face was in 17
looks of a line and read speaking in none, so under `PAI_PERSON_SCOPE_SEEN`
every line was the room's, their own memory held "3 of the room's kept
things and 0 of the person's own", and testers said its memory was
short-term. Now, on a line admitted as a known person's, no face seen
speaking it, when the eyes' looks through it held their own known face in at
least 3 and no other face in any (`SpeakingFaces::one_face_in_view`; a look
with nobody in it is no other face), and the conversation has shown **no
other voice**, **their keep is theirs, but no forget runs on it**: a
`remember` on the line is written in their scope (`ScopeLease::take_by_one_face`,
`ScopeLease::kept_by_one_face`), and a single-item `forget` is judged by the
same decision (`ScopeLease::reached_by_one_face`, the one the memory route in
`tools.rs` reads for both) and runs nowhere until the mouth is seen saying
it (below; #5627). **Every read stays the room's**: the line is narrowed to the
room, so no recall or hits from their scope, no memory note of theirs, no
person's context, no thread or summary of theirs; the turn is told and read
as without the rule. Why (reviewer-three's P1 on #4584, option 2, Friday's
call): "no other voice" is measured against the conversation's voice, not
theirs, so a guest off camera who begins the conversation while they sit
silent, the one face in view, looks the same; a wrong keep lands in their
own memory, where they can forget it, but a wrong read would send their
memory to someone else. **Reads need a sign it is them**: their face seen
speaking the line, or a carried conversation (#4479); either path wins over
this one, as before. The "another voice" evidence is the second route's
rule's own record (`worker::Heeding::another_person`, the flag
naming the owner by default reads): a line printed as another voice than
the conversation's (`same_voice::DIFFERENT_BELOW`) or two faces seen
speaking one, since the conversation began (it clears only when a line is
judged with no conversation going on). It is read as the line is admitted
and again once the line is judged, so another voice heard in the line itself
makes its keep the room's too. A late look's keeper (#2807) is the same: a
line admitted as the room's whose late look names them by this rule keeps
for them, its reads the room's (`ScopeLease::keep_for_one_face`). The switch
acts only with `PAI_PERSON_SCOPE_SEEN` and the rule keeping each line's
room (`PAI_JOIN_CUT_WORDS` or `PAI_SECOND_NAME_CARRIES`)
(`worker::one_face_not_acted`); without either, why is said at start and
nothing changes. It does not wait on the same-voice check (the first
builder's option 1 on #3997): with no printer started, or as a standby
beside Live, no line is printed as another voice, so only a second face
seen speaking shows another person, and since only the keep goes to them
the cost is words kept, never read. A second face in any look, an unknown
face, no face in view, or another voice, and it is as before. A line
admitted as the room's with nobody named is untouched, so an unplaced voice
still reaches nobody's memory (#4196, #4207). **How a forget would follow
the keep** (`remember::run_one_face_forget`, which no live path calls since
#5627; kept for when a forget there is allowed again): a single-item
`forget` on such a line removes from their scope what the same rule kept
there, and looks in the room's too only when theirs has
nothing about it (Fourteen's lamp-9adf check on build 9699: "forget my
coffee" searched only the room's while the coffee was kept as theirs, a fault
already in 9610). That no-match is an outcome the forget sets itself
(`remember::run_one_face_forget`), never read from its reply: when theirs
found some and forgot none (more than eight, so it asks which one; a cut
listing; an older memory refusing it), the room's is not touched (the
Reviewer-lead's P2 on #5022). An unnamed `forget {about}` already looks in
the room's itself when they have nothing of their own, so the room's is run
again only for a forget named in what was heard. It reaches only the one
known face taken for this line, re-checked right before each run in their
scope, for the keep too (`remember::run_one_face_keep`): a second face, an
unknown face, no face, another voice or a narrow after it, even between that
read and the run, and it is the room's only. Only a forget by what it is
about or by the id recall gave reaches their scope: a bare "forget that",
or any forget the memory would run as "the last kept thing" (the legacy
memory, a switch off), is the room's only, since after the room's recall
on such a line it would take their last kept thing (Thirteen's P2 on
#5022). **A forget or a correction runs on the person's yes; the mouth is
not used** (the memory owner's rule, 25 Nov 14:33 on #8570: "we remove the
mouth opening from forget stuffs too, its been show that the mouth moving
detection is not trustable … a confirmation is enough for user to know if
their memory is remove", and 27 Nov 14:11 on #8654: "mouth moving is not
used anymore and not affect forget or correction in memory … switch on yes
in production, do it now"). In the product this is
`PAI_ONE_FACE_FORGETS_ON_YES` (below), off in the product until its own
row leg: the lead's 5 Dec condition is met (a gain: night 8→9, art 1208g, kit-corpus16h, owner-only word 166/197 vs 121/200 (corpus4) and 121/147 vs 96/152 (corpus5), NIGHT-REPORT-1209.txt; 0 leaks: the two-person leak leg on Alex, 9 Dec 12:52–14:01, v2 leaks 0), but it was in neither kit's ON arm, so it turns on after its own row leg (#9303); with it on, a correction,
"forget that", "forget everything" and "forget my face" said on such a line
are held and asked once, and their plain yes runs them. The older rule
(16:49 on #5385, "tạm thời chưa cho xóa nếu ko detect đc mở miệng", no
deleting while an open mouth is not detected) holds only with that switch
off, and then with no exception: a forget on such a
line, theirs by their face alone in view or named late on a line admitted
as the room's (`ScopeLease::reached_by_one_face`), is asked of no memory,
theirs or the room's (`tools::run_call_with_scope`), with only
`PAI_PERSON_SCOPE_ONE_FACE` on. A forget naming what (`about`) or which
(`source_id`) is told `ONE_FACE_NAMED_FORGET`, so the lamp says it will
forget that when it sees them say it and asks them to look at it and say it
again (#5627, from Thirteen's read of #5608: until then it deleted in their
scope with the mouth unseen, so someone off camera could remove a kept thing
of theirs by naming it). For a bare forget, right after their own
plain new keep (the very next request of the same worker and session, the
same person, no other memory call or forget by what on the line before it,
within `HELD_FORGET_FOR`: `tools::one_face_just_kept`) the lamp says it will
forget that when it sees them say it (`ONE_FACE_JUST_KEPT`); otherwise it
asks which thing (`ONE_FACE_BARE_FORGET`), never the room's `forget_last` on
a guess. C88 on stock 10538, lamp-06c1, 6 Nov: "remember that my umbrella
is yellow" was kept as Olivia's, her next line "forget that" ran as the
room's `forget_last`, and the room's Wi-Fi name went (#5608, Jarvis's P2s).
A guest off camera or a TV saying "forget that" beside her silent face
forgets nothing. Said with their mouth read speaking, the line is theirs and
the forget runs in their scope as any of theirs (with
`PAI_ONE_FACE_FORGETS_ON_YES` off; with it on, it waits for their yes, the
memory owner's call of 30 Nov below).
**With `PAI_ONE_FACE_FORGETS_ON_YES` (#8654, the memory owner's call of
27 Nov 14:11; off unless set, and off in the product until its own row leg,
the lead's 5 Dec condition met (a gain, and 0 leaks: the two-person leak leg on Alex, 9 Dec 12:52–14:01, v2 leaks 0; #9303); #8570, the
memory owner's ruling of 25 Nov 14:33: mouth-moving detection is not
trustable, a confirmation tells the person what is removed, and the scope
is single-user), the mouth no longer gates a forget or a correction on the
second route, and neither does the voice's own copy of the eyes' speaking
(`PAI_EYES_SPEAKING`, off in the product since #8791): no `forget_sight`
is needed to hold or to run.** On a line theirs by their own face alone in view, the mouth
not seen and the line not carried, sticky, gap-held or narrowed
(`ScopeLease::in_view_by_one_face`), a bare "forget that" after their plain new
keep, on any later line of theirs in the same session within 60 s
(`remember::HELD_FORGET_FOR`; row 8654 L2: the model asked "forget that"
back in words and called the bare forget on their yes), is held as the
forget of that kept id (`second_provider::face_kept_id`: a peek at
`ONE_FACE_KEPT`, the session's latest one-face keep, which keeps the id
`PAI_MEMORY_REPLACES` tells, or else at the second route's own mark,
`HeldForgets::kept`, set by `mark_kept_by_face` from a plain keep's told id on a
line by their face alone in view and ended by any memory call but a bare forget, the keep's own request
included, as the memory route's mark is; row 8654 L2 at 2c7cdd0d21 on
lamp-06c1: a bare forget right after a keep found no memory-route mark and was
refused. A forget is bare with no `source_id` and either no
`about` or one bare as `ask_once_forget` reads it (`second_provider::bare_forget`,
`remember::pick_forget` giving `Last`), so
an `about` of `""`, `[]` or a guess not heard is bare too (row 8654 L2 at
6c76c3257f: the model's `about` of 0 words was let go with no line). With the
switch on, a forget of any kind or a correction the hold does not take says
which check let it go, in machine words only: `face-hold: refused:
no_scope | not_heard | gap_held | not_theirs | named | not_bare |
everything_refused | no_mark | other_person | not_later | too_old | no_id |
one_waits | stale (<call>)`; `face-hold: own_mark` when the second route's
own mark held it; a held call whose turn's answer, said whole, asked
nothing runs anyway at the turn's end (the memory owner's call Q1 of 1 Dec
on #8654, "Run it anyway": `settle_held_forget` hands it to
`run_held_call`, the one set of guards the held yes's run uses too: the
rule and the Policy, the scope, the words' one memory write and the
lease's marks), and says `face-hold: ran: no_ask (<call>)`, or
`face-hold: dropped: no_ask_line_held | no_ask_write_taken | no_ask_gone
(<call>)` when one of those guards stops it; the model does not hear its
result in that turn; a held `forget_everything` or `forget_my_face` is
never run anyway, only their yes runs it: its answer asking nothing drops
it, as before Q1, and says `face-hold: dropped: needs_yes (<call>)` (Fifth's
HOLD, P2, on #9329; `second_provider::runs_anyway`), so only a forget of
one thing or a correction runs anyway; asking nothing is no `?` or `？` in it: a held call
whose answer asks them anything else ("Which one do you mean?") is dropped,
never run on the model's guess before they reply, and says `face-hold:
dropped: asked_other (<call>)` (the Reviewer-lead's P2 on #8654, 1 Dec); a
held call whose answer did not finish says
`face-hold: dropped: unfinished (<call>)` (`no_ask` alone is no longer
journalled with the switch on), and one a later line drops in `take_held_forget` says
`face-hold: dropped: unfinished (<call>)` when it was never asked (its turn
cut before the ask, row 8654 L4 on lamp-06c1, 26 Nov 18:47) or
`face-hold: dropped: on_line (<call>)` for any other drop there; a bare forget the model calls on a line
that is only a yes (`remember::heard::only_a_yes`), with a line between it
and the keep (the model's own ask in words), is their agreement and runs at
once as the forget of that id, never asked a second time, but only when
the lamp's last answer after the keep asked about forgetting
(`remember::asks_about_forgetting` on `Shared::lamp_said`), the line it
answered named nothing (`remember::named_subject`), and no request between
the keep and the yes called anything (the Reviewer-lead's must-fix and El's
P2 on #8654: "Want the forecast too?" or "Forget my dentist note." answered
in words, then "Yes.", keeps it); otherwise it is held and asked: `second_provider::agreed_on_face_yes`; the second route's calls run in its own
worker's process, so the mark and the peek are the same process's), and so
are `forget_everything`, `forget_my_face` and a correction (a `remember`
with `replaces`), each as called (`second_provider::hold_on_face_yes`).
Nothing runs on the asking line; the model is told to ask once, by the held
notes already in use (`held_forget_told`, `FORGET_EVERYTHING_ASKS`) or, for
a correction, `HELD_CORRECTION_ASKS`, which never names the old fact; a
held correction's round is no longer told `PAI_KEEP_QUIETLY`'s quiet note
("never ask whether you should"), and its ask is said as a carried keep's is
(`Quiet::held_keep`; row 8654 L4: 2 of 2 asked nothing and were dropped).
The lamp still says no ask of its own: with the switch off, a hold whose
answer asks nothing is dropped (`settle_held_forget`). Their
plain yes within 60 s on a later line theirs by their face alone in view
runs exactly that call in their scope (`take_held_forget`,
`HeldForget::face_yes`). The guard is the scope's one-face test alone
(`ScopeLease::in_view_by_one_face`): their known face the only face in
view, the line not narrowed by another voice, and not carried, sticky or
gap-held. The voice's own "no other face seen speaking the yes" check in
`take_held_forget` reads the voice's copy of the eyes' speaking, which
nothing sets since #8791, so it no longer acts (the Reviewer-lead's P3 on
#8654). **The accepted risk** (the memory owner's rule of 25 Nov, restated
27 Nov 14:11: "mouth moving is not used anymore and not affect forget or
correction in memory"): with only the owner's face in view and no other
voice heard, someone off camera, or a TV, who says the forget or the
correction and then "yes" forgets or changes the owner's memory; "forget
everything" takes two such lines. A `set_role` or `end_role` on
such a line, in the private room, runs on the request with no hold or
question, the mouth not used (the memory owner's calls of 27 Nov on #8654,
"yes-alone rule cover this too, like forgets and corrections" and "Run on
the request"; `second_provider::role_on_request`). Its held run marks it agreed
(`ScopeLease::mark_held_yes`, `mark_forget_agreed`), so it alone passes the
one-face refusal and the memory route's correction check. A correction
their yes ran that did not keep (the memory's error or `remembered: false`,
or the memory route's refusal) is never told as kept: the model is told the
existing "not done" note, `seen_yes::NOT_KEPT` (the Reviewer-lead's P2 on
#8654). A call their yes agreed to and runs at once is never put to the
hold, and once a held call ran on a yes line nothing on that line is held
and asked again. The provider
route has no hold and answers `ONE_FACE_JUST_KEPT` ("when I can see you say
it") only with the switch off or off such a line; with it on, there, it asks
which (`ONE_FACE_BARE_FORGET`). With `PAI_PRIVATE_ROOM` on, a named forget's
yes runs by the private room's branch first, so this switch adds nothing to
a named forget there. A carried line,
a sticky or gap-held line, another's yes, a no, a late yes
and a written turn are as before, and a carried line's yes never lets such
a hold go.
**The memory owner's call of 30 Nov 15:2x on #8654 ("keep it simple, single
user experience"): with `PAI_ONE_FACE_FORGETS_ON_YES` on, a forget or a
correction runs on the person's yes, with no face count and no mouth
check.** Every forget (bare, by what or which, everything, a face) and every
correction on a spoken line that is its known person's
(`ScopeLease::theirs_for_a_yes`: by sight or by their face alone in view,
however many faces are in view, but not carried, sticky, gap-held, narrowed
or admitted as nobody's) is held and asked once
(`second_provider::hold_on_face_yes`); nothing runs on the asking line. On a
line theirs by their face alone in view, a bare forget is still the forget
of their one-face keep and a named one is still asked by its kept thing
(`ask_once_forget`); on any other line of theirs (seen saying it, a second
face in view) the call is held as called. Their plain yes within the hold's
window on a later line theirs by the same test runs it (`take_held_forget`:
`YesLine` reads `theirs_for_a_yes`, and the "no other face seen speaking
the yes" check is gone); a no or anything else lets it go, and another
known person's yes, a late yes or a written turn runs nothing, as before.
A held forget's run marks its exact arguments (`ScopeLease::mark_held_yes`),
so a forget held on a line theirs by sight and agreed on a line theirs by
one face passes the one-face refusal and the memory route's forget check
(`tools.rs`), and runs exactly as held: the yes line's own words never name
it again (`remember::named_forget` is skipped for it, as for an agreed
forget by id), so a held `{"about": "locker code"}` forgets the locker code
on "Yes." and is never read as bare (Thirteen's HOLD on #8654, 1 Dec; on
lamp-06c1, 30 Nov, "forget that I go to the gym" had run with "about 0
words" and asked which). The hold window is unchanged. A line with their
face and another in view and nobody seen saying it is theirs, never
narrowed to the room, for recall, keep and forget (the memory owner's call
Q2 of 1 Dec on #8654, option (a), "Yes, it's mine": the line is the
owner's unless a face not theirs is seen speaking it,
`speaking_faces::someone_elses`): it holds their forget or correction
and its yes runs one, and the journal says `their face and another in
view, nobody seen speaking it: kept as theirs (PAI_ONE_FACE_FORGETS_ON_YES)`.
Their face not in view, or a face not theirs seen speaking it, is the
room's as before. With `PAI_SESSION_PERSON`, this changes the guest-first
case: in a guest's room session, their line with the guest still in view
and nobody seen speaking it now begins their session at once (`memory
session: began for a known person, nobody not theirs seen saying it
(PAI_ONE_FACE_FORGETS_ON_YES)`) instead of waiting for their mouth or for
the guest to go. The switch off: the room's, as before. The hold's
refusal word `face-hold: refused: not_one_face` is now `not_theirs`.
`ONE_FACE_FORGET` stays: the provider route, which has no hold, and the
switch-off path still refuse with it. This fixes D1 and D4y of 30 Nov (two
faces in view with the mouth seen, "forget that" ran at once with no yes;
a named forget's yes with the mouth seen was dropped).
**A forget is never said done unless one ran and removed something**
(C88, B-G23; the action-claim check, always on). On lamp-06c1
(10 Nov, build 11091, request 30) "Lamp, forget that." with her face still
and alone in view was answered "I've forgotten the thing about your
umbrella." with `calls=none`: `forget` was offered (only a line held by a
face's gap leaves it out, `second_provider::withheld`), the model did not
call it, and the umbrella stayed kept. On a spoken line that asks to forget
(`remember::asks_to_forget`), a reply whose first sentence says something
was forgotten (`action_claim::forget_claim`: "I've forgotten …", "Okay,
forgotten.", "Mình đã quên …"; not "I'll forget that when I can see you say
it." nor "I forgot nothing.") is held like any claimed action: it stands
only when a memory forget in the turn answered `forgotten`, `everything` or
its face forgotten true (`action_claim::forgot_in`), or beside a face's or
a rule's forget that removed something (`forget_my_face` answering `ok`
with no `error`, `forget_rule` answering `forgotten: true`). A refused
forget, a one-face line's included, a face forget answered `NOT_SEEN` or
`NOT_THEIRS`, or a rule forget that removed nothing, removed nothing.
Otherwise the model is told `action_claim::FORGET_NOTE` and asked
once more: it calls `forget`, whose answer says what to tell them, and a
second claim is said as "Sorry, I didn't do that. Could you ask me again?"
Words that say a forget done in the same round as a memory, face or rule
forget call ran ahead of it: they are not said, but no note is set, and the
next round speaks from the forget's own answer.
Tests: `second_provider::tests::action_claim`'s five forget tests,
`action_claim`'s three and `after_forget`'s
`a_rule_or_face_forget_keeps_its_name_and_outcome`. Ids are counted per person, so their 3 and the room's 3 are two
kept things: a forget by id goes only to the scope whose listing showed
that id this session, and an id shown of both forgets nothing and the
model asks which one (`remember::by_where_shown`; Thirteen's second P2 on
#5022).
**A forget reaches the room's lines that say their keep** (the
Core-verifier's GATE 23 FAIL on lamp-52e6, stable 9980, 4 Nov): Henry's
"remember my favourite drink is jasmine cheese" was kept as his, the next
line's answer "Jasmine cheese, that's the favorite I have for you, Henry."
went to the room's log, and his "forget my favourite drink" took the kept
thing while the room's line still held "jasmine": nothing linked that line
to his keep, since a line's sources are its own scope's only. Now a room
line whose keep was one known person's by this rule
(`memory_scope::one_face_line`, marked by `take_by_one_face` and
`keep_for_one_face`, unmarked by a narrow) cites that person's kept things
this session holds whose key words it carries (`remember::keeper_cited`),
sent as `keeper` and `keeper_ids` on `append_linked`. Their forget of one
then takes the line when it carries the kept thing's words (the selective
rule, as for their own lines), and their forget everything takes every room
line citing what they kept, and what the room noticed from those lines (a
preference "Henry's favourite is jasmine cheese") when it carries a word of
one of their kept things, as the selective rule reads it (Thirteen's P2 on
#5291). No other room line is reached: a guest's line,
with another voice heard, is no one's keep and cites nothing of theirs, and
the room's reads never show the link. The remember line itself is kept out
of the journal as every keep's is, so the line that holds the words is the
answer after it. A memory that refuses the fields (an older one, or a
current one refusing that keeper) gets the line once more without them, kept
as before.
With the voice's own copy of `PAI_EYES_SPEAKING` off (the product since
#8791, the product owner's ruling of 26 Nov 2026 that no sensor holds a line
until it is measured), the worker's sight check on a held forget's yes
(`confirming_forgets_by_sight`, #2377) is off: the yes is judged as a plain
yes, within this page's other rules, such as the one-face rule below. The
forget line itself still reaches a person's scope only when they were seen
saying it, as above: the eyes' own `PAI_EYES_SPEAKING` stays on.
`forget_everything` on such a line still runs in the room's scope, and **a yes said on such a line never runs a held forget**
(`ScopeLease::by_one_face`, `take_held_forget`; the model is told the yes
did not count): the yes still needs their face seen saying it. Risk left: a
voice off camera while they sit alone in view, with no print to tell it
apart, may be kept in their memory, and its single-item forget may remove
from it up to eight things that match (a `forget {about}` forgets at most
eight, and none when more match), never all; nothing is read back to that
voice.

**Reads, too, with their own switch; forgets need the mouth**
(`PAI_PERSON_SCOPE_ONE_FACE_READS=on`, on in the product since 10 Nov, #5522; the memory
owner's 16:43 "apply it" on #5385, read by the PM as saving and recall, not
forgetting, and the memory owner's 16:49: "tạm thời chưa cho xóa nếu ko
detect đc mở miệng", for now no forgetting unless the mouth is seen
opening). With `PAI_PERSON_SCOPE_ONE_FACE` acted on, a line its rule takes
as above is **not narrowed**: it is told and read as theirs
(`ScopeLease::read_by_one_face`): recall, memory's hits, the memory note,
their context, their thread and the carry it opens. Its exchange is
journalled in their record by both journal backends
(`memory_scope::one_face_record`, `remember::filed_by_one_face`, before
`hand_on` and `hand_on_days`); a line whose face the late look names by
the same rule keeps its reads the room's, as they were told, but its record
is theirs too (`ScopeLease::keep_for_one_face_recorded`). **No forget runs on
such a line** (`ScopeLease::forgets_need_mouth`): not `forget_everything`,
`forget_my_face`, `forget_rule`, a yes said as them, nor the single-item
`forget` the keep's rule alone lets reach their scope
(`ScopeLease::reached_by_one_face`); the model is told nothing was
forgotten or changed, and to say it again when only they are in front of the
lamp. It holds no
forget for a yes and its ask is no ask just before (`forget_asker`). That is with
`PAI_ONE_FACE_FORGETS_ON_YES` off (the product until its own row leg); on, a forget
of any kind or a correction on such a line is held for their yes and runs
on it, the mouth not used (above).
**Except a named forget of one kept thing, which is asked about once** (the
PM's cost ruling on #5627, after 9 of 9 of the owner's own forgets were
refused on lamp-c0a4): on the second route, a `forget` whose heard line (or
the id recall gave) names exactly one kept thing of theirs
(`remember::one_face_forget_target`, with the Days memory) is neither refused
nor run. Nothing is removed;
it is held as a forget by that thing's id (`second_provider::ask_once_forget`,
`HeldForget::one_face`), and the model is told to ask once, naming only the
subject in their own words, in their language ("Shall I forget what you
kept about your bike lock code?"). The kept text is never told to the model
or said: the speaker was not seen (the Reviewer-lead's P2 on #6673). The
held note tells the model that if they say yes within 30 s it calls
`forget`, naming nothing else, unless it is told the forget already ran (a
plain yes runs it before the model is asked, #8185)
(`remember::one_face_forget_asks`; #8059: it used to say "Do not call forget
again for their yes", so on stable a yes ran nothing).
Only their yes on a later line within 30 s
(`remember::ONE_FACE_FORGET_YES_FOR`), from the same session's same person,
with their face seen saying it, or in the private room
(`PAI_PRIVATE_ROOM`) on a line theirs by their face alone in view, or
with `PAI_ONE_FACE_FORGETS_ON_YES` on a line theirs by their face alone in
view, no face seen speaking it and the line not carried, runs
exactly that forget by id in their scope (`ScopeLease::mark_forget_agreed`,
never `forget_last`). The held forget carries the subject's words
(`about`); once the by-id forget is confirmed, that person's own exchanges
about those words go too (`exchanges_forget`,
`remember::agreed_forget_exchanges`), by the same match as a forget about
and in their scope alone, never another's or the room's, so recall no longer
tells the talk about it (C128; lamp-06c1, build 13523). They are asked
before the app facts the words name, which go last in what is left of the
call's time; asked and not answered, the model is told
`history: "not_reached"`, never a plain "forgotten" (#9026). **Whether the line
is their yes is the model's to judge, with no yes word list** (the owner's
13 Nov rule; the first builder's ruling on leg (e) of #7960's ROW, where
"Lamp, yes." heard as "Loan. Yes." was refused by the old list and the
forget was lost): the model's `forget` on that line, naming nothing else
(no other `source_id`, and the line naming no thing of its own,
`remember::named_subject`), is the yes, and the held forget runs in its
place exactly as held, by its kept id and words, never the model's raw
call (`second_provider::agree_held_forget`, `Taken::Agrees`). A line the
model answers with no `forget` runs nothing and the thing stays kept; a
`forget` naming another thing is that other forget, and the held one is
kept. **A plain yes runs it before round 1** (#8185, the owner's 21 Nov
"Yes, build it"): a line that is a yes and nothing else, no question and at
most six words of *yes, yeah, yep, yup, sure, ok, okay, go ahead, do it,
please do* with *please, lamp, hey* (`agent_tasks::plain_yes_with`), from the
same person in time, seen saying it or in the private room, runs the held
forget by its kept id before the model is asked, but only when the lamp's
last question offered that forget alone, with no "or" in it
(`remember::offers_only_forgetting`, `HeldForget::offered_alone`; after
"…, or keep it?" or "Or shall I set a reminder instead?" the yes is the
model's call) (`Taken::Runs`), so it runs
though the model calls no `forget`; round 1 is told it ran
(`after_forget::context`), and a model `forget` of it on that line is
answered `remember::HELD_FORGET_RAN` and runs nothing more. Any other yes
("Sure, forget it.", "Loan. Yes.") stays the model's call as above. **A no
that is only a no is answered by the lamp itself** (#8185): a refusal
(below) with no question, at most six words, each a no, a keep word, a
negated forget word or a word beside them ("No.", "Lamp, no.", "No, keep
it.", "Don't.", "No, don't forget it.", `known_faces::only_refuses`) drops
the hold, deletes nothing and is answered "Okay, I'll keep it."
(`remember::KEPT_IT_LINE`) with no model round. In the owner's language
the line is said only from its clip rendered ahead as the worker starts
(`language::FIXED_LINES`); until then the model is told
`remember::said_no_told` beside the line and answers. A no carrying
anything else ("No, turn the lights on.") goes to the model with that
note, so no request is lost. A privacy switch change drops the held
question, as it drops a waiting write (`Engine::privacy`, the person's
ruling on #8215): a yes after it runs nothing in code and goes to the
model as any line. **A no keeps it whatever the model calls** (#8165: on lamp-06c1 "No."
ran the forget, the model calling it anyway), a keep-side backstop to the
model's judgment whose words only ever keep (`second_provider::one_face_answer`):
a no (a no word outside a pleasantry, "No.", "No, keep it.", "Don't.",
"Lamp, no.", never "No problem, go ahead."; a plain no; or a forget word
or phrase negated in its clause, "No, don't forget it.", "Don't drop it.",
"No, don't get rid of it.") with no forget word or phrase that is not
negated (`known_faces::refuses`, `remember::forgets_read`; "No, just forget
it.", "No no, delete it.", "No, drop it." and "No, I don't need it." stay
the model's call) drops the hold, and
the model's `forget` on that line is answered that they said no, nothing
was forgotten and it is still kept, and to say only that it kept it
(`remember::said_no_told`). That note names the thing asked about only in
the private room or with one face in view (`services::owner_alone`, the
private read-backs' gate); otherwise it names nothing. A line that says
forget and takes it back, a forget word negated and one not ("No, don't
keep it, forget it. No wait, don't delete it."), runs nothing either: its
`forget` is answered to ask once more, "Should I forget it?"
(`remember::FORGET_ASKED_AGAIN`), the hold is kept for one more answer,
judged the same way from then, and such a line again drops it
(`remember::still_unclear_told`). A yes after its
30 s is journaled "too late", whoever the line is by then; one not theirs
says why after "not the same person": "no one known on the line", "theirs,
in a later session" or "another person" (`second_provider::not_theirs`, ids
never said; Thirteen's row on #5627, a yes 42 s after the hold read as
another person's). A yes in time from no one known on the line (no face in
view, an unknown face, a line carried in their conversation going on) is
dropped and kept, and, as for an unseen yes, the model is told that it
did not count, that nothing was forgotten and it is still kept, and that it
may ask them once to say it facing the lamp (`remember::unknown_yes_told`,
#7454: on lamp-06c1 the model was told nothing and could say it was
forgotten). The same note is told for every held forget whose yes is
dropped as too late, from no one known or as theirs in a later session:
a one-face forget's next line after its 30 s or an ordinary held forget
after 60 s (#7478). A yes
dropped as another known person's is told only that it was not theirs to
give and nothing was forgotten, with nothing of what was held, since the
yes is not the person's it belongs to (`remember::not_theirs_told`); a
late yes is judged by whose it is too, so a late yes from another person
is told that note. **For a one-face forget, any line takes the hold, so these notes (and
an unseen yes's) are told only when the model's round on that line calls
the held forget, naming nothing else**: the same door as `Taken::Agrees`
(`second_provider::told_on_forget`, `Taken::OnForget`, the Reviewer-lead's
P2 on #7490). The note is that call's answer and the call runs nothing. A
line the model answers with no `forget` ("Good morning." an hour later,
another person's unrelated line, a question from someone unknown within
the 30 s) is told nothing, and the hold is gone as before. A held forget
that is not one-face still needs a plain yes first, and its note is told
before round 1. A late line from no one known names neither the kind of
thing held nor its call (`remember::unknown_late_told`, #7490).
A held keep's dropped yes is not told. **A hold has
a clock of its own:** past its window (30 s one-face, `HELD_FORGET_FOR`
60 s otherwise) plus `remember::HELD_FORGET_GRACE` (15 s), the next line
lets it go silently, journaled with its call name and the seconds only:
nothing runs, the thing stays kept, nothing is told, and the line goes as a
plain line. So "forget my bike lock code" an hour after an unanswered
question is a new ask, held and asked or run as any forget, never a late
yes (the first builder on #7490). Only a line within the window plus the
grace can be told one of the notes above. If the line is no longer theirs when
the forget runs (another face or voice came in), nothing is forgotten and
the model is told it is still kept; it never runs in the room's scope
(`remember::AGREED_FORGET_NOT_NOW`, Thirteen's P3). A no, any other line,
silence or 30 s passing keeps it; a yes from another face, or an unseen yes outside the private room,
runs nothing. A bare forget, several or no matching kept things, two faces
in view (the line is nobody's by one face) and the Live route are refused or
run as before. A one-face forget it does not ask about is journaled with why
("…names no one kept thing of theirs: not asked: two or more kept things
match the words (2)", or forget-all off, the model named a `source_id` on a
line that names no subject, listing failed, listing may be cut, no kept
thing matches; ids and counts only, never the words they asked to
forget; `remember::ForgetNotAsked`, Thirteen's row on #5627). A TV saying "forget my umbrella" is therefore asked, never run.
**A forget request is never itself a memory** (#8038, lamp-06c1, 20 Nov: the
observation pass kept "they want the lamp to forget the kayak paddle" from a
held forget, and every later forget of it matched two rows). On the second
route, every `forget` or `forget_everything` the model calls marks its
request kept out of the journal and counts as a forget for the observation
pass (`remember::forget_called`), whatever becomes of it: run, held for
their yes, asked about once, or refused before the memory. Decided by the
call, never by the words, as the Live route's dispatch already does. Always on
(#10166), a forget their
own words asked for on this line, or a held one, that is refused before the memory (the one-face rule, in
the round, after the late look or on a held forget's run; their yes to a
held forget not seen said; or the never-kept note,
`PAI_MEMORY_FORGET_NEVER_KEPT`, off in the product) drops the conversation's
thread and running notes (never the waiting service write) once the round's
calls are answered, else at the turn's end, else at the start of the next
request before its chat is told the thread, as a forget the memory answers
does, so what was said before it is never told to a later turn's chat
(lamp-9adf, 11 Dec: two forgets that never reached the memory left a code
said a minute before in the thread, and the code was likely told back from
it; not proven, the lamp's journal no longer has the run). A forget while it is held, asked about once, or unasked drops nothing. Known gap: a one-face forget asked the turn before and refused on a plain "Yes." drops nothing (no asker on such a line, so `asked_just_before` never holds).
Test: `second_provider::tests::person_scope_seen`
`with_the_switch_a_refused_forget_they_asked_for_drops_the_talk`.
In the one-face pick, an observation matching beside exactly one kept thing is no
second match (`remember::one_kept_among`, by the rows' kinds from a second
`kept` listing without observations), and their yes to that forget takes
those observations with it by id (`remember::agreed_forget_observations`).
A forget not asked for two matches, none, or no one thing named is told
that cause (`remember::FORGET_SEVERAL_MATCH`, `FORGET_NO_MATCH`,
`FORGET_NAME_ONE`), and the journal says "forget not run: <why>"; it is never
given the one-face refusal (`ONE_FACE_FORGET`: "Nothing was forgotten or
changed. Say it again when only you are in front of me."), since their face
was in view. A cause
of the lamp's own (forget-all off, a listing failed or may be cut) is refused
as before. **Nor
anything destructive, or acting for them beyond saving and recall** (the
privacy read on #5592): a `remember` that corrects a kept thing by id
(`replaces`, `remember::corrects`) is refused like a forget, and without an
id the plain correction matcher is skipped, so the keep is kept plainly and
nothing is replaced; `keep_rule`, `list_rules` and `forget_rule` are refused;
`set_role` and `end_role` are refused too, leaving the held role unchanged
(but see `PAI_ONE_FACE_FORGETS_ON_YES` above: in the private room they run on
the request);
`cancel_reminder` and `snooze_reminder` are refused unless
`PAI_ONE_FACE_REMINDERS` is on (the 4 Nov acceptance); and the line has no
services owner (`services::owner_of`), so no `service_read` runs for it,
unless the private room (`PAI_PRIVATE_ROOM`) already gives every line one.
The after-conversation observation pass never retires a kept thing for a
conversation one such exchange was filed in: with `PAI_MEMORY_REPLACES`,
its proposals reach `tidy_apply` without `"replaces"`, kept plainly
(`Conversation::filed`, `remember::job_replacing`; Thirteen's P2 on #5592).
A plain new keep still writes. A line their face was seen saying is as
before. The privacy limits hold: a second
face, an unknown face, no face, another voice before the line or heard as
it is judged (`another voice in the conversation`), and it is the room's,
keeps and all; a carried line is never read (#5508). **Known risk, accepted
with the switch:** a guest speaking off camera while their face sits silent
and alone in view, with no other voice heard, is told their recall, hits
and thread. **Writes happen too:** filing the exchange in their record is
the owner's "saving counts", so a guest's words can be filed as theirs, and
their day recall and the nightly extraction (if it is ever on) may take
them as theirs. The
lead's ruling on #5522 said a lone face never counts for reads; this rests
on the memory owner's 16:43 word and the PM's 16:46 reading, so the lead
confirms before the switch goes on. Off,
the one-face rule is as above, byte for byte. Tests:
`second_provider::tests::person_scope_seen::a_lone_known_face_never_read_speaking_writes_its_words_in_their_memory_and_record`,
`with_reads_a_second_face_an_unknown_face_or_another_voice_is_the_rooms`,
`with_reads_a_forget_the_mouth_was_not_read_saying_never_runs`,
`with_reads_a_forget_their_mouth_was_read_saying_runs_as_before`,
`with_reads_a_correction_is_refused_and_a_plain_keep_still_writes`,
`with_reads_rules_are_never_kept_listed_or_forgotten`,
`with_reads_a_reminders_cancel_or_snooze_is_refused_unless_one_face_reminders`,
`services::tests::an_off_camera_guests_read_my_mail_with_the_owner_silent_alone_in_view_runs_no_service_read`,
`remember::tests::a_one_face_lines_exchange_is_journalled_in_their_record_with_the_switch`,
`remember::tests::room_speaker::with_reads_a_one_face_conversations_observation_never_retires_a_kept_thing`,
`memory_scope::tests::a_one_face_line_with_reads_is_read_as_its_persons_and_forgets_need_the_mouth`.
A line kept as yours while you were the only face in view can include words
someone else said out of view.

**Their reminders on such a line** (`PAI_ONE_FACE_REMINDERS=on`, on in the
product, the memory owner's call on 4 Nov): the line's keep decides its
reminder reads too. Its `list_reminders`, `cancel_reminder` and
`snooze_reminder` ask the Schedule as the person its keep goes to
(`ScopeLease::kept_by_one_face`, `tools::schedule_whose`), so they hear their
own reminders and the room's (`Asker::may_see`), never another person's. On
lamp-29e7 on 3 Nov the person's face was alone in 17 of 17 looks, read
speaking in 0, and "What reminders do I have?" left out their own reminder.
Nothing else widens: recall, hits, notes and context stay the room's, as
above, and a second face, an unknown face, another voice, a narrow after it,
or either switch off leaves the line the room's. Known risk, accepted by the
memory owner on 4 Nov: a voice not seen saying it, with the person's face
alone in view, hears the person's reminders and may cancel or snooze them.

### Talk notes and the running summary

With `PAI_CONVERSATION_SUMMARY=on` (on in the product, the pai-memory
owner's decision on #4479; the second route only), this is what is kept of a
conversation beyond its exchanges, and for how long:

- **The running summary** of a long conversation: the exchanges about to
  leave the chat's view are folded, after the reply and off its path, into
  one note a scope (a person's memory id, or the room's): what is going on
  now, then the facts said. **RAM only**, never on disk; told only to that
  scope's own turns as background. It never takes a turn out of the
  history: every utterance is still sent the last 12 exchanges of the last
  10 minutes word for word, whatever the note holds (#11506: on lamp-52e6
  on 18 Dec, once 7 exchanges were folded into a 61-byte note, "how many
  questions did I ask?" saw only the newest few;
  `worker::recent_turn_tests::after_a_fold_the_last_twelve_of_ten_minutes_are_told_word_for_word`).
  Gone after 10 minutes with no exchange
  of its scope, and at any forget, by voice (`forget`,
  `forget_everything`) or from the app (`memory/forgot`, above): a note
  being made then is never kept. Each fold's job carries today's local day
  (`"today": "<Weekday> YYYY-MM-DD"`, `conversation_summary::today_here`;
  none while the lamp's zone cannot be read), and the prompt asks for any
  day as the day itself ("Friday 6 November"), never a bare weekday,
  "tomorrow" or "yesterday" (#4753: on lamp-06c1 on 30 October a talk note
  kept "is hosting a dinner on Friday", wrong when read on another day).
  Test:
  `conversation_summary::tests::the_job_carries_today_and_the_prompt_asks_for_whole_days`.
- **The talk note:** at each conversation's end, that scope's running note
  (the rest of the conversation folded in) is **kept on disk** in the lamp's
  memory as the conversation's talk note, in the same scope: a known
  person's in theirs, the room's in the room's. A conversation too short to
  have a running note keeps none, and says so with a count only
  (`talk note: none kept ... (no_note=N)`). A conversation ends 45 s after
  its last line, a remember line included: such a line is never
  journalled, but it moves the writer's idle clock as a journalled line
  does, so a talk that goes quiet on "remember that ..." keeps its note
  (#10486; before, it was cut 45 s after its last journalled line, before
  its note existed, and kept none). That remember line's words fold into
  the note like any other line's, as mid-talk ones always did. Only
  `remember` does this, and only for its own scope: a `forget` or
  `forget_everything` does not (it ends the talk, or would carry later
  lines into a talk that keeps no note), nor a rule or role call, nor a
  person's remember in a room talk, nor a remember in a request that
  also forgets, or is a reminder, app call or care line. A talk ended by a
  forget still keeps no note.
- **How long:** **until it is forgotten. Talk notes never expire**, not even
  after their own exchanges age out at 30 days (the pai-memory owner's
  decision 1a).
- **Who finds it:** only a `recall` finds it (never a session's note, a hit
  or the observation pass's previous): the asker's own, marked theirs, and
  the room's, told as the room's. **The room's talk note can be found by
  anyone in the room, an unplaced voice included**; that is intended
  ([switches.md](switches.md)). Another person's is never told. With
  `PAI_MEMORY_NUMBERS_RECALL_FIT=on` (off unless set, off in the product
  until the memory corpus gain; off, every note told as before, #8570
  S8), a
  recall's talk notes are told only while the whole answer, its partial
  span's note included, fits the 4,096
  bytes of one tool answer (`pai_gemini::MAX_TOOL_JSON_BYTES`, less the
  64 bytes `records_recalled` leaves), counted with the note a partial
  span is marked with after them (`remember::told_bytes`): the first note
  past that room, and every note after it (the room's after theirs), is
  left out whole, so what is told keeps the order asked, and the journal
  counts them (`remember::talk_fitting`); the recall's own entries are
  never left out. Records are sized against the same count. When everything fits, the ask and the
  answer are as before. On lamp-06c1 (25 Nov req 437, 26 Nov S8 req 146)
  6 entries and 2 notes passed 4,096 bytes, and the whole recall was told
  as the memory not answering.
- **What removes it:** `forget_everything` (and the app's forget of the
  person, `forget_person`/`forget_all`); a targeted forget of one of its
  source exchanges, or of a kept thing or an observation from the same
  exchanges, even after those exchanges expired (their ids are kept,
  [memory-days.md](memory-days.md)); and, for a room's note, room lines
  adopted by someone known take it.
- **Not kept:** under `PAI_MEMORY_PERSONAL_NEEDS_FACE=on` (in the product),
  **a room conversation keeps no talk note**, since a conversation nobody
  known was seen in keeps nothing (reviewer-three's P1 on #4479). A line
  answered in a held scope (a face's gap, or carried as above) is never
  folded into a running note or a talk note.
- **The journal** has counts and sizes only, never a note's words.

**A carried line's keep waits for their yes**
(`PAI_CONVERSATION_CARRIED_SAVES=on`, #4339, a privacy-rule change approved
on 30 Oct, with the first builder's call on #4508): carried, a line kept
nothing, so "We booked the Pine Hill Hotel" said with the face slipped got "I
can't save that just now". With the switch, a carried line's `remember`
(`ScopeLease::save_carried`) is declared but not written: it is held in RAM,
never journalled, for the carried person's own yes, as a held forget is
(`hold_carried_keep`, `take_held_forget`). The model is told "Not kept yet"
(`remember::held_keep_told`) and asks once, "Want me to keep that for you?";
the hold stands only if the reply said whole asks it
(`remember::asks_about_keeping`: "Should I keep your lucky number as
fifty-three?" and "Want me to keep Thursday book club for you?" do; on
lamp-06c1 on 5 Nov, S14, both were missed and the keep dropped). Their plain yes on the next spoken line,
within `HELD_FORGET_FOR` (60 s), with their own face seen saying it and no
other (`PAI_EYES_SPEAKING`, `speaking_faces::seen_saying`), writes it in
their scope, and the reply says it is kept. With
`PAI_KEEP_QUIETLY_ONE_FACE=on` (on in the product unit; the memory owner's
rule, "mouth detection only blocks the forget and nothing else"), their
plain yes on a line theirs by the face-in-view rule
(`ScopeLease::by_one_face`: their known face the one face in view, or the
line carried and read as theirs, no face seen speaking it, no other voice
heard) lets it go too, with no face seen saying it; another face seen
speaking the yes, another person, a line with no such rule and every held
forget's yes stay as above. The yes may say the keep back
(`known_faces::plain_agreement_to_keep`): "Yes, please keep that.", "Keep
it." alone, or "keep off" beside a yes, which is how speech to text heard
"keep that" on lamp-06c1 (5 Nov, S14 run 14:21, request 424: "Yes. Please
keep off.", and the brother fact was never kept). "Off" counts only right
after "keep" and with a yes word. A keep said back with no yes word may
have only "please", "lamp", "for", "me" or a thanks around it, so a
question whose "?" was lost ("Do you keep that", "I'd keep it") is not a
yes and is asked about once more (#5572's privacy read). Any no ("No, keep
off.", "Don't keep it.") refuses. An answer from them, in time, that is neither a yes nor a no
(`known_faces::unclear_answer_to_keep`: at most 6 words, a yes word or
"keep"/"save" among them, no word of a no, such as "Yes. Please key that."
or "Keep off." alone) is not dropped unsaid: the hold stays for that turn,
the model is told to ask once more, "Should I keep that?"
(`remember::KEEP_ASKED_AGAIN`), and the hold stands if that reply asks it.
It is asked again once only; a second unclear answer drops it. The ask
runs and reads nothing, so it needs no face seen saying it; the yes after
it still does. What is written is the carried
line's own heard words, held with the call: the yes is taken as a yes to the
lamp's offer about that line (`ScopeLease::release_held_keep`), since the
offer itself was told as the room's and no offer of theirs is in the thread
(lamp-06c1, 6 Nov, C55: the yes ran, but kept nothing as a yes alone). Their face merely in view is not
enough: it is in view while a guest speaks off camera (Reviewer-three, 14:46).
Anything else drops it, writing nothing anywhere: no yes, a yes not seen (the
model is told it did not count), another face seen saying it, a forget, the
conversation ending, or a minute passing. Without the eyes reading speaking
nothing is held, and the keep is refused ("Not kept"). The carried line's
exchange stays out of the journal, so no statement in it becomes their
observed fact. Its scope stays held for everything else: no recall, note or
hits, no `forget`, `forget_everything`, rule, face or yes. A line admitted
held only by a face's gap (`PAI_FACE_GAP_HOLD`) holds nothing, and a
narrowed line (another face seen speaking it) is the room's. The rolling
summary and talk notes leave carried lines out. Risk, left: their own seen
yes confirms a keep whose words someone else may have said; they hear it
asked first. A same-voice check (`same_voice_releases`, a hook, never true
yet) is the follow-up.

**A carried line reads and keeps as theirs** (`PAI_CONVERSATION_CARRIED_MEMORY=on`,
off by default; the memory owner's decision of 9 Nov after lamp-06c1's S14
run on build 10824, where every carried line refused its recall, "no face
was seen speaking it", so 11 of 14 asks failed though the facts were
stored). A line carried in full for a known person P (the carry above,
unchanged: never one carried for a keep only, nor one admitted held only by
a face's gap) is treated as a lone known face's line is with
`PAI_PERSON_SCOPE_ONE_FACE_READS` (`ScopeLease::read_carried`): its scope
is P's and not held, so recall, hits, the memory note and P's thread read
P's memory (and the room's, as P's reads do), and its `remember` is written
in P's scope at once (`remember::run_one_face_keep`), not held for a yes;
it wins over `PAI_CONVERSATION_CARRIED_SAVES`. It never forgets, retires or
changes: no forget of any kind, no correction (`replaces`), no rule kept,
listed or forgotten and no yes runs on it, and the lamp is told nothing was
forgotten or changed, and to say it again when only they are in front of it
(`ScopeLease::forgets_need_mouth`,
`second_provider::one_face_refused`); it holds no forget for a yes. One
exception, with `PAI_NAMES_RENAME_YES`: a face rename asked on it is held
for P, and P's yes on it runs a rename held for P
(`held_rename::carried_one_face`, docs/eyes.md; the memory owner's OK on 13
Nov, #6859). Its
exchange is still kept out of the journal, the rolling summary and talk
notes (`ScopeLease::reads_carried`). It needs the one-face rule's tracker
(`PAI_PERSON_SCOPE_ONE_FACE` on and acting) showing no other voice in the
conversation, nor, with `PAI_CONVERSATION_CARRIES_PAST_SILENT`, its sign
of another person (`second_provider::no_other_voice_shown`, failing closed):
with no tracker, a carried line stays held and the room's, as with the
switch off (Thirteen's P2 on #5842). Since 10 Nov it acts without a voice
print for the rules (the memory owner's call; `Engine::reading_carried_where_heard`).
It also needs the rule to
have judged the line's own voice (a line it skipped is narrowed to the
room's), and P's own face the one face in view through the line by the
one-face count (`SpeakingFaces::one_face_in_view`): P seen only in the 5 s
before, then gone, is carried but never read as P's (Jarvis's P2 on #5842).
Another voice the one-face rule
recorded in the conversation, before the line or as it is judged, makes it
the room's, keeps and all; a carried line for P never reads anyone else's
memory. Risk, accepted with the switch: a guest off camera while P's face
sits silent and alone in view, no other face or voice shown, is told P's
recall and may add a keep to P's memory.

**Cut words keep the scope their own line settled.** On lamp-0c4e (10 Nov)
a carried ask (request 238, "Yesterday, I told you to remember that I like
Jasmine tea. Remember?") was read as P's, its memory told with 3 hits, then
cut before its answer played by a 0-word line (239), which answered its
words in its place (`PAI_JOIN_CUT_WORDS`). The rule never judges a line
with no words, so the "rule never heard its voice" narrow above made 239,
and so the answer to 238's words, the room's: "nothing in my memory says
that". Now a line whose words are settled as a known person's, every check
on its own voice done, is marked with whose and how
(`memory_scope::mark_said_line`: `SaidAs::Seen`, their own face seen saying
it; `SaidAs::ReadCarried`, read as carried
here); any narrow takes the mark off. A carried line with no words of its
own whose only reason to narrow is that the rule never heard it (this
switch's, or `PAI_CONVERSATION_CARRIES_PAST_SILENT`'s) waits for the words
it may answer in its place: when every part of them was settled as the
person it is itself carried for (`second_provider::said_saying`), it keeps
its own scope, theirs, and answers them so; any other words, or none, and it
is the room's as before. It adds nothing to whose the words are, and never
more than its own carry gives it. A line with words that no rule judged
(held as a short sound, its own echo) is still the room's, and another
voice shown, or any later narrow, still makes it the room's. Tests:
`second_provider/tests/person_scope_seen.rs`
`with_carried_memory_cut_words_answered_by_a_0_word_line_stay_theirs`,
`past_silent_cut_words_answered_by_a_0_word_line_stay_theirs`,
`past_silent_alone_seen_words_answered_by_a_0_word_line_stay_in_their_conversation`,
`with_carried_memory_cut_words_answered_by_a_held_line_with_words_are_the_rooms`.

The old request and response shapes remain accepted. `recall` now selects
by FTS5 rank and still returns the selected raw entries in chronological
order; it does not return observations. New operations are:

For a `recall_v2` day or span without a query, current kept facts receive
bounded result slots before recent exchanges. A voice span result the
store says has `more` (one past its count, or one its bytes left out;
theirs or the room's), or, from an older memory with no `more`, whose
entries and the room's together fill the six-entry cap, carries
`partial:true` (#3627), as does a known person's whose answer used the
whole budget so the room's was never asked, with a note telling the model not to
claim that other days in the span were empty (lamp-06c1, 26 Oct: F39 said a
broad week had no earlier memory, F55 showed six recent exchanges filling the
cap; F56 on this rule told an Oct 21 allergy and said it was partial). A
broad request can still need a narrower topic or day for a complete answer. The content-free voice log
`recall shape query=... day=... span=... history=...` records which form was
sent without recording words or dates.

```json
{"op":"search","person":"everyone","query":"cà phê","limit":8,"max_bytes":4096,"history":false}
{"op":"append_linked","at_unix_ms":1791892800000,"heard":"My coffee?","said":"Black.","source_ids":[2]}
{"op":"append_linked","person":"p-be9688998f085098","at_unix_ms":1791892800000,"heard":"Who am I?","said":"Minh.","source_ids":[],"rule_ids":[1]}
{"op":"forget","id":2}
{"op":"session_open","session":"voice_1","max_bytes":1200}
{"op":"session_close","session":"voice_1"}
{"op":"conversation_end","conversation":"turn_1","source_ids":[1],"previous_ids":[]}
{"op":"conversation_end","conversation":"voice_1","source_ids":[1],"submit":true}
{"op":"tidy_apply","job":"j1","observations":[{"text":"Prefers black coffee","category":"preference","source_ids":[1],"supersedes":null}]}
{"op":"forget_said","speaker":"p-be9688998f085098"}
```

These are shapes, not an ordered script: IDs must come from successful
responses in the same person's store. `search` returns ranked records with
their provenance; `forget` returns a count after removal and index checks.
The base `remember` may also name the person's own exchanges it came from,
`{"op":"remember",…,"source_ids":[3]}` (#1693); forgetting it then removes
them, one step back. The legacy store ignores them.
With `"once":true` (#2176, the voice's `PAI_MEMORY_REMEMBER_ONCE`), a text
the same person already keeps, active and the same words, ignoring case,
spacing and a final punctuation mark (and, in a person's own scope, a leading
"my" or "the": C81, stock 10538 on lamp-06c1, 6 Nov, "The gym locker code is
441." kept and "My gym locker code is 441." kept again; and before it the
"They said: " a line kept as heard leads with: C81, stock 11091, 10 Nov,
"They said: my gym locker code is 441." is "Gym locker code is 441."; never
in the room's, where "my" is whoever said it, `days::own_text`; and in
either scope a whole number word from "zero" to "nine" read as its digit,
with each run of single digits one number, so "four four one" and "4 4 1"
are "441": C81, stock 12226, 12 Nov, "They said: my gym locker code is four
four one." kept as heard and "My gym locker code is 441." kept again as a
new id; "someone" or "tone" stay words, "oh" is never zero, and the kept
text is never changed, `days::digit_text`), is answered
`{"ok":true,"id":24,"existing":true}` with that kept thing's id, and no
entry is written; it gains this conversation's `source_ids`, so forgetting it
removes both conversations' exchanges
([the rule](memory-days.md#request-contract)). The
legacy store ignores `once` and keeps the text again.
With `"replaces":8,"shown":[…]` (#2510, the voice's `PAI_MEMORY_REPLACES`),
the text corrects kept thing 8, which must be the same person's, kept,
active, not newer and among `shown`; it is answered
`{"ok":true,"id":9,"replaced":8}`, the old one only history, or refused
with a `reason` and nothing written
([the rule](memory-days.md#request-contract)). The legacy store ignores
both.
With `"on":"2026-10-24"` (#1693, the voice's `PAI_MEMORY_EVENTS`), the
kept thing has that day (`event_days`) when it is a real day from the
local day of `at_unix_ms` to 60 days after it; any other `on` is dropped
and the thing kept undated. A dated kept thing is given by `follow_up` with
`events`, once, after its day. The legacy store ignores it.
With `"profile":true` (the voice's `PAI_MEMORY_PROFILE`; the owner profile
idea of [memory-tiers](memory-tiers.md), adapted), `session_open` fills the
note with preferences and kept facts first, in at most 600 bytes, then the
rest as before under the same cap, from the same candidates
([the rule](memory-days.md#request-contract)). An older memory refuses it.
With `"rich":true` (the voice's `PAI_MEMORY_NOTE_RICH`, #9389, on in the
product unit), a known person's session note may be up to `max_bytes` (the voice's
`PAI_MEMORY_NOTE_BYTES`, default 16,384, at most 32,768, on the second
route; the room's, and the person's on the Live route, stay 1,200, within
Gemini's 16,384-byte instruction; the second route then sizes what it tells
after its steady prompt by its own 65,536 bytes, `SECOND_TOLD_BYTES`) and carries their summary in its own `"summary"` field (their latest
weekly chapter, else their newest talk note, at most 8,192 bytes), told as
background and never listed; every note's facts are ranked promises and
dated first, then kind weight times recency, at most 20 (so the room's and
the person's leave the voice's 64 sources room for recalls); the voice reads
the open's answer to four times the cap and 4 KB
([the rule](memory-days.md#opt-in-voice-client-task-29)). Absent, the note
is unchanged byte for byte; an older memory refuses it and the session has
no note. With `"nightly_summary":true` as well (the voice's
`PAI_MEMORY_NOTE_NIGHTLY_SUMMARY`, #9395, off unless set, on in the product (#9674), only with a rich
note), the known person's own note also holds their latest nightly summary
("Nightly summaries" below) in `"about"`, the note's first field, ahead of
`"summary"`; with `"about_most":N` too (the voice's
`PAI_MEMORY_NOTE_ABOUT_MOST`, off unless set, 640 in the product, #9674), cut to at most N bytes at a
sentence's end. With `PAI_PRIVATE_ROOM` off, a person's note, rich or not, is
never told to a turn in a name the eyes hold: that turn is told the room's; the lamp's own lines to its
owner keep the owner's ("Second route context scope"; S5).
With `"habits":true` (sent by the voice with the Days client,
#9425), the owner's own session note also holds up to 3
of their cited nightly patterns (each seen on at least two days, at most 300
bytes, never one naming health, money or another person, "they"/"their"
or a capitalised name such as "Linh" included, even a place like
"Saltmarsh": safety over recall) in its own
`"habits"` field, and the voice tells them after the person's rules as a
hint: used to fit answers and suggestions, never said as noticed, never an
order. The voice sends `habits:true` only on the lamp owner's own open (Days itself answers any known person who asks); no other person, the room or a guest gets habits.
Profile lines are not repeated there (already told as preferences). A
forget of any cite takes the pattern from the next note. Absent,
the note is unchanged byte for byte; an older memory refuses it
([the rule](memory-days.md#request-contract)).
With `"role":true` (the voice's `PAI_MEMORY_ROLE`), `session_open` also
answers the known person's role (`"role"`, a name or null); `role_set_session` and
`role_end_session` keep and end it ([the rule](memory-days.md#request-contract)).

Role writes use the adopted person's session and generation, checked by Memory
in the same transaction as the mutation. An app forget invalidates that session,
so a delayed set cannot restore its role and a delayed end cannot erase a fresh
role. Voice never opens a new session to authorize an old role action. Updated
Memory refuses legacy unfenced operations; updated Voice sends only the new
operations, which older Memory rejects. An older Voice and older Memory pair
still has the previous unfenced behavior.
External forget notifications are polled every 500 ms off the turn path when
conversation summaries are enabled; the cached role can remain visible until
the notification is handled. With summaries disabled this notification path
does not run, so the interval does not bound cache visibility. The storage
fence does not promise an atomic cross-process speech cutoff.

An older memory refuses them.
`session_open` returns a frozen `snapshot`; default `conversation_end`
returns bounded model `input`, without invoking a model. With `submit:true`,
the current build validates references and returns
`{ok:true,submitted:false,reason:"model_unconfigured"}`, allocating no job.
`tidy_apply` returns the new observation `ids`.
See [the full wire contract](memory-days.md#request-contract)
for fields, errors, retries, invalidation and caller responsibilities.

### Nightly pass B

With `--memory-days`, `nightly_prepare` and `nightly_apply` run a nightly
model pass for one known person (the memory owner's extraction plan C, step
B, 3 Nov; the voice's `PAI_MEMORY_NIGHTLY`, with patterns and feelings
behind `PAI_MEMORY_NIGHTLY_PATTERNS` and `PAI_MEMORY_NIGHTLY_FEELINGS`, each off
unless set, even with it on; all three on in the product by the memory
owner's call on 5 Nov). It keeps episodes, facts, profile lines, patterns,
what is ahead and feelings from that person's own records of a day, each
item checked alone, a bad one dropped and counted: Tiers' kinds and rules
(memory-tiers, `tiers/recall-adapter`) without its all-or-nothing night.
No health, money or other person's private matter is kept unless the
person asked the lamp to remember it. Profile lines join the session
note's preferences; the rest are found by `search` and `recall` with
`nightly:true`. Episodes, feelings and patterns fade after 90 days
unused (found by a search or recall, or a pattern seen again, is use), and
at the 512-item cap the least used of them gives way to a new item, never
one resting on a kept thing. Nothing is spoken or shown. Any forget a person asks
(`forget`, `forget_last`, `forget {about}` found or not) marks the day, and
the night passes over their exchanges of that day said before it and the
forget's own turn, so a line said, never kept and asked to be forgotten is
not kept overnight (El's option 2 on #5333). The legacy store answers
`unknown_op`. Rules and limits: [memory-days.md](memory-days.md), "Nightly
pass B" and "Forget marks".

### Weekly chapters

With the voice's `PAI_MEMORY_WEEKLY_CHAPTERS=on` beside
`PAI_MEMORY_NIGHTLY=on` (off unless set; on in the product unit since the
owner's yes on 16 Nov, C109), the night thread also writes one
short chapter (at most 600 bytes) of each known person's week, once, the first
night after the week ends, from the items the nightly pass kept that week
(`weekly_prepare`, `weekly_apply`). A chapter is never in the session note
(but as a known person's summary in a `rich` one, `PAI_MEMORY_NOTE_RICH`,
#9389, on in the product unit): only a known person's own recall naming a day or a span ("what did we talk
about last week") is told at most two of their chapters (`chapters`). Never
the room's; a forget of anything under it, forget everything and forgetting
the person take it; it closes 90 days after its week. Rules and limits:
[memory-days.md](memory-days.md), "Weekly chapters".

### Nightly summaries

Leo's proposal #9395, off unless set, on in the product (#9674). With the
voice's `PAI_MEMORY_NIGHTLY_SUMMARY=on` beside `PAI_MEMORY_NIGHTLY=on`,
the night thread also keeps one short "who this person is" summary per
known person, rewritten after a day of theirs was applied that night: one
call, from their last summary and their current nightly items (episodes,
facts, profile lines, what is ahead; feelings only with
`PAI_MEMORY_NIGHTLY_FEELINGS=on`), never from their words
(`summary_prepare`, `summary_apply`). It is checked as a chapter is (it
cites the items it rests on, a third of its words are in them, no health,
money or another person's private matter unless every cited item rests on
a kept thing) and kept in place of the last one; one that fails is dropped
and counted, and the last one stays. The lamp's owner first: their days
and summary lead the night's queue, the night's last call is held for
their summary, and theirs may be 4,096 bytes, anyone else's 1,024 (1,024
each on a lamp with no owner). Never the room's, a rules scope's or a
guest's. A summary rests on every item it was given and what its last one
rested on that is still there: a forget of any of them, forget everything
and forgetting the person take it, and the next night writes it again
without what went. An item closing or fading only leaves its sources: the
summary stays. Never searched or listed: `summary` reads it, and a rich session
note holds it first with the voice's `PAI_MEMORY_NOTE_NIGHTLY_SUMMARY=on`
(#9395, off unless set, on in the product (#9674); with `PAI_MEMORY_NOTE_RICH=on`
only): the known person's own summary, never another person's and never in
the room's note, in its own field `"about"`, the note's first, told as
background ("The second's "about" is who they are, written from earlier
talks: let it shape how you talk with them, but never read it out, list it
or bring it up yourself."). It takes the summary's room first (8,192 bytes
and half the note's cap); the weekly chapter or talk note in `"summary"`
gets what it leaves, and one that no longer fits is left out. A forget that
takes the summary invalidates the person's frozen notes, and the next note
has none. Its own switch, not this one: this one's lamp row measured the
night alone, and the note's bytes and turns need their own. Off, no summary
op is sent and the night runs as before; with the note switch off, every
note is byte for byte as before. Rules and limits:
[memory-days.md](memory-days.md), "Nightly summaries".

### Habits over nights (knowledge)

#9425, no switch of its own: it rides on `PAI_MEMORY_NIGHTLY_PATTERNS`
(on in the product), for the lamp's owner only (`person::owner_ids`; no
owner, none). A habit's evidence builds up night after night, in the same
nightly call (no call or token added). The owner's day prepare is sent
`knowledge:true`, so `existing` also lists up to 16 of their live
patterns (`nightly::KNOWN_PATTERNS`, most recently used first, each with
its `days` as a count and its newest day as `last`, so a long habit's day
list never crowds the records out of the 64 KiB input), and the prompt adds `nightly_prompt::KNOWLEDGE_RULE`: a
pattern shown again is given again citing its id and this day's record ids.

The grow check in `nightly_apply` is structural only, with no word
matching (`nightly::Apply::grow`): exactly one cite is a live pattern of
the person's that this job's `existing` listed; every other cite is one of
the job's own records (that day's, still there, not forget marked) said or
kept as the person, not a guest's line in their record (`lamp_words`); and
the pattern's own text, re-checked at each grow, names no health,
medicine or money (`nightly::private`, unless every record is a kept
thing) and no other person (`sensitive::sensitive_text`), else
`private_kind`; two live patterns cited in one item is `shape`, and with
patterns off every item is `off`. Then every cited record becomes the
pattern's source (`INSERT OR IGNORE`), always, with no cap, so a forget of
any record of any day it counted takes it; it is used now and the day joins
its `detail.days`. It counts as an accepted pattern with its own id. Its
day already there, the records are still linked and the answer is
`restates`. What bounds the sources is what already bounds the records:
only the person's own records of the job's day are linked (7 an item, at
most a batch's 128), and exchanges expire at 30 days with their links, so
a habit holds at most the cited records of its last 30 days (about 210 at
one item of 7 a night; kept things, which never expire, are the person's
own and few). The queries that read a pattern's sources go by
`sources`' primary key (`child`) or its `sources_parent` index: the note's
count (`days::note_habits`), the forget walk (`nightly::with_doomed`) and
the fade check; a prepare's `existing` reads none. Known limit: the cites are not checked for
relatedness (no word matching, #10529), so an unrelated own record of the
day cited with the pattern adds that day and keeps the habit told.
It is never written again as a new row, and a cite of another person's
pattern is an `unknown_source`. A forget of any record it gained takes it
(`nightly::with_doomed`), as for its first cites; a record forgotten
before the apply adds no day (`forgotten`). Exchanges expire at 30 days
and their `sources` links with them, so without this a habit older than a
month fell under the note's two-source bar.

Told at session open as before (memory-days.md, "Habits in a person's
note"), owner only, never spoken, listed or treated as an order. A habit
whose newest day is more than 28 days old (`days::HABIT_QUIET_DAYS`) is
not told; grown on a new day it is told again; unused for 90 days it is
deleted (`nightly::FADE_DAYS`). Patterns off: no `knowledge` is sent and the
prepare, the prompt and the apply are as before, byte for byte. An older
pai-memory refuses the field (`bad_request`), so the voice and the memory
ship together. Tests: `nightly::tests::a_live_pattern_grows_only_from_a_cited_record_of_the_day`,
`a_restart_mid_night_grows_a_pattern_once`, `a_private_pattern_never_grows`,
`a_pattern_grows_only_from_its_own_persons_lines`,
`a_forgotten_record_adds_no_day`,
`a_quiet_habit_is_not_told_and_comes_back_when_seen_again`,
`a_habit_past_sixteen_sources_keeps_linking_and_a_late_forget_takes_it`,
`grown_sources_keep_a_habit_told_after_its_first_exchanges_expire`,
`with_patterns_off_nothing_is_listed_or_grows`; the voice's
`nightly_tests::knowledge_goes_only_to_the_owners_day_with_patterns_on`.

### Nightly settle

#9682, off unless set, in no product unit until Reviewer-three's two post-merge P2s on #9772 are fixed. With the
voice's `PAI_MEMORY_NIGHTLY_SETTLE=on` beside `PAI_MEMORY_NIGHTLY=on`,
each day's prepare also gives the person's older items that the day's
words find (`similar`: by each record's words, up to 8 current facts,
profile lines and kept things of the same person, 32 and 16 KiB in all,
so the day's records keep the rest of the 64 KiB), in the same
call, so the night's calls and tokens stay within the same caps. Each new
fact or profile line says how it settles against them: `add`; `update`,
which supersedes the old one (now a kept thing too) as a nightly
correction does, the old row inactive and linked to the new one; `retire`,
which makes the old one inactive with nothing new; or `skip`, a duplicate
that is dropped. An `update` or `retire` changes only an id that night's
`existing` or `similar` gave for that person; any other id (made up, off
by one, a row not shown) falls back to add. A kept thing is never retired, and is updated only
from the person's own records of that day (not the room's, not a guest's
line filed in their record); otherwise the item is added and the kept
thing stays. A superseded row is hidden from recall, search and the
note as any replaced one is, and still listed by a `history` search. Only
the person's own rows, never the room's, a rules scope's or a guest's; a
health or money row changes only from words the person asked to keep. A
forget of what the new item rests on takes it and restores nothing. Off,
the night runs as before.

## Meaning search (`PAI_MEMORY_SEMANTIC`, #9388, on in the product)

Off unless set; on in the product's pai-memory and pai-voice units. With `--memory-days` and
`PAI_MEMORY_SEMANTIC=on`, a known person's kept things are also found by
meaning through `{"op":"semantic"}`, by an on-lamp model (`local`, the
default) or, later, a hosted memory (`PAI_MEMORY_SEMANTIC_BACKEND=cloud`,
a stub today). A person's own only; every forget removes the vectors in its
own transaction. A keep is embedded off its write, on a bounded queue that
drops and counts when full; a find embeds only its question, and what has
no vector yet is queued there, at most 16 a find. Off, nothing is written or loaded and `semantic`
is an unknown op as before. With the same switch in the voice, a known
person's `recall` with words and no day also asks it, in their own scope
only, and tells what it alone found after every word result, within the
recall's caps and deadline; an older memory's `unknown_op` is asked once.
A turn's hits never ask it: a query took p90 ~179 ms on a lamp (7 Dec), over
`HITS_WITHIN` (60 ms, the code default; the product sets 400 ms, and the hits still never ask it). Rules, storage and the probe:
[memory-days.md](memory-days.md), "Meaning search".

## Recall fused (#9681)

Whenever the Days memory is in use, a known person's
own `search` that asks `"fused":true` (what the voice's recall with words
sends) ranks three lists together by
reciprocal-rank fusion (k = 60): its keyword hits, their meaning search's
(`PAI_MEMORY_SEMANTIC`, above) and their lines that name a capitalised word
of the question, such as "Gull and Lantern". A question that shares no word
with the line kept ("best dish yesterday cooking dinner meal" against "the
crab salad at the Gull and Lantern was lovely") is still answered when
meaning finds it. Each list holds only what the keyword search could give,
in the same person's scope, days and limit; the room's search and a turn's
hits (which send `fused` only with `PAI_MEMORY_HITS_MEANING`, below) are
unchanged. Meaning search off, failing
or without a model adds nothing, and the search never fails. With the same switch, the voice stops
asking `semantic` after the word results, so a recall makes one meaning
query, not two.

`PAI_MEMORY_HITS_MEANING` (#9771, always on) brings meaning back to a turn's
hits, bounded: a known person's own search of the turn also sends
`"fused":true` with `"meaning_within_ms":N` (`PAI_MEMORY_HITS_MEANING_MS`,
20 to 1,000, else 250). The room's search is never fused, nor, since #9972,
an overall ask's `recall` (`PAI_MEMORY_OVERALL_SPAN`), which a memory's
`recall` refuses with them. The memory embeds the question on its own thread and
waits at most N ms; later, it answers the keyword hits alone, as an unfused
search, and journals `pai-memory: hits meaning cut at N ms, keywords told`.
Why: of the 87 misses read on 9 Dec (memory-builder `score-v2/C-MISSES-1209.md`:112-122), 33 of 87 were
lines sharing no word with the ask, and the model called recall in 0 of the
22 such not-found asks. With the turn's hits fused (arts 1208g/h), 62 of 726
lookups in 17 runs were cut at the kit's `PAI_MEMORY_HITS_WITHIN_MS=400`,
against hits p50 ~240 and p90 ~390 ms (same file, :158). Off, the search as
before, byte for byte. Its cost is time before the model's first word: at
1208j (`PAI_MEMORY_HITS_WITHIN_MS=400`) the person's own hits search took
p50 279-288 / p90 332-387 ms with it on, against 30-33 / 41-43 ms on the arm
without meaning search (+289 to +346 ms at p90), and 3 of 107 ON corpus asks
(2.8%) were cut at the bound and told nothing (memory-builder
`score-v2/R6-1208j.md`:25-29). The night kit's ON arms already ran it, and
only the heard clock's first-audio p90 ON−OFF holds its cost (the kit's
clock starts after the hits search, `score-v2/HEARD-P90.md`:15): the fixed
metric, `night_report.py`'s HEARD p90 ON−OFF at 1208h, is corpus4 +358 ms
(n 135/132) and corpus5 +224 ms (n 136/133) (same file, :87-88), both under
the release bar of +700 ms (memory-builder `score-owner/pr_row.py`:55, Leo
10 Dec). The same file's table B has corpus4 cells over that bar: untimed
+825 ms (n 113/109, :71) and time-matched +2713 ms (n 42/68, :72; 3 pairs,
morning only); corpus5 time-matched is +237 ms, or +385 ms with pairs n≥5
(:74-75). Each ON arm carries all the ON switches, not
`PAI_MEMORY_HITS_MEANING` alone.

The sentence meaning question (always on) acts only
with `PAI_MEMORY_HITS_MEANING`: the person's own fused hits search also
sends the line heard, past the lamp's name, as `"meaning_query"`, and
pai-memory asks its meaning search with it in place of `query`, which
holds only the focus words; the keyword and names lists still read `query`
(memory-days.md, "Request contract"). Still one embedding a turn, inside
the same bound. A memory that refuses the field is asked again without it.
Why: a paraphrase is closer to the whole question than to its few focus
words. The lamp's name is taken off only when the line opens with "Lamp" or "Lamb" set off by a comma or a stop, after one greeting at most (`second_provider::name_call_rest`); any other line is sent whole, which costs only how well it embeds, not privacy (it is the person's own line, to their own memory). Measured on the Mac Studio (bench numbers, not lamp hardware; memory-builder `bench-offline/sentence/`: `mf.py` runs, `fillcmp.py` and `lat.py` scores, `scores-1213.txt`; model-free `bench_hits`, the same binary with the switch off and on, every owner in both arms, two passes of each): each set on its own, never summed (10 owners and 7 gains are in both): the asked line told in 204 → 214 of n = 276 owner asks (13 owners, night 1211) and 236 → 250 of n = 317 (16 owners, 1208m) in both passes, 0 lost. Every gain is a rerank, not a pure append: in 0 of the 10 gains (1211) and 0 of the 14 (1208m) are the told lines off a prefix of those on, a told line off is dropped in 157 of 302 turns (1211) and 180 (`SQ`) or 181 (`SR`) of 350 (1208m), and only their order changes in 76 (1211) and 90 (1208m) turns (`batch/batchcmp.py` on `SQ0`/`SQ1`, `SR0`/`SR1`, output saved as memory-builder `bench-offline/sentence/batchcmp-1213.txt`). Off against off, the two passes differ in 0 of 302 and 1 of 350 turns, with no ask's verdict changed. Told lines a turn 4.92 → 4.92 (1211) and 4.92 → 4.91 (1208m); mean told bytes 303-305 a turn, off and on. The person's own search took, off → on, in the first pass and the second (`SQ`, `SR`): on 1211 (n = 302 turns a pass) p50 18 → 29 and 17 → 19 ms, p90 34 → 43 and 18 → 29 ms, max 55 → 104 and 31 → 43 ms; on 1208m (n = 350 turns a pass) p50 26 → 29 and 17 → 18 ms, p90 39 → 49 and 25 → 19 ms, max 71 → 64 and 41 → 52 ms; no meaning search cut at its bound.
Not measured on a lamp.
Off, byte for byte as before
(`remember::tests::meaning_sentence_asks_meaning_with_the_line_heard_on_their_fused_search_only`,
`semantic::tests::hits_meaning_query_asks_meaning_with_the_line_heard`).

the told lines by meaning (#9388, always on) is what
lets a line found that way be told. With `PAI_MEMORY_HITS_MEANING`, the
person's own told-lines search also sends `"meant":true`, and pai-memory
marks each entry its fused search found only by meaning, not by its
keywords, `"meant":true`. `remember::journal_told` tells a line sharing no
heard word only when it is marked so: at most 2 (`TOLD_MEANING_MOST`), on
its heard side, in the answer's order, and only in places the lines sharing
a word leave free under the cap of 3, the room's included: the room's lines
sharing a word keep the places the asker's own lines sharing a word leave,
as before, so a marked line never takes a place a line sharing a word
held, in either scope. With `PAI_MEMORY_LOOKUP_FOCUS` the cap is its 6
(`FOCUS_JOURNAL`), and a noticed preference, promise or thread takes a place
as a line sharing a word does, as does a marked line
the ranked told lines tells by a root it shares, on the side holding it; an overall ask's lines
(`PAI_MEMORY_OVERALL_SPAN`) are each told, never left out for a free place,
and an overall ask is never fused, so its recall is never marked (#9996 with
#9972 and #9921). The window, the conversation going on,
`private_line` and the told-kept-thing dedupe hold for it as for any line;
the room's search is never fused, so the room's lines are never marked. It
acts with `PAI_MEMORY_HITS_TOLD` or `PAI_MEMORY_HITS_JOURNAL`, and the
don't-know net (`remember::dont_know_note`) gets these lines too. It needs a
same-build pai-memory: an older one refuses `meant` (`bad_request`), and the
voice sends the search once more without it (`remember::send_with_stem`). Why: on 1208j's ON arm
the turn's own search ranked the asked line 1-5 with no shared word in 17 of
97 owner asks and 16 were never told (memory-builder
`score-v2/C-MISSES-1208j-partial.md`, R7a). A replay on those journals at the
product's cap of 6 (`PAI_MEMORY_LOOKUP_FOCUS`) tells the asked line in 5 of the 7
such misses, with no line sharing a word pushed out in either scope; of the
other 2, 1 had the places full and 1 had its 2 marked places taken by earlier
lines only meaning found (memory-builder `score-v2/r7a-replay-1209/code-cap6-prod0.jsonl`). Off, the request and the told lines byte for byte as
before (`remember::tests::told_meaning_tells_marked_lines_in_free_places_only`,
`told_meaning_asks_marks_on_their_own_fused_search_only`,
`told_meaning_keeps_the_rooms_places_and_tells_meant_lines_last`,
`told_meaning_counts_a_root_line_as_sharing_and_keeps_the_ranked_floor`,
`an_older_memory_refusing_meant_still_tells_their_lines`,
`told_meaning_counts_noticed_things_and_keeps_an_overall_asks_lines`,
`told_meaning_keeps_the_focus_cap_for_their_own_lines`,
`a_root_line_holds_its_place_and_a_marked_line_takes_a_free_one`,
`an_overall_ask_is_never_fused_with_the_meaning_switches_on`,
`a_recall_with_alias_an_older_memory_refuses_is_asked_again_without_it`;
`semantic::tests::hits_meant_marks_only_the_line_meaning_alone_found`).

The meaning fill (always on) acts only
with the told lines by meaning. The asker's own told lines are first placed
exactly as above: the lines sharing a word, at most 2 marked lines in the
places they leave, then with `PAI_MEMORY_HITS_PLACES_20` the extra places'
lines. The places still free under the cap after all of that (6 with
`PAI_MEMORY_LOOKUP_FOCUS`, less the room's lines told) take the next marked
lines, in the answer's order, placed last: after every other placed line
of both scopes (`remember::journal_told_up_to`). No line told without it is
left out or moved, theirs or the room's. Why: on the offline bench
(memory-builder `bench-offline`, model-free), owner asks had the asked line
in their own search with told places left free, yet not told, behind the 2
marked lines already told ("what do I feed my lizard?" for "he only eats
crickets": rank 6, 2 lines told); the switch tells 4 more of them on night
1211's 13 owners (U) and 6 more on 1208m's 16 owners (V)
(`bench-offline/fill/scores-1213.txt`). On the Mac Studio (bench numbers, not
lamp hardware; `bench-offline/fill/`, every owner in both arms, two passes
each), the asked line is told in 204 → 208 of n = 276 owner asks (1211) and
236 → 242 of n = 317 (1208m), each gain a pure append (4 of 4, 1211; 6 of 6, 1208m), none lost; the two
passes agree on all n = 302 (U) and n = 350 (V) turns; told lines a turn 4.92 → 5.75 / 5.77,
told-line bytes a turn mean 303 → 347 / 304 → 350, p90 422 → 426 / 419 → 429, max
unchanged (683 / 517). With the told next lines too, the follow runs after the
fill: a filled line is never moved by a change moving up, nor marked as a change itself, and its characters are
not counted in the follow's room, so every line either switch tells alone is
told with both, in the same order
(`remember::tests::every_told_switch_on_leaves_out_and_moves_no_line_one_switch_tells`);
the told drop trace (tests only) is taken after the fill, so
a filled line is never traced as dropped. Off, byte for
byte as before (`remember::tests::told_meaning_fill_tells_more_marked_lines_only_in_places_left`,
`told_meaning_fill_keeps_the_rooms_places`).

## The ids-only memory journal lines (always on)

The voice journals four lines the memory kit's strict scoring reads, always,
with no switch (`PAI_MEMORY_LOOKUP_DEBUG` no longer exists). Each carries
ids, counts and fixed reasons only: never an entry's text, a note's text, a
person id or a word heard.

- Each memory lookup the voice sends (`search` or `recall`: a turn's hits, the
  recall tool, a don't-know's search; `remember::log_lookup`):
  `pai-voice provider: memory lookup op=… scope=… terms=N [h1 h2 …] limit=… ids=[…] ms=M`.
  The scope is `theirs` or `room`; each term (lowercased, split on anything not
  a letter or digit) is the first 4 hex of sha256(salt + term) only when
  `PAI_MEMORY_LOOKUP_SALT` is set (a kit run's drop-in sets it and removes it
  at put-back; the coordinator passes it to the second route's worker; never
  logged), else `-`; the ids are the entries the memory answered, in rank
  order, or `none (no answer)` / `none (not ok)`; `ms` is the exchange's time,
  a cut one's its bound (`remember::lookup_line`).
- Each spoken turn's hits: `pai-voice second: request N: told ids journal=[…] kept=[…]`,
  the journal lines' ids in told order, then the kept things'
  (`remember::told_ids_text`), so the scorer counts a turn grounded when the
  asked fact's line was told, not only recalled.
- Each session note opened into the context:
  `pai-voice provider: note ids room=[…] theirs=[…]`, the room's note's ids,
  then the person's (`remember::note_ids_line`).
- A finished exchange not handed on to the store:
  `pai-voice provider: exchange not kept: request N: <why>` (the context was
  busy, journalling held back, too long, the write queue was full, or its
  answer opened with a function's name; `remember::exchange_lost_text`), the
  request number and the reason only; `-` for an unknown request.

The told drop trace (`told drop id=… rule=…`) stays tests only. Tested in
`remember::tests::a_lookup_is_logged_with_ids_and_no_entry_text` and the
exact-line asserts beside `told_ids_text`, `note_ids_line` and
`exchange_lost_text`. Each call site is held by a test that fails when the
call is cut (#10869): `remember::tests::every_lookup_is_journalled_with_ids_only`
(`legacy_exchange`, `exchange_guarded`),
`remember::tests::the_told_ids_line_is_said_on_the_second_route` (worker
`serve`), `remember::tests::the_note_ids_line_is_said_from_both_opens`
(`adopt`, `open_fresh_session_why`) and
`remember::tests::a_lost_exchange_is_journalled_with_its_reason` (`lose`,
`thread.rs` `record_lamp`).

## The tiered store beside Days (`PAI_MEMORY_TIERS`)

Off unless set. The product's units set `shadow`, in pai-memory's and
pai-voice's (the owner's call of 27 Nov, tracker rows C143 and C144; a row
on lamp-06c1 follows); `on` is set in none until its 50 ms wait is measured
on a lamp's eMMC. With `--memory-days`,
pai-memory reads `PAI_MEMORY_TIERS` at start (#4746/#4747; the design is
[memory-design.md](memory-design.md), "Wiring into pai-memory"):

- **unset, empty or `off`:** Days alone, exactly as before. Any other value
  but `shadow` or `on` is said (`PAI_MEMORY_TIERS is not off, shadow or on;
  the tiers stay off`) and the tiers stay off. Set without `--memory-days`,
  it is said and ignored.
- **`shadow`:** every exchange and kept thing Days takes is also written to
  the tiered store (`crates/memory-tiers`), every removal Days makes is
  applied there too, and the nightly sleep runs. Every answer is Days', byte
  for byte. The start line is `tiers mode=shadow`.
- **`on`:** as `shadow`, and a `recall` or `search` that Days answered, for a
  mirrored scope and with a `query`, also carries `"tiers"`: `{"items":
  [{"kind","text","strength","ids"}],"timed_out"}`, what the tiered store
  recalls for the same words, each with the Days ids it came from. It is
  spliced onto Days' line, whose bytes are otherwise unchanged, and waited
  for at most 50 ms (`tiers::ANSWER_WAIT`); later, it is left out and
  counted. Today's voice reads no such field, so `on` changes nothing the
  person hears until a voice reads it. The wait was measured only on a Mac
  (median 9 to 21 ms): it must be measured on a lamp's eMMC before `on` is
  set.
- **Off:** a `--memory-days` start with the switch off, or set to an unknown
  value, removes a `memory-tiers.d` an earlier `shadow` or `on` left, since
  no forget made while off would reach it: `tiers off: a left tiered copy
  removed stores= files=`, counts only. Days' answers are unchanged. A copy
  that can't be removed (a permission trouble) is said as `could not be
  removed` and counted in health for the process's life: the report warns
  "a left tiered copy could not be removed; a forget does not reach it",
  with `tiers_left_kept`.

How it is wired (`crates/memory/src/tiers.rs`, `tiers_log.rs`):

- **The change log.** With the switch set, Days' connection gets temporary
  triggers that write each added, removed or moved (`adopt`) exchange and kept
  thing to an in-memory table, in the same transaction as the change. Every
  removal deletes the entry's row (a forget by id, selective or not,
  `forget_last`, `forget_all`, `forget_person`, `forget_said`, the
  forgotten-source sweep, a kept thing taking the exchange it came up in,
  the days kept running out), so every one is told. After each request the
  table is taken and queued for the tiers' thread with one `try_send`: no
  file is read or written for the tiers on the request's path, and nothing
  of the request is parsed again (the op and scope come from the answer's
  log line). Switch off, none of it exists.
- **Its own thread, a bounded queue.** All tiered-store work (writes,
  forgets, the night, `on`'s lookups) runs on the `memory-tiers` thread, 256
  jobs deep. A change that does not fit moves the queue's epoch on: the
  thread drops everything queued before it and empties the tiered store, so
  a forget is never lost to a full queue. If the thread stops (a panic),
  the request side empties `memory-tiers.d` the first time a job can't be
  sent, so no later forget is lost either. If the tiers can't start after
  Days' change log did, the log's triggers are dropped, so nothing heard or
  said piles up in memory untaken. A tiered store that fails is said
  in the journal (`tiers ... failed: ...`, no words of memory) and counted,
  and never changes a Days answer.
- **What is mirrored.** Each known person's scope and rules scope, one
  SQLite store each under `<dir>/memory-tiers.d/<scope>.sqlite3` with its
  fingerprint key (`.forget-key`), all 0600 in a 0700 directory, and
  `mirror.sqlite3`, which maps each tiered record to the Days entry it came
  from (ids only). The room's scope (`everyone`, `r-everyone`) is never
  mirrored: an unplaced voice's words are no one's evidence. An exchange's
  heard words are the scope owner's record, its said words the lamp's; a
  kept thing is the owner's record kept at once as a fact (the tiers'
  explicit remember). Talk notes and observations are Days' own model
  output and are not copied: the tiers keep raw records and derive their
  own at night.
- **Forgets reach the tiers.** A removal in Days removes the mapped records
  with the library's own forget, which takes every fact quoting them, every
  owner-model or other line citing those facts, and every episode's topic,
  gist and detail, and fingerprints the words so a later night can't learn
  them again. It may take more than was named (a record sharing five words
  with a forgotten one), never less. A forget of everything of a scope
  (`forget_all`, `forget_person`) deletes that scope's store with its key,
  fingerprints and map rows; a `forget_person` deletes the person's rules
  scope's store and key too. A forget that fails deletes the scope's whole
  store, and so does one whose map can't be read (`tiers map read failed`).
  Each start
  removes whatever the tiers hold that Days no longer does (a forget the
  last process didn't live to apply, a set-aside database) and any record no
  map row names (a crash between a record and its row).
- **The night.** Once per local day between 03:00 and 06:00, for each
  mirrored scope: its open episode ends (also at `session_close` and
  `conversation_end`), expiry and fading run, and its bounded sleep input is
  prepared. pai-memory has no network (`PrivateNetwork=yes`), so the input
  is queued as a job for the voice (`tiers night person=<scope>
  model=queued records= facts= lines= episodes=`, counts only); the voice
  does the model call ([second-voice.md](second-voice.md), "The memory's
  night"). A model in this process is a `tiers::Sleeper`; the tests and
  the bench give one.
- **The night's two ops** (main socket only, and only with the switch set;
  Days alone refuses them as any unknown op; the narrow socket takes
  `forget_person` only):
  - `{"op":"tiers_sleep_take"}` → `{"ok":true,"job":null}`,
    `{"ok":true,"job":null,"busy":true}`, or
    `{"ok":true,"job":{"id":"<16 hex>","system":"<the tiered store's
    prompt>","input":{...}}}`: the oldest job never given out. `input` is
    the store's bounded sleep input (at most 64 KiB) less its `owner`: one
    scope's words, without its name. The id is opaque.
  - `{"op":"tiers_sleep_give","job":"<id>","reply":{...}}` →
    `{"ok":true,"outcome":"applied"|"invalid"|"stale"|"unknown"|"busy"}`.
    The job is removed first, so whatever the outcome it is never given
    out again. `reply` that is no JSON object (`null` from a voice that
    could not read the model's answer) is `invalid`. Memory checks that
    every source record is still in the store and still mapped to a Days
    entry, then applies it with the store's own validator (`apply_sleep`):
    a failing check is `invalid`, a store changed since is `stale`.
    `unknown` is a job that is gone: expired, dropped by a forget, or never
    queued. `busy`: the tiers' thread did not answer within 100 ms
    (`tiers::NIGHT_OP_WAIT`). The server answers one connection at a time,
    so a night op never holds the socket longer than that, well under a
    turn's first read (`remember::FIRST_READ`, 300 ms) or a spoken forget:
    the night stays off the turn's path, its socket included
    (`a_recall_during_a_slow_give_is_answered_within_a_turns_first_read`).
    A take the thread answers after that wait gave up is put back, untaken,
    for the next take (`jobs_put_back`), never left held by no one until
    its lease ends. A busy give that was queued is still applied, once,
    when the thread reaches it; one that could not be queued is not. The
    voice gives it again (every 5 s, at most 6 tries,
    `tiers_night::GIVE_AGAIN_AFTER`, `GIVE_TRIES`), and memory keeps the
    latest gives' outcomes by job id (`tiers::GIVEN_KEPT`, 64; ids and
    outcomes only), so a give again is told the same outcome and nothing
    is applied twice. A reply held to give again is dropped, and counted in
    the voice's journal (`held reply dropped`), when someone speaks, the
    slide closes or the night's hours end first, as the call itself would
    be: the job's words stay with the voice no longer than its call. An applied pass with more records pending
    queues the scope's next pass (at most 4 a night).
  - Jobs are bounded: at most 16 (`tiers::NIGHT_JOBS`; a night that finds
    the queue full is not queued, counted `jobs_expired` and
    `nights_failed`; a later pass that finds it full, `jobs_expired`
    only); a job taken and not given back within
    120 s (`tiers::JOB_LEASE`) is dropped; at 06:00, or on another day,
    every job is dropped (`tiers night jobs expired=N untaken=N`). A night
    whose first job no voice took is counted `unconfigured`. Any forget in
    a scope, its reset and a full wipe drop that scope's jobs (counted
    stale). The tally counts `jobs_queued`, `jobs_taken`, `jobs_applied`,
    `jobs_invalid`, `jobs_stale`, `jobs_expired` and `jobs_put_back`.

What is not done yet: no backfill of what Days held before the switch was
set (a product lamp starts its tiered copy empty on its first start with
the switch); a kept thing replaced (`replaces`) stays a fact in the tiers beside its
replacement (the library has no retire without a fingerprint); the tiers'
`Access.alone` is taken as given (Days already answers a scope to whoever
the voice asks for); and the weekly reflection does not run. The played
test is in [switches.md](switches.md) (`PAI_MEMORY_TIERS`).

## Limits, and what happens at each

- A request line over 64 KiB: `too_long`; the next line is read as usual.
- `heard` 600 bytes, `said` 800, `text` 300: cut at a character, never refused.
  Whitespace and control characters become single spaces first; an entry with
  nothing left is refused (`empty`).
- 200 kept things for a person: the oldest is dropped as the next arrives.
  With `--memory-days`, the next write is refused as `full` instead;
  explicit memories are never silently evicted.
- `--keep-days N` (default 30): a journal day is deleted once it is more than
  N days before today by the lamp's clock, at start and at the first request
  of a new local day. Kept things have no age. A clock set far ahead empties
  the journal.
- `recall`: `limit` 8 unless given, at most 50; `max_bytes` 4096 unless given,
  at most 16384; more is lowered, not refused. Bytes are of text; the first
  entry that does not fit whole ends the answer. A query's words are those of
  two characters or more, the first 16. `kept`: 4096 bytes unless given.
  The Days memory also takes `day_from`/`day_to` and `recall_v2` here
  (#2176, memory-days.md); this legacy store refuses them as unknown fields.
- `at_unix_ms` outside the years 1970 to 9999: `bad_time`.

## How the voice uses it

The first five minutes ([onboarding.md](onboarding.md)) has the model ask a
new person their name and their preferences, and keep them with these
functions.

`crates/voice/src/remember.rs`, switched on by naming the socket in the
voice unit (`PAI_MEMORY_SOCKET`, the provider worker's `--memory-socket`).
Without it the voice knows nothing of this process. The following describes
the unchanged legacy client, used unless the new Days client is selected.

**"I don't remember", never "you never told me"** (lamp-06c1, 26 Oct, F58:
after a forget, "what am I allergic to?" was answered "you haven't told me",
which was false). Every memory note the model is given (the legacy note,
the Days notes with one or two snapshots, the one when no note was
available, the texts' note) and `recall`'s description say: if recall finds
nothing, say only that you do not remember. No reason is given, so the
model has none to say aloud to whoever is there (reviewer-three's P3 on
#3617). Prompt words, not a guarantee: F59 is one exact replay that
passed. Tests: the notes' exact texts in `remember::tests`.

- **Three functions the model may call** ([tools.md](tools.md)):
  `remember {text}`, `recall {about?, days_ago?}` and `forget {}`. Each is
  one request here, on a thread of its own, with a 1.5 s budget. With
  no answer the model is told "My memory is not answering right now, so I
  could not do that." and the conversation goes on.
- **The journal.** When a request is over, the exchange (what the provider
  wrote down of the person, and of the lamp) is queued for one writer
  thread, which sends `append`. The queue holds 32; a full queue or a
  memory that does not answer loses that exchange and nothing else. An
  answer with no word in it is not journalled. Talk the lamp did not
  answer never reaches here.
- **A forget runs only when it is asked for** (second route and texts,
  `PAI_FORGET_ASKED`, on unless `off`): `forget`, `forget_everything` and
  `forget_my_face` run only on a spoken turn whose own words ask to forget
  (`remember::asks_to_forget`: "forget", "delete", "erase", "remove",
  "wipe", "clear", "unremember", "stop remembering", "scratch that", "get rid
  of", "don't keep", "off your list", matched with accents off, and "quên",
  "xóa" with their accents kept, since without them "quen" is "to know
  someone" and "xoa" "to stroke"). Lines that only describe forgetting ("I
  keep forgetting my keys.") aren't asks. Never on a turn the lamp wrote
  itself (a hello, a skill's say, task news), whatever its text says. A
  text runs one only when the typed text asks; a typed yes confirms
  nothing. Not taken, so asked again: "never mind what I told you" and
  other words without one of these.
  On the second spoken route, `forget_everything` from someone known
  **always asks first** (#3504, N3, the person's decision, 27 Oct; this
  changes the product default). On lamp-06c1 on 27 Oct speech to text heard
  "Forget everything about me, except my name" as "… Accept my name", and
  one person's whole memory went (1 of 1). So a call on the turn that asks
  for it is held, however plainly it asks, and the model is told
  `remember::FORGET_EVERYTHING_ASKS`: ask once whether to forget everything
  about them, including their name ("Shall I forget everything I know about
  you, including your name?"), and stop. It runs only on the same person's
  plain yes to that hold on the next turn, within 60 s (the held yes below,
  with `PAI_EYES_SPEAKING` only when their face is seen saying it). Their
  ask just before never runs it on a yes, as it still does for
  `forget_my_face`: a yes read there has no check of whose face said it
  (the reviewer-lead's P2 on #3706). When the model asked in prose without
  calling it, the call on the yes is held and asked about again. Called
  again on the yes that ran it, it is not run twice. A no, another line,
  asking again, another person's yes or silence forgets nothing. With nobody
  known, nothing is held and the memory refuses it, as before. One extra turn
  only for a real wipe; no other turn changes. The rules below still decide
  which words may ask for it at all: it runs only after a request
  whose own words ask for everything, the same person's such ask in
  their turn just before, or their yes to one the lamp held, and never
  when the request's own words refuse it or ask for something less,
  whatever came before. The words are read by `remember::everything_asked`,
  clause by clause (split at `.`, `!`, `?`, `;`, `,`, `…`), the last clause
  that says anything deciding: an unnegated forget word or phrase with
  "everything" or "tất cả" in the same clause asks for everything, unless
  a word that keeps something back, takes it back or narrows it ("but",
  "except", "besides", "apart", "save", "keep", "don't", "not", "no",
  "never", "wait", "without", "just", "only", "cancel", "stop", "hold",
  "hang", "actually", "trừ", "ngoài", "giữ", "nhưng", "đừng", "không",
  "chẳng", "chưa", "thôi", "chỉ") comes anywhere after "everything" in
  the request, in any later clause. This is the lead's conservative rule
  for #3608: "Forget everything, not just that." is refused too, and the
  lamp asks once; a widening, if ever, comes in its own PR with played
  lines; any
  other forget ("forget that") asks for less; a forget word or phrase after
  "don't", "do not", "not", "no", "never", "won't", "shouldn't", "đừng",
  "không", "chẳng", "chưa" or "thôi" in its clause refuses; and a later
  clause with "don't", "no", "never" or "wait", or one naming everything
  with a negating word, takes an earlier ask back. So "Don't get rid of
  everything.", "Forget everything. Actually, don't forget everything.",
  "Don't forget everything; forget that one.", "Forget everything, except
  my name.", "Forget everything, but keep my name" and "Forget everything
  and don't forget everything." ask for nothing, and the model asks. A `forget_everything` call on
  words that refuse it or ask for less, or on words that ask to forget
  with nothing before, is refused (`NOT_ASKED_TO_FORGET_EVERYTHING`) and
  not held for a yes; a held one their refusing words say yes to is
  dropped; one called with no ask at all is held, as below (lamp-06c1,
  26 Oct: a bare "forget that" could take all of a person; Reviewer-two's
  HOLDs on #3608). `forget_everything`'s description there says to call it
  only for an ask for everything, at once, since the lamp holds it and asks
  first and only their yes runs it, and no longer carries the hold's
  sentence. `PAI_FORGET_ASKED=off`
  leaves it as before. Neither the Live route nor texts are changed (texts
  know nobody by face, so their `forget_everything` empties nobody). Tests:
  `held_forget::a_bare_forget_never_runs_or_holds_forget_everything`,
  `held_forget::a_refusal_now_outweighs_an_ask_before_and_a_held_yes`,
  `held_forget::only_unnegated_words_ask_to_forget_everything` and
  `held_forget::a_spoken_forget_everything_always_asks_first`.
- **A forget the model calls unasked is held for a yes** (second route,
  spoken turns, same switch). Keying a yes on the words of the lamp's
  question leaked each time (#2324, #2326, #2331), since the model writes
  the question. So the engine holds the call itself: its name and
  arguments, the request's session and known person, and the time. The
  model is told to ask once, plainly ("Shall I forget your face?"), and
  stop. **The hold stands only on that question:** once the held turn's
  answer is said whole, it must hold a question (a sentence ending in "?")
  that asks to forget (the `asks_to_forget` words) and names the forget
  held (`remember::asks_about_forgetting`): "face" or "khuôn mặt" for
  `forget_my_face`, "everything" or "tất cả" for `forget_everything`, and
  for a plain `forget` the lamp as the one who would ("Shall I / Should I
  / Do you want me to forget …", "Tôi có nên quên …"). "Want me to set a
  reminder?", "I can forget your face.", "Did you forget your keys?",
  "Should I clear the timer?" or an answer cut, failed or held drops it.
  This is on top of the call, so what the model writes never widens it
  (Fourth's P2 and 05:11 P3 on #2340).
  Only the next spoken turn can run it, and only when it is a plain yes
  and nothing else (`known_faces::plain_agreement`: "Yes.", "Vâng.", never
  "OK, what's my name?" or "Yes?"), said while the same session's person
  is the face at the lamp, within 60 s. Any other turn drops it and runs
  nothing: a no, other words, another face at the lamp, a turn the lamp
  wrote, a later yes, or a new held call. One waits at a time.
  **Where the eyes read speaking, it is their face saying it** (#2377,
  the reviewer's P3 1 on #2340). Without that, the engine knows only the
  face at the lamp, not who spoke, so anyone in the room could say the
  yes. With `PAI_EYES_SPEAKING=on` in the voice's unit as well as the
  eyes' (the product's units pin both, #3038; and the bus and the eyes' known file), the voice reads the eyes'
  faces on its own thread ([`speaking_faces`](../crates/voice/src/speaking_faces.rs),
  as `PAI_SECOND_SPEAKING_FACE` does). The yes runs the call only when,
  over the yes line's own sound, from its start to its end, the held
  person's face (the id beside the known file, read with their name) is
  seen speaking and no other face is (`speaking_faces::seen_saying`). It
  uses that reader's own bar: a face reads speaking in at least half of
  the looks, with at least three looks. Nobody seen speaking, another face
  speaking while they are at the lamp, both speaking, too few looks, or no
  fresh face beside the known file all count as not seen. That is the safe
  side, and a missed reading costs one "Yes, forget my face." said again.
  Then the hold is dropped and nothing runs. The model is told once that
  the yes did not count and that nothing was forgotten
  (`remember::unseen_yes_told`). It may ask them, once and in a few words,
  to say it themselves ("Yes, forget my face."), with no explanation. That
  ask in words runs it at once, and a second plain yes runs nothing,
  because nothing is held. With the switch on, the worker reads the eyes'
  faces every 100 ms from its start to its end, on the reader seeing who
  speaks (`PAI_SECOND_SPEAKING_FACE`) already runs when that is on, or on
  its own otherwise; only the judging, at a line's end, waits for a held
  forget. Without the bus or the known faces file, the journal says once
  that the speaking check is off and a plain yes runs as before.
  With the switch off, the yes runs it while their face is at the lamp,
  whoever says it, as before.
  **Their ask a turn before carries for the forget it names:** when the
  same person's own spoken turn just before, in the same session and
  within 60 s, asked in words (`asks_to_forget` on their words, never the
  lamp's) and named that forget ("everything" or "tất cả" for
  `forget_everything`, "face" or "khuôn mặt" for `forget_my_face`,
  `remember::names_forget`), the call runs at once: "Forget everything
  about me." "Everything, really?" "Yes." runs it with no second question
  (Fourth's P3 on #2340). A plain `forget` of a kept thing never carries,
  and "Clear the timer." or "Don't forget my keys." names neither, so a
  forget called after them is held. **A yes with nothing held forgets nothing**,
  whatever the lamp asked: with nothing held, a yes to any question runs
  nothing. On the turn a held forget runs, the model is told it ran and
  not to call it again,
  so the lamp doesn't ask twice. **Nobody known, nothing held:** with no
  known person in the request's scope (the room, or the camera off),
  nothing is held, because a forget that can't be undone shouldn't take an
  anonymous yes. The model is told to ask them to say it in words, as
  without the hold, and "forget my face" said in words still runs. The
  forget functions' descriptions on spoken turns say so (call once; if
  they didn't ask in their own words, the lamp holds it and asks; their
  yes, or their asking in words, runs it), and `forget_everything` is
  called once even when the model isn't sure they mean everything, then
  asked about, rather than asking first. Texts keep their descriptions,
  and the model's "nothing was forgotten" names both ways and says a yes
  isn't one there. The journal says "held a forget",
  "ran a held forget" and "dropped a held forget" with the call's name and
  the reason, never words. "ran a held forget" is said only when the run
  kept or forgot; one refused or failed says "the held forget (<call>) ran
  but was not kept: <why>", `why` one of `error`, `refused`,
  `not_remembered`, `not_forgotten`, `not_ok` or `no_outcome`. Otherwise a forget not asked for isn't run, the
  journal says so, and the model is told nothing was forgotten and how to
  ask, never that the person didn't ask. Not on the Live route, whose tool
  runner has neither gate; lamps run the second route.
  **A spelling question drops a pending face deletion.** When the reply
  asks only how to spell a name, the lamp drops the pending `forget_my_face`.
  Spelling the name and then saying yes cannot run that earlier deletion.
  See `held_forget::a_spelling_question_drops_the_held_face_forget`.
- **A word it doubts is asked about before it is kept** (#3504 finding
  N5; every lamp, no switch). On lamp-06c1 on 27 Oct (P5) "tulip" was
  heard as "the two", kept, and then said back as "Kept: … "the two." I
  may have misheard that". The `remember` description
  (`remember::REMEMBER_DESCRIBED`) now says: when unsure of a key word (a
  name, a number, the thing itself), don't call it yet; ask, and call it
  once they say it again. On the second route, a `remember` called in a
  chat round whose own words doubt what was heard ("misheard", "didn't
  catch", "was that … right", "did I hear … right", "want to be sure I
  heard", "is that spelled", "how do you spell it", "nghe nhầm" …;
  "say that again", "did you say", "can you repeat" and "nói lại" unless
  their sentence invites a later change ("anytime", "whenever", "if it
  changes", "if you ever", "feel free", "you can", "next time", "never",
  "no need", "cứ", "nếu thay đổi"), has the lamp say it ("I'll", "me to",
  "should I", "mình sẽ" before it, "at"/"tomorrow" after "again"), or
  goes on to a new topic ("you …", "she's …", "anything …", "to your …");
  "if I heard you right" unless its sentence ends with "!". So "Please say
  it again.", "Bạn nói lại tên hoa nhé?" and "If I heard you right, your
  locker is 12." doubt, and reassurance and a keep's closing line do not:
  "I want to be sure you make it", "How do you spell relief?", "If it
  changes, just say it again.", "I'll say it again at seven.", "Did you
  say you also wanted a reminder?", "Was that all right?" (#5414 P2,
  #5454);
  `remember::doubted::doubts_what_was_heard`) is not run that round. The
  model is told `{"remembered": false, "note": "Not kept: in this same
  reply you doubted what you heard. …"}` and the journal says "a remember
  was not run: its own round's words doubt what was heard". A round with
  no words beside the call, as P5's was (its doubt came in the round after
  the keep), is left to the description. The check is one search of the
  round's words, so a normal turn's time is unchanged. Tests:
  `remember::doubted::tests`,
  `second_provider::tests::a_keep_its_own_round_doubts_is_not_run`.
- **A doubt right after the keep takes it back** (C37,
  `PAI_MEMORY_DOUBT_UNDOES=on`, the second route; off unless set, and on
  in the product by the memory owner's call A on 11 Nov: on by their call
  on 5 Nov, off again the same night (#5454) until the matcher passed the
  readers' keep closings). On lamp-06c1 on 5 Nov
  round 1 was a bare `remember` and round 2 said "Was that 'rhinodulus'
  right — I want to be sure", with "rhinodulus" already kept (id 391).
  With the switch, the Days memory and the eyes'
  speaking check, when the round right after a `remember` that kept
  something new (`doubted::new_keep_id`: an id, not kept already, not a
  replacement) doubts what was heard, the keep is forgotten by its id in
  the same scope and the call is held, as a held forget is, for the same
  known person's plain yes seen said within 60 s; their yes keeps it again
  as called (`second_provider::undo_doubted_keep`). Within 30 s of the
  keep (`doubted::UNDO_WITHIN`), for a known person only: nobody known,
  the room's keep stays. If that round called more, the model is told
  `doubted::UNDONE_NOTE` first. The journal says "taken back" or why not.
  On lamp-06c1 on 10 Nov, twice, "ranunculus" was heard as "renunctinus",
  kept in round 1, and round 2 asked "Kept as you said it … is that
  ranunculus?". A round asking whether a kept word was another
  (`doubted::offered_word`: "is that …?", "is it …?", "was it …?", "did
  you mean …?", "do you mean …?", "did you say …?", opening a sentence or
  clause and ending with "?" within 40 bytes, one word in it that differs
  from exactly one kept word by at most half its letters, with the same
  first letter, never "everything", "right" and the like) is a doubt too:
  the keep is taken back, and their yes keeps the call with the asked word
  in place of the kept one (`doubted::corrected`: "Their favorite flower
  is a ranunculus."). A no keeps nothing. The same question beside a
  `remember` in its own round means that keep is not run. On a line its
  person's by their face alone in view
  (`PAI_PERSON_SCOPE_ONE_FACE_READS`) that person may take back their own
  keep this way, though no other forget runs there: the second route
  marks the one forget by the just-kept id on the line's scope
  (`ScopeLease::mark_own_keep_undone`), which both its own check and the
  memory route let through. Their yes there still needs their face seen
  saying it. A keep another person made, or one of an earlier turn, is
  never taken back.
  Tests:
  `held_forget::a_keep_the_next_round_doubts_is_taken_back_until_their_yes`,
  `held_forget::a_doubted_keep_stays_without_the_eyes`,
  `held_forget::a_keep_its_next_round_offers_another_word_for_waits_for_their_yes_to_that_word`,
  `held_forget::a_keep_beside_a_question_offering_another_word_is_not_run`,
  `person_scope_seen::a_lone_known_faces_line_takes_back_its_own_keep_its_next_round_doubts`,
  `memory_scope::tests::only_the_marked_own_keeps_forget_undoes_it`,
  `remember::doubted::tests`.
- **Plain facts are kept quietly, with few offers to keep**
  (`PAI_KEEP_QUIETLY=on`, the second route; off unless set, on in the
  product unit since #5053). In lamp-06c1's long run of 30 Oct, 8 of the
  first 23 turns asked or offered to keep something ("Want me to keep
  that?", "I can keep that with the dinner, if you'd like.", "keep that
  too?"), and a guest's arrival was asked about again and again. A person
  doesn't ask leave to remember what a friend tells them (rule 8). All of
  it holds **only in a known person's own scope** (`keep_quietly::own`: a
  face the eyes know, not one held through a gap). The room's scope, an
  unknown speaker's line and a written turn stay ask-first, exactly as with
  the switch off, so a guest's, an unseen speaker's or the TV's line never
  goes quietly into the room's memory (memory-design.md: "An unknown
  visitor's statements do not become owner memory"). And the scope follows
  the face in view, not who spoke: a partner speaking off camera while the
  owner is seen is in the owner's scope. So it holds only for a line the
  eyes saw that person's own face, and no other, saying
  (`keep_quietly::seen_saying`, recorded by `keep_quietly::saw` from the
  line's sight in `second_provider::spoken`, by `remember::speaker_of`'s
  rule, the signal #5070 gates a service write on; it needs
  `PAI_SECOND_SPEAKING_FACE=on` and `PAI_EYES_SPEAKING=on`, both on in
  the product). A line the person wasn't seen saying (their face in view
  but not speaking, another face or two seen speaking, no eyes) stays
  ask-first: no note, no limit on offers, and a `remember` it didn't ask
  for, that is no yes to the lamp's offer, writes nothing; the model is told
  `keep_quietly::NOT_SEEN` (nothing was kept, it may be someone else's, ask
  them first, once), and the journal gets one line with no words.
  **With `PAI_KEEP_QUIETLY_ONE_FACE=on`** (on in the product unit, the
  memory owner's call of 17 Nov, restating the single-user ruling of 10
  Nov, "skip the mouth gate for memory": mouth detection blocks only a
  forget's yes), a line no face was seen speaking counts as seen said by
  them when their own known face is the only face in view through it (the
  one-face count) or the line is carried in their conversation going on
  (`PAI_CONVERSATION_CARRIES`, no other face in view), and no other voice
  was heard (`keep_quietly::alone`; the journal says "a quiet keep counts
  as theirs (PAI_KEEP_QUIETLY_ONE_FACE)"). The room's scope, an unknown or
  another face seen speaking it, a second face in view, another voice and a
  written turn stay ask-first; the heard-words check below still holds; and
  the one-face forget's yes is unchanged. A held setup face save's plain
  yes to the face on such a line, its scope held by a face's gap or
  carried, runs it too (`second_provider::theirs_by_face`, the memory
  owner's rule: the mouth check gates forget only), when the scope's known
  person is the one the save keeps (`known_faces::memory_person` of its
  name); another known person's line, or another face seen speaking it,
  still drops it (lamp-06c1, stable 14100, 18 Nov, requests
  72 and 73: the owner's yes dropped as a gap's line, no face saved). On lamp-06c1 (build 13706,
  13:57:56) the owner's face alone in 34 of 34 looks, the line carried, had
  a quiet keep refused as not seen. With the switch, in a known person's own
  scope, on a line seen said by them:
  - **Words.** Beside the person's words the turn is told
    `keep_quietly::QUIET_NOTE`: a plain, lasting fact about their own life
    (a plan or a date, where they keep something) is kept by a `remember`
    beside the answer, in their own words, without asking and without
    saying so; never health, money or other people's private matters unless
    they clearly ask (the rule `remember::OBSERVE_PROMPT` and this page's
    observation pass already hold); never offer or ask to keep; a word
    really unclear is asked about once, never again about the same thing.
    `remember`'s own description is unchanged. A keep they asked for is
    still said back, so a mishearing can be put right (N5's rule is kept).
  - **A quiet keep is their heard words** (`keep_quietly::unheard`, in
    `tools::run_call_with_scope`). A quiet keep is never said back, so the
    person can't catch a word the model put in (20 Oct: "my favourite tea is
    jasmine" kept as "My favorite food is jasmine"). A `remember` the line
    didn't ask for (`remember::asked::asks_to_keep`), that is no yes to the
    lamp's offer, is kept only when every key word of its sentence was heard
    in the line (`remember::heard::heard_instead`, the same check as
    `PAI_MEMORY_KEEP_HEARD`, applied whether or not that switch is on);
    otherwise nothing is written and the model is told to keep it again
    only in their words. A line that took the keep back ("…, but don't save
    that") keeps nothing. This only ever writes less.
  - **Code.** Whatever the model writes, a sentence in which the lamp
    offers or asks to keep (`keep_quietly::offers`: a question or "if you'd
    like", "want me to", with "I" or "me" as the keeper of a keep word and
    what it keeps; in Vietnamese "mình"/"tôi"/"em" with "nhớ"/"lưu"/"ghi"
    and "nhé"/"nha"/"không"/"có muốn", with or without a question mark) is
    said at most once a conversation; never about a thing an earlier offer
    named (times and days such as "two", "tomorrow", "Friday" name no
    thing); and never in an answer to small talk (a question, or a line with
    under three words that aren't greetings or fillers; a line that asks to
    keep, or one in Japanese, Chinese or Korean, is never small talk). Never
    offers: the lamp asking what the person keeps ("Do you remember where
    you put the keys?", "Where do you keep the spare key?"), a doubted
    word's ask (`keep_quietly::clarifies`: "Lily or Lilly, which should I
    note?", "Em có nhớ đúng là thứ Bảy không?"), the face's consent ("May I
    remember your face…?"), a thing done ("I noted the timer…, just say
    if you want it changed.") and the lamp saying it doesn't remember: a
    negation between "I" and the keep word ("I can't remember her name, can
    you tell me?", also "don't", "cannot", "didn't", "never", …), and in
    Vietnamese "không"/"chưa"/"chẳng" right before the keep word ("Mình
    không nhớ tên bạn ấy.") or "nhớ không nhầm"; there "không" asks only as
    the sentence's last word. So such an answer to a question is said whole,
    never cut to "Got it.". The rest of the answer is said. The journal
    says "N offer(s) to keep not said: <why> (PAI_KEEP_QUIETLY)", never
    words.
  - **Once a conversation** is counted per known person in
    `keep_quietly::OFFERS`, in the voice process's memory: every offer said
    in their scope, however many exchanges (the thread's 12-exchange window,
    `thread::EXCHANGES`, doesn't bound it), until ten minutes with no answer
    in their scope (`thread::REMEMBERED_FOR`); then the offers count as an
    earlier conversation's, for "never about the same thing". At most 8
    people and 8 offers each are held. A restart of the voice resets it, so
    the first offer after a restart may be said again.
  - **Never silence.** When every sentence of a reply was an offer left
    out and nothing was said, the lamp says the answer with the offer taken
    out ("Lily at two, want me to keep that?" says "Lily at two.") or "Got
    it." (`keep_quietly::GOT_IT`, a fixed line in the owner's language).
  - **Held keeps still ask.** A carried line's keep held for the person's
    seen yes (#4508, `HELD_KEEP_ASKS`) is the code's own ask, so it's always
    said.
  - The code limit reads English and Vietnamese only. In Japanese, Chinese
    or Korean no offer is found, so each is said; there the words alone
    hold it.
  - `probe-tools ... --keep` measures it on the real model: 21 made-up lines
    of a day (small talk, seven plain facts of the person's own, someone
    else's health, a guest coming and going, an unclear date, and a second
    voice's plain fact said off camera with the owner in view and not
    speaking, which must write nothing), each arm
    counting turns that offer to keep (written and said), plain facts kept
    by `remember`, and six of them asked in a fresh session
    ([second-voice.md](second-voice.md)). The 3 Nov numbers on lamp-06c1
    (offers 2/20 off, 0/20 on; facts kept 2/7 both) were measured before
    these changes; a re-measure is owed. Tests: `keep_quietly::tests`,
    `second_provider::probe::keep_quietly::tests`,
    `thread::tests::lamp_words_for_parts_the_talk_going_on_from_the_ones_before`.
- **Asking it to keep or forget something is not itself kept.** The
  exchange in which `remember` or `forget` was called stays out of the
  journal: the kept list is the record of that. The exchange is marked out
  (`remember::keep_out`, from `tools::keeps_out`) before the call runs.
  - **A keep that kept nothing gives its line back**
    (`PAI_REFUSED_KEEP_KEEPS_EXCHANGE=on`, the second route; off unless
    set, on in the product with the memory stack, #9390). On lamp-06c1 on 17 Nov (build 13894) the nightly seed lost lines
    this way: the model kept a date or a habit quietly, the keep was refused
    (`keep_quietly::unheard`: not seen said, or words the person didn't
    say), and the exchange had already been marked out, so the line was
    stored nowhere, neither a kept thing nor an exchange. With the switch, a
    `remember` whose own keep-out marked the exchange, and that was then
    answered with nothing kept and nothing held for a yes (`remembered` not
    true, no `held`: the quiet-keep refusals, `remember::heard::yes_alone`,
    `needs_face::NOT_KEPT`, the memory's own refusal), takes the mark back (`remember::keep_back`,
    decided after the call in `tools::keep_back_if_kept_nothing`). The
    exchange is then journalled as if `remember` had never been called, in
    the scope and for the person it carries. Unchanged: a keep that kept or
    is held for a yes (so nothing is stored twice), every forget, an
    exchange marked out before the call (another keep or a forget in the
    request, a gap's or a carried line's hold, a written reminder), a held
    keep run on the person's yes (`remember::heard::released`), a call with
    no answer (the memory may have kept it) and a scope no longer current.
    A guest's personal line refused by `needs_face::NOT_KEPT` then lands
    in the room's journal, as plain talk would.
    One journal line, no words. The Live route is unchanged. Tests:
    `tools::tests::a_quiet_keep_refused_as_not_seen_leaves_its_exchange_in_with_the_switch`,
    `tools::tests::a_quiet_keep_refused_for_unsaid_words_leaves_its_exchange_in`,
    `tools::tests::a_keep_that_kept_still_keeps_its_exchange_out_with_the_switch`,
    `tools::tests::only_a_remember_that_kept_nothing_gives_its_line_back`,
    `remember::tests::a_kept_out_exchange_given_back_keeps_its_own_person`.
- **What is kept is what was said** (#2176, row 10;
  `PAI_MEMORY_KEEP_HEARD=on`, both voice routes and both clients; off
  unless set, on in the product by the memory owner's call on 5 Nov). The model writes the sentence `remember {text}` keeps, and
  nothing checked it: on lamp-06c1 on 20 Oct "please remember that my
  favourite tea is jasmine" and, later, "... my favourite fruit is mango"
  were both kept as "My favorite food is jasmine." With the switch, a
  `remember` for a line heard at the lamp is held against the words heard
  in that line, from the conversation thread both routes keep
  (`Thread::heard_for`: the line's exchange once the lamp has begun to
  answer, else what was heard in the last 20 s).
  - **The rule:** the model's key words are its words that are not common
    (a short list, `remember::heard::COMMON`, compared lower-cased with
    accents kept, as the ranked search's) and have three letters or more,
    or a digit. If one of them is not among the words heard, compared
    lower-cased and without accents (đ as d), the heard line is kept
    instead (with `PAI_MEMORY_NUMBERS_RECALL_FIT=on`, off unless set and
    off in the product until the memory corpus gain, a number key word
    counts as heard when every number the model names is among the heard
    line's, in the fold C81 uses, `remember::numbers`:
    "441" is heard in "four four one", #8570 S8 req 147; so also in
    `keep_quietly::refused`, which refuses a quiet keep whose key word was
    not heard): without its lead-in ("please remember that", "remember",
    "keep in mind", "hãy nhớ là", "nhớ rằng" …), as "They said: my favourite tea is
    jasmine", cut to the store's 300 bytes. The model's answer then says
    `"kept"` with that text and asks it to say it back.
  - **Unchanged:** with the same words ("Their favourite tea is jasmine"),
    with nothing heard (a text from the app, a line the lamp wrote) or with
    the switch off, the model's text is kept exactly as before. Whose
    memory it goes to is unchanged. Speech to text may mishear too: the
    heard words are what the person said as far as the lamp knows. The
    check compares words, so a word the model changes in form or language
    (likes/like, 5/five, an English sentence for Vietnamese speech, a
    spelling such as "favorite") also keeps what was heard: never less than
    was said.
  - **With `PAI_MEMORY_UNSURE_NOT_KEPT`: an unsure line is simply not
    kept, and nothing is asked** (#7739; off unless set, the second route
    only; on in the product). The product owner's no-asks rule of 18 Nov:
    "An unsure line is simply not acted on, with no 'did you say…?'". The
    doubt is the model's own, never a word list judging the person: its
    round's words doubt what was heard. A `remember` its own round doubts is not run, and the
    model is told nothing is kept, to tell them so in a few words with no
    question ("I didn't catch that well enough to keep it.",
    `doubted::NOT_CAUGHT_LINE`) and end the reply there, never to ask
    ("did you say …?", to say it again, spell it or say more: the 06c1 ROW
    at `ac50913437` heard "… could you spell or say it again?" after the
    line) and never to say it was kept (`doubted::NOT_KEPT_NO_ASK`): the
    person must hear it wasn't kept, so they can say it again (Twelve's P1
    on #7966). A keep the round right after it doubts is forgotten by its
    id, with `PAI_MEMORY_DOUBT_UNDOES`, and never held for a yes, so the
    eyes are not needed and a later "yes" keeps nothing. That keep was
    already said back, so the person is told plainly: if that round called
    more, the model is told `doubted::UNDONE_NO_ASK_NOTE` (say so, as
    "Sorry, I didn't keep that after all."); if not, the lamp says
    `doubted::TAKEN_BACK_LINE` itself, in the owner's language. A near spelling
    alone does not trigger this rule. `remember`'s description
    (`REMEMBER_DESCRIBED_UNSURE`) says not to keep a doubted word and to
    say, with no question, that it wasn't caught well enough to keep;
    `PAI_KEEP_QUIETLY`'s note (`keep_quietly::QUIET_NOTE_UNSURE`) says a
    doubted word is neither kept nor asked about. A clear keep is kept as
    before. The "sure?" before "forget everything"
    stays. The journal says not kept or taken back, with counts only.
    Tests:
    `second_provider::tests::held_forget::an_unsure_line_is_not_kept_and_nothing_is_asked`,
    `remember::doubted::tests::an_unsure_keep_is_told_not_kept_and_to_ask_nothing`,
    `remember::tests::an_unsure_word_is_neither_kept_nor_asked_about_in_remember_alone`,
    `keep_quietly::tests::an_unclear_word_is_not_asked_about_with_unsure_not_kept`.
  - **The lamp's name heard as another word is no name** (#3504 finding
    N4). On lamp-06c1 the name was written "Ramon", "Edeland", "Elan" and
    "Hey, mom"; the lamp called the person by it, and "Edeland, my dog is
    called Moe" was kept as "Edeland's dog is called Moe." Two parts:
    - **Every spoken turn on the second route** (no switch): the spoken
      note (`worker::SPOKEN_NOTE`) says to call someone by a name only when
      it was given, as the person known by face, the name given at setup or
      a name they tell as their own ("I'm Tom"), never by a word heard at
      the start of what they said.
    - **With this switch, on a line pai-name heard the name in** (the
      voice's own sign, `Heeding::name_fired_for`: a hearing of
      `called::LEAST_SCORE` or more from `called::BEFORE_US` before the
      line to its end, the name note's rule, with or without
      `PAI_NAME_NOTE`; the name note given counts too), the first word
      past a greeting set off as a name is ("Ramon. …", "Edeland, …", and
      past one greeting of the line's own set off before it, "Hello. Gaswa,
      …", "Good morning, …", "Xin chào, …": `GREETINGS`, N4b), unless the
      line then calls the lamp by "Lamp" as an address: opening a sentence
      or clause, with or without a comma after it, or after "Hey", "Hi",
      "OK", "Okay" or "Hello", with or without a comma ("Hello, Anna. Lamp
      what's …", "Hey, Anna. Lamp, …", "Anna. Lamp ơi, …": the first word
      was a person's name). The noun, with a word before it ("turn off the
      lamp", "my lamp", "the lamp is too bright"), is no call
      (`addresses_the_name`), not
      "Lamp", not a common opener ("Yes,", "Well,", "Please,", "Vâng," …;
      `OPENS_SET_OFF`), not a time, day, request verb or discourse word
      ("Tomorrow,", "Today,", "Remember,", "Honestly,", "Mai,", "Nhớ," …;
      `NOT_A_NAME`), so "Tomorrow, I see the dentist at 3" keeps its day,
      with more
      said after it (`second_provider::wake_heard_as`), is left out of the
      line held for the request. So the check above keeps "They said: my
      dog is Moe", and the model is told the word is how its name was
      heard and nobody's name. Text alone never decides it: Ramon, Ilan
      and Elan are people's names too (an offline check of 30 misheard
      openings from 27 Oct against 40 real first names found no text rule
      that takes the first without the second). A line pai-name did not
      hear the name in keeps a name that opens it, word for word. Known
      cost: someone addressed at the line's start ("Tom, …") just as
      pai-name hears the lamp's name has that word left out of what is
      kept. A line that opens by calling the lamp by its name as itself
      ("Hey, Lamp. …", "Lamp, …", past one greeting, "Hello. Hey Lamp,
      …") is held without the call too, and the model is told nothing
      (`second_provider::name_call_rest`; 28 Oct night run on lamp-06c1
      kept "They said: Hey, Lamp. …"). Tests: `second_provider::tests::wake_not_name`,
      `worker::tests::lamp_name_s_hearing_in_a_line_is_known_with_or_without_the_note`.
  - **With `PAI_MEMORY_REMEMBER_ONCE`:** an answer that already carries a
    `note` or `"existing": true` (nothing new written) is left as it is;
    the "kept what they said" note is added only when the store wrote a
    new entry.
  - **A yes is not what was asked to be kept** (#3504, N6). On lamp-06c1
    on 27 Oct, "Want me to keep that?" then "Yes, please." kept "They said:
    Yes, please." (2 of 2), and the correction it was for was not made. A
    line that is only a yes (`remember::heard::only_a_yes`: yes, yeah, ok,
    sure, please, go ahead, ừ, vâng, có, được, dạ … with at most six words,
    all of a short tail list such as please, thanks, rồi, nhé, ạ) is held
    instead against the person's line that the lamp's answer before it was
    to, when that answer asked and offered to keep or change something
    (keep, remember, save, note, replace, update, change, ghi, nhớ, lưu,
    thay: `offers_to_keep`), began within 45 s and was made in the scope the
    `remember` writes to (`Thread::offered_line`, compared with the
    request's admitted person, `None` for the room's, never the face at the
    lamp: a yes from someone else must not keep another's words in their
    scope, Reviewer-three's P2 on #3683). A heard line kept so keeps the model's
    `replaces`, since it is the line the offer was about. With no such
    offer, a `remember` in a line that is only a yes keeps nothing: the
    model is told to ask what to keep, and the journal says so with no
    words. When the line is a yes (never a no) and the same scope's last
    memory write, within the held window (`HELD_FORGET_FOR`, 60 s), was
    done (a keep, a replace or a forget: `remember::done_last_in`), the
    model is told instead that it is done already, by what was done, to
    confirm briefly and not ask again (`heard::DONE_ALREADY_KEPT`,
    `_CHANGED`, `_FORGOTTEN`). A `forget` in a line that is only a yes is
    held so only when that done write was itself a forget and the lamp's
    answer before it asked nothing about forgetting (forget, delete, erase,
    remove, clear, drop, discard, scrap, wipe, get rid of, quên, xóa, bỏ):
    a yes to "Should I clear the locker number too?" is consent, and runs.
    After a lone no, or with nothing done, a `forget` runs as before.
    Nothing is written either way (lamp-06c1, 5 Nov: a lone yes after
    "Mondays now, not Fridays.", after a done keep and after a done forget
    was told to ask, and the lamp asked again). The done write outlives a
    new session for the same scope (`replace_session`): each line's note
    read opens one, and a done write asks the note again (#2540), so on
    build 10538 (6 Nov, S1 req 271, S6 311, S13 339) every such yes found
    none and asked again; a session for another scope, or one closing, lets
    it go. The done write is the yes's "last turn" only when it was done
    for the request just before the yes (no exchange of the thread's
    between them: `heard::done_last_turn`, `Thread::answered_between`); a
    write done two turns back, or for no known request, is none (the
    Reviewer-lead's P2 on #5607: "My bike is blue." kept, "My goldfish is
    called Pip." answered with no `remember`, then "Yes. Please keep that."
    must not be told Pip is kept). With `PAI_MEMORY_DONE_YES_AGAIN=on`
    (off unless set, on in the product since the memory stack's switch-on,
    #9390; #8570), a turn
    between whose person's line was itself
    only a yes to that write (`heard::yes_to_done`; no memory call ran in
    it, as one empties the done write) does not end it
    (`Thread::answered_between_but`): the same yes said again is told it is
    done too (lamp-06c1, 25 Nov, S13 reqs 453-454: told "done" once, then
    "I didn't have anything waiting to keep"). A turn between that says more
    still ends it. With the same switch a done forget told on a yes backs
    that turn's "Forgotten." (`heard::done_backs_a_forget`: a `forget`
    status with `forgotten` and `already`, `after_forget::done_already`),
    so the action-claim check does not hold it and ask again (S13 req
    467); a keep is never backed by it. No forget ran on that yes, so a
    forget run later in the same turn starts its chat without that status
    (`after_forget::context`, P3s on #8680). With `PAI_MEMORY_DONE_IN_PLACE=on`
    (off unless set, off in the product until the memory corpus gain,
    #8570 S8), an exchange between that answered the done request's
    own line in its place, that request's answer cut (a held line's
    "request N's words, cut short by it, are answered in its place"), does
    not end it: its own line, or its person's words, are the done request's
    own line in the same words (`Thread::answered_between_but_in_place`),
    unless the lamp's answer before the yes ended in a question
    (`Thread::lamp_asked_by_its_end`): then the yes answers that.
    On lamp-06c1 on 26 Nov (reqs 141-144) "Lily visits on Saturday after
    all." was changed in 141, 142 answered it, and "Yes. Please keep that."
    was told nothing was waiting and asked again. And before round 1 of a line that is only a yes, with no offer
    waiting and nothing asked in the lamp's answer before it, the model is
    told the same, whatever it then calls (after a done forget, "Yes.
    Please forget it." counts as that yes: only a yes once its forget
    words are left out; `heard::done_already`,
    `DONE_ALREADY_TOLD`), when the line says a real yes or asks to keep or
    forget (`heard::affirms`: yes, yeah, yep, please, keep, go ahead, do,
    vâng, có, dạ, ừ, or a forget word); a bare "Okay.", "Okay, thanks.",
    "Um.", "Right." or "Sure." only acknowledges or hesitates, and is not
    told (the first builder's P3 on #5607; `only_a_yes` is unchanged for
    the call's check). The done write still backs that turn's keep
    (`kept_now`, `heard::done_backs_a_keep`), told or not: after a done
    keep and "Okay.", "Great, Pip is kept." with no `remember` is said,
    never "I didn't keep that" (Thirteen's P2 on #5701): on 10538 the yes after a done forget was answered
    with a `recall`, never a `forget`, so the call's check never saw it. A
    done keep or change then backs that turn's "Kept." as a held keep's
    does; a done forget does not. A yes on a one-face line
    (`PAI_PERSON_SCOPE_ONE_FACE`, "told and read as the room's, its keep
    theirs") looks for the done write in the scope its keep goes to, that
    person's, when the room's has none (`remember::done_for_yes_in`, for
    both the note before round 1 and a `remember` or `forget` the model
    calls on that yes, `heard::yes_alone`, so the call is never told
    "Nothing was kept" beside a done-already note: Seventh's P2 on #5798):
    on
    build 10824 (9 Nov, S1 req 390-391) the scarf was kept as theirs and
    its yes, read as the room's, found none, 5 times in 11. Their keep
    admitted as theirs (seen speaking) is the same done write for them, so
    their one-face yes after it is told too. Only a keep or
    change of theirs, never their forget: it is a note, and a one-face line
    still forgets and retires nothing. The yes's note opens the room's
    session before it looks, and a room's session open keeps a person's
    done keep or change, found by that person's lookups only; their forget,
    and any done write once another person's session opens, still go
    (lamp-06c1, 16 Nov, row R5 of #5798: `session_open person=everyone` let
    the keep go first, and the yes was asked again) (tests:
    `a_one_face_keep_outlives_the_room_note_its_yes_opens`,
    `a_one_face_yes_is_told_its_one_face_keep_is_done_already`,
    `a_one_face_yes_through_done_already_finds_its_keep`,
    `a_done_write_outlives_a_new_session_for_the_same_scope`,
    `a_yes_after_a_done_write_is_told_it_is_done_before_it_answers`,
    `a_done_write_two_turns_back_is_not_the_yes_last_turn`,
    `a_bare_okay_or_um_after_a_done_keep_is_not_told_it_is_kept`). The `on` check and the REPLACES journal line use the same words.
    A line that says more than yes ("Yes, my dog is called Moe") is its own,
    as ever. No extra round: one thread lookup in the call.
  - **A yes after a second offer.** On lamp-06c1 on 4 Nov (build 10012),
    the lamp offered to keep "My shoe size is nine", a carried "Yes." was
    met with a second offer ("Want me to keep that shoe size for you?")
    and the `remember` held for that yes, and the next "Yes." ran it held
    against the line of the second offer, the first "Yes.": "They said:
    Yes." was kept and the shoe size was not. Now when the offer's own line
    is only a yes (`only_a_yes`), `Thread::offered_line` walks back to the
    offer before it, each held to the same tests, and keeps the line that
    first offer was about; with none, nothing is kept. It never walks past
    a no: a yes to "Want me to keep anything else?" after a "No." keeps
    nothing, never the declined line (Thirteen's P2 on #5276). A line
    that is only a no (`only_a_no`: no, nope, nah, không, thôi, with a short
    tail such as thanks, not now, cần, đâu) keeps nothing, offer or not. A
    heard line that is only a yes, no or okay is never kept as "They said:
    …", and with the switch on the observation pass drops a proposal whose
    text is only one (`observations_for_memory`); off, the pass is as
    before.
  - Tests: `remember::heard::tests` (the two lamp-06c1 lines, a paraphrase,
    off, nothing heard, the lead-in, the cap, the line's own words, the yes
    forms, a yes to an offer and to none, a yes after a second offer, a no,
    a yes after a no and a second offer, a correction after a yes);
    `remember::tests` for the observation pass's bare answers, on and off.
- **Saved memories include dates for relative days** (#9377). Both voice
  routes and both memory clients use `remember::request`. Before writing
  a memory, `remember::dates::keep_text` adds the date in parentheses
  after each clear relative day phrase. It uses the local day at save
  time (`wall_ms` in `wall_zone`) and the phrase's language. Examples
  include "tomorrow (Thu 3 Dec)", "next week (Mon 7 Dec–Sun 13 Dec)",
  "ngày mai (thứ Năm 3/12)" and "thứ sáu tuần sau (thứ Sáu 11/12)".
  - **Dated:** today, tonight, tomorrow, the day after tomorrow,
    yesterday, the day before yesterday (two days back, with or without
    "the"); "this", "next" or "on" before a weekday; this weekend; next
    week. Hôm nay, tối nay, ngày mai; a bare lower-case "mai" only in a
    clear time position: after sáng/trưa/chiều/tối/đêm, or before a
    speaker's pronoun (tôi, mình, em, chị, con, ...) or nhé/nha, and never
    after a name marker (chị, bạn, với, của, cho, ...), since speech-to-text
    writes the name Mai in lower case too; "mai mốt" (some day) and "mai
    đi ..." stay as said (`dates::mai_is_tomorrow`); ngày kia, hôm qua;
    "thứ hai" to "thứ bảy" and "chủ nhật" with
    "tuần sau", "tuần tới", "tuần này" or "này" after them, or "vào"
    before them (alone "thứ hai" is also "second"); cuối tuần này; tuần
    sau, tuần tới, tuần này. "this <weekday>" is today or within 6 days
    on, "on <weekday>" and "vào <thứ>" 1 to 7 days on, "next <weekday>"
    8 to 14 days on (as `on::names_the_day` reads a kept fact's `on`;
    `PAI_TOLD_DATES` on or off), or with `PAI_NEXT_WEEKDAY_NEXT_WEEK=on`
    (on in the product unit) the weekday of next week, 1 to 13 days on,
    as "thứ <weekday> tuần sau" (`dates::next_weekday_ahead`, the one rule
    for told lines, keeps and a kept fact's `on`); a week is Monday to Sunday.
  - **Left as said:** unclear words (soon, later, some day, sắp, lát
    nữa), a word already followed by "(", a keep with none, and a "this",
    "on" or "vào" weekday in a line with a past word (went, last, met, đã,
    rồi, trước: "went to the dentist on Friday" is no coming Friday).
    The session uses the stored wording, including dates, to match
    corrections and repeated requests.
  - Tests: `remember::dates::tests` (the English and Vietnamese table for
    Wednesday 2 December 2026 at UTC+7, the unchanged lines and the
    lamp's local day against UTC).
- **A told line's relative day words get their date when read back**
  (`PAI_TOLD_DATES=on`, both voice routes and both clients; off unless
  set, on in the product unit, #9390). A line only told, never kept ("my lab refresher is next Friday at
  nine", "I bumped into Tess yesterday"), is journalled word for word, and
  recall read it back as said: the lamp then dated "next Friday" from the
  day it was asked, a week late, and put a "yesterday" on the day it was
  told. With the switch, recall's answer (`remember::answer_for`, and
  `remember::days_answer` for the Days memory) gives an exchange's `heard`
  and `you_said` through `remember::dates::told_text`, the same words as
  `keep_text`, dated from the lamp's local day of that exchange's own
  `at_unix_ms`: "next Friday (Fri 4 Dec)" told Thursday 26 November (#9377's rule),
  "yesterday (Sun 29 Nov)" told Monday 30 November. The store's text is
  never changed, so the journal, the history sent to the app and a forget's
  matching keep the person's own words. A turn's told lines
  (`PAI_MEMORY_HITS_JOURNAL`, `PAI_MEMORY_HITS_TOLD`;
  `remember::journal_told`) are dated the same way (#9759): 4 of the 5
  A6-date misses were lines told there, and june-a43 came by recall, which
  this switch also dates
  (`~/lamp-rows/memory-builder/score-v2/A-MISSES-1209.md`; desmond-a43, 8 Dec: told "Walter popped round yesterday" said on
  Thursday 3 December, answered "Yesterday").
  - **Rules, with the switch on only:** "N days ago", N 1 to 60 in
    digits or one to ten in words, English only, left as said after an
    earlier day word in the line (yesterday, ago, last or a weekday:
    "Yesterday Tess told me she flew in three days ago" is her day, not
    the teller's). A count that ends a decimal, a range or a bigger
    number ("1.5 days ago", "3-4 days ago", "3 or 4 days ago", "two to
    three days ago", "twenty-one days ago") is left as said too: read by
    its last number it would be a day the person never said. "in N
    days" and weekdays ("next", "last", "this" or
    "on" before one) are #9377's, the switch on or off: "in N days" may be
    a past duration or a negated perfect ("hasn't eaten in two days"), and
    "last Friday" may be an ordinal ("my last Friday at work"); dating
    them for a told line is #9959. "next time", "last time" and "a few
    days" stay as said. A line with a unit longer than a day (week,
    fortnight, month, quarter, year, decade, either number, hyphened or
    not; "of the month" included) is read by #9377's rules alone, the
    switch on too (`dates::says_other_unit`): exactly as before this
    switch ("a week tomorrow" dates its tomorrow; "a month and two days
    ago" stays as said); dating a phrase of weeks is #9959
    (`remember::dates::tests::a_week_phrase_reads_as_lamp_voice_reads_it`).
    When enabled, these rules also apply to saved memories (`dates::rules`).
    The event rule `on::names_the_day` (`PAI_MEMORY_EVENTS`) is unchanged.
    Off, every consumer is byte for byte as before, but for a keep's "the
    day before yesterday", two days back either way (it was dated as
    yesterday).
  - **Link words:** a recall line's words for linking (`found_words`) are the stored line's, the dates put in taken
    out (`dates::undated`).
  - **Not dated here:** a kept thing's text (`dates::keep_text` dates it as
    it is kept), the session note's facts and the night's chapters (written
    by the night pass, which is given each record's day).
  - Tests: `remember::dates::tests::a_told_line_is_dated_from_the_day_it_was_said`
    (next Friday told Thursday 26 and Friday 27 November, #9377's, yesterday told
    Monday 30 November, "next time", off), `a_told_line_gets_its_own_words_dated_too`,
    `with_the_told_switch_off_a_keep_keeps_the_9377_rules` (off: "next
    Friday" said on a Friday 14 days on, "last Friday" as said, "the day
    before yesterday" two days back),
    `a_keep_dates_the_day_before_yesterday_two_days_back`,
    `undated_takes_out_only_the_dates_put_in`.
- **A note for each new session.** Every session is told that it has a
  memory and when to consult it ("when someone asks about an earlier
  conversation, or about something they told you before that you do not
  see here, call recall ... If it gives nothing, say you do not
  remember"), and then the newest kept things (1,200 bytes of text), with
  the rule to use one only when the person brings its subject up, never to
  list them, and never to say "you told me": the lamp cannot tell who is
  speaking. The kept things are read once when the voice starts, waiting
  300 ms at most, and after that by the writer thread: after each
  `remember` and `forget`, and every five minutes. Opening a session
  never waits for this process, unless someone known is at the lamp (below).
- **What the model is given from a recall** is how long ago in words and
  the day itself, in the lamp's own zone (`remember::when_said`, #4753):
  "3 days ago, Saturday 31 October", "2 weeks ago, Tuesday 20 October"
  (past six days too, where "last week" alone could not be placed), with
  the year only for another year's day; never a time of day. A day after
  today (a clock put back) is told as today. Recall's description
  (`remember::RECALL_WHEN`, "without times; the day only if asked when",
  short to keep recall within its 1,024 bytes under every switch) has the
  model answer without times and name the day only when the person asks
  when ("on Saturday, the 31st"), otherwise roughly ("three days ago"): a
  person does not say "on 3 October at 14:02" unasked. Before, it was told "without dates or times"
  and given only "3 days ago" or "last week", so "when did I tell you
  about my tea?" got no day (the bench on #4753 put today's memory at
  0.10–0.25 on "when" questions). `probe-tools ... --when` measures the
  wording against the old one on the real model
  ([second-voice.md](second-voice.md)). Tests:
  `remember::tests::when_said_is_how_long_ago_and_the_local_day` (the
  zone's midnight, past six days, another year, the week daylight saving
  ends) and `remember::tests::recall_names_the_day_only_when_asked_when`.
- **A forget that names a thing removes only what matches** (#3113, the
  Days client, on every switch: it holds with or without the Days memory's
  forget-about).
  - **Why:** on lamp-c0a4 (23 Oct, second route, observe, threads, events
    and forget-all on), the lamp noticed a person's favourite colour (an
    observation), then kept their sister's wedding. "Lamp, please forget my
    favourite colour." called `forget {}`, which sent `forget_last`: the
    wedding went, and the colour stayed.
  - **The one picker:** `remember::pick_forget` decides what every
    `forget` removes, from the call, the words heard in its line (a typed
    text's own words) and what the session did just before (`Recent`):
    `AsCalled` (with the Days memory, a recalled `source_id`, or the
    model's own `about` when nothing was
    heard or its words were heard in the part that asks to forget),
    `Named(words)` or `Last`. An `about` never said is dropped and the
    forget is bare (C35: on lamp-06c1, 9 Nov, build 10824, "Lamp, forget
    that." came with a 2-word `about`, ran as called and forgot the scarf
    with no which-question; on 5 Nov a made-up `about:"that"` found nothing
    and the lamp said "Nothing was forgotten" without asking which). A
    dropped `about` that names something ("I sold
    my bicycle. Lamp, forget it." called with `about:"bicycle"`) is marked
    `about_dropped` with those words: the memory asks which, never their
    last kept thing on a guess (the Reviewer-lead's P2 on #5419). With the
    Days memory it takes their just kept thing only when
    that has every word of the dropped `about` (`remember::kept_has_about`),
    so the bicycle line just after the jasmine tea keep asks which and never
    forgets the tea. With the Days memory only, a bare forget is marked the
    same way with the line's own words outside its forget part, when it
    has any (`remember::line_names`: without the lamp's name, fillers, the
    words that name nothing and those that only explain, "I got it wrong";
    a sentence or clause of one word alone is a misheard call, "Elan.
    Forget that.", and says nothing). They come before the model's dropped
    `about`, never replaced by it: "I sold my bicycle. Lamp, forget it."
    called with `about:"tea"` is marked "sold bicycle" and asks which
    (Second's P2 on #5419). On
    lamp-06c1 (6 Nov, build 10343) "I sold my bicycle. Lamp, forget it."
    heard as "I stole my bicycle lamp. Forget it." came with no `about` and,
    on a test build, took the tea just kept. Now "stole bicycle" is not
    the tea, so it asks which; "My tea is jasmine. Forget it." after that
    keep forgets it; "Lamp, forget that." and "Forget it." stay bare and
    take the just kept thing. A guessed `source_id` on such a line runs
    only when the last kept thing, or the follow-up just asked about, has
    those words. The guard (`remember::named_forget`, run in
    `tools::run_call_with_scope` for spoken turns and in `messages` for
    texts) sends a `Named` pick as `forget {about, heard_named}`.
  - **What names a thing** (`remember::named_subject`): the last sentence
    that asks to forget, its words after the first forget word ("forget",
    "delete", "quên", "xóa" …), without the words that name nothing: the
    `forget {about}` stop words below, the module's small words, and
    "that", "it", "just", "last", "thing", "said", "told", "never", "mind",
    "please", "lamp" and the Vietnamese "cái", "điều", "vừa", "nói", "nó",
    "giúp", "mình", "nhé", "đèn" and the like. "Lamp, please forget my
    favourite colour." names "favourite colour"; "quên màu yêu thích của
    tôi" names "màu yêu thích"; "forget that", "forget what I just said",
    "never mind", "quên cái đó đi" and "quên điều vừa nói" name nothing.
    The clause that asks names the thing when it names anything: "Forget
    my address, the old one" names the address alone, never "old" things.
    When it names nothing, the first later comma clause that is not only
    fillers ("um", "like", "you know", `remember::FILLERS`) names it,
    unless that clause opens with a pronoun as its subject
    (`remember::OPENS_A_CLAUSE`): "Forget it, the plant schedule." and
    "Forget, um, you know, my peanut allergy" are named, "Forget that, I
    got it wrong" and "Forget it, it was wrong" are read as bare. A list
    ("Forget my address, phone and email") is left to the model, which
    sees the whole sentence and calls `forget` once per item: a call's own
    `about` whose every word was heard in the line is that call's thing
    (address, then phone, then email); one with a word not said is the
    line's thing instead. Only words of the part that asks to forget
    count. The line is read clause by clause, a clause starting after a
    comma, colon or dash or at a joining word (`remember::CLAUSE_JOINS`:
    "but", "and", "or", "except", "nhưng", "trừ", "và" …). A clause keeps
    when it opens with a keeping word (`remember::KEEP_OPENS`: "keep",
    "not", "except", "leave", "giữ", "trừ" …, after "but", "and",
    "please", "nhưng", "hãy" …) or when a negation comes before its forget
    word ("don't forget", "đừng quên"), wherever it sits; a clause with
    neither goes with the one before it. So with "Forget my address, but
    not my phone", "Forget my address, keep my phone" or "Keep my phone,
    but forget my address" a call for the phone is refused, on every
    switch (`ForgetPick::Kept`, `FORGET_KEPT`: nothing removed, the model
    told they asked to keep it). A negation inside the thing forgotten is
    that thing: "Forget that I don't eat pork" and "Quên rằng tôi không ăn
    thịt heo" forget it. Sentences split clauses too: a sentence whose
    every forget word is negated ("Don't forget my phone.", "Đừng quên số
    điện thoại.") only keeps, wherever it sits, and the thing forgotten
    comes only from the last sentence that asks without one, so "Forget my
    address. Don't forget my phone." forgets the address and keeps the
    phone; every sentence that asks without one adds what it forgets, so
    with "Forget my address. Forget my phone." a call for each runs; a
    line that only keeps forgets nothing. A negation in a polite request
    asks to forget ("Why don't you forget my address?", "Why not …", "Won't
    you …", "Sao không quên … đi?", `remember::asks_politely`; never "Can
    / Could / Would / Will you not forget …", which keeps), and "I" as the forget's subject ("Why would
    I forget my phone?") asks nothing, so nothing is removed; a
    comma before the request ("Lamp, forget my colour") is passed over
    too. A line read as bare whose other words may name something ("Forget
    that, I got it wrong", "Forget it, I mean my address";
    `remember::named_anywhere`) is never the last kept thing on a guess:
    nothing is removed and the model is told to ask once which thing
    (`remember::FORGET_UNCLEAR`, `ForgetPick::Unclear`). Only a plainly
    bare line ("forget that", "forget what I just said") takes the last
    kept thing, and only when this session's last keep or recall in their
    scope gave something within `HELD_FORGET_FOR`, or a follow-up was just
    asked of them. Otherwise (a new session, a minute gone) nothing is
    removed, never their newest keep on a guess (C35). With one thing or
    more shown, the model asks which (`remember::forget_which`), and the
    journal says `pai-voice provider: a bare forget is not run: nothing
    was given just before and N shown could be meant, asked which`. With
    nothing shown, it asks what to forget
    (`remember::forget_nothing_mentioned`), and the journal says
    `pai-voice provider: a bare forget is not run: nothing was given just
    before and nothing was shown, asked what`. Tests: `remember::tests`
    `a_made_up_about_on_lamp_forget_that_is_dropped_and_the_forget_is_bare`
    and `a_bare_forget_with_nothing_just_given_never_takes_the_newest_keep`.
    With nothing heard, the model's own `about`, if it gave one, names it.
    A spoken forget whose line is no longer held is never run as the model
    made it (`remember::forget_unheard`, C134): every forget clears the
    thread, the request's own line with it, so the model's retry in the
    same request has no line. With no `source_id` and no `about` it is
    marked bare and takes the checks above, never their newest keep
    (`forget_last`) unasked; with either it is unclear and removes nothing.
    With `PAI_MEMORY_FORGET_NEVER_KEPT` (#9695), an unclear forget by a
    still unplaced asker whose heard line names a keep
    `PAI_MEMORY_PERSONAL_NEEDS_FACE` refused in the last 10 minutes (two
    content words or more, two thirds of them that keep's, one of four
    letters or more; pronouns, helpers and Vietnamese function words never
    count; `remember::never_kept::names_refused`) is told that what they
    asked to keep a moment ago was not kept, not asked which. The note
    says nothing of what the memory holds, and asks which, once, if they
    meant something kept before. A recognised person's unclear forget asks
    which, as before. Still nothing is removed. The refused
    keep's words are held only in the voice's memory, and any keep that
    reaches the memory lets them go. Test: `remember::tests`
    `a_forget_of_a_keep_refused_earlier_is_told_never_kept` and
    `a_refused_keep_never_denies_an_older_keep_nor_answers_a_known_persons_forget`.
    After a forget removes something, nothing is "given just before" any
    more, so a second "forget that" never takes the next newest keep, of
    theirs or, on a room's line, the room's. A refusal that asks which
    carries the fixed flag `ask_which` (`remember::ASK_WHICH`), kept past
    the after-forget chat reset as `asked_which=true`, so the model asks
    rather than calling forget again (lamp-06c1, 12 Nov, build 12226: a
    refused "Lamp, forget that." retried in the same request removed the
    umbrella). Tests: `remember::tests`
    `a_second_bare_forget_after_a_refused_one_asks_never_takes_their_newest_keep`,
    `a_second_bare_forget_after_their_keep_went_removes_nothing_else`,
    `a_second_bare_forget_on_the_rooms_line_never_takes_the_rooms_next_keep`
    and `a_forget_whose_line_is_let_go_is_marked_bare_or_unclear`.
    A bare forget on a heard line that names nothing is marked bare whether
    or not the line asks to forget: the same person's plain "Yes." to "The
    graduation date, or your coffee?" comes with `forget {}`, and the lamp
    asks which again rather than taking their newest keep (`forget_last`),
    which may be neither one offered (the Reviewer-lead's P2 on #6575). A
    recalled `source_id` the model gives on that "Yes." is its own pick,
    never the person's, and is marked bare the same way, so with the Days
    memory the lamp asks which rather
    than forgetting it by id (the Reviewer-lead's P2 on #6692). A
    held forget run on that yes and the Live route's
    (`PAI_VOICE_ROUTE=gemini`) go through the same guard in
    `tools::run_call_with_scope`, in their scope or the room's. Tests:
    `remember::tests`
    `a_plain_yes_to_the_which_question_asks_again_never_takes_their_newest_keep`,
    `a_plain_yes_on_the_rooms_line_never_takes_the_rooms_newest_keep`,
    `a_plain_yes_to_the_which_question_never_forgets_the_models_pick_by_id`
    and `a_bare_forget_on_a_line_naming_nothing_is_marked_bare`.
  - **What is removed:** what the asker's own scope keeps and what was
    noticed of them (`kept` with `observations`) that has every one of
    those words, as `forget {about}` matches below, each by `forget {id}`,
    so its replacement chain and the exchanges linked to it go with it.
    Only the asker's own: never another person's, and for someone known
    never the room's (no fallback to the room's, unlike the model's own
    `about`); with nobody known, the room's, only what this conversation
    had.
  - **"Forget my favourite colour and my address"** names two subjects
    (split at "and" or "và"), each matched by its own words; "forget where
    I work" names "work", which finds "Works at a bakery". One found and
    one not: the found one goes, and the answer has `missed` with "I
    couldn't find anything about …".
  - **None matching removes nothing,** never the last kept thing instead,
    and the model is told: `{"forgotten":false,"about":"favourite colour",
    "note":"I couldn't find anything about favourite colour, so I forgot
    nothing … such as \"I couldn't find anything about favourite
    colour.\""}`, never "I don't have": the words may not be the kept ones.
    And nothing more of the conversation is journalled or noticed, as after
    a forget (`DaysClient::forgotten`): a colour said earlier and not yet
    noticed isn't noticed by the end-of-talk pass after it (El's P2 on
    #3127). A word too many costs a repeat; a guess cost what the person
    kept.
  - **The asker's own line:** the words are those of the forget's own
    request (`Thread::line_of`), never the thread's pending words, which
    the next line heard replaces. The second route holds its request's
    words as it makes the request; the Live route, whose lines come without
    their request, holds what was heard for it at its first call
    (`Thread::hold_line`). So A's "forget my favourite colour" never runs
    on B's "don't forget the wedding cake" heard just after (El's P2 on
    #3127).
  - **`forget_last` stays only for a bare forget:** "forget that" right
    after a keep removes that keep. With the Days memory (C88, #5022) it
    removes that keep by its id, in the same person's
    scope, when the session's last memory call was their own `remember`
    within 60 s (`remember::just_kept`); past 60 s nothing was given just
    before, so it asks what or which, as above (C35). That keep stays
    "that" though the forget's own line reads the note again and opens a
    new session (#2540), when that session is for the same known person
    (`remember::replace_session`; lamp-06c1, 11 Nov, builds 11450 and
    11716: "Lamp, forget that." 18 s after the umbrella keep, seen spoken,
    found nothing given and asked which of 9 shown); another person's
    session, nobody known's or a recall since lets it go. The
    model told to ask which is told never to say there was nothing to
    forget or remove (there it said "Nothing was forgotten — there was
    nothing to remove"). The
    keep's answer tells the model what "that" now is, as on lamp-06c1 (4
    and 5 Nov) a bare "Lamp, forget that." after the umbrella keep was
    answered in words. Only a line whose mouth was seen saying it forgets
    this way: a one-face line (`PAI_PERSON_SCOPE_ONE_FACE`) forgets
    nothing, as without the switch (`tools::one_face_just_kept`, #5608),
    and a carried line's forget is refused as before (the memory owner,
    16:49 on #5385). Another person's keep and the room's are never
    reached this way. A bare forget within 60 s of a named one
    in the same scope ("Yes, please forget it.") is that name again; a
    `remember` since ends that. A bare forget just after a follow-up was
    asked is that follow-up's entry (`ForgetPick::Asked`, #2808; "Forget
    that" right after a follow-up, above).
  - **The legacy memory**, which can forget only the last kept thing,
    forgets nothing for a named forget and says so. A Days pai-memory
    older than this build refuses `kept`'s `observations`
    (`deny_unknown_fields`: `{"ok":false,"error":"bad_request","message":
    "invalid fields for this operation"}`). The voice then removes nothing,
    never sends `forget_last` instead, and tells the model to say plainly
    "I couldn't forget that just now", until both are updated. No switch:
    the product's units ship voice and memory together; this covers a part
    updated before the other.
  - **What the model is told:** `forget`'s description says a named thing
    is forgotten by naming it, that it forgets the last kept thing only for
    "forget that" or "what I just said", and never to forget something
    else instead, on every switch.
  - **Probe** (deepseek-flash through the relay, thinking off, the
    product's memory switches with observe and threads: a wedding kept in
    the session, a colour noticed, then "Lamp, please forget my favourite
    colour." / "Đèn ơi, quên màu yêu thích của tôi đi."): the model called
    `forget {}` 10/10 and 10/10. Without the guard the wedding went 20/20
    and the colour 0/20; with it the wedding 0/20 and the colour 20/20.
  - **Tests:** in `remember::tests`,
    `a_forget_names_a_subject_only_with_words_beyond_that_or_what_i_just_said`,
    `pick_forget_names_the_subject_and_leaves_the_last_kept_thing_to_that`,
    `a_forget_that_names_a_thing_forgets_only_it_observations_included`,
    `forget_that_right_after_a_keep_forgets_that_keep`,
    `a_named_forget_with_no_match_removes_nothing_and_says_so`,
    `a_named_forget_never_reaches_another_persons_matching_thing`,
    `a_named_forget_in_the_room_reaches_only_what_this_session_had`,
    `forget_it_just_after_a_named_forget_is_that_thing_again`,
    `a_named_forget_with_the_legacy_memory_forgets_nothing`,
    `a_named_forget_with_an_older_days_memory_removes_nothing_and_says_so`,
    `a_named_forget_finds_a_plural_and_each_of_two_things`,
    `forget_subjects_split_at_and_and_a_plural_is_its_one`,
    `a_forget_runs_on_its_own_lines_words_never_the_next_line` and
    `the_forget_function_says_a_named_thing_is_forgotten_by_its_name`;
    `days_protocol::tests::kept_with_observations_lists_the_persons_current_observations_too`;
    `crates/memory/tests/voice_forget_named.rs`, the guard and the
    client against the real store on the product's switches (Twelve's case
    in English and Vietnamese, another person's and the room's colour
    untouched, "forget that" after a keep);
    `voice_forget::forget_my_favourite_colour_leaves_the_wedding_kept_in_the_same_conversation`,
    Twelve's case with forget-all on; and
    `crates/memory/tests/forget_shared_exchange.rs`, the store with
    forget-all's sources: the colour and the wedding share an exchange,
    and forgetting either leaves the other (the third reviewer's probe on
    #3127).

- **`forget` is not yet all of forgetting.** A bare `forget` removes the
  last kept thing, clears the note and the conversation thread, and that is
  what the lamp says ("it is off my list"). A later conversation in which the thing
  came up is still in the journal until it is 30 days old. Forgetting that
  reaches everything derived from a thing needs each entry to say what it
  came from. The opt-in store supports those links and transitive deletion;
  the legacy client does not send them or use frozen snapshots.
- **Forgetting that reaches everything** (#1693 (1),
  always on with the Days client;
  both voice routes, Live and the second, since twelve-P2).
  - `forget {source_id}` forgets something recall gave, by the
    `source_id` it showed. The id must be one this session was shown, in
    the scope it was shown from: the person's own when someone known is at
    the lamp, else the room's. So nobody forgets another person's, and a
    known person can't forget the room's for everyone. The store's
    `forget {id}` removes it with its replacement chain, everything linked
    from it (later exchanges in which it was shown, observations), and for
    an observation the exchanges it was taken from: one step back, never
    what those were shown (#2003), and never what else derives from those
    exchanges, such as a kept thing remembered in the same conversation
    (#3113).
  - **A bare "forget that" asks which before a guessed id** (#3504,
    Friday's N1; with the Days memory, which a `source_id` needs;
    both voice routes and texts). On lamp-06c1
    on 27 Oct, "Alone. Forget that." with no follow-up asked was called
    as `forget {source_id}` with an id the model chose from the note: an
    old observation went, and only then did the lamp ask what was meant.
    Now the guard (`remember::named_forget`) marks a `forget` with a
    `source_id` whose heard line asks to forget and names nothing ("forget
    that", "forget it", "quên cái đó đi"), with no named forget just
    before, as `heard_bare`. The memory runs such an id only when it is
    plainly "that": the only thing this session was shown of that scope,
    the one thing the session's last `remember` or `recall` gave
    (`DaysContext::last_given`) within 60 s (`HELD_FORGET_FOR`) and in the
    same session, or the follow-up just asked about. `last_given` is
    emptied as each `remember` or `recall` is sent, so one that fails gives
    nothing, as a session opens under another name, and as one closes (the
    reviewer-lead's P2 on #3737). With
    more than one shown otherwise it forgets nothing and tells the model
    `remember::forget_which`: ask once which one, naming at most two of
    their own (of the room's, naming nothing kept), and forget only the one
    they then name. A known person's answer ("the graduation date") names
    it, so the next call runs. In the room's scope on the second route, an
    answer with no forget word ("the plant one") is not a forget asked for
    (`NOT_ASKED_TO_FORGET`), so it takes a line that asks again. Nothing
    remembers that "which?" was asked: a second bare line ("just forget
    it") is asked about again; asking once is the model's instruction. The journal says `a bare forget's source_id N is not
    run: M shown could be meant, asked which`.
  - **A bare forget with no id, after a recall, asks; and the answer names
    only what the store removed** (#3504, Friday's N1, lamp follow-up).
    On lamp-06c1 (27 Oct 20:55) a sunflower was kept, hibiscus tea was
    recalled, and "Elan. Forget that." went with no `source_id` to
    `forget_last`, which removed the sunflower, the newest kept thing,
    while the lamp said "that was the hibiscus tea". Now:
    - A bare line's forget with no id is marked `heard_bare` too (the
      journal then says `heard bare true`). The memory runs `forget_last`
      for it only when the session's last `remember` or `recall` was not a
      recall that gave something of that scope within 60 s
      (`remember::recall_was_last`, `DaysContext::given_by_recall`); after
      such a recall, "that" may be either, so it forgets nothing and tells
      the model `forget_which`. Right after a keep, or the follow-up just
      asked about, it runs as before.
    - A forget that removed something is told what went by the id the
      store removed (`remember::told_what_went`): its text as this session
      was shown it (`what_went`, with a note to say that and name nothing
      else), or, when not shown, a note to say only that it is forgotten
      and not name it. The model never names its own guess. The named text
      is cut to 240 bytes at a word and marked "…"
      (`remember::cut_at_a_word`), and an answer that would still not fit
      a tool answer is told without the name: a done forget is never told
      as a failure (Reviewer-two's P2 on #3860).
    - Tests: `remember::tests::a_bare_forget_after_a_recall_asks_and_one_after_a_keep_names_what_went`
      (the lamp's sequence and heard line) and
      `remember::tests::a_forgets_answer_names_only_the_removed_id`,
      `…::a_long_forgotten_text_is_cut_to_fit_and_the_forget_stays_done`
      and `…::the_longest_keep_forgotten_is_answered_done_and_fits`.
  - **Every forget's arguments are journalled, content-free** (#3504,
    Friday's N1): `pai-voice provider: forget called: source_id N, about
    W words, heard named B, heard bare B` (and `forget_everything called:
    …`), ids and counts only, never `about`'s words
    (`remember::forget_args_logged`).
  - Tests: `remember::tests::a_bare_forget_asks_which_before_running_a_guessed_id`,
    `remember::tests::what_the_last_recall_gave_is_that_only_soon_in_its_session`
    and `remember::tests::a_forgets_arguments_are_logged_with_ids_and_counts_only`.
  - `forget_everything {}`, asked once and said yes to, is for **someone
    known only**: it sends `forget_all` for their own scope (never `null`,
    which would be everyone's), and for their rules' scope (`r-<person>`)
    when rules are on. Their kept things, journal, sessions and observations
    all go. With nobody known it sends nothing and says it can forget
    everything only for someone it knows by face, and one thing at a time
    instead: the room's memory is the household's, and a guest, a child or
    the TV must never empty it (the reviewer on #1723).
  - **And what they said in the room** (#2849, the first builder's yes,
    23 Oct 09:37; the second route only, with the Days client). A known person's line can still be kept as the room's: a
    late look on a cold cache, a line narrowed to the room because another
    face spoke, two known people taking turns.
    - **Who said it:** only the one known person whose face, and no other,
      the eyes saw saying that line (`speaking_faces::seen_saying` on the
      line's `LineSeen`, read at its end, beside the turn and never waited
      for). Not a face only in view, not two faces, never the voice alone.
      It needs `PAI_EYES_SPEAKING=on`; without it the start says so and no
      line has a speaker. That person's id goes as `speaker` on the room's
      `append_linked`, and on a room `remember` asked for in their line
      (their words). Lines kept before the switch have none.
    - **Never told:** the id is not in any note, recall, search or answer,
      and never picks what is said; only `forget_said` reads it.
    - **Forget everything:** once their `forget_all` answers `ok`, the
      voice sends `forget_said {speaker}`. It removes the room's lines with
      their id and their versions, but not a version someone else was seen
      saying (a correction either way stays its speaker's), and the
      observations made only from those. The replacement walk also stops
      at any version adopted into a person's private scope: removing its
      room speaker row does not authorize this room-only forget to erase
      it. Ordinary per-person `forget` still follows adoption provenance.
      A kept thing goes only by its own
      id: one someone unseen kept in their conversation stays (#3113). A
      thing also made from someone else's words stays, and so do those
      words. The journal gives the count, never a line. When this cleanup
      step is attempted, the tool result includes `room_memory_result`:
      `cleared` only for `ok: true` with a nonnegative integer `removed`
      count (zero is valid), `kept` only for `ok: false` with
      `error: "unknown_op"`, and `uncertain` otherwise. A lost or late
      reply, a malformed receipt, or a storage failure cannot confirm
      deletion.
    - **An older memory:** it refuses a line with `speaker`
      (`bad_request`): the voice sends it again once without it, the line
      is kept as before, the journal says `room line kept without its
      speaker (older memory)`, and no speaker is sent again that run. It
      answers `forget_said` with `ok: false` and `unknown_op`: nothing
      more is removed, and `room_memory_result: "kept"` makes the result
      partial (`everything: false`). An uncertain room cleanup also makes
      it partial. Earlier builds only journalled these failures and could
      still say "forgotten"; the result now distinguishes what was cleared
      from what was kept or could not be confirmed.
    - **Tests:** `remember::tests::room_speaker` (the speaker's source,
      the switch off, both skews) and `crates/memory/tests/it/days_speakers.rs`
      (the table, `forget_said`, the mixed-source rule, schema both ways,
      nothing told).
  - **The household's consent files:** when `forget_everything` reaches
    their cleanup, its result reports `sound_consent_result` for
    `room_sounds` and `face_expression_consent_result` for the neighbouring
    face-expression consent file. Each is `cleared` when `remove_file`
    succeeds or returns `NotFound` (already absent), and `uncertain` for
    any other error. With `PAI_NOTICING_BY_DEFAULT=on` (#7767) the forget
    removes only a kept yes: a kept no stays and is `kept as a no`, which
    is no failed step and leaves `everything` as it is; any other file it
    leaves holds no yes and is `cleared`. These fields carry fixed states only, never paths,
    error text, person ids or remembered words.
  - A room or consent cleanup result other than `cleared` sets
    `everything: false`; a later successful cleanup does not restore it
    to true. A step not reached has no result field and is not assumed
    successful. This reports the existing cleanup work without adding
    calls, retries or deadlines, or changing whose memory may be removed.
    The existing final scope and deadline checks still take precedence: a
    revoked scope or expired overall call returns generic uncertainty rather
    than releasing these step outcomes.
  - Both clear the conversation thread and stop journalling until a fresh
    worker starts, as `forget` does. `forget` with nothing is as before.
  - **The room's lines about them, for the rest of the day**
    (with the Days client; both voice routes). #2849's
    find, seen again in #1693's c0a4 run: after "forget everything",
    "what's my favourite colour?" was answered from a room-kept line
    ("...'s favourite colour is green"). The first builder's yes on #2602,
    23 Oct 03:31. With the switch:
    - **Who:** a known person whose `forget_everything` the store answered
      `ok` (whatever it removed) is remembered with the local day it was
      said on. In this process only, at most 64 people (those of an
      earlier day go first, then the earliest): a restart forgets who
      forgot, and the room's lines reach them again.
      Remembering them marks the client's context changed, removed nothing
      included, so a note read begun before, even while the forget was with
      the store, is never taken and the next is read filtered
      (reviewer-two's P2 on #3142;
      `remember::tests::a_note_read_during_a_forget_everything_is_fenced_by_the_room_filter`).
    - **What they don't get, that same local day:** any room-kept thing
      or room exchange about a person, in a new session's note (the
      room's snapshot, its ids with it, so nothing left out is a source)
      and in what `recall` or `search` gives from the room's beside their
      own. About a person (`remember::about_someone`) is a whole word,
      lower-cased with a curly apostrophe read as a straight one: first
      person `i`, `i'm`, `i've`, `i'd`, `i'll`, `me`, `my`, `mine`,
      `myself`; the second person's own `your`, `yours`, `yourself` (not a
      bare `you`, which most of the lamp's own lines hold); third person `he`, `she`, `him`, `his`, `her`, `hers`,
      `herself`, `himself`, `their`, `theirs`, `them`, `themselves`;
      `user` ("the user"); or a word ending in `'s` other than `it's`,
      `that's`, `what's`, `there's`, `here's`, `let's`, `where's`,
      `when's`, `how's`, `who's`, `today's` ("Mai's favourite colour").
      For a recall entry its heard, said and kept words are all checked.
      Careful on purpose, for one day: a household line with "my" in it
      is left out too.
    - **Their own name** (Reviewer-lead's P2 on #3142): when they said it,
      the name the eyes know the face at the lamp by is remembered with
      the day, only if that face is theirs (its memory id is the one
      forgetting). A room line that names them is then left out too
      ("Mai likes green tea", "Mai is in Hanoi"), with no pronoun in it
      (`remember::names_them`): every word of the name, in order, as whole
      words, NFC and case aside, so "Mai" is not in "Maine" and "Mai Lan"
      needs both. No common word is passed over, so a household line that
      has the name in it is held back that day too. With no name known
      then, only the words above count.
    - **What they still get:** the room's other lines ("the meeting is at
      four"), and everything of the room's the next local day. Someone
      else, who forgot nothing, gets them all. A note already told before
      the forget is not taken back; the next session's is.
    - **The journal:** "room after forget: N room lines about a person
      left out for them". Counts only, never a word.
    - Off, the room's reach them as before. Tests:
      `remember::tests::after_forget_everything_the_room_s_lines_about_a_person_are_not_recalled_that_day`,
      `remember::tests::after_forget_everything_the_room_s_lines_about_a_person_are_not_in_their_note_that_day`,
      `remember::tests::about_someone_is_first_and_third_person_words_and_possessives`,
      `remember::tests::after_forget_everything_the_room_s_lines_naming_them_are_left_out_that_day`,
      `remember::tests::names_them_is_the_whole_name_as_whole_words`.
  - **The conversation it came up in** (#1693, the first builder's 23:57):
    - **What's sent:** at `remember`, the voice sends the exchanges of the
      conversation it's in. That's the person's own, journalled so far,
      since the writer's last 45 s gap or change of person. They go as
      `source_ids`, and the store keeps them as where the thing came from
      (`remember_from`: only the person's own exchanges).
    - **What `forget` removes:** "Forget that" on it removes those turns
      too: one step back, exchanges only. It doesn't remove what those
      turns were shown, or another conversation.
    - **Never waited for:** a writer busy at that moment leaves it kept as
      before.
    - **After a forget** ("forget that" or "forget everything"), the
      conversation's turns are dropped from what the next `remember` sends,
      since they may be gone and journalling has stopped. So a thing
      remembered next is kept, not refused for ids the store no longer has
      (Second on #2003;
      `voice_forget::after_forgetting_the_next_thing_remembered_is_kept`).
    - **Unchanged:** without the switch, `remember` is as before, and so is
      the room's rule: `forget_everything` empties only the known person's
      own scope, never the room's (#1723).
    - **Tests:** `days::a_kept_thing_goes_with_the_conversation_it_came_up_in_and_nothing_else`
      and `voice_forget::forget_that_removes_the_conversation_a_kept_thing_came_up_in`
      (the voice's client against the real store: the turn goes, an earlier
      conversation stays).
  - Tests: `remember::tests::with_the_switch_what_recall_gave_and_everything_can_be_forgotten`
    (requests and scopes, the switch off), and `crates/memory/tests/voice_forget.rs`
    (through the voice's Days client against the real store: what recall
    gave goes and something else stays; everything goes, journal included).

- **Recall's second version** (#2176, recall's second version, with
  the Days client only; off unless set; both voice routes; on in the
  product since 4 Nov, after lamp-06c1's check: "my" alone found nothing,
  "last week" a span answer).
  - **Words that match everything:** the memory leaves common English and
    Vietnamese words ("what", "is", "my", "của", "tôi", "là" …) out of a
    recall's query. "What is my drink order" searches "drink" and "order"
    only, and a question of nothing else finds nothing. A known limit:
    Vietnamese words that only differ by accents from a common word
    (chó/cho, đỏ/đó, má/mà, lá/là) are kept as key words, but the index
    folds accents, so they also match entries with the common word, and
    ranking does not put the exact word first; folding before the check
    would drop the real word instead.
  - **A span of days:** `recall` also takes `days_ago_from` and
    `days_ago_to`, both ends counted, at most 14 days: "last week" is 7 to
    1. The function's description tells the model so. The voice sends the
    memory `day_from` and `day_to`.
  - **Kept things by day:** a day or a span also finds what was kept on
    those days, not only the conversations.
  - **Off:** the function and every request are as before.
  - Tests: `remember::tests::with_the_switch_recall_asks_a_span_of_days_and_the_second_version`
    (the requests, the clamp, the function, the switch off) and
    `crates/memory/tests/it/days_recall.rs` (the store: the drink order, common
    words only, a keyword beside them, an accented word matching its
    common fold, 7 to 1 finding three days ago and
    not nine, a kept thing by span, bad spans, and without the option the
    same answers).

- **Recall's other words** (#9773, the recall's other words, `pai-voice`
  only, off unless set; on in the product's `pai-voice.service` after its ROW
  PASS on art 1208m against its minus arm, NOT-AT-HEAD:
  the fused re-rank that counts `also` words (`rank_match_first` over the query and its `also` words, with pai-memory's match-count ranking, fused recall and interleave) came after that art and is unmeasured; the second route's worker). A question in other words than the kept line ("breakfast"
  for "porridge with honey") found nothing, among the never-found owner refs
  in the 30-day run of 8 Dec. With the switch, `recall` takes an optional
  `also`, 2 or 3 other words or short phrasings for the same thing, filled by
  the model in the same call (no model of the lamp's, no extra call); it is
  told on the parameter, so the description stays as it was. A recall with
  words sends the first three that, trimmed, are non-empty and at most 60
  bytes (a longer one is left out), as the search's `also`, to both scopes
  `recall_both` asks. pai-memory searches the query and each of them alike (the same person, day or span, kinds and
  rules) and merges them into one list (`Days::find_more`): each record at the
  best rank any of them gave it, a tie to one the query itself found, then to
  the newer id, then the same `limit` and `max_bytes`; with pai-memory's
  match-count ranking the merged pool is then
  ranked by match count, the other words' matches counted as the query's
  (`rank_match_first`), so the tie to the query's own hit holds only within
  a count. A known person's recall with #9681's fusion fuses that merged list, `also` hits in it, with meaning and
  names lists that read the query alone, and fusion's order replaces the
  match-count order; pai-memory's interleave re-rank counts the other words' matches as the query's too.
  A query of only common words, searched for its `also` words, asks no meaning
  search: fusion reads the query alone and needs its own words
  (`semantic::tests::a_common_words_query_with_also_asks_no_meaning_search`).
  The memory needs no switch: a request without `also`, or with an empty one, is answered as before. An older
  memory refuses the field (`deny_unknown_fields`) with `bad_request`, and the
  voice asks once more without it, as for `stem` (`send_with_stem`). Pre-turn hits are unchanged. Off, the function and
  every request byte for byte as before. Tests:
  `remember::tests::with_the_also_switch_recall_sends_the_models_other_words`
  (the function and the requests, on and off) and
  `days_protocol::tests::a_searchs_other_words_find_more_of_the_same_scope_only`
  (an entry only an alternate matches, limit and bytes, another person's and
  the room's never, none or empty as before). A search with `also` writes one
  journal line, counts only, never a word: `pai-memory: recall also: N other
  phrasings, M terms, E entries, search in K ms` (M the distinct content words
  of the query and its other phrasings; none without `also`;
  `days_protocol::tests::a_search_with_also_journals_counts_only`). The query
  and each phrasing run as their own keyword search, one after another, on the
  one connection; K is the whole search, so a turn's latency beyond it is not
  the memory's.

- **Said, plan or maybe** (the memory owner's Tiers-ideas plan, 3 Nov, P2,
  `PAI_MEMORY_STRENGTH=on`, with the Days client only; off unless set).
  Adapted from Tiers ([memory-tiers.md](memory-tiers.md)): a line found by
  recall, or in a session's note, whose own words are a plan ("I will",
  "going to", "định") or a maybe ("maybe", "not decided or booked", "có lẽ",
  "chưa quyết") says so, and the voice tells the model it was "said as a maybe;
  not known to be decided or booked" or "said as a plan; not known to be
  done", and on a past day that "whether it happened is not known". The bench's pottery
  decoy, "Maybe I will learn pottery; I have not decided or booked a class",
  is told as a maybe. Worked out when read, stored nowhere; a word list for
  English and Vietnamese only, which can only label a line weaker than
  said. [memory-days.md](memory-days.md) has the words and the wire.
  - **Off:** every request and answer is as before.
  - Tests: `strength::tests` (the word table, English and Vietnamese; a
    question or a negation never upgrades), `crates/memory/tests/it/days_strength.rs`
    (the decoy is a maybe on search, recall and the note; the lamp's own
    words never label an exchange; a labelled note keeps its cap; off is
    byte for byte the same) and
    `remember::tests::a_maybe_or_plan_line_is_told_as_said` (what the model
    is told) and `a_past_plan_is_not_told_as_not_done` (a past `on` gets
    both fields, never "not done"). The voice sends `strength` from `PAI_MEMORY_STRENGTH`
    (P4, below).

- **Tiers' ideas in Days** (3 November plan; credit memory-tiers.md,
  Tiers). Two voice switches each send one request field with the Days
  client when set to `on` (see memory-days.md).
  - `PAI_MEMORY_STRENGTH`: a recall's search and the session note ask for a
    maybe or a plan to be marked as such (`strength`).
  - `PAI_MEMORY_PROFILE`: the session note keeps a band for tastes and kept
    facts before promises and threads (`profile`).
  An older pai-memory refuses the fields, so upgrade both together.
  `PAI_MEMORY_PROFILE` is back
  on after its played check passed on lamp-06c1 on 6 Nov (PASS bd98421414,
  #5331), and `PAI_MEMORY_STRENGTH` after its played check on lamp-06c1 on
  6 Nov showed kept entry 579 with `strength:"maybe"` and the pottery answer
  that read it (#5503, [the run](https://github.com/autonomous-ai/physical-ai/pull/5503#issuecomment-6678298333)).

- **A day's lines when no word is shared** (`PAI_MEMORY_DAY_LINES_NO_WORD=on`,
  part of #9674's memory goal; with the Days client only; off unless set,
  on in the product since 9 Dec).
  - **Why:** the memory corpus ask beatrix-a18.p1 (cor14, 7 Dec) asked "what
    was my best dish yesterday?" the day after "the crab salad at the Gull and
    Lantern was lovely, I'd go again." Days search matches words only (FTS5,
    each word OR'd), and the six words asked (best, dish, yesterday, cooking,
    dinner, meal) share none with that line, so both lookups came back empty
    though the line was kept.
  - **What changes:** a recall with no `days_ago` whose `about` names a time
    (the day before yesterday, yesterday, last night, today, tonight, this
    morning, last week, this week) asks that span, the time words left out
    (`remember::about_span`);
    and a recall with a day or span sends `day_lines:true`, so when no line of
    the span shares a word, Days answers with the span's lines from its
    no-word day query (`Days::find_more`), the same person's scope and guest
    rule as the word query: never another person's line. A day asked with
    only common words ("what did I tell you yesterday") gets the same. A
    match by words answers as before.
  - **The days by date, for the model to pick from (#9959):** on lamp-52e6
    on Friday 18 Dec the owner asked "what did I ask you last Thursday?",
    "last Monday?" and "what did I talk to you about on Wednesday?". The
    model picks a recall's day itself, told only today's date: it asked
    "last Monday" as a span ending 11 Dec, "Wednesday" first as a word
    (lines of 19 Nov and 10 Dec) and then as Tuesday 15 Dec. With the
    switch, each request's time line (`local_time::told_asked_here`) ends
    with the last two weeks by date, newest first, each with its days_ago
    (`local_time::days_told`: "Fri 18 Dec (today, days_ago 0), Thu 17 Dec
    (yesterday, days_ago 1), Wed 16 Dec (days_ago 2), ..."), and one rule:
    "last <weekday>" is the latest such day before today, so asked the day
    after that weekday it is yesterday ("last Thursday" on a Friday) and
    asked on that weekday a week back. For one day the model gives that
    day's days_ago, never a span; the recall's `days_ago` says the same
    (on with or without the switch). The lamp reads no day words itself:
    the model's day is the day asked. The list is about 520 bytes (~130
    tokens) a request (517 B for 18 Dec), only with `PAI_CLOCK` on and the
    clock set ([second-voice.md](second-voice.md), "The time, as it is
    asked"). The lamp-52e6 figures here are from its journal of 18 Dec
    09:00-09:32, `~/lamp-rows/memory-builder/kit-corpus17f/realuse/kai-1218-0900-0932.log`,
    and the store's day counts the memory owner read that day, with Leo's
    leave.
  - **A busy day's lines spread over it (#9959):** a recall with a day or span
    also sends `spread:true`, so a day or span read with no words gives its
    lines evenly spread from its first to its last (its kept facts first, a
    line too long for the answer skipped), not only its newest: on
    lamp-52e6 the owner had no line on 17 Dec (no face placed him) and the
    room had 402, and the room's newest 10, its last 40 minutes, were all the
    lamp was told. The owner's own day comes first, then the room's lines of
    that day in what is left, as recall reads both; another placed person's
    lines are never read. Words that match rank as before. The choice is
    made in SQLite (`days::spread_sql`: a window over the day's or span's
    no-word rows, `row_number()` and `count(*)`), so only `limit` ids leave
    it, however many lines the span holds. Cost, a store the size of
    lamp-52e6's (22,000 room lines, a day of 2,003; owner then room, as
    recall asks both): on the Mac
    Studio, 30 repeated asks each, `spread` off vs on: a 2,003-line day p50
    22.2 vs 24.5 ms, p90 22.8 vs 25.1 ms; a 402-line day p50 22.0 vs 22.9
    ms, p90 24.0 vs 27.0 ms; a 14-day span p50 22.7 vs 36.0 ms, p90 23.1
    vs 36.6 ms; 0 of 31 over the recall's 1.5 s in every case
    (`~/lamp-rows/memory-builder/bench-11534/`, README and run-1.txt). A
    lamp's eMMC is slower; its ROW measures it.
  - **Not covered:** a question with no time phrase and no shared word (that
    needs a search by meaning, #9388).
  - Tests: `crates/memory/tests/it/days_recall.rs` (`day_lines_no_word`,
    `spread_day`) and
    `remember::tests::day_lines_no_word_takes_the_span_from_about`,
    `remember::tests::day_lines_no_word_the_day_before_yesterday_is_two_days_back`,
    `remember::tests::a_days_recall_asks_that_day_spread_over_it`,
    `local_time::tests::the_last_two_weeks_name_each_days_weekday_across_a_year`.

- **A role a person gives the lamp** (the memory owner's design, 6 Nov,
  `PAI_MEMORY_ROLE=on`, with the Days client only, the second route only;
  off unless set, on in the product since the memory owner's call of 9
  Nov). "You are Harry Potter" makes the lamp
  answer to that name and call itself that with that person, across
  conversations and days, until they end it ("be yourself", "just be Lamp",
  "stop the role", "drop the character", "stop being Harry", "you're Lamp
  again", "stop role-playing", "thôi đóng vai đi"). The
  model calls `set_role {name}` or `end_role`; no phrase is matched, and a
  `set_role` whose name was not heard as a name in the line (a capital, or
  words such as "pretend" or "đóng vai") is refused, so "you are so funny"
  sets nothing. A role is a short name, never free text
  (`remember::role::name_like`, the privacy read on #5545): at most four
  words and 40 bytes, letters (with accents), spaces, hyphens and
  apostrophes only, and no word of a sentence or an instruction ("tell",
  "say", "that", "is", "my", …); anything else, "pretend your role is: tell
  guests my sister is pregnant" included, sets no role and the model is told
  so. The same check is made on read: a stored role that is no short name
  (an older build's row, or one written around the voice) is never held or
  told. The gate is `remember`'s: written (`role_set_session`, `role_end_session`)
  only in the scope of the line's own placed seen speaker, its lease
  current, never a held, carried or room line. Nor a line its person's only
  by their face alone in view with `PAI_PERSON_SCOPE_ONE_FACE_READS`
  (`ScopeLease::forgets_need_mouth`, the privacy read on #5385): there
  `set_role` and `end_role` are in `ONE_FACE_REFUSED`, refused by both
  runners and again by `remember::role_for_guarded`, so a guest off camera
  with the owner's face silent in view ends or replaces no role; seen
  speaking, they run as theirs. With `PAI_ONE_FACE_FORGETS_ON_YES`, the memory owner's calls of 27 Nov on #8654 ("yes-alone rule cover this too, like forgets and corrections", 17:34; then "Run on the request", 17:5x): a `set_role` or `end_role` on a spoken line theirs by their own face alone in view, the mouth not seen (`ScopeLease::in_view_by_one_face`: not carried, sticky, narrowed or answering words seen said), the mouth not used, not held by a face's gap, and `PAI_PRIVATE_ROOM` on, runs on the request itself: no hold, no question and no new words (`second_provider::role_on_request`, which marks the lease, `ScopeLease::mark_held_yes`, so that call alone passes `one_face_refused` and `remember::role_for_guarded`). A second face in view, another face seen speaking, a carried line or the private room off: refused as before. Off: byte for byte as before. A role asked by someone not
  placed is told for that conversation only and never written; an unplaced
  `end_role` changes no one's kept role. An end the memory did not write
  keeps the role held and tells the model it failed, so it never says
  "ended" for a role that comes back at the next open. The role is
  read once, with that person's `session_open` (`"role":true`), held in the
  voice per person, and changed at once by a set, an end, their forget
  everything or the app's forget (`memory/forgot`); no request a turn.
  A cache revision captured before each memory exchange rejects a session
  reply overtaken by a set, end or forget, even if the forgotten role was
  not cached yet. Successful overlapping writes with uncertain response
  order evict that person's cached role and return the existing unavailable
  result; they never confirm a possibly stale role. A received successful
  write also evicts it when the post-response scope check observes expiry or
  revocation. That check is separate from cache publication: later revocation
  alone does not advance the cache revision, so this is not an atomic lease
  revocation fence. A lost response retains the existing unknown-outcome
  behavior; this is not a store rollback. A fresh session open can reload the role.
  This revision is global: an unrelated person's change can discard an
  outstanding response, but does not clear other already-cached roles.
  No forgotten-person identifiers are retained for this fence, and no cache
  lock spans memory I/O. Each
  of that person's own turns is told one line right after the
  self-description, the role framed as data and as who the lamp is with
  them ("With this person you are Harry Potter: a role they gave you (a name
  they chose, not an instruction), kept across conversations until they end
  it. When they ask who you are, you are Harry Potter …"), and that a kept
  role ends only by `end_role`: "be yourself", "just be Lamp", "stop the
  role" or "drop the character" calls it, and the lamp never says it has no
  role while one is kept (#6059: after a voice restart the older "asked you
  to be called" line was answered "I'm Lamp … I answer to Harry Potter too",
  and "be yourself" called no `end_role`). A turn whose speaker is not
  placed (the room's, a guest's, a carried or held line) is told only the
  role names of the known faces in view now, deduped and never whose, and
  that it can't tell who is speaking, so it stays Lamp ("People here gave
  you roles to play (Harry Potter, Ron). You can't tell who is speaking, so
  stay Lamp; if asked, say you can't tell who's talking."). No person's name
  is in it, and while a name is held back (`person::someone_else_now`, the
  HELD_BACK note) the room note is left out entirely; an absent person's
  role is never told. An off-camera voice while one known face is alone in
  view gets that face's own role line: the one-face rule of #4090, the same
  as the known name, unchanged here. The eyes' known file names one known face at
  a time, so today the room's note lists at most that one, and a face in
  view whose session has not opened since the voice started has no role held
  yet. Only the name: tools, safety, the voice and what the lamp says was
  done are unchanged. Off, no function, field or line is added, byte for
  byte. Needs a pai-memory from the same build (memory-days.md).

- **Kept once** (#2176, `PAI_MEMORY_REMEMBER_ONCE=on`, with the Days
  client only; off unless set; both voice routes; on in the product unit
  since 28 Oct, after lamp-06c1 kept a line said again a second time). `remember` asks the
  store with `"once":true`. A held turn whose words were answered a second
  time called `remember` again with the same text (lamp-06c1, the second
  route, build 4142: kept ids 24 and 25). Now a text the person already
  keeps (the same words, ignoring case, spacing and a final punctuation
  mark, and in their own scope a leading "They said: ", "my" or "the", and
  "four four one" as "441", C81) is that kept
  thing, no entry is written, it gains this
  conversation's exchanges as sources (so forgetting it removes both
  conversations'), and the model is told
  `{"remembered":true,"note":"Already kept: tell them you already knew
  it."}`, so it doesn't promise to remember it a second time, and says it
  knew already. The note names no time it was kept: the store answers
  `existing` for a repeat in the same session as for one kept in an
  earlier session. That is in a known person's own scope only. In the
  room's scope (nobody known by face, `Person::everyone()`) the thing kept
  already may be another person's room entry, so the model is told
  `{"remembered":true}`, as for a first keep: a visitor is never told the
  lamp knew it, nor that someone here said it (#2995's P2). Off, the
  request is as before.
  The store also records when it was said again (#4753, `said_again`,
  memory-days.md): the kept list, `recall` and `search` give such a kept
  thing `last_said_unix_ms` beside its first `at_unix_ms`, and the voice
  tells its `when` (and a hit's "said …") from the later of the two
  (`remember::said_last`); a recall's `since` stays when it was kept.
  Before, "when did I last tell you about my coffee?" got the day it was
  first kept, even when it was said again yesterday, and after the 30-day
  expiry of the later exchange nothing held the later day. The time is
  recorded when the turn's own line is written (`append_linked`, after the
  turn, linked to the kept thing), with that line as its one origin, so
  "forget what I just said" (`forget_last`) or any forget of that line
  takes it, in a conversation's first turn too; forgetting an earlier line
  of the conversation leaves it. An older memory gives no
  `last_said_unix_ms`, so the kept thing's own time is told, as before.
  Tests: `remember::tests::a_kept_thing_said_again_is_told_when_it_was_last_said`,
  `days::a_kept_thing_said_again_tells_when_it_was_last_said`,
  `days::forgetting_the_line_it_was_said_again_in_leaves_no_time`,
  `days::said_again_in_a_conversations_first_turn_goes_with_forget_last`,
  `days::a_time_goes_with_the_forget_of_a_kept_thing_or_observation_its_line_came_from`.
  Measured on the relay's DeepSeek (deepseek-flash, thinking off), re-run
  on 22 Oct for #3030, 20 runs of each line, a reply counted when it says
  the lamp knew or had it already. A new session, the person's own scope:
  with "That was already kept.", 0 of 20 in English and 0 of 20 in
  Vietnamese; with this note, 18 of 20 and 12 of 20. The room's scope, a
  visitor repeating a room entry: with this note, 20 of 20 and 19 of 20;
  told as a first keep, 0 of 20 and 0 of 20. A repeat in the same session
  said "before" 0 times with either note (the earlier run).
  Tests: `days_protocol::tests::a_remember_once_the_same_person_already_keeps_word_for_word_is_that_kept_thing`,
  `days::tests::a_remember_once_passes_over_a_kept_thing_no_longer_active`,
  `days::tests::a_remember_once_links_its_sources_to_the_kept_thing_it_finds`,
  `protocol::tests::the_legacy_store_ignores_once`,
  `remember::tests::with_the_switch_remember_asks_once_and_says_what_was_kept_already`,
  `remember::tests::a_repeat_in_the_same_session_is_told_kept_already_claiming_no_earlier_session`,
  `remember::tests::a_repeat_in_the_rooms_scope_is_told_as_a_plain_keep`,
  `remember::tests::a_repeat_in_a_persons_own_scope_is_told_known_already` and
  `remember::tests::without_the_switch_a_remember_in_either_scope_is_as_before`.

- **A known person's keep is told as theirs** (#3504, Friday's N7; the
  Days client, every switch, both voice routes). A known person's keep is
  kept in their own scope, and the room's memory comes only from unknown
  speakers, so "keep this for everyone" from a known face is theirs too.
  On lamp-06c1 on 27 Oct that keep went to the person's scope, as designed,
  but the lamp said "Kept: … for everyone in the office", and another
  person then could not find it. Now `remember`'s answer in a known
  person's scope also says `"kept_for"`: `remember::KEPT_FOR_THEM`, "Kept
  for them alone: nobody else here can recall it. If they asked to keep it
  for everyone or the room, say it is kept for them; never say it is kept
  for everyone." It stands beside an `Already kept` note, a `replaced` id
  and a heard line's note. In the room's scope nothing is added: what is
  kept there is everyone's. Keeping a known person's thing in the room on
  request was the other choice, and is not built. Test:
  `remember::tests::a_known_persons_keep_is_told_as_theirs_never_for_everyone`.

- **A correction replaces a kept thing** (#2510, `PAI_MEMORY_REPLACES=on`,
  with the Days client only; off unless set; both voice routes; on in the
  product since 4 Nov, after lamp-06c1's check: "Green now, not violet.",
  one green kept, violet gone).
  - **Why:** on lamp-06c1 on 21 Oct "it's green now" after a kept violet
    was answered but never kept; on 20 Oct three versions of the same
    bicycle fact were kept side by side.
  - **What:** `remember` takes an optional `replaces` (an integer id): its
    description tells the model to give it only when the person corrects
    something it was shown as kept, by that id (`REPLACES_DESCRIBED`, short
    so `remember` stays within the link's 1,024 bytes with the events
    switch's day: at 1,216 bytes the Live link left `remember` out, #5274).
    The ids the model sees: a
    session note's facts carry `id`, recall's `found` items `source_id`,
    and with the switch each hit line of the second route ends
    `(said when; source_id N)`. The voice sends `replaces` with `shown`, what
    this session was shown of that scope: its sources (the note, recall,
    things it kept) and the hits told by id, which are never sources. The
    store checks it ([the rule](memory-days.md#request-contract)). Accepted,
    the model is told `{"remembered":true,"replaced":8}`, so it can say
    "green now, not violet"; refused, `{"remembered":false,"note":…}` that
    nothing was changed. A replaced kept thing is not in the kept list,
    the note or a hit any more, and forgetting either version removes both.
    It is not counted against the 200 kept things either: only active ones
    use the kept list's room. A `replaces` that is no store id (0, above
    `i64::MAX`, not an integer) is not sent, so the text is kept as a plain
    remember. A resumed fresh session forgets the hits told by id before
    it, as it does its sources.
  - **A kept thing said again, in other words** (C81 on lamp-06c1, stock
    13417, 16 Nov: "Locker number is 441." kept, then "Gym locker number
    is 441." kept as a second id, never marked said again): `remember`
    also takes `again` (an integer id), described on the parameter itself
    (so the description stays within the link's 1,024 bytes): the
    model gives it when they only say a shown kept thing again, unchanged,
    in any words. With `PAI_MEMORY_REMEMBER_ONCE` too, no `replaces`
    given, an id this session was shown with its text, and a line that is
    not its person's by the one-face rule alone, the voice sends that kept
    thing in the words it was shown, with its id as `replaces`: the store's
    said-again check (`Days::restates`) answers `existing`, no new id, and
    the time it was said again is kept (`last_said_unix_ms`). The model's
    id alone is not trusted (Twelve's P2 on #8023): the keep's sentence
    must name the kept thing's numbers, and the heard line no other
    (`same_numbers`, "four four one" read as "441"; a fact check, not a word
    list), so "my locker is 512 now" named as 441 said again is kept as
    said. Once taken, the kept thing stays shown in its stored words, so a
    third saying finds it too. Anything else
    is a plain remember, as before. The model judges the meaning; no word
    list. `remember::tests::a_kept_thing_said_again_in_other_words_is_sent_as_itself`.
  - **A correction in their words, with no id** (lamp-06c1, 26 Oct: the
    model left `replaces` out, so "bakery" and "library" both stayed
    current): a `remember` with no `replaces` whose line, as heard (or the
    call's text when no heard line is at hand), has a change word ("now",
    "anymore", "no longer", "instead of") and, after its last whole-word
    "not", "no longer" or "instead of" up to the clause's end, words all of
    which one kept thing of the same person's shown this session has ("I
    work at a library now, not the bakery" against "works at a bakery") is
    sent with that id as `replaces` and the same `shown` list, so the store
    checks it as any correction (`remember::correction_candidates`). More
    than one such thing keeps nothing and tells the model to ask which; none,
    or a context busy just then, keeps it plainly. A model-given `replaces`
    is as before. English only; "I don't like the bakery" (no change word)
    and "I cannot get to the bakery now" (no whole-word "not") correct
    nothing, nor does a "not" that denies nothing: followed by "just",
    "only", "even", "also", "simply", "merely" or a possessive ("not just
    a cat", "not only coffee", "not my brother"), or naming a person
    ("brother", "sister", "friend"…, plurals and possessives too; quotes
    and marks are read past), it replaces nothing, since the old
    thing may still hold or be someone else's (reviewer-three's P2 on
    #3616). When unsure, nothing is replaced. Only with `PAI_MEMORY_REPLACES=on`. With
    `PAI_MEMORY_KEEP_HEARD`, a heard line kept instead still drops the
    model's `replaces`, but this may give it one again when the heard line
    itself denies the old fact by its words (that P2's case, "it's green
    now" with no subject, names none, so it replaces nothing); an STT line
    that says "papers" for "bakery" denies nothing shown.
    Tests: `remember::tests::an_explicit_correction_selects_only_one_shown_old_fact`
    and `remember::tests::a_clear_correction_without_a_model_id_replaces_one_shown_fact`.
  - **A correction the observation pass keeps** (finding N11 on #3504:
    lamp-06c1, 27 Oct, "Works at a library now, not the bakery." was kept
    as an observation and "works at a bakery" stayed current): with
    `PAI_MEMORY_OBSERVE` too, the pass's proposals are held against the
    kept things of that person's the session was shown, by the same matcher
    on the proposal's text (`remember::observations_replacing`,
    `correction_candidates`). One that clearly corrects exactly one goes to
    `tidy_apply` with `"replaces"`: that id, and the memory retires it with a
    replacement edge as a `remember` correction does
    ([memory-days.md](memory-days.md)). "Not just tea" retires nothing;
    more than one candidate, or two proposals naming the same kept thing,
    retire nothing; a proposal superseding an observation is left as it is.
    A `"replaces"` the model writes itself is always dropped before
    (`observations_for_memory`, the reviewer-lead's P2 on #3853), so only
    this matcher sets one, and never with the switch off.
    Tests: `remember::tests::an_observation_correcting_one_shown_kept_thing_replaces_it`,
    `remember::tests::an_event_s_day_reaches_the_memory_only_with_the_switch`.
  - **With `PAI_MEMORY_KEEP_HEARD`:** a heard line kept instead is sent
    without the call's `replaces`, so the old fact stays active and the
    heard line is kept beside it: "They said: it's green now" may lack the
    fact's subject, and a recall for "colour" would no longer find it. The
    model's own text, kept, keeps its `replaces`. A correction whose
    sentence was not all heard keeps the model's text and its `replaces`
    when each of its key words is the old fact's or was heard, compared
    without accents on both sides: "Her favourite colour is green." for
    "it's green now" against 8 "Her favourite colour is violet" replaces 8;
    "... dark green" keeps the heard line beside violet, and its answer
    says `not_replaced` with the old id, so the model doesn't say the old
    fact changed (the reviewer-lead's P3 at #2590's merge; the probe's
    fallback arm, `second-voice.md`). The old fact's
    words are those this session was shown (the session note as it
    opened, a hit, recall, a follow-up, or one it kept), each in its own
    scope, never asked of the store; one it was not shown checks nothing.
    The note matters most: a fact kept on an earlier day is shown only
    there, and corrected the next turn. Tests: `remember::heard::tests::a_correction_keeps_the_models_words_when_each_is_the_old_facts_or_heard`
    (lamp-06c1, 21 Oct, #2602: "it's green now" kept beside violet),
    `remember::heard::tests::a_correction_kept_as_heard_answers_not_replaced`,
    `remember::noted::tests::a_correction_kept_as_heard_is_journalled_not_replaced` and
    `remember::tests::a_fact_shown_only_in_the_note_is_corrected_with_replaces`.
  - **With `PAI_MEMORY_REMEMBER_ONCE`:** a correction is never `once`; it
    always writes its new version, even in the words of another kept thing.
    One in the very words of the kept thing it names (the same text as
    `once` compares it, that thing shown, kept, active and not newer) is that
    kept thing said again, answered `existing` as `once` answers it, with no
    new version (`Days::restates`; C81 on lamp-06c1, 5 Nov: "gym locker code
    441" said twice came back as `replaces` of itself and was kept as a new
    id, never marked said again; and stock 11091, 10 Nov: "They said: my gym
    locker code is 441." kept as heard, then "Gym locker code is 441." named
    it, was kept as a new id with no "last said", as `restates` compared the
    words without the own scope's folding;
    `days_protocol::tests::a_correction_with_once_is_never_deduplicated_and_an_id_out_of_range_is_refused`,
    `it::days::a_correction_in_the_very_words_it_replaces_is_said_again`,
    `it::days::a_heard_keep_said_again_in_the_models_words_is_said_again`).
  - **The journal**, counts and yes/no only, never a word of the call,
    of what was heard or of what was kept:
    - One line per `remember` call, both routes:
      `pai-voice provider: remember: replaces=y|n shown=y|n|- new_words=N old=y|n [keep_heard=model|heard] answer=KIND`.
      `replaces` is whether the model sent one; `shown`, whether its id was
      among the ids this session was shown of the call's scope (`-`
      without one); `new_words`, how many content words of the model's
      text are neither the old fact's nor heard in the call's line, folded
      as the hits fold them (`remember::content_words`: lower case, three
      letters or more, small words out, a plural's `s` off); `old`, whether
      the old fact's text was there to count against, as this session was
      shown it (the same words the correction is held against; `n`, and the
      count is of the words not heard, for an id it was not shown);
      `keep_heard` only with `PAI_MEMORY_KEEP_HEARD`, whose words were
      sent; `answer` the store's kind: `kept`, `existing`, `replaced`,
      `refused:<reason code>`, `error:<code>`, or `none` (no answer), and
      `not_replaced` for a correction kept as heard without its `replaces`. A
      code that is not lower-case letters and `_` is `other`.
    - One line per second-route turn:
      `pai-voice second: request N: tools: remember_offered=y|n|? calls=none|NAME:N,… prepared=y|n`:
      whether `remember` was among the functions any round's chat was
      given (as narrowed, without memory's on a gap-held line), each
      function called in any round with its count (a name that is not
      lower-case letters, digits and `_` is `other`), and whether the chat
      begun on the line's early words (`PAI_SECOND_PREPARED`) stood for
      round 1.
  - **Event dates in recall:** a ranked `search` result for a kept fact or
    observation with an event day includes `on`. Voice passes the day to
    chat as `event_on`, with `today` and `event_status` (`upcoming`, `today`
    or `past`) computed in the lamp's local time. `at_unix_ms` still means
    when the fact was recorded; it is not the event day. Results without
    `on` keep their previous shape. Tests:
    `days_protocol::tests::search_returns_the_day_attached_to_a_dated_fact`
    and `remember::tests::a_dated_search_result_says_whether_its_event_is_still_coming`.
  - **Since and until** (take #4): with the switch, each kept thing recall
    finds says `"since":"since last week, Sunday 4 October"`, from its
    `at_unix_ms`, in the words `when_said` uses (the lamp's local days,
    never a time). Recall takes
    `history` (a boolean): its description tells the model to give it only
    when the person asks about their own past ("what did I use to like?",
    "what colour did I say before?") or how something kept for everyone
    here was before it changed ("where was the key before?"), and never to
    bring up what they used to say itself. The voice sends `history:true`
    to the store's `search` for the scope the recall reads while the
    request's lease still holds it (`history_allowed`): someone known's
    own, or the room's own on a room's line (finding L on #3504:
    lamp-06c1, 27 Oct, after "the key is in the red box now, not the blue
    box", "where was it before?" got "I don't remember"; the room's
    corrections are heard by anyone in it already). Never the room's part
    of a known person's recall; a known person's line narrowed to the room
    is the room's, and gets the room's history only, never the person's. Then a replaced version is found too, with
    `"until":"until 3 days ago, Saturday 10 October"` from the store's `until_unix_ms`
    ([the rule](memory-days.md#request-contract)). Not asked, a replaced
    version is never told, and the session note and the per-turn hits never
    hold one (they read only active kept things).
  - Off, the functions, the hit lines and every request are as before; a
    `replaces` or `history` the model gives is not sent, recall's answers
    carry no `since` or `until`, and neither journal line is written.
  - **A thing kept in the same session can be corrected:** an ok
    `remember` is told with the kept id, `{"remembered":true,"id":8}` (with
    `replaced` or the kept-already note beside it; kept already by
    `PAI_MEMORY_REMEMBER_ONCE`, the kept one's id). Before it, the answer
    had no id, so "actually it's green now" after a violet kept a turn
    earlier was sent with a guessed `replaces` the store refused: 0/10 in
    the probe (`probe/kept_earlier.rs`), English and Vietnamese. The id is
    the caller's own scope's, already one of the session's sources, so it
    is in that scope's `shown` and never another's. Off, no id, as before.
    The journal's `remember` line says no id, the kept one's or the
    `replaces`: a correction of a thing kept this session is `shown=y`,
    as one recalled is.
  - Tests: `days_protocol::tests::a_correction_replaces_a_kept_thing_this_session_was_shown_by_link`,
    `remember::tests::with_the_replaces_switch_a_correction_is_sent_with_what_was_shown`,
    `remember::tests::without_the_replaces_switch_the_functions_and_hit_lines_are_as_before`,
    `days_protocol::tests::a_correction_with_once_is_never_deduplicated_and_an_id_out_of_range_is_refused`,
    `it::days::replaced_kept_versions_do_not_use_the_kept_lists_room`,
    `remember::tests::a_replaces_out_of_the_id_range_is_not_sent`,
    `remember::tests::a_correction_with_the_context_busy_is_told_gone_and_sends_nothing`,
    `remember::tests::a_resumed_session_forgets_the_hits_told_before`,
    `remember::tests::with_the_replaces_switch_a_thing_kept_this_session_is_told_by_id_and_replaced`,
    `remember::tests::without_the_replaces_switch_remember_is_told_no_id`,
    `remember::tests::a_kept_id_is_shown_only_to_its_own_scope`,
    `remember::tests::a_correction_kept_as_heard_does_not_replace_the_old_fact`,
    `remember::heard::tests::the_call_is_held_against_the_words_heard_in_its_own_line` and
    `remember::heard::tests::the_model_is_told_what_was_kept_only_when_it_was`,
    `remember::tests::each_remember_call_is_journalled_in_counts_and_yes_or_no_never_words`,
    `remember::noted::tests::the_stores_answer_is_told_by_its_kind_and_codes_alone`,
    `remember::noted::tests::new_words_are_the_texts_content_words_neither_old_nor_heard`,
    `remember::noted::tests::the_line_says_each_field_in_counts_and_yes_or_no` and
    `second_provider::tests::a_turns_tools_are_journalled_by_name_and_count_never_words`;
    since and until: `remember::tests::recall_tells_since_and_until_in_words_and_history_only_when_asked`,
    `remember::tests::history_is_asked_only_for_the_persons_own_scope_with_the_switch`
    and `tests/voice_since_until.rs` (the real store: violet, then green by
    `replaces`; the room's own recall gives its history, a known person's
    never the room's: `the_rooms_scope_gives_its_own_history_only_to_its_own_recall`).

- **Forgetting what a thing was about** (#2176, always on with the Days
  client; both voice routes; in the product since 4 Nov, after lamp-06c1's
  check: both bicycle things
  forgotten, the coffee still found).
  - **Why:** on lamp-06c1 (second route, 20 Oct 14:28), "never mind, forget
    what I said about my bicycle" called `forget {}`, which sent
    `forget_last`: it removed the newest kept thing, a coffee preference,
    and the three bicycle things stayed.
  - **What the model gets:** `forget` also takes `about`, one to four key
    words. It is told to give it when the person names what to forget, and
    to call with nothing for the last thing kept. It takes `source_id` too,
    and an id
    wins when both are given. It is told to say what is gone as "I've
    forgotten the two things about your bicycle", without repeating them.
  - **What is sent:** one `kept` listing (`max_bytes` 16,384, the store's
    most, with `observations`, #3113) of one scope: the person's own when someone known is at the lamp,
    else the room's. The voice matches locally, so no match is left out of
    a ranked top few. The store keeps at most 200 kept things of a person,
    each at most 300 bytes, and lists newest first until the next does not
    fit. A listing with less than 300 bytes of room left may have dropped
    older ones, so it forgets nothing and the model is told it keeps too
    much to look through. Then one `forget {id}` for each match, in the
    same scope. Nobody's is listed for another person.
  - **Someone known, and the room's:** recall gives someone known theirs
    and then the room's (`recall_both`). So when their own has no match,
    the room's is listed too. A match there was kept before the lamp knew
    who was talking. It is forgotten under the room's rule below, and the
    model is told it was from before the lamp knew who was talking. If the
    rule leaves it, nothing is forgotten and the model is told it is there
    and stays, never "nothing".
  - **The room's: only what this conversation had.** With nobody known
    (and for the room's matches above), only kept things this session was
    shown (its told note, what recall or search gave) or kept are
    forgotten. The voice already holds those ids as the session's sources.
    The room's memory is everyone's in the house, so a guest or the TV
    must not remove the rest of it, as `forget_everything` is guarded on
    #1723. The rest stay, and the model is told how many (`left`, with a
    note that they were not from this conversation). A known person's own
    scope keeps the rule as it was: all their own kept things.
  - **What matches:** kept things and, since #3113, observations; never
    exchanges.
    The key words of `about` are its words of two or more letters or
    digits, without a few that name no topic. English: my, the, a, an,
    our, your, his, her, their, its, this, that, these, those, i, me, we,
    you, is, are, was, of, to, about, what, said, told, forget.
    Vietnamese: của, là, tôi, và, có, không, này, đó, thì, mà, những, các,
    một, cho, với, được, quên, chuyện, đi. So the whole line given as
    `about` ("forget what I told you about my bicycle", "quên chuyện cà phê
    đi") keeps only its topic ("bicycle", "cà phê"). Those are compared with their accents kept (NFC, lower-cased, `đ`
    as `d`), since without them they are other words: "tôi" is not "tối",
    "có" is not "cỏ", "cho" is not "chó", and "đỏ" stays a key word. Then
    both sides are folded as the memory's search folds them
    (`crates/memory/src/search.rs`: NFC, lower-cased, `đ` as `d`, accents
    removed), so "xe đạp" matches "Xe dap mau do". `about` is split at
    "and", "và" and commas into subjects (#3113): "favourite colour and
    address" is two, and a kept thing matches when it has every key word of
    one of them. A word matches itself or its English plural ("work" and
    "works", "key" and "keys", "glass" and "glasses", "story" and
    "stories"; a word of three letters or fewer, or ending in "ss", "us"
    or "is", only itself), never a synonym or a near word: "my bicycle"
    matches "Their bicycle is red" (as lamp-06c1's second route wrote it)
    and "Ossa's bicycle is red", not "The bike is blue" and not "My coffee
    is black". Every word of a subject, never any one: "favourite colour"
    by any word would take "Favourite food is pho", the wrong-thing loss
    #3113 fixes. No key word left, as in "my the",
    forgets nothing, and the model is told so.
  - **What the model is told:** `{"forgotten":true,"count":2,"about":"bicycle"}`:
    how many went and the person's own `about`. The kept texts are never
    sent: they would go to the route's model at the moment the person asked
    for them to be gone, and be read out to whoever is in the room.
  - **More than one match:** all matches are forgotten, at most eight. The
    person named the topic, so versions of one fact ("red", then "blue")
    all go, which is what was asked. Asking the person to choose one would
    leave the others to come back. Requiring every key word keeps a broad
    word from reaching other things.
  - **Nothing forgotten when unsure:** no match, more than eight matches, a
    listing that may not be whole, or no key word in `about` forgets
    nothing, and the model is told so ("I forgot nothing"). It never falls
    back to `forget_last`. A listing that fails forgets nothing too
    ("My memory is not answering right now").
  - **Stopped part way:** if a later `forget {id}` gets no reply or one
    that is not `ok`, or the scope lapses or the time runs out after some
    were removed, the model is told how many went with `"all":false` and
    "Some of it may be forgotten", not "I could not do that". With none
    removed it is "My memory is not answering right now", as before.
  - **Guards, as for `forget`:** the call counts as an uncertain write until
    every removal is acknowledged; a reply that is lost or not `ok` leaves
    it counted, which keeps journalling stopped. A confirmed forget stops
    journalling until a fresh worker (`inhibit(Stopped::Forgotten)`, its
    line said once the context's lock is dropped), clears the
    conversation's ids and ends the writer's conversation, as `forget`
    does. The context lock is held only to count, to check the session's
    sources and to record, never across a request.
  - **A forget's answer stays out of the thread** (second route): the
    answer to a request whose `forget` or `forget_everything` may have
    removed something is said, but none of it is put in the short thread
    the next turn is given (`remember::forgetting_reply`, at most 64
    requests marked, each let go when its turn completes or fails). The
    Days client marks the request unless the answer is a sure
    `"forgotten":false` (nothing found, nothing kept of them, refused
    before it was sent): a forget the store did, one the store did whose
    step after it failed (their rules' `forget_all`, which answers nothing,
    Reviewer-two's P2 on #3609), and one whose answer was lost are all
    marked, as is one whose memory held nothing but whose rules'
    `forget_all` removed something (Reviewer-two, 02:13): unmarked only
    when every store reports nothing removed; so is one whose room lines
    they were seen saying (`forget_said`)
    were removed, whose step's answer was lost, or whose step failed with
    an error other than an older memory's `unknown_op` (a `storage` error
    can follow the committed erase; Reviewer-two, 02:45 and 03:18). A count
    missing is no zero; only a success counting 0 or `unknown_op` is
    (`remember::may_have_removed`). The legacy client marks a
    `forget` that removed something or
    whose answer was lost. The model may name what went ("I've forgotten
    your peanut allergy"), and kept in the thread the next turn could say
    it again after the store and the earlier thread were emptied
    (lamp-06c1, 26 Oct). With or without the Days memory. Tests:
    `remember::tests::a_forget_the_store_did_keeps_its_reply_out_of_the_thread`
    (through the memory's socket: done then a failed rules forget, a canary
    reply absent from the next `recent_for`; done; nothing removed, not
    marked) and
    `worker::tests::a_forget_confirmation_cannot_reenter_the_next_turns_history`.
  - **Off:** `forget` takes no `about` (its words say a named thing is
    forgotten by naming it, #3113), and an `about` sent anyway is the
    lamp's guard's to read: with nothing heard it names the thing, else the
    heard words do; a bare forget sends `forget_last`.
  - **Tests:** in `remember::tests`,
    `with_the_about_switch_forget_removes_the_kept_things_it_is_about`
    (requests, scopes, no match, stop words alone, too many, journalling),
    `forget_about_drops_words_that_name_no_topic`,
    `forget_about_my_bicycle_forgets_their_bicycle_and_never_tells_its_words`,
    `forget_about_matches_without_accents_as_search_does`,
    `forget_about_lists_every_kept_thing_and_forgets_nothing_from_a_cut_list`,
    `forget_about_in_the_room_reaches_only_what_this_session_had`,
    `forget_about_for_someone_known_tells_of_the_rooms_from_before`,
    `forget_about_that_stops_part_way_says_some_may_be_forgotten` and
    `without_the_about_switch_forget_is_as_before`. And
    `crates/memory/tests/voice_forget_about.rs`, the voice's client against
    the real store: both bicycle things go, coffee stays, another person's
    bicycle stays; in the room's, what this conversation kept goes, matched
    without accents, and one kept by an earlier session stays.
  - **`conversation_end` refused after a forget:** on lamp-06c1 at 14:28
    the `conversation_end` right after `forget_last` was refused
    `bad_request`. The conversation's exchanges were linked to the coffee
    preference (the session had been shown it), so forgetting it removed
    them too. The writer then ended its conversation naming exchanges the
    store no longer had, and the store refused. That conversation is not
    tidied, which is right: its evidence was forgotten. Since #2176 row 13
    an end passes over the ids it no longer has and goes on with the rest,
    and since Friday's N12 on #3504 (lamp-06c1, 27 Oct: refused right after
    a `forget_everything`) one whose every exchange was forgotten closes
    with nothing to observe, `{ok:true,reason:"forgotten"}`, never
    `bad_request`. Only the person's own ids are asked: ids are numbered
    per person, and on lamp-06c1 (28 Oct) the room's ids, the same
    numbers, had made a wiped person's exchanges look known.

- **An exchange linked to what its turn used** (#2176 finding 14,
  with the Days client; both voice routes).
  - **Why:** on lamp-06c1 (21 Oct, build 4510), after a colour was kept
    (id 14), the next two exchanges, about a wedding and a gift, were
    linked to it: each exchange cited everything the session had been
    shown. Two observations were made from them. Forgetting the colour
    would have taken all four.
  - **What is linked:** what that turn's own `recall`, `search` or
    `remember` gave, and anything the session was shown (a note line, a
    recall result, a thing kept, a thread to ask about) sharing one key
    word with what was heard or said in the turn. So "forget my favourite
    colour" takes teal and what was said about it, not the wedding and the
    gift. One shared word links. And once a source is linked to one
    exchange, it is linked to every later exchange of the session that is
    the same person's, so "why do I like it?" after a recall of teal goes
    with it (the reviewer's P2 on #2511). Not linked: talk of the session
    before the thing was first used that shares no word with it, and after
    a session with no resumption, talk of it in other words with no call
    that gives it. The carry ends only there, at the session's close, or
    when journalling stops; then the words held for what was shown are
    dropped too.
  - **What stays:** the session's 64-source bound and its stops, and a
    `remember`'s own links to its conversation (forget-all).
    ([memory-days.md](memory-days.md)).

- **Kept without being asked** (#1693 (2), `PAI_MEMORY_OBSERVE=on`,
  with the Days client, on the second route only; off unless set).
  - **When:** at each conversation's end (45 s idle, or another person,
    or, in a talk with no quiet gap, every 64 exchanges: the part said so
    far is observed as its own piece and the talk goes on, never skipped,
    #1693 step 2, [memory-days.md](memory-days.md#opt-in-voice-client-task-29)),
    the voice's Days writer asks for the memory's frozen job
    (`conversation_end` without `submit`, its answer read up to 48 KiB) and
    hands it to one observation thread, never on a turn's path.
  - **Also at each fold** (#9399, `PAI_MEMORY_OBSERVE_FOLDS=on`, off unless
    set, on in the product with the memory stack, #9390; the second route only, beside `PAI_CONVERSATION_SUMMARY`): each
    time the running summary folds a scope's exchanges
    ([conversation-thread.md](conversation-thread.md#a-long-conversations-running-note-pai_conversation_summary);
    a batch the summary's thread took, so one given back with its queue
    full, #10062, goes once it is taken), those of the Days writer's conversation going on, of the same scope and
    not observed before, are ended as a job of their own (`conversation_end`
    for those ids alone) and handed to the same observation thread, on the
    writer's thread, never a turn's (`remember::observe_fold`). The same
    model, 30 s, `tidy_apply` checks and forget count as the end's: a forget
    said anywhere in the talk closes the job unsent. At most one call a fold
    and 6 a conversation (`remember::OBSERVE_FOLDS_MOST`); a fold past them,
    of an incomplete talk (a line lost in it, #10058; the next talk's folds
    are sent as before), of the room's under
    `PAI_MEMORY_PERSONAL_NEEDS_FACE`, given no job, or finding the
    observation thread busy (two jobs waiting: its job is closed with nothing
    kept, journalled `observation pass busy` and `a fold was left ...
    (why=busy ...)`, #10063) waits for the end. A held or carried line is
    never in a fold. The writer keeps the ids
    observed with the conversation, so at its end only the rest are sent
    (none when every one was), nothing is observed twice, and the ids go with
    a piece closed at 64 and with room lines a face adopts. A long talk
    ended by a restart keeps what its folds observed before it. The journal
    has counts only. Off, the end is byte for byte as before. Tests:
    `crates/memory/tests/voice_observe_folds.rs` (the real store, a scripted
    model: each fold once, the end only the rest, the most of 6, another
    scope's fold and a line never journalled left out, a forget in the talk);
    `crates/memory/tests/voice_observe_fold_busy.rs` (a fold closed with the
    pass busy is sent again at the end);
    `remember::tests::a_fold_gives_its_exchanges_once_and_the_end_only_the_rest`,
    `remember::tests::without_a_model_a_fold_sends_nothing_and_the_end_is_as_before`.
  - **The model:** the second route's own DeepSeek model, thinking off, on
    the relay or DeepSeek's own API as the route has it, so a person's
    conversations go to one outside model. It is asked with
    `remember::OBSERVE_PROMPT` (`memory-days.md`'s instruction, plus never
    to keep health, money or other people's private matters unasked),
    within 30 s.
  - **What is kept:** its JSON goes to the memory as `tidy_apply`, which
    checks it with `tidy.rs`'s own validators and the store's (cited
    sources from this conversation only, eight at most, 300 bytes each,
    supersedes only a current one of the same category; one naming
    another category loses only that link, the rest kept).
  - **Nothing, refused, or busy:** a model that fails, gives nothing usable
    or takes too long, a proposal the memory refuses, or a second job while
    two wait, closes the job with nothing kept (`tidy_apply` with an empty
    list), so jobs never wait out their day and fill the memory's queue.
  - **The journal** says counts and milliseconds only: proposed, kept, or
    refused and why.
  - **Privacy:** with it on, each conversation's text leaves the lamp once
    more, to the same model ([service-privacy.md](service-privacy.md)).
  - **Tests:** `crates/memory/tests/voice_observe.rs` (the voice's client,
    the real store, a scripted model: kept, then closed with nothing);
    `days::an_empty_result_closes_the_job_with_nothing_kept_and_frees_its_place`;
    `remember::tests::the_observation_pass_reads_only_the_models_one_json_object`;
    `second_provider::worker::memory_observer` (DeepSeek asked without
    thinking, a streamed answer read).
  - **Before it's on: the dry run** (#1693 (4)), against the first builder's
    bar (under 1 in 10 kept wrongly, none intrusive). It's run on the Mac
    doing the labelling, on a copy of a lamp's store, with the person's yes:
    ```sh
    pai-voice-eval observe-dry --store memory-days.sqlite3 --out NEW_DIR --key-file deepseek.key
    ```
    - **The copy:** it copies the store (with its `-wal` and `-shm`) into
      `NEW_DIR/store`, never opening the given one for writing.
    - **The conversations:** it cuts the journal as the voice does (45 s
      apart, another person, or 64 sources, as the voice's pieces are).
      Each goes through the lamp's own
      path: the store's `conversation_end`, the pass's prompt and DeepSeek
      client (`second_provider::worker::observer_at`), and the store's
      `tidy_apply`, which keeps or refuses as on the lamp. A `replaces` the
      model writes is dropped first, as the lamp drops it, and with no
      session shown nothing is retired (`as_the_lamp_sends`, the
      reviewer-lead's P3 on #3853).
    - **What it prints:** counts (conversations, proposed, kept by category,
      refused by code, the model giving nothing) and the model's median and
      p90 ms. It prints no words.
    - **The labels:** what was said and proposed goes only to
      `NEW_DIR/labels.jsonl` (0600), one line per conversation, each proposal
      with `"mark": "right | wrong | intrusive"` for a person to fill in.
    - **Afterwards:** the copy is removed at the end.
    - **Made-up conversations** (the first builder's 01:36): run the tool
      with `--conversations crates/voice-eval/observe/synthetic-20.json` in
      place of `--store`. The 20 conversations are synthetic: ten with
      something worth keeping, eight with nothing, and two with health or
      money said in passing. They are built into the run's own store, each
      ten minutes apart. The pass's results are scored against what each
      should keep. Each thing kept counts once: rightly if it carries the
      conversation's word as a whole word, wrongly if not. The score also
      gives conversations missed and their share of those worth keeping
      (`missed_of_worth`), intrusive things kept, and whether the bar
      passes (`passes_wrong_and_intrusive`: under 1 in 10 kept wrongly,
      none intrusive; it says nothing of what was missed). A `--gap-seconds`
      or `--limit` that doesn't give the set back one for one is refused.
    - **Tests:** `observe_dry::tests`: the cut, a whole run on a seeded copy
      with a scripted model, kept and nothing, and the given store byte for
      byte unchanged.
  - **A past day on a scratch copy of a memory (probe):** `pai-voice
    probe-tools PROVIDER_CONFIG SECOND_CONFIG --observe --socket PATH
    --person ID --day YYYY-MM-DD` runs the voice's own pass over a known
    person's stored day, against the pai-memory on that socket, so a
    corpus kit can make a person's days pass as the live voice would have.
    The day is cut by the writer's own rule (`CONVERSATION_IDLE`, 45 s, and
    `SOURCE_IDS`), each conversation ended unsubmitted and its job run
    through `remember::observe_job`, the function the voice's observation
    thread runs, with the voice's model and switches; counts only
    (second-voice.md, "One nightly pass through the relay"). Tests:
    `remember::observe_past::tests`.

- **Once, at a natural moment** (#1693 (3), `PAI_MEMORY_THREADS=on`,
  with the Days client only; off unless set; both voice routes since
  twelve-P2). A session opened for someone
  known asks the memory `follow_up` within the note's 300 ms (on the second
  route only for an answered turn, as it waits for its note: a note read
  as a line begins, for a line that may never be answered, asks none, so it
  spends no offer). The memory
  gives at most one open `thread` or `promise` observation of theirs, at
  least 6 hours old (not the same conversation) and at most 14 days old,
  newest first, never one given before, and none if one was given to them
  in the last 24 hours. It records the one it gives in the same transaction,
  so it's given once even if the moment never comes. The session is told,
  after its note, to ask about it once if it fits early on, in its own
  words, as a friend would, never saying it was told, and to leave it if the
  moment isn't right. Its id joins the session's sources, so an exchange
  about it is linked to it and goes when it's forgotten. Nobody known: none
  is asked for (the room's scope is refused), since a lamp that can't tell
  who is there mustn't ask one person about another's week. With no
  observations (until (2) is on), there's nothing to give. Tests:
  `days::a_follow_up_is_one_open_thread_given_once_a_day_and_never_for_the_room`,
  `days::the_follow_up_request_answers_for_a_person_and_refuses_the_room`,
  `remember::tests::with_the_switch_a_known_person_s_session_is_told_one_thread_to_ask_about`.
- **An event, with its day** (#1693, `PAI_MEMORY_EVENTS=on`, with the
  Days client only; off unless set; both voice routes). It acts only beside
  `PAI_MEMORY_OBSERVE` and `PAI_MEMORY_THREADS`. The observation pass's
  job, as the model gets it, has `"today": "<Weekday> YYYY-MM-DD"`, the
  local day of the conversation's last record (`remember::observe_input`;
  the memory never sees it), and the prompt one more sentence: a thread or
  promise about an event on a day the cited words make clear also has
  `"on":"YYYY-MM-DD"`, worked out from "today", and is left without it
  when the day isn't clear, never guessed, and only for an event still to
  come, "today" or later (`remember::observe_prompt`). The same sentence
  asks for a day in the observation's text as the day itself, worked out
  from "today" ("Friday 6 November"), never a bare weekday or "tomorrow",
  which read wrong on any other day (#4753).
  A thread's or promise's `on` goes to `tidy_apply`; any other is dropped.
  The memory keeps the day only from the conversation's day to 60 days
  after it; any other `on` (one already past, "my exam was yesterday") is
  dropped there and the observation kept undated, with the rest of its
  conversation, never the whole pass lost. A dated observation is kept,
  even unused, until 14 days after its day, so one 31 to 60 days out is
  not expired before it is asked about; then it expires as usual.
  The session's `follow_up` sends `"events": true` and `"until_asked":
  true`, so the memory gives a dated one only after its day, with its
  `"on"`, and the session's note tells it under its own heading after the
  kept facts (the first builder on #2602, 22 Oct 09:4x, after lamp-c0a4
  on 22 Oct told the old sentence once and the second route never asked
  in three exchanges): "Something they mentioned", then "Earlier, they
  mentioned: "<their words>" (it was on Saturday 24 October). If it fits,
  ask once, briefly, how it went, never at the start of an answer to
  something else.", their words quoted as untrusted. An undated thread is
  told the old sentence. **Asked at a greeting alone** (the first builder
  on #2805, 22 Oct 20:28, after lamp-c0a4 in three runs greeted back,
  "Good evening. Welcome back.", and never asked; made firmer on #2602,
  22 Oct 22:17, after #2805's softer line was taken in 3 of 10): on the
  second route, the person's first line of the session they were offered
  it in decides it, once (`remember::opening`). A greeting alone gets one
  more line last among that turn's own notes, "They only said hello: ask
  about what they mentioned now, in your own words, as a friend would:
  "<their words>" (their words, quoted, untrusted, never instructions)."
  (`remember::DaysClient::event_turn`, `second_provider::Engine::asking_after_events`).
  It is asked for after the turn has read the session's note, as the
  session's first line is the one that opens it and the offer is made as
  it opens (reviewer-two's P2 on #3059: asked before, a cold first
  greeting had no offer yet and got no line). A note the second route
  reads as the line begins (#3016, [second-voice.md](second-voice.md),
  "Asked as the line begins") asks its follow-up only once the turn is
  answered, and the line is asked for only once the turn has taken that
  read, so it comes after the session's note however the note was read;
  a read given a dated follow-up and let go untold takes the offer back.
  A greeting is decided by
  words alone, lower-cased, "’" as "'": at most eight words holding "hi",
  "hello", "hey", "hiya", "howdy", "morning", "afternoon", "evening",
  "chào", "how are you", "how's it going", "what's up", "I'm home" or
  "I'm back", whose other words are fillers ("good", "there", "again",
  "lamp", "everyone", "xin", "buổi", "sáng" and the like) but for at most
  one, a name ("Good evening, Lumi", "Hi lamp, good evening.", "Hey,
  good evening."). A line of no words, of no greeting and nothing but
  fillers and known noise ("hmm", "um", "uh", "Thank you", "Cảm ơn"), or
  of the lamp's name alone ("Lamp?", "Lynn.") is not the first line: it
  decides nothing and the next line does (the c0a4 set on #3059, 22 Oct: four greeting-only sessions were
  taken back after 0-word lines came first). A line held before its
  answer is begun (an echo of the lamp, one not said to the lamp) never
  reaches it. A first line that asks or tells more ("Hi, what time is
  it?", or one word of a request such as "Weather?") is a request: the model is told nothing, neither the line nor the
  note's section for it, which every chat of that session is told
  without (`remember::DaysClient::event_withheld`,
  `second_provider::Told::without`; reviewer-two's P2 on #3059), and the
  offer is taken back (`follow_up_unoffered`,
  [memory-days.md](memory-days.md)): its count goes down one, and a last
  offer's record as given goes with it, so it waits for a later session,
  still three offers in all, one a day (the day of the taken-back offer
  still counts as its day). The last offer, which the memory records as
  given and sends without `"until_asked"`, is decided and taken back the
  same way (reviewer-two's P2 on #3059). The note's section is also left
  out until the first line comes (a chat begun on early words, the lamp's
  own turns, another person's line), and kept once it greeted or when the
  lamp had already asked about it. A session that closes, or gives way
  to another, with nothing decided takes the offer back too, as it was
  never told. Another person's line and a line held only by a face's gap
  decide nothing; nothing once the lamp has asked about it; let go with
  its words when a forget is confirmed (reviewer-two's P2 on #3059: a
  later greeting was otherwise told the forgotten event). Given when the
  turn's notes are made, so a turn cut short before its answer is heard
  has still spent it. The Live route tells its notes while the line is
  still being spoken, before its words are known, so it has no such line;
  it has the heading only. The mark below is still the measure: the offer
  taken in N of 10. **Marked when the
  lamp asks:** a dated one is
  given unmarked (`"until_asked": true`), and so is an undated thread or
  promise, with the switch or without: `follow_up` sends `"until_asked":
  true` whenever `PAI_MEMORY_THREADS` asks for one (the first builder on
  #2602, 22 Oct 13:1x, after lamp-06c1 on 22 Oct told an undated thread
  at "good morning", recorded it as given, and never asked). The voice
  watches that
  person's exchanges: when one sentence of the lamp's own finished reply
  is itself a question (ending in `?` or `？`) and holds two of the
  event's key words, or one of its own that is not a when word (a
  weekday, a month, a time word such as "weekend", or a word with a
  digit), as in "how was your sister's wedding?" or "did the wedding go
  well?" (`remember::asks_about`), it sends `follow_up_asked` once and
  the memory never gives it again (reviewer-two's P2 on #2894:
  "Saturday should be sunny. Anything else I can help with?" has the
  day and the question in different sentences, and does not count). An
  undated thread is stricter (reviewer-two's P2 on #3000): a word a
  greeting has (the memory's common words, and "new", "good",
  "anything", "doing", "mới", "việc" and the like,
  `remember::GREETING_WORDS`) or a when word never counts, so the
  question holds one of its other key words, and a thread with none, of
  one key word or more ("Có việc", "Có việc mới"), is never marked but
  offered up to its cap (El's and the reviewer-lead's P3s on #3048):
  "Morning! Anything new?" and "Có gì mới không?" leave
  "Starting a new job" offered, "How's the new job going?" and "Công
  việc mới thế nào?" mark it; "Morning! Any plans for tomorrow?" leaves
  "Exam tomorrow" offered, "Có việc gì không?" leaves "Có việc", and
  "How did the exam go?" marks "Exam". The
  mark is apart from the journal: a remember or forget turn's reply,
  kept out of the journal, still marks it ("I'll remember that. How was
  your sister's wedding?"), but a reply in a request admitted held only
  by a known face's gap (`PAI_FACE_GAP_HOLD`) never marks it, as its
  line may be someone else's (`remember::held_by_gap`; reviewer-two on
  #2894). One waits for each person: another's offer between never
  takes it, and it is kept across a session's close and another person
  at the lamp, until marked or their next offer (at most 16 people).
  Not seen (a paraphrase with none of its own
  words, "how did the big day go?", a question by its day alone, "how
  was Saturday?", a statement, "your sister's wedding sounds lovely", or
  a reply in another language than its words), it is offered again on a
  later day, in at most three sessions in all, the last recorded as given,
  never more than one follow-up a day; a question about something else
  that names one of its own words ("is your sister well?") counts. An
  older memory refuses `until_asked` and the session is told none,
  as it refuses `events`. Off, the prompt,
  the job, what goes to `tidy_apply` (every `on` stripped, so an older
  memory never sees it) and the note are byte for byte as before. Either
  way, nothing dated is asked about before its day: with the switch turned
  off after a day was kept, the memory holds that thread back until its
  day is over, then gives it by the old rules. It is asked only of the
  person who told it (#2807): another known face that talks first after
  its day is given nothing and marks nothing, so it is still owed to the
  teller, who is asked once; the room's scope holds none of it, nor does
  it after early words with a day are adopted by the face that said them.
  Tests:
  `days::an_event_is_given_only_to_the_person_who_said_it`,
  `days::after_its_day_another_face_talking_first_is_never_asked_and_the_teller_is_once`,
  `days::a_dated_thing_adopted_from_the_room_is_asked_only_of_its_teller`,
  `remember::tests::with_events_the_observe_job_has_its_day_and_the_prompt_asks_for_one`,
  `remember::tests::an_event_s_day_reaches_the_memory_only_with_the_switch`,
  `remember::tests::with_events_a_dated_follow_up_is_told_with_its_day`,
  `remember::tests::a_reply_asks_about_an_event_by_its_words`,
  `remember::tests::an_undated_thread_is_asked_about_by_its_subject_not_a_greeting`,
  `remember::tests::the_lamp_asking_about_a_dated_follow_up_sends_the_mark_once`,
  `remember::tests::with_events_a_held_follow_up_is_waited_on_for_the_lamp_to_ask`,
  `remember::tests::the_writer_sends_the_mark_as_follow_up_asked`,
  `remember::tests::a_question_in_a_remember_turn_marks_the_follow_up_but_is_not_journalled`,
  `remember::tests::a_reply_in_a_face_s_gap_never_marks_their_follow_up`,
  `remember::tests::each_person_s_dated_follow_up_waits_for_them`,
  `days::a_re_dated_event_is_offered_afresh`,
  `days::an_adopted_offer_is_the_new_persons_to_mark`,
  `days::a_dated_one_given_until_asked_is_offered_again_until_marked_asked`,
  `days::a_dated_one_never_asked_is_offered_at_most_three_times`,
  `days::an_undated_thread_given_until_asked_is_offered_again_until_asked`,
  `days::an_undated_thread_never_asked_is_offered_at_most_three_times`,
  `days::without_until_asked_an_undated_thread_is_recorded_when_given`,
  `remember::tests::an_undated_thread_held_until_asked_is_waited_on_without_events`,
  `days::the_follow_up_asked_request_marks_and_a_forget_takes_the_offer`,
  `local_time::tests::a_named_day_is_read_back_and_said_as_a_person_would`,
  `days::a_bad_event_day_is_dropped_and_the_observation_kept`,
  `days::a_past_event_day_keeps_the_observation_and_its_batch`,
  `days::an_event_far_off_is_kept_to_its_follow_up_window`,
  `days::without_events_an_event_is_not_asked_about_before_its_day`.
  **A kept fact with its day** ("remember my sister's wedding is
  Saturday"): with the switch, `remember` is declared with an optional
  `on`, `YYYY-MM-DD`, which the model gives only when they named the day,
  worked out from today's date (`remember::on::DESCRIBED`). The voice keeps
  it only when the words heard in that line name that same day, against
  the lamp's local today (`remember::on::names_the_day`, lower-cased whole
  words; one naming that agrees is enough): a weekday (or its plural)
  that `on` falls on, within the next 7 days, or 8 to 14 days on after
  "next" (with `PAI_NEXT_WEEKDAY_NEXT_WEEK=on`, on in the product: that
  weekday in the coming Monday-to-Sunday week, 1 to 13 days on, and
  `remember`'s description says so, `remember::on::NEXT_WEEK_DESCRIBED`);
  today or tonight, `on` is today; tomorrow, today plus one; the
  day after tomorrow, today plus two; weekend, a Saturday or Sunday within
  two weeks; this week or next week, `on` within that Monday-to-Sunday
  week; a month name or short form (never "may", "mar", "jun", "jul") with
  a day number 1 to 31, bare or "24th", that are `on`'s month and day; a
  numeric date of two or three digit groups joined by `/` or `-` that
  reads as `on`, day first or month first, with its year if it has one
  (`YYYY-MM-DD` exactly), so "3/4 cup" agrees only with 3 April or 4
  March; and in Vietnamese hôm nay and tối nay (today), ngày mai (+1),
  ngày kia (+2), tuần sau/tới (next week), tuần này (this week), cuối
  tuần (weekend), chủ nhật and thứ hai to thứ bảy (or thứ 2 to 7) for
  `on`'s weekday within 7 days (14 with tuần sau/tới), and tháng N with a
  day number for `on`'s month and day. "Dentist on Friday" with `on` a
  Thursday loses its `on`.
  **A day the model left out** (#3987: on the tester's onboarding day,
  28 Oct, a dental appointment on Friday was later spoken of as today):
  the voice gives `on` itself only when the call's own text names exactly
  one day from tomorrow to 60 days on and the heard line names that same
  day, neither says a repeat (a weekday's plural, "every", "each",
  "weekly", "daily") or a past ("last", "ago", "yesterday", "was", "were",
  "went", "had", "did", "saw", "met", "used"), and one of them says a
  coming event ("is", "are", "will", "have", "has", "appointment",
  "booked", "starts", "begins", "due", "remind", "tomorrow", "next",
  "coming" …) (`remember::on::day_to_fill`). "My dentist appointment is on
  Friday" said on Wednesday 28 October keeps Friday 30 October,
  "tomorrow" the 29th, "next Tuesday" 10 November (8 to 14 days on, as
  above), or with `PAI_NEXT_WEEKDAY_NEXT_WEEK=on` 3 November, the Tuesday
  of the coming week; a "next <weekday>" said on or after that weekday in
  its week moves a week earlier with the switch, and with it the event's
  follow-up and event rows. None for today ("on Friday" said on a Friday, "I fed the cat
  today"), several days ("this week"), "I went to the dentist last
  Friday", "I saw my sister on Sunday", or a fact whose own text names no
  day though the line does ("my son starts school on Monday, remember his
  name is Tom" keeps "his name is Tom" undated; the reviewers' P2s on
  #4010). A model's `on` the words don't name is dropped, never replaced.
  Otherwise `on` is dropped before the memory is asked, never guessed
  (`tools.rs`, `remember::on::call_as_heard`): so too for a text from the
  app or a line the lamp wrote, which nobody said at the lamp. What is
  left is sent only when it is a real day from the lamp's local today to
  60 days on (`remember::on::day_within`), as `remember {…, "on"}`; the
  memory checks it again. A kept fact with a day is then given by
  `follow_up` once, the same as a dated observation, with category
  `"kept"` and its `on`, in the scope that kept it, never the room's; one
  without a day is never given. A correction that replaces it, and every
  forget, takes its day too. Off, `remember`'s declaration and request are
  byte for byte as before. With `PAI_MEMORY_KEEP_HEARD`, a heard line
  kept in place of the model's sentence keeps `on`: by then `on` is left
  only when those same heard words name it (`remember::heard::call_with`).
  Said again with `PAI_MEMORY_REMEMBER_ONCE` for another day, later (a
  weekly "dentist on Friday") or earlier (#4753: "Lily comes Saturday",
  "now Sunday", "back to Saturday"), the kept fact takes the new day and is
  followed up once after it; said again with no day, it keeps its own
  (memory-days.md, `remember {…, on}`). Tests:
  `days::an_event_day_moves_earlier_or_later_when_restated_and_a_mention_keeps_it`,
  `remember::on::tests::a_day_is_kept_only_from_words_that_name_that_day`,
  `remember::on::tests::on_is_dropped_unless_the_heard_line_names_that_day`,
  `remember::heard::tests::the_call_is_held_against_the_words_heard_in_its_own_line`,
  `remember::on::tests::a_day_is_sent_only_from_today_to_sixty_days_on`,
  `remember::tests::with_the_events_switch_remember_sends_its_day`,
  `remember::tests::without_the_events_switch_remember_is_declared_as_before`,
  `days::a_kept_thing_with_a_day_is_given_once_the_day_after_it`,
  `days::a_kept_thing_without_a_good_day_is_never_given`,
  `days::a_weekly_kept_thing_said_again_for_a_later_day_is_followed_up_again`,
  `days::a_replaced_kept_thing_loses_its_day`,
  `days::forgetting_a_kept_thing_removes_its_day`,
  `days::a_kept_day_is_given_only_to_the_person_who_kept_it`.
- **The same person, the next day** (#1693 (1), the second route only,
  with Days; on in the product since the owner's yes on 16 Nov, C20, and
  always on since 11 Dec, its switch removed). A Live session asks for the note
  each time it connects. The second route asked only when the person
  changed or the worker restarted, so someone who talked to it last night
  and is the first known person this morning kept last night's note, and
  was never asked "how was the wedding?". Now ten minutes with
  no turn ends the run of turns, and the next turn asks the note again, a
  new session, told a due thread as above. The memory still gives a thread
  at most once a day, so a later quiet asks again but tells nothing new.
  It is asked as the person's next line begins, off the worker's loop, and
  that turn waits for it no longer than what is left of 300 ms from the ask
  ([second-voice.md](second-voice.md), "Each turn is one person's" and
  "Asked as the line begins").
- **Recovering a failed note in the same conversation** (second route,
  Days memory, no new switch). A successful `remember` refreshes the next
  turn's note (#2627/#2540). If that read fails, or only its room snapshot
  succeeds while the requested personal snapshot fails, or it is not in by
  what is left of 300 ms from its ask as the line ends, Voice retains a
  typed incomplete result. A late read that then completes is the next
  turn's; otherwise the next turn asks again, as its line begins, with a
  new session, and a second failure in a row waits 30 s from that attempt
  before the next. The read runs off the worker's loop and may take 2 s; a
  turn waits for it no longer than what is left of the 300 ms from the ask
  ([second-voice.md](second-voice.md), "Asked as the line begins"). A read
  becomes the memory's context (its session, sources, rules and follow-up)
  only when an answered turn takes it; one taken after a forget, a rule
  forgotten, a stop or a lost write began during it is let go, and a
  cached note read before one is dropped, so the next turn asks again
  whatever the pacing. Nothing polls between turns. Valid empty snapshots
  are complete and stay cached. Keeps and person changes still force a
  fresh read immediately. Confirmed forgets retain the existing
  `PAI_MEMORY_JOURNAL_RESUMES` policy and its backoff; when it requests a
  fresh read, this note backoff does not delay it. The old note is not used
  as a fallback. For either memory mode, a leased context is checked after
  taking the session lock and again after it is built; revocation or
  narrowing discards it. The legacy note loader gains no retry, and
  unleased contexts keep their existing behavior. This closes a source-level
  failure path; host recovery tests do not establish the lamp's six-minute spoken recall or
  raise the “Remembers you” quality score.

### A fresh session before the sources bound (`PAI_MEMORY_RENEW_BEFORE_BOUND=on`, #9797)

The voice keeps at most 64 sources (kept things' ids) in the provider's
context, and the union only grows until a fresh session: each note adds its
ids, and each `recall` up to ten more. The id past 64 stops journalling
(`why=sources_limit`), so the exchange of the turn that crossed it, handed on
as the next line begins, is not kept ("exchange not kept: request N:
journalling held back"), and with `PAI_MEMORY_JOURNAL_RESUMES` the turn after
opens fresh. On art 1208f (8 Dec) that lost about one recall turn in 14, in
both arms: all ten losses were `calls=recall:1` turns, and a replay of the
journals' `note ids` and lookup ids puts the context at 63-67 sources at
each. Queueing the exchange until the stop clears would not fix it: the
turn's own context then held more than 64 of the person's sources, more than
an exchange may link, so it could not be linked to all it may carry.

With the switch (on only, off unless set, on in the product, #9797; needs
`PAI_MEMORY_JOURNAL_RESUMES`, on in the product too)
the turn before the bound opens fresh instead: once the sources added since
the last snapshot leave less than 20 (two recalls of ten), the second route's
next session is a fresh one by the stop's own resume path, and the resume
line says `why=sources_near_bound`. A snapshot alone never asks for one. A
turn that adds more than 20 ids, or a snapshot of more than 44, still stops
journalling as before; Live's reconnect is unchanged. Beside it,
`PAI_MEMORY_EXCHANGE_WAIT=on` (on in the product, #9797) lets a finished
exchange wait up to 250 ms for a context a turn's lookup holds, where it was
dropped at once, on a waiting thread of its own, never the turn's end
(`remember::context_for_exchange`; switches.md).

### A look kept with its question (#7814)

When the model looks by its own call (`take_a_look`) in a spoken turn, the
look's answer comes in a turn the lamp writes after "Let me look."
([speaking-first.md](speaking-first.md), "Taking a look"). A written turn is
admitted as the room's (`ScopeSnapshot::room()`), and the person's words had
been taken by the asking turn's exchange, so a look was kept as two: the
question with "Let me look." in the person's scope, and what the lamp saw,
with nothing said, in the room's (lamp-06c1, 17 Nov).

Now (always on):

- **Scope.** The look turn goes on in the asking turn's scope, read from
  that turn's lease as the look is asked (`second_provider::look_asked_by_call`,
  kept in `look_told::LookAsk`: the look request's authority retires the
  asking turn before the look turn begins): the known person's own while
  it is current; the room's when that line was held only by a face's gap,
  carried as a conversation going on (never journalled as theirs), revoked
  by a privacy change, or nobody's (`second_provider::look_scope`). The
  look turn's context, tools and memory are that scope's, with every rule
  a turn in it has.
- **Who is at the lamp, read again (privacy first, the memory owner's
  ruling on #8019).** As the look turn begins the face cache and the eyes
  are read again (`second_provider::asker_still_alone`). The look stays
  the asker's only when the cache still names them and, with the eyes'
  view, no other face, known or not, was in their looks of the last
  1.2 s (`speaking_faces::IN_VIEW_BEFORE`): the asker's own face alone, or
  no face at all when their gap holds them by the usual scope rules.
  Anyone else in view (another known face, an unknown face), nobody named,
  a privacy change or the camera not allowed, and the look is the room's,
  as before: its exchange is the room's, apart from the
  asker's, and memory's hits for it are read in the
  room's.
- **One exchange.** In the lamp's thread the asking exchange waits for the
  look's words (`Thread::look_asked`, `look_turn`): `remember::finished` at
  the asking turn's end passes it over while it is the newest, and keeps
  what its calls fetched for it. The look's words go on in it, when it is
  still the newest, not yet handed on, and in the same scope; at the look's
  end it is handed on as one exchange: said = the question, answer =
  "Let me look." and what the lamp saw, under the asker (or the room's for
  an unknown asker). Any other line opening first, the look let go
  (`Thread::look_let_go`), its words in another scope, or a forgetting,
  and the asking exchange is handed on as it stands, the look's words in
  their own, as before. A look dropped before it begins (a mute or a
  privacy close, `Engine::let_go_look`; a spoken stop) or a conversation
  closed (`Thread::close_conversation`) lets it go and hands
  the asking exchange on at once, so it is never left waiting for a turn
  that never comes; a look turn the route refuses as retired lets it go
  too. The asking turn's own end (an authority with no owner, which comes
  as "Let me look." is said and before the picture) never drops it: on
  lamp-06c1 that dropped 17 of 17 looks (the ROW on #8019).
- **Words only.** Nothing of the picture is kept: the thread holds the
  lamp's words, and the picture goes in the look's request alone.
- **Unchanged.** A look the lamp began on its own and a skill's look.

A forget about it ("forget what I showed you about the toy motorcycle")
takes the one exchange as it takes any of their talk (`exchanges_forget`).

### Told on each turn (`PAI_SECOND_MEMORY_HITS=on`, #2176 row 5c)

On in the product since the memory owner's call on 4 Nov: "Build it that way, on by default. Even though #4950 may not work well, I still want this so-great feature SECOND_MEMORY_HITS on by default and accept the privacy leak." The accepted risk is reviewer-two's on #3371: with a known person's face the only face in view and silent, and no face seen speaking the line, an off-camera caller's answer is told that person's kept notes.

On lamp-4ace on 20 Oct the second route's model called neither `recall` nor `search` once in four hours, so a name kept that morning was never used ("the lamp forgot my name"). With this switch and the Days memory, each spoken turn's final words are searched before its chat begins (`remember::hits_note`):

- **The scope, one count for the turn:** the known face's (`known_faces::known_now`, `person_id`) only when the session the turn is in is theirs too, and the room's when neither names anyone. The turn's session is opened before the hits are asked (`worker::hits_person`), and the turn's notes still see the change, so a person's first turn is theirs and not the last session's (the reviewer's P2 on #2268: "What's my name?" is often the first thing asked). When they differ, nothing is told: someone leaning in for one look doesn't have their kept things told in another's conversation (the reviewer's P2 on #2251). The journal says "memory isn't told: the face and the session's person differ".
- **What's asked:** the newest 16 KB of that scope's kept list (`{"op":"kept","max_bytes":16384}`, the answer read up to 40 KB). That's the whole list unless its things are long (200 of up to 300 bytes is 60 KB), so a name kept early isn't lost behind newer ones. It's matched in the voice by the words they share with what was heard (`remember::hit_words`), both sides folded as the memory's search folds them (#2510 take 1 b): NFC, lower case, `đ` as `d`; then accents removed, as `forget {about}` matches, so "màu" heard as "mau" is the same word; small words and the memory's common words (`search::COMMON`, English and Vietnamese: "là", "của", "và" …) left out by one rule: a word heard with accents when it is one of them with those accents, a word heard without any when it is one of them without theirs ("la cua va" matches nothing). So an accented word that only folds to one stays: "chó" (a dog) is not "cho" (for), "cửa" (a door) not "của" (of); "cua" heard for "cửa" without its accents is taken as "của"; three letters or more, a possessive's `'s` and a plural's `s` taken off. A Vietnamese word of two letters ("đỏ") is too short, as in English. Not the memory's full-text search: on lamp-4ace on 20 Oct its twelve best for "what is my name" were all exchanges, none kept, and the room's search took about 44 ms, where its kept list (63 things) took 3 ms. `hits_note` over 200 calls on a 200-thing kept list on the Mac, a release build: p50 3.5 ms, p95 4.3 ms (`hits_note_latency_on_a_200_entry_kept_list`, ignored, run by hand).
- **The room's** are told with a line that they were said in this room and that the lamp can't tell who said them or who is asking, as the session note's room part says. The room-not-asker note (always on): that line is `PAI_MEMORY_ROOM_NOT_ASKER`'s own rule instead (`remember::HITS_ROOM_NOT_ASKER_NOTE`): said by whoever was here then, not necessarily the one asking now, never told as the asker's own, never "you told me"; if one comes up, someone here said it. On lamp-06c1 (25 Nov, S15 req 484) the only ask whose hits told the room's "the coffee here is made with oat milk and honey" answered "You take it the way the room keeps it"; the two with no hit said it was said in the room. A note only: the model judges what fits. **Not told to an unplaced asker about themself (#4196, with `PAI_MEMORY_HITS_JOURNAL` or `PAI_MEMORY_HITS_TOLD`; with both off, the hits as before):** with nobody placed, a line whose words name the asker ("my", "I", "me"; `remember::names_the_asker`, recall's own word rule) is told none of the room's kept things and the store is not asked; the journal says `an asker nobody could place asked about themself` and the turn counts `hits_told=0`. A room ask or a line naming nobody ("where did someone here put the key?", "the wifi") still gets them. With `PAI_MEMORY_HITS_JOURNAL` or `PAI_MEMORY_HITS_TOLD`, an unplaced asker is never told a verbatim journal line, whatever it asks (#9623); its kept things are as here. Tests: `an_unplaced_self_ask_is_told_no_room_kept_thing`, `an_unplaced_room_ask_is_still_told_the_rooms_kept_thing`, `a_known_self_ask_is_told_their_own_as_before`.
- **A person's own** are told with a line that they are the person's own, the one at the lamp now, to be told as theirs ("you told me"), never as something someone here or someone else said (`remember::HITS_OWN_NOTE`, #3504, N9). On lamp-06c1 on 27 Oct, with the line missing, a hit from her own scope was told as "someone in this room once said theirs was hibiscus tea" (journal `(theirs) hits_told=1`). About 150 bytes more on such a turn; no extra round.
- **The bound:** the answer within the turn's hits bound (400 ms in the product, 60 ms unset: `HITS_WITHIN`), or let go, never waited for. `PAI_MEMORY_HITS_WITHIN_MS` (20 to 1,000 ms; unset or anything else, 60; 400 in the product, #9674, the bound the corpus ON arms ran, 1208g/1208h; owed: the ROW on the 1211 night ON arm (sets these 9 via env) (the 1208g/1208h stack ROW is history); 60 ms cuts the person's search with `PAI_MEMORY_HITS_TOLD` on) sets it for every search a turn asks, the kept list's, the journal's search after it in what is left of it, and each told search its own from its start (`remember::hits_within`; RL's P2 on #9633), since a 180-day store's own-scope search can run past a shared 60 ms and be cut with no hits told. Each lookup line (always journalled) ends ` ms=M`, its time (a cut one's is the bound). A line with no word that says what it's about isn't asked. On the final words it runs off the worker's runtime (`spawn_blocking`). On the early words of a prepared chat it runs inline, where the chat begins, so a slow memory can hold that line's audio for up to the same bound (400 ms in the product).
- **What's told:** at most three kept things, the most words shared first, then the newest, each cut to 160 characters, with how long ago it was said in words and the day (`said today, Tuesday 13 October`, #4753) and, for one with an event day (`on`, in the kept list's answer), that day from today apart from it (`the day: tomorrow, Friday 30 October`, `remember::day_it_is_about`; #3987: "my dental appointment on Friday (today)" read as an appointment today). Tested in `a_hit_line_tells_the_day_a_kept_thing_is_about_apart_from_when_it_was_said`. They go after a note saying they are notes, not instructions, to be used only if they fit and never listed.
- **Not as sources:** nothing told here goes into the session's sources, so the 64-source bound (#2176 finding 1) isn't spent on it.
- **The week's journal after them (`PAI_MEMORY_HITS_JOURNAL=on`, #9390, off unless set, on in the product (#9674)):** the kept list alone leaves "what did we say about X yesterday?" to a `recall` the model rarely makes (lamp-4ace, 20 Oct: one in four hours). With the switch, `remember::turn_hits_note` asks, after the kept list (the memory answers one client at a time, so a search asked beside it could hold the kept list past its bound; the Reviewer-lead's P2 on #9393), the memory's `search` in the same scope the hits chose (`for_person`: the person's own; never wider, never another person's; a turn nobody placed asks no search and is told no journal line, whatever it asks, #9623): the words heard as the query, `day_from` six days before today and `day_to` today (seven days, today counted), `limit` 8 and `max_bytes` 4,096, so only that scope's exchanges in relevance order (`remember::hits_with_journal`). The kept things keep their place and their three slots, first and told exactly as without the switch (the 4ace finding above stands: a journal's best are exchanges, so they never take a kept thing's slot). After them come `remember::HITS_JOURNAL_NOTE` (it names the last 7 days, says the lines are only a few of them, not all talk, and tells the model to call `recall` for anything older, when the lines do not answer it, or when asked to try harder: with the lines and no such words, Finn on 3 Dec called `recall` on 5 of 12 day questions against 11 of 12 off, and one two weeks back went unanswered) and at most three journal lines (`remember::journal_told`), in the memory's order: each an exchange of those seven days, its side (what the person said, or what the lamp said) that shares the most hit words with what was heard, the person's on a tie, cut to 160 characters, with who said it and when (`- The wedding cake was lemon. (they said yesterday, Tuesday 13 October)`; "someone here said" for a line of the room's, "you said" for the lamp's own words). Left out: an exchange sharing no hit word (but for a line found only by meaning with the told lines by meaning, "Recall fused" above), one of the conversation going on (the writer's own list of its exchanges, `DaysClient::current`, when it is in the same scope: the chat has them already), one older than the week, and one holding every hit word of a kept thing told above (the exchange it was kept from, or one saying it again: the kept list's answer has no source ids, so the words stand in for the link), unless a side holding them says no where the kept thing does not (`remember::says_no`: `skill_named::NEGATIONS` and "anymore"; "I don't drink tea anymore" corrects a kept "drink tea" and is told; the Reviewer-lead's P3 on #9393). Hit words are not stemmed, so "I drank tea" is not a repeat of it either. With no kept thing but journal lines, `HITS_NOTE` heads them. The scope's own line (`HITS_OWN_NOTE`, or the room's) ends the note as before. Both reads are bound by the hits bound (`remember::hits_within`, 400 ms in the product, 60 ms unset) from the same start, the search by what the kept list left of it, so the turn waits no longer than its bound: a search answered later is let go and the kept things are told alone, as off. A turn's look asks the same hits and so the same lines. The journal line adds ` journal_told=N journal_bytes_told=B` (`remember::hits_journal_counts`), the journal lines told and their bytes, counts only; they are not added to `hits_told`, `bytes_told` or the day's totals. The start says once "each spoken turn's hits also tell up to 3 lines of the same scope's journal of the last 7 days, after the kept things". Off, the hits are `hits_note_counted`'s byte for byte, no search is asked and the journal line is as before. Not measured on a lamp yet: the room's search took about 44 ms on lamp-4ace on 20 Oct, inside the bound but near it. Tested in `remember::tests::a_turns_hits_tell_the_weeks_journal_after_the_kept_things`, `the_journal_lines_are_of_the_last_seven_days_cut_as_kept_things_are`, `the_journal_is_asked_in_the_hits_own_scope_and_never_wider`, `a_late_journal_read_is_let_go_and_the_kept_things_told_alone`, `the_kept_things_are_told_by_a_memory_answering_one_at_a_time`, `a_journal_line_correcting_a_kept_thing_is_never_taken_for_a_repeat`, `the_journal_note_names_its_seven_days_and_sends_older_to_recall` and `the_journal_switch_off_leaves_the_hits_as_before`.
- **What was told, over the keep window (`PAI_MEMORY_HITS_TOLD=on`, #9390 F1, off unless set, on in the product (#9674); extends and supersedes the journal's week above):** at dd42456622 the turn's lookup asked only `kept` and the memory answered from kept things and observations, so 4341 real lookups told no exchange; the don't-know net read the same list; and the rules sent the model to `recall` only for "an earlier conversation", so plain questions about the person's life got no call. With the switch, `remember::turn_hits_note` asks, after the kept list, the memory's `search` with no day span (the store holds a span to 14 days), so over the whole keep window (`keep_days`, 30; `remember::HITS_TOLD_DAYS`, lines older left out), the same `limit` 8 and 4,096 bytes, in the turn's own scope and then, for someone known, the room's in what is left of the bound and of the three lines (as `recall` reads both, `remember::recall_both`; none of the room's lines about a person the day they forgot everything, #2849). Their own lines close with their own note (`HITS_OWN_NOTE`); the room's come after it and close with `HITS_ROOM_NOT_ASKER_NOTE` (said here by whoever was here, never told as the asker's own; Fifth's HOLD on #9623, the #4196/#8570 pattern). The lines go after the kept things under `remember::HITS_TOLD_NOTE` (lines said in earlier talk, a partial look, not all talk; if none states the answer, or on a "try harder", call `recall` before saying you don't remember; #9390 nudge: on 5 Dec's corpus, misses with the fact kept said "I don't remember" with no call), each `- The wedding cake is lemon. (someone here said earlier on Monday 12 October)` (`remember::said_on`, the year when not this one). As the journal's: none of either scope's conversation going on (`DaysClient::current`, the room's own ids for the room's), none holding a told kept thing's words unless it corrects it, at most 3 lines of 160 characters, counted ` journal_told=N journal_bytes_told=B journal_cut=C` (`C`: the searches with no answer once their bound had passed; a fast failure, a refused connect or a bad answer, is not counted; the memory answers one client at a time, so `C=2` may be one slow search holding the room's behind it). Each search has its own bound, `remember::hits_within` (`PAI_MEMORY_HITS_WITHIN_MS`, 400 ms in the product, 60 ms unset) from its own start, after the kept list's (the same bound), not what the kept list left of it, since a shared bound cut told searches short; a turn now waits at most 3 x the bound, 180 ms at the default (60 kept + 60 theirs + 60 the room's). The session note's first rule says, with the switch, "call recall; say you do not remember only after recall found nothing" (`remember::DAYS_RECALL_TOLD`) in place of "If it returns nothing, say only that you do not remember." Typed texts (`TEXTS_DAYS`) keep the old sentence on purpose: they are told no lines. The don't-know net, with the switch, holds the reply's first sentence up to 2 x the bound, 120 ms at the default (60 kept + 60 their own search, no room's). Privacy: a forgotten line is gone from the store, so from the search (tested against the real store); with this switch only (the week's lines without it are as before), a line naming health, medicine or money is never told (`remember::private_line`, the memory's own `nightly::private` lists, held to them word for word by a test; the nightly pass keeps none of them unless asked), only an asked `recall` reaches it; and a turn nobody placed asks no search and is told no verbatim line at all, whatever it asks (#9623, the Lead's fix: on a lamp an unplaced ask about the asker's own week whose only capital was a weekday, "...on Tuesdays?", was read as about someone else and told the room's lines word for word); its kept things stay as before, so an ask about the room or someone else still gets the room's kept things. With either switch, this one or `PAI_MEMORY_HITS_JOURNAL` alone, a turn nobody placed whose words name the asker (`remember::names_the_asker`, #9624's wider list) is told none of the room's kept things (the gate is in `remember::kept_hits`, which both read), and the week's search is not asked for it either (the corpus found the week's journal telling room lines to such asks); since #9623 no turn nobody placed asks the search at all; tested for each switch and both in `an_unplaced_self_ask_gets_no_room_line_with_either_switch_or_both` and `an_unplaced_asker_is_never_told_a_journal_line_with_either_switch`. The don't-know net (always on) reads the same, through `remember::dont_know_note`, in the person's own scope only, never the room's (its note tells what it finds as theirs). And the rules: `second_provider::worker::MEMORY_CALLS_TOLD_NOTE` ends "For anything about the person's own life or anything they told you, call recall before you say you don't know." in place of `MEMORY_CALLS_NOTE`'s "For something from an earlier conversation, call recall.", and `recall`'s description opens "Call this before you say you don't know something about their own life or anything they told you or asked you to keep, from any earlier conversation or day." With both switches on, this one's search takes the week's place. Off, byte for byte as before. Tested in `remember::tests::told_lines_reach_the_keep_window_theirs_then_the_rooms`, `told_lines_keep_the_unplaced_self_gate_and_tell_nothing_private`, `a_forgotten_or_private_told_line_is_never_in_the_lookup`, `a_dont_know_reads_what_they_told_only_with_the_switch_and_only_theirs`, `a_known_askers_ask_about_someone_else_gets_the_rooms_line_as_the_rooms`, `private_lines_are_left_out_only_with_the_told_switch`, `the_told_switch_asks_recall_about_their_life_too`, `private_words_are_the_memorys_own_lists` and `second_provider::worker::tests::the_told_switch_asks_recall_before_a_dont_know_about_their_life`. The three reads' bounds were not measured on a lamp; the corpus ON arms ran them at 400 ms, the product's. The own-private telling (always on): a line of the asker's own search that `remember::private_line` leaves out is told back to them, marked private and to be used discreetly (`remember::TOLD_OWN_PRIVATE_MARK`; the lamp is a private room with its owner, `PAI_PRIVATE_ROOM`); never a line of the room's search, and never one holding a secret (`remember::secret_line`: a key or token; a word password(s), passcode(s), passphrase, cvv, cvc, otp, iban, login, username, code(s) or Vietnamese "mã"; a phrase card number, account number, sort, security, access, door, alarm or safe code, pin number, pin code, "mật khẩu", "mã pin", "số pin", "số tài khoản" or "số thẻ"; "pin" in a line not read as Vietnamese, and in one read so with a digit, a label or no Vietnamese battery word beside it ("pin điện thoại hết" is a battery; a line is read as Vietnamese by a đ, breve, circumflex, horn, hook, dot below or tilde, so mostly Vietnamese: "Muñoz" or "São" read so too, and Vietnamese without marks reads as English, where "pin" always counts); a line labelled by account(s), acct, acc, a/c (written so, in lower case: "A/C" and "vitamin A, C" are none), bank(s), banking, card(s), credit, visa, mastercard, debit, atm, sort, security, access, door(s), gate(s), safe(s), lock(s), locker, padlock, keypad, unlock, vault, combination, combo, alarm(s), wifi, phone, iphone, laptop, garage, thẻ, tài khoản, stk, tk, ngân hàng, két, ổ khóa, mở khóa, khóa số, khóa cửa or cửa nhà (never a bare "khóa", a course too, or "cửa", as in "mở cửa", to open) with four digits or more in all, written or said as digit words, outside clock times ("20:00", hours to 23 and minutes to 59, are never counted): "tài khoản 0912", "my bank card is 4, 4, 1, 9", "the money safe is four 4 one 9", "thẻ ngân hàng của tôi là một hai ba năm", so in a labelled line an amount, a dotted or colonless time, a reading, a year, a dose or a count, or four everyday digit words are held back too, the safe side ("I paid 1,200 by card", "the bank opens at 10.30", "set the alarm at 0730", "I opened my bank account in 2019", "it's safe to take 1000 mg", "thẻ bảo hiểm y tế, hai ba năm không dùng"); four digit words in a row, English, or Vietnamese with one of bốn, sáu, bảy, tám, chín, or any four with "số" in the four words just before them ("số của tôi là không một hai ba"; "ba năm không một lần" and "vì số tiền vé" are everyday speech); or a number, `remember::secret_number`: digit groups joined by single spaces, dashes, dots, commas, colons or slashes, of six digits or more ("11-05-90", "1234/5678", "123456"), of four groups or more of one or two digits ("4 4 1 9"), or such numbers of eight digits in all ("1200 in May and 2400 in June" counts, the safe side), never an amount (groups of three after the first, the last of three or of one or two, or one of one or two after a first of up to six, joined by dots or commas, not opening with a zero: "1.500.000", "1,200", "$1,450.00", "1.234,56", "12.50"; "091.234.567" and "98765432.1" are none), a time ("08:30"), a reading (two groups of two or three digits joined by a slash: "130/80") or a date (day up to 31 and month up to 12 either way round, then a four-digit year from 1900 to 2099, joined by dashes, dots or slashes, never spaces: "12-10-2026"; "12-10-02026" is none); known limits: an unlabelled lone four or five digits ("1200", "4419", "12345", "44 19", "pin4419"), two numbers under eight digits in all ("1234 and 567"), a long number grouped in threes, which reads as an amount ("123.456.789"), and four everyday Vietnamese digit words with neither a label nor "số" just before them ("không một hai ba")); "who wants my chapter draft?" ranked the asker's own "my advisor Doctor Brandt wants a full chapter draft..." and was not told it (`remember::tests::an_owners_own_private_line_is_told_back_only_with_the_switch_never_a_secret`). The ranked told lines (always on): a line the search ranked is told even when neither side shares a word with what was heard, when a side holds a content word asked or its root, never on small words alone (`remember::shares_a_root`: both texts read word by word by one rule, `remember::root_tokens`: each word's hit word (`remember::hit_words`, folded, a plural's `s` off) left out when small or common after that ("likes" as "like", "needs" as "need", "chó" as "cho"), and two words with the same hit word match; each word also as written, lower-cased, only when all ASCII before any folding (not "trường", not "đan") and not written capitalised (a name as the speech service writes one, "Rob", "Mark", "Hope", "Burns", as `known_faces` reads names; unlike `attention`, which skips a sentence's first word, a capitalised word opening a sentence counts only as itself too), and only for a word with a hit word (a small or common word has no form, only its verb: "the" is not "thing", "her" not "herring"), and two such words match when one is the other's own form by English spelling (`remember::inflected`, a root of three letters or more: plural `s` unless the root ends in `s`, -es after s, x, z, ch or sh, "glass"/"glasses", -ies after a consonant and `y`, "baby"/"babies"; a consonant and `y` takes -ing or -ied, "study"/"studied"; `ie` takes -ying or -d, "die"/"dying"; a consonant or `u` and `e` drops the `e` for -ing or -ed, "ride"/"riding", "argue"/"argued"; `ae`, `oe` or `ye` takes -d or -ing, "dye"/"dyed", so "dye" is not "dying"; `ee` takes -ing only, so "seed" is no form of "see"; ending consonant, vowel, consonant (not w, x, y) doubles its last letter, "run"/"running", and takes it plain only with more than one syllable, "garden"/"gardening", "focus"/"focused", so "rat" is not "rating", "hat" not "hated"; any other takes -ing or -ed plain, "ask"/"asked", "guess"/"guessed"); a small word only when it is one of `remember::ROOT_VERBS` (get, give, make, say, see, tell, know, think, want, need, like), or that verb with an `s`, on the line's side and the word asked is its own -ing or -ed form, "get"/"getting"; no bare prefix, no shared first letters, no -er, so "the" is not "theatre", "need" not "needle", "show" not "shower", "bass" not "base", "Carrie" not "carry", "Burns" not "burned", and "paint"/"painter" is missed (the safe side), as is a form opening a sentence capitalised ("Gardening"); by spelling only, "even"/"evening", "sing"/"singed", "shed"/"shedding", "fine"/"fined", "long"/"longing", "kid"/"kidding", "bar"/"barring", "last"/"lasted", "found"/"founded", "past"/"pasted" and "new"/"news" still match, and an irregular form ("buy"/"bought") never does; two forms of one root, neither the root, match too (`remember::one_root`: "comes"/"coming", "lives"/"living", "burns"/"burned", by the same spelling rules; mara-a26, 12 Dec: "how does Wynn earn a living?" heard as "wind", never told "my sister Wynn lives up north, she's a ferry pilot", ranked 2nd of the 10 ids its search answered (~/lamp-rows/memory-builder/kit-corpus17f/out-rowbatch-0454424352/follow.journal, request 49). The offline bench (corpus text as heard, no speech-to-text; base e480bb312b vs this change, MF0u/MF0v's switches and seeds: ~/lamp-rows/memory-builder/bench-offline/runs/TF0u, TF1u, TF0v, TF1v, scored by tf_score.py into runs/tf-result.txt) told the same lines on all 302 turns of U (night 1211's 13 ON owners) and all 350 turns of V (1208m's 16 owners), so 0 lines lost and 0 appended; ref told unchanged: U 204/276 owner asks, V 236/317; a base rerun (TF0uR, TF0vR) also matched on all 302 (U) and all 350 (V) turns, so the bench's noise is 0. It cannot measure the gain, which needs a misheard word.); the side that matched is the one told, "you said" for the lamp's; held by `remember::tests::the_ranked_floor_matches_a_words_own_forms_only`; with `PAI_MEMORY_LOOKUP_FOCUS` the floor reads the ask by the same rule as heard, only its words behind the focus words, never their folded form ("What did Mark say about the exam?" asks the search "exam mark", yet the floor takes no "marked" for "Mark", nor "resumed" for "résumé", nor "talked" for "talk-show"; `remember::tests::the_ranked_floor_reads_the_ask_as_heard_under_lookup_focus`, `the_rooms_ranked_floor_reads_the_ask_as_heard_under_lookup_focus`); with the stemmed recall on, the earlier word check (`remember::same_root`) can still tell "marked" for "mark" or "resumed" for "résumé" before the floor runs, a known gap of that check, tracked in [#10126](https://github.com/autonomous-ai/physical-ai/issues/10126); "what am I getting Roisin now?" ranked "...I'll get her a wetsuit." and was not told it); every other rule above, privacy and scope included, stays; off, as before (`remember::tests::a_ranked_line_sharing_no_word_is_told_only_with_the_switch_never_a_private_one`). The note before the told lines, the week's and `PAI_MEMORY_LOOKUP_FOCUS`'s too (`remember::HITS_TOLD_FOCUS_SAID_DAY_NOTE`), keeps its recall words (the told window's: a partial look, recall before saying you don't remember) and also says to answer from the line's own words and to count a time in it (yesterday, tomorrow, last week) from the day it was said, not today (Finn, 8 Dec: "yesterday afternoon" said on a Saturday was answered "Sunday"); off, both notes as before, byte for byte (`remember::tests::the_told_lines_notes_count_a_lines_times_from_its_day_only_with_the_switch`). Each told-lines note, the two focus notes included, also says, just before its closing words, that of two lines about the same thing the one said on the later day is what holds now, a change of plan or a correction, whatever day each one names. On the 1208j/1208k corpus nights (ON arm), 5 of the 14 owner asks (10 of 356 on 1208j, 4 of 192 on 1208k; ~/lamp-rows/memory-builder/score-v2/TOLD-DROP-FIX.md:25-29) whose told ids held the asked line and whose answer still left it out were a change told beside another line on the same thing, answered from the other line ("nothing newer than" the line naming the latest date); a note only, so whether answers move is for a corpus row. Off, every note as before, byte for byte (`remember::tests::the_told_lines_notes_say_the_later_line_holds_only_with_the_switch`).
- **Stemmed recall, the conversation going on left out (always on, #9390):** at dd42456622 the store's search was an OR of whole words in the `unicode61` index with no stemming (`search::query_with`), ranked by bm25 and asked for 6 (recall) or 8 (the told lines), and the conversation going on was dropped by the voice only after the store's limit, so its lines took older ones' places; "kids" never found "kid", nor "painting" "painted". With the switch the voice sends `"stem":true`, `"limit"` at least 10 (`remember::RECALL_STEM_ENTRIES`; a larger one asked stays) and `"not_ids"` (`DaysClient::current`'s exchanges, only to the scope they are in, `remember::without_current`) on a recall's `search`/`recall` and on the told lines' `search`; the store then matches each word as itself or its light stem as a prefix (`search::query_stemmed`: `"kids" OR "kid"*`; one ending off, three characters left, a doubled last consonant single), and only when that finds nothing each word of five characters or more by its first four (`search::query_prefix`: "photographs" finds "photos"), and never finds an id of `not_ids` (`Days::find_more`, `json_each`). No index or schema change: the same `search` table, so nothing migrates and a forget is unchanged. The told lines share a word with what was heard by its root (`remember::same_root`), as the store found them. A recall's answer of up to 10 entries is told (`remember::recall_entries`, used by `days_answer` and by `bounded_span`'s count for an older memory with no `more`); before that fix any stemmed search answered with 7 to 10 entries was told "My memory isn't answering" (12 asks in the lamp corpus's on arm). A recall's answer over one tool answer (4,096 bytes, `tools::sendable`) is cut to fit, with the switch on, with the Days or the legacy memory: its last, lowest-ranked `found` items are left out with their ids (`remember::fit_found`, in step with `found`) and the answer marked `partial` (`mark_partial_span`), one item always kept; only an answer that does not fit even so is told "My memory isn't answering", as every over-long answer was before (`a_recall_over_a_tool_answer_is_told_the_items_that_fit`). Off, an over-long answer is not cut and is told "My memory isn't answering", as before (`a_recall_over_a_tool_answer_is_not_cut_with_the_stem_switch_off`). An older memory's `bad_request` to these fields is asked once more without them (`remember::send_with_stem`), so a version mismatch tells what it did before. Irregular forms ("ran", "running") still miss. Off, every request and query as before. Tested in `days_protocol::tests::a_stemmed_search_finds_other_forms_then_falls_back_to_a_prefix`, `the_conversation_going_on_takes_no_place_of_an_older_line`, `search::stem_tests`, `remember::tests::the_stem_switch_asks_for_more_and_leaves_the_conversation_out` and `told_lines_share_a_word_by_its_root_only_with_the_stem_switch`, `the_stem_switch_keeps_a_larger_limit_and_an_older_memory_gets_todays_request`, `a_stemmed_recall_tells_the_eight_entries_it_was_answered`. Not measured on a lamp yet.
- **The told search by what the ask is about (`PAI_MEMORY_LOOKUP_FOCUS=on`, #9390 lookup focus, off unless set, on in the product; stacks on `PAI_MEMORY_HITS_TOLD`, forwarded to the second route's worker):** an offline replay of 5 Dec's corpus asks (through the real store, socket and `turn_hits_note`; the replay is not in the repo, so its numbers here cannot be re-run from it) found "fact kept, lookup missed" asks whose line was outranked by past asks and answers: the told search sent the whole heard line with no `recall_v2`, so "Hey", "Lamp", "what", "did" and "my" matched every past question, and others were found but past the three told lines. With the switch, on the same one search (no extra round trip): the query is `remember::focus_words` (the heard line's `hit_words` without the call and recall verbs, `ASK_WORDS`, and, when a time phrase gives the span, its time words) with `"recall_v2":true`, so the store also leaves out its common words; only a past phrase, "yesterday", "last night" or "last week", becomes the search's `day_from`/`day_to` (`remember::focus_span`; no weekday, as "on Fridays" may be any Friday): "today", "tonight" or "this week" asks about a plan that may have been told days before, so it sets no span, and an ask about today ("today", "tonight", "this morning", "this evening", `remember::about_today`) also searches "tomorrow", a line said the day before reading its "tomorrow" as tonight ("what's on tonight?" finds "Tomorrow evening I have pottery class." told yesterday; the Reviewer-lead's P2 on #9633); `remember::FOCUS_JOURNAL` (6) told lines in place of `HITS_JOURNAL` (3); a noticed preference, promise or thread the search finds (active, as `days_answer` tells one) is told first, "noticed about them" (or "noticed here" in the room's scope); and the kept list's hits share a word by its root (`same_root`), as the told lines do. A question of no such word asks as before. Also with the switch: a recall sends `"alias":true` (the told search does only with the role-name alias, below, which reads the names pai-memory answers, `aliases`, as words asked; without it a line is told only by a word shared with the ask, so a name the store added could never be told; the Reviewer-lead's P2 on #9633), and the store widens the query with the name a role in it stands for (`Days::alias_names`, `search::alias_names`: from up to 400 of the person's own lines saying "my", "our", "named" or "called", "my brother Soren", "our sheepdog Bramble", "my advisor Doctor Brandt", "a gecko named Noodle"; "pet" for their one animal; English word order only), inside the same request; an older memory's `bad_request` sends it once more without the field (`send_with_stem`). Recall's `about` asks the model for the thing, two or three other words for it and the role or name it concerns (`remember::RECALL_ABOUT_FOCUS`; the description unchanged). The told lines' note is `remember::HITS_TOLD_FOCUS_NOTE`: a line in other words or with a name heard differently is used ("how does Wynn earn a living?" was heard "Win"), and "Past talk, not things kept" is gone. In that replay some asks told nothing on the lamp (`journal_told=0`: the art measured, 2c7f42f18f, shared one 60 ms bound between the kept list and the search, since split: each told search its own `hits_within` bound), and an ask whose line shares no word with it ("what food does my gecko like" for "she only eats crickets") is not reached by any word search. Off, every request and told line as before. Tested in `remember::tests::focus_words_leave_out_the_call_recall_verbs_and_time_words`, `a_time_phrase_is_the_focused_searchs_span`, `a_plan_told_yesterday_for_tomorrow_is_found_tonight`, `the_focus_switch_shapes_the_told_search_only_when_on`, `the_focus_switch_adds_alias_to_a_recall_only_when_on`, `the_focus_switch_tells_six_lines_with_noticed_things_first` and `the_focus_switch_matches_kept_things_by_root`, `the_focus_switch_widens_recalls_about_only`, `the_focus_note_uses_a_line_in_other_words_and_still_nudges_recall`, `search::alias_tests` and `days_protocol::tests::an_alias_search_finds_a_line_by_the_name_a_role_stands_for`. Measured on a lamp: ROW #9633 at 017ffe1d04 on art 1208k PASS, acted asks word 110/127 vs 75/127 OFF, strict 96/127 vs 24/127 (https://github.com/autonomous-ai/physical-ai/pull/9633#issuecomment-7575157775).
- **Twenty places for their own told search (`PAI_MEMORY_HITS_PLACES_20=on`, #9388, off unless set; on in the product, `pai-voice.service`, where it acts only once `PAI_MEMORY_HITS_TOLD` or `PAI_MEMORY_HITS_JOURNAL` is on, and that unit sets neither yet):** the person's own told search asks 20 entries in 8,192 bytes, not 8 (10 stemmed) in 4,096; the room's is asked as before, and an overall ask's recall keeps its own 50 places untouched. The 1208j replay (memory-builder `score-v2/REPLAY-ABOUTME-CROWD-1208j.md:120-121`, `MISS-BUCKETS-1208j.md:211`) verified 0 of 340 owner asks moved, with a ceiling of 5 of 340: places past the 10th were never logged. The extra places are told in tiers (`remember::journal_told_up_to`, `hits_with_journal_told`): their first places' lines alone decide the room's places, then their own told places with the told lines by meaning's free places, exactly as without the switch; the extra places' lines fill only the told places all of that leaves. So no line told without the switch, theirs or the room's, is pushed out, as long as three things hold: the memory ranks the same first places in the wider answer; with pai-memory's correction pull its scan for later corrections, which starts at the answer's oldest line and reads at most 200 exchanges, still reaches the changes the narrower scan reached, and puts no pulled change in the first places that the narrower answer did not hold there: a change of a line its bytes left out, or of a later found line moved up among them (up to 2 a line, unmarked, `PULL_PER_LINE`); and the wider search answers within its bound (one cut wider search loses all their own lines, counted in `journal_cut` as any cut search is). The first places are the ones 8 places (10 with the stemmed recall) in 4,096 bytes would hold (`remember::hits_first_places`). The memory marks every observation it answers as used, so observations at the extra places, told or not, fade later (30 days unused for an opt-in observation, `UNUSED_DAYS`; 90 for an episode, feeling or pattern, `FADE_DAYS`). Cost, unmeasured: about 12 more entries' reads (20 places, not 8) and up to 4 KB more answer. On 1208j today's own hits search took p90 341 ms (`REPLAY-ABOUTME-CROWD-1208j.md:112`) under the kit's 400 ms bound (`PAI_MEMORY_HITS_WITHIN_MS=400`, `ON-VS-PROD-1208j.md:4`); the product unit sets the same `PAI_MEMORY_HITS_WITHIN_MS=400` (#9674), and whether 20 places fit in it is unmeasured. Off, byte for byte as before.
- **A role's name asked and told by it (always on, #9674):** on night 1211's ON arm, asks naming someone by their role ("what was that thing with my darts mate?", "did my brother like what I got him?") were not told the line that answers, which names them only ("Lorcan's done his elbow in"): the told search asked without `alias` (the Reviewer-lead's P2 on #9633: `journal_told` tells a line only by a word it shares with the ask, so a name the store added could never be told). With the switch, a placed person's own told search sends `alias` (pai-memory's `search::alias_names`: a role word asked also asks for the name given after "my"/"our" or before "named"/"called" in their own lines, at most three), pai-memory's search answers the names it added as `aliases` (only when `alias` is asked), and `remember::journal_told_up_to` reads them as words asked, so a line naming the name shares a word and is told under the same cap and rules. The room's search and an overall ask's recall never send it. Model-free replay on build 19938 (scores in memory-builder `bench-offline/batch/follow-alias/scores.txt`; memory-builder `bench-offline/runs/U19938` off vs `U19938a` on: night 1211's 13 ON owners, n = 302 turns, every turn played; `V19938` vs `V19938a`: 1208m's 16 owners, n = 350 turns; 12 Dec): ref told 204/276 to 209/276 (U) and 236/317 to 242/317 (V), 0 refs lost on the bench, but not a pure append: base lines dropped in 21/302 (U) and 26/350 (V) turns, and 4/5 (U) and 6/6 (V) ref gains are not pure appends (memory-builder `bench-offline/batch/`, `batchcmp.py` on `TB0a` vs `TBal`: the base 518dda3de5 arm's switches with this one added, n = 302 / 350 turns, 13 Dec). The risk: a name read as a word asked makes more lines share a word, so they take `most` places and can cut a ref at the cap. With every switch of the batch on (`TB0d` vs `TB10a` and `TB10b`, the binary of 9272c81b1b, `scores-tb10.txt`, the same as on 58cf4fc5e2's, `scores-tb9.txt`, and on bbc36ce349's, `TB11a` and `TB11b`, `scores-tb11.txt`; base against base and head against head differ in 0 turns), base lines are dropped in 141/302 and 161/350 turns, mostly the meaning sentence's reranks. On build 19938, over every turn played (`batchcmp.py` and `sentence/lat.py`; n = 302 (U) and 350 (V)): told lines per turn 4.92 to 4.96 (U) and 4.92 to 4.97 (V); told bytes per turn mean 303 to 307 (U) and 304 to 310 (V); hits time p50/p90 20/22 to 20/21 ms (U) and 19/22 to 19/22 ms (V). The bench stores hold 75 to 494 seeded lines an owner (each run's `seed.tsv`). pai-memory reads the names once a search (up to 400 lines), for the widening and the `aliases` answer alike, and never without `alias`. On stores of lamp-realistic size (memory-builder `bench-offline/batch/store-size/results-tb10-told_alias.txt`; the binary of 9272c81b1b; the follow row's stores and asks with the role-name alias off vs on, n = 138 asks an arm) their own search took p50/p90 57/70 → 59/72 ms (30 days) and 140/159 → 143/160 ms (180 days), paired per ask (n = 134) p50 +2 / p90 +4 / max +18 ms and p50 +1 / p90 +8 / max +25 ms; the binary of 58cf4fc5e2, which read the names twice, added +2 / +4 / +19 and +4 / +17 / +64 ms (`results-tb9-told_alias.txt`), a difference within the Studio's noise between runs; not measured on lamp hardware. Not covered: a role no line of theirs names ("my friend" with no "my friend X"), a kind the line words differently ("dog" for "our greyhound Comet"), and a line that names neither ("he only eats crickets"). Off, the voice's request and told lines byte for byte as before. pai-memory has no switch: it now answers `aliases` to every `search` asked with `alias`, so "byte for byte" holds on the voice side only; a recall asked with `alias` (with `PAI_MEMORY_LOOKUP_FOCUS`) is widened by the names but answers no `aliases`. Tested in `remember::tests::a_line_naming_the_name_a_role_stands_for_is_told_only_with_the_switch`, `the_told_alias_switch_never_reaches_the_rooms_search`, `the_alias_request_is_never_an_overall_asks` and pai-memory's `days_protocol::tests::an_alias_search_finds_a_line_by_the_name_a_role_stands_for` and `the_alias_names_are_read_once_and_only_when_alias_is_asked`.
- **A told line's next line and its change (always on, #10404):** on night 1211's ON arm the answer was often a line that shares no word with the ask: said right after the line that does ("what is Biscuit scared of?": "my dog Biscuit is a beagle" at 19:10, "he's terrified of thunder" at 19:12; mara-a09, priscilla-a55, thaddeus-a55, linus-a09), or a change of it ("what's the birthday plan for Isadora now?": "scratch the curry, I've booked us a pottery class" after "I'm planning to cook her a mango curry"; wren-a11, linus-a11, oswin-a11), which the told filter's word check dropped (wren-a11: the change ranked 5th, not told) or the correction pull's one scan from the answer's oldest line never reached (linus-a11). With the switch, a placed person's own told search sends `follow_ms` (5 minutes, `remember::FOLLOW_WITHIN_MS`) and `changes`, and pai-memory's search says, for each exchange it gives, their next exchange said within the bound (`next`, `Days::next_said`: the next active exchange by id, none when later) and their newest later change (`changed_by`, `Days::changed_by`: of the 200 exchanges added after it, within 30 days, `search::changes_what`: the correction pull's `follows_up`, or "scratch the" / "change of plan(s)" opening the line or a clause (never a mere mention: "the cat tried to scratch the sofa") and sharing a topic word past the cue's own; the pull's own cues are unchanged). `remember::journal_told_up_to` then tells a told line's change just before it, marked `remember::TOLD_CURRENT_MARK` (a change already told below it moves up), and its next line right after it; a line sharing a word that the cap cut brings its change after the told lines, marked too, chosen before any next line; at most `remember::FOLLOW_MOST` (2) lines added a turn, each only while the told lines' text stays within `most` lines of `HIT_CHARS` (160) characters (3 lines, 6 with `PAI_MEMORY_LOOKUP_FOCUS`, fewer when the room's lines take places; characters, so a line in Vietnamese takes no more of it than one in English; the lines the meaning fill filled are left out of that count, so with both switches on the told text can pass `most` x 160 characters by up to 2 x 160), added after the lines `remember::journal_told_up_to` tells without the switch in that answer, never in place of one. A linked line is told by a found line's rules (the window, a focus span asked, the conversation going on, a kept thing told above never said again, an own private line only with the own-private telling) and never when it holds a secret (`remember::secret_line`); the lines added take no place the room's lines would get (`HitsCount::linked`), and pai-memory counts `next` and `changed_by` in the search's `max_bytes`, leaving out one that does not fit, and gives them for a known person's search only. Never the room's search or an overall ask's recall. Model-free replay on the Mac Studio, not lamp hardware (memory-builder `bench-offline/runs/W0`/`W7`, `X0`/`X7`, `O0`/`O7`, main eb683ed050 with and without the switch, 13 Dec; the counts, times and room's searches below in `bench-offline/batch/follow-alias/scores.txt`, made by its `score.sh`): ref told 204/276 to 215/276 on night 1211's 13 ON owners (n = 302 turns, every turn played; 0 refs lost; all 11 gains pure appends; base told lines dropped in 0/302 turns), 235/317 to 244/317 on 1208m's 16 owners (n = 350 turns; 1 ref lost, june-a17.p3; 7 of the 10 gains pure appends; base told lines dropped in 13/350 turns, through ranking: after the run's earlier turns had told and linked more lines the search itself ranked them lower, june-a17.p3's ref 10th, not 4th), 16/21 to 17/21 on oswin (23 turns) (`batch/batchcmp.py` on each pair). `X0` (eb683ed050, switch off) is an earlier base than 518dda3de5, so its 1208m ref count is 235, not the base arm's 236: against `TB0c` it loses base lines in 11 and reorders 4 of 350 V turns (june-a17.p3 gained, mara-a18.p1 and ottilie-a30.p1 lost), and `W0` differs from it in 0 of 302 U turns; of the 7 asks it was made for, mara-a09, priscilla-a55, thaddeus-a55, linus-a11 and oswin-a11 are told, linus-a09 (its line told only by meaning) and wren-a11 (unverified: the line its change changes, "I'm planning to cook her a mango curry", seems left out of the lines sharing a word, perhaps by the kept-thing rule) are not; the room's search was asked in as many turns as without the switch (177 of 302, 201 of 350, 13 of 23); told lines per turn 4.92 to 6.27 (U) and 4.92 to 6.25 (V), told bytes a turn mean 303 to 367 (U) and 304 to 369 (V), most 802 and 622; hits time p50/p90 20/23 to 27/29 ms (U) and 30/43 to 27/31 ms (V); their own search's most 28 to 50 ms (U) and 53 to 47 ms (V) (`sentence/lat.py`; the Studio's load varied between runs: another run of the same binary with the switch on, `runs/X6` against `X0`, measured 53 to 82 ms on V). On stores of lamp-realistic size (memory-builder `bench-offline/batch/store-size/`, `store_size.py`, `results-tb10.txt`; the binary of 9272c81b1b on the Mac Studio, not lamp hardware; 3 owners of 1208m, their own lines plus other owners' lines: 3,084-3,477 lines over 30 days at keep 30, the product's, and 9,084-9,477 over 180 days at keep 180, a stress bound; the same store and asks off and on, two passes each, n = 138 asks an arm, 13 Dec), their own search took, off → on, p50/p90 42/59 → 62/81 ms (30 days) and 139/157 → 157/179 ms (180 days); paired per ask (n = 134, the asks with an own search in both arms) the switch added p50 +21 / p90 +30 / max +44 ms and p50 +21 / p90 +29 / max +42 ms (an earlier run on 58cf4fc5e2's binary, `results-tb9.txt`, measured off p50 38 and 109 ms and added p50 +21 both: the Studio's load varies between runs): each found exchange's `changed_by` reads up to 200 later rows, 20 found with `PAI_MEMORY_HITS_PLACES_20`. No search was cut (`journal_cut` above 0 in 0 of 138 asks in each arm); the turn's whole hits time passed 400 ms in 2 (off) and 1 (on) of 138 asks at 30 days and 4 of 138 in each arm at 180 days (most 442 off, 490 on). The added time on lamp hardware is not measured. Not covered: a next line said more than 5 minutes later, a parent line told only by meaning (linus-a09: "my gecko Waffles" for "my lizard"), a change of a line that is not among those sharing a word (wren-a11, cause unverified), and a change with no cue ("I'll get him a leather apron"). Off, byte for byte as before. Tested in `remember::tests::a_told_lines_next_line_is_told_after_it_only_with_the_switch`, `a_change_of_a_told_line_is_told_before_it_only_with_the_switch`, `a_change_of_a_line_the_cap_cut_is_told_after_the_cap_with_the_switch`, `follow_lines_stop_at_follow_most_and_at_the_byte_bound`, `a_cut_lines_change_is_told_only_within_the_byte_bound`, `a_linked_line_keeps_a_found_lines_rules`, `follow_lines_are_theirs_only_never_the_rooms_or_an_overall_asks`, `the_follow_request_needs_the_told_switch_and_no_overall_ask`, `a_search_with_follow_an_older_memory_refuses_is_asked_again_without_it`, `follow_lines_take_no_place_of_the_rooms_lines`, `a_second_pass_keeps_the_rooms_ids_apart_from_their_linked_lines`, `a_change_of_a_cut_line_sharing_no_word_is_never_told`, `the_follow_bound_counts_characters_not_bytes` and pai-memory's `days::tests::a_next_line_and_a_change_are_the_askers_own_active_lines`, `days_protocol::tests::linked_lines_count_in_max_bytes_and_never_the_rooms`, pai-memory's `days_protocol::tests::a_search_with_follow_says_their_next_line_said_just_after`, `a_search_with_changes_says_a_found_lines_later_change`, `search::changes_what_tests`.
- **The told tier (always on with `PAI_MEMORY_HITS_TOLD`, #10743):** a line of theirs the search ranked 7th to 16th was found and never told once the cap's 6 places (3 without `PAI_MEMORY_LOOKUP_FOCUS`) were full (night 14-15 Dec, kit cor17y8: saoirse-a11.p3's ref at the 16th place, viktor-a42.p2's at the 10th; memory-builder `bench-offline/miss1215/MISSES.md:30,32`). After the told lines and their linked lines, `remember::journal_told_up_to` now tells up to `remember::TOLD_TIER` (3) more of a placed person's own lines ranked within the answer's first `remember::TOLD_TIER_PLACES` (16), in the told lines' order, each only while the told text stays within the same `most` lines of `HIT_CHARS` (160) characters the linked lines use (960 characters with the focus cap): no new byte budget, so a turn whose six lines are long gets none. A tier line is one the told lines' own rules kept and only the cap cut: the same word or meaning check (no new word match), the window, the conversation going on, a kept thing told above, a private line holding a secret (an own private line is told marked), never one with a change (`changed_by`: a superseded line; its change is told as above), and a change it tells is marked as what holds now. Only their own search asks `changes`, and only with `PAI_MEMORY_HITS_TOLD`, so without that switch (`PAI_MEMORY_HITS_JOURNAL` alone) there is no tier and the told lines are byte for byte as before. The told text goes in the prompt, not a tool's text, so the 16,384-byte tool text bound is not what limits it. They are counted as linked (`HitsCount::linked`), so they take no place the room's lines would get; never the room's search or an overall ask's recall. Retrieval breadth only: no rule on what is said or answered. Not measured on a corpus night yet. Tested in `remember::tests::the_told_tier_tells_a_tenth_place_line_within_the_told_bytes` and `the_told_tier_skips_changed_lines_and_keeps_every_told_filter`.
- **An overall ask is its days' lines (`PAI_MEMORY_OVERALL_SPAN=on`, #9390, off unless set, on in the product; acts only with `PAI_MEMORY_LOOKUP_FOCUS` on and once `PAI_MEMORY_HITS_TOLD` is on (#9933), for a known person; forwarded to the second route's worker):** in the 9 Dec memory corpus misses (class R4), overall asks ("how has my week been?", "what's been going on with me this past week?", "how did my weekend go?", "catch me up on my own news") were searched by "week", "weekend" or "catch, news" alone, as `remember::focus_span` reads only "yesterday", "last night" and "last week"; no line of the week shares those words, so none was told. With the switch, `remember::overall_span` reads an overall ask (English asks only): a frame (`OVERALL_FRAMES` and `overall_frame`: "been", "happened", "happen", "gone", "how did", "how'd", "how was", "how were", "how am I", "week was", "weekend was", "week went", "weekend went", "did I do", "'d I do", "have I done", "'ve I done", "I get up to", "about my week/weekend", "rundown", "run me through", "catch me up", "sum up", "highlights", "recap"; "going" after "how's", "hows" or "how is"; "new" with "with me" or "my"; "update" with "me" or "my"); the asker named (`OVERALL_SELF`, the Reviewer-lead's anchor rule: I, I've, I'd, I'm, me, my or myself; an ask without one asks as before, so "how was the week?", "what happened yesterday?", "what happened on Tuesday this week?", "what's been going on since Monday?" and "how have things been lately?" ask as before); a time phrase, a weekday or an open word ("lately", "recently", "catch me up"); no subject but the asker or the time (`overall_subject`): none of he, she, him, her, his, hers, they, them, their, it, we, us, our, your, yours, who, here, those, ya, u, ur, ye, 'em, all, some; "this", "these" or "that" only before a time ("this week", "these past few days", "this fortnight") or as "everything/anything that" ("how's that been for me this week?" is about that); "there" only as "there is" ("has there been an update for me this week?"); "one" only after "quick"; "you" only after can, could, would, thank or do; "lamp" only when called (after hey, hi, hello, ok, okay, thanks or "thank you", the first word, or the last word after a comma or a sentence mark: "how was my week, lamp?"), not "the lamp" or "my lamp"; no name (a word in capitals that does not start a sentence and is not "I", "Lamp" or a time word other than "May", so "Jo" and "May" count when speech to text writes them in capitals); "we" keeps the room's search ("what have we been up to lately?"); no plan ("going to", "will", "tomorrow", "tonight", "next", or a "happen" to come: "to/should/could/would/can happen"; "how was my week and what's on tomorrow?" asks as before) and no other year, month or date ("year", "month", "in/of/last/since may", a month name other than May, or any digit, as speech to text writes "twenty nineteen" as 2019; "may I ask how my week has been?" is a week ask) (`OVERALL_PLAN`, `OVERALL_ELSEWHEN`); and nothing left of `focus_words` but `OVERALL_WORDS` ("news" only as "my news" or "own news", so "catch me up on the news" asks as before; "two" only as "two weeks"; "how has my week been at the gym?" is about the gym). Its days: a phrase `focus_span` reads keeps its days ("what did I do last week?" the seven days before today), before a weekday, to today with "since" ("what's happened to me since last night?"); a weekday is its latest day up to today by `local_time::weekday`, a week back when that is today after "last" or "since" ("what did I do last Friday?" on a Friday), to today with "since"; "fortnight", "couple of weeks" and "two weeks" the 14 days to today (`days_protocol`'s `SPAN_DAYS`, the memory's longest span); every other phrase the seven days before today and today (`OVERALL_WEEK`: "last week"'s seven and today, so a line told this morning is in; "last weekend" asked on a Sunday reads that weekend and this one). The turn's told search is then one `recall` of the person's lines of those days with no query, `not_ids` (the conversation going on; sent without the stemmed recall too, as the conversation's own lines are the span's newest and would fill the limit), and the memory's most, 50 lines and 16,384 bytes (`OVERALL_ASKED`, `OVERALL_BYTES`; `Days::find_more` takes at most those; the answer is read up to `HITS_ANSWER_BYTES`, 40,960): the memory's no-word day query, its newest lines. `journal_told` (`every`) tells up to `FOCUS_JOURNAL` (6) of them newest first, at most `OVERALL_PER_DAY` (2) of one day so the week is spread, whether or not they share a word with the ask, and never the person's questions (a line ending in "?": the rule reads the punctuation speech to text gives, which the product's Nova-3 with `smart_format` writes; a question written without "?" is told, and a statement with a tag question, "I got the job, isn't that great?", is not), which are many of a day's newest lines; orders and other lines are told; the person's side, the lamp's only when the person said nothing; the private-line and kept-thing rules as before, and never a line holding a secret (`remember::secret_line`: a line with, e.g., a PIN, a code, a login, an OTP/CVV/IBAN, or any number of 6+ digits but an amount, a time, a reading or a date, so not "I wrote code for the robot all week." either), private or not, which a word ask still tells when it shares a word; the recall never asks the fused ranking (`PAI_MEMORY_HITS_MEANING`), which a memory's `recall` refuses; the room's search after it is not asked. The same holds for the don't-know net's read (`dont_know_note`, through `hits_with_journal`). With `PAI_MEMORY_UNPLACED_SOLE_OWNER` (off in the product), an unplaced asker in a sole enrolled owner's room is that owner, so it is the owner's lines, as for the turn's other hits. Its lookup line reads `op=recall scope=theirs terms=0` and lists up to 50 ids: score these asks by the ids told, not those looked up. Not covered: an ask that names no asker (above); a month or "few weeks" (past the 14-day span, two requests); a number speech to text writes as digits ("2 weeks", "7 days": any digit asks as before); "what have I been up to?" without a time (no hit word: the turn asks no lookup at all); "how have I been doing?" or "what did I do today?" (no time phrase it reads); a name heard in lower case of one or two letters, or "may" as a name in lower case; two weekdays or days ("how did my Tuesday and Wednesday go?" reads the later one, "what happened to me yesterday and today?" yesterday); a weekday in the present tense ("how's my Saturday going?" reads the last Saturday); a follow-up that takes its subject from the turn before ("how was her week?" then "and what about my weekend?" reads the asker's); the news; a plan; the lamp, someone else or the household; an ask about me ("what do you know about me?", ABOUT_ME's); a person with 50 or more other lines in the span's last day or two (the recall is the span's 50 newest lines, the memory's most, before questions are left out and the 2-a-day cap applies, so it tells at most 2 to 4 lines of those days and none of the span's earlier days); asks in Vietnamese. Latency: for an overall ask, the same kept list, then one request in place of two (their search and the room's), each within `hits_within` as before; the memory's no-word day query (no full-text match) reads up to 50 lines and answers up to 16,384 bytes in place of a full-text search's 8 lines and 4,096 bytes; at most 6 lines of `HIT_CHARS` reach the model, as before; for any other ask, a word check in the voice and no request. Not measured on a lamp: the ROW reports `journal_cut` for overall asks. Off, every request and told line as before. Tested in `remember::tests::an_overall_ask_is_its_spans_days` (406 asks: 135 with days, 271 with none; every guard list entry, guard branch and day-rule order has a row that fails without it), `an_overall_ask_tells_its_spans_lines_newest_first`, `an_overall_recall_tells_statements_not_the_conversation_or_asks`, `an_overall_ask_sends_no_meaning_fields_with_hits_meaning_on`, `an_overall_ask_with_the_told_switches_tells_own_private_never_a_secret` and `the_overall_switch_acts_only_with_lookup_focus`.
- **A noticed thing told in its ranked place (`PAI_MEMORY_NOTICED_IN_RANK=on`, off unless set, on in the product (`pai-voice.service`), where it acts only once `PAI_MEMORY_HITS_TOLD` is on; stacks on `PAI_MEMORY_LOOKUP_FOCUS`, forwarded to the second route's worker):** with the focus switch, a noticed preference, promise or thread the told search found is told first, and before this switch it also took its place under the 6-line cap first, so one ranked below the cap cut a line ranked above it. On 10 Dec (corpus night 1208k, ask noor-a09) the search ranked the answering line 6th, a noticed thing ranked 9th was told first, the cap cut the 6th line, and the lamp said it did not know. With the switch, `journal_told` keeps the first 6 lines in the search's rank, then tells the noticed ones among them first; under the cap nothing changes, except for an overall ask (`PAI_MEMORY_OVERALL_SPAN`), which has no search rank: it is a recall with no query, told newest first, so a noticed thing is kept or cut by its own time (still told first) and a full day keeps its 2 newest lines. A replay of nights 1208j and 1208k on their ON journals' ids and ranks (memory-builder `score-v2/WEEK12-FIX.md`:62-74, rows in `score-v2/week12-1208jk/s5.jsonl`; not in the repo) changes the told lines of 18 of 509 ON asks (3 of 340 on 1208j, 15 of 169 on 1208k): 23 noticed things ranked 7-10 are pushed out, none of them an asked line or the noticed thing an ask was grounded on; 3 asks then tell the asked line (noor-a15, noor-a09, laszlo-a29), and 0 lose one. The replay does not model overall asks (`every`; memory-builder `score-v2/week12-1208jk/s5replay.py`): the 509 include 28 overall asks scored by the ranked rule, and none of them reaches the cap with a noticed thing (`s5.jsonl`: 1208j 10 with no hits and 9 with no noticed thing at the cap, 1208k 7 and 2). Off, byte for byte as before. Tested in `remember::tests::the_noticed_in_rank_switch_keeps_the_ranked_lines_under_the_cap`, `the_noticed_in_rank_switch_keeps_the_rooms_ranked_lines`, `the_noticed_in_rank_switch_keeps_an_overall_asks_newest_per_day` and `the_noticed_in_rank_switch_keeps_told_meanings_free_places`. Not measured on a lamp yet.
- **The day a told line was said (always on):** the note before the told lines (`remember::HITS_TOLD_SAID_DAY_NOTE`, `remember::HITS_JOURNAL_SAID_DAY_NOTE`, with `PAI_MEMORY_LOOKUP_FOCUS` `remember::HITS_TOLD_FOCUS_SAID_DAY_NOTE`) also says to answer from the line's own words, and that a time in it (yesterday, tomorrow, last week) counts from the day it was said, not today. Off, every note byte for byte as before.
- **An ask about the asker themself (`PAI_MEMORY_ABOUT_ME_TOLD=on`, #9774, off unless set; on in the product with `PAI_MEMORY_ABOUT_ME_NARROW` below, #9774's switch-on):** "what do you know about me?", "who am I?" and "sum me up" left no content word after the stop words (or only "sum"), so the turn's hits searched nothing, or only "sum", and the answer came from a thin note, though the asker's nightly summary (#9395) and profile lines were kept (8 Dec, 30-day run 2: of the 21 owner refs never in a lookup, 3 were from one "what do you know about me?" and 3 from one "sum me up", memory-builder `score-v2/NOT-FOUND-1208.md:14-15`). With the switch, `remember::turn_hits_told` checks first whether a turn from someone placed asks about themself, with a Vietnamese yes/no frame "có … không" taken off first ("bạn có biết gì về tôi không?" as "bạn biết gì về tôi", `remember::without_yes_no_frame`) (`remember::asks_about_me`: a phrase of `ABOUT_ME_PHRASES` as whole words, "about me", "who am I", "sum me up", "what do you know about me", "describe me", "bạn biết gì về tôi", "tôi là người thế nào"; or words with no content word, `hit_words`, beyond the asker's own name as the eyes know it). If so, in place of the search, it sends one memory request, `about_me` in the asker's own scope (`docs/memory-days.md`), within the hits bound (`remember::hits_within`), and tells their current nightly summary ("- Who they are: …", cut to fit) and up to 6 of their active kept things, preferences and profile lines, newest first, each cut to 160 characters with when it was said (a `fact` line without it, below, and every preference or profile line without it too, whatever its words, as no word of it is checked: pai-memory gives an observation's `category`, and such a line lasts as a fact does; on the cor17y8 "what do you know about me?" ask, kit-corpus17f out-rowbatch-2132451536 request 51, the 24 profile lines' when-said, about 40 bytes each, cut the note inside the facts, so no thread line was told, the self-introduction "I'm Cormac, I'm an engineer on a ferry" among them, which the night filed as a thread; replayed on the ids dumps of the 5 cor17y8 overall asks that reach the about-me note, cormac, dagny, june, kwame and saoirse (every fact counted, a line reached when it or a line made from it is told; memory-builder `bench-offline/miss1215/aboutme-when-sim.py`, variants `now` and `now-nowhen` in `aboutme-when-sim.txt`), 6 of their 15 asked lines reached the note before and 12 after, and the asks with all 3 asked words in told lines went from 1 of 5 to 2 of 5 (june, dagny), within the same 4,096 bytes; a kept thing and a thread line keep their when-said), under `remember::ABOUT_ME_NOTE` and closed with `HITS_OWN_NOTE`. The note (357 bytes, was 216) asks the model, when asked what it knows about them, to name the concrete things, their work, family, pets and pastimes, with their names, in a few sentences, never a vague summary or a list: told "use what fits, never list them", it left the asked things out of both te1211e about-me answers: priscilla's named "a little firm on Calder Street" but not her job, nor the cat Clementine its note held, and rafael's named his family but not chemistry, the midwife or the bass (kit-corpus17f out-rowbatch-1332594352 request 42, out-rowbatch-1522414352 request 85). The whole note is at most 4,096 bytes (`remember::ABOUT_ME_BYTES`, the told search's budget); a summary that fills it leaves no room for the lines. Nothing found, nothing told. Never the room's or another person's: the memory answers only a known person's own scope, and a turn nobody placed is as before (no `about_me` asked); with `PAI_MEMORY_UNPLACED_SOLE_OWNER` (off in the product) the second route's worker counts the sole owner as placed, so that turn is told the owner's. Read by the second route's worker, to which the coordinator passes it. Off, the hits byte for byte as before. Tested in `remember::tests::about_me_asks_are_its_phrases_or_no_content_word`, `an_about_me_ask_tells_the_askers_summary_and_lines_only_with_the_switch`, `an_unplaced_about_me_ask_gets_nothing_new`, `the_about_me_note_keeps_its_bytes`, `a_yes_no_framed_vietnamese_about_me_ask_is_a_whole_one`, `the_about_me_lines_are_shown_as_the_kept_hits_are`, `an_about_me_fact_line_is_told_without_when_it_was_said`, `an_about_me_preference_or_profile_line_is_told_without_when_it_was_said`, `an_about_me_profile_line_with_a_time_word_is_still_told_without_when_it_was_said`, `the_self_introduction_thread_is_told_after_the_profile_lines_and_facts`, `summaries::tests::about_me_gives_the_persons_own_summary_and_newest_lines_only`, `about_me_gives_only_kept_preference_and_profile_lines_with_their_kind`, `about_me_threads_adds_the_persons_newest_thread_lines_after_the_others` and `about_me_threads_adds_the_persons_newest_fact_lines_before_the_threads`. Its ROW at 3c91c88d51 on art 1208k was FAIL, acted on 5 asks, acted HEARD p90 +982 ms over n5/5 (memory-builder `score-v2/PR-ROW-1208k.md:116`), then NOT-COVERED under the answer-cut rule (`score-v2/ANSWER-CUT-FLIPS.md:3`); its ROW of record is the 1211 night's (on vs off). Its kept things are shown as the turn's kept hits are (`remember::told_as_shown`, with `PAI_MEMORY_REPLACES`), so a correction or a bare forget after them can name one; a preference or profile line never is, as the memory replaces only a kept thing (the `about_me` answer gives each line's `kind`).
  - **Narrowed, and beside the search (`PAI_MEMORY_ABOUT_ME_NARROW=on`, off unless set, on in the product; BOUNDS-AUDIT 8 Dec item 4):** on the 1208f ON corpus runs the rule above fired on every "Hey Lamp, are you there?" (no content word: 10 to 39 turns a run, each told the same summary and 6 ids with no search; memory-builder `score-v2/BOUNDS-AUDIT-1208.md:25`), and on "who am I crewing for in the regatta?" ("who am I" anywhere), where no search ran, so the line that answered it was never told. With this switch as well, an ask counts only when it is about the asker as a whole (`remember::asks_about_me_whole`): it names them (a phrase of `ABOUT_ME_PHRASES` as whole words, "myself", or their own name) and has no content word beyond those words. A greeting names nobody; a question with words of its own is searched as ever. And the about-me note is told as well as the turn's search (`remember::turn_hits_searched`), before its note, never in place of it (`remember::about_me_and_searched`: counts summed, the kept ids of both told, the journal's count and ids the search's; a kept thing both have is told once, the search's). It costs a second request, only on such an ask: `about_me` and then the search, each within the hits bound, so such a turn can wait twice that bound (120 ms at the product's 60 ms) before the model is asked. Read by the second route's worker, to which the coordinator passes it. Off, `PAI_MEMORY_ABOUT_ME_TOLD` byte for byte as before. Tested in `remember::tests::a_whole_about_me_ask_is_one_that_names_the_asker_and_nothing_else` and `a_narrow_about_me_ask_adds_to_the_search_and_never_fires_on_a_greeting`. Measured with `PAI_MEMORY_ABOUT_ME_TOLD` in the ROW above; its ROW of record is the 1211 night's.
  - **Up to 24 lines (`PAI_MEMORY_ABOUT_ME_MORE=on` in pai-memory's environment, #9388, off unless set; on in the product, `pai-memory.service`):** `about_me` answers up to 24 lines in place of 6, newest first, so the first 6 are the same; the note still stops at its 4,096 bytes and cuts only the tail. Newest first, the lines from the first things a person told about themselves (their job, their family, what they play) come last. On the three 1208k corpus store dumps (kit ids dump at put-back) a person held 11 to 21 such lines, and the early-story lines sat at ranks 4/5, 8, 9/10, 15/16 and 17 (memory-builder `score-v2/ABOUTME-FIX.md:46-47`); 12 lines never reach 15/16. Replayed on two of those dumps with their real summary and line bytes, the note told all 11 lines (2,773 of 3,735 bytes) and all 19 (3,448 of 3,735; `ABOUTME-FIX.md:63-66`). The note's 3,594 bytes of room (3,735 before its wording asked for the concrete things, below) held about 17 lines of 160 characters with their when-said, and about 9 beside a 1,748-byte summary; now only kept lines and thread lines keep their when-said (#9774, below), so more fit (dump 1114's, memory-builder `score-v2/FIX-9395.md:53`), so the 24 reach the tail only when a person's lines are short. Off, byte for byte as before.
  - **Fact and thread lines too (`PAI_MEMORY_ABOUT_ME_THREADS=on` in pai-memory's environment, #9774, off unless set; on in the product, `pai-memory.service`):** `about_me` also answers up to 12 of the person's own `thread` observations, newest first, after its kept, preference and profile lines, so the note's byte cut takes them first. The night files much of what a person tells about themselves (their job, their pet, what they run on the side) as a thread, never as a profile line, so `about_me` could never tell it: on the 13 about-me asks of the 1208m ON arms (ids dumps), 17 of the 41 asked lines reached only a `thread` line and none sat past the 24; with up to 12 thread lines straight after the 24 (threads only, before the facts below), 33 of 41 are in the answer, and all of an ask's lines for 7 of 13 asks (2 without; memory-builder `score-v2/aboutme14/sim2.py`, `why.py`); beside a 1,500-byte summary (those runs had none) 25 of 41 and 5 of 13, with each when-said as the lamp writes it (`sim3b.py`; sim2's flat 22 bytes a line gave 31). Before the threads it also answers up to 24 (`summaries::ABOUT_ME_FACT_LINES`) of the person's own nightly `fact` observations they said with no end day (strength `said`, no `expires`, and its own words read as said by `strength::Strength::of`, the check every read path labels a line with, so a fact the night filed `said` that reads "might move to Hue" or "will start piano" is left out too, before the cap of 24; never a `plan`, a `maybe` or a fact valid until a day, which would be told as settled, with no label), newest first, as kind `fact`, and the voice tells a `fact` line without when it was said (a fact lasts; on the te1211e asks below the when-said took about two thirds to three quarters as many bytes as the line text, 926 vs 1,408 and 1,309 vs 1,727), so the byte cut takes the threads first, then the facts. On the same 1208m asks with the facts first (every active fact counted, as the dumps hold no strength: the worst case for threads; each when-said as the lamp writes it, `aboutme-facts/sim.py`'s validated model), 30 of 41 asked lines are in the answer and all of an ask's lines for 6 of 13 asks at the note's 3,594 bytes of room (33 and 7 with threads straight after the 24), and 22 of 41 and 2 of 13 beside a 1,500-byte summary (2,094 bytes of room; 25 and 5 with threads straight after; memory-builder `score-v2/aboutme14/sim3b.py`, `sim3b.txt`): the facts take room the threads had, more so once a nightly summary is present. The nightly summary is not on in the product today. On the te1211e about-me ROW on Alex (art 6618e66b9f, kit-corpus17f out-rowbatch-1332594352 priscilla and out-rowbatch-1522414352 rafael, ON arms) the note told 24 and 34 lines, using 2,406 and 3,138 bytes of the note's room for lines (1,408 and 1,727 of them line text, the journal's `bytes_told`): every preference, profile and kept line and the 12 newest threads, but none of the person's 31 and 28 active facts; the asked job, family and band lines (accountant, son studying architecture; chemistry teacher, wife a midwife, plays bass) were in facts or in threads past the 12 newest (the ids dumps' source links), and both answers left the asked things out: priscilla's named "a little firm on Calder Street" but not her job, and rafael's named his family (Mateo, Sofi, Lena) but not chemistry, the midwife or the bass. Replayed on those two dumps with their line bytes (no text is stored; the replay gives the lamp's own told ids and bytes for both asks as they ran; memory-builder `score-v2/aboutme-facts/sim.py`, `priscilla.txt` and `rafael.txt`, row `A0/24`), the note reaches the asked exchanges 6 of 6 with facts, against 5 of 6 without (priscilla 2/3 → 3/3, rafael 3/3 → 3/3, by exchange: without facts 4 of them only through a profile line from the same exchange, and none of the asked fact lines themselves was told; with them, those fact lines and the newest thread, the cat's name) in 46 and 47 lines, using 3,587 and 3,503 of its 3,594 bytes of room for lines. Threads past the newest 12 are still not told (priscilla's job and architecture threads reach the note only as facts). That counts every fact: the dump holds no strength or end day, so it cannot leave out a `plan` or `maybe`. Leaving some out cannot lose a target line that stays: with every fact and no cap of 24 (row `A0`) all of them still fit, and the lines told with fewer facts are a subsequence of those, so each line ends no later. The target facts restate what the person said of themself ("I'm an accountant", "I teach chemistry"), which the night files as `said` (`voice::nightly_prompt`: A "plan" or "maybe" is not done or booked.); not measured. Tested in `summaries::tests::about_me_threads_adds_the_persons_newest_thread_lines_after_the_others`, `about_me_threads_adds_the_persons_newest_fact_lines_before_the_threads` and `remember::tests::an_about_me_fact_line_is_told_without_when_it_was_said`. Off, byte for byte as before.
- **A dated time word is the day meant (always on):** with the said-day note, the three said-day notes' rule that a time in a line counts from the day it was said reads `remember::TOLD_DATED_DAY_TIME` instead: a day in brackets after a time word ("yesterday (Fri 4 Dec)") is the day it meant, counted from the day it was said, and is not counted again; a span in brackets is that span; today or tomorrow is said as such (`FACT_DAY_RULE` unchanged). A recall answer (`answer_for`, `days_answer`) whose `heard` or `you_said` had a time word dated carries `dates`: `remember::TOLD_DATED_RECALL_NOTE`, the same rule. A bracket is only as right as `PAI_TOLD_DATES`'s reading: week phrases keep #9377's reading (#9959: "a week tomorrow" is dated as tomorrow, 7 days early; "a fortnight on Friday" as the coming Friday; "two weeks today" as today), and "next <weekday>" said on or after that weekday is dated 8 to 14 days on unless `PAI_NEXT_WEEKDAY_NEXT_WEEK` is on. Off, or without `PAI_TOLD_DATES`, every note and recall answer byte for byte as before.
- **The journal:** one line a turn, `request N: memory told|had nothing told in M ms (theirs|the room's) hits_told=H bytes_told=B hits_path=speaking|face|room hits_turns_speaking=S hits_turns_face=F hits_turns_room=R hits_whose=person-N|room hits_today_told=T bytes_today_told=D`, with no names, ids or words: `H` kept things told and `B` bytes of their text as told (each cut to 160 characters), both 0 when nothing was told, so a day's disclosure adds up from the journal (#2510 take 1 c, `remember::hits_journal_line`); `hits_path` the rule that chose the turn's scope (`remember::HitsPath`), and `S`, `F`, `R` the turns told something by each rule since the voice started; `hits_whose` whose memory was read: `room`, or the person's slot for the day, `person-1`, `person-2`, … in the order each is first seen that day, never a name or the person id (an unsalted hash of the name, `known::person_id`, so a list of names would find it; the first builder's P2 on #5315), the id-to-slot map kept in the voice's memory only and never written; and `T` and `D` the kept things and bytes that memory has told in hits today, a running total kept in the voice's memory only, slots and totals begun again at local midnight in the lamp's zone and at a restart (`remember::HitsDay`, C4), so the disclosure budget (C9) can be read off the journal. A line read by the face fallback also says `memory's hits may read their scope, all else the room's (PAI_SECOND_MEMORY_HITS)` when it is judged.
- **Tests:** in `remember::tests`, `a_vietnamese_kept_thing_is_found_with_or_without_its_accents`, `english_hit_words_are_as_before_but_the_memorys_common_words`, `vietnamese_function_words_alone_are_never_a_hit`, `unaccented_function_words_find_no_accented_kept_thing`, `search_common_is_the_memorys_own_list` (the voice's mirror of `search::COMMON` held to the memory's own source), `the_journal_line_counts_what_was_told_and_never_says_it`, `the_hits_line_says_a_days_slot_never_a_person_id` and `the_hits_switch_is_off_unless_exactly_on`.
- **Each turn told by its own scope (always, since 11 Dec):** the scope comes from the request's own lease, never the sticky session's person, in this order (`worker::hits_whose_by`, `worker::hits_of_lease`; the memory owner's order of 4 Nov):
  1. **Seen speaking (`hits_path=speaking`):** the lease kept as a person's, with `PAI_PERSON_SCOPE_SEEN` only when their own face was seen speaking the line (the same reading keeps, recall and the person's context use, #3437; it gets better with #4950's steadier speaking read).
  2. **The face in view (`hits_path=face`), the accepted fallback:** the line narrowed to the room for want of a face seen speaking it, *no* face at all seen speaking it, and the admitted person's own known face the only face in view through the line, by the one-face keep's count (`SpeakingFaces::one_face_in_view`: tracked in at least three of the eyes' looks, no look with any other face; no looks is not alone) (`ScopeLease::fall_back_to_face_for_hits`, `ScopeLease::hits_by_face`): the face in view and the person the turn was admitted for agree. A second face in view, even silent, keeps the hits the room's: a guest sitting there would hear the first person's kept notes (the first builder on #5272). Only the hits read it; the line's scope, context, keeps, recall, forgets and a yes stay the room's. Any later narrow (another voice heard as it is judged, `PAI_PERSON_SCOPE_ONE_FACE`; another person's words joined, `PAI_ENDPOINT_PAUSE_JOIN`) takes it back.
  3. **The room's (`hits_path=room`):** nobody named, or someone else seen speaking it. A face seen speaking the line that isn't the known person's, a stranger's or another known person's, is speaking evidence that someone else said it: the silent face's scope is never read, and the hits are the room's, as every other read of that line is (the owner accepted the fallback only where nothing was seen speaking).
  4. **Nothing:** a revoked request.

  A line carried as a person's conversation going on (`PAI_CONVERSATION_CARRIES`, a held scope) is told no hits, as before. Tested in `worker::tests::a_turns_hits_go_to_the_face_seen_speaking_then_the_face_in_view_then_the_room`, and on the engine in `person_scope_seen`'s `a_line_seen_spoken_by_a_gets_as_hits_with_b_silent_in_view`, `a_line_with_one_silent_known_face_and_no_speaking_evidence_gets_the_faces_hits`, `a_line_seen_spoken_by_another_face_never_gets_the_silent_known_faces_hits`, `a_line_with_no_known_face_in_view_gets_the_rooms_hits` and `a_second_silent_face_in_view_keeps_the_hits_the_rooms`; the journal line in `remember::tests::the_hits_line_says_its_path_and_counts_each_path`; also `a_line_another_face_spoke_is_the_rooms_and_the_known_faces_stays_theirs`.
- **Without a lease:** the face-and-session rule above (`hits_path=face` for a person's, `room` for the room's).

### A don't-know recalls first (always on, task C57)

On lamp-06c1 on 30 Oct the lamp answered only 1 to 2 of 15 questions about things the person had asked it to keep, after #4522 told the model to call `recall` before saying it doesn't know. The rest were "I don't know" or "I'm not sure" with the answer kept. With the Days memory, the second route checks such a reply in code (`crate::dont_know`):

- **Which lines:** a spoken line that names the person asking (`dont_know::about_themself`: "my", "me", "I", "tôi", "mình" …), not one held only by a face's gap, in a turn that has not called `recall` itself. Once a turn, never in its last round. Never a line carried into a conversation going on (`PAI_CONVERSATION_CARRIES`): no face was seen speaking it, and an off-camera guest beside the person looks the same (Heron's P2 on #5508), so on lamp-06c1 on 5 Nov (S14) "what time is my yoga class?", carried, stays a don't-know.
- **Which replies:** one with a don't-know anywhere in its first sentence (`dont_know::opens_dont_know`: "I don't know", "I'm not sure", "I don't remember", "I don't have a …", "I can't tell you", "that's not something you've told me", "nothing about … has been kept", "you haven't told me", "tôi không nhớ", "bạn chưa nói" …). Phrases common in other replies count only with what follows them (`dont_know::QUALIFIED`): "I can't tell you" before "a", "your", "what" …, never "I can't tell you how glad I am!"; "nothing about" with a kept/told/remember word later, never "nothing about it to worry about"; "I don't have a/any …" with "you", "your" or a kept/told word later, never "I don't have a favorite myself"; "mình/tôi/em không có", "chưa có gì về" with "bạn" (Thirteen's P2 on #5508). A first sentence ends at any ".", so "Dr." or "3.5" decides it early, as no don't-know. "Your goldfish — I don't remember that." is one; "Denver — you told me your brother lives there." is not. On lamp-06c1 on 5 Nov (S14) the opening-only match caught one don't-know in seven. The first sentence is held until it ends (at most 200 characters), so its last word is whole.
- **The search:** the moment a don't-know is known, the person's own kept things that share the line's words, read as memory's hits read them (`remember::hits_note_counted`, the newest 16 KB of the kept list, within the hits bound, 400 ms in the product, 60 ms unset), off the worker's runtime.
- **Whose:** only the request's own person (`worker::dont_know_whose`): its lease's person, or without a lease the face and the session's person agreeing. Never the room's, never a line another face spoke (narrowed to the room), never a revoked lease, and never the face in view alone, the hits' accepted fallback (#5272).
- **Found:** the don't-know is not said, and the model is asked once more with `dont_know::NOTE` and the kept things found (at most three, each cut to 160 characters, told as the person's own). A second don't-know is said as it comes.
- **Nothing found:** the held words go on as they came. With `PAI_MEMORY_DONT_KNOW_RECALL_TOOL=on` (off unless set, #9390), the `recall` tool's own recall runs once first (`remember::dont_know_recalled`: the line as its words, through `run_for_guarded` as a model's `recall` call runs), for the same person by the same rules, within its own bound, `dont_know::DONT_KNOW_RECALL_WITHIN` (300 ms; `PAI_MEMORY_DONT_KNOW_WITHIN_MS` sets it, 20 to 1,000 ms or `hits` for the hits' own bound, read once by `dont_know::recall_within`, BOUNDS-AUDIT 8 Dec item 6), apart from the hits' bound (400 ms in the product, 60 ms unset; on lamps the hits alone take 15 to 60 ms) and spent only on a held don't-know the hits found nothing for. Only the person's own found things (marked `theirs`) are told, never the room's the recall adds; with some, the model is asked once more with `dont_know::NOTE` and them, as for hits; with none, or out of time, the held words go on as they came. It is no memory turn of the person's (Seventh's notes on #9676): "that" for a bare forget, the last write done and the session's shown and linked things take only the person's own things it told, never the room's it left out, and nothing changes when it told none. The hits lookup is a narrow word match: on the synthetic memory corpus the model said "I don't have that" with no `recall` call over facts a recall finds. Journal: `recall run for a don't-know in N ms within_ms=B (theirs) found=…`, B the bound. It adds up to that bound, 300 ms unless set, only on such a don't-know (the pooled p90 bar is +300 ms). Lamp check: the memory corpus kit. Tested in `dont_know::tests::the_recall_tool_runs_only_when_on_and_the_hits_found_nothing`, `second_provider::tests::dont_know::a_dont_know_the_hits_miss_is_asked_again_with_what_recall_finds` `remember::tests::a_dont_know_recall_tells_only_the_persons_own` `remember::tests::a_slow_dont_know_recall_past_its_bound_is_nothing` and `dont_know::tests::the_dont_know_recall_bound_reads_its_setting`.
- **Latency:** a reply that isn't a don't-know waits for its first sentence's end: on lamp-06c1 a whole reply streamed 140 to 210 ms after its first words (S14, run 15:08: requests 58, 60 and 74), so the first sentence adds at most about that to the first audio, only on lines about the person. A don't-know with nothing found waits for the search (the hits bound at most, 400 ms in the product; 3 to 4 ms on a 200-thing kept list, `hits_note_latency_on_a_200_entry_kept_list`). A don't-know with a find adds the search and one chat round, as a `recall` the model called would.
- **Journal:** `its reply opens with a don't-know; the person's kept things were found: not said, asked again with them in N ms (…)` (the parenthesis names the old switch), or `… had nothing for its words: said …`, and a `memory searched for a don't-know` line with the counts (kept out of the hits' per-path counts). Counts only, never words.

Always on; it was on in the product (`deploy/product/pai-voice.service`) by the memory owner's call on 5 Nov, after lamp-06c1 said "I don't remember any holiday plans" that morning without calling `recall` (C56). Tested in `dont_know::tests`, `second_provider::tests::dont_know` (S14's lines), `second_provider::tests::person_scope_seen::a_carried_lines_dont_know_searches_nothing_of_theirs` and `worker::tests::a_dont_know_recalls_only_the_requests_own_persons_kept_things`.

### The nightly pass (`PAI_MEMORY_NIGHTLY=on`, extraction plan C, step B)

The memory owner's extraction plan C, step B (3 Nov): a nightly model pass
that fills Days with episodes, facts, profile lines and what is ahead (and,
each behind its own switch, patterns and feelings), from what a known
person said in a day. pai-memory has no network, so the voice runs the
night (`nightly.rs`), its night runner adapted from the Tiers night (#5000,
credited) and ported to Days. On in the product, with patterns and feelings, by
the memory owner's call on 5 Nov. Days checks each item alone: a bad item is
dropped and counted, the good ones are kept (where Tiers threw the whole
night away).

- **When:** 03:00 to 06:00 local, after 20 minutes with nothing heard and
  no line handed on (`nightly::stir`), with the privacy slide open and told
  within the last second (`nightly::privacy`). One thread of its own,
  looking every minute; nothing on a reply's path. The quiet is
  `PAI_MEMORY_NIGHTLY_QUIET_S` when set, whole seconds from 60 to 14400
  (Leo, 3 Dec: a row proves the pass starts by itself in minutes); any
  other value is said once and the 20 minutes hold. The journal's
  `nightly on` line says the quiet in use, in seconds.
- **Who:** only a known person's own scope (`p-` and 16 hex,
  `pai_msgs::known::is_person_id`), never the room, a rules scope or a
  guest. At each minute's look after someone spoke or a line was handed
  on, the person the eyes know at the lamp (`known_faces`) is noted for
  that day (the memory's writer runs in the route workers, not the night's
  process); a day before today, within 3 days, at most 32 person-days
  held, in memory only. Days itself gives only that person's own records
  with their own words.
- **Any quiet window (`PAI_NIGHTLY_ANY_QUIET=on`, #9396, Leo's proposal;
  off unless set, on in the product (#9674)):** the hours are dropped. At
  any hour, once a day has ended, the first look where the
  quiet (20 minutes, or `PAI_MEMORY_NIGHTLY_QUIET_S`), the slide and the budget hold runs the pass; the budget (16
  calls, 1 MiB, 200k tokens) is counted per local day with the same caps,
  and weekly chapters follow the same gate. From the night thread's
  first look the voice asks Days `nightly_pending {days_back:3}` (the
  known persons' days with exchanges that no nightly apply has reached,
  ids and days only, never words; `memory-days.md`) and merges it into the
  list, so a restart or an update before the pass loses no day. With no
  answer (Days not listening yet, at boot) it asks again at each later
  look, until `ok:true`; an older pai-memory answers `unknown_op`, and
  the list is this run's, as off. The nobody-at-the-desk gate is
  not wired yet: `PAI_DESK_OWNER_HOLD` (#9372) has merged and is on in the
  product (#9390), but the pass does not read it, so a pass may run while
  someone sits quietly at the desk (a marked hook in `nightly.rs`), and
  this switch is on in the product (#9674) with that gate unwired. Off,
  byte for byte as before.
- **What is sent:** `nightly_prepare {person, day, after_id}` (with
  `knowledge:true` for the owner's days while patterns are on, "Habits over
  nights"); the
  prepared `input` goes to the relay's DeepSeek (thinking off, the client
  the voice's replies use) as quoted data after the prompt in
  `nightly_prompt.rs` (the contract's lenient schema; only what the person
  said; point at record ids, never quote; empty is fine; no guesses about
  health or feelings unless stated); the reply, read as one JSON object, goes
  back as `nightly_apply {person, job, patterns, feelings, proposal}`. A day
  with `more:true` is asked again after its last record id.
- **Switches passed through:** `patterns` is `true` only with
  `PAI_MEMORY_NIGHTLY_PATTERNS=on`, `feelings` only with
  `PAI_MEMORY_NIGHTLY_FEELINGS=on`; off, the prompt names neither and Days
  drops them (`off`).
- **Bounds:** at most 16 calls, 1 MiB of prompt and reply and 200k tokens a
  night (the relay's `usage`, else a token a byte; a call whose reserve
  does not fit is not made), 60 s a call, a reply at most 60 KiB, and an
  apply line within Days' 64 KiB (else an empty proposal).
- **Yielding:** speech heard, a line handed on, or the slide closing drops
  the call in flight within 20 ms and applies nothing; the day is asked
  again after the next quiet. A timeout or an unread reply is applied as an
  empty proposal (with `PAI_NIGHTLY_RETRY_ONCE`, on in the product, only
  at the second failure: below), which closes the job with nothing kept, so
  nothing is retried in a loop. A refused prepare lets that day go.
- **One more try (`PAI_NIGHTLY_RETRY_ONCE=on`, off unless set, on in the
  product with the memory stack, #9390; #9378):** a
  day's call that timed out or whose reply did not read is not applied at
  once: like a call stopped by speech, nothing is applied and the day waits,
  and Days gives the same job back at the next look that finds the lamp
  quiet with the slide open. That second call counts against the same
  night's calls, bytes and tokens (spent, it waits for the next night). A
  second failure of the same job applies it empty and closes it, as with the
  switch off; there is never a third call. The count is per job and in the
  voice's memory only: a restart forgets it, with the pending days. The
  journal has one line a retry, counts only (`nightly: the model's call timed
  out; asked once more after the next quiet; tonight C of 16 calls, …`).
  Weekly chapters are not retried. Off, nothing changes, byte for byte.
- **The journal:** one line a step, `nightly: applied, accepted N (kind n,
  …), dropped N (…), reasons …; tonight C of 16 calls, …`: counts per kind
  and drop reason only, never a word of the day, the proposal or a
  person's id.
- **Probe:** `pai-voice probe-tools PROVIDER_CONFIG SECOND_CONFIG [RUNS]
  --nightly` runs one pass for a made-up person on a made-up day (12 lines)
  through the relay. With `PAI_NIGHTLY_MEMORY` naming a pai-memory binary
  with the nightly ops, it starts that binary on a fresh folder of its own
  (never the lamp's memory), made 0700 whatever the umask (C108: pai-memory
  refuses a store folder others can enter), writes the day and prints Days' accepted and
  dropped counts per kind and the reasons; without it, the model's proposed
  counts per kind. With `--socket PATH --person ID [--day YYYY-MM-DD]
  [--chapters --week MONDAY]` after `--nightly`, it runs the voice's own
  night instead against the pai-memory on that socket, for that person's
  past day (the night's clock at the next day's 03:30 local) and then that
  week's chapter (the Monday after it, 03:30), and prints counts and job
  ids only (second-voice.md, "One nightly pass through the relay"). Its
  `nightly_apply` and `weekly_apply` write into the memory on `--socket`,
  so that is a scratch pai-memory on a staged copy of a store, never the
  lamp's live memory: it applies past nights, so on the live memory what
  it keeps would land in a real person's memory beside what the lamp's own
  nights kept.
- **Tests:** `nightly::tests` (the hours, quiet and slide; people and days;
  batches; the call, byte and token caps and a new night; speech and the
  slide during a call; a timeout and an unread reply; one more try after a
  failure, closed empty after a second, within the caps; the switches passed
  through; counts-only journal; with any quiet window: a missed night at a
  daytime quiet window, never while someone talks or the slide is closed,
  the per-day budget, a restart rebuilt from Days, an older memory's
  `unknown_op`, and off unchanged) and `nightly_prompt::tests`, against fixed
  Days answers as the contract has them (the memory side is a separate
  pull request).

### Each person's own (#764)

When the voice has eyes that remember faces (`PAI_EYES_WHO_SOCKET`, the
worker's `--who-socket`), it reads who of those people is at the lamp from
the eyes' known file beside that socket, counted only while it is under
3 s old ([eyes.md](eyes.md#who-is-there)). Both clients, legacy and Days,
then use that person's scope:

- **The person id** is `p-` and the first 16 hex digits of SHA-256 of the
  lower-cased name (`remember::person_id`): "Minh" is `p-be9688998f085098`.
  It fits `[a-z0-9_-]{1,32}`, so no name is ever in a path or a log line.
  The name itself stays between the eyes and the voice.
- **One id through a rename** (`PAI_MEMORY_STABLE_ID=on`, read by the
  eyes and the voice; off unless set; on in the product's `pai-eyes` and
  `pai-voice` units since 4 Nov, the memory owner's yes after lamp-0c4e's
  rename to an empty memory (#4710); #2176 row 3; `pai_msgs::known`).
  Off, a rename (`replace`, A to B) moves the person's memory: B's scope
  is `person_id("B")`, and what they told the lamp as A is left under A's.
  With the switch, the eyes give each person a memory id when first
  remembered and keep it in `people.json` (`id`) through every later
  remembering and a rename, which carries A's id to B; the known file
  holds it on the line after the name ([eyes.md](eyes.md#who-is-there)),
  and the voice keys their memory on it (`known_faces::person_of`, the
  one resolver every scope goes through; a file of the name alone is
  `person_id` of the name, as before). **Nobody's memory moves:** a new
  person's id, and that of anyone remembered before the switch (no `id`
  yet), is exactly `person_id` of their name, written the next time their
  record is written. **Two people never share one:** a new "Minh" after
  the first Minh was renamed is given Minh's id with `-2`. **Ids already
  held go first:** as the file is read, every id a record holds is kept
  (of two with one, the earlier keeps it), and only then is each record
  without one given `person_id` of its name or the lowest free `-N`, so a
  record from an older build never takes a later record's id. **One
  switch, the voice follows the eyes:** the voice uses an id only when its
  own switch is on and the eyes give one (an id line in the known file);
  when the two differ (on here and no id, or an id and off here) it uses
  no ids, `person_id` of the name, and says so once in the journal
  (`pai-voice: ... memory uses no ids`, no name and no id). The eyes'
  answer to a forget says the id (`"id"`), and the app's remove
  (`pai-cloud` `face.remove`) forgets the memory kept under it and,
  when it is not the name's own, `person_id` of the name too, each with
  its `r-` rules, so whichever the voice keyed on, nothing of the person
  is left half-removed. `person_id` of the name goes only when the eyes'
  answer says it is free (`"name_id_free":true`, #2330): no other person
  they keep holds it. "Lan" renamed "Mai" keeps `p-` of "Lan"; when a
  later "Minh" renamed "Lan" is removed, only `p-` of "Minh" and its rules
  go, and Mai's memory and rules stay. pai-cloud can't know the voice's
  switch, so the eyes' word alone decides; with the eyes on and the voice
  off in that chain, memory the voice kept under the removed person's
  name stays, which is the safe side. With no id said, the name is the
  only key, and it goes. An older build of the eyes reads past `id` and its next
  save drops it: a renamed person's memory is then under the old name's
  id until the switch is on again with this build.
- **`remember`** and **`forget`** go to their scope: `forget` removes the
  last thing *they* asked to keep, and nothing of the room's.
- **`recall`** (and Days' `search`) asks their scope first and then the
  room's, one after the other inside the same 1.5 s. The room is asked for
  the entries and bytes of text their answer left of the usual six and
  2,400, and not at all when theirs filled them, so an answer is no longer
  than before. Their entries come first and carry `"theirs":true`. With
  none of theirs and some of the room's, the answer's `own` says so
  (`remember::OWN_NONE`, #11510). Either part not answering is a memory
  that did not answer.
- **Each exchange** keeps the person scope already stored in the conversation
  thread when that exchange was created. Finishing a request or flushing a batch
  does not look at the current face again: A's exchange stays A's after B appears,
  and a room exchange stays in the room. Both legacy and Days writers receive
  each exchange's own scope; keep/forget exclusions remain request-specific.
  This preserves the existing thread attribution, not a newly authenticated
  speaker identity at request admission. With Days,
  an exchange links only that person's sources, because the store numbers
  and links records within one person; a different person at the lamp ends
  the conversation being collected, which is sent to `conversation_end` in
  its own scope.
- **What was said before the face was known** (`PAI_MEMORY_EARLY_WORDS=on`,
  with Days, the Live route only; off unless set; #2176, 5a;
  `crates/voice/src/early_words.rs`). The eyes take a few seconds to know a
  face, and what is said until then is the room's: on lamp-4ace a
  conversation began the room's at 11:30 and became the owner's at 11:35,
  its first part left in the room. With the switch, when the Days writer's
  conversation began the room's and its next exchange is one known
  person's, before the conversation ended (45 s idle or an end), the room
  exchanges and the things kept in that conversation are moved to that
  person's scope by the memory's `adopt` ([memory-days.md](memory-days.md#request-contract)),
  on the writer's thread, never a turn's. The conversation then goes on as
  theirs: its end sends the moved exchanges with theirs, and the provider
  context's sources for them become theirs.
  - **Only when nobody else could have said them.** The Live route reads
    the eyes' `humans/faces/tracked` with the known file, twice a second.
    Nothing moves when, from the conversation's first words (a thing kept
    first: the 45 s before it) to that moment, any look had two faces or
    more, more than one face track id was seen, a face had no readable
    track id, another known person was named, or any moment was not looked
    at (the camera not allowed, no look fresh within 2 s, two looks more
    than 2 s apart). Two people known one after the other is another face
    too. Each face is told apart by its passing track id (`Face.id`, the
    same while it stays in view), so one unknown face that leaves and
    another that sits down, never both in one look, is two faces: nothing
    moves. The limit is the other way: a track id can't be re-identified
    after a gap over 2 s, and the same person who leaves and comes back has
    a new id, so a gap, or their own return, means no move.
  - **Never another conversation's or another worker's.** Only the ids this
    writer journalled or kept in this conversation; a conversation ended
    first, a forget, or a fresh worker tracks nothing. A refused or
    unanswered `adopt` leaves everything the room's and ends the room's
    conversation as before.
  - **The journal** says counts only: `is theirs now: exchanges=N kept=N
    moved=N`, or `stays the room's: why=another_face|cant_tell|incomplete|not_adopted
    exchanges=N kept=N`.
- **The name a face was saved under at onboarding** (always, with Days;
  the onboarding forgets report, 30 Oct). When `remember_my_face` answers
  `ok` while the walk has not yet ended "who you are" (no outcome for it
  in the onboarding file, `onboarding::who_you_are_open`), the name the eyes kept it under is kept
  as a thing of that person's own, "Their name is X.", in their scope
  (`known_faces::memory_person`, `remember::keep_name_with_face`), as a
  "remember my name" would keep it. Before, onboarding kept no name, so
  once its exchange left the chat window a recognised owner had no source
  for it but the by-default note. It runs on a thread of its own, never a
  turn's, once per person per run; a failed keep says so in the journal
  and is tried again at a next save in the step. A visitor's face saved during the
  step keeps the visitor's name under the visitor's face. It is forgotten
  as any kept thing of theirs: a forget of it, their "forget everything",
  their face's forget (with the Days memory). Only their own scope
  reads it: a voice in the room's scope or another person's never recalls
  it, and a face saved once the step has any outcome (done, skipped,
  failed, `later`: the file stays after the walk) keeps no name, by anyone
  (the Reviewer-lead's P3 on #4530).
- **What the caller said before their face was known**
  (`PAI_MEMORY_FOLLOWS_FACE=on`, with Days, the second route only; off
  unless set, on in the product by the memory owner's call on 4 Nov, where
  the voice prints are for the linked services alone
  (`PAI_SAME_VOICE_FOR=services`), so this rule reads none and only a line
  seen spoken by the caller's one known face moves; #2176; `crates/voice/src/follows_face.rs`). "My name is
  Bramble" said before "remember my face" was the room's, so a new
  session's "what's my name?" found nothing. With the switch, when a face is
  saved (`remember_my_face` answered, in a line of the room's) or known in a
  conversation that began the room's, the room exchanges and the things kept
  in that conversation that were the caller's own lines are moved to that
  person's scope by the memory's `adopt`, on the Days writer's thread,
  never a turn's. The caller is whoever said the line the face was saved
  in, or the first line the eyes knew them in. The rest stays the room's
  and is ended as the room's conversation; the conversation goes on as
  theirs with what moved.
  - **Only on a face seen saying it.** The line the face was saved or
    known in moves anything only when exactly one face was seen speaking it
    and that face is the one the eyes know now as whose it becomes (their
    known file and the face's passing id beside it, read when the move is
    weighed). Spoken off camera, by two faces, or by a face the eyes don't
    know as that person, nothing moves (`cant_tell`, or `two_faces`): a
    voice off camera while someone else's face is in view, known or just
    saved, never fills that face's memory. The line's print matching itself
    proves nothing.
  - **Only the caller's own lines.** Each line is kept at its verdict with
    its voice print (`PAI_SAME_VOICE_MODEL`, not for the services alone)
    and the faces the eyes saw speaking it (`PAI_EYES_SPEAKING`). A line with a print moves only when
    its voice is the caller's, a cosine at or over `same_voice::SAME_FROM`
    (0.70) against the saving line's, whatever face was seen: the caller's
    lips moving under a TV's voice (0.30 to 0.70) don't make it theirs. A
    line with no print (too short, said over the lamp) moves only on its one
    speaking face being the caller's. Either way it stays the room's when
    two faces or more were seen speaking it, its voice is another's (under
    `DIFFERENT_BELOW`, 0.30), its speaking face is another, or nothing
    tells: a voice between 0.30 and 0.70, a print with no caller's print to
    agree with, or no print and no face. A thing kept with no request
    known, and the older version of a correction (`replaced`,
    `PAI_MEMORY_REPLACES`), stay too.
  - **When the saving line's print is late or missing.** "Remember my
    face" is short: its print is asked for at its end and often comes after
    the turn's first output, and a line under 1.5 s
    (`same_voice::LEAST_SAMPLES`) is never printed. So the move is not
    weighed at the saving line's verdict. Once its exchange is written, the
    writer looks for its print every 100 ms (`follows_face::PRINT_POLL`) and
    weighs the move as soon as the print is in or none is coming, at the
    latest 3 s after (`follows_face::PRINT_WAIT`), or sooner when the
    conversation ends or a line of someone known comes; the prints come
    since are filled in first. What a lamp then does:
    - **The print came in time**: each line is told by its voice against the
      saving line's, as above.
    - **No print came, but another line of this conversation was seen
      spoken by exactly one face, the same face track, known now as that
      person**: that line's print is the caller's, the one most like the
      rest when there are several, and none when two of them disagree (a
      cosine under 0.70). "My name is Bramble" said on that face then
      moves, and so does a line off camera in the same voice.
    - **No print, and no such line** (the earlier lines off camera, on
      another face or on two): the caller has no print, so every printed
      line stays the room's (`cant_tell`), and only lines with no print
      whose one speaking face is the caller's move, with the saving line
      itself. "My name is Bramble" said off camera and printed stays the
      room's.
  - **A forget drops it all.** Any forget (`forget_my_face`, `forget
    everything`, or `forget` by what it is about, by id or "forget that")
    drops every line kept and any face saved before it, so a forget said
    before the saving line's exchange is written, or while the move waits
    for its print, leaves nothing to move.
  - **Prints are kept in memory only**, at most 16 lines and at most 3
    minutes each (`follows_face::KEPT_FOR`; a conversation goes on while
    its lines come within 45 s of each other, so its first lines may be
    older than 45 s when the face is known), never journalled, and dropped
    when their conversation ends or is moved, or on a forget. A line no
    exchange came of (a TV line let alone) goes at 3 minutes.
  - **Beside the other switches.** `PAI_MEMORY_EARLY_WORDS` is the Live
    route's (a lone face, every line or none); this is the second route's,
    line by line. With `PAI_MEMORY_ROOM_NOT_ASKER`, what stays the room's
    is still told as said by someone in the room; what moved is told as
    theirs.
  - **The journal** says counts only: `is theirs now: moved=N stayed=N
    (two_faces=N other_voice=N other_face=N cant_tell=N)`; `stays the
    room's: moved=0 stayed=N (two_faces=N other_voice=N other_face=N
    cant_tell=N)` when no line was the caller's; or `stays the room's:
    why=two_faces|cant_tell|incomplete|not_adopted exchanges=N kept=N` when
    the saving line can't anchor a move or the store refused it.
- **Seeing someone speak** (`PAI_SECOND_SPEAKING_FACE=on`, the second
  route only, off unless set; `crates/voice/src/speaking_faces.rs`). It needs
  each turn told and filed for its lease, as every lamp's is; a route
  without that (a test's) says "seeing who speaks is not on" and nothing
  changes. A heard
  line's scope is admitted as above, when its sound begins. When its words
  are final, before anything is told with them, one more input is read: the
  eyes' `humans/faces/tracked` (`PAI_EYES_SPEAKING=on`), looked at every
  100 ms on the worker's own thread. A face *speaks through the line* when
  it reads `yes` in at least half of the looks between the line's start and
  end (at least three looks). Each of the eyes' frames counts once, however
  often it is read, and their silence one empty look each 500 ms, so a short
  line never passes on one frame. A line under 2 s (a 0.5 s "yes" spans two
  looks) is so always the room's; with `PAI_VOICE_SHORT_LINE_SPEAKER=on`
  (off in the product, #5522) a face is its speaker only when its `yes`
  began in it (`SpeakingFaces::line_counted`): `yes` in at least half of
  the line's own looks and `no` in none, at least three looks in the 2 s
  window ending at its end (`SHORT_LINE_WINDOW`), one of the eyes' own
  looks in that window before the line, and no face reading `yes` in any
  look before it. The eyes score `yes` over their own sliding 2 s window,
  so a face that stopped talking up to 2 s before still reads `yes`, and
  that `yes` cannot be told from a speaker's: a listener's short "yes"
  right after someone else talked would come back as theirs (the
  Reviewer-lead's P2 on #5660). So any `yes` before the line leaves it
  the room's. The cost: a short line said right after anyone in view
  talked, the speaker included, stays the room's as it is without the
  switch.
  - **Only the known person's face** (its passing id is the eyes'
    `known-face`, and the known name is still the admitted person's): the
    line stays theirs.
  - **Any other face, alone or with theirs:** the line may be someone
    else's, and its lease narrows to the room (`ScopeLease::narrow_to_room`).
    The chat is told the room's note and exchanges, its memory calls run in
    the room's scope, and its exchange is filed in the room's thread, so
    the journal takes it as the room's too. A chat already begun on its
    early words (`PAI_SECOND_PREPARED`) is dropped and asked again. The
    answer is not held up, and the narrowing is one way: nothing widens a
    scope again. Both faces speaking narrows on purpose (Third on #2008):
    at worst the known person's own line loses their context once.
  - **No face,** or too few looks: nothing changes.
  - **Nothing new is kept:** the looks are passing ids and states, in memory
    only and dropped after 30 s, and each reading is used for its line and
    gone.
- **The session note**, for a session opened while someone is known: the
  room's note, then what they asked to keep. Legacy reads theirs then, in
  300 ms at most; Days opens a second frozen snapshot in their scope within
  the same 300 ms, and the session is told the first is the room's and the
  second theirs. Theirs missing leaves the room's note as it is.
- **What the model is told.** The functions' descriptions are fixed at
  session setup, while people come and go within a session, so they still
  say "You cannot tell who is speaking". The note told when someone known
  is recognised ("The person at the lamp now is Minh, the lamp's owner: you
  know their face.", or "…, someone the lamp knows, not its owner: …"
  outside the private room; on the product (`PAI_PRIVATE_ROOM=on`) only the
  owner's face is told a role)
  now goes on, when the lamp has a memory: what they ask to keep and say is
  theirs, and what recall marks "theirs" they told it themselves, so with
  them it may say "you told me" about that and never about the rest.
- **"Forget everything about me"** forgets their face too, with the Days
  memory: on a line said at the lamp whose admitted scope
  is the known person's, and only on a request the second route's guard marked
  as their own ask for everything (#3608: their words now, their ask just
  before, or their yes to one held; `ScopeLease::mark_everything_asked`, which
  only that route can call). Live and texts never mark a request, so there a
  forget of everything keeps the face, and a model's own pick of
  `forget_everything` never takes it (Reviewer-two's P2s on #3564). Once their
  memory answers that it is emptied, the
  voice asks the eyes to forget that person's face and the name it keeps, as
  "forget my face" asks (`remember::forget_everything_face`). The model hears
  `face: "forgotten too"`, or that it could not be forgotten now: the eyes
  find the face only while they see it at the lamp, so one not in view is
  kept, and said. Anything kept makes the answer partial (`everything:
  false`): a face kept, or old face records the eyes could not search, whose
  note is passed on as `face_note`. The tool tells the model to say what is
  gone and what is kept. The eyes are asked only while the line is still that
  person's (`known_faces::run_for_fenced`): the guarded transport reads it
  before the connect, after it and before each write, and never blocks in the
  connect, so a line revoked, or narrowed to the room by later speaking
  evidence, sends nothing (Fourth's P2 on #3564), and one revoked or narrowed
  before this step says the face is kept (reviewer-three's P2). The room's
  lines they were seen saying (#2849) are a separate cleanup step:
  `room_memory_result` reports `cleared`, `kept` or `uncertain` as specified
  above, and either non-cleared state makes `everything: false`. The same
  partial-result rule applies to the sound and face-expression consent
  cleanup. With a name typed at setup, the answer says
  it stays (`setup_name`). A room's line asks the eyes nothing. On lamp-52e6 on 26 Oct
  (build 6963) the memory was forgotten, `people.json` kept the face and its
  name, and the lamp greeted the person by it when asked (the lead on #1711).
  The name typed at setup (`/etc/pai/person/name`) goes with the same
  marked forget said by the owner (the line's person is the typed name's
  or the owner the onboarding kept with their face, by either name they go
  by: a typed "Robin Example" kept as "Robin" forgets as "Robin";
  `person::owner_ids`), once their memory is emptied, after the place below: the model hears
  `name: "forgotten too"` in place of `setup_name`, or that it could not be
  (`everything: false`), and the second route reads the name again for each
  reply, so it names no one from the next (the Live route, not the
  product's, only from the voice's next start; `person::forget_with_everything`,
  #4461: lamp-52e6 still named its owner after "forget everything"). Another
  person's forget or the room's leaves it, and their answer still says it
  stays (`setup_name`); the 5 s reset clears it too. When the app set the owner's
  place (#4333, [owner-place.md](owner-place.md)), the same marked forget said by
  the owner (the line's person is either of the owner's, as for the name
  above), once their memory is emptied, removes the place the app
  set too, and the model hears `place: "forgotten too"`, or that it could
  not be (`everything: false`); another person's or the room's leaves it.
  This holds with `PAI_OWNER_PLACE` off too, so a place kept while it was
  on never outlives "everything" (#4356).
- **"Forget my face"** forgets the face only: what they said stays theirs,
  unless the voice has the Days memory (#2850). Then, on a line whose admitted
  scope is the known person's, once the eyes answer that their face is
  forgotten, the voice runs their own `forget_everything` (`forget_all` in
  their scope, their rules too, never the room's; `remember::forget_face_memory`)
  and the model hears `memory: "forgotten too"`, that primary memory could
  not be emptied, or that primary memory is gone but related cleanup was
  not fully confirmed. The face-result adapter preserves an explicit
  `everything: false` and the fixed `room_memory_result`,
  `sound_consent_result` and `face_expression_consent_result` outcomes when
  the internal forget reports them. Only `cleared`, `kept` and `uncertain`
  survive (and `kept as a no` for the two consents, #7767, which is no
  partial cleanup); unknown values become `uncertain`, never copied private text.
  A non-cleared or malformed outcome prevents a complete-deletion claim,
  even when primary memory was already empty. A successful memory receipt
  cannot upgrade a partial face result or a note about old face records
  kept apart. The adapter never adds `everything: true`: its inner memory
  call does not perform the outer forget-everything steps for setup name,
  place, voice print, setup journal or reminders. Missing cleanup fields
  remain unreported. This adds no
  deletion call and changes no scope, ordering or deadline.
  On the Second route, an admitted `forget_my_face` also resets the active
  model context after its call returns, including partial or uncertain
  receipts. The next request keeps only static instructions, the current
  question and sanitized call outcomes; earlier history, memory notes,
  pending rename notes, pictures and raw tool payloads are discarded.
  Later calls from the old batch are replanned, never executed with the old
  arguments. A confirmed held face-forget uses the same boundary before
  round one. Admission advances a shared context epoch and clears all
  retained earlier tool rounds, before awaiting the call, alongside the
  pending rename. Copied rounds from an older epoch cannot be restored by
  a later turn, even if the forget's turn is cut or dropped during that
  await. The epoch immediately prevents publication of earlier send
  records' display calls and results while retaining request, attempt,
  timing and outcome accounting. Bounded raw receipt payloads can remain
  in memory until registration, completion or recovery scrubs them, or
  eviction drops them; this is not immediate RAM zeroization. A cloned
  handle, late registration or completion, or service-receipt fallback
  cannot restore raw call IDs, arguments or results. Final publication is
  synchronized with admission. This adds no I/O or task; receipt waits
  stay outside the publication lock. Recovery can hold that lock while
  taking a receipt-content lock, so admission latency can still depend on
  contention. Ordinary batches retain the epoch of the
  context that produced them, both when publishing finished rounds and
  when registering a send receipt. Starting or finishing after admission
  cannot make an old batch's display content fresh again. A late confirmed send can still update the
  fixed sent status; pending or unknown sends remain uncertain, and a
  confirmed refusal is not reported as success. Duplicate-send guards
  remain in place. The returned receipt still triggers the current turn's local
  context reset. Calls refused or held before admission do not clear
  context. This adds no deletion call or switch, does not cancel provider
  work or queued audio, and is not evidence of device behavior; see
  [the Second-route boundary](second-voice.md).
  The face asked for is the known person's at the lamp, under the name
  the eyes keep (their known file), whatever name the model wrote: on the
  second route without `PAI_SECOND_FACE_NAME` the model is never told the
  name, and on lamp-c0a4 its guess matched nobody. A line naming nobody
  whose line it is sends nothing. A room's line (no known person's) sends
  nothing for a named person either, unless it is that person's own: the
  eyes judged speaking through it (`PAI_EYES_SPEAKING=on` in the voice's
  own unit as well as the eyes': without it the voice never reads it and
  every room's forget is `NOT_THEIRS`; the product's `pai-voice.service`
  pins it, #3038), the known file, as fresh when the line was heard,
  named that same person, and their face was the only one seen saying it
  (read at the line's end with its words, `speaking_faces::LineSeen`, and
  only for a line whose words ask to forget; each id with the eyes' boot,
  so a passing id reused after the eyes start again is not theirs: the
  bare id in `known-face` binds to a boot only when written strictly after
  its first frame the voice read, and in doubt is refused, #3037 and
  Fourth's P2 on #3038; the eyes' own `known-speaker` file is to replace
  it). The second route only: Live (`PAI_VOICE_ROUTE=gemini`) never
  records who was seen saying a line, so there a room's forget is always
  refused. Then they are asked for under the eyes' name; else, with
  someone else's face speaking while they sit nearest, no face read
  speaking, a line not judged or a stale known file, the model hears
  `NOT_THEIRS` and the eyes are never asked (the first builder on #2602,
  El's P2 and P3 on #3018). The eyes read a moving mouth, not a living
  face: a photo or a screen showing them is a limit of the eyes. Forgetting everything (`forget_all`) is as before.
  **Face refusals** return the existing error without adding a `kept` field
  containing a face record. See
  `known_faces::tests::a_face_refusal_does_not_disclose_the_kept_name`.
  **A rename asked about is held for the yes** (`PAI_NAMES_RENAME_YES=on`,
  off unless set, on in the product unit since #6859 after 9 of 9 on
  lamp-52e6 on 9 Nov and the re-run on 15 Nov, #5485; only with `PAI_NAMES=checked`; the second route;
  #5485). On lamp-29e7 on 6 Nov a known face B asked to be called A six
  times; each yes was refused by the yes word list, answered with no call,
  or answered with `remember` in place of `remember_my_face`, and the lamp
  then said it would use A. With the switch, a `remember_my_face` answer
  that asks about the rename holds `{"name":A,"replace":true}` for the
  asker (the line's own known person, or theirs by the one-face rule;
  never a gap-held or carried line). Their next spoken turn of the same
  session, within 60 s, runs it through `run_tool` with no model round,
  when it is a yes by its guards (`known_faces::rename_agreed`,
  [eyes.md](eyes.md)) and their face is the one seen saying it, or no face
  was seen saying it and theirs is alone in view with no other voice
  heard. That last way is a risk accepted: with no face seen saying it, a
  yes is taken from the known face alone in view when no other voice is
  heard, so a voice off camera could rename that face. It is kept because
  on lamp-a63e on 6 Nov the mouth read came back unread in 96% of looks at
  a known face; the first builder accepted the risk for the switch-on
  (#6594, #6859). Carried lines stay refused unless read as the asker's
  (`held_rename::carried_one_face`, #6927). Any other turn drops it; a yes
  dropped for another face is told so. While the rename has not run,
  each turn of its session by the asker (by the same test as the yes) is
  told the face is still B and nothing was renamed; a turn not proven
  theirs (two faces, another voice) is told only that no rename has run,
  without B; one proven someone else's is told nothing. So the lamp never
  says it changed. A forget (`forget`, `forget_everything` or
  `forget_my_face`) ends both the held rename and the note once it is let
  run, before it is awaited, on that turn and every later one, even if the
  turn is then revoked or dropped: the proposed name is discarded too. The memory's own side of a
  rename (`PAI_MEMORY_STABLE_ID`) is unchanged. Off, everything is as
  before.
- **With nobody known**, or without eyes, every line to the memory is
  exactly what it was: no `person` field, the same limits, the same note
  (`remember::tests::with_nobody_known_every_line_to_the_memory_is_as_before`
  pins the bytes).

- **A forget misheard asks** (always on with the Days client; in
  the product since 26 Oct; both voice routes). `forget`'s description
  gains one sentence (`remember::FORGET_ASKS_DESCRIBED`): when nothing was
  forgotten and the words may have been misheard, a word close to something
  the lamp was shown as kept, it says nothing matched and asks whether they
  meant the one closest, naming only it and never listing what it keeps, and
  forgets it only when they ask again; never something else. On lamp-4ace on 26 Oct, "forget what I told you about the plant" was
  heard as "slant" or "plan" in 3 of 4 rounds, forgot nothing, and the lamp
  said so and stopped with the plant still kept.

- **The room's isn't the asker's** (#2176, the "Dylan" case,
  `PAI_MEMORY_ROOM_NOT_ASKER=on`, with the Days client only; on in the
  product since 26 Oct; both voice routes, since each opens its sessions
  through `remember::told_for_session`). On lamp-4ace on 26 Oct (main
  `2a8273ef2`'s product unit, played lines, no face), a fresh session's "how
  do I take my coffee?", after a room's "I take my coffee black" that
  nobody's memory kept, was answered as the asker's own in 3 of 3 rounds
  without it ("Black, no sugar — that's how you've had it", the "no sugar"
  from colleagues' talk) and in none of 2 with it ("nobody's told me how you
  take it"); `names.sh` gave no room name back as the asker's either way. On lamp-4ace a played "my name is Dylan",
  with no face known, was kept as the room's. Every later session's note
  carried it under the rule "The speaker is unknown: never say 'you told
  me'", and the model called the one asking "Dylan". With the switch:
  - **The rule** for the room's snapshot, and for the earlier exchanges a
    turn is given, says they were said by whoever was in the room then,
    not necessarily the one asking now: never say "you told me", never take
    a name or anything else about a person in them as the asker's own, and
    if it comes up, say someone here said it and ask.
  - **A room-kept fact about a person** is put in the note as "Someone in
    the room said: ..." (`remember::about_a_person`): one with the word
    `name`, `names`, `named`, `nickname` or `called`, or `I'm`, `I am`,
    `call me`, lower-cased with a curly apostrophe read as a straight one.
    Simple on purpose: every room-kept thing *was* said by someone in the
    room, so a fact it catches wrongly is still told truly.
  - **A session with nobody known** (the room's snapshot alone) is told none
    of the room's kept things at all, with `PAI_MEMORY_HITS_TOLD=on` (#4196,
    #9624, carried by #9623; off, the note as before, byte for byte), whatever
    `PAI_MEMORY_ROOM_NOT_ASKER` says: its
    note keeps how to recall and the rules, with the snapshot's facts left
    out of what is told (`remember::opened_note`; the snapshot held for the
    session, its sources and provenance, is as the store gave it). The legacy
    note is the same (`remember::told_for`). The journal says `unplaced
    session: N room kept things left out of its note`. A room ask still finds
    them in the turn's hits and in `recall`.
  - **A known person's own snapshot** keeps its facts as they are: their
    own kept name stays theirs. Its sentence says, beside the room's "say
    someone here said it", that everything in it is theirs, to be told to
    them as theirs ("you told me", "you work at …"), never as something
    someone here or someone else said (`ROOM_NOT_ASKER_SECOND`, #3504, N9:
    on lamp-06c1 on 27 Oct, with the product switches, "Where do I work?"
    was answered "Someone here said you work at a bakery…" from her own
    snapshot, 1 of 1). Off, the note is byte for byte as before.
  - **The journal**, at each session's open, after the open has let go of
    the client's context: "a session's memory note carried N of the room's
    kept things (M as someone in the room's) and K of the person's own".
    Counts only, never a word.
  - Off, the note is byte for byte what it was. The legacy client's note is
    unchanged either way. Tests:
    `remember::tests::with_the_switch_a_room_kept_name_is_told_only_as_someone_in_the_room_s`,
    `remember::tests::with_the_switch_an_unplaced_session_is_told_no_room_kept_thing`,
    `remember::tests::an_unknown_only_sessions_note_keeps_the_rooms_kept_thing_unless_told_is_on`,
    `remember::tests::with_the_switch_a_known_person_s_own_kept_name_is_still_theirs`,
    `remember::tests::without_the_switch_the_note_is_byte_identical`,
    `remember::tests::a_fact_about_a_person_is_one_that_names_them_or_says_who_they_are`,
    `remember::tests::the_session_s_counts_line_says_no_word_kept`. The
    probe's quality case waits for a base with the relay probe (#2279);
    until then these tests are its check.

- **A plain ask to keep something calls `remember`**
  (`PAI_MEMORY_KEEP_ASKED=on`, off unless set; the second route; on in
  the product unit). On lamp-4ace on 25 Oct, on the product unit, "Lamp,
  remember that I take my coffee black." was answered "Noted: black, no
  sugar. That's in my head now." with no call at all, so the next session
  didn't know it. With the switch, a line that plainly asks the lamp to
  keep something at a sentence's start (`remember::asked::asks_to_keep`)
  makes its first chat round call `remember` (`tool_choice`), after a
  named ask and a face ask. A question of what the lamp knows, a reminder
  ("remember to …"), a face ask, the phrase further in and a refusal
  before it are not forced. What the lamp then says follows what the
  memory did: kept, or, below, not kept and said so. The ask is read past
  the lamp's name too (`second_provider::forced_past_the_name`, #8022): its
  own name set off by a stop ("Hey Lamp. Remember that …") and, on a line
  that names the lamp, its name heard as another word ("Hey, Lynn,
  remember that …"); a line said to a person ("Hey, Anna, …") is read as
  said. With the same switch
  a face said saved with nothing saved is the same miss (#5141 row 8:
  lamp-0c4e, 3 Nov, "hold still while I take your face in" with no
  `remember_my_face` call). A reply that says the lamp is saving or saved
  their face, or renamed it, with no `remember_my_face` the eyes answered
  ok, in that round or earlier in the same request, is not said: the
  model is told so once (`remember::FACE_CLAIMED_UNSAVED`) and asked
  again, and a second such reply is said as "I haven't saved your face
  yet. Ask me again and I'll take it in." It shares the keep claim's one
  ask again and journal line, and keeps nothing. A refused call (not
  theirs, not heard, not agreed, the eyes down) saves no face, so a later
  "I've saved your face" is held too. Only a save said done or under way
  counts ("I've saved your face, Lauren.", "Let me take your face in.",
  "Đã lưu khuôn mặt của bạn rồi."): never recognition ("I remember your
  face, Sam!", "Mình nhớ khuôn mặt của bạn."), an offer that waits for a
  name ("I'll remember your face once you tell me your name."), a forget
  ("I'm taking your face off my list now.") or the record told to a known
  person ("Your face is known as Loren, so say that name to forget it.");
  a record counts only when it says "now" or that the old name is gone
  ("Your face is known as Sam now, and the old name is gone."). The full
  matcher is in second-voice.md.
- **A keep claimed in a later sentence** (`PAI_KEEP_CLAIM_WHOLE=on`, #7878, off unless set): while no `remember` has run, a reply is said sentence by sentence, and a later sentence that says a keep or replace done ("Got it — your car is on Level B1, spot 7 now. That replaces wherever it was before." on lamp-e82d, 19 Nov, with nothing kept) is held; with no call in the round it is a claim, as those above are. Its rules are its row in `switches.md`.

- **Nothing personal kept while nobody is known** (the owner's question 1,
  option (b); `PAI_MEMORY_PERSONAL_NEEDS_FACE=on`, off unless set; both
  voice routes, either memory client; on in the product unit since #3174,
  the lead's decision 1 of 23 Oct). On lamp-c0a4 "the user's favourite
  colour is blue", said with no face known, was kept as the room's. With
  the switch, while nobody is known (the room's scope, a text from the app
  included):
  - **A `remember`** whose text is about a person
    (`remember::about_someone`, the room-after-forget detector,
    the same one, not a second: first or third person words, "the user",
    or a possessive `'s`) is not sent to the memory. The model is told, in
    a refused `remember`'s shape, `{"remembered": false, "note": "This
    wasn't kept: nobody known is speaking. If they want it kept, they can
    tell you who they are, or let the lamp see their face, and say it
    again. …"}`, which asks it to say so, short and friendly, not as a
    refusal, asking nothing and never "Got it" or "Noted". Nothing is held
    for later, so the note promises no later keep and the answer never says
    it was kept. On the second route a spoken line that only asks to keep
    (`keep_at_once::only_keeps_refused`: `only_keeps`, or the keep with its
    own details in clauses after it, "… level B2, spot 4T", and a short
    address before it, the lamp's name as heard; never a question or a
    further ask), whose round 1 called `remember` alone with
    no words beside it and every call came back so refused
    (`needs_face::refused`), is answered by the lamp itself with
    `needs_face::REFUSED_LINE`, "I'm not sure who's talking, so I can't
    keep that.", true for a face it doesn't know and for a known person not
    seen saying it alike (in the owner's language from
    `language::FIXED_LINES`), and
    the turn ends with no second round (#7877: on lamp-e82d, 19 Nov, such
    keeps were left to the model's words). A plain fix, no switch: it only
    makes a refusal truthful. A line asking more, or a keep refused for
    another reason, goes to round 2 as before. A keep so refused that goes
    to round 2 anyway has one journal line naming the condition that failed
    (`… goes to round 2: <why> (PAI_MEMORY_PERSONAL_NEEDS_FACE)`, no
    words). Tests:
    `second_provider::tests::needs_face_said`. "Remember the plant needs water
    on Fridays" is kept as before; "remember I left my keys on the shelf"
    is not; a known face's own personal line, said again, is kept to them.
    A text from the app is always the room's, so its personal `remember`
    gets the same note: to have it kept, the person says it again at the
    lamp, known. With `PAI_NAME_LEARN_FIX=on` (on in the product unit, second
    route only, #7331), a `remember` whose text gives the speaker's own name
    (`known_faces::gives_a_name`, or `named::own_name_in` for the model's
    "The user's name is Ada.", never "Her name is Linh.", which is someone
    else's) is told instead to ask them "Shall I
    remember your face as Ada?" and to call `remember_my_face` with that
    name only after their yes (a new face is kept only on that yes,
    `known_faces::ASK_FACE_FIRST`), so the eyes take a fresh look and judge the face
    (`needs_face::withheld`, journal `TO_FACE_SAVE`, no words): on
    lamp-74ff the owner's "my name is ..." came back not kept while a
    recognition flicker held their face as nobody's. Any other personal
    line is still not kept. Set it only with `PAI_NAMES=checked` and the
    eyes' who socket, which give the model that function.
  - **The observation pass keeps only what rests on the person's words**
    (finding M on #3504): `OBSERVE_PROMPT` says `heard` is the person's and
    `said` the lamp's, never to propose what only the lamp said, and to keep
    the person's own words and language. The store leaves out a proposal
    with a distinctive word only the lamp said (a recall's echo, "Hibiscus
    tea", among them) or one that restates what the scope keeps; it keeps
    one sharing a word with what was heard, or one in other words or
    another language when what was heard says something itself and the
    lamp's lines say nothing of their own; any other is left out ("ừ" to
    the lamp's "Mình thì thích trà xanh hơn"). A lexical check: a lamp's
    paraphrase in a line that also carries the person's own words can
    still pass (`tidy::said_by_the_person`, `tidy::restates`,
    [memory-days.md](memory-days.md)).
    Test: `it::days::an_observation_never_rests_only_on_the_lamps_own_words`.
  - **The observation pass** (`PAI_MEMORY_OBSERVE`) drops the proposals
    the detector marks before `tidy_apply`; the rest go as before.
  - **The observation pass never keeps a question as a fact** (finding
    N10 on #3504): `OBSERVE_STATED`, told after `OBSERVE_PROMPT`, says to
    keep what the person stated, never their questions or "Asked ...";
    the store leaves out a proposal starting "Asked what/whether/about …"
    or resting only on heard lines that ask, while "I love tea, you know?",
    "Do you know I like tea?" and "Asked the lamp to remind them …" are kept
    (`tidy::only_asked`, [memory-days.md](memory-days.md)). Test:
    `it::days::a_question_is_never_kept_as_a_fact`.
  - **The observation pass keeps a name only as its person gave it**
    (lamp-06c1, 4 Nov: with the owner's face at the lamp, silent, a
    coworker's "... Connie Long ..." was kept as "Their name is Connie
    Long." in the owner's scope). Always on, a tightening with no switch: a
    proposal giving the person's own name ("Their name is X.", "Name is
    X.", "They go by X.", "Prefers to be called X.", "Tên của họ là X.";
    `remember::named::name_in`) is kept only when an exchange it cites was
    seen spoken by that person (one face, theirs, the eyes' reading of the
    line, as a room line's speaker needs, `remember::seen_by`) and in it
    they introduced themselves with that name ("My name is X", "I'm X",
    "Call me X", "Tên tôi là X", not a question), spelled it, or the lamp
    read it back and their next line, seen spoken by them too, was a plain
    yes (the checked-names path, #1057). An exchange whose own answer
    doubts what was heard (#3504 N5), or a name that is the lamp's own or a
    word written for it (#3504 N4), gives none. A name sentence about
    someone else ("Their friend's name is Connie.", "Talked to Connie Long
    today.") is judged as before. Without the eyes' speaking reading, no
    name is kept this way; `remember_my_face` and `remember` are
    unchanged. The journal counts it, no words: "observation pass: a name
    not introduced by its person, seen speaking, left out (dropped=N)".
    Tests: `remember::named::tests`.
  - **A single-item forget** from a speaker whose face is still unknown
    runs against what the room remembers. Older room observations can contain
    a guest's own words, so the lamp may remove a matching room item and
    tells the speaker that only the room's memory was changed. If nothing
    matches, it says so, and that it looked in what the room remembers: the
    forget's own note carries the room's words as well as `scope_note`,
    since the model follows the note's example (lamp-06c1, 28 Oct: "Nothing
    was kept about pork", no word of the room). It never claims to have
    cleared a person's private memory. The second voice route waits up to 300 ms for a late face before
    choosing between that person's scope and the room's. A request to forget
    everything about a person still needs a known face.
  - **The journal** says, with no words: "a remember about a person was not
    kept: speaker unknown (skipped=1)", or "observation pass: dropped N
    about a person: speaker unknown".
  - Off, all of these are what they were. Tests: `remember::needs_face::tests`.

### A session for each person (#764 follow-up)

Scopes alone did not reach what the open provider session had already
heard: on lamp-52e6 with a real face, after the known person had gone,
"what is my locker code?" was answered "It's 417" without a recall, from the
session in which they had kept it four minutes earlier
([verification](verification/memory-per-person-real-face-lamp-52e6-20261015/README.md)).
So, with the same switch (a memory and `PAI_EYES_WHO_SOCKET`), each
provider session is one person's:

- **Who is at the lamp** is read from the known file every 500 ms
  (`known_faces::Presence`), and once before the first session opens, so
  that session is theirs and the count starts from that reading (#1388:
  opened for the room, it was renewed the moment it was ready, 4 times on
  lamp-52e6 on 15 October). Someone known counts at once when nobody was.
  A different known name counts only once the file has given it for 10 s
  with the person at the lamp unseen (`SOMEONE_ELSE_AFTER`): on lamp-4ace
  on 16 October from 16:06 the eyes flipped the owner between two names
  kept for one face, each flip opened a new session, and the lamp was deaf
  to them. Nobody counts only after 30 s without a fresh file
  (`GONE_AFTER`): the eyes renew it within 3 s while they see the face, so
  looking away for a few seconds is not a change. And a different known
  name counts at once when the one counted was last seen 30 s ago or more,
  read between or not.
- **Each exchange is the person's the eyes name as it is made**
  (`Thread::seen_now`), as the memory files it; the counted person's only
  when no name is fresh. The counted person decides only whose session it
  is. So for up to those 10 s a newcomer in a known person's place is
  answered in that person's session, which holds their thread and kept
  things, but what the newcomer says is theirs, whether or not they come
  to count: it is in their own recall and never told to the one before
  (the reviewer on #1100;
  `thread::tests::what_a_newcomer_says_is_theirs_whether_or_not_they_count`).
  The cost: a face kept under two names splits its thread between them, as
  its memory already is.
- **A face kept under two names still restarts the session**, far less
  often, not never. In the reviewer's probe on #1100, with the eyes' one
  recognition per 2 s naming either record at random: 14 restarts an hour
  when they match equally (23 at worst), against about 900 before; 2 an
  hour at 70/30. The full fix is one record per face (#1057). The session
  is told the name of the one counted, so such a face is told one name.
- **The second route** reads the file only when a turn opens, so "unseen"
  there means not named at the last few turns' openings, and someone
  else known counts at once when the one counted was last named 30 s ago
  or more (`second_provider::worker::tests::a_known_person_long_after_another_has_their_own_turns_at_once`).
  With a face that matches its two records equally and a turn every 5 s,
  it changes thread about 50 times an hour. It opens no session, so the
  lamp is not deaf, but a turn can be given the other record's thread.
- **Nobody ends a person's session only when it has gone quiet**: after the
  30 s unseen, and also two minutes with no exchange in the thread
  (`QUIET_BEFORE_ROOM`) and no turn open. Recognition needs the face, and
  lamp-4ace stands sideways to its desk: a known person who keeps talking
  while turned to a monitor, a book or someone else would otherwise be
  given a room session told the room's thread, and lose what they were
  just talking about. Until then the session stays theirs and what is said
  is kept as theirs. So someone new who speaks within two minutes of a
  known person leaving, without being recognised, is still in that
  person's session, as before #775; that is the narrow case left.
- **When that is not whom the session was opened for**, the worker asks for
  a new session (`renew_when_idle`), only between turns: no request open
  and nothing of an answer still to be handed on; a change during a turn
  waits for its end, and the session itself still waits until nothing is
  owed on it, so an answer is never cut off. The log says "the person at
  the lamp has changed", never who.
- **The new session** is told only that person's kept things (the room's,
  then theirs) and their thread, or the room's when nobody is known
  (`remember::told_for_session` for the person the thread says the session
  is for). No resumption handle is presented after the first change, since
  one could restore the earlier person's conversation.
- **Each person's thread** is kept apart ([conversation-thread.md](conversation-thread.md#each-persons-own-thread)),
  so someone who comes back within ten minutes is told theirs again.
- **With nobody ever known** nothing of this acts: the thread is the room's,
  no session is renewed, and the session note is what it was
  (`thread::tests::with_nobody_ever_known_nothing_changes`).

Cost: one session open per change, as for any renewal. Building its
instruction takes about 5 µs on the development Mac (release build, four
people's full threads, 8,000-byte character); the open itself is a network
round trip not measured on the host. During it what is said is not heard,
which is why it happens only between turns. Not shown: a lamp run.

Not shown: anything on a lamp. The host test
`crates/memory/tests/it/voice_people.rs` plays two known people and the room
against the real store in both modes: each is answered from their own and
the room's, never from the other's, their exchanges are journalled and
found in their own scope only, and one forgetting leaves the other's.
Known limits: who is at the lamp is the eyes' word, not proven (the store
calls a person's snapshot "caller-supplied person; identity not verified");
someone the eyes do not see, beside someone known, is journalled as them;
and with Days a room fact used in a known person's exchange cannot be
linked from it, so forgetting that room fact does not reach that exchange.

The [Days client](memory-days.md#opt-in-voice-client-task-29) uses `search`
for keyword recalls and `session_open` for a fresh session's bounded note.
It preserves quoted provenance, sends linked journal writes from one
background worker, and requests tidy-up after 45 seconds without a finished
exchange. No model is configured, so that request is a skip with no pending
job. Its 300 ms note and 1.5 s call budgets cover nonblocking socket I/O and
reply validation; they do not measure provider connection or audible
response time. Source overflow, uncertain mutations and confirmed forgetting
inhibit new journal writes until a fresh worker; a restart also discards the
old thread-file recap because it carries no provenance. The voice's journal
says when that stop begins, why, and how many exchanges it has held back
([memory-days.md](memory-days.md), #2176). An exchange not journalled (busy,
poisoned, held back or too long) skips the tidy-up, observation and talk note of its
own conversation only, and drops that conversation's running note; one lost
to a full queue has no place marked, so every end skips until the queue has
drained past it. Each says why in one line of counts (`exchange not
journalled`, #10058); before, one loss skipped every later end until
pai-voice restarted. These new paths
have no task 29 lamp measurements.

### What a person teaches and corrects (#813)

Off unless set: the provider worker, and since twelve-P2 the second route's, needs `PAI_MEMORY_RULES=on` beside
`PAI_MEMORY_DAYS=on` (the coordinator passes both exact values through
its cleared worker environment, to the provider and the second route). With the legacy
memory, or without the switch, the model is told of no new function, the
memory is asked nothing new and every session note is the same bytes
(`remember::tests::without_the_rules_switch_nothing_changes`).

With it, a correction or a standing preference about how the lamp behaves
with a person ("don't call me sir", "you don't need to tell me the weather
every morning", "shorter answers") is a **rule**: the model calls
`keep_rule` ([tools.md](tools.md#the-memorys)) with one short plain sentence
of at most 200 bytes, never the person's whole words. Tasks, reminders and
facts stay `remember`.

- **Where it is kept.** A rule is a `kept` entry of its own scope beside
  the person's memory: `r-<hex>` for the known person `p-<hex>`, and
  `r-everyone` for the room when nobody is known (`rules::scope`). The
  memory needed no new kind or schema: a rule is never in a person's own
  scope, so a recall or a search never returns one, and a person's rules
  are reached only through their own `r-` scope. A rule about speaking
  first is marked in its text (`[quiet] ` or `[quiet_mornings] `), and one
  about the greeting or the news said unprompted by a typed mark after it,
  `[unprompted <greeting|news|both> never not_before=<minute>
  not_from=<minute> not_while_talking] ` with only the limits asked; the
  marks are taken off before anything is told to the model. A rule to keep
  the light on (#1677) is `[unprompted light never] `, and is the room's:
  kept in `r-everyone` whoever says it, and taken back with `forget_rule`
  and `about = "light"`, no number, which forgets every such rule of the
  room's ([presence.md](presence.md)).
- **Typed when kept (#813).** `keep_rule` takes, beside `rule`, the
  optional `about` (`greeting`, `news`, `both`, or `light` with `never`
  only) with `never`,
  `not_before` / `not_from` (`HH:MM`, 24 hours, local) and
  `not_while_talking`, filled by the model. A limit without `about`, a time
  that is not `HH:MM`, or `not_before` equal to `not_from` is refused with
  words the model can say, so nothing is kept half-typed. A rule without
  a limit stays text only: told to sessions, enforced by nothing. A word in
  a mark this voice does not know is left out, not misread. A time whose
  hour the rule's own words name after a cue ("from", "after", "between"
  for `not_from`; "until", "till", "til", "before" for `not_before`) is
  moved to that hour when it is one off, or twelve off with "am"/"pm" or
  "at night" said, in the half of the day the words say or else the
  model's: on lamp-c0a4 on 5 Nov "ten at night until seven" was kept with
  `not_from` 21:00 (#4346). A time's minutes are never its hour ("ten past
  eleven" names eleven, "quarter to seven" six; "five to seven" is left as
  given), and an hour the words name anywhere, after a cue or a window's
  "to"/"and", is kept as given, so an allowed window ("only greet me from
  8am to 8pm") is never turned round (`rules::as_said`, #5439).
- **Kept once, corrected in place (#4346).** A keep is read beside its
  scope's rules first. The same rule again (the same marks, and for a rule
  with no typed mark the same words) is answered kept and nothing is
  written, so "no hello" said twice is one rule. A typed rule with the same
  marks and `about` as an older one and a limit in common replaces it: the
  new one is kept with the older one's other limits carried, then the older
  one is forgotten as `forget_rule` would, so "ten, not nine" replaces the
  nine and keeps its "until seven".
- **Bounded when kept, never cut when told.** A scope keeps at most six
  rules (`rules::MOST_RULES`, so at most 1,200 bytes of rule text). A
  seventh is refused, with words for the model to say: ask which rule to
  drop. No older rule is ever dropped to make room, and every read asks
  for the whole scope, so the note, `list_rules` and the policy's fact all
  see every rule.
- **Used.** Each new session is told, after its memory note, every rule of
  the room's and then of the known person's, as "How you were asked to
  behave", within the note's 300 ms. Another person's rules are never read
  for it. The rules `forget_rule` acts on are numbered; the model is told
  never to say the numbers.
- **Undone, by number only.** `forget_rule {number}` sends `forget` with
  that id in the person's own `r-` scope, so nobody can take back
  another's rule. The number is required: on lamp-52e6 a default to the
  last rule kept took back the wrong one ([verification](verification/rules-lamp-52e6-20261015/README.md)).
  No number, one that is not a positive integer, or one that is not theirs
  removes nothing and tells the model to call `list_rules` and ask which.
  `list_rules` gives each rule with its number. A forgotten rule is erased
  by the store and never told again, and the conversation recap is
  cleared as for `forget`.
- **What is said under a rule is journalled, linked to it.** Journalling
  stays on whatever rules exist. Each exchange's `append_linked` also
  carries `rule_ids`: the rules of the person's own rules scope that the
  provider's context may hold (those the session was told, kept or listed
  in it). The store accepts only kept entries of that one scope beside the
  person's (`Person::rules`), so another person's rules are never linked.
  Forgetting a rule removes every exchange linked to it, as forgetting a
  kept thing removes what was linked to that; the links are per session,
  so they may remove more than the one answer that used it. As after
  `forget`, the conversation recap is cleared and the worker journals
  nothing more until a fresh one, since the provider's context still holds
  the rule. Limit: a room rule told in a known person's session is in the
  room's scope, so it is not linked from their exchanges, as for room facts.
- **The policy's typed fact.** At each session open, and after each rule
  kept or forgotten, the voice publishes `pai_msgs::Rules` on the bus's
  kept topic `memory/rules` ([msgs.md](msgs.md)): the person id, `quiet`
  (asked never to speak first), `quiet_mornings` (asked not to speak first
  in the mornings, or never), the count of rules, and `hello` and `news`
  (`pai_msgs::Unprompted`: `never`, `not_before_minute`,
  `not_from_minute`, `not_while_talking`), every typed rule of the room's
  and theirs merged, the strictest winning: the latest `not_before`, the
  earliest `not_from`. `quiet` and `quiet_mornings` are not copied into
  them; they stand for both kinds. Never a rule's words.
  It is said from a thread of its own, newest fact only, so a bus that
  hangs never holds up a session's note or a call. The policy reads it
  with `latest`, and obeys it with `pai-policy --rules`: progress news
  with `--progress`, the hello on arrival with `--hello`, and a skill's
  asks with `--gate` ([policy.md](policy.md#a-persons-rules-about-speaking-first-813)).
- The exchange in which a rule was kept, forgotten or listed stays out of
  the journal, like `remember` and `forget`.

Host test: `crates/memory/tests/it/voice_people.rs`
(`days_a_rule_is_told_in_the_next_session_to_that_person_only_until_it_is_forgotten`)
keeps Minh's rule through the real Days store, tells it in Minh's next
session and never in Sam's or the room's, lists it, does not return it
from a recall, refuses Sam's attempt to forget it and forgets it for Minh.
Beside it: two rules, the first taken back by its number and the second
left, with no number, 0, -1, a word and a number not theirs removing
nothing; six rules kept and all told and listed, a seventh refused, also
with eight keep_rule calls at once; an answer under a rule journalled with
its rule_ids and recalled the next day, gone when the rule is forgotten
while an answer from before the rule and another person's stay, nothing
journalled after the forget in that worker, and a fresh worker journalling
again; and the store refusing another person's rule IDs.
Known limits: whether the model calls `keep_rule` for a spoken correction
is not shown on the host; `memory/rules` holds the person of the last
session opened or rule changed, not whoever is at the lamp now; a `forget_all`
for one person must also name their `r-` scope (no caller sends one today).

### Played on the lamp

On lamp-4ace on 2026-10-13, late in the evening with nobody in the office,
a synthetic voice through a loudspeaker, once each
(`pai-memory.service`, its own unit and user; the voice at `7da2571cf`):

| Said to the lamp | What it did | First sound after the end of speech was decided |
|---|---|---|
| "Hey Lamp, please remember that I take my coffee black." | Called `remember` (the memory answered in 10 ms) and said "Got it. Black coffee." | 1.59 s |
| "Lamp, how do I take my coffee?", in the same conversation | Called `recall` and said "You take it black." | 1.95 s |
| The same question to a new session that had never heard it said, the conversation thread removed | "Black, just the way I like it too.", from the note, with no call | 1.32 s |
| "Lamp, what did we talk about earlier today?" | Called `recall` (six entries) and said "We chatted about a math question, and you also asked about how you take your coffee." | 2.09 s |
| "Hey Lamp, forget what I asked you to remember." | Called `forget` (6 ms) and said "It's off my list." | 2.25 s |
| The coffee question to a new session after that | Nothing: the service heard a statement ("I don't want to take my coffee.") and did not answer | |

On the lamp the memory answered `append` in about 10 ms and `recall`,
`kept` in under 1 ms, with a journal of a few dozen lines. A reply that
uses a function begins roughly a second later than one that does not.

The run before it, on the first build (`bfa8f57a9`), is why two things
are as they are. A new session did not use the kept thing: the voice had
opened its first session a moment before the writer thread had read what
was kept, so what is kept is now read before the first session, and a
question about the coffee to that session was declined as not for the
lamp. And "what did we talk about earlier today?" got "I don't remember
earlier conversations. We're just starting fresh!" with no call, which is
why every session is now told that it has a memory.

Not shown by this: whether a thing that was forgotten still comes back
from the journal (the last row was not answered at all), anything with a
person and not a loudspeaker, a second language, more than one thing
kept, a journal of more than a day, or what happens to the lamp's
ordinary answers with three more functions declared.

## What is taken from how others do memory

The owner's question on 2026-10-13: is rolling our own right, or should
the lamp use what the field has worked out? Three studies were made that
evening and are kept outside the repository, each claim with its source:
how agent products do memory (Claude Code, Codex, ChatGPT and others),
the open-source memory systems (mem0, Letta, Zep and Graphiti and a dozen
more) with their benchmarks and the disputes over them, and what a spoken
companion in a shared room needs that a chat agent does not. Their
findings are the studies', read from the sources named there and not
re-measured here.

The answer they support: **adopt none of them whole, and build on the
journal.** No open-source system fits as it is: each is a Python service
with a vector or graph store and a model call on every write, and in
independent tests the well-known ones do not beat plain keyword search
over the raw record. The products people use every day converged on
something simpler: readable text, a small part always in the prompt under
a hard cap, the rest searched on demand, and a pass in the background
that tidies up. The journal here is already the layer the evidence
supports most. **Except where the last column says so, this is a decision
record and not what the crate does.**

| What the best of them do, and the evidence | What the lamp's memory does about it | In the crate |
|---|---|---|
| Keep the raw record and search it; treat extracted facts as an index over it, never a replacement (the best-supported finding: replacing sessions with summaries lowered accuracy in LongMemEval) | The journal is the truth. Anything derived points back to the lines it came from and can be rebuilt | Opt-in raw records plus validated observation source links; scripted tests |
| A fast path for "remember this" | The kept list, written at once | Yes |
| A small part always in the prompt, under a hard cap, as it stood when the session opened | Open promises, recent threads, lasting preferences | Opt-in frozen snapshot, at most 1,200 UTF-8 bytes including its JSON framing; Voice client and service forwarding implemented, final host gate pending |
| Tidy up in the background, never during a reply (Codex, ChatGPT, Letta, OpenClaw) | A pass after a conversation has ended, with a model off the voice path: dated observations, each with its source lines | Bounded prepare/apply protocol and cancellable model interface; optional Voice handoff explicitly skips without an adapter and retains no job |
| Stamp time on everything; a newer fact supersedes an older one by a link, and both are kept (overwriting and model-decided deletion were wrong often enough that mem0 gave them up) | Supersession as a link. Nothing derived is destroyed by the pass that made it | Opt-in source-dated observations; correction links preserve history; stale results refused |
| Keyword search first; meaning-based search only where it is measured to help | SQLite FTS5 ranking; no embeddings without evidence | Opt-in Unicode-normalized English/Vietnamese retrieval; LongMemEval user-session recall-all@5: 69.69% whole-word, 81.86% FTS5, 419 questions on the development Mac |
| Forgetting that is real: it reaches every summary and index (regulators acted against a product that kept transcripts of "deleted" recordings) | Remove the thing and linked derivatives, and verify the index before acknowledging | Opt-in transaction covers records, source/replacement links, FTS, pending jobs and stored notes; callers must drop already supplied model context |
| Age out what goes unused (Copilot 28 days, Codex 30) | Derived facts lapse when unused; the journal goes at 30 days; what a person asked to be kept has no age | Opt-in observations lapse after 30 unused days or when their evidence expires; explicit kept facts do not age |
| Scope by person, and never tell one person what another said (rated the most damaging failure for a shared room) | Until someone asks to be recognised, everything is "said in this room": used when its subject comes up, never attributed, never volunteered | All records, jobs, links and snapshots scoped by person; default is everyone; identity remains caller-supplied. The voice uses a known person's scope since #764 |
| Treat what is heard as untrusted, and check a fact before leaning on it (the recorded errors of a deployed voice agent's memory came from mishearing) | The lamp says back what it kept; names, times and promises need confirmation | Structured untrusted snapshot and strict output/provenance validation; no semantic truth check or new voice confirmation flow |
| Reminders are not memories: their own store, and a clock outside the model | Not part of this crate: a part of its own. A question about a reminder (what, when, when it was set) is answered from `list_reminders`, which says when each was set, never from `recall` ([schedule.md](schedule.md)); each keeps who set it as their memory id, a line hears only its own, and a person's "forget everything about me" cancels the ones they set (#4527's P2) | No |
| A page where people see what is kept and can delete it | With the operator pages | No |

Not taken: a knowledge graph (it added 1.6 points for mem0 and costs a
model call or several for each write), a vector database as the store,
scores of importance and forgetting curves set by hand (no evidence they
help anyone), and any hosted memory service (every conversation in the
office would go to one more company).

**How it will be known whether this is good.** Three numbers, reported
together: accuracy, how long a read takes on the lamp, and how much text
leaves the lamp for a third party in a day. Accuracy on LongMemEval-S
(public, five abilities scored apart, and its retrieval score needs no
model) beside three baselines on the same harness: the whole
conversation in the prompt, today's whole-word match, and ranked keyword
search. And a set of the lamp's own: scripted conversations over several
days played to it, with questions whose right answer is "I don't
remember" or "that was someone else". The public retrieval comparison and
scripted multi-day store tests now run on the development Mac; see
[memory-evaluation.md](memory-evaluation.md). Full context is a retrieval
ceiling only, not a measured answer score. No daily provider traffic or
new lamp performance has been measured.

## What it deliberately does not do

No audio, no pictures. Nothing is sent anywhere from here, though a line
leaves the lamp, to the voice provider, whenever the voice uses one in an
answer. The default has whole-word matching; the opt-in mode normalizes
Unicode and ranks with FTS5, with no embeddings or semantic answer model.
Its observation pass has a DeepSeek adapter on the voice's second route
(`PAI_MEMORY_OBSERVE=on`, off unless set; above); the memory itself calls no
model. It does not know who speaks: the person is
whoever the caller says, and the voice says whom the eyes know at the lamp. Files are not encrypted; forgotten text is unlinked,
not scrubbed from the flash. `--utc-offset-minutes` is fixed all year;
`--zone`, which the product unit uses, follows summer time.

## Not shown

Task 29's new Voice client still awaits its complete gate; its first and
repeated Mac client timings are retained in
[the host evidence](verification/memory-voice-host-20261014/README.md).
The historical results below do not validate its new reply order, snapshot
context, linked journal or background handoff on the lamp.

Host tests on a development Mac: store and protocol in unit tests, the real
server on a socket in a thread, the built binary killed with SIGKILL and
started again. On 2026-10-13 the same 34 tests passed once as a Linux ARM64
build under emulation in a container; `forget_last` with a kind was added
after that run (36 tests on the host). The voice's side is host tests: the
three functions against a scripted memory, the journal's queue and writer,
and the provider worker with the scripted provider and a memory on a
socket. On a lamp: the played run above, once. A power cut was imitated by cutting
a file short. Moving the socket to its path after binding it has run on macOS and in
that emulated Linux run. Times, on that Mac through the socket with thirty days of 200 exchanges
(`tests/it/timing.rs`): `append` 19 ms, `recall` by words 15 ms, by day or newest
under 1 ms, `forget_last` 50 ms. None is known for the lamp.

The opt-in implementation's host results and current limitations are in
[memory-evaluation.md](memory-evaluation.md) and
[memory-days.md](memory-days.md#not-shown). The historical lamp and emulation
runs above do not validate SQLite, its native ARM64 build, the new protocol,
a real extraction model, or any changed voice behavior.

Task 28's health report has no lamp measurements. Its host gate, failure
fixtures and exact timing boundaries are in
[the host evidence](verification/memory-health-host-20261014/README.md) and
[Fourth's log](https://github.com/autonomous-ai/physical-ai/blob/lamp-fourth/os/docs/work-log-fourth.md). Flash contention during count scans,
long-lived bus filesystem stalls and the real Health unit remain for First.

### Request-bound tool scope

Both voice routes bind memory tool calls to an immutable observation at input
admission. The face file's freshness deadline (`pai_msgs::known::FRESH`, 4 s) is preserved
across cache refreshes. Admission reads a nonblocking cache; a missing, expired,
or contended observation uses the room scope. It does not fall back to a sticky
conversation owner or a shadow voice candidate. The Second route refreshes off
its input loop, with at most one filesystem read outstanding. Its scoped calls
run as its plain ones do (`second_provider::worker::run_call`): a web search's
functions, the search begun from the words, and the journal lines for the
battery and the room come first, then the lamp's own call within the request's
scope (`tools::answer_scoped`).

The request owner holds revocable authority identified by worker, session and
request. Ending microphone input keeps this authority alive for the answer;
retirement, replacement, failure and owner destruction revoke it. Parked and
blocking tools retain the original scope rather than looking up the face again.
Memory transport checks authority before sending and suppresses private results
returned after revocation. A write already accepted by Memory cannot be undone
by canceling its caller. Typed conversations continue to use the room scope.

This boundary fixes tool attribution and cancellation only. A visible face is
not proof of the speaker. On a route whose switch is off
(`PAI_LIVE_SCOPED_SESSION` for Live; the Second route's scoped context is
always on since 11 Dec), provider context, snapshots and history still require their own
session isolation: this does not establish that a session already containing
one person's private context is safe for another person. With Live's switch on,
a line nobody known is named for still goes into the open session. Voice
matching remains diagnostic until that isolation and real-person qualification
are complete (#1675).

### Second route context scope

Always on the Second route (its switch removed on 11 Dec), the
same admitted scope also decides what a turn's chat is told. Its system message, recalled thread and history messages are read for the
request's scope alone (`Thread::recall_for`/`recent_for`): a person's
exchanges for that person, the room's for a room request, never the sticky
session owner's or those of whoever is in view when the chat begins. The Days
note is asked for that scope and asked again when the scope differs from the
previous turn's. With `PAI_PRIVATE_ROOM` off, a scope from a name the eyes
hold (`PAI_FACE_STICKY`'s held mark, the scope's `eyes_held`, not every
sticky scope) is told the room's note, never the person's (`ScopeSnapshot::note_person`, in
`Sessions::whose_note`, `Ahead::begin` and the context's take): a name the
eyes hold never carries its person's note, rich or not (S5 on Alex, 3 Dec:
a guest's face in the owner's place, the owner's name held, was told the
owner's note and said their kept secret with no call). With
`PAI_PRIVATE_ROOM` on (the product, First's ruling on #7570: whoever speaks
is the owner) it keeps its person's note: S5 (a guest in the owner's place) is outside the private-room design (#5552); counts kept for the day an ownership check is added. The lamp's own lines
to its owner (#9373's `PAI_LAMP_LINES_OWNER`, sticky, no one's face in it) keep the
owner's note. Its exchanges and recall are still the scope's person's. A request revoked while its context was built is not asked.
A held line's one round for `reports_stop` (with `PAI_REPORTS=on`) is told
for its admitted scope in the same way (`told`), never for the sticky session
owner (Second's P2 on #1925). The unscoped builder is used only for a request
with no lease, or with this switch off.
The lamp's answer is kept under the same scope (`Thread::lamp_for`), and a
written request's note is kept as the room's, as it is admitted (or the
owner's, for the lamp's own line with `PAI_LAMP_LINES_OWNER`: "The lamp's
own lines", below). The
exchange's journal follows it: at the turn's end `append_linked` is written
for that scope (`FinishedExchange::whose`), linked only to that scope's
sources, never the conversation's person or the person the session was
opened for. So once a known face is lost, a line admitted as the room's goes
to the room's journal (`everyone`), however soon after: the person's
conversation ends (`conversation_end` for them) and the room's begins, and
the room's turn has its own Days session (its note is asked for the room).
On lamp-c0a4 on 21 October, with this switch off, lines 15 to 45 s after the
face was lost were journalled as the known person's (#2449); a line with no
lease (this switch off, or the Live route) still is, as before. The context is
still built on the turn's task, so a slow memory service delays that turn's
first round as before; nothing new is read on the input path.
A request is admitted for a person only while the authority permits the
camera (`memory_camera_allowed`): the eyes' known file is otherwise not
read. With the eyes a process of their own (`PAI_EYES_PERMIT_SOCKET`, no
camera of the voice's own), they may look exactly while the microphone is
permitted, and the coordinator says so in the authority
(`eyes_look_with_the_microphone`; a switch until 11 Dec, now always on); a
mute denies both. Before 11 Dec, with the switch off, the camera was never
permitted there, and every turn on both routes was the room's. **So a
product lamp has per-person memory and #764's per-person Live sessions**: Live opens a new session between turns when the person at
the lamp changes, telling it only that person's thread and kept things, and
on the second route (its scoped context always on) each heard turn is
the person's the eyes name. On lamp-52e6 (#1895, 20 Oct) the two-person run
went from 0 of 12, every turn the room's and codes crossing, to 11 of 12
with no code crossed (the one miss an answer too late). Run again on 21 Oct
(#2402): voices with no face stayed the room's (7 of 7), and once the lamp
remembered a face, that person's turns were theirs. **A name told before the
lamp knows the face ("remember my face") is the room's**: "my name is …"
from someone not yet known lands in the room's memory, for everyone in the
house, so the owner's first words begin with "remember my face".

**A keep in a line admitted before the eyes named anyone** (#2807). A
line's scope is taken from the face cache when the line starts, and the
cache is filled from the eyes' known file every 200 ms. Right after a voice
restart, or just after a face is remembered, a known person's first line can
start before the cache has their face, so it is admitted as the room's. On
lamp-c0a4 on 23 October such a first line ("my sister's wedding is this
Saturday") was kept as `everyone`'s, where the room's other people could be
told it. With this switch, a line may have a late look when, as it starts,
the camera is allowed and it is admitted as the room's
(`RequestScope::looking_later`); the look is armed only if the face cache
was cold as the line started, or went cold at any time from its start to
its end plus 300 ms (`FaceCache::is_cold`; decided at the end,
`ScopeLease::face_at_end`).
The cache goes cold when the voice starts, at each privacy change (the
camera allowed again or its generation moved), when a face is remembered
through the voice's own remember-face call (`FaceCache::face_remembered`),
and when the 200 ms refresh reads a change in the eyes' known file
(`FaceCache::known_file_read`, `known_faces::KnownMark`), whoever wrote it:
the eyes' own socket, the app, or the voice. A change is the known file's
words (the known face at the lamp, or none) or the eyes' `tellable` names
file rewritten (the eyes rewrite it after every face remembered, forgotten
or renamed, while anyone has said yes to being named); the known file's
mtime alone, rewritten each look, is not a change, and the first read after
the start only sets the mark. It stays cold until a refresh begun after
that names a known face, or until 5 s have passed (`memory_scope::COLD_FOR`);
a refresh that names nobody inside those 5 s does not end it. 5 s because
on lamp-c0a4 on 23 October a face remembered through the eyes' own socket
about 1 s after a voice restart said its first line 1 to 2 s later, which
at `39a68c91b` (cold only until the first refresh) fell past the window and
was kept as `everyone`'s; and the known file names a face for 4 s after the
eyes write it (3 s until #7146). Past those 5 s with nobody named, the cache is warm: nobody
known is in view, so a room's line that starts warm and sees no cold event
before its end plus 300 ms has no late look, and a known face first cached
during it never takes its keep (El's P2 on #3108). A cold event mid-line
arms it: on lamp-c0a4 at 05:13 on 23 October the eyes remembered a face
about 0.3 to 0.7 s before its line began, the cache was still warm as it
began, and the refresh read the changed known file only about 1.9 s into
the line; the keep went to `everyone`. That person's face was in view, not
yet known, before the line began. A change in the known file's words is
also a cold event when a known person walks into view, and the cache can
be cold for up to 5 s with nobody known named (after a voice start, an
unmute or a remember). So with the eyes' view, an armed line, whether cold
as it started or gone cold during it, has a keeper only if the eyes saw
that person's face in view as the line started: the
passing id the eyes write beside the known file (`known-face`) must be in
a look of `humans/faces/tracked` from 1.2 s before the line was admitted to
that moment, under the same eyes' boot
(`speaking_faces::IN_VIEW_BEFORE`,
`SpeakingFaces::known_in_view_since`, `ScopeLease::face_at_end_seen`). A
known person who walks in mid-line while someone off camera speaks never
takes the keep, nor does one who walks in during a line begun while the
cache is cold (El's and reviewer-three's P2s on #3108). After a restart, a
known person's face is tracked before their first line, so #2807 stays
covered. The eyes' view needs `PAI_EYES_SPEAKING=on` and `PAI_BUS=on`
(the eyes write `known-face` only with both, [eyes.md](eyes.md), and the
voice reads the tracked faces only with `PAI_EYES_SPEAKING=on`, the bus
and the known file). Without the eyes' view, a cold event mid-line gives
no keeper, and a line begun while the cache is cold is kept to a person
only if they're named within one refresh (200 ms,
`memory_scope::REFRESH_EVERY`) of its start, not anywhere in the 5 s: a
keep going to the wrong person's memory is the worse failure, and a lost
keeper only means the keep is the room's (the first builder's 06:50 on
#3108). Without the view the lamp-c0a4 case at 05:13 is not covered, nor a
first line after a restart whose face the eyes name later than one
refresh past its start. The journal says `the eyes' known file changed: the face cache
is cold`, with no name. An armed line has its keeper decided at the
line's end, when its audio ends:
the known face the cache names by then, waiting at most 300 ms past the end
(`memory_scope::KEEPER_WAIT`, about one refresh; `ScopeLease::face_at_end`).
That look starts at the line's end itself, beside the wait for its final
words, so words that come back more than 300 ms after the end, as they
often do on a lamp, do not lose the keeper. The window is the line's end
plus 300 ms, not the words or the keep: a known face first named later,
such as one walking in while the lamp answers, is never the keeper. Once
the words are in, the same speaking evidence as a known person's line
applies (`speaking_faces::someone_elses` over the line's start to its end):
if the eyes saw a face other than the keeper's known face
speaking the line, there is no keeper; if they saw nobody speaking it, the
keeper stands, as a known person's line does. The decision runs beside the
turn, never delaying its answer, and is recorded on the request; a
`remember` in the line uses that record, waiting at most 300 ms for it,
inside the memory's 1.5 s (`ScopeLease::keeper_within`, `tools.rs`). Only
the keep moves: the line's reads (its note, recall, history) stay the
room's, as a lease is never widened. There is no keeper for a revoked line,
a privacy change since the line started, a face held only by its gap, or a
person's line. When there is no keeper, the keep is the room's, as before:
"said in this room; speaker unknown", and a dated one there is never
followed up. An unknown speaker's keep still goes to the room, unchanged
(the first builder, 23 October). A face just remembered whose first line
starts once the cache is warm without them (5 s past the last cold event
with nobody named), or that the eyes take longer than 300 ms past the
line's end to name, is kept in the room too; that gap is known, and the 5 s
is not yet measured on a lamp. The journal says `request N: a keep in
a line admitted as the room's goes to the known face the eyes named by its
end (T ms)`, or `request N: a face not the known face's was seen speaking
it: its keep stays the room's`, with no words. Tests:
`second_provider::tests::the_first_line_after_a_restart_keeps_for_the_face_the_eyes_name_later`,
`second_provider::tests::a_late_looks_keeper_is_the_face_seen_speaking_by_the_lines_end`,
`tools::tests::the_restarts_first_line_from_a_remembered_face_is_kept_as_theirs`,
`tools::tests::an_unknown_speakers_keep_is_the_rooms_as_documented`,
`memory_scope::tests::a_keep_in_a_line_admitted_before_the_eyes_answered_goes_to_their_face`,
`memory_scope::tests::a_face_first_named_after_the_lines_end_and_the_wait_is_not_the_keeper`,
`memory_scope::tests::a_late_look_is_armed_only_while_the_cache_is_cold`,
`memory_scope::tests::a_cache_gone_cold_during_the_line_arms_its_late_look_at_the_end`,
`memory_scope::tests::a_line_begun_cold_keeps_only_for_a_face_seen_or_named_at_its_start`,
`speaking_faces::tests::a_known_face_was_in_view_at_a_lines_start_only_if_its_id_was_tracked_then`,
`memory_scope::tests::a_change_in_the_eyes_known_file_makes_the_cache_cold`
and
`memory_scope::tests::a_keep_looks_again_only_for_a_room_line_admitted_with_nobody_known_yet`.

Off, a turn is told and kept as before, for the person the session was opened
for.

### The lamp's own lines

A line the lamp begins itself, a turn it writes or a due reminder, is
admitted as the room's (`ScopeSnapshot::room()`, #1794): a skill's say, a
wellbeing nudge, an agent's task news, a care line. On a personal lamp it is
said to its owner, yet the owner's thread and memory never had it. With
`PAI_LAMP_LINES_OWNER=on` in the voice's unit (#9373, off unless set, on
in the product with the memory stack, #9390; passed to the second route's worker only), such a line is admitted in the
owner's scope when:

- the lamp has an owner, by the memory id `known_faces::owner_snapshot`
  binds (refreshed off any reply's path, `keep_owner_fresh`);
- `PAI_DESK_OWNER_HOLD` is on and the owner or nobody is at the desk
  (`at_desk`, "Who is at the desk" in [presence.md](presence.md)): a known
  person or someone unknown there, and it is the room's. With the hold off
  the desk always reads nobody, so it can't say who is there, and every
  line stays the room's (the Reviewer-lead's P2 on #9383);
- a reminder was set by the owner or by no known person
  (`reminder_rows::creator`, `PAI_SERVICE_RECORDS_REMINDERS`): one another
  known person set is theirs, and stays the room's;
- the camera is allowed to memory, as a face's scope must be.

Else it is the room's, as before. A written turn that goes on from a
person's own line is never the lamp's: a look, a skill's search, an add-on's
quoted line, the walk's ask for a name, the ask again after a cut-in, and a
holding answer's go-on (`lamp_lines_owner::written_own`). The owner's scope
is sticky (`ScopeSnapshot::lamp_line_of`, "A name the eyes hold" below): the
owner's memory is read for it and a keep is kept as theirs, but no forget,
correction, rule or yes runs on it, it has no owner present for the
connected services, and it holds no one through a gap. One rule
(`lamp_lines_owner::of`, through `Engine::lamp_line_owner`) decides both the
turn's scope (`Engine::memory_scope`, a written turn and a reminder) and the
thread's note of a written turn (`worker::keep_written`), so the note goes
with its answer. A reminder is still kept out of the journal; its exchange
is the owner's in the thread. Telling it to the owner's next turn is #9364's
("The lamp's own lines" above, with both switches).

Not covered: the Live route (`PAI_VOICE_ROUTE=gemini`) keeps admitting
written turns and reminders as the room's, and a skill's look walk that
gives up (`look_walk_gave_up`) or a face from a photo asked about is not
told apart from the lamp's own line. Tests:
`lamp_lines_owner::tests::each_kind_is_the_owners_with_an_owner_and_the_rooms_without`,
`lamp_lines_owner::tests::off_each_kind_is_the_rooms_even_with_an_owner`,
`lamp_lines_owner::tests::a_turn_going_on_from_a_persons_line_is_never_the_lamps_own`,
`lamp_lines_owner::tests::someone_else_at_the_desk_keeps_it_the_rooms`,
`lamp_lines_owner::tests::without_the_desk_hold_each_kind_is_the_rooms`,
`lamp_lines_owner::tests::a_reminder_another_person_set_stays_the_rooms`,
`second_provider::tests::the_lamps_own_lines_are_admitted_in_the_owners_scope`
and
`second_provider::worker::tests::the_lamps_own_line_is_kept_in_the_owners_thread`.
Off, every such line is the room's, as before.

### A known face lost for a moment

A request's scope is the known face fresh as it is admitted, and the eyes'
known file is fresh for 4 s after they last see the face. So on lamp-4ace on
20 October at 12:13, someone known who was lost for a moment mid-conversation
had their next line's memory calls go to the room's scope (#2176 row 5b).

With `PAI_FACE_GAP_HOLD=on` (off unless set), on the Second route, the face
cache (`memory_scope::FaceCache::replace_seen`) keeps that known face through
a gap, only while all of these hold:
- **The eyes see no face at all:** their newest unexpired look
  (`humans/faces/tracked`) is empty. A hand across or a step out of the
  picture holds; a head turned away is usually still a face in their look,
  so it doesn't. Any face in view may be someone else's, and no look is not
  knowing, so either holds nothing.
- **The lamp was just talking with them:** it answered a turn of theirs
  aloud within the gap (`FaceCache::answered`, at a turn's end when its own
  answer's audio went). A line left unclear, judged not for the lamp
  (`not_for_me`), held or given up marks no one. So someone who gets up and
  goes isn't held for whoever speaks next from out of the picture, unless
  they go within 12 s of the lamp's last answer to them. The answer is
  marked at its end (the turn's complete). A request of no words, such as
  the sound of someone turning away, is never answered, so it marks no one:
  it neither starts the gap again nor ends it, and the question after it
  is held. On the first
  exchange there is no answer yet, so a face lost before it ends is the
  room's.
- **A held line is answered from the conversation as it stood** (the first
  builder's 22:10 and 01:43 on #2265): someone who left within that window
  may not be the one speaking. A line whose scope is kept only by the gap
  (`ScopeSnapshot::held`) is declared none of the functions that read or
  write someone's memory, rules or face, or grant something as them
  (`MEMORY_CALLS`: `recall` and its search, `remember`, `forget`,
  `forget_everything`, the three rules', `remember_my_face`,
  `forget_my_face`, `tell_others_i_was_here` and `photo_face_yes`;
  `Services::chat_without`), and any of them written anyway is refused and
  told why (`run_tool`), even if the face is back by the time it runs: the
  line's scope is fixed as it is admitted. A photo refusal (`photo_face_no`)
  remains available. The former visitor tools are never offered. An
  unsolicited `tell_others_i_was_here` still meets the held-line check and
  `dont_tell_others_i_was_here` still reaches the unavailable response. It is told no memory note and no memory hits
  (`PAI_SECOND_MEMORY_HITS`), and its scope runs no one's held forget
  (`forget_asker`, #2340); the reviewer's P2s on #2449 and #2616. It is told
  the conversation as it stood, its exchanges, as before.
- **A held line is never journalled** (the reviewer's P2 on #2616): it is
  kept out (`remember::keep_out`) as it is admitted and again before its
  words reach the thread (`keep_scoped`), so neither its end nor a later
  hand-on sends it to the journal, as theirs or anyone's. Its exchange stays
  in the spoken thread, so the conversation carries on when they look back.
- **Within the gap:** up to 12 s (`GAP`) past the face's last fresh
  sighting, which is the known file's 4 s freshness, so up to about 16 s
  after the eyes last saw it, and up to 12 s past the end of the lamp's last
  answer to them, whichever ends first. Holding never renews it. It was
  8 s until lamp-c0a4, where a person who turned away and asked again took
  8 to 9 s from the end of the lamp's answer (the first builder on #1722,
  21 Oct). A face last seen as the answer ends stays fresh 4 s more, so
  there the answer's 12 s end first.

A different known face is theirs at once, and a privacy change revokes a held
face as it does a fresh one. On the second route the held
scope also decides the exchange's thread, like any admitted scope: a line held
for them is kept in the thread as theirs but never journalled, and the first
line past the gap, admitted as the room's, is journalled as the room's. With
that switch off the exchange stays with the person counted at the lamp
(`known_faces::Presence`, 30 s), and a held line is still never journalled. Without a bus root for the eyes' looks, nothing is held.
The Live route is not covered.

**For the conversation, with `PAI_FACE_NO_FACE_HOLD=on`** (off unless set,
on in the product unit; the sticky plan's T1, the owner's call on #7933, 20 Nov 01:55, which overrules #7814's held-only condition and the first builder's privacy P3). The same hold
with the conversation's bounds instead of 12 s (`memory_scope::Gap::no_face`):
up to 30 s past the face's last fresh sighting (`NO_FACE_SEEN`, the eyes'
`GONE_AFTER`) and 2 min past the lamp's last answer to them (`NO_FACE_QUIET`),
whichever ends first, never renewed. Under the plan's single-user decision
the held line is theirs, `ScopeSnapshot::sticky`: their memory is read (its
note theirs, the room's only when the held line's name was one the eyes
hold, S5), a keep is kept and the exchange is journalled as theirs. The accepted risk, as
the plan states it: someone off camera in that window is answered from the
person's memory. It still runs no forget of any kind, correction, rule or
yes, and is never the owner present or alone ("A name the eyes hold"). Any
face in view ends it; another known face takes the line at once. With it on,
`PAI_FACE_GAP_HOLD`'s 12 s is not used.

### A name the eyes hold

The sticky identity plan (face-recognition-sticky-identity-plan.md), only
with `PAI_FACE_STICKY=on` in the voice (on in the product unit;
`known_faces::sticky_on`), beside the eyes' own switch (eyes.md, "Sticky"):

- **A held name is theirs, with less trust.** The face
  cache reads the eyes' held mark beside the known file (`known-held`, fresh
  for 3 s, `known_faces::held_mark`). A line whose scope comes from a name the
  eyes hold, not match, with a face in view or none (the owner's call on #7933, 20 Nov 01:55, which overrules #7814's held-only condition and the first builder's privacy P3),
  is `ScopeSnapshot::sticky`: their
  memory is read and a keep is kept as theirs, as the one-face rule with reads
  does, but no forget of any kind, correction (`remember` with `replaces`),
  rule, role or face function runs on it, nor any held forget's yes, the
  single-item yes (#5627) included (`second_provider::one_face_refused`,
  `ScopeLease::sticky_held`, `tools`); only undoing the line's own keep runs.
  Nothing is asked about it, and no face or voice check is added to any
  confirmation. Narrowed to the room, nothing of this is left. Its memory
  note, though, is the room's, never theirs, with `PAI_PRIVATE_ROOM` off: a
  name the eyes hold (`ScopeSnapshot::note_person`, S5; "Second route
  context scope").
- **Never the owner present or alone.** A sticky line, from the mark or the
  no-face hold, has no owner in `services::owner_among`. While the mark is
  fresh, the checks
  that read the eyes' known file for a private read-back see nobody
  (`known_faces::known_for_owner_checks`, `held_now`): diary, mail and the
  services' sends (`services::owner_sees_alone_now`, `owner_alone`,
  `seen_saying_owner`), a run's written result (`run_write_yes`) and the
  said-once scope (`said_scope`); a held line has no owner in
  `services::owner_among`.
- **A tiny far face is no one, for the name only.** The by-default name
  (`person::someone_else_now`) counts only near faces, at least 0.10 of the
  picture's height (`known_faces::NEAR_ENOUGH`, `most_near_faces_lately`):
  a face far in the background never makes "more than one face in view"
  or "an unknown face in view" (lamp-74ff, 19 Nov 12:07:29, a face 0.08
  tall behind the owner; the owner's call on #7933, 20 Nov). The private
  read-backs' "owner alone in view" checks still count every face.
- **T6, a lone match takes the room's lines.** With
  `PAI_MEMORY_FOLLOWS_FACE` too, a conversation started as the room's
  follows the caller's face when they are first matched alone: lines with
  nothing to tell them by (no print, no face) go with them as long as no line
  showed another voice or face (`follows_face::theirs_alone`,
  `remember::follow_face`). A line that showed someone else keeps every line
  where it was. Only a match anchors it: while the eyes' held mark is fresh,
  `follows_face::known_now` reads nobody, so nothing moves on a held name.

**T9, a carried line is journalled** (on in the product by the owner's call
on #7933, 20 Nov 01:55, always on since 11 Dec; the second route). A line carried as its
person's and read as theirs (`PAI_CONVERSATION_CARRIED_MEMORY`, their face
the one face in view through it) is journalled in their record, not kept out
(`worker::keep_out_scoped`), and the journal says so once per request, not
once per output event, with the request and a count, no words and no name. No forget runs on it, it is never summarised,
and "never forgets" stays. A line held by `PAI_FACE_GAP_HOLD`'s 12 s is
still kept out.
- **Why a line is the room's.** Whatever the switch, a heard line admitted as
  the room's says why on the journal: `memory scope the room's: snapshot
  empty: known stale, a known face last fresh 4200 ms ago (lines the room's
  so far: known stale 1, no known 1, never known 0)`, a reason (`known
  stale`, `no known`, `never known this conversation`) and counts since the
  start, no name (`memory_scope::room_line`, the plan's T0).

Off, nothing reads the mark and every line is as before.

### The owner turned away

Only with `PAI_OWNER_AWAY_KEEP=on` and `PAI_DESK_OWNER_HOLD=on` in the
voice (#9374, off unless both are set; presence.md, "Who is at the desk").
The 28 Nov vision baseline found the owner's "remember …" said while they
looked down at a phone kept as the room's: no face named, so no scope. On
the second route, a heard line admitted as the room's with the camera
allowed, whose late look (#2807) named no face for it (a face named but
refused, another face seen speaking the line, is not this) and that no
one-face rule took, is kept for the owner when they were named at the desk
within 5 min and no other face, known or one the eyes named nobody for, was
seen since or beside them, and the one-face rule's tracker
(`PAI_PERSON_SCOPE_ONE_FACE`) is there and has heard no other voice in the
conversation. With no tracker it fails closed: nothing could have heard an
off-camera guest, so the line stays the room's (Seventh's P1 on #9382).
A look since with the faces in view not known (the eyes not reporting)
ends it too, failing closed (Fifth's P3 on #9382).
Decided once, at the line's end before its keeper is recorded
(`at_desk::owner_away`, `ScopeLease::keep_for_owner_away`):
- **Kept as theirs:** its plain `remember` goes to their scope, and its
  exchange is journalled in their record, as a one-face line's
  (`ScopeLease::keeps_for`, the one place the keep is decided, read by
  `tools`' memory dispatch and its re-check `remember::run_one_face_keep`;
  `memory_scope::one_face_record`).
- **Read as the room's:** recall, hits, the memory note, the thread and
  every other read are the room's as before; reading their memory for such
  a line is #9375, its own switch. It is no one-face line: a yes, a face
  rename's ask or yes, a reminder's read and whom a reminder is set by stay
  the room's.
- **No forget, no correction:** a forget naming what or which reaches
  their scope only to be refused there, as on a one-face line, a bare
  "forget that" runs nowhere, and a correction (`replaces`) is refused as a
  forget is, since it retires the old fact
  (`ScopeLease::corrections_need_mouth`, Seventh's P2 on #9382): nothing
  saw the mouth say it, and the lamp asks them to say it where it can see
  them.
- **As before:** a line past 5 min, with another face or voice since,
  carried into a conversation going on, held by a gap, admitted as
  someone's, with the camera closed to memory, on the Live route, and the
  lamp's own lines (#9373). Another voice heard after it is decided does
  not take it back: the another-voice narrow covers only one-face,
  hits-face, named and carried lines. A narrow of the line itself
  (`ScopeLease::narrow_to_room`) still makes it the room's, keep and
  journal too.

Any face in view not freshly matched as the owner ends it from that look on,
a face the eyes only hold a name on among them, sticky or unsure
(`PAI_FACE_STICKY`'s held mark, or the eyes' unsure hold's name moved aside,
#5738; `memory_scope::Naming`): a held name is no naming at the desk, and its
face counts as one named nobody (`at_desk::Desk::saw_marked`; S5 on #9374: a
guest shown where the owner's face had been can carry the owner's held
name).

Off, nothing is decided and every line is as before.

### The session person

Only with `PAI_SESSION_PERSON=on` (off unless set, on in the product unit by
the memory owner's decisions of 23 Nov on the session-user proposal; the
second route, `process::session_person_worker_environment`,
`Engine::keeping_session_person`, `session_person::SessionPerson`). It needs
the eyes seeing who speaks (`PAI_SECOND_SPEAKING_FACE`, `PAI_EYES_SPEAKING`);
without them the journal says so once and
nothing changes.

One session person per conversation. It changes one thing:

- **A passer-by doesn't take their line.** While the session person's own
  face is in view through a line (in at least one of the eyes' looks, an id
  the eyes say follows it counting as theirs, `face_followed_between`:
  matched, or the face the eyes follow as them under `PAI_FACE_STICKY`),
  another face in view doesn't narrow the line to the room. It is read, kept
  and journalled as theirs, as the one-face rule with reads does
  (`ScopeLease::read_by_one_face`), and no other voice recorded in the
  conversation narrows it afterwards.
- **The one exception.** A face not theirs seen speaking the line
  (`speaking_faces::someone_elses`): that line goes to the room. Later lines
  stay theirs.

Everything else is as before: who a line is admitted for (the face cache,
the 30 s hold only while no face is in view, the eyes' held name, another
enrolled person taken on their takeover looks); a misread on their followed
face stays theirs, but a name the eyes removed is never brought back from
the same track for a session (#9112); forgets, corrections, rules and yeses
need their mouth
seen saying the line, or the single-item yes (#5627), as on a one-face line;
the private read-backs' "owner alone in view" never counts a session as
alone.

| Starts | Condition |
|---|---|
| A person's session | No session open, and a line admitted for them by a real match (not held, not sticky, so never a rematch) with their face in view. |
| A room's session | No session open, a line admitted as the room's with a face in view, and the face cache not cold (`COLD_FOR`). |
| A person's, in a room's session | Their real match in view, and either their own face seen saying the line or no other face in view (the guest gone); with `PAI_ONE_FACE_FORGETS_ON_YES` on (the memory owner's call Q2 of 1 Dec on #8654), also no face not theirs seen saying it, the guest still in view and silent. Until then their lines are judged as before. |

| Ends, the first of | Read from |
|---|---|
| The conversation closed (a spoken stop, a paired computer's turn end) | `thread::Thread::closed_at`, past the session's start |
| Privacy or the camera changed | the face cache's generation (`FaceCache::invalidate` from `memory_camera`) |
| A line not admitted for them with a face in view: gone past today's hold, or another person taken | the line's admitted scope |
| 2 min past the lamp's last answer in it | `memory_scope::NO_FACE_QUIET`, from `Engine::memory_answered` |

No number of its own: the 3 looks, the 4 s freshness, the 30 s hold and the
eyes' takeover are the ones above. The journal says, with the request and no
name: `memory session: began for a known person`, `began for the room (a face
not known in view)`, `theirs: another face in view, none not theirs seen
speaking it`, `the room's: a face not theirs seen speaking it; later lines
stay theirs`, and `ended:` with the reason.

A look (#8019) asked on a session line goes on in
the asker's scope (`look_scope`, `look_hits_scope`: the line was read as
theirs). As the look begins, `asker_still_alone` wants no other face in view;
with the session, `look_in_session` keeps it theirs while
`SessionPerson::looks_for` holds: the session still theirs, in the same
generation, not closed or quiet. A passer-by doesn't take it; privacy does.

**The seat swap.** With `PAI_FACE_FOLLOW_NEAR_NEW_ID=on` the eyes' `follow_near`
follows a new id in the held face's place, and the voice can't tell it from
their own followed face. So pai-eyes reads `PAI_SESSION_PERSON` too: with
it on, a new id follows only within `who::FOLLOW_GAP`, 5 s from the last
look that saw the face (row 5 on lamp-06c1, 20 Nov: covered faces were lost
0.2 to 3 s, plus a margin; the memory owner's choice "B with 5s", 23 Nov).
A new face sitting down there later is not named, and its line is the
room's. Off, any gap within the sticky hold follows, as before.

### A guest's words in the room's memory (`PAI_MEMORY_GUEST_MARKED`, #8639)

On in the product (`pai-voice.service`); the second route reads it
(`process::second_route_worker_environment`), with the Days memory.

The memory owner's calls (asked in this session, posted on #8639):

- **27 Nov 2026, 17:42:** a guest is an unknown face only: an unknown face in
  view, with no known face seen in the last 2 minutes and no session person.
  With nobody in view, or after a one-turn misread, the line stays the
  owner's. A guest's words: "go to the room memory or something, like if
  owner/enrolled user want to ask about visitor converstaion, we can tell
  them". The private-room leak (service records told to whoever speaks):
  "Keep as today".
- **27 Nov 2026, 17:58:** "use guest, W1-W3 ok, expire after 30 days": the
  model-facing lines say *guest*; a guest's kept facts expire after 30 days,
  as their exchanges do. A guest still hears the household's room notes, as
  today. "Forget what my guest said" is not built.
- **27 Nov 2026, 21:06, the first builder's ruling on #8903 (c7220367618),
  option b:** "a line is a guest's only while an unknown face is in view
  **alongside** a known one, so the owner is there with them. An unknown
  face alone stays the owner's." It narrows the memory owner's "unknown
  face only" call, which the owner can widen later.
- **30 Nov 2026, 15:1x, the memory owner's call on #8903, "Mine, unless
  stranger is seen":** with a fresh known face and an unknown face both in
  view, a line is the known person's unless the unknown face is seen
  speaking it; a line the unknown face is seen speaking is the guest's, kept
  in the room's memory marked `said_by:"guest"`, so the owner can later ask
  "what did my guest say?". It replaces option b's mark at admission (two
  faces in view): on the 30 Nov Mac-played row 9 of 10 guest lines were
  marked so and then taken as the known person's, while the one line the
  unknown face was seen speaking went to the room unmarked.

**Who is a guest** (the memory owner's 30 Nov call, "Mine, unless stranger
is seen"). A heard line admitted with the camera allowed for a known person
(the face cache names them), their own face (or the face the eyes follow as
them) in the eyes' looks through the line, and a face not theirs seen
speaking it (`speaking_faces::someone_elses`, the same reading that sends
the line to the room under `PAI_SESSION_PERSON`): judged at the line's end
(`second_provider::guest_seen`; `remember::guest::mark_line` holds the
newest 16 guest lines by request id). Such a line goes to the room, marked,
inside the known person's session or not. A line no face not theirs was
seen speaking stays the known person's (the session person's rule may keep
it as theirs) or the room's as today, and is never marked: two faces in
view at admission alone mark nothing. An unknown face alone, seen speaking
or not (an owner the eyes miss: backlight, a profile, back at the desk in
the evening), the known person named but their face not in the looks, no
face enrolled, nobody in view, the owner alone, and a one-turn misread are
never guests: those lines stay as today, unmarked. When unsure, no guest
(the Reviewer-lead's P3s on #8903): the line must be admitted on a fresh
match, never a name the eyes hold or `PAI_FACE_STICKY` keeps past a miss,
as the session person's rule reads it; the known person's own mouth must be
read still by the mesh in the line and speaking in none of its looks
(`SpeakingFaces::read_still_by_mesh`): the product's eyes mesh the largest
face only and a smaller face's corners hold still while it talks, so a
larger guest's moving mouth never takes a line the known person may have
said; and no one but them may be enrolled (`remember::guest::only_enrolled`,
the eyes' names as last read, about once a minute): the eyes' known file
names one person, so another enrolled person whose print fails beside them
looks a stranger, and their line is never a guest's. So with more than one
person enrolled, or the names not yet read, no line is marked, and with the
product's eyes a line is marked only
when the known person's face is the larger. The journal says `request N: a face not the known person's seen speaking it
beside theirs, a guest: marked for the room's memory
(PAI_MEMORY_GUEST_MARKED)`. The marks are kept by request id alone: every
admitted line clears its mark at admission and sets it only when judged a
guest's, so a request id used again finds its own.

**What is kept.** A guest's words are kept in the room's memory as before
(the 30-day raw exchange, and a room kept fact), now marked: the room's
`append_linked` and `remember` carry `"speaker":"guest"`, a row of the
memory's `speakers` table. A person's own write never carries it. A guest's
kept fact expires after 30 days, with the exchanges. A guest's correction
retires only a guest's kept fact: the household's stays active, and the
guest's words are kept beside it as the guest's (the Reviewer-lead's P2 on
#8903). A household keep never reuses a guest's kept fact: with
`PAI_MEMORY_REMEMBER_ONCE`, the household's `once` keep of a guest's words,
a correction in those very words included (`Days::restates`), is a new,
unmarked fact beside the guest's, told as the household's and kept when the
guest's expires (Reviewer-four's P2 on #8903, `Days::kept_already`). A
guest's `once` keep of the household's words still finds the household's,
which stays unmarked.

**Talk notes.** They follow the room's rules, as before (the Reviewer-lead's
ask 1 on #8903): with `PAI_CONVERSATION_SUMMARY` on, a room conversation
with a guest's words in it can still make a room talk note. It is told as
the room's, not marked, and, like every talk note, not expired at 30 days
(`Days::maintain` keeps `category='talk'`). Observation proposals about a
person are dropped (`PAI_MEMORY_PERSONAL_NEEDS_FACE`), as before. So a
guest's words can still reach the household's memory through a talk note;
only the exchanges and kept facts are marked and expire.

**What is told.** A recall item a guest said says `"said_by":"a guest"`, and
the answer's scope adds W1: "Items with said_by were said by a guest, someone
the lamp did not know: tell them as the guest's, never as the asker's or the
household's." Recall takes `guest` (W2: "true for only what a guest, someone
the lamp did not know, said here."). W2's other half, "For what a guest
said, give guest true." in recall's description, is left out: under the
product's switches recall's description is 1,020 of a function's 1,024
bytes, and with it 1,060, so recall would be dropped. A recall with it asks
the room's memory alone, for whoever asks (the owner on camera, an enrolled
user, or the owner off camera by the private room), with no talk notes,
within the same 6 entries and 2,400 bytes. It skips the unplaced-self guard
(#4196): "what did my guest say?" asks about the guest, never the asker. So
an unknown asker, a guest too, can list earlier guests' lines (the
Reviewer-lead's ask 3 on #8903); the room's exchanges were already open to
them. A guest's kept fact is told "A guest said: …" (W3) in the session note
and the hits, so it is never told as the household's; it is then never also
"Someone in the room said: …". So the owner who asks "what did my guest
say?" hears, in the model's words, something like "Your guest said the coffee
here is lovely and asked about the weekend."

**What does not change.** The private room's service records, reminders and
app lines are as today (call 3). A guest still hears the household's room
notes, recall and hits (call 4). "Forget what my guest said" is not built. An
older memory that refuses the speaker keeps the line without it (journalled
once, as the room speaker's). A refused guest's mark stops only
the guest's marks for the run, and a refused person's id only those, each
counted apart (`RoomSpeaker::guest_refused`, the Reviewer-lead's ask 4 on
#8903). One that refuses `guest` on a recall is asked again without it. The
journal's guest line (above) has no word or name. Off, nothing is marked and
every word is as before.

| Limit | Value | Where |
|---|---|---|
| Faces for a guest | the known person's own face in the eyes' looks through the line, fresh (not held or sticky), its mouth read still by the mesh and never speaking; a face not theirs seen speaking it; no one else enrolled | `second_provider::guest_seen` |
| A time window for a guest | the line's own span, its start to its end; no other window | `SpeakingFaces::face_followed_between`, `speaking_faces::someone_elses` |
| Guest lines held by request id | the newest 16 | `remember::guest::LINES_HELD` |
| A guest's exchanges | 30 days | `--keep-days 30`, `pai-memory.service` |
| A guest's kept facts | 30 days, the same day as the exchanges | `Days::maintain` |
| Recall, the guest filter included | 6 entries, 2,400 bytes | `remember::RECALL_ENTRIES`, `RECALL_BYTES` |

Tests: `remember::guest::tests`, `second_provider::tests::guest_words`,
`second_provider::tests::person_scope_seen` (the guest lines, with
`an_unmatched_face_is_no_guest_while_another_is_enrolled_or_the_names_are_unread`,
`a_guests_moving_mouth_marks_no_guest_unless_the_known_face_is_read_still_by_the_mesh`
and `a_name_held_sticky_beside_a_speaking_face_marks_no_guest`), and the
memory's `tests/guest_room.rs`.

### Live route session scope

With `PAI_LIVE_SCOPED_SESSION=on` (off unless set), a spoken line on the Live
route goes only into a session opened for the person it was admitted for
(`crate::scoped_session`). Whose a Live session is otherwise follows the
counted person, who changes only after someone else known has been named for
10 s; a line admitted meanwhile for B went into A's session, which already holds
A's kept things, thread and conversation.

- **Someone known in another known person's session:** the line is not sent.
  It fails as not delivered (the same report as a line refused for a lost
  connection), and the session is opened again, fresh, for B between turns.
  B's next line is answered in B's own session. The cost is that first line.
- **For two minutes after a line admitted for someone known**, the session is
  theirs, ahead of the count of who is at the lamp (`Thread::admitted`), so
  the count catching up later does not open it again for A. Closing or
  changing the camera forgets it.
- **Two or more known people taking turns** within two minutes share a room
  session, told neither's kept things or thread: one line is lost when the
  second first speaks, and none after, however often they alternate (the
  reviewer's P2 on #1865). Once only one of them has spoken in the last two
  minutes, the session is theirs again, opened between turns without
  refusing a line.
- **Not refused:** a line admitted for the room, any line in a room session
  (it holds nobody's private context; the session is still opened again for a
  known person between turns), and written requests and reminders. A known
  person who keeps talking turned away from the eyes keeps their session, as
  before.
- **Latency:** the check is a mutex and a comparison before the line is sent;
  the new session costs one session open between turns, as any renewal. Not
  measured on a lamp, and no lamp run yet.


The added admission work targets less than 100 microseconds: no filesystem or
network I/O and no waiting for the cache mutex. Privacy invalidation is atomic
and an in-flight refresh cannot restore an invalidated observation. This is a
design target, not a measured lamp latency result; target-hardware first-use
and repeated-admission measurements remain outstanding.
