# Schedule: timers and reminders that survive a restart

## Calling Schedule

When enabled, Schedule answers both `call.sock` and the private bus service
`schedule/call` (`pai_msgs/ScheduleCall`). Actions and cloud (pai) and
voice (root) send the same JSON object on either path. The reply body keeps
the socket's exact answer, including refusals and uncertain outcomes. Both
paths share one store queue, the same guards and the same size bounds.
On a bus retry keep the same `call_id` and the original guarded request.
A queued change must start before both the call and store deadlines.
Only the receipt on `schedule/call/done` is public. Existing callers still
use the socket.

## Evaluation request observation

`cargo build -p pai-schedule --example recovery_timer` builds a separate
Linux-only evaluation tool. Product units do not install or invoke it.
Its observation mode's four arguments are the stored intent's store ID, expected revision,
request key and duration in seconds. IDs and keys are 32 lowercase hex
characters; numbers are canonical unsigned decimal. The caller must read
these from its own durable intent, recorded before the sole guarded Set.

The tool uses the existing bounded client on the fixed Schedule socket. It
sends only Status and unfiltered ListSet requests. It checks one store and
revision across every page and the final status, strictly advancing item
IDs, a complete cursor sequence and an item count matching both statuses.
It examines at most 128 items in at most 128 pages of up to eight items;
the reply byte cap can make a page smaller. All socket calls share five
seconds, with at most one second per call. The caller must apply an outer
eight-second process bound as well; filesystem or process stalls are not
an observed absence. No retry or mutation request is sent by observation mode.
Schedule retains its normal read-side clock maintenance and offered-item
bookkeeping; any resulting revision change makes this observation incomplete.

The JSON output has numeric fields only: `version`, `state`, `code`,
`revision`, `id`, `delivery` and `due_unix_ms`. Exit 0 means an observation:

- State 1: exactly one active item has the saved key. It is a room-owned,
  unsnoozed, non-repeating timer on delivery 1, with its original due time
  equal to creation time plus the recorded duration. The item identity and
  snapshot revision are returned. This is a candidate for a later check,
  not permission to cancel without another guarded read.
- State 2: the complete snapshot has no active item with that key and its
  revision exceeds the saved Set guard. The original guarded Set cannot
  newly commit at that obsolete revision. Exact replay of a previously
  completed request returns its existing receipt rather than creating one.

State 0 and exit 3 mean incomplete: code 1 input, 2 transport, 3 snapshot,
4 candidate metadata, 5 equal-revision uncertainty, or 6 non-Linux host.
Any other exit or missing output is also incomplete. A repeated key, later
delivery, changed duration, person-owned item, missing readback metadata or
inconsistent snapshot yields no candidate. A revision equal to the saved
guard never establishes absence, even if the current list is empty.

Before consuming either successful state, the future worker must hold the
recovery lock and establish that the single creator ended or is fenced by
the closed generation. It must never resend Set during recovery. Before
cancelling a candidate it must re-read the same store, request key, ID,
delivery and due time, and use that read's revision guard. A concurrent
change keeps recovery incomplete. Observation alone does not provide saved
intent, generation closure or cancellation. The separate creation mode below
records intent, and restoration mode reconciles it. Kit integration remains
unimplemented.
Existing kit/runner pins are unchanged. No device timing or full recovery
claim follows from this component.

Host tests use the real Schedule engine and private SQLite stores for
normal matching, later mutation receipts, paging through all 128 items,
natural acknowledgement, snooze, room/person ownership, duplicate keys and
the revision boundary. Altered replies exercise missing fields, cursor
errors and changed snapshots. Every request made by the observer is checked
to be one of its two read operations; synthetic labels never enter output.

## Evaluation fixture preparation

`recovery_timer prepare-shared GENERATION` prepares a fresh generation before
any creation job is dispatched. This Linux/root-only mode inherits the held
recovery lock on standard input, using the same identity and close-on-exec
checks as `restore-shared`. The caller keeps its descriptor through staging.
It creates `/var/lib/ee9784-ab/receipts` exclusively beneath the existing
root-owned stage parent, syncs the parent, commits an empty schema-2 ledger,
and writes/syncs the exact mode-0600 generation file last. No Schedule socket
is opened. The caller must bound the complete process, including sync, to
40 seconds and treat every nonzero exit or timeout as incomplete staging.

An existing directory, even a partly prepared one, is retained and refused;
preparation never clears or replaces history. A failed preparation admits no
creation job. Creation now requires an existing intents directory and stored
snapshot before any Schedule call. Restoration can close a prepared empty
generation with no Schedule calls; missing history still stays incomplete.
Preparation's exit-zero numeric receipt has state **3**, with version 1 and
all other fields zero. State 3 means prepared, not restored or ready for audio.
Errors retain the state-0/code/exit-3 schema. Artifact rebuilding, shell staging,
manager dispatch and the exact device drill remain integration work.

## Evaluation fixture creation

The separate `recovery_timer create GENERATION KEY` mode records and creates
one scene-D room timer. It is Linux/root-only and requires the existing
private `/var/lib/ee9784-ab/receipts` stage, its exact generation file and
durable ledger from preparation.
It takes the same `/run/ee9784-ab-putback.lock` as recovery, then checks the
generation and absence of `closed` while holding that lock through completion.
An occupied lock returns incomplete immediately. Generation mismatch, a
closed stage, symlink components or unsuitable ownership/modes make no
Schedule call. This is a cooperating-root contract, not protection against
another root process deliberately replacing the lock or stage.

The timer's duration is fixed at 450 seconds and its label matches the sealed
scene-D source. The helper sets no person. Generation and operation key are
32 lowercase hex characters chosen by the stage owner and dispatcher; there
is no caller-supplied timer text, duration or socket in this mode. The source
comparison in #10421 must still be repeated on the selected sealed source.

The ledger lives under `receipts/intents`, using Schedule's existing private
SQLite `Store` as an opaque snapshot store. This is separate from the live
Schedule database. Its schema holds generation, store ID, exact revision,
operation key, duration and numeric outcome, never the label. Schema 2 adds
cancelling/done outcomes to pending/owned; schema 1 pending/owned snapshots
are read and written as schema 2 at the next commit.
There are at most 64 records and 65536 snapshot bytes. Malformed records,
another generation/store, a regressed revision, any non-owned operation, a
repeated key or a full ledger stop creation. Records are retained; archival
belongs to explicit staging.

Creation reads Status, commits and syncs the pending guard through `Store`,
and only then sends one guarded Set. It verifies the committed reply and the
observation reader's exact candidate before committing the owned receipt.
No Set is retried. Every failed commit ends the invocation, including a
commit that may already be durable. Lost replies or failed readback retain
the pending record. A repeated key is refused even after an owned commit.

Creation has one 15-second IPC budget, at most five seconds per exchange.
Its manager-owned service must retain the existing 60-second RuntimeMaxSec,
five-second TimeoutStopSec and control-group termination boundary; filesystem
sync is outside the IPC budget. The dispatcher must retain the same key for
that one operation and never launch a second operation after an uncertain
reply. The helper itself does not launch the manager service.

Output uses the observation schema: state 1 is verified and durably recorded
ownership; exit 3/state 0 is incomplete. Additional codes are 7 ledger/path
storage, 8 generation/closure, and 9 busy recovery lock. Code 6 also covers a
non-root creation invocation. No label or raw error is printed.

The existing kit still dispatches its previous worker. These modes are not
installed, launched or reconciled by it. The next integration must invoke
restoration below and verify its result before removing the stage. Do not
treat the creation component alone as a complete restoration path. Host controls
include SQLite intent visibility before Set, lost replies, commit errors
before/after durability, a replaced store, repeated keys, path modes/links,
and a killed child whose pending intent survives and whose lock is released.
That child uses a synthetic Set boundary, not a device or a real systemd unit.

## Evaluation fixture restoration

`recovery_timer restore GENERATION` is a separate Linux/root-only invocation.
It takes the same nonblocking exclusive recovery flock as creation, checks the
private stage and generation, and syncs an empty `closed` marker and its parent
directory. Existing root-owned regular single-link markers with mode 0600 or
0644 are accepted. The generation stays closed on every later error. Only then
does it open the existing private intents directory and ledger; missing history
is incomplete, not an empty successful run. No Set is sent during restoration.

Each pending, owned or cancelling record is observed using its retained store,
key, original guard and duration. A complete absence at a later revision is
recorded as done. Equal-revision absence stays incomplete. An owned/cancelling
candidate must match its saved ID, delivery and due time; a changed delivery or
other candidate metadata stays incomplete. A cancelling record also requires
the snapshot revision to be at least its retained cancellation guard.

Before Cancel, the helper gets the item again at the exact observed revision,
checks its identity, and syncs a cancelling record with the exact guard and a
fresh 128-bit operation key. It sends one guarded Cancel, checks the committed
reply, then observes absence at a later revision before saving done. The done
record retains the known numeric item identity (or zeroes for a pending intent
that was observed absent) and the revision that established completion. Final
Status must match the store and reach every recorded completion revision.

Any failed exchange, uncertain commit or changed snapshot ends the invocation.
A later invocation re-observes each unfinished record. A lost Cancel reply can
therefore become done after absence is verified; an active unchanged candidate
can receive a newly recorded guard after a fresh read. Already-done records
are retained and make no further Cancel call. Items with other keys are not
selected. Completion means the retained generation was reconciled; it does not
claim an empty Schedule store or alter later user work.

All restore exchanges share 30 seconds, with at most two seconds per call.
The caller must also apply an outer 40-second process bound, including
filesystem work, and treat timeout or missing output as incomplete. State 2
and exit 0 mean every retained record is durably done; state 0/exit 3 uses the
same numeric error codes as creation. A busy lock returns immediately. The
watchdog may retain its existing flock through the shared mode below;
independently acquiring the same lock twice does not work.

### Restoration under the caller's lock

`recovery_timer restore-shared GENERATION` uses standard input as the lock
descriptor, not as a stream of data. A watchdog that already holds the
recovery flock on descriptor 9 can invoke it as follows, while retaining
descriptor 9 throughout the command and its result check:

```sh
/usr/bin/timeout --signal=KILL 40s /absolute/staged/recovery-timer \
  restore-shared "$generation" <&9
```

The helper duplicates standard input with the safe close-on-exec descriptor
API. It checks
that descriptor as an owned regular single-link file, opens the fixed lock
path through verified parents without following links or creating a missing
file, and requires the same device/inode. It then takes/reasserts the exclusive
nonblocking flock on the duplicated descriptor. This shares the caller's
open file description, so the caller's existing lock remains held on normal
return, any error or helper death. It does not unlock that description. A
different file, missing/replaced lock path, pipe, null device or separate
open description blocked by another holder is incomplete before closure or
Schedule access. An unlocked matching description becomes exclusively locked
and stays so until the caller explicitly unlocks it or all its copies close.

The caller must supply its intended lock descriptor and keep the lock file
in place; the same cooperating-root contract as creation applies. It must
also retain its process bound and inspect both exit status and numeric
output. Standard `restore` continues to acquire and release its own flock.
Both forms run the same generation closure and ledger transaction. The kit
does not yet invoke either form. Host controls exercise normal/error return,
a different/replaced/missing path, an independently opened competing
descriptor, and a subprocess killed after inheriting standard input: an
independent lock remains busy until the parent closes its final descriptor.

Host controls cover closure, lock serialization, exact cancellation, unrelated
items, lost Set/Cancel replies, partial completion, equal/advanced revision
absence, changed delivery, concurrent mutation after Get, commit uncertainty,
missing history and retained revision bounds. Manager dispatch, complete lamp
state/readiness restoration, artifact staging, device timing and the exact
runner-death drill remain separate work. The 40-second caller bound is a
required integration limit, not a measured device result.

## What exists and what we take

`pai-schedule` owns a private, durable list of timers and reminders. It resolves
times, retains due occurrences, and serves guarded local requests. The executable
does nothing unless started with `--enable`. Actions exposes its seven tools only
with `PAI_SCHEDULE_TOOLS=on`; Voice declares/routes them with the same exact
switch. Voice's separate `PAI_SCHEDULE_SPEAK=on` consumer (or `skill`;
`reminders::speaks`) may speak due work under the final Voice owner. Both
additions are off unless explicitly set; the product's units set both
(`PAI_SCHEDULE_TOOLS=on` in pai-actions' and pai-voice's,
`PAI_SCHEDULE_SPEAK=skill` in pai-voice's).

The product references were reviewed on 2026-10-14. Apple's
[HomePod guide](https://support.apple.com/en-nz/guide/homepod/apd82db5cb0d/homepod)
and Google's [timer guide](https://support.google.com/googlehome/answer/7028899?hl=en)
establish familiar named duration timers and remaining-time questions. Google's
[voice Tasks guide](https://support.google.com/googlehome/answer/16722329)
provides examples of tomorrow and weekly reminders. Amazon's
[reminder guide](https://digprjsurvey.amazon.com/csad/help/node/GVMW5E8YCNR6AC6E)
explicitly describes snoozing and retrieving missed reminders. We take those
plain user requests, separate cancellation from postponement, and keep missed
work visible. These guides do not establish how those assistants handle power
loss, DST ambiguity, or exactly-once audible delivery. Their pause/resume,
household sharing, and follow-up features are not implemented here.

The V1 review covers `system/schedule/spec.go`, its time and timezone tests, and
[GO-3.19](v1-verdicts.md). We retain strictly future initial calendar selection
and calendar recurrence. We do not copy V1's one-minute polling, five-minute
interval floor, device jitter, 30-minute catch-up cutoff, or global timezone
re-anchoring. The current service retains each missed recurrence until an
explicit receipt advances it. V1's distinction between handing off work and
someone hearing it remains essential.

[Jiff](https://docs.rs/jiff/0.2.38/jiff/) supplies civil calendars and bundled
IANA rules; its
[disambiguation API](https://docs.rs/jiff/0.2.38/jiff/tz/enum.Disambiguation.html)
supplies the explicit gap/fold policies below. `rusqlite` uses bundled SQLite;
transactions use `synchronous=FULL`, DELETE journals, and an additional
directory sync. SQLite's [atomic commit](https://www.sqlite.org/atomiccommit.html)
and [synchronization documentation](https://www.sqlite.org/pragma.html#pragma_synchronous)
explain the storage assumptions. A successful sync still depends on the
filesystem, operating system, and storage honoring it.

Implementation: [time.rs](../crates/schedule/src/time.rs),
[engine.rs](../crates/schedule/src/engine.rs),
[store.rs](../crates/schedule/src/store.rs),
[protocol.rs](../crates/schedule/src/protocol.rs),
[runtime.rs](../crates/schedule/src/runtime.rs), and
[the message contract](../crates/msgs/src/schedule.rs).

## Starting the owner

The disabled command returns an `enabled:false` JSON line and exits without
opening a store, socket, bus publisher, or worker:

```sh
pai-schedule serve
```

An enabled Linux example is below, with example paths for a service user. The
product's unit (`deploy/product/pai-schedule.service`) runs it as `pai`
with `--enable --dir /var/lib/pai-schedule/store --socket
/run/pai-schedule/call.sock --zone ${PAI_ZONE} --bus-root /run/pai-bus
--kernel-clock`, both folders made 0700 by systemd (`StateDirectory`,
`RuntimeDirectory`). All paths supplied here are absolute.

```sh
pai-schedule serve --enable \
  --dir /home/lamp/.local/state/lampOS/schedule \
  --socket /home/lamp/.local/state/lampOS/schedule-socket/call.sock \
  --bus-root /run/user/1000/pai-bus \
  --zone Asia/Ho_Chi_Minh
```

`--zone` takes an IANA name or `system` (#820): the zone the lamp's setup
last pointed `/etc/localtime` at, read through `pai-local-time` as the other
parts read it, and named again at each request, so a re-setup to another zone
is followed without a restart (one line says the change). A later system zone
that names none keeps the last that did.

A zone this build's bundled time zone rules don't know (a newer tzdb's name in
`zone.env`) never stops the part (#1680). A named one falls back to the
system's zone when it names one it knows, followed as with `--zone system`.
Setup links `/etc/localtime` to the same name it writes to `zone.env`, so the
system's zone is usually unknown too, and the fallback is then the fixed
offset `zone.env` also holds, `PAI_UTC_OFFSET_MINUTES` (read from the unit's
environment): `Etc/GMT+3` for -180, so "remind me at 7" rings at 07:00 at the
lamp. It is the offset when setup ran, so it can be an hour off across summer
time, never more. With no offset stored, or one that is not whole hours (no
`Etc/GMT` zone has it), the fallback is `Etc/UTC`, and a new reminder at a
clock time with no zone of its own ("at 7 tomorrow", daily, weekly) is
refused with `bad_time` and a reason, while one in minutes from now, or at a
time in a named zone, is set. One journal line says which, and health warns
("Schedule doesn't know the lamp's zone; a new reminder is set in the fallback
zone's time") with `zone_asked` and `zone`. A reminder already set rings at
the time it was set for, in its own zone. A stored reminder whose own zone
this build doesn't know, or whose offset newer zone rules gave, is kept unread
(below). Tests:
`an_unknown_zone_falls_back_to_the_systems_and_reminders_still_ring`,
`an_unknown_zone_falls_back_to_the_stored_utc_offset`,
`with_no_known_zone_or_offset_a_clock_time_is_refused_and_minutes_still_work`
(`crates/schedule/tests/it/engine.rs`), `an_unknown_zone_is_a_health_warning_not_a_stop`
(`tests/it/runtime.rs`).

`--dir`, `--socket`, and `--zone` are required when enabled. `--bus-root` defaults
to `/run/pai-bus` if omitted; supplying it explicitly
makes the intended bus clear. The store and socket each need an existing parent;
the service can create their final private directory. The socket path is at
most 103 bytes. The store directory must be owned by the effective service user
and exactly mode `0700`; its regular files must be mode `0600`, singly linked,
and owned by that user. The socket parent must be private and owned by the same
user; the socket is mode `0600`. A live socket or another directory owner is
refused. This is a local service, with no HTTP endpoint or network listener.

On Linux, the default boot identity comes from
`/proc/sys/kernel/random/boot_id`. Wall time is considered trusted when
`/run/systemd/timesync/synchronized` is a file, or when the operator explicitly
passes `--trust-clock`. With `--kernel-clock` it is also trusted when the
kernel says a time client has set it (`adjtimex`, as `timedatectl`'s
`NTPSynchronized` and `pai-health --clock kernel`): the real board keeps its
clock with chrony and has no timesyncd marker (lamp-75c9, 2026-10-16), so
without it a lamp needs `--trust-clock`, which also trusts a clock never set
(#830, [offline.md](offline.md)). This is evidence compatible with the existing Health
boundary, not proof of NTP authenticity or clock accuracy. Removing that marker
withdraws automatic trust on the next sample. The service never sets the clock.

Other development hosts require `--boot-id`. A host-only example, using fresh
test directories, is:

```sh
pai-schedule serve --enable \
  --dir /tmp/lamp-schedule-host-state \
  --socket /tmp/lamp-schedule-host-socket/call.sock \
  --bus-root /tmp/lamp-schedule-host-bus \
  --zone Asia/Ho_Chi_Minh \
  --boot-id schedule-host-20261014 --trust-clock --run-for-ms 10000
```

An explicit boot identity must stay the same across process restarts on one
boot and change after a real reboot. It is 1–128 ASCII letters, digits, `_`,
`-`, or `.`. `--trust-clock` is the operator's assertion that wall time is usable;
it does not synchronize it. `--run-for-ms` accepts 1–86,400,000. Duplicate and
unknown options are refused. SIGINT and SIGTERM request shutdown; they do not
delete timers.

## What is committed

`<dir>/schedule.sqlite3` contains one `state` table with a singleton BLOB, under
SQLite `user_version=1`. That BLOB is the engine's JSON `schema:1`: persistent
`store_id`, revision, next item ID, active items, and the most recent mutation's
request and receipt. The store ID is 32 lowercase hexadecimal characters.
Reminder text and the most recent request are private plaintext in this store;
they are not encrypted. File permissions do not defend against another hostile
process with the same UID.

The product's reset plan lists this store (`/var/lib/pai-schedule/store`)
and Voice's delivery folder (`/var/lib/pai/voice/schedule-delivery`)
(`crates/setup/fixtures/reset-plan-product.json`, embedded by install), so a
factory reset wipes them. The store contains personal reminder text, each
person's own: every item keeps who set it, and a voice line hears only its
own and the room's, the ones set by no one ("Whose reminders a line hears"
below).

A new database is prepared as `.schedule.sqlite3.init`, synced, and published
without replacing an existing database. An interrupted, unpublished empty
initialization can be recovered. An existing zero-byte database, corrupt
database, unexpected SQLite schema or `user_version` 0, invalid engine snapshot, unsafe file, or
WAL/SHM sidecar is refused rather than replaced with a blank schedule. A valid
newly initialized schema with no snapshot receives its first engine state.
Checked rollback journals can be recovered by SQLite. Do not remove a database
or its journal to make a startup failure disappear; preserve them for recovery.

The JSON snapshot is read one release forward, following the Tasks boundary in
#1512. Unknown additive fields in the state, items, pending metadata, receipt
envelope, deadlines, elapsed-clock descriptors, and known daily/weekly repeat
variants are ignored. Existing identities, revisions, item and delivery IDs,
text, bounds and deadline consistency are still checked. Opening a current
snapshot does not rewrite it; ignored fields remain on disk until an ordinary
mutation writes this build's known fields. Current files and exact readable
mutation receipts continue to work unchanged.

The cached last receipt is the exception to active-state refusal. Its stored
request uses the strict live `Request`, `Guard` and `When` types. An unknown
operation/tag, extra request field, unreadable receipt, or response that does
not match this build's expected committed effect drops that cache in memory,
with one journal line saying the last mutation receipt was dropped. No request
fields are stripped to manufacture an exact match. Items and the committed
revision are retained: retrying the original mutation with its old revision
receives `conflict`, not another write. Read status and list/get to inspect the
committed work before making a new guarded request. The next mutation replaces
the discarded cache on disk; reopening before then can report its drop again.
An invalid active item still refuses the store even if its receipt is also bad.

Unknown enum/tag values in active persisted work are never guessed or mapped
to a default. A reminder or timer this build can't read at `schema` 1 (an
unknown repeat kind or weekday, a value of another type, a field twice, a
zone its time zone rules don't know, or a newer tzdb's rules for a zone they
do, whose stored offset is not the one they give) is **unread** (#1680): passed over with
one journal line naming only its id, never sounded, snoozed or acknowledged
here, kept in the store byte for byte and written back in id order at the next
save, so the build that wrote it finds it again. It counts toward the 128-item
bound, and health warns ("Schedule kept stored reminders from a newer build
that this build can't read; they will not sound") with `unread`. The part
starts and serves. An item that reads but doesn't hold together (an incoherent
`local`, id 0, empty text) still refuses the store. A new stored value still
needs a `schema` bump, pinned by `a_new_stored_value_comes_with_a_schema_bump`
(`src/engine/stored.rs`). Tests:
`a_reminder_this_build_cannot_read_is_kept_as_it_is_and_the_part_serves`,
`a_reminder_by_newer_rules_for_a_known_zone_is_kept_unread` and two beside
it (`tests/forward.rs`),
`a_stored_reminder_this_build_cannot_read_is_kept_and_the_part_serves`
(`tests/it/runtime.rs`). Live
requests, clocks, public time descriptors and delivery-ledger inputs retain
their strict deserializers. The tolerant deadline readers are private to this
engine's stored items; they do not change a shared digest or wire shape.

A numeric JSON `schema` newer than `1` is recognized before decoding its items.
The owner closes SQLite, renames the complete database without replacing any
existing file to `schedule.sqlite3.newer-<schema>-<unix seconds>` (as
pai-tasks names its own, so a reader can tell the newest), and syncs the
directory before creating the replacement database. It holds the directory
lock throughout. It then commits an empty schema-1 state and writes one journal
line naming the newer schema and retained file. The empty state **keeps the
retained store's identity** and goes on from its revision (one past it) and its
next id, read from the newer snapshot's top level (`store_id`, `revision`,
`next_id`) where they are of this build's shape. The voice's delivery ledger
is fenced to that identity, so it follows: a reminder set after the set-aside
is said, and one in the retained store is gone to it as a cancelled one is
(the reviewer's P2 on #1562). Where the identity can't be read, the empty state
gets a fresh one, and the ledger then refuses new sound (`store_changed`), as
for any changed store. A crash after the rename and before the empty state is
committed leaves an empty store with the retained one beside it: the next
start finds the store empty, reads the newest retained one (read-only), and
carries its identity in the same way, with one journal line (the reviewer on
#1616). The new store accepts normal work; none of the retained schedule is
delivered, merged or silently deleted. A later restart uses the new store.
Keep the retained database for an appropriate newer build; this build does
not restore it. **Never put it back by hand once the lamp has taken new
work:** the ledger would meet a revision that went back (`stale_revision`)
and ids it already holds. Put it back only before any new work, or not at
all.

**Who is told about the retained reminders.** The journal says it once at
start, and a crash between the rename and that line leaves none. So health
says it too, from the file itself: while a `schedule.sqlite3.newer-*` file is
in Schedule's folder, its `schedule` diagnostic is a warning, "Schedule set
aside a store from a newer build; its reminders will not sound", with
`set_aside` naming the newest one (by its trailing seconds), as pai-tasks'
health does for its own (#1554). The folder is listed each time the diagnostic is
published: once a second (`REPORT_EVERY`), and again at each change of
revision or readiness, and a folder that can't be listed says nothing rather
than stopping the part. Removing the file, once someone has looked, ends the
warning. Test: `a_store_set_aside_is_said_in_health_until_it_is_gone`
(`crates/schedule/tests/it/runtime.rs`).

An existing archive name is never clobbered. Rename, sync or replacement failure
refuses startup and poisons the owner; any already-renamed database remains
retained. A backend without durable set-aside support refuses a newer snapshot.
Invalid JSON, nonnumeric/old unsupported schema values and snapshots beyond the
existing 1 MiB bound are still refused. A SQLite `user_version` above 1 (a newer
build's container) is set aside the same way, whole, as
`schedule.sqlite3.newer-db<version>-<unix seconds>`, never deleted, with one
journal line, and the part starts with an empty store (#1680). The version is
read from the file's header before any SQLite connection, so a newer build's
WAL database, or one with `-wal`/`-shm` beside it, is set aside with its
sidecars (named after it) rather than refused by the journal-mode and sidecar
checks. The sidecars are renamed first; a start after a crash between their
renames and the database's keeps the database under their stamp, so they stay
paired. It does so only when the database's mtime is no later than their
ctime and none of its own sidecars would land on a name already there; a stale
leftover from an older crash, or a complete earlier set-aside at the same
version, gets a new stamp. Health names it
as `set_aside`, as above. `user_version` 0 with tables, or a schema it doesn't
expect at 1, is still refused (corruption, not a newer build). Tests:
`a_newer_database_version_is_set_aside_whole_and_a_new_store_begins`,
`a_newer_wal_database_is_set_aside_with_its_sidecars`,
`a_set_aside_cut_before_the_database_rename_joins_its_sidecars_again`,
`a_stale_leftover_sidecar_is_not_taken_as_the_newer_databases`,
`each_set_aside_at_the_same_version_keeps_its_own_stamp`
(`tests/it/storage.rs`), `a_newer_schedule_database_is_set_aside_and_the_part_serves`
(`tests/it/runtime.rs`). A future writer
must bump the JSON schema for new enum values, required fields, raised bounds,
or optional fields whose omission could change scheduling or delivery behavior.

There is one storage owner, protected by a lifetime advisory lock. Each change
is prepared on a copy, committed with `synchronous=FULL`, and followed by a
directory sync before a successful response or new due notice is exposed.
`fullfsync` is requested where supported. Database pages are capped at 16 MiB;
the snapshot is 1–1,048,576 bytes. The active list is capped at 128, including
scheduled, pending, and waiting-for-clock items. A full store refuses another
item; it does not evict an old or overdue one. Cancellation or completed
one-off delivery frees capacity. IDs are increasing and are not reused.

A failed write or sync can occur after the transaction reached disk. The owner
stops accepting work after such a failure. Restart and inspect the committed
state before deciding whether to retry; neither a transport timeout nor a sync
error proves that the mutation did not happen. Files changed or replaced while
owned stop further storage work. Setting a newer snapshot aside is not a
migration of its reminders. There is no automatic migration, remote
backup, factory-reset action, or expiry-based deletion in this component.

## Time rules

The owner supplies `unix_ms`, `boot_ms`, `boot_id`, and `wall_trusted` to the pure
calendar engine. The model supplies a duration or a civil-time request. It must
not calculate an epoch timestamp from a conversation's opening time.

| Request | Meaning |
|---|---|
| `{"kind":"after","seconds":480}` | Eight elapsed minutes, from the current owner sample. Durations are 1–31,536,000 whole seconds. |
| `{"kind":"at","time":"09:00"}` | The next strictly future 09:00 in the configured zone. Omitted `day` and `day:"next"` mean the same thing. |
| `{"kind":"at","time":"09:00","day":"today"}` | Today at 09:00; past or exactly current time is refused. |
| `{"kind":"at","time":"09:00","day":"tomorrow"}` | The next local calendar date, not now plus 24 hours. |
| `{"kind":"at","time":"09:00","day":"2028-02-29","zone":"Asia/Ho_Chi_Minh"}` | An exact valid calendar date and explicit IANA zone. |
| `{"kind":"daily","time":"09:00"}` | Every local date at 09:00, initially strictly after now. |
| `{"kind":"weekly","weekday":"monday","time":"09:00"}` | Every Monday at 09:00, initially strictly after now. Weekdays are full lowercase English names. |
| `{"kind":"every","hours":1}` | Every hour, the first an hour from now, up to the whole minute. `minutes` or `hours`, never both, 15 minutes to 24 hours in all (the first builder on #4710, 2 Nov 17:4x: "a lamp reminding someone every few minutes is a nag"). |
| `{"kind":"every","minutes":90,"from":"08:00","to":"18:00"}` | Every 90 minutes inside a daily window: its start (08:00), then each step while still inside it; after its end, its next start. `from` and `to` are both given or neither, any `HH:MM`; a window across midnight (`22:00` to `02:00`) runs into the next day, and equal ones are the whole day, the same as none. |

Times are exact ASCII `HH:MM` on a 24-hour clock. `9:00`, `09:0`, AM/PM strings,
seconds, unknown fields, and invented relative-day words are refused. Dates are
exact `YYYY-MM-DD`. A zone is a name in the bundled IANA database, such as
`Asia/Ho_Chi_Minh`, `America/New_York`, or `UTC`; a numeric offset is not a zone.
Omitting the zone selects the configured zone for that new request, with
`--zone system` the system's at that moment. Changing the service's default
later, or the system's zone under `--zone system`, does not move existing
reminders: each keeps the zone it was set in.

Every new timer, reminder, and snooze requires trusted wall time, including an
elapsed timer: it needs a durable wall deadline for a later boot. On the same
boot, an elapsed timer uses its stored boot deadline even if wall time moves or
becomes untrusted. Linux uses `CLOCK_BOOTTIME`, so suspend counts toward elapsed
timers. Development hosts use `CLOCK_MONOTONIC`; suspend behavior on those hosts
is not a Linux qualification. Bus stamps separately use shared
`CLOCK_MONOTONIC` microseconds and the host boot identity, matching other lamp
topics. Do not compare a BOOTTIME deadline directly with a bus stamp.

After reboot, an elapsed timer falls back to its persisted Unix deadline. With
untrusted wall time it waits, rather than guessing how much time passed.
That fallback was calculated when the timer was created; a later wall-clock
correction during the original boot does not rewrite it. The same-boot elapsed
deadline stays correct, but the post-reboot estimate can inherit that earlier
wall-clock error. Qualifying clock trust and reboot recovery is part of the
lamp handoff.
Calendar reminders require trusted wall time even on the original boot. A
pending occurrence stays pending across clock corrections and trust loss; it
does not become future work again. A changed boot identity or backward boot
clock within a running owner is refused and requires a restart.

Jiff 0.2.38 with bundled timezone data is used directly; the calendar module
does not consult `/etc/localtime`, the environment, or a runtime clock. One-off
nonexistent local times are refused. Ambiguous one-off times default to
rejection; `fold:"earlier"` or `fold:"later"` chooses an instant explicitly.
For example, New York's `2026-11-01 01:30` needs that choice. An already-past
gap or wholly past fold can be passed when finding the next day's occurrence;
an upcoming ambiguity is not silently resolved.

Daily and weekly reminders deliberately use Jiff's `Compatible` policy:
shift forward through a gap and choose the earlier instant in a fold. The
requested date and `HH:MM` remain in `repeat`, so a shifted 02:30 occurrence
does not turn the entire series into 03:30. Advancement is from the previous
requested civil occurrence, not from delivery time. A whole-day zone jump can
map two distinct civil dates to the same instant, as in Apia in 2011; both
occurrences are retained, with different delivery tokens. Advancement is
receipt-driven, so equal instants do not create a timer loop.

An `every` reminder steps in civil time, under the same `Compatible` policy.
Its `repeat` keeps this occurrence's civil date and `HH:MM`, its step in
minutes, and its window, so the next one is that civil time plus the step, or,
past the window's end, the window's next start. A step that lands in a gap,
or on the same or an earlier instant than the one before (a spring-forward
hour), is stepped over: an `every` is never said twice or out of order. After
time off, only the newest missed one is due, marked late, as for daily ones.
"Stop reminding me" cancels the whole series, as `cancel_reminder` does today.

**By voice** (lamp-9adf, 2 Nov 19:13: "stop reminding me to drink water"
was taken for the wellbeing nudges and turned them off, and "cancel my
drink water reminder" got words and no call): `cancel_reminder`'s
description names those phrases and says a reminder the person set is never
`wellbeing_nudges`. It takes `text` when no id is known: pai-actions reads
the line's own list (`list_set`, every page up to eight) and cancels the one
item whose text holds the words by its id, the same guarded `Cancel`. Two or
more that match are named back (`"cancelled": false`, `matches`) for the
model to ask which; none is said as none. Tests:
`cancel_reminder_names_stop_reminding_me_and_is_never_the_nudges`,
`cancel_by_text_cancels_the_one_match_and_names_several` (actions'
`tests/it/schedule.rs`).

**Stored as schema 2, only while one is kept.** `every` is a new stored value,
so this build reads schema 1 and 2 and writes 2 only while the store holds an
`every`; otherwise it still writes 1, which a build from before reads as it
always did. A build from before that meets a schema 2 store sets it aside, as
any newer store (`set_aside`, above).

Supported Unix milliseconds are 0 through **253,402,207,200,999**, inclusive:
1970-01-01T00:00:00Z through 9999-12-30T22:00:00.999Z. Jiff reserves its maximum
legal zone offset near year 9999. This runtime bound is narrower than the
message schema's end-of-year-9999 bound. Arithmetic, boot deadlines, and signed
remaining-time conversion are checked for overflow.

Persisted deadlines are checked against the bundled rules on reopen. A future
software update that changes a rule affecting a stored occurrence can therefore
fail validation. There is no implicit timezone-database migration or silent
re-anchoring; that upgrade case needs explicit recovery design and testing.

## Due, late, snoozed, and completed

At due time the owner commits a pending occurrence. It remains there until
cancelled, snoozed, or acknowledged. With Voice absent, disabled, interrupted,
or busy, nothing consumes it. The oldest pending occurrence is selected by
effective due instant, then item ID.

There is at most one pending cursor per active series. The pending count is
therefore not the total number of missed recurrence dates. One acknowledgement
advances one civil occurrence, and the next scan may make the following date
pending. No historical queue is allocated and no intervening date is skipped.
First can say the original date and let the person cancel the series, rather
than presenting this count as all the reminders missed during an outage.

A previously scheduled item found already overdue on reopening is marked late,
even if only one millisecond overdue. Ordinary polling lateness is reported in
`late_by_ms`; the `late` flag is set once it exceeds 1,000 ms. Where the current
clock cannot establish lateness, it is unknown rather than zero. First's spoken
wording should use the returned late flag and current receipt, for example
“This reminder is late: take the laundry out,” rather than inventing how long
the lamp was offline.

Snooze applies only to the current pending `(id, delivery)`. It increments the
delivery token, clears pending, and adds a new elapsed deadline. The original
recurrence anchor remains unchanged. Acknowledging the snoozed occurrence
advances from that original anchor, to its next occurrence still ahead.

**A one-time reminder just said may still be snoozed or cancelled** (C68:
lamp-06c1 at 11450, 11 Nov 01:30, "Call the plumber." was said, "snooze it"
came 9 s later, and with the reminder already gone from the set list only
`list_reminders` ran; the lamp said "Snoozing it for five minutes. Nothing
is due right now, so there's nothing to snooze.", and the cancel after it
found it "already gone"). For `SAID_SNOOZABLE_MS` (2 min) after it was said,
its said-record entry keeps the item as it was (`Said::again`, optional
stored metadata, so no `schema` bump), and survives a restart. `Snooze` of
that id and its said delivery sets it again, as it was, then snoozes it: the
delivery goes up by one and it is due `seconds` from now. `Cancel` of that id
ends it for good, `cancelled` with its said delivery. Either takes the kept
item, so it is snoozed or cancelled once. Whose it is reads as for any item
(`Said::visible`): another person's line, or the room's for a person's own,
gets `not_found`. After the window, or for a repeat (never in the said
record), nothing changes: `not_found`. A ListSet's `said` entry in its
window has `can_snooze_or_cancel`, its `delivery` and `until_unix_ms`. Tests:
`a_one_time_reminder_just_said_*` (`crates/schedule/tests/it/engine.rs`).

**After time off, a repeat is said once** (#811, the first builder's decision
of 2026-10-16 13:21: a person who was away does not hear "late" N times).
A pending repeat whose later occurrences have also passed is shown as its
newest missed one: `due_unix_ms` and `late_by_ms` are that occurrence's, and
it is marked late, and it is ordered among the pending by that occurrence.
Its acknowledgement advances to the next occurrence still
ahead, so the ones missed in between are stepped over, not delivered. The
stored deadline is not rewritten by a scan (its receipt names it); only an
acknowledgement moves it. With an untrusted wall clock nothing is stepped.

**Too late to mean anything is dropped, never said** (#5258, #5219, the PM's
yes on #5385, 5 Nov 18:29). On lamp-e82d a one-minute timer due 21:49:37
rang into a sleep mute, was never proven said, and was offered again 18.4
hours later as the lamp woke. Every scan (`Engine::tick`, which also runs
before every request) drops a pending occurrence that is:

- a **timer** more than `TIMER_TOO_LATE_MS` (10 min) past due. A timer here
  is one set for at most `ROOM_TIMER_MS` (2 h), a kitchen's or a roast's
  (`Item::short_timer`); a longer one set from now ("in three weeks, renew
  my prescription") is a reminder for this rule;
- a **reminder** more than `REMINDER_TOO_LATE_MS` (2 h) past due, or due on
  an earlier day than today in the lamp's zone (`time::earlier_day`): one
  due at 23:50 is not said at 00:05. So a reminder due just before local
  midnight (23:58) and offered after it (00:01) is dropped, however few
  minutes late, since it is from an earlier day.

Exactly 10 min or 2 h late is still said. Lateness is `late_by_ms` as `due`
and `get` report it (a repeat's newest missed occurrence); one whose lateness
is unknown (the wall clock not yet trusted) is never dropped. Only Schedule
makes an occurrence due, so the rule covers the first offer after time off,
a long mute or a sleep, and every later one: an attempt the voice holds or
offers once more finds the item gone (`not_found`, or a stale delivery), as
after a cancel. An occurrence the voice read for its offer (`get`, or the
pending page it joins late ones from) before the cut-off is not dropped for
`OFFERED_HOLD_MS` (1 min) after that read, so one rung at 9:59 late and
acknowledged at 10:01 is kept as said (#5447's P3). Reads after the cut-off
don't renew it, so a held or muted one is dropped at most a minute later.
The hold is in memory only; a restart forgets it. No switch: like #5219's
fix, it changes when an existing behaviour ends, not what the lamp does.

A dropped one-off leaves the items; a dropped repeat goes on to its next
occurrence still ahead, as an acknowledged one does. Schedule writes one line
for each, never its words: `schedule: timer id 7 delivery 1 dropped, too late
to mean anything (late_by_ms 66240000); it is not said`. The store keeps it in
its own record, `dropped_late`, shaped and bounded as the said record (below;
`said_unix_ms` is when it was dropped, `waiting` is false), so it is never
told as said. It is optional stored metadata, so no `schema` bump: an older
build ignores it and drops it on its next save. A person's `forget` drops
theirs too. The drop clears the last mutation's exact-retry receipt when it
names the dropped item as it was; a retry then meets the newer revision, a
`conflict`, never a second item.

Tests (`crates/schedule/tests/it/engine.rs`):
`a_timer_ten_minutes_late_still_rings_and_one_a_second_more_is_dropped`,
`a_reminder_two_hours_late_still_rings_and_one_a_second_more_is_dropped`,
`a_reminder_due_before_local_midnight_is_dropped_after_it`,
`a_timer_waiting_out_a_sleep_mute_is_dropped_not_rung_when_the_lamp_wakes`,
`a_repeat_too_late_drops_only_that_occurrence`,
`nothing_is_dropped_on_a_clock_not_yet_trusted` and
`a_timer_offered_before_its_cut_off_and_acked_after_it_is_kept_as_said`; the line,
`a_dropped_one_is_logged_by_kind_id_and_lateness_never_its_words`
(`engine.rs`).

Acknowledging a one-off removes it from the items and keeps it in the said
record (below). Acknowledging a repeat advances to its
next occurrence still ahead and increments its delivery token. Cancellation removes
the whole item, including its recurrence. There is no separate “delete just
one recurrence,” edit, pause, resume, monthly, yearly, or interval operation.

### Reminders already said (29e7, 2 Nov)

On lamp-29e7 on 1 Nov four one-time reminders, 13 to 38 hours late after
the microphones had been closed, were said back to back in 34 s as they
opened, in the middle of a conversation; each acknowledgement removed its
item, and six minutes later "what reminders did I set earlier?" listed
nothing and the lamp said "I don't see either still set". (That late, they
are now dropped, never said, above.) So:

- **The said record.** The store keeps the one-time reminders and timers
  already said (`State::said`): the text, kind, due instant and its local
  time, when it was said, how late (null when the clock could not tell),
  and the setter's person id, as the item had it. At most `SAID_KEPT` (20)
  are kept, and none said longer ago than `SAID_KEPT_MS` (7 days); past 20,
  the oldest no longer waiting goes first. It is optional stored metadata,
  so no `schema` bump: a store from before it loads with none, an entry this
  build can't read is dropped (not the store), and an older build drops the
  record on its next save. Factory reset wipes it with the store
  (`/var/lib/pai-schedule/store` in the reset plan).
- **A late one waits to be noticed.** One said later than `SAID_LATE_MS`
  (10 min) after it was due, or late by an unknown amount, is kept as
  `waiting_for_answer` until someone answers a line after it, or
  `NOTICE_GRACE_MS` (2 h) passes. "Answers" is any line heard after the
  reminder was said: the voice sends `{"op":"noticed"}` (`Request::Noticed`,
  unguarded: noticing twice is noticing once) once every reminder it said is
  acknowledged, and each one waiting is marked noticed. With none waiting it
  writes nothing. An older Schedule refuses it, and kept none to notice. One
  said on time is kept as said on time and waits for nothing; a repeat is not
  kept (it goes on to its next occurrence).
- **Whose it is.** A line hears only its own said ones, exactly as it hears
  its items (`Asker::may_see`): a person's own; a no-person one, the room's,
  on every line. A person's `forget`
  also drops their said ones.
- **Where it is read.** `list_set`'s first page (`after_id` 0, not
  `pending_only`) has `said`: the record as the line may hear it, newest
  first, each with `due_local`, `due_day`, `said_local`, `said_day` (as
  `set_day` is told), `late_by_ms`, `on_time` and `waiting_for_answer`, as
  many as fit the reply. `list`, `get` and the delivery ledger's reads are
  unchanged. The app's `schedule.list` asks plain `list`
  (`Adapter::call_plain`), so **the app's owner view does not show the said
  record**: its contract is unchanged.

Tests (`crates/schedule/tests/it/engine.rs`):
`four_late_reminders_said_are_kept_as_said_and_wait_for_an_answer`,
`a_line_after_a_late_one_notices_it_and_the_grace_ends_the_wait`,
`one_said_on_time_is_kept_as_said_on_time_and_waits_for_nothing`,
`a_line_hears_its_own_and_the_rooms_said_ones_and_a_forget_takes_theirs`,
`the_said_record_keeps_the_last_twenty_and_none_past_a_week` and
`a_store_without_a_said_record_or_with_one_entry_unread_loads`.

## Private socket requests

Open a Unix stream connection, send one UTF-8 JSON object followed by a newline,
read one JSON line, and close. There is no authentication token; access comes
from the private socket's filesystem permissions. Unknown operations or fields
are rejected. Read operations need no guard:

```json
{"op":"status"}
{"op":"get","id":1}
{"op":"list","after_id":0,"limit":8,"pending_only":false}
{"op":"list_set","after_id":0,"limit":8,"pending_only":false}
```

`list_set` is `list` whose items also say when each was set (`set_local`,
`set_day`, and `set_unix_ms`, with the reply's `now_unix_ms` on the same
clock; see the model tools below) and whether it was set by no one, the
room's (`set_by_room`, never who set it; a move keeps the room's the room's,
#8840), and whose first page has the said record
(`said`, above). `{"op":"noticed"}` marks the reminders said late as noticed
(above).

Each line above represents a separate connection. `status` returns the current
store identity/revision, item and pending counts, waiting-for-clock count,
default zone, wall trust, capacity, and `last_receipt`. The latter is either
`null` or `{"request_id":"...","op":"set","response":{...}}`; its response
is the original committed result, and may carry an older revision than current
status. It does not include the original reminder text.

`get` returns an `item` with its `id`, current `delivery`, text, `kind`
(`timer` for a duration from now, set as `after`; `reminder` for a clock time,
daily or weekly; taken from the stored deadline, so a snoozed timer stays a
timer and no store format changed, #1595), creating `request_id`, state (`scheduled`, `pending`, or `waiting_for_clock`), effective
and original due instants, canonical local time, recurrence, snoozed flag,
remaining milliseconds, and lateness. `list` returns the same item views and
`next_after_id`. Use that cursor until it is null. A page contains at most eight
items and may contain fewer to fit the 8,192-byte reply budget. A list is not a
cross-request snapshot: concurrent changes can change revisions between pages.
Remaining time is clamped to zero once due, and is null when the required clock
comparison is unavailable.

For a manual probe, an existing `nc` client that supports Unix sockets can send
one status line. This is an operator convenience, not a runtime dependency:

```sh
printf '%s\n' '{"op":"status"}' | \
  nc -w 2 -U /home/lamp/.local/state/lampOS/schedule-socket/call.sock
```

Every mutation needs a `Guard` containing the current `store_id`, its current
`revision`, and a caller-generated `request_id`. The ID is 1–64 ASCII letters,
digits, `_`, `-`, `.`, or `:`. The Actions/Voice adapter supplies this guard; the
model never sees or invents it. The following are independent shape examples,
not a sequence to replay with the illustrated revision:

```json
{"op":"set","guard":{"store_id":"0123456789abcdef0123456789abcdef","revision":7,"request_id":"request-42"},"text":"Check the pasta","when":{"kind":"after","seconds":480}}
{"op":"set","guard":{"store_id":"0123456789abcdef0123456789abcdef","revision":7,"request_id":"request-43"},"text":"Water the plant","when":{"kind":"at","time":"09:00","day":"tomorrow"}}
{"op":"cancel","guard":{"store_id":"0123456789abcdef0123456789abcdef","revision":7,"request_id":"request-44"},"id":1}
{"op":"snooze","guard":{"store_id":"0123456789abcdef0123456789abcdef","revision":7,"request_id":"request-45"},"id":1,"delivery":2,"seconds":600}
{"op":"ack","guard":{"store_id":"0123456789abcdef0123456789abcdef","revision":7,"request_id":"playout-46"},"id":1,"delivery":2}
```

Successful mutations return `ok:true`, `store_id`, and the committed revision,
plus the item/delivery and operation result. Creation and snooze also return
the resolved `due_unix_ms` and canonical `local` value. Text must contain
1–300 UTF-8 bytes, contain no control characters, and not be whitespace only.
The byte bound is checked before surrounding whitespace is trimmed. Unicode is
preserved and oversized text is not truncated. Confirm the resolved local time
and recurrence to the person only after a successful durable response.

The most recent mutation's exact request and response survive a lost socket
reply, process restart, and automatic due scans. Repeating that same request
with the same guard and arguments returns its original receipt without another
mutation. This is one retained receipt, not an unlimited request-ID history.
After another mutation replaces it, an old compare-and-set revision conflicts.
An automatic due scan can also advance the revision between a status read and
a new mutation. Read status and the relevant items before choosing further
work; do not turn an uncertain request into a second command by silently
retrying it with a new guard. Use `status.last_receipt.request_id` and the
creating `request_id` in list/get to inspect what is known. A lost older receipt
is not reconstructed from a new request ID.

Refusals have `ok:false`, an `error` code, and a static `message`. Important
codes include `bad_request`, `bad_guard`, `conflict`, `bad_text`, `bad_time`,
`not_found`, `stale_delivery`, `full`, `clock`, and `storage`. The transport adds
`busy`, `unavailable`, `timeout`, `uncertain`, `incomplete`, and `too_long`.
`uncertain` means no receipt arrived in time and the operation may have committed.
A full connection queue can close a connection without a JSON refusal. A closed
connection is not evidence that a started mutation was undone.

## Bounds and responsiveness

| Boundary | Implemented limit |
|---|---|
| Request and response JSON | 8,192 bytes each, excluding the newline |
| Text | 300 UTF-8 bytes, no control characters |
| Active items | 128, with no eviction |
| List page | At most 8 items and within the response byte bound |
| Socket clients | 4 workers plus 4 queued connections |
| Storage-owner request queue | 16 entries |
| Complete request read | 300 ms from connection acceptance, including queued time |
| Owner response wait | 1,100 ms from connection acceptance |
| Entire client read/write budget | 1,200 ms from connection acceptance |
| Idle owner due scan | 50 ms tick; requests also run a due scan |
| Observer considers owner stale | After 1,500 ms without an updated owner report |

Queued work that has expired before the owner starts it is refused. Once a
storage call starts, a socket deadline cannot cancel its transaction or bound
`fsync`. Client readers and the main bus observer run separately from the one
storage worker. A silent or trickling client cannot hold that owner while it
reads a request. An actual disk stall can hold due detection and every queued
request; the observer withdraws `ready` and the actionable notice when its last
owner report becomes stale, provided the observer and bus can still progress.
Shutdown likewise cannot force a blocked filesystem call to return.

A requested stop is not a storage failure (#869). The storage worker watches
the same stop flag as the service's loop, so it may end within the loop's pass
that the stop arrives in. The loop looks at the worker first and the flag
after: a worker found ended while no stop had been asked for is a failure
(`Schedule store worker stopped`), and the last report before it says it is
not progressing. A worker that ended after a stop has stopped as asked, and no
such report is published. Either way its own result is read when it is joined,
so an error of its own is still returned. Tests:
`a_stop_asked_for_while_the_store_worker_ends_within_a_pass_is_a_clean_stop`
(fails with that message without the fix) and
`a_store_worker_that_fails_with_no_stop_asked_for_is_still_a_failure`
(`crates/schedule/src/runtime.rs`).

The interactive targets, not measured lamp guarantees, are: a complete valid
request to durable response within **250 ms** on healthy storage; due detection
within **50 ms plus storage and queue time**; and the main observer beginning
publication within **5 ms after a committed owner report** becomes visible.
The main loop sleeps 5 ms, but its socket and bus operations and host scheduling
also cost time. No platform-independent deadline is claimed for disk sync,
end-to-end audio, or a person hearing the reminder.

## Bus and diagnostics

`schedule/due` is `pai_msgs/ScheduleDue` version 1, **Latest**, with a 1-second
period and a 3-second lifespan. The owner also publishes on revision and
readiness changes. The period is `runtime::REPORT_EVERY`, given as
`Config::report_every`; tests give 50 ms, so a test that reads the report
does not wait a second for it (#1806). Its fields are `stamp`, `store_id`, `revision`, `enabled`,
`ready`, pending count, waiting-for-clock count, and optional `oldest` metadata:
`id`, `delivery`, `due_unix_ms`, `late`, and optional `late_by_ms`. There is no
reminder text in this topic. It is a hint to inspect durable work, not a queue
of speech commands. Multiple due items remain in the private store even though
the topic carries only the oldest one.

The consumer must validate the message shape, current host boot, shared
monotonic age, bus publisher identity, and ordering. A restarted publisher's
sequence belongs to its new bus identity. A renewed heartbeat does not create
another delivery. `ready` means the Schedule owner is progressing; it says
nothing about Voice's privacy state or ability to speak. Disabled or unready
metadata offers no actionable `oldest`. If publishing fails, the committed
pending work remains available through the socket and future publications.

`diagnostics` reports item/pending/waiting counts, requests, wall trust, storage
readiness, publication failures, and refused clients. It does not log reminder
text or model arguments. Failure diagnostics are not an acknowledgement. There
is no bus acknowledgement topic: completion is a guarded private `ack` request.

## Proposed model tools

The six proposals, and `move_reminder` (#8840), are now implemented in Actions' optional adapter and Voice's
declaration/routing gate. Enable `PAI_SCHEDULE_TOOLS=on` in both processes and
provide Voice's existing `PAI_ACTIONS_DIR`. The executable provider declarations
are in [`actions/src/schedule.rs`](../crates/actions/src/schedule.rs):

| Tool | Required arguments | Optional arguments | Schedule operation |
|---|---|---|---|
| `set_timer` | `text`, `seconds` | none | `Set` with `After` |
| `set_reminder` | `text`, `time` | `day`, `zone`, `fold` | `Set` with `At` |
| `repeat_reminder` | `text`, `time`, `every` | `weekday` (required for weekly), `zone` | `Set` with `Daily` or `Weekly` |
| `list_reminders` | none (empty object allowed) | `pending_only` (default false), `after_id` (default 0) | `ListSet` with the line's `asker`, at most eight source items per page, only the line's own, and the room's (set by no one) |
| `cancel_reminder` | `id`, or `text` | none | `Cancel` of the selected whole item/series, only the line's own or the room's; by `text`, the one item whose text holds the words (case and edge spaces aside), resolved from the line's own list, else the matches named and nothing cancelled |
| `snooze_reminder` | `id`, `seconds` | none | `Get` then `Snooze` of the exact pending delivery, or of a one-time one said within two minutes (its said delivery, from `ListSet`'s `said`), only the line's own or the room's |
| `move_reminder` (#8840) | `time`, and `id` or `text` | `day` (a one-time reminder only) | The one reminder named, resolved from the line's own list as a cancel by `text` is: `Set` again with its words at `time`, keeping how it repeats (daily stays `Daily`, weekly keeps its weekday, once stays `At`), its zone, and for a one-time one moved with no `day` its own date; as the mover's, or as the room's when the old one was the room's (`list_set`'s `set_by_room`); then `Cancel` of the old one. Never neither: a failed `Set` changes nothing. A failed `Cancel` leaves both, told as not moved with `old_kept`, `old_id` and the new `id`. A `Set` whose reply is lost (`uncertain`) is told as uncertain with no `old_id`, so both may then be set, as when pai-actions stops between the two. Several or none matching: named, nothing moves. A timer, or an `every` series, is not moved by clock: told so, nothing changes. A new id, not the old one: there is no edit op in pai-schedule, so a store an older build reads is the same |

Text is 1–300 UTF-8 bytes, nonblank and without controls. Seconds are whole
integers from 1 through 31,536,000. `time` is exact `HH:MM`; `day` is `today`,
`tomorrow`, `next`, or `YYYY-MM-DD` in 1970–9999. An omitted day means the next
strictly future occurrence. Zone is a valid IANA name; an omitted zone uses
Schedule's configured zone. Fold is `earlier`, `later`, or `reject`. `every`
is `daily` or `weekly`; weekday uses its full lowercase English name. IDs
must come from a current list, never a guess. Omit optional values rather
than passing null; unknown or null fields are refused before IPC.

**A move by voice (#8840).** On lamp-52e6 on 27 Nov the lamp couldn't
move a daily 4 PM reminder to 4:30; asked again, it set the new one and
said it couldn't cancel the old one. Why its cancel failed is not known:
its journal had rotated out (52e6's journald keeps about 20 MB, about
2 h). The ROW on 28 Nov at 14:22 found one cause: a cancel said back to the
lamp ("Actually, cancel that.") was held by the second route's hearing rule
(`Heeding::holds_call`, #1712), which now holds only the sets. Nor a set
once a cancel or a move of its own request took its one away
(`policy_holds::Change`, across the request's chat rounds): on lamp-52e6
at 16714 (Fifth's gate, 29 Nov 07:01) "Actually, make it ten." listed the
timers, cancelled the five-minute one, and had its `set_timer` held, so
no timer was left. A cancel or a move after a held set of the same
request is held too, so a change runs whole or not at all. A freed set
still goes to the Policy's gate (`PAI_POLICY_HOLDS_ACTIONS`), and a held
schedule call ends its request with no reply of the model's: in silence
when nothing changed, or with "I cancelled the old one, but didn't set
the new one." when a set was held after its cancel ran and nothing
replaced it (#9003). A move that moved is its own replacement, so a set
held after one ends the request in silence. `move_reminder` does both halves in pai-actions, in
that order, so a move never depends on the model chaining a cancel and a
set. With `PAI_POLICY_HOLDS_ACTIONS=on` (off in the product), the Policy
holds it as a set: it runs on a reply to the lamp ("4:30" to the lamp's
"What time?"). So does `cancel_reminder` now ("cancel it", said back to
the lamp): the first builder's ruling on #8840, from the product owner's
base that every line in the 20 s after the lamp's words is answered,
replaces Fourth's on #1054. With `PAI_TIMER_ASKS_HOW_LONG`, a move whose words give no time is
asked "What time?", as a set is. The creator's linked record
(`PAI_SERVICE_RECORDS_REMINDERS`) follows it: the old one dismissed, the
new one set. Tests: `move_by_text_keeps_the_repeat_and_changes_only_the_time`,
`a_one_time_reminder_moved_with_no_day_stays_on_its_date`,
`a_weekly_reminder_moved_by_id_keeps_its_weekday_and_zone`,
`a_room_reminder_moved_by_a_person_stays_the_rooms`,
`a_move_whose_cancel_fails_says_both_are_set` (actions),
`a_move_follows_the_reminder_and_one_with_the_old_kept_keeps_both`,
`a_move_reads_as_a_cancel_and_sets_as_a_set`,
`second_provider::tests::schedule_change::*` and
`policy_holds::tests::a_requests_change_of_the_schedule_runs_whole_or_not_at_all`
(voice).

**`pending_only` means due, not set (#1595).** An item is pending only once
its time has come and it is not yet said (`engine.rs`, `tick`), so a list
asked `pending_only` leaves out every timer and reminder still to come. On
lamp-4ace on 18 October at 19:40, "cancel my timer" 15 s after a two-minute
timer was set got "I don't have any timers or reminders set right now", and
the timer rang (likely a `pending_only` list; the call's arguments are not
journalled). So the schema now says what it means ("true lists only items
that are due now and not yet said; leave it out to list everything that is
set"), `cancel_reminder` says to list without it, and a list asked
`pending_only` that left items out carries `not_yet_due` (their count, from
`Status`) and a `next` telling the model to list again before saying none
are set (`pai_actions::schedule::NOT_YET_DUE`). The count is best effort: a
`Status` that can't be read leaves the list as it was. Test:
`a_just_set_timer_is_listed_counted_beside_a_due_only_list_and_cancelled_for_good`
(`crates/actions/tests/it/schedule.rs`, against the real Schedule service).
Each listed item also says its `kind`, and `cancel_reminder` says to cancel
only an item of the kind asked for, so "cancel my timer" with a reminder also
due cancels only the timer. The list stays oldest first. Test:
`cancel_my_timer_with_a_reminder_also_due_cancels_only_the_timer`.

**Questions about a reminder are answered from the list (the person's call,
30 Oct).** "What did I ask you to remind me about?", "when is my reminder?"
and "when did I set that reminder?" are the reminder list's, not memory's:
reminders are not memories (memory.md's decision record), and a fired
reminder's turn is kept out of the journal on purpose. The miss was the
model calling `recall`, or nothing, and saying it did not remember. So
`list_reminders`' description now ends (`LIST_ASKED`, after the earlier
text, kept as `LIST_BEFORE`): any question about their reminders or timers
(what is set, when it is due or when it was set; since #8181, their own, at
any point, "not recall or lamp_help", below), in any wording or
language, even one that sounds a word short, is answered only after calling
this in that turn, not recall; and never list reminders unasked (rule 8).
The wording and language part is #7987's: on lamp-52e6 (gate 1079) "Hey
Lamp, what reminders do I have?" heard as 6 of its 7 words was not one of
the reminders question's exact phrases, so no call was forced, and the
model answered with no call. The forced call then took the exact phrases
only; since #7987's second fix it also takes a phrase of 4 words or more
heard one word short (one word lost or misheard, never "reminders" or
"my", never beside a word that changes the ask), after the gate's Mac
volume 45 heard the 7-word line whole in about 17 of 60 plays (the
reminders question, always on since its switch was removed). Every other line is the model's choice, which
this text makes. The description as it was before is
kept as `LIST_DESCRIBED_BEFORE`, for the probe's old arm. Both routes
declare the same catalog, so the Live route and the second route are told
the same.

**Their own reminders are `list_reminders`', how reminders work is
`lamp_help`'s (#8181).** On lamp-52e6 in gate 1126 (build 15285) the core
reminders line, asked as the 2nd line of a conversation, forced nothing
(round 1 `forced=none`, `opening=name`, `sentences=2`), and the model
called faq's `lamp_help` with `topic` `reminders` (`calls=use_skill:1`)
instead of `list_reminders`; the three first lines after a restart called
`list_reminders`. No new phrases: the two descriptions now tell the two
apart. `LIST_ASKED` now says any question about *their own* reminders or
timers *at any point* is answered only after calling this, "not recall or
lamp_help" (to fit a function's 1,024 bytes, its "(what is set, when due
or set)" is gone: the description is 1,021 bytes). Faq's description and
its `when` say it is "not for their own reminders or timers", which are
`list_reminders`' ([skills.md](skills.md), "Core skill: how to use the
lamp"), and its description names "how do reminders work?" among its
asks (in kit-8206c, #8206's ROW on 22 Nov, that line got no call in 2 of
4 while faq named reminders only as not its own). Tests:
`list_reminders_and_lamp_help_say_which_is_for_their_own_reminders` and
`faq_says_how_reminders_work_is_its_own`
(`crates/voice/src/tools/reminders_asked.rs`). Whether the model calls
`list_reminders` mid-conversation is a played row's. That line was 7 of
7 words heard and still not forced, and the journal could not say which
word fell outside the exact phrases. So a
person's line with a word of "remind" in it that the force refuses, as
said and past the lamp's name (`second_provider::forced_past_the_name`),
now says why, right after round 1's line, in counts only: `request N:
round 1: not forced to list_reminders: read=<as_said|past_name>
refused=<no_ask|outside|two_asks> words=N asks=N outside=N
first_outside_at=<N|none>`, `read` the reading reported (`past_name` when
the line opens with the lamp's name, the one the force tries last),
`no_ask` for none of
the phrases, `outside` for a word in no phrase and not among the words
around them, `two_asks` for two phrases. Never a word. Test:
`a_refused_reminders_line_says_why_in_counts_only`.

Each listed item now says when it was set: `set_day` (`today`,
`yesterday`, or its `YYYY-MM-DD`) and `set_clock` (its local `HH:MM`), so
the lamp can say "you set it yesterday at nine". They come from the
`created_unix_ms` every stored item has always kept (a `Set` needs a trusted
wall clock, so it is a real time), said in the lamp's zone as it is when
listed (`time::set_at`); the store's format is unchanged, so old stores
load with their set times. They come from a request of their own,
`list_set` (`Request::ListSet`, the same arguments as `list`), whose items
add `set_local` (RFC 9557) and `set_day`; with now's wall clock untrusted,
the day is its date, never `today` on a guess. `list` and `get` are exactly
as they were, because the delivery ledger reads their items strictly (an
older voice would refuse a field it doesn't know). An older Schedule
service refuses `list_set` as `bad_request`; the adapter then asks the same
`list` once (a read, nothing to repeat), and every other refusal is not
asked again. Only Voice's `list_reminders` asks `list_set`: the app's
`schedule.list` (`crates/cloud`, `Adapter::call_plain`) asks plain `list`
and its items carry no set time, so its contract is unchanged. `set_day` and `set_clock` are null, told as "I don't know
when", when they can't be said: a zone this build can't name, or an older
Schedule service. Tests: `a_list_set_item_says_when_it_was_set_in_the_lamps_zone`
and `kept::each_kept_state_reads_with_its_items` (`crates/schedule/tests/it`),
`each_listed_item_says_when_it_was_set_and_a_day_on_it_is_yesterday`,
`an_item_without_a_readable_set_time_lists_with_it_unknown`,
`an_older_schedule_is_listed_without_set_times` and
`list_reminders_is_described_for_questions_about_reminders`
(`crates/actions/tests/it/schedule.rs`). The wording is measured with
`pai-voice probe-reminders` ([second-voice.md](second-voice.md)).

**Reminders already said are answered from the list too (29e7, 2 Nov).**
`list_reminders` returns `said_recently` beside `items`: the line's said
record (above), newest first, each with `text`, `kind`, `said_day` and
`said_clock` (when the lamp said it), `due_day` and `due_clock`, `on_time`,
and `waiting_for_answer`; `said_complete` is false when some did not fit
the 4,080-byte result. Its description adds `LIST_SAID`: asked what was set
earlier, use both lists, "I reminded you at 10:49 about the report", never
none set. Only Voice's `list_reminders` has it (`list_set`); the app's list
has none. One said within the last two minutes (C68, above) also has its
`id`, and the result `said_note` (`JUST_SAID`): "snooze it" or "again in N minutes" is `snooze_reminder` with it,
"cancel it" `cancel_reminder` (by id, or by its words, which also match it).
`snooze_reminder` on a gone id reads the line's said record for its
delivery; said longer ago, or already snoozed or cancelled, a snooze or a
cancel answers `said_too_long_ago` with `SAID_TOO_LONG_AGO` (nothing changed,
never say it is snoozed), not only "no longer active". Its description says
"snooze it" with no length is 300 seconds (`SNOOZE_DEFAULT_SECONDS`), and
never to say it is snoozed unless the call returns committed; a reply that
says so with no snooze is held (the action-claim check,
`action_claim::SNOOZED`). Tests: `a_reminder_just_said_*`,
`a_snooze_after_the_window_does_nothing_and_says_so`,
`another_persons_line_never_snoozes_or_cancels_a_reminder_just_said` and
`the_0130_plumber_sequence_snoozes_then_cancels`
(`crates/actions/tests/it/schedule.rs`).

**The same timer asked for twice in a moment is one (29e7, 2 Nov).** One
"remind me in 5 minutes" left two water timers there, ids 8 and 9, set
29 s apart: the journal shows the first `set_timer` in request 9's first
chat round (22:52:12), then request 11, a later two-word line, calling
`list_reminders` and then `set_timer` again in its second round
(22:52:41), for two minutes (timer 9 rang at 22:54:41; timer 8, five
minutes, at 22:57:12). It was not a retried round (each call was answered
in 29 to 30 ms, and no round was asked twice): the model set a second
timer on a later line and left the first, and the lamp's "a two-minute
timer just went off" was timer 9's own length. So, for a voice line:

- A line's set reads its own first page (`list_set`) instead of `status`
  for its guard: the same round trips as before.
- `set_timer` for the same words (case and spacing aside) and the same
  length as a timer the line set within `SAME_SET_WITHIN_MS` (2 min) and
  not yet due, snoozed or said sets nothing: the result is that timer's,
  `status: "already_set"`, "there is one, not two" (by each item's
  `set_unix_ms` and the reply's `now_unix_ms`, Schedule's clock).
- A set whose words match a timer or reminder the line has set and not yet
  due (another length or time) is set, and its result names the other
  (`same_words_set`, `{id, kind, clock}`) with `note` (`SAME_WORDS`): if the
  new one replaces it, cancel the old one by its id; if both are wanted, say
  there are two. `set_timer`'s description says the same: cancel the one
  being changed before setting the new one, never leave both.
- The app's calls (`call`, `call_plain`) are unchanged.

Tests (`crates/actions/tests/it/schedule.rs`, against the real Schedule
service): `a_reminder_said_late_is_listed_as_said_to_its_own_line_only`,
`the_same_timer_asked_for_twice_in_a_moment_is_one`; and
`list_set_says_when_each_was_set_to_the_millisecond`
(`crates/schedule/tests/it/engine.rs`).

**Whose reminders a line hears (Reviewer-three's after-merge P2 on #4527,
the first builder's (a), 31 Oct).** After #4527 sent every question about
"my" reminders to this list, a colleague at the desk asking "what did I ask
you to remind me about?" would have heard the owner's "take my pills". So
each reminder now keeps who set it, as the person's memory id (`p-` and 16
hex digits, as the hello does in #4625), never a name: the stored item's
optional `person`, written by `Set`'s optional `person`. It is optional
stored metadata, so there is no `schema` bump: a store from before loads
with every item set by no one, and an older build reads a newer store,
dropping the field (its items then are no one's: the room's, heard on every line).

- **The setter** is the person a keep in that line would be written for
  at that moment, under memory's scope rules (`memory_scope`): the line's
  own person; for a line read as the room's, the face the eyes named by
  its end (`keeper_within`) or the one-face keep (`kept_by_one_face`,
  #4584). A line held only by a face's gap, or carried as a conversation,
  keeps nothing at once, so what it sets is no one's. No sure person is
  none (`crates/voice/src/tools/schedule_whose.rs`).
- **The reader** is the line's person as memory's reads take it
  (`ScopeLease::scope`): a one-face line reads the room's, so it is not
  "theirs" for listing; a held gap reads nothing of theirs. With
  `PAI_ONE_FACE_REMINDERS=on` (on in the product, the memory owner's call
  on 4 Nov), a one-face line's `list_reminders`, `cancel_reminder` and
  `snooze_reminder` read as the person its keep goes to
  (`ScopeLease::kept_by_one_face`, `schedule_whose::one_face_reader`): their
  own and the room's, never another person's, and never as the owner's line
  (so an older Schedule lists none of theirs, not every item). On lamp-29e7
  on 3 Nov the person's face was alone in 17 of 17 looks, read speaking in
  0, and "What reminders do I have?" left out their own. Set calls, a second
  face, an unknown face, another voice, a narrowed line or the switch off
  read as before. Known risk, accepted by the memory owner on 4 Nov: a voice
  not seen saying it, with the person's face alone in view, hears their
  reminders and may cancel or snooze them.
- **A line hears its own and the room's.** `list_set` with an `asker`
  (`protocol::Asker`, `{person, owner}`) lists only the items it may see
  (`Asker::may_see`): a person's own, only on their line; one set by no one,
  the room's, on every line. An unknown face or the room hears only the
  room's, never a person's. Its `not_yet_due` is the line's
  own count, told beside a `pending_only` list in place of `Status`'
  whole-store one.
- **The room's line is told how many it may not see** (the memory owner's
  option 2, 4 Nov). On 29e7 on 3 Nov, "what reminders do I have?" read as
  the room's got "only call your dad", the person's own "call your mom" left
  out, and the person heard memory forget it. `list_set` with an `asker`
  also has `hidden`: for a line with no `person`, how many items it may not
  see (with `pending_only`, of those due); 0 on a person's line. A count
  only, never their text, time or whose. `list_reminders` passes a count
  above 0 on as `hidden`, with `hidden_note` (`pai_actions::schedule::HIDDEN`):
  never call the list all that is set, or say none are, never guess what
  they are, and say that many more belong to someone, to ask again where
  their face can be seen. The empty list too: none of the room's, so many
  someone's. Off, the tool's reply is the one before, byte for byte. Tests:
  `the_rooms_line_is_told_only_how_many_belong_to_someone`
  (`tests/it/engine.rs`) and
  `the_rooms_list_tells_only_how_many_belong_to_someone_with_the_switch_on`
  (`crates/actions/tests/it/schedule.rs`).
- **A timer set with nobody sure is the room's** (option 1 on #4656's
  after-merge P2), as every item set by no one now is (below). Every line
  hears, cancels and snoozes a timer set as no one's, of any length; the
  two-hour `ROOM_TIMER_MS` no longer narrows who hears it. A timer is
  `set_timer`'s duration from now: an item whose deadline keeps an elapsed
  clock, the `kind` `list` says. Without it, a person at the stove with
  their back to the lamp set a timer as no one's, and then "how long's
  left?" found no timer and "cancel the timer" was `not_found`. When it's
  due it's said aloud to whoever is there. A timer a person set stays
  theirs, as do their relative reminders (`set_timer` also sets them, up to
  a year out: "in three weeks, renew my prescription", Reviewer-three's P1
  and Third's line on #4668).
- **`cancel_reminder` and `snooze_reminder` by id** act only on an item the
  line may see: `Cancel` and `Snooze` with an `asker` answer someone else's
  reminder as `not_found`, never as someone else's, and a snooze says that
  before "not due". A guest can't cancel the owner's reminder by its id,
  but can cancel the room's reminders and timers.
- **The voice sends its line's caller.** Beside each schedule call on the
  executive's socket the voice adds `caller`
  (`{"asker":{"person","owner"},"setter"}`, `pai_actions::schedule::Caller`);
  a call without one is nobody's: it hears and changes only the room's,
  and what it sets is no one's.
- **The app is the owner's view.** `schedule.list` and `schedule.cancel`
  (`Adapter::call_plain`, `Adapter::call`) send no asker and see every
  item, as before: the app is the owner's, over the lamp's own account
  channel. That route is pai-cloud's, always open (#6851).
- **A forget takes them too.** A person's "forget everything about me"
  that emptied their memory cancels every reminder they set
  (`Request::Forget`, the executive's own `schedule_forget` op, which no
  model call can name), and the answer says `reminders: {"cancelled": n}`,
  or that they could not go. The app's `face.remove` with `entirely`
  cancels them for each of the memory ids it forgets, with the schedule
  given to pai-cloud; without it they stay and
  the answer is as before, with no `reminders`. The reminders are cancelled, not kept as no
  one's: kept, they would turn up on every line, as the room's. A factory reset
  already wipes the store.
- **An older Schedule** refuses an `asker` or a `person` as `bad_request`:
  the list is then the owner's line's alone (every item there is no
  one's), and a set, cancel or snooze is unavailable. The voice, actions
  and schedule ship together.
- **A due reminder is said as before**, to whoever is there: it is due, so
  it is said. The delivery ledger's `list` and `get` are unchanged.
- **No switch.** It narrows a person's reminders to their own line, and widens the ones with no setter to every line: one stored before setters existed (an owner's "take my pills" set on an older build), or one whose `person` an older build dropped when it rewrote the store, was the owner's line's only and is now the room's.

A reminder set while nobody known is in view is the room's (the first
builder on #4710, 3 Nov 10:09): anyone in the room may hear it listed and
stop it by voice, and a known person's own reminders stay theirs. Before,
one set by no one was heard only on the owner's line: on lamp-9adf "remind
me to drink water every day at five", set with nobody known in view, and
then "stop reminding me to drink water" found nothing; on lamp-a0ae the
owner's face never matched (#5015), so the owner could not stop their own
15-minute repeat. An item stored before setters existed has no setter
either, so it is the room's too. Tests:
`each_line_lists_only_the_reminders_it_set_and_every_line_hears_the_rooms`,
`the_room_line_that_set_a_reminder_hears_and_cancels_it_and_never_a_persons`,
`the_room_hears_every_one_set_by_nobody_and_never_a_persons`,
`a_cancel_or_snooze_by_another_persons_id_is_not_found_and_changes_nothing`,
`a_persons_forget_cancels_every_reminder_they_set_and_survives_a_reopen`
and
`a_store_from_before_setters_loads_with_every_item_no_persons_and_keeps_the_setter_on_reopen`
(`crates/schedule/tests/it/engine.rs`);
`each_person_hears_and_changes_only_their_own_and_the_rooms_reminders_through_the_real_server`
and `a_persons_forget_cancels_their_reminders_only_through_the_voices_own_op`
(`crates/actions/tests/it/schedule.rs`); `tools::schedule_whose`'s three
(`crates/voice`); `face_remove_entirely_cancels_the_persons_reminders`
(`crates/cloud`).

The declarations use Gemini's small `parameters` schema subset, omitting
`additionalProperties`, `maxLength`, and regex patterns. Runtime validation
enforces the stricter contract above. First must qualify the declarations on
the actual model; host acceptance is not provider qualification.

The adapter enforces 00–23 hours, the service's UTF-8 byte limit, valid
day/zone values, and weekday presence only for weekly requests; the schemas
above do not replace service validation. It maps `set_timer` to `After`,
`set_reminder` to `At`, and `repeat_reminder` to `Daily` or `Weekly`. List output
remains bounded to 4,080 JSON bytes for the model's separate tool-result budget.
It returns complete item texts, an explicit next cursor and a truthful page
boundary, never a silently truncated reminder. The adapter
obtains current guards and the current pending delivery for snooze. Neither
guards, delivery acknowledgements, wall-clock trust, nor boot-clock arithmetic
belong in the model's arguments.

Relative requests use `set_timer` even when phrased as a reminder:
"remind me in two minutes to stretch my legs" becomes
`set_timer {"text":"Stretch my legs","seconds":120}`. "In ten minutes" uses
600 seconds and "in an hour" uses 3600 seconds, with the requested label.
Both tool descriptions distinguish these elapsed durations from clock times;
they must not be rounded into `set_reminder`'s minute-only `HH:MM` argument.
Only a requested clock time, such as "at nine tomorrow morning", uses
`set_reminder`. This is model guidance, not a deterministic natural-language
parser: the actual selected tool still needs lamp qualification.

Other example model arguments are `set_timer {"text":"Check the pasta","seconds":480}`,
`set_reminder {"text":"Water the plant","time":"09:00","day":"tomorrow"}`,
and `repeat_reminder {"text":"Take the bins out","time":"19:00","every":"weekly","weekday":"thursday"}`.
“Snooze that for ten minutes” can become
`snooze_reminder {"id":1,"seconds":600}` only after the caller selects the current
reminder ID from a list or context. The adapter validates that ID's exact pending
delivery. The owner resolves the date and returns the
actual local deadline. If Schedule cannot commit, the lamp must say it cannot
set the reminder just now; it must not give a success confirmation anyway.

Actions uses `PAI_SCHEDULE_SOCKET` (default
`/run/pai-schedule/call.sock` when enabled). One tool call has one absolute
1,250 ms deadline across every Status/Get/mutation hop. Voice gives its new
Schedule-only call 1,500 ms; ordinary tool transport keeps its old behavior.
The healthy local target is 250 ms, measured separately from model/audio delay.
A malformed or lost reply after a possible write means confirmation is unknown.
There is no automatic fresh-guard mutation retry and no exactly-once promise
for repeated model calls. List current state before deciding whether to ask
again. Item IDs are meaningful only in the current store: replacing Schedule's
store requires listing again before selecting an old remembered ID.

### Relative-time follow-up on the lamp

First reported on lamp-4ace that "in two minutes" fired about 73 seconds
after its request because the model used a rounded `set_reminder` clock time
([PR #747](https://github.com/autonomous-ai/physical-ai/pull/747#issuecomment-6179199142)).
The follow-up changes the two enabled descriptions and tests the catalog
published by Actions. The schemas, service timing, gates and deadlines stay
the same. It adds no network or storage operation; the healthy local tool-call
target remains 250 ms, separate from provider and audio latency.

First installs the follow-up's native CI `pai-actions` binary while retaining
the current lamp-owned settings, character, Schedule store and Voice delivery
ledger. Use the existing Task 31 off-minute procedure. After restoring the
enabled settings, restart Actions before Voice so its next provider session
reads the new `tools.json`; this follow-up requires no new Voice binary.

1. Start away from a whole-minute boundary. Say "remind me in one minute to
   stretch" and "remind me in two minutes to check the tea" in separate trials.
   Record the selected tool/arguments, accepted Schedule deadline, confirmation
   and audible due time. Expect `set_timer` with 60 and 120 seconds and the
   requested labels. Neither may fire before its elapsed deadline; delivery
   may wait for the existing local-silence, privacy and readiness conditions.
2. Ask for "in ten minutes" and "in an hour". Verify `set_timer` with 600 and
   3600 seconds and the requested labels, then list and cancel those items.
   These checks do not require waiting an hour or claim an hour-long timing run.
3. Ask for a reminder "at nine tomorrow morning". Verify `set_reminder` with
   `time:"09:00"` and `day:"tomorrow"`, then list and cancel it. Check a normal
   explicit timer, light/volume, interruption and privacy as before.

The likely remaining gap is the live model choosing or converting the wrong
tool despite its descriptions. Host catalog assertions cannot establish that
choice or acoustic delivery timing. Third has no lamp or live-provider result
for this follow-up.

### A plain ask must set it (always on)

On lamp-4ace on 25 Oct, on the ship build 6819 and its product unit, "Lamp,
remind me in three minutes to call my sister." was answered "Three minutes,
call your sister." with no call: nothing was set, and nothing was said three
minutes later. The two asks before it had called `set_timer`. On
the second route (always on; its switch was removed), a line
that plainly asks for a timer or a reminder at a sentence's start
(`tools::schedule_asked::asks_to_set`) makes its first chat round call the
function that sets it (`tool_choice`): `set_timer` for a duration from now,
`set_reminder` for a clock time, as their descriptions ask. The time must come
right after the ask ("remind me in three minutes …", "remind me tomorrow at
6:30 …", "wake me up at seven", "at seven in the morning"), a clock time must
stand as one, and after the time come only "to" and the task, or "please". A
task's length stands ("… to exercise for twenty minutes"), but a second time
or a day in the task ("… at ten", "… tomorrow"), a condition ("… when the oven
is ready", "… if it rains"), a clause after a comma ("…, translate that into
French"), another sentence's time or "at 180 degrees" forces nothing, and a
length runs from now, so "set a timer tomorrow for ten minutes" forces
nothing. It errs toward not forcing: the line must be one sentence, the ask
(beside a greeting), and a line with quote marks (single or double), brackets,
a dash, a `%`, or any word that may take the ask back, put it in doubt or make
it another operation ("don't", "no", "wait", "cancel", "actually", "or",
"leave it", …; a repeat or a span: "every day", "on Mondays", "twice a day",
"for a week"; a later start: "starting at noon"; a condition: "when", "if",
"once") and a
question that isn't an ask are asked as before, and the round after the call is asked with its
result, so the lamp says what the schedule did. The ask is read past the lamp's
name too (`second_provider::forced_past_the_name`, #8022: on lamp-52e6 on 20
Nov the gates' timer asks said `calls=none`): its own name set off by a stop
("Hey Lamp. Remind me in ten minutes to stretch.") and, on a line that names
the lamp, its name heard as another word ("Hey, Lynn, remind me …"). A line
said to a person ("Hey, Anna, remind me …") is read as said.

### A length or time not heard is asked (`PAI_TIMER_ASKS_HOW_LONG`)

In gate 1126 (lamp-52e6, 21 Nov, #8182) the core timer line asked for one
minute; speech to text kept its words but lost the number and the unit, the
model set a ten-minute timer on its own, and the lamp said when it would
ring. pai-actions' descriptions always ask. The voice's refusal is behind `PAI_TIMER_ASKS_HOW_LONG=on` (`pai_actions::schedule::ASKS_HOW_LONG_SWITCH`, off unless set; on in the product's pai-voice unit):

- **The descriptions say so.** `set_timer` says that when the person's words
  give no length it sets nothing and asks only "For how long?", then sets it
  from the answer; `set_reminder` the same with "What time?"
  (`schedule::asking_how_long`). They fix the label question's words too,
  when one is asked: "What's the timer for?" and "What should I remind you
  about?", each naming the schedule, so a reply to it lends the asked line's
  length or time (below; the Reviewer-lead's second P2 on #8274: a free
  "What's it for?" lent nothing). 
- **The second route refuses the call.** A `set_timer` or `set_reminder`
  whose request's own heard line (`thread::heard_in_own_line`), and the
  person's lines the lamp's questions just before it answered
  (`thread::asked_before`: the run of exchanges whose lamp line ended in a
  question, each within `said_to_me::QUESTION_WAITS`, 120 s), have no digit
  and no word of `reminders::WHEN_WORDS` (the numbers one to twenty and the
  tens, "hundred", "half", "quarter", the units second, minute and hour with
  their short forms, "noon", "midnight", "o'clock") is never sent
  to the schedule (`reminders::when_not_heard`): the model is told `Nothing
  was set: the person's words gave no length or time for it, … Ask only this,
  in a few words: "For how long?"` (or `"What time?"`), and the journal says
  `request N: set_timer refused, its line gave no length or time`. The rule
  only checks that a length was said; it chooses no tool and reads no length.
  The person's answer ("One minute.", "Ten.") is a line of its own that gives
  one, so its call is set as the model makes it. A second call in the same
  request is refused the same way, so the model's rounds end in the ask; each
  new line is judged by its own words and the lines its question asked for:
  "Remind me at seven." → "What should I remind you about?" → "Take my
  pills." is set (Sixth's HOLD on #8274), and "Remind me tomorrow." → "What
  about?" → "Take my pills." still asks "What time?". An asked line lends
  its length only when it was itself a timer or reminder ask
  (`going_on_asks::names_the_schedule`: timer, reminder, remind, alarm,
  countdown or the lamp) and the lamp's question it answers, its last
  sentence (`thread::lamp_question_said`), names one of those words too: a
  question about the asked one ("What should I remind you about?") lends,
  so "Remind me to take my pills." and "Charge the lamp." after it are set
  (the Reviewer-lead's P2 on #8274), while "Anything else?" invites a fresh
  ask, which carries its own: "Set a timer for ten minutes." → "It rings at
  4:09. Anything else?" → "Set another timer." (or "Pasta.") asks "For how
  long?", and "What's five plus five?" → "Ten. Anything else?" lends "five"
  to nothing (Fifth's HOLD on #8274). A reply that names a timer, reminder,
  alarm or countdown itself (`going_on_asks::names_a_schedule_item`: any of
  those words but remind and the lamp) is a fresh ask and borrows nothing
  either, even when the question named one: "Want another timer?" → "Set
  another timer." asks "For how long?" (Sixth's P3 on #8321). A typed text, a line whose words are
  not known, and an owner's language other than English check nothing.
  Because the refusal is an error, `PAI_SECOND_SAY_WITH_CALL`'s at-once line
  never says "Timer set." for it (`second_provider::timer_line` needs a
  committed answer). The schedule ask forces a call only on a line with
  its time, which passes.

Test: `a_timer_whose_length_was_not_heard_asks_and_sets_nothing`
(pai-voice `tools.rs`: no length asks and sets nothing, "one minute" sets
60 s, "ten minutes" 600 s),
`a_reply_to_the_lamps_question_is_set_from_the_line_that_gave_the_time`
(pai-voice `tools.rs`),
`the_lines_the_lamps_questions_answered_are_the_run_back_within_its_bound`
(pai-voice `thread.rs`) and
`set_timer_and_set_reminder_say_to_ask_only_with_the_switch` (pai-actions).
Lamp check owed: 10 timer lines with the length cut from the clip all ask,
10 whole ones set what was said, and a reply to the lamp's own question
(its label, or morning or evening) is set, from the journal.

## First's Voice integration contract

Exactly one logical consumer must own delivery. There is no claim/lease API to
arbitrate multiple independent speakers. That consumer needs durable local
deduplication keyed by `(store_id, id, delivery)` and a stable request identity
for each acknowledgement. Bus sequence is not a delivery identity.

1. Validate a fresh enabled, ready notice, then call private
   `{"op":"get","id":1}` for the offered ID. Compare the reply's top-level
   `store_id` and its `item.id` and `item.delivery` with the offered tuple, and
   require `item.state:"pending"`. Do not add store or delivery fields to the
   `get` request; that operation accepts only `op` and `id`. A retained bus file
   alone is not authority to speak. Use the private text and current late
   metadata.
2. Let final Voice ownership decide whether privacy, interruption, local
   silence, owed follow-ups and current input/output readiness permit speech.
   A requested due reminder does not wait for a room classification: Unknown,
   Busy and Quiet are equivalent here. Schedule cannot grant microphone/camera
   permits or override the current owner. Do not copy greeting/“hello”
   heuristics into reminder eligibility.
3. Persist the consumer's delivery identity and its own in-flight correlation
   before starting playout. Recheck current work before a delayed start. A
   cancellation or snooze invalidates the old occurrence; integration must also
   cancel any matching queued or active audio and fence late callbacks.
4. Only a qualified receipt that the entire intended reminder audio completed
   playout permits `ack` of that exact delivery. A bus send, a provider accepting
   text, generated audio, queue insertion, or the first sound is insufficient.
   Interruption, cancellation, failure, and unknown completion leave it pending
   or require rereading current state; they are not fabricated completion.
5. Persist the completed-playout evidence, obtain a current mutation guard, and
   send one stable acknowledgement request. Resolve a lost acknowledgement
   reply through exact retry and durable receipt inspection. Do not replay the
   sound merely because its acknowledgement reply was lost, and do not let an
   old acknowledgement consume the next recurrence.

There is an unavoidable unproven boundary between sound finishing and durable
completion evidence. A process or power failure there leaves this consumer's
attempt uncertain and pending; the next voice offers it again (below), so it
may be heard twice. An explicit later snooze may also cause someone to hear it
again. The implementation does not promise
exactly-once speech or that anyone heard it. First must test that window with real playout
receipts, interruption, process restart, privacy changes, and the chosen
consumer's persistent deduplication. The implementation below adds Voice and
Actions only; installation and on-lamp qualification remain First's work.

### Reminder rows in the person's memory (`PAI_SERVICE_RECORDS_REMINDERS`)

The linked-service memory plan, slice 6, on in the product (the product
owner's rule of 18 Nov, everything on by default). Off unless
`PAI_SERVICE_RECORDS_REMINDERS=on` beside `PAI_SERVICE_RECORDS=on`, on the
second route only (`voice/src/service_records/reminder_rows.rs`). The
Schedule itself is unchanged: the voice writes the rows, through its linked
outbox ([memory-days.md](memory-days.md)), and no Schedule request is added.

| When | Key and action | Written for |
|---|---|---|
| `set_reminder` or `repeat_reminder` answered `committed` | `r-<id>-set`, `reminder_set` | The setter the voice names beside the call (`schedule_whose::caller`), a known person (`p-` id) only; in the private room, where the Schedule is told `everyone`, the line's own person or the one-face keep, else the owner (`schedule_whose::record_caller`) |
| The second route begins to say it (`ProviderInput::Reminder`'s `ids`) | `r-<id>-fired`, `reminder_fired` | Its creator, as kept at the set |
| `cancel_reminder` answered `committed` with `cancelled: true` | `r-<id>-dismissed`, `reminder_dismissed` | Its creator, whoever cancelled it |

- **No creator, nothing.** Outside the private room, a reminder set as the
  room's (nobody sure, an unknown face, the room's line) is never written,
  nor its ring or cancel. In the private room (`PAI_PRIVATE_ROOM`, on in
  the product) the Schedule's item stays everyone's, but its record is kept
  for the person a keep in the line would go to, else the owner, so it is
  never dropped while the lamp knows its owner (#7960's ROW on lamp-06c1:
  every voice reminder there kept no row). A ring or cancel of an id the voice did
  not see set (another route, before a restart) gives nothing.
- **Each row:** service `schedule`, status `done`, `source_kind`
  `reminder`, `source_ref` `{service:"pai-schedule", id:"<id>"}`, the
  summary the reminder's own text (one line, at most 160 bytes), and the
  set's time as its deed time, so a forget after the set wins over a later
  ring.
- **Bounds:** at most 32 reminders followed, oldest let go first, in
  memory only. Timers are not kept. A repeating reminder keeps its first
  ring's row: the memory keeps a `done` row as it is.
- **Ids on the due request:** the coordinator adds the offer's Schedule id,
  then its joined ones', to `ProviderInput::Reminder` only with this switch
  on, so off the packet is as before.
- **Forget:** a forget of everything, or about a thing the reminder's text
  matches, lets it go before its rows are sent, and the memory's forget
  clears the rows. The Schedule's items are never touched by it.

Tests: `the_creator_is_mapped`, `an_unknown_creator_gives_nothing`,
`off_nothing_is_kept`, `only_a_committed_reminder_is_kept`,
`the_summary_is_the_text_in_one_short_line`, `the_followed_are_bounded`
and `a_forget_lets_them_go` (`service_records/reminder_rows.rs`).

## Optional Voice consumer

**Late ones are said together, once, at a pause (29e7, 2 Nov).** When the
oldest due reminder is late by `SAID_LATE_MS` (10 min) or more, or by an
unknown amount (`Offer::late_line`), the consumer joins the other pending
ones as late to it, in the order they were due: at most `MAX_JOINED` (4)
more and `JOINED_TEXT_BYTES` (240) bytes of text in all, as JSON, so the
line's note fits one provider note. Each joined one has its own prepared
attempt in the ledger; the offer carries them (`Offer::also`), the provider
is asked to say them all together, once, in one short line ("While you were
away: …", `reminder_policy::JOINED`), and the one completion proof
completes each, each acknowledged on its own. A retirement retries each; an
abandon offers each once more, and a second abandon of one holds it (below).
A late timer is never joined to a reminder's line, on every route (#10683):
the consumer keeps that rule itself, so on the Live and agent routes too a
late timer and a late reminder come as two lines, the timer's next. A
line a late timer leads still joins the late reminders after it.
One the ledger already holds, or that can't be read or
prepared, is said on its own, as before. A late line also waits for a pause
in the talk (`TalkPause`): nobody's line heard for `TALK_PAUSE_US` (20 s),
besides the lamp not answering and the room quiet as for any reminder, or
`TALK_PAUSE_WAIT_US` (3 min) at most, then at the next quiet moment. A
repeat (`Offer::again`: a line cut an attempt after some of its audio) waits
for that pause too, on time or not, so it does not come back into the talk
that cut it (#9784: scene D's water timer on Jade, 12 Dec, cut and back at
the next 1 s quiet, cut again). One said on time waits for neither the first
time and joins nothing. A line heard after a
reminder was said is the person's answer: the voice tells the consumer
(`ToWorker::Noticed`), which tells Schedule (`noticed`, above) once every
completed one is acknowledged. Tests:
`late_ones_are_offered_as_one_line_and_noticed_after_their_acks`,
`an_on_time_one_joins_nothing` (`reminders/consumer/tests.rs`),
`a_late_one_waits_for_a_pause_in_the_talk_and_no_longer_than_its_bound`
(`reminders/tests.rs`) and `late_ones_joined_are_one_note_that_fits`
(`provider_worker/reminder_policy.rs`).

Voice requires exact `PAI_SCHEDULE_SPEAK=on` (or `skill`, where a due
reminder also waits up to 10 s for the Reminders skill to ask for it through
the say service, then is said by Voice itself; the skill asks only while
`voice/state` rests, so a reminder due during a talk is asked for when the
talk ends, as Voice says it, #1667: [speaking-first.md](speaking-first.md#asked-by-another-part-the-say-service-939);
with `PAI_REMINDER_WAITS_FOR_POLICY=on`, while the Policy's last answer to
the skill's ask is a fresh `wait`, it waits for the skill's say up to 120 s,
then is said by Voice at the next quiet second, [switches.md](switches.md))
(both values give the provider worker its `--schedule-speak`, by one rule,
`reminders::speaks`: until 17 Oct `skill` gave the worker none, so it
refused every reminder and none was said, the reviewer on #1038)
and an explicit absolute
`PAI_SCHEDULE_DELIVERY_DIR` on persistent storage. Provision its parent for the
Voice service user; the final directory/database are private 0700/0600. This is
a separate tagged ledger, never Schedule's item database or an audio session
directory. It retains no reminder text. A changed store identity, wrong ledger
kind, or ambiguous storage failure refuses new sound. Never delete this ledger
to clear an operational fault.

The saved delivery ledger reads harmless added fields at schema 1, including
nested entries and proof metadata. Known fields and their proof bindings still
validate; missing required fields, duplicate known fields and unknown `kind`
or `op` values are refused with the stored bytes unchanged. Public Voice IPC
types remain strict. An exact saved Ack request and its guard also remain
strict: their fields must not be silently removed before retransmission. So a
field added to `Request::Ack` or `Guard` without a bump would make an older
build refuse the whole ledger, not set it aside; a test pins their saved keys.

- **The rule for a change to the saved ledger:** these bump `SCHEMA` in
  `delivery.rs`, in the same PR:
  - a new enum value, a new required field, or a change to the exact Ack
    request or its guard;
  - a field that changes admission, completion or acknowledgement meaning;
  - a field a newer build needs back after a rollback and a roll forward,
    not just one it can do without: an older build ignores it, and it is
    gone after that build's next save;
  - a larger `MAX_STATE_BYTES`: an older build refuses a state over its own
    bound before it reads `schema` (`DeliveryLedger::open` checks the size
    first), so it can only set aside what it can read. A ledger over the
    older build's bound is refused there, and its due reminders wait.

  Any other added field needs nothing more; it disappears on the next save.

**Stored as schema 2, only while an abandoned attempt's record is kept
(#5219).** `RetirementBasis::Abandoned` is a new enum value, so `SCHEMA` is 2:
this build reads schema 1 and 2 and writes 2 only while an entry's kept
retirement is an abandoned one (`written_schema`), otherwise 1, which a build
from before reads as it always did. The record goes when its entry is retired
again on another basis or compacted once resolved, and the next save writes 1
again. A build from before that meets a schema-2 ledger sets it aside, as
below. **The rollback window:** the ledger stays at 2 from a reminder's first
abandon until that entry is resolved or retired on another basis, and a `HELD`
item keeps its abandoned record all that time, so a put-back to a build from
before #5258 in that window takes the newer-schema path: what is still due is
offered fresh, and a held or said but unacknowledged one may ring once more
(#5258's reads). A ledger marked 1 that holds an abandoned record is refused. The kept
fixture `delivery-2026-11-04.json` is one at schema 2. Test:
`an_abandoned_attempts_record_is_written_as_schema_2_only_while_kept`
(`tests/it/delivery_ledger.rs`).

On a newer `schema`, the consumer closes and durably renames the whole database
to `schedule.sqlite3.newer-<schema>-<unix-seconds>` under its existing directory
lock, without replacing an earlier archive. It then commits an empty schema-1
ledger, and after that commit writes one journal line naming that file. A crash
after the rename and before that commit leaves the kept `newer-*` file with no
journal line, and the next start begins empty, so the kept file is the record.
A preservation failure refuses startup. No entry or completion proof from the
newer ledger is interpreted.
Current pending reminders can be offered again after the normal fresh Schedule
observation, single-consumer claim and Voice admission checks. A reminder heard
before rollback but not acknowledged in Schedule may therefore be heard twice;
this follows the existing preference for a possible repeat over a lost reminder.
Already acknowledged reminders are absent from Schedule and are not replayed
from the preserved file. This work occurs at consumer startup; it adds no wait
or I/O to Voice's audio path.

One child, started by Voice's internal `schedule-consumer` entry, owns all Bus,
Schedule socket and ledger work. It survives mute/unmute audio cycles. A fixed
per-UID claim `lampos-schedule-consumer-<uid>.lock` lives in Voice's own runtime
folder (`$RUNTIME_DIRECTORY`, `/run/pai-voice`: `RuntimeDirectory=pai-voice`,
root's, 0700), never the world-writable `/run/lock`, so no other user can take
its name first or put a link there. The folder is checked to be the service's
alone (a folder, its owner, no group or other write); the claim is opened
without following links, validated as private and locked without waiting. It
is never unlinked. The
child transfers the same locked descriptor over an inherited private datagram
socket; Voice retains it even after child failure. This excludes a second
cooperating consumer with a different ledger on the same host and UID. Different
UIDs or hosts remain a deployment single-consumer constraint; Schedule has no
remote claim API.

Before accessing paths or taking the claim, the Linux child sets and reads back
normal `SCHED_OTHER`, static priority 0 and nice 19. It must not inherit Voice's
realtime audio priority. Failure leaves the optional consumer unavailable;
the parent and audio workers keep their policies. Nice 19 deliberately gives
storage work less CPU under load and may delay a reminder. macOS fixtures do
not perform or qualify this Linux transition.

The parent performs no ledger, Bus or Schedule filesystem/socket request on the
urgent path. Its cooperative polling target is 2 ms, with bounded 4,096-byte
datagrams and four protocol packets per poll. Process creation, OS scheduling,
kernel calls and physical audio have no claimed hard deadline. A stalled child
expires offers and cannot create a replacement worker. Optional failure leaves
ordinary Voice running and reminders pending.

The child checks one current Schedule publisher, the typed declaration, host
boot, monotonic age at most three seconds, and source/typed sequence ordering.
It fetches the exact pending occurrence and durably prepares its correlation
before offering text. Offers last at most 750 ms from the observation preceding
socket/storage work, bounded also by the original bus timestamp. Revalidation
starts no sooner than 200 ms after the previous tick completes. Each tick shares
a 250 ms socket request budget; storage and OS work can extend that interval,
and slow storage cannot renew an old observation. Cancellation, snooze, changed store, lost freshness or a
stalled consumer withdraws queued/current reminder audio through Voice's normal
owner revocation. These are host targets and bounds, not measured acoustic stops.

The core Reminders skill uses a bounded change trigger while Voice rests and
Schedule is ready and enabled. It asks once on first eligibility, after a
change to `(store_id, pending, oldest.id, oldest.delivery)`, or when eligibility
returns after talk, disabled/not-ready state or source expiry. A held occurrence
can keep the count positive across later work; no zero-to-positive edge is
required. Ordinary one-second heartbeats, revision, timestamps and lateness do
not repeat an unchanged held request. Several changes in one observation make
one opportunity. Voice's fallback, admission and five-second delivery-attempt
pacing remain unchanged; this is not an end-to-end timing guarantee.

An opportunity is not a delivery or permission to look. Voice's durable consumer
chooses the actual occurrence. Skills permits one executing reminder run,
rejects additional runs as busy, and moves only after Voice returns `begun`.
An unchanged held tuple produces one opportunity across sixty heartbeats, with
no look or speech without that response. Voice caps source-ask
eligibility at 20 seconds and expires before selecting. Socket reads use
the existing 180-second per-read timeout; connect has no explicit
deadline. Neither is an absolute execution-duration bound. Busy serialization
still permits only one executing reminder run. The policy is the existing
local reminder rule, with no model request. Pure skill replays count planned calls, not actual speech or
motion; physical time-to-first-audio still requires the lamp replay.

The child journals (stderr, so the voice's journal) one line,
`pai-voice schedule-consumer: ...`, each time what it does with a due item
changes, and never one per tick. At start it says `started`, then
`due reminders available` at its first good read. Per item:
`due, offered to the voice (attempt N[, late])` (each attempt is its own
line, so a reminder deferred while people talk is said once per retry),
`said, waiting to be acknowledged` (a completion kept from before),
`withdrawn: <why>` or `not offered: <why>`, `said; its completion is kept, to
be acknowledged`, `not completed: this attempt can no longer speak, to be
offered again`, `not completed: given up before it was proven said, to be
offered once more` (an abandon after some of its audio came, the first
time), `not completed: given up before any of it was played, to be offered
again (N of 5)` (an abandon before any of its audio came), `held: an attempt
may have been heard and was never proven said, so it is not offered again`
(an abandon after some audio, the second time, or an uncertain attempt this
voice did not settle), `held: given up again before any of it was played,
after every try allowed, so it is not offered again` (a sixth abandon before
any audio), and `resolved (<resolution>), not offered`. When the due notice itself cannot be read or trusted it says
`due reminders unavailable: <why>` once, and `due reminders available` once
it can again. It remembers the last line of 64 items; past that, the item
written longest ago is forgotten first. The parent says
`pai-voice: Schedule consumer failed (<why>); due reminders wait for a
restart` when the child is lost.

How it is said: the provider is asked for one short natural sentence with the
item's own words as data, never to count seconds, and not to call it a
reminder or a timer unless its words do. Late by under three minutes it is
said as on time (Schedule marks anything over one second `late`; a creature
does not). Later, the delay is named once, plainly and with a short apology,
in rounded words: `about 7 minutes`, `about 12 hours`, `about 3 days`
(`provider_worker/reminder_policy.rs`). With no delay known it is never said
as on time: it waits and is said as an overdue one is (below).

A reminder due an hour or more ago (`reminders::OVERDUE_MS`), or due by an
amount Schedule cannot give (no `late_by_ms` while the wall clock is not yet
trusted, as in the first minute after a boot), is not told to an empty room.
It begins only when someone is at the lamp, as for the news: the eyes'
`eyes/near` says so, or something speech-long was heard within the last
two minutes (a TV counts, as it does for the news). While it waits it holds
no skill's ask. It is then said once, gently, as something asked for
earlier ("You'd asked me to remind you to stretch, earlier."), with no delay
named, and acknowledged as any other. While it waits the voice says once
for each attempt (again after a withdraw and retry),
`pai-voice: a reminder due over an hour ago, or by an unknown amount, waits for someone at the lamp`.
The consumer offers its oldest due item first, so newer due work waits
behind it until someone comes. A timer or reminder set by voice is not held
by this: asking for it is speech, which opens the two-minute window, so the
overdue one is said in the first quiet second after the lamp answers, and the
new one is not behind it when it comes due. Only an item set without
speaking (from an app, or an agent's `schedule` call) can wait behind an
overdue one while nobody is seen or heard (Nine and the reviewer on #1103).

**The model picks the moment (#10683).** On the second route a due
reminder's turn is a moment, as a skill's own note is
(`say::reminder_moment_turn`): the model reads the conversation and what it
knows of the room now (`world_told`'s line in the same request: who is in
view, whether people talk to each other or to it) and either says the
reminder or calls `stay_quiet`, which only that turn and a moment's are
offered. A timer is never a moment (`Asker::Reminder`'s `moment` is false
for a line a timer leads, and a late timer is never joined to a reminder's
line): it is said when due, as before, since a timer
late means nothing. With none of its words out the turn ends unsaid: the
skill's say is answered `unsaid` (`the brain chose to stay quiet`), and the
attempt is dropped as a quiet abandon (`Abandon { quiet: true }`). The
consumer never counts it toward a hold and passes that one item over
(`not said: the model chose a later moment, passed over until the voice offers it again`),
so a later due item is still offered meanwhile. The voice tells it to offer
the item again (`ToWorker::QuietOver`) once something the model chose on
has changed (`reminders::ChosenQuiet`, `coordinator::offer_quiet_one_again`),
by events already kept, never a timer of its own. The choice is kept as the
quiet `Abandon` goes out, so one settled while the privacy wait polls, before
the voice loop looks, is still offered again (test
`a_reminder_left_quiet_and_settled_in_the_privacy_wait_is_offered_again`).
What changes it:

- the talk's pause: no line for `TALK_PAUSE_US` (20 s) after the last one,
  when that pause ends after the choice (so also when the talk had already
  stopped as the model chose);
- someone came to the lamp (`eyes/near`, a face there `THERE_FOR_US`);
- the face there when it chose has stayed gone (`Presence::left_since`,
  `LEFT_FOR_US`: a flicker is no leaving);
- its last chance: `LAST_CHANCE_BEFORE_MS` (10 min, Schedule's
  `SAID_LATE_MS`) before Schedule's cut for a reminder never said,
  `REMINDER_TOO_LATE_MS` (two hours past due). Only when its lateness was
  known and that moment had not passed when the model chose.

Each change offers it once; the model may stay quiet again. It is not kept
for ever: Schedule still drops a reminder never said two hours past due, or
due on an earlier day in the lamp's zone, and the model's turn says so. An
empty room with none of these changes keeps it until the cut. The journal
says
`pai-voice: the model chose to stay quiet on the reminder due: it is passed over until the talk pauses, someone comes or goes, or its last chance`
and, when it is offered again,
`pai-voice: the reminder the model stayed quiet on is offered to it again: the talk paused`
(or `someone came to the lamp`, `the person at the lamp left`,
`its last chance before Schedule drops it`). The agent route and the Live
route ask the model no moment and say a reminder as before; only the rule
above that a late timer never joins a reminder's line is the consumer's on
every route.

**Due while the microphones are off (#1545).** A muted lamp opens no
session (`service_waiting_for_privacy`), so a reminder that comes due while
the privacy switch is closed, or the lamp is muted or asleep, is not said
then: saying it would open a session while the person has said "don't
listen" (the first builder's call on #1545). It waits, still offered by the
consumer, and the muted wait says it is owed. The journal says once for
each attempt
`pai-voice: a reminder is due while the microphones are off: it waits until they open`,
the session's trace gets `reminder_owed_while_muted`, and the voice's
health while it waits adds "a reminder is owed, to be said when they open"
and `reminder` `owed` to why the microphones are off (`bus_out::OWED`).
Only while the wait holds them closed (`Waiting::closed`: the switch, a
mute, a hand, the restart guard, a switch that cannot be read): the same
wait runs at every start of the voice while the switch is first read and
once it has read open, and a reminder pending then is no mute's, so it gives
no line that would later hold back the real one (the reviewer on #1551).
When they open, it is the first turn the voice's loop may take, said as any
late reminder is, and resolved `said`; one that waited an hour or more
follows the one-hour rule above. A timer that waited more than 10 minutes, or
a reminder more than 2 hours or past midnight, is no longer due when they
open: Schedule dropped it (#5258, "Too late to mean anything" above).
One cancelled meanwhile is withdrawn and
never said, and the health stops saying it at once. On lamp-cb94 on 17
October one came due 21 minutes into a mute, and nothing said it was owed.
Tests:
`coordinator::tests::reminders::a_reminder_due_while_muted_is_owed_once_and_no_turn_begins`,
`on_unmute_the_owed_reminder_is_offered_to_the_first_turn`,
`a_reminder_cancelled_while_muted_is_never_said`,
`a_mute_past_an_hour_leaves_the_reminder_to_the_one_hour_rule` (Schedule's
clock moved past an hour during the wait; the provider is given the
lateness) and `a_reminder_pending_at_a_start_is_owed_to_no_mute`.

Admission requires current microphone retention/privacy, ready provider, no
reply, queued input, speaker receipt or draining/prospective utterance, and one
second of fresh local silence. A promised camera look and the existing
unanswered-name second look take their owed turn before a due reminder. The
prepared reminder remains available afterward; waiting does not consume its
offer or acknowledge delivery. Room classification changes nothing for a due
reminder: Unknown, Busy and Quiet all permit the requested reminder at the
next local silence with normal readiness. A change of room classification
while the provider prepares or speaks it does not defer it. This follows
[First's answer on #709](https://github.com/autonomous-ai/physical-ai/issues/709#issuecomment-6176285386):
a timer set after restart must not wait for RoomTold's five-minute quiet
classification. Actual input, privacy, output ownership and owed follow-ups
still take precedence; a Busy classification does not mean someone currently
owns the local input turn.

Reminder text and current lateness are JSON-quoted data in a fixed spoken
reminder instruction. Every tool call from that due request is denied before
the tool desk, including Memory, Actions and any future tool. Ordinary written
requests keep their old wire form and behavior. Reminder attempts do not invent
heard/unanswered person evidence in RoomTold; actual output speech is still
recorded there. A silent reminder also does not count toward renewing a
provider session for unanswered speech. The existing short-sound rule remains:
an unanswered sound is not talk, while an ordinary unanswered speech request
still counts. A deferral is silent and leaves intake usable.
Reminder completions stay out of automatic Memory journalling, including
`PAI_MEMORY_DAYS=on`. The Days regression runs in an isolated process with
the real Voice memory queue and a local socket peer: a kept-out reminder is
followed by an ordinary exchange and a FIFO conversation-end barrier. The
peer must receive only the ordinary exchange, with its snapshot provenance.
This checks Voice's journal handoff; it does not call a real memory extractor
or establish behavior on a lamp.
Reminder output also cannot request a follow-up camera turn by beginning with
"Let me look". A per-conversation turn watermark rejects delayed reminder
transcripts as well as the current one; future ordinary turns keep their
existing look policy.

Only a successful provider terminal joined with ended input, empty PCM, no
speaker work, no playback occurrence, no gaps/reset, and actual final
provider-origin retirement produces a completion record. Multiple generations
must all retire.

**A play with gaps that mostly sounded counts as said** (#5258, #5219, the
PM's yes on #5385). On lamp-e82d (stable 10226) a reminder played through
with gaps in its playback (`audio_written_with_playback_gaps_unscored`) was
given up as never proven said and said again, three times in three hours.
Now a reply heard through (`Reply::heard_through`: settled, the provider's
answer complete, every sample of its audio written, nobody else's turn, the
microphones allowed) whose playback had gaps completes its reminder when its
words were at least `MOSTLY_PLAYED_PERCENT` (80%) of what the speaker wrote
for it: the samples handed to the speaker (`Reply::handed`) against those and
the zeros the speaker filled into its delivery gaps (`Reply::gap_zeros`, from
the gaps' accepted-zero receipts: a start's first block, then the rest at its
end; a listening gap's zeros held at a sentence's end, #828, count only once
they ran past its hold, as the gap itself does). Since a reply heard through
wrote all its audio, only the gaps' silence can bring it under 80%. Under it
the play is given up as before and offered once more. The voice says
`pai-voice: the reminder played through N gap(s), its words W of T frames
written: counted as said (#5258)`, and a skill's say on it is `spoken`. A cut,
failed or reset play is unchanged. Tests
(`coordinator/tests/reminders.rs`):
`a_reminder_played_through_gaps_counts_as_said_from_80_percent_of_its_words`
(1,200 frames of words: 300 zeros is 80%, said; 320 is 79%, offered once
more), `reset_or_playback_gap_cannot_be_relabeled_whole_reminder_completion`
and `a_listening_gaps_zeros_count_against_the_words_only_once_it_overran`. Zero audio, local failure notices, partial acceptance, first
audio, cancelled tails and late callbacks cannot acknowledge. The receipt is
the speaker's ALSA cursor evidence, not proof of acoustic fidelity or that a
person heard it. A failed reminder does not play a local failure recording.

When a new line reaches admission after that whole-output proof is already
available, the reminder first takes the ordinary completion path. The pending
line and its audio prefix stay in admission; completion updates their expected
owner, and the next capture opportunity can admit the same line, including on
a quiet frame. Only a currently owned, microphone-permitted reminder with
qualified final-retirement evidence takes this path. Partial, failed, reset or
otherwise unqualified delivery keeps the interruption path. No completion is
inferred from the successor, first audio, or accepted-but-unretired PCM.
This adds no timer, provider wait or ledger work to the coordinator. The
target is one additional capture opportunity (normally a 10 ms frame), not a
hardware or acoustic deadline. Privacy, lease and authority checks still run
before completion; without fresh capture, the pending input retains its normal
expiry rather than receiving new readiness evidence.

A skill's `from: schedule` say reads that same local completion record after
Voice tries the whole-reply join. It reports `spoken` only when the record is
`Complete` and the existing whole-playback checks still pass. A playback-clock
reset can invalidate the receipt without adding a playback gap; that case
reports `dropped` with `reminder_completion_unconfirmed`, never `spoken` beside
an abandoned reminder. Provider failures and playback gaps keep their existing
failure reasons, except a play with gaps that counts as said (above), which
is `spoken`. Ordinary says and skill sounds keep their existing checks.
This read adds no I/O or wait to the audio loop, and does not claim the worker
has already durably stored completion or acknowledged Schedule. The coordinator
fixtures pair the actual say ticket with clean, partially accepted, reset, gap,
failed, silent and privacy-revoked reminder turns; their PCM/cursor evidence is
synthetic, not a listening test.

Completion is durably stored before Ack. Exact Ack retries preserve the whole
guard and request; a newer still-pending observation may durably rebase its CAS
revision. Lost replies are checked against the actual receipt and exact current
item. Absence or advancement resolves an occurrence as gone/superseded, never
as a fabricated acknowledgement. Completed records recover after restart
without replaying sound. At most 128 unresolved entries are retained; only
proven resolved entries can be compacted, preserving a revision high-water mark.

An offer withdrawn before admission or a provider deferral before any PCM may
retry after explicit owner qualification, with at least five seconds between
attempts. A positively admitted user interruption also permits retry before
any qualified own audio generation has retired, including partly played audio
whose generation is still unretired, but only after the coordinator revokes its exact
owner, clears queued output and successfully publishes the replacement or
revoked authority. The receipt is retained until that boundary; any failure
still leaves the attempt held. An already failed provider or invalidated
playback clock does not qualify. An existing own-retirement cursor keeps the
attempt held even if no whole-provider completion arrived: those may already
be its final words. Conservatively this also holds a later unfinished generation
after an earlier one retired. It does not fabricate completion or Ack.
The same occurrence is offered after the conversation when ordinary fresh
capture, silence, readiness and the five-second attempt pace permit it. Words
already heard may repeat; no time limit alone authorizes replay.

**A single reminder cut after most of it played counts as said; cut earlier, it is
said once more as a repeat** (06c1, 5 Nov 17:04, build 10343). Two reminders
were said on time as separate lines; "Time to drink some water." (request
256) was cut by a wordless cut-in (request 257) after 4 of its 5 words,
1950 ms of it, retired as a fenced cut-in (`not completed: this attempt can no
longer speak, to be offered again`) and said again as if new (request 258).
Now, as a line cuts in on a reminder's reply (`take_interrupted_reminder`),
a reply for one item whose provider answer was complete, with at least
`CUT_HEARD_MIN_SAMPLES` (8,000) samples handed to the speaker, and those at
least `MOSTLY_PLAYED_PERCENT` (80%) of its whole answer plus the zeros of its
gaps (`Reply::mostly_heard_at_cut`), completes its receipt on the cut's own
cursor (`Receipt::heard_before_the_cut`: its playback occurrence and the
frames handed, the cut counting as the generation that ended it). The voice
says `pai-voice: the reminder was cut after H of its W samples had played:
counted as said, not offered again`, and the consumer acknowledges it as for
any completion. A joined late-reminder line cannot use this partial-cut
completion: the unplayed tail may contain an entire final reminder, and
there are no per-item audio boundaries. Its receipt retains that the offer
was joined and uses the existing bounded retry-or-held handling instead.
With no prior eligible generation retirement, a successful owner fence
produces qualified retirement. If a prior generation already retired, the
receipt remains uncertain and its drop produces `Abandon`; that path also
allows its existing bounded repeat before holding a further attempt.
This can repeat earlier items that were heard; it never claims the whole
batch was delivered from an aggregate percentage. A joined line played
through completely still completes every item as before.
Cut earlier, or cut a joined line, with a real share heard (`Reply::share_heard_at_cut`:
a complete answer, at least `CUT_HEARD_MIN_SAMPLES` handed and at least
`CUT_HEARD_SHARE_PERCENT` (50%) of the whole), the fenced `Retire` carries
`heard_some`: the consumer offers it once more only (`not completed: this
attempt can no longer speak, cut after some of it played: to be offered again
once, said as a repeat`) and holds a second such cut, as for an abandon with
audio (below). Any fenced retirement with a real share heard counts toward
that hold, whatever cut it. A light cut, some audio but under that share (the
lamp's own echo committing as a 0-word cut-in, #4938, or a cough's tail a few
frames in, #5491), carries `light_cut` instead: never counted toward the hold,
it is offered again as before, at most `LIGHT_CUT_RETRIES` (3) times for each
item, then held (`held: cut early by a line each time it was offered, so it
is not offered again`), so two early cuts never lose it silently (Heron's P2
on #5509). Such a re-offer, and one after an abandon with audio,
carries `Offer::again` (`due, offered to the voice (attempt N, said as a
repeat)`), and the provider's note opens with `reminder_policy::AGAIN`: said
once, as a repeat, beginning "Again:". A cut before any audio retries as
before, not as a repeat. Tests:
`a_reminder_cut_after_most_of_it_played_counts_as_said`,
`a_reminder_cut_halfway_is_retired_as_heard_in_part` and
`a_reminder_cut_early_is_a_light_cut` (`coordinator.rs`),
`a_cut_joined_reminder_does_not_complete_its_unplayed_tail`
(`coordinator/tests/reminders.rs`, real ledger plus single-item control),
`a_cut_in_after_some_audio_offers_it_once_more_as_a_repeat_then_holds_it`,
`light_cuts_never_count_toward_the_hold_and_are_capped` and `a_reminder_completed_at_its_cut_is_acknowledged_and_not_offered_again`
(`reminders/consumer/tests.rs`), `one_said_again_after_a_cut_is_a_repeat`
(`provider_worker/reminder_policy.rs`).

**An abandoned attempt is offered once more (#5219).** When a reminder's
reply ends with neither a completion nor a qualified retirement (failed,
privacy-cancelled, cut by talk after a generation retired, or otherwise
unqualified), its receipt's drop sends `ToWorker::Abandon` once the reply is
gone. Until #5219 the consumer held such an item for as long as that voice
ran: on stable 9980 (lamp-52e6) a one-minute timer that came due while
someone talked was cut, held and never rang. Now the first abandon of an item
retires its attempt with `RetirementBasis::Abandoned` into the same retry
path a retirement takes: offered again under a new attempt and correlation,
after the five-second pace, by the late-line rule (a late one joins others
and waits for a pause in the talk). Each reminder joined to that line is
treated the same way, each under its own attempt. A second abandon of the same
item holds it, with the `held` line, so an attempt heard without proof is said
twice at most; one said once more and never again is better than one never
said. A play heard through gaps that wrote 80% or more of its words is no
abandon: it counts as said (above). Neither a re-offer nor a held item
outlives the cut-off for one too late to mean anything: Schedule drops it
(10 min for a timer, 2 h or an earlier day for a reminder), and the attempt
then finds the item gone.

**A ring the person stopped is held (always on; its switch,
`PAI_RING_STOP_ENDS_IT`, was removed on 11 Dec 2026).** "Stop"
said over a timer's ring, the head or the button cuts the reply as talk does
(`hand::cancel`), so its receipt drops as an abandon with audio and, under the
rule above, it rang once more 5 s later (Seventh's P3 on #5258). The person
heard it; a lamp told to stop that rings again isn't listening. Two paths
hold it, each with its own line (`held: stopped by the
person over its ring`), never offered again in that voice:
- **The button, the head, or a stop-words route** (`hand::cancel`): the
  coordinator marks the receipt (`Receipt::stopped_by_the_person`) with the
  microphones on, and the abandon carries `stopped`, true only once some of
  its audio came. The consumer holds the item at once.
- **"Stop." said on a product lamp** (the Reviewer-lead's P2 on #5351): it is
  a cut-in, which settles the ring as a fenced `Retire` for the 5 s retry,
  before its words are known. When the second route then answers the line as
  a stop (`PAI_SPOKEN_STOP_ENDS`, "Okay, I'll stop there") it emits
  `ProviderOutput::StopAnswered`. `Reminders::stop_said` sends
  `ToWorker::RingStopped` for the ring last cut by a line (a fenced `Retire`
  or an abandon with audio), if within `STOP_FOR_THE_CUT_US` (5 s), once. A
  cut-in keeps the request of the line that cut it
  (`Receipt::interrupted_after_owner_fenced`), and only that request's stop
  holds the ring; a stop answered for another line holds nothing (Thirteen's
  P3 on #5351, `only_the_cutting_lines_stop_holds_the_ring`). The
  consumer takes that attempt, and those joined to it, off the retry and holds
  them. One offered again already, or a stop for another attempt, changes
  nothing. With nothing
played a stop proves nothing heard, and the `no_audio` rule below applies. The
field is sent only when true and read as false when absent. Like any held
item, it stays pending in Schedule, so a later voice offers it again after a
restart. A durable "dismissed" needs a Schedule resolution, not done here.
Tests: `a_stop_over_the_ring_is_said_only_once_some_of_it_played`,
`stopped_over_its_ring_it_is_held_at_once_and_never_rung_again`,
`only_a_ring_cut_by_a_line_waits_for_its_stop`,
`a_stop_said_for_the_line_that_cut_a_ring_is_sent_once_within_5_s`,
`a_stop_for_the_ring_a_cut_in_retired_takes_it_off_the_retry`.

`ToWorker::Abandon` carries `no_audio`: true when no audio of the reply ever
came (`Receipt::audio`, called from `Reply::append_provider_audio` on the
first non-empty provider PCM, was never called). Such an attempt was certainly
not heard. A timer's ring is a model turn with a spoken turn's 3 s start bound
(`BEGIN_WITHIN`); on lamp-9adf (build 10012, the same on 9980) a ring whose
chat had not begun in 3 s ended `GaveUp` with no audio (the skill's say
`dropped (no_audio_answer)`) and was held for good, since `ReminderDeferred`
fires only before a turn begins. Now an abandon with `no_audio` retries the
item without counting toward the once more: after the same pace, under a new
attempt, at most `NO_AUDIO_RETRIES` (5) times per item; a sixth is held with
its own line. An attempt that played some sound keeps the once-more rule,
whatever came before. The field is sent only when true and read as false when
absent, so a packet from a build before it is taken as possibly heard. The
counts are kept in the consumer's memory, per item, for the items still
waiting to be said. A voice restart forgets it, which changes nothing:
a later voice offers every attempt an earlier one left again
(`PreviousProcessExited`, below), held ones too. A completed or resolved item
is never offered again: the ledger refuses a retry of one, and resolution
drops it from the retry map. Tests:
`abandoned_once_is_offered_again_after_the_pace_and_twice_is_held`,
`joined_ones_in_an_abandoned_line_are_offered_once_more_then_held`,
`an_abandoned_one_completed_or_resolved_is_never_offered_again`,
`a_never_voiced_attempt_is_offered_again_without_using_the_once_more`,
`never_voiced_attempts_are_offered_again_five_times_then_held`
(`reminders/consumer/tests.rs`), `an_abandon_says_whether_any_audio_came`
(`reminders/tests.rs`) and
`no_audio_or_provider_failure_stays_pending_and_selects_no_failure_recording`
(`coordinator/tests/reminders.rs`).

At the relay's usage limit, for an English owner (#7642, V2's
ruling A), every such chat turn is refused, so a ring would end with no
audio five times and be held. Instead the second route rings a due timer
with "Your timer is done." and a reminder with "You have a reminder.", from
clips rendered at start ([second-voice.md](second-voice.md)), and the turn
ends answered with that audio: the item is completed as said, rung once,
neither held nor rung again. The consumer reads the item's `kind` from
Schedule's `get` into `Offer::timer`, passed on as `ProviderInput::Reminder`'s
`timer`; both are sent only when true and read as false when absent, so an
older packet is a reminder's. A timer said with others as late takes the
reminder's line. Tests: `an_offer_without_timer_is_a_reminders_and_sent_as_before`
(`reminders/tests.rs`), and the three in `second_provider/tests/limit_local.rs`
named for a due timer (the third pins that a run of plain 429s rings none:
only the relay's `usage_limit` 429 does).

With no link (`PAI_OFFLINE_RINGS`, #8632, off unless exactly `on`; on in
the product's pai-voice since #8708's switch-on), a due
timer or reminder rings on time. Before, a ring was only ever a model turn,
and its gate needs a ready cloud session (`unasked_session`), so with the
link down nothing passed it: on lamp-06c1 on 25 Nov a 4-minute timer set
before a cut was silent for 409 s and rang 414 s late, 5 s after the link
came back. With the switch, once the link has been down past its grace
(`bus_out::LINK_GRACE_US`, 5 s) and no session is ready, a due item that
passes every other gate of a reminder's (the lamp free, the room quiet, the
microphones open, not paused, an overdue one only with
someone here and after a pause in the talk) is rung from its clip as a turn
of the lamp's own (`commit_offline_ring`, origin `offline_ring`): "Your
timer is done." for a timer and "You have a reminder." for a reminder
(`language::ring_words`, in the owner's language), warmed into the speech
cache at start (`TtsCache::keeping_offline_rings`) and read, never
rendered, as it rings (`TtsCache::ring_clip`: the owner's words, else the
English). Nothing goes to the provider, and it waits for no skill's ask
(`SKILL_WAITS_US`), since a skill's words need the model. The item's receipt
rides the turn as a model ring's does: its first chunk handed to the
speaker counts as its audio, its retirement as its generation, and played
whole with the microphones open it is completed as said
(`Reply::complete_reminder`), so the consumer acknowledges it and nothing
about it is said again when the link returns. A reminder rung from the
generic line is the exception (#8708, call 5, c7183858037): it is not the
reminder told, so it is marked "rung, not told" and its words are told once
the link is back (below). Cut before any of it
sounded, it is `no_audio` and offered again; cut after, it keeps the
once-more rule. With no clip kept (the cache never warmed, or no speech
cache), the item waits for the link as before, said once per item in the
journal. The proof's `provider_session` is the last session the link had
(`CloudAvailability::last_session`); a voice that has never seen one waits
for the link. Off, nothing changes. Tests:
`a_due_ring_is_rung_from_its_clip_only_offline_past_the_grace_and_unpaused`
(`offline_rings.rs`),
`an_offline_ring_played_whole_completes_its_item_and_one_never_sounded_is_not_heard`
(`coordinator/tests/reminders.rs`),
`the_offline_rings_lines_are_warmed_only_with_the_switch_and_read_not_rendered`
(`say/tts_cache.rs`) and
`the_offline_rings_lines_have_their_words_in_each_language` (`language.rs`).
A reminder rings in its own words (#8708, the first builder's yes on 26 Nov,
c7196552760). The consumer child, the one process that already reads each
reminder's text, renders each reminder (never a timer) with no current clip
at a walk's end, on a thread of its own (`ring_clips::spawn`), never in its
tick: `ring_clips::words`, the offline ring's reminder line
(`language::ring_words`, "You have a reminder." in the owner's language)
and its text, through the second route's speech service
(`TtsCache::render_once`, the cache built with nothing warmed,
`tts_cache::built_from_environment`). Its packets to the voice keep carrying
ids and times only, never words: the pipe's test from #8687 stands
unchanged. A clip is kept at `ring_clips::DIR`,
`/var/lib/pai/voice/schedule-delivery/ring-clips/<store_id>-<id>.wav`
(0700, inside the delivery folder, so a reset wipes it with it), with a
sidecar `<store_id>-<id>.json` of its words' SHA-256 and the
`voice|model|language` it was rendered in; a change in either renders it
again. It is keyed by id, so a repeat or a snooze keeps it. At each walk's
end (at most once a second) a clip whose id is no longer in Schedule goes
(said, cancelled, an edit's old id, its person forgotten by `Forget`), and
every clip of another `store_id`. A failed render is tried again after
`WARM_EVERY` (60 s), then twice as long each time, at most
`WARM_EVERY_MOST` (1 h). The folder holds at most `ring_clips::MOST_BYTES`,
122,918,400 bytes (128 items × (a 20 s clip at 24 kHz, 16-bit, 960,044
bytes, and a 256-byte sidecar)): past it nothing more is rendered, and the
journal says so once. A render past 20 s is not kept.

Offline, the voice reads the due item's clip by its id and checks it
against the offer's text, which it is given when the item is due, and the
voice it speaks in (`offline_rings::ring_for`, `Clips::own`): the clip
plays, and late ones joined into one ring (`Offer::also`) play each clip in
turn. A timer, or a reminder with any clip missing or stale, rings the
generic line. A reminder rung from the generic line, played whole or mostly
heard, is settled `ToWorker::RungOffline` (`Receipt::untold`), not
completed: the consumer marks it "rung, not told" in its ledger
(`DeliveryLedger::mark_rung_untold`, `delivery::SCHEMA` 3, written as 3
only while an item is marked, so a build from before sets it aside as a
newer build's and every other ledger reads as before) and offers it again
with `Offer::rung_offline`. Such an offer is never rung offline again; once
the link is back it rings as a model turn, in its words, once, and its
completion clears the mark. The mark survives a restart. With no session
seen yet, no clip is read, and an item found waiting is not read again on
later passes (`offline_rings::OfflineRinger`, Twelve's P3 1 on #8687). A
factory reset wipes the folder (`reset-plan-product.json`). Tests:
`a_reminder_rings_offline_in_its_own_words_from_its_clip`
(`offline_rings.rs`),
`a_clip_is_rendered_once_while_online_and_again_when_text_or_voice_changes`,
`the_clips_stop_rendering_at_their_bound_with_one_journal_line` and
`a_sweep_keeps_only_the_live_ids_of_the_store` (`ring_clips.rs`),
`a_clip_goes_when_its_id_leaves_schedule_or_the_store_changes` and
`a_generic_ring_stays_rung_not_told_and_is_told_once_when_the_link_is_back`
(`reminders/consumer/tests.rs`),
`a_generic_offline_ring_played_whole_is_settled_rung_not_told`
(`coordinator/tests/reminders.rs`), `rung_not_told_survives_a_restart`
(pai-schedule's `tests/it/delivery_ledger.rs`) and
`a_product_reset_leaves_no_ring_clips` (pai-setup's `tests/it/reset.rs`).

The link is checked once before a ring (the first builder's call 2). On the
second route as the only voice, the link read down only once a turn failed
on the network, so a ring due in an outage nobody had spoken in was first
tried as a model turn and rang late. With the switch the consumer child
walks the store for the soonest item set and not yet due, a walk begun at
most once a second (`UPCOMING_WALK_EVERY_US`) and one page (8 items) a tick, and tells the voice its id, delivery and due time on the
monotonic clock (`FromWorker::Upcoming`), never its words, only when it
changes and in the tick's `Idle` slot. From
`offline_rings::PROBE_BEFORE_DUE_US` (10 s) before that due time, the
coordinator sends the provider worker one `Control::CheckLink` for that
item (`offline_rings::asks_link_check`); a full control socket
(`WouldBlock`, the worker stuck in a slow call, #8204) leaves it unasked and
the next pass asks again, never ending the voice (`ask_link_check`). So
does a stall going on (the worker's renewals being skipped,
`RenewalStall::skipped`): a check queued behind a stale renewal could end
the second route's worker, so it is asked once a renewal is taken again
(Twelve's P3 2 on #8687; with the passes' choices,
`offline_ring_passes_read_no_disk_without_a_session_and_ask_no_check_in_a_stall`
in `coordinator/renewal_stall_tests.rs`). The second route runs the check it
already runs after a network fault (`second_provider::link::Watch::ask`,
`Link::ask`: a bare connection to each service host, bounded at
`PROBE_WITHIN`, 4 s), skipped while a check runs, while down, without
targets, and within `LINK_CONFIRMED_WITHIN_US` (60 s) of a completed turn
or a check that found a host. No host answering takes the link down
(`ConnectTimeout`) by 6 s before due, so at the due time it is past its 5 s
grace and the ring plays from its clip; once down, the existing 5 s
re-checks run as before. Nothing is checked with no ring due, and nothing
outside this once. The Live worker takes nothing from `CheckLink`; the
session records `offline_ring_link_check`. Tests:
`the_link_is_checked_once_ten_seconds_before_a_due_ring_and_never_with_none_due`
and `a_ring_whose_check_reads_down_plays_from_its_clip_at_due`
(`offline_rings.rs`),
`a_check_before_a_ring_runs_once_and_not_within_a_minute_of_the_link_found`
and `the_watch_skips_the_check_within_a_minute_of_a_turn_completed`
(`second_provider/link.rs`), and
`with_offline_rings_the_soonest_ring_not_yet_due_is_told_once_and_never_its_words`
(`reminders/consumer/tests.rs`).

Crash-uncertain attempts (no settlement ever sent) stay pending without
re-speech while the voice that made them runs. Such an oldest entry does
not starve other due work: a bounded page scan may select another pending
item.

Nor does one that cannot be offered now (#5498). Until then a failed offer
of an unknown oldest ended the tick before the scan, and a failed one in the
scan ended it too, so one bad item silenced every later reminder, and the
later ones journaled nothing (lamp-52e6, 6 Nov: oldest id 35 refused with
`stale_revision` every tick). Now the failure is journaled as
`not offered: <why>` once per item and reason, the item is passed over for
that tick, and the scan goes on to the next due one; it is tried again on
later ticks, at most one Get per item per tick, over one page of 8. A
refusal that is the ledger's own and not the item's, a fence ahead of the
store (`stale_revision`, same `store_id`) or `store_changed`, still refuses
every item: each is then journaled, so the cause shows, but none is said.
Test:
`an_unofferable_oldest_does_not_silence_later_items_and_each_failure_is_journaled`
(`reminders/consumer/tests.rs`).

**A fence ahead of the store (#5560; always on, its switch removed).**
Without the re-fence a ledger fenced ahead of its store (a store put back
to an older revision under the same `store_id`) refused every item as
above, and a timer set then said "Timer set." and never rang. Now:

- **Re-fence at start.** The consumer arms the ledger as it opens it
  (`DeliveryLedger::refence_at_start`) and spends it on its first tick with
  the bus's store revision (`refence_to`), or on the first item observed
  below the fence (`prepare`), once; later in the same run an older revision
  is `stale_revision` again. An entry observed at a revision the older store
  never reached can never fit under it, so the re-fence lets it go
  (`let_go_unfit`): one said (completed) is kept as acknowledged and never
  said again; one never said may be offered again, as after a restart, and
  leaves the consumer's retry. The journal says `schedule delivery: the
  ledger's fence (N) was ahead of the store's revision (M); re-fenced to the
  store, letting go of K entries it never held`, with no item text.
- **An acknowledged item stays acknowledged.** Compaction (and a let-go of a
  said entry) keeps the item as `acknowledged`: its key and its set's
  request id, the newest 128, written only when not empty, read by older
  builds as unknown metadata. The entry keeps the request id from the item's
  Get (`request_id`, absent in entries from before). An acknowledged item put
  back pending by the older store, same key and request id, is refused
  (`acknowledged`) after the fence check, so an unarmed ledger refuses it as
  `stale_revision` exactly as before. A new set the older store gives the
  same key (it reuses ids after a restore) has its own random request id and
  is admitted (the Reviewer-lead's probe on #5668); an entry from before,
  with no request id, matches on the key alone.
- **How it recovers.** At a start with the switch on, the re-fence always
  happens (entries that don't fit are let go). A store put back while the
  voice runs leaves the ledger unarmed; after a minute of refusing every
  item (`REARM_US`) the consumer arms it again, and the next tick re-fences.
  Until then the fallback below holds.
- **Fallback: no timer set to never ring.** Each tick the consumer judges
  whether an item at the bus's store revision would be refused for the
  ledger's own fence (`DeliveryLedger::refuses`: not re-fenced, an entry
  that doesn't fit, or `store_changed`). While it would, it rewrites
  `cannot-ring` in the delivery directory each tick and journals the change
  once each way; the consumer removes it at start, and a file older than
  `reminders::CANNOT_RING_FRESH` (2 s) counts as absent, so one left by a
  consumer that stopped blocks nothing for longer. `set_timer`,
  `set_reminder` and `repeat_reminder` are then refused before they reach
  the schedule (`tools::ask_schedule_for`), told `reminders::CANNOT_RING`
  ("Nothing was set … Say you couldn't set it"), so
  `second_provider::timer_line` gives no "Timer set." line. On the second
  route such a refused call is no call of its kind for the claim check,
  so a "Timer set." in the model's own words
  after it is held and asked again, then said as the not-done line. The Live
  route has no such check: there it rests on the refusal's words. Both
  voice routes' workers get the switch and the directory (`process`,
  `ledger_refence_worker_environment`).

Tests: `a_voice_started_on_a_ledger_ahead_of_the_store_says_a_due_timer`,
`a_ledger_that_cannot_ring_refuses_a_new_timer_and_says_it_is_not_set` and
`a_ledger_refusing_for_a_minute_is_rearmed_and_rings_again`
(`reminders/consumer/tests.rs`);
`a_timer_claimed_after_a_set_the_ledger_refused_is_never_said`
(`second_provider/tests/action_claim.rs`);
`a_reopened_ledger_ahead_of_its_store_refences_but_never_readmits_an_acknowledged_item`,
`a_new_timer_given_an_acknowledged_items_key_after_a_restore_is_admitted` and
`a_refence_lets_go_of_an_entry_the_restored_store_never_held`
(`crates/schedule/tests/it/delivery_ledger.rs`). Not run on a lamp.

A voice started after them offers them again (the first builder, 2026-10-16:
on lamp-4ace two reminders prepared by voices since restarted stayed pending
for ever and were never said). When the consumer starts it holds the
per-UID claim, which moves to the voice that started it and is released only
when that voice exits, so every earlier voice and any sound it could make has
ended. Each entry an earlier consumer session prepared and never completed is
retired with `PreviousProcessExited` and offered as a new attempt; the
journal says `prepared by an earlier voice and never said: to be offered
again`. One that was heard without proof may be said twice; that is chosen
over one never said. There is still no replay on elapsed time, a stale PID or
a reopened ledger alone.

## Task 6 service verification and handoff

This section records the original Schedule service qualification, before the
Task 31 Voice integration above. Its counts and timing boundaries describe
that earlier source. The service subsequently went onto lamp-4ace; this
historical host evidence does not describe that installation.

All evidence below is from Third's development host on **2026-10-14**: Intel
Core i7-10700K at 3.80 GHz, 16 logical CPUs, 64 GiB RAM, macOS 26.6.2 / Darwin
25.6.0 x86_64, pinned Rust/Cargo **1.96.0**. The workspace and qualification
scratch parent `/private/tmp` were on the APFS data volume `/dev/disk1s2`,
mounted at `/System/Volumes/Data`; this was not a tmpfs check. See the
[machine record](verification/schedule-host-20261014/machine.json).

The pre-change workspace build passed. The full required gate passed
`cargo fmt --all --check`, strict all-target Clippy and serial tests for all
**15** touched/dependent packages, and `cargo build --workspace`, with Cargo
`--offline --locked`. Tests reported **2,618 passed, zero failed, nine inherited
ignored**. The package list, exact commands, timings, source hashes and
[ignored cases](verification/schedule-host-20261014/ignored.json) are retained
in [the gate record](verification/schedule-host-20261014/results.json).

The first release qualification exposed a Darwin client issue after that gate:
changing a read timeout after the server closed returned `EINVAL` despite
buffered reply bytes. Both failed full runs and a small socket reproduction
are retained in the [failure ledger](verification/schedule-host-20261014/failures.md).
Only the qualification example and its Cargo test/feature declaration changed
thereafter; production Schedule and Msgs source remained identical. The example
now uses nonblocking reads/writes with readiness polling and its cumulative
deadline, with explicit close/fragment/boundary regressions. The
[final supplement](verification/schedule-host-20261014/supplement-results.json)
passed workspace format, all 15 packages' strict all-target Clippy, Schedule's
**129 tests with none failed or ignored**, and the workspace build.
This task adds **141 tests**, none ignored; failures were corrected rather
than removed from the gate.

The source-only copy at
`/private/tmp/lamp-schedule-standalone-8mwn7xax/lampOS` initially contained
978 files, 28 workspace members and 29 local packages including vendored Tough.
Every local dependency resolved inside that copy; its target directory was
separate from the checkout. It built the whole workspace. After refreshing
the two corrected files, that build passed again and Schedule + Msgs reported
**185 passed, zero failed or ignored**. This uses the host's existing
Cargo cache and pinned toolchain, not dependencies copied from V1. Final source
hashes matched after the supplement and measurement.

One successful release invocation of `schedule_check --scratch-parent
/private/tmp --samples 100` records **510 real host timings**: five series
with a first call and 100 warm calls, plus five single observations. The first
call is the first of that operation after its labelled setup, not a whole
process cold start. Set grows the list from one to 101 items; Ack shrinks it.
List measures one page, not a full scan through every item. Warm median is the
average of the two middle samples; table values are rounded to six decimal
places. No other Third-owned build or test ran
during this measurement; unrelated host load was not controlled. Full samples,
boundaries and binary hashes are in the
[qualification output](verification/schedule-host-20261014/qualification.json)
and [measurement record](verification/schedule-host-20261014/measurement.json).

| Operation, milliseconds | First call | Warm median (100) | Warm maximum |
|---|---:|---:|---:|
| Direct durable Set | 75.44885 | 75.299712 | 94.280184 |
| Direct List, first page (up to 8 items) | 0.194719 | 0.139454 | 0.163894 |
| Direct durable Ack | 76.05017 | 75.226196 | 96.577391 |
| Unix durable Set roundtrip | 64.58232 | 81.878153 | 112.466039 |
| Unix Status roundtrip | 5.208467 | 5.959374 | 14.440621 |

| Single observation, milliseconds | Elapsed |
|---|---:|
| fresh Store + Engine open | 218.521855 |
| existing Store + Engine reopen | 0.671332 |
| one durable overdue transition for 101 timers | 75.2287 |
| authored clock jump to bus subscriber receipt | 136.05589 |
| one Status roundtrip beside a silent client | 7.582396 |

Direct durable calls include validation, snapshot serialization, SQLite commit
and directory sync. Unix Set also includes connection, request serialization,
owner queue and response read/parse; fetching its revision guard is outside
that timed call. The bus observation includes the nominal 50 ms scan, pending
commit, publication and receipt, with subscription setup excluded. It can use
the datagram or retained Latest value. The full labelled boundaries are in the
JSON. The client uses cumulative nonblocking read/write deadlines; an OS stall
in its initial local connect is not qualified. The 250 ms response target is
a reference, not an asserted lamp result.

The binary uses an authored trusted UTC epoch and authored boot clock. Its
one-hour clock jump makes 101 ten-minute timers 50 minutes late. It verifies
restart identity, every retained pending item, exact delivery acknowledgements,
an immediate Ack replay, an empty queue after Ack/reopen, every runtime pending
page, and service responsiveness beside one silent connection. These are
functional checks of authored downtime. They do not measure a real one-hour
outage, sound, model latency, clock synchronization or power-loss survival.
The temporary directory was removed after its owners stopped.

**First: build and run.** In the usual ARM64 build environment:

```sh
cargo build --release --locked -p pai-schedule --bin pai-schedule --example schedule_check
```

Copy the example binary through the usual review/deployment process. On the
lamp, choose a short absolute scratch parent on persistent storage. Check that
choice with `findmnt -T "$HOME"`; do not use `/tmp` if it is memory-backed. If
the home directory is on persistent storage, the qualification command is:

```sh
./schedule_check --scratch-parent "$HOME" --samples 100
```

It needs no Rust installation, source checkout or fixture files on the lamp.
It creates only its own private `sc-*` child, starts local storage/socket/bus
owners using authored clocks, and removes that child after they stop. It does
not open audio or motors. Expect exit 0, `ok:true`, 101 Set receipts in each
path, 101 verified runtime pending items, and zero pending items after the
direct Ack/reopen check. Keep the raw output and lamp name; a failed check
must remain a failure, not be silently retried into a timing claim.

Then qualify the actual enabled service with Linux BOOTTIME, the lamp's boot
identity and synchronization marker: suspend, restart/reboot, clock trust loss
and correction, overdue recovery, cancellation and repeating backlog. First
qualifies the optional Voice wiring and its privacy/quiet admission, exact token fetch,
interruption, completed-playout acknowledgement, and consumer crash window.
Register the private Schedule directory with personal-data reset before use.
No production deployment is included here.

**Most likely wrong on the lamp:** clock trust and the stored wall-time
fallback after a reboot, storage sync cost or power-loss recovery on its real
flash, and Voice treating a published due notice as completed speech. The
qualification binary deliberately does not substitute for those checks.

## What the Task 6 host evidence did not show

Linux/ARM64 execution, actual Orange Pi storage
durability under power loss, Linux suspend/reboot and
clock-synchronization transitions, ARM64 resource use, first and repeated
durable-request latency, due-to-audible latency, late-reminder wording through
the real model, provider tool declarations, final privacy/quiet admission,
interruption and completed-playout receipts, consumer crash deduplication, and
timezone-database upgrade recovery were not established by those host tests.
No reminder was claimed as heard from them. The current supported toolchain
is the version pinned in `rust-toolchain.toml`.

## Task 31 lamp qualification

First installs the reviewed exact-head ARM64 artifact through the lamp's usual
process. Keep both new switches absent for the first minute and check ordinary
conversation, interruptions, privacy, light and volume. Then enable
`PAI_SCHEDULE_TOOLS=on` in both Actions and Voice, with their
`PAI_SCHEDULE_SOCKET` pointing at the installed service. Voice also needs its
existing `PAI_ACTIONS_DIR`, `PAI_SCHEDULE_SPEAK=on`, and an explicitly
provisioned private persistent `PAI_SCHEDULE_DELIVERY_DIR`, separate from
Schedule's store and from temporary audio sessions. Register that personal
state with reset. Never delete the ledger to repair uncertain delivery.

For the checked-in lamp-4ace Voice unit at `d5d765862`, Voice runs as root and
expects Actions at `/run/pai-actions`. After the off-state minute, First can
provision `/var/lib/pai/voice/schedule-delivery` as root-owned 0700 and add
these lines to each unit's `[Service]` drop-in, retaining its existing binary
arguments and provider settings:

```ini
# pai-actions.service
Environment=PAI_SCHEDULE_TOOLS=on
Environment=PAI_SCHEDULE_SOCKET=/run/pai-schedule/call.sock
```

```ini
# pai-voice.service
Environment=PAI_SCHEDULE_TOOLS=on
Environment=PAI_SCHEDULE_SOCKET=/run/pai-schedule/call.sock
Environment=PAI_ACTIONS_DIR=/run/pai-actions
Environment=PAI_SCHEDULE_SPEAK=on
Environment=PAI_SCHEDULE_DELIVERY_DIR=/var/lib/pai/voice/schedule-delivery
```

First reloads the units and restarts Actions before Voice. If the installed
Voice user differs, provision the ledger for that actual UID instead. To
disable this integration, remove both Schedule switches, run
`systemctl daemon-reload`, and restart Actions before Voice. Keep the
persistent ledger and claim file.

Read the parent policy during the off-state minute, then inspect both after
enabling. These commands read scheduling metadata without printing provider
arguments or environment values:

```sh
voice_pid=$(systemctl show -p MainPID --value pai-voice.service)
chrt -p "$voice_pid"
schedule_pid=$(pgrep -P "$voice_pid" -f ' schedule-consumer$')
chrt -p "$schedule_pid"
ps -o pid,ppid,ni,comm -p "$voice_pid,$schedule_pid"
```

Expect exactly one consumer PID, `SCHED_OTHER` with priority 0 and nice 19.
The parent must retain the policy it had without this integration (the
checked-in unit requests RR20). No consumer PID means the optional worker
failed or was not enabled; it is not a successful scheduling check.

Use the existing service options, provider, bus root, microphone and speaker;
this change supplies no deployment file or new provider configuration. Only
one Voice process under the service UID can hold the consumer claim. Leave
the persistent claim file in place. If Schedule restarts more than eight
times in one consumer lifetime, restart Voice after its old audio workers
exit; the bounded publisher history otherwise refuses another publisher.

Run these spoken cases, keeping the lamp name, installed binary SHA-256,
the Schedule switches/path settings above, raw logs and actual timing boundaries:

1. Immediately after restart with the room still Unknown, "Hey Lamp, set a
   timer for one minute." Verify
   one durable success and one due occurrence, time from the end of the
   person's request to the confirmation, and from actual due time to first
   audible reminder and final audio retirement. Repeat at least ten times;
   distinguish the first use and every failure. Unknown must not add a
   five-minute wait; the reminder uses the next qualified local silence.
2. Set another timer, list it, cancel it and wait beyond its due time. Also
   cancel or snooze one while the provider is preparing its reminder; it must
   stop under the 750 ms maximum lease plus existing output-revocation bounds.
   Measure that boundary on this lamp rather than quoting the host poll cost.
3. Let a reminder become due in each room state: Unknown, Busy and Quiet.
   With local silence and normal readiness it must speak in each state,
   including when the classification changes during provider preparation.
   Separately try someone speaking, mute and a pending short utterance: no
   reminder may take that person's turn or bypass privacy. Confirm later
   delivery when current input and readiness permit it.
4. Interrupt before any audio generation has retired. It remains pending
   without Ack, then may be offered after the conversation once ordinary
   admission and attempt pacing permit it; partial words can repeat. Separately
   interrupt after the final retirement, or interrupt a multi-generation
   reminder after its first generation retired: both are abandoned, offered
   once more after the pace without Ack, and held if abandoned again (#5219).
   Privacy cancellation is the same. Explicitly list and snooze/cancel to
   resolve an uncertain attempt that is held.
5. Restart Voice with an unknown prepared attempt; the new exclusive voice
   claim permits another attempt under the existing restart policy, so it may
   be heard again. Restart after a recorded completion but before Ack; it
   reconciles without sound.
   Lose an Ack reply and change another reminder before recovery; an old
   receipt must not consume the next recurring occurrence.
6. Stop Schedule or make its ledger unavailable. New requests must report
   refusal or uncertain commit honestly, while ordinary conversation and
   physical Stop remain usable. A due text quoting "Let me look" or tool
   instructions must not cause a camera continuation or execute a tool.
7. Let a reminder become due while the lamp still owes a promised camera
   look or a second look after an unanswered named call. Include delayed
   provider completion after the previous audio has drained. The owed
   follow-up must get its turn first; the reminder stays pending without
   Ack and becomes eligible again only after the follow-up and ordinary
   readiness checks allow it.
8. Begin a new line immediately after a reminder's last sound. When successful
   provider completion and every final speaker cursor were already received,
   verify one completed delivery, the complete next-line prefix, and no replay
   after a Voice restart. Compare a partial reminder and a reset before final
   completion: neither may gain an acknowledgement from the next line. Keep
   capture-read, final-retirement, completion and successor-admission times
   separate; host scenario time does not establish audible latency on the lamp.

Most likely wrong there: Gemini's supported schema subset and faithful
spoken wording, timely local-silence admission in a busy office,
real ALSA generation/cursor retirement, and flash stalls extending consumer
work beyond its offered lease. First should also verify that the child is
`SCHED_OTHER`/nice 19 while Voice retains its audio policy; the ordinary-user
Linux test does not exercise a transition from privileged RR20. Socket deadlines do not bound a kernel-stalled
filesystem operation; process isolation keeps that work outside the urgent
audio loop. No real provider, audible completion, acoustic latency, physical
power cut or lamp privacy behavior was established by the new host fixtures.
