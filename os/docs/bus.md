# The bus

> The updater `lamp-update` keeps its original program name, paths and settings.

Programs on the lamp use `pai-bus` (`crates/bus`) to share data on topics,
ask for a reply through a [service](#services) or follow a longer job
through an [action](#following-an-action).

A sensor publishes its stream once
(`mic2/audio`, `camera/image`, `body/joint_states`), any number of consumers
subscribe, and a consumer publishes what it derives (`humans/faces/tracked`,
`voice/heard`) the same way. It is decision 15 and step 0 of
[brain-build.md](brain-build.md).

There is no broker: the lamp is several processes with different owners, one
failing must take no other down, and a process in the middle is one they
would all need. A topic is a directory, a subscriber a datagram socket in it,
and a publisher sends public messages straight to the sockets it finds there.
[Private calls](#private-calls) restrict who receives each message.

## Source-name CI guard

The [bus-name source guard](../tools/bus-name-check/README.md) checks crate
sources with the bus's actual validator in the existing clippy CI job. Known
negative fixtures are kept separate from production failures, and unresolved
runtime expressions are reported rather than treated as validated names.
The [8 December audit](verification/bus-names-20261208/README.md) records the
two Voice subscriber failures fixed by #9901 and the generated Skills search
name's counter bound. Search subscribers now use `skills_find_{n}`: its
12-byte prefix plus a u64's maximum 20 digits fits the 32-byte token limit.

## Layout

Under a root, `/run/pai-bus` unless `PAI_BUS_ROOT` or the caller names
another (an absolute path, on a filesystem with hard links):

    <root>/<topic>/subs/<subscriber>.<pid>.<count>.sock   one for each subscriber
    <root>/<topic>/pubs/<publisher>.<pid>.<boot>          one for each publisher that is alive, with its drops
    <root>/<topic>/declaration                            what the topic carries, if a publisher said
    <root>/<topic>/latest                                 the newest message, kind `latest` only

Directories are made when first needed, mode 0770 unless the `Bus` is told
another. Ordinary sockets and files use 0660. For a [private call](#private-calls),
the request directory `subs/` uses 0750 with any setgid bit preserved,
`service.sock` uses 0620 and the `.private` marker uses 0600.
A topic name consists of
tokens matching `[a-z][a-z0-9_]{0,31}` joined by `/`, each a directory
under the one before, grouped by the part the data comes from and named for
the data (`mic2/audio`, `body/joint_states`, `room/state`). It is 96 bytes at
most, and no token is `subs`, `latest`, `pubs` or `declaration`, which a
topic's own directory uses. A subscriber's or publisher's name is one such
token (`body`, `lamp_bus_cli`). A `.` between tokens and a `-` inside one,
which the first version of the crate took, are refused. So is anything else,
before the filesystem is touched, and so is a socket path over 103 bytes, the
less of what macOS and Linux hold.
A subscriber binds as `<...>.new` and links that to its `.sock` name, the
only names publishers look at: a socket's file is there a moment before the
socket can be sent to, and on the Mac 61 of 400 bound directly were removed
as dead by a publisher that looked with every message.
A subscriber's file is removed when it is dropped, and a publisher that is
refused removes it. One that ends without its Drop (an `exec`, a crash, a
kill) leaves it, and a process that `exec`s keeps its pid and counts from 0
again (`lamp-update` does, onto each new build). So a subscriber that finds
its name taken (`.new` or `.sock`) connects to it: refused, nobody is bound
there, and it removes the file and takes the name; answered, it takes the
next count, and after 8 it fails with `no free socket name` (#7439).
A publisher does the same when it reads `subs/`: it connects to each
newcomer before it links it, and to those it links when the newcomers would
not fit, and removes every file nobody is bound to. So a dead subscriber
never takes a place under the cap of 64, and the sockets a voice leaves at
each restart go at the next publish, however seldom the topic is published
(#8272).
Both reach `subs/` through its handle, and only a name that is a socket.
A publisher connects to each subscriber's socket once and sends on that
connection. A file is removed only while its name is still the socket that
was found, so a subscriber that has taken the name since keeps it.

A publisher of a `latest` topic writes each value beside `latest`
(`.latest.<boot>.new`, made new: never a file that was there, never through
a link, mode 0660 whatever the umask) and renames it over `latest`, through
the topic's folder's handle. It holds that handle from one message to the
next, so a message opens no folder: each value used to open every folder
from the root twice, three folders each time for `camera/image`. Each look
at `subs/` (every 200 ms unless the `Bus` is told another) opens the topic's
folder afresh from the root, one name at a time, and holds that one from
then on. Another folder found at the name is held in place of the old one.
Nothing there, or a link, lets the old one go, so a link at the topic's name
is never gone through. A held folder that has been removed (the bus emptied)
takes no file. The value then goes at once to the folder at the topic's name,
which is made again if it isn't there. Between two looks, a folder moved away
from its name and still there keeps the values, the same 200 ms a publisher
goes on with the subscribers it knows.

A publisher's entry in `pubs/` is a file whose time says when the
publisher last showed that it was alive. It is empty unless the publisher
has dropped a message for a subscriber (below). It is there from the publisher's
first message, or from the start if the publisher declared the topic. The
publisher gives it a new time at most once a second while it publishes, and
when it calls `Publisher::alive()` with nothing to publish, and removes it
when it ends. An entry not refreshed for a lease (3 s unless the `Bus` is
told another, the same for every process on a root) is a dead publisher's:
whoever lists the publishers removes it. A publisher that was only silent
puts its entry back with its next message.

### Publisher cadence in local fixtures

`Bus::publisher_with_cadence_clock` and
`Bus::publisher_declared_with_cadence_clock` accept an explicit pure
`Fn() -> Instant + Send + Sync + 'static` for a local fixture's publisher.
The caller advances that clock; reading it must never advance time. It
controls only the existing subscriber-rescan and presence-refresh cadence:
200 ms and 1 s with the default bus settings. Undeclared construction does
not read it. Declared construction reads it once at the original first
presence refresh, after the real declaration write; each valid delivery
and each `alive()` call takes its own original sample.

The ordinary constructors still use `Instant::now`. These explicit
constructors leave header UTC, caller-supplied `at_us`, real filesystem
mtime leases, sockets, delivery results and error suppression unchanged.
They do not advance a subscriber or a worker, or establish that its work
completed. No existing test is migrated by this constructor seam.

## A message

One datagram: a line of JSON, a line end, then the payload's bytes untouched.

    {"topic":"body/joint_states","kind":"latest","enc":"json","type":"pai_msgs/JointState","source":"body","boot":"9f3a6c1e04b7d25a","seq":412,"at_us":98123456,"at_unix_ms":1791878400123,"expires_ms":500}
    {"name":["yaw"],"position":[0.12]}

`enc` says how to read the payload: `json`, `none` (there is none), or
`json+pcm` for sound (`pai_msgs::Audio::ENCODING`): a JSON `Audio` header
line, then the samples. `type` (optional) says what
the payload is, by the name its publisher declared for the topic; a publisher
that declared nothing leaves it out, and so does a recording made before
there were types. `source` is the publisher's name, `boot` sixteen hex
characters it picked when it was made, `seq` its count on this topic from 1,
`at_us` the caller's monotonic clock in microseconds, `at_unix_ms` the wall
clock, `expires_ms` (optional) how long after its stamp the value means
anything, and `clock` (optional, last) the kernel's boot id
(`/proc/sys/kernel/random/boot_id`; on a Mac the boot session uuid,
`kern.bootsessionuuid`), said only by a publisher that has told
the bus its `at_us` is CLOCK_MONOTONIC (`Publisher::stamp_monotonic_clock`).
The bus never guesses that: only the caller knows what its `at_us` is, so a
publisher that does not call it, or whose bus knows no boot id (a platform
with none, or a read that failed), says no `clock`. A build from before `clock` passes the field over as it
does any field it does not know, and reads the rest as before; a header
without it reads to a new build as one with no clock. Controls' state
publisher says it whenever Controls' stamp clock is this boot's (queue
#3997, C). The `kind` is one of two:

- `latest`: a value that replaces the one before it (where the joints are).
  The publisher sends it, then puts the same bytes in `latest`, written
  beside and renamed over, so a subscriber that starts late reads one whole
  current value at once (`Bus::latest`).
- `event`: something that happened and is over (a piece of sound, a word
  heard). Nothing is kept: whoever was not listening does not get it.

A whole message is at most 60,000 bytes; a larger one is refused to the
publisher, never cut and never sent. Sound goes as byte payloads in small
pieces (20 ms of 16 kHz mono is 640 bytes). A camera frame stays off the bus:
its topic publishes a small message naming a file the publisher keeps.

## Declaring a topic

Publishers and subscribers agree on a message type through a file. A publisher made
with a declaration (`Bus::publisher_declared`) writes it to
`<topic>/declaration` before it is returned: one line of JSON, written
beside and put in place whole.

    {"type":"pai_msgs/JointState","version":1,"kind":"latest","period_ms":50,"lifespan_ms":500}

| Field | What it says | What the bus does with it |
|---|---|---|
| `type` | The message's name: a package of topic-like tokens, `/`, a name that begins with a capital | Put in every header. A second publisher or a subscriber that names another is refused |
| `version` | Which version of the type the publisher writes | Kept and shown. Not checked: a newer version adds fields an older reader ignores |
| `kind` | `latest` or `event` | A second publisher that says the other is refused |
| `period_ms` (optional) | A message comes at least this often | A subscriber calls the topic late after twice as long with nothing |
| `lifespan_ms` (optional) | How long a message means anything | Put in every header as `expires_ms` |

- On the shared product bus (`/run/pai-bus` and `/run/lampos-bus`),
  unchanged topics keep the legacy type spelling in the declaration file
  for same-boot rollback. The reader maps that spelling to the current
  name. Renamed topics and custom bus roots use their native spelling.
- A publisher whose declaration names another type or kind than the one
  there is not made. The error names both and the file. With the same type
  and kind the file is replaced: the version, the period and the lifespan are
  the newest publisher's to say.
- A topic's first declaration is put there by a link, which fails where a
  rename would replace. Of two publishers that start at once and disagree,
  one is told.
- The declaration is the topic's, not its writer's. It stays when the
  publisher ends, until the lamp restarts (the root is in memory) or somebody
  removes the file. Changing a topic's type means removing it.
- A subscriber that names the type it expects (`Bus::subscribe_typed`) is
  refused, with nothing created, if the topic is declared as another. If the
  topic is not declared yet it is subscribed: a subscriber may start before
  its publisher. In both cases the type in each message's header is checked,
  and a message of another type is passed over and counted. A message that
  names no type is taken.
- `Bus::publisher` and `Bus::subscribe`, which say nothing about types,
  work on any topic as they did.

The types themselves are not the bus's business: it compares names. Those
of the first topics are in `pai-msgs` ([msgs.md](msgs.md)).

## What is promised, and what is not

A publisher never waits and never fails because of a subscriber. Each send is
non-blocking and ends one of three ways: taken; dropped and counted, because
that subscriber's queue is full; or refused because nobody holds the socket,
whose file is then removed. `publish` answers `{delivered, dropped, removed}`
and keeps totals, for each subscriber too. It is an error only for a message
too large or badly labelled, and once, not with every message, for a root it
cannot use or more than 64 live subscribers, with how many were found.
Past the cap a read tries at most 64 more, so a flood of live sockets costs
it a bounded number of connects. `subs/` is read at most every 200 ms
and when a subscriber is found dead (`body/gesture`'s publisher reads it with
every message, so a listener that has just subscribed gets the next one); between reads, an event with nobody
subscribed costs no system call but the publisher's own entry, once a second.
A publisher that declares its topic is the one case that fails at the start:
it has to write the declaration, so it needs a root it can use.

A subscriber is not promised delivery. It is promised order within one
publisher, none between two, and that loss shows: each message has `gap`, how
many of its publisher's were missed since the last one received, and
`publisher_restarted` when that publisher is a new instance whose count began
again. A new subscriber waits up to 200 ms to be found, and what was sent
before is not a gap. On a `latest` topic, `recv` with nothing waiting returns
the file's value if the subscriber has not had it, so the newest value
arrives though its datagram was dropped.

`Subscriber::recv_with_deadline(timeout, deadline)` adds an absolute monotonic
deadline to that socket wait. It checks between rejected datagrams and
interrupted retries, before consuming a held datagram and before latest
fallback. An elapsed deadline does no work. A datagram read at the cutoff is
held for the next call without changing counters; accounting already started
finishes normally. This bounds draining under sustained rejected traffic, not
system-call or scheduler delays. Existing `recv`, including its zero-timeout
drain, is unchanged. The [action-receipt auditor](actions-done.md) uses one
deadline for its whole observation interval.

`Subscriber::recv_queued(&mut datagrams)` reads only what is already queued on
the socket, without waiting and without a deadline: at most `datagrams`, those
passed over included, each taken off the count. It is for a bounded reader
that must not leave a newer value behind because its thread was preempted. It
does not read the topic's kept value.

A program that waits on several topics at once can `poll` their sockets: a
`Subscriber` is `AsFd`, readable when a datagram waits. One already read
ahead (to find out whether anything was waiting) is no longer in the socket,
so it asks `holds()` first, and it still calls `recv` at least every 200 ms,
since the topic's file and its publishers are looked at only there.

A subscriber also learns what no message can say:

| What | When | How it is told |
|---|---|---|
| The source has gone | No publisher has an entry refreshed within the lease, and no message has come for a lease. At once when a publisher of a quiet topic ends; a lease after subscribing to a topic nobody publishes | `Notice::SourceGone`, once |
| The source is back | After that: a publisher's entry is there, or a message came | `Notice::SourceBack`, once |
| The topic is late | It declares a period and nothing has come for more than twice as long | `Notice::Late`, once |
| It is on time again | After that: a message came | `Notice::OnTime`, once |
| A message had expired | By the clock its header calls for (below): more than 50 ms past its stamp and `expires_ms`, stamped more than 50 ms ahead by this boot's monotonic clock, or stamped by another boot's. It is not handed over | Counted: `expired()` |
| A message was of another type | The subscriber named a type and the header names another. It is not handed over | Counted: `wrong_type()` |

`recv` returns messages and nothing else, as it did. The notices come from
`Subscriber::notices()`, asked between two `recv`s, and
`Subscriber::is_late()` and `source_gone()` say how things stand now. They
are apart from `recv` so that no caller written before them changes, and
because a notice is about the topic and belongs to no message. They are
called notices because `event` is already a kind of topic. Three limits
follow from asking and not being called:

- A notice is as late as the caller's own loop: the state is judged when the
  caller asks and when a message is taken, not by a thread of the bus's.
- A subscriber that has not read for a while is not told that its topic went
  quiet. Silence is said only when nothing is waiting in the socket, and a
  silence found afterwards is measured between the times two messages were
  sent, not the times they were read.
- A publisher that is alive and silent has to say so. One that neither
  publishes nor calls `alive()` for a lease is gone to its subscribers,
  though its process runs. A publisher in another language that keeps no
  entry is there for as long as its messages are less than a lease apart.

A topic's kept value is not hidden when it has expired. `Bus::latest` and
`Subscriber::latest` return it with `expired` set: it is the last thing
known, and whether an old value is worth anything is the caller's to say.
What a passed-over message would have said of its publisher, a gap or a new
instance, is said with the next message handed over.

`Subscriber::statistics()` gives what came since the subscriber was made:

| Field | What it counts |
|---|---|
| `received` | Messages `recv` handed over |
| `datagrams` | Of `received`, those that came as datagrams, not from the topic's `latest` file: none until a publisher has found this subscriber |
| `gaps` | Messages known to have been sent and not received |
| `expired`, `wrong_type` | Messages passed over for either reason |
| `mean_interval`, `largest_interval` | The time between taking one message and the next, by the subscriber's monotonic clock. The stream's rhythm for a subscriber that reads as fast as messages come, the reader's for one that does not |
| `mean_age` | Wall clock at arrival less `at_unix_ms`: how old a message is when it gets here |

Which clock judges a message is the header's to say (`Header::expired_by`,
`Header::ahead_of`, `Header::stamp_clock`, with what the reader's clocks say
now in `Now`, from `Bus::now` or `Subscriber::now`):

| The header's `clock` | Expired when | Refused as ahead when | The silence between two |
|---|---|---|---|
| This boot's id | CLOCK_MONOTONIC now > `at_us` + `expires_ms` + 50 ms | `at_us` > CLOCK_MONOTONIC now + 50 ms (and so also passed over as expired) | The two `at_us` |
| Another boot's id | Always: a `latest` file kept in an earlier boot | Never (it has expired) | Not measured |
| None, or the reader knows no boot | Wall now > `at_unix_ms` + `expires_ms` + 50 ms, as before | `at_unix_ms` > wall now + 50 ms (said, not passed over, as before) | The two `at_unix_ms`, as before |

A time server that steps the wall clock (chrony moves lamp-06c1's by about
+20 s some 46 s into every cold boot) therefore neither ages nor freshens a
message that says this boot's clock, nor makes a silence of it: before
`clock`, a +20 s step read as a 20 s hole (`Notice::Late`, the voice's
"privacy publisher unavailable") and expired what was in flight (the
voice's "invalid Controls message discarded"), and a −20 s step kept a value
live 20 s too long. The reader's own time of reading is never taken for the
message's stamp, so a `latest` file left by a publisher that was restarted
in this same boot is as old as its `at_us` says. Two stamps of different
clocks, which a round of updates that mixes builds can send on one topic,
are not measured against each other for a silence; the subscriber's own
monotonic clock still says a silence it saw. A bus takes the kernel's boot
id and clocks unless it is given others (`Bus::boot_id`, `Bus::clocks`, for
tests and simulators that step a wall clock).

Liveness (a publisher's entry in `pubs/`) is still judged by the wall
clock, the only one two processes share through a file's time. A clock
stepped by more than the lease makes every publisher look dead until its
next refresh, at most a second later, and a topic quiet for a lease is then
reported gone and back.

### Drops are said and counted

A subscriber whose queue is full loses messages without a sound of its own,
so its publisher says it, and only with what identifies the subscriber,
never a payload:

- **A line on standard error** (the part's journal through
  `pai_ipc::log_relay`) at the subscriber's first drop, then at most one a
  minute for that subscriber by the publisher's cadence clock:

      pai-bus: drops topic=mic2/audio publisher=ears subscriber=voice.420.0 dropped=37 total=412 (dropped since this subscriber's last line; at most one line a minute)

  `subscriber` is its socket without `.sock` (name, process, count),
  `dropped` how many since that subscriber's last line, `total` how many
  since the publisher found it. Drops within the minute after a line are
  counted and said by the first publish after the minute has passed,
  whether or not that one drops. A guarded event's drops are said by the
  next `prepare_guarded_event`, never during the guarded send.
- **The totals in the publisher's entry**: at its next refresh after a drop
  (at most a second later while it publishes, or at `alive()`), the entry
  is written beside and put in place with one line `<subscriber> <total>`
  for each subscriber it has dropped for. A publisher that never drops
  keeps the empty entry it always had, touched as before. `Bus::drops`
  and `pai-bus drops` read it; a subscriber that has gone may be listed
  until its publisher next drops, and the totals go with the publisher.

Nothing about delivery changes: the same non-blocking send and the same
queues. The cost on the publish path is a comparison per message, a scan of
at most 64 counts per publish while a drop waits to be said, one formatted
line a minute per dropping subscriber, and, after a drop, the entry's
refresh writing a small file instead of touching it.

Each subscriber has its own socket queue. Once it fills, the kernel drops
the newest message for that subscriber. Other readers keep up independently.

## Writers checked

Every process in the bus's group can publish on any topic and write any
`latest` file, and a header's `source` is its publisher's own word. For a
topic whose writer matters, a subscriber names the units it takes the topic
from, and the kernel names each message's sender (#10152, the first of the
features that carry the vision sockets onto topics, F1):

    let mut grant = bus.subscribe_from("voice/camera_permit", "eyes_permit",
        "pai_msgs/CameraPermit", &[Writer::new("pai-voice.service", "root")])?;

- **Its socket passes credentials** (`SO_PASSCRED`) from before it is bound,
  so every datagram, the first included, comes with its sender's pid and uid
  (`SCM_CREDENTIALS`). A datagram queued before the option was set would come
  as pid 0 and uid 0, which name no sender and must never read as root.
  Only root may attach credentials other than its own.
- **The sender's unit** is the system service its pid's cgroup names when
  the datagram is read (`/proc/<pid>/cgroup`; only one under
  `/system.slice/` or `/pai.slice/`, so a login user's own unit of that
  name is not it). A writer is a unit and the user it runs as, both
  (`Writer::new(unit, user)`, the user's uid read from `/etc/passwd` as the
  subscriber is made, root's 0). This is `pai_bus::caller`, which moved
  here from `pai-ipc` (`pai_ipc::caller` is the same module).
- **Anyone else's datagram is passed over before it is parsed**, and
  counted (`Subscriber::refused`). The first from each sender, by unit and
  uid, up to 16 senders, is said once on standard error, a unit's name and
  numbers only:

      pai-bus: voice/camera_permit: a message from pai-skills.service as uid 990 refused: only pai-voice.service as root may write it (1 refused so far)

  A datagram longer than any message is consumed whole and counted as
  malformed. One refused shows in the next message taken as a gap, as any
  message not received does.
- **The `latest` file is never read** by such a subscriber, in `recv` or in
  `latest()`: any group member can write it, and it says nothing of who did.
  A `latest` topic's newest value comes with its publisher's next message.
- **Publishers don't change**, in any language: the kernel attaches the
  credentials whenever the receiving socket asks for them. A topic
  subscribed without a writer list (`subscribe`, `subscribe_typed`) is as it
  always was, nothing read or refused.
- **The lists are compiled in** by the subscriber (a type's
  `pai_msgs::...::WRITERS`), never read from the topic's folder, which any
  group member can write.
- **Linux only.** Elsewhere the kernel names no sender, so such a subscriber
  takes nothing. A test names each sender itself in the kernel's place
  (`Bus::subscribe_from_naming`, only with the bus's `test-seam` feature,
  which only tests turn on); a lamp's part never can.
- **What it can't stop**, as for any caller check (#10557): a child process
  in an allowed unit's cgroup, a same-user process that can trace an allowed
  one, and root. A sender that has exited before its datagram is read names
  no unit and is refused. The subscriber's unit must not set
  `ProtectProc=invisible`, or no sender is named. Any group member can still
  deny the topic to its subscriber, as on any topic: delete the subscriber's
  socket file, or bind 64 live subscribers first, the most a publisher sends
  to (`MOST_SUBSCRIBERS`; past them "the rest get nothing", said once in the
  publisher's journal, as `pai-voice: the camera's grant: …` for the
  camera's). On `voice/camera_permit` either keeps the camera shut, never
  open: a denial of service, not a grant or a read. Bounding it needs the
  publisher to know who listens, which a datagram's connect doesn't say:
  closed topics (F2, #10152's plan), whose publisher names each reader by
  the kernel before it sends, are where it closes.
- **The cost** is one small `/proc` read per datagram, on top of the
  `recvmsg`: `voice/camera_permit`'s two a second.

On ordinary topics, writer checks do not restrict readers. Any group
member may still subscribe and read the
kept file. A topic whose readers matter needs another feature (a closed
topic, F2 of #10152's plan) that this one does not provide.

| Topic | Writers taken | Subscriber |
|---|---|---|
| `voice/camera_permit` | `pai-voice.service` as root | pai-eyes (`eyes_permit`, `crates/eyes/src/permit.rs`) |
| `seen/opt_in` | `pai-seen.service` as `pai` | pai-eyes (`eyes_visits`, `crates/eyes/src/visits.rs`) |
| `consent/state` | `pai-voice.service` as root | pai-eyes (`eyes_consent`), pai-ears (`ears_consent`), pai-seen (`seen_consent`) and pai-skills (`skills_consent`), each through `pai_msgs::ConsentFollow` |
| `body/gaze_command` | pai-eyes, pai-skills (a skill's `look_at`, #10709) or pai-bridge services as `pai` | pai-body (`crates/body/src/targets.rs`) |
| `body/mood_command` | pai-voice as `root`, pai-skills or pai-bridge as `pai` | pai-body (`crates/body/src/targets.rs`) |
| `humans/hands/wanted` | `pai-control.service` as `pai` | pai-eyes (`eyes_hands`, `crates/eyes/src/hands_look.rs`): no other process can make the eyes look for hands with nobody near; a standing "wanted" is said again every 10 s, so eyes that start later learn it within that |


### Who sent a message (`Bus::subscribe_passing_callers`)

A part that judges its senders itself, and refuses nobody at the bus, makes
its subscriber with `Bus::subscribe_passing_callers(topic, name)`. Its socket
passes credentials as a writer-checked one does (from before its bind), and
`Subscriber::recv_from` gives each message with its `Caller` (pid, uid and
unit, as above): the same one way of naming a sender, with no writer list and
no refusing. A subscriber made with `subscribe` or `subscribe_typed` gets
`None`. One made with a writer list (`subscribe_from`) passes credentials too,
so its `recv_from` gives the `Caller` of each message it took (only listed
writers' messages come through, and `None` only off Linux or for a kept value).

Only Linux names a sender (`SCM_CREDENTIALS`); on any other system, the
laptop simulator's Mac included, `recv_from` gives `None` for every message,
so a part that drops what it cannot name drops all of it there. The user does
not tell parts apart on a lamp (they may share one); the unit and the pid do.

A message that comes from the topic's kept value (the `latest` file, when
nothing is queued) has no datagram, so it comes with `None`: a part that acts
on who sent a message treats `None` as nobody it knows and drops it.

## Actions

Use `pai_bus::action` for work that can outlive the first answer. One
server owns both services. For an action with stem `pai_msgs/Work`, all
declarations use version 1. Clients and servers check the action name
and type before opening either service. Use at least two path components
(such as `voice/say`) and a type directly in `pai_msgs`. Leave room for
`/cancel/request` and `CancelRequest` in the topic and type length limits.

| Suffix | Type after the stem | What travels |
| --- | --- | --- |
| `/goal` | GoalRequest, GoalReply | The work, then either accepted with a server-issued `goal_id` or refused with a reason |
| `/cancel` | CancelRequest, CancelReply | A `goal_id`, then a confirmed stop or a service error |
| `/feedback` | Feedback | Event with `goal_id` and `body` |
| `/result` | Result | One event with `goal_id`, `body` and `outcome` (`succeeded`, `cancelled` or `failed`) |
| `/status` | Status | Latest snapshot of active IDs in `goals`, empty at server start |

The client subscribes before submitting. Reuse the service call ID on a
retry. Filter events by the returned goal ID. A client can observe other
goals too. Events have the usual loss and queue limits. A late observer
can read the last snapshot, which can be stale after a crash. A new server
starts a fresh ID sequence under a new publisher boot ID.

Poll `goal_fd()` and `cancel_fd()` alongside worker completion. Pass the
original `Goal.deadline` (the service's `Request.deadline`, a local
`Instant`) to any queue. Refuse work still queued at expiry. Answer each
`recv_goal` with `accept` or `refuse` as soon as admission is decided.
If a commit began in time, keep its request until the decision is known
so a retry can recover it. The actuator owner decides
which work can run together (at most 256 active goals). Report progress
with `feedback`. Only the originating unit and UID can cancel. On
`recv_cancel`, request a stop. Call `finish` once work has actually ended.
It publishes the result, updates status and answers up to eight pending
cancel calls for that goal. A client timeout or departure cannot stop the
work. If the owner cannot confirm a stop, `refuse_cancel` answers those
calls with an error and leaves the goal active.

Use `bind_private` and `new_private` for private goal data. Only the goal
service is private. Keep cancellation, errors, progress and results safe
for public observers and recording. Use opaque references for private output.

## The tool

    pai-bus topics                                 # body/joint_states subscribers=2 latest=yes type=pai_msgs/JointState
    pai-bus services                               # declared request and reply pairs
    pai-bus actions                                # declared actions with all seven topics
    pai-bus info body/joint_states                 # declaration, publishers, subscribers, the kept value
    pai-bus hz mic2/audio --seconds 5              # rate, gaps between messages, age, what was missed
    pai-bus drops                                  # mic2/audio voice.420.0 dropped=412, for every subscriber
    pai-bus tap voice/heard --count 5              # header, then the payload if JSON, else <N bytes>
    pai-bus logs --part body --level warn           # validated operational logs, warn and above
    pai-bus keep-logs /var/lib/pai/logs          # the same, kept on disk in bounded files (logging.md)
    pai-bus latest body/joint_states               # status 1 if the topic keeps none
    pai-bus pub room/state latest '"quiet"'        # as lamp_bus_cli, at_us 0 unless --at-us
    pai-bus pub room/state latest '"quiet"' --type pai_msgs/RoomState
    pai-bus record /var/tmp/rec mic2/audio body/joint_states --seconds 60
    pai-bus replay /var/tmp/rec/body_joint_states.jsonl --speed 2

Each takes `--root PATH`; bad input prints the usage and exits 2.

`logs` follows the optional `logs` event topic. It accepts `--part`, a minimum
`--level` (default `info`), `--count` and `--seconds`; only matching validated
records count. The type, kind, encoding, source and bounded payload must agree.
Text is escaped for a terminal, and the output shows the producer's admission
attempt separately from the bus sequence and transport gap. It reads live
events, with no retained history. See [shared logging](logging.md) for the
explicitly constructed helper, overload and shutdown contracts, privacy rules,
and the remaining persistence/image work. Existing processes do not start
logging merely because this command exists.

`info` prints one fact to a line, and exits 1 for a topic nobody has
published, subscribed to or declared. Its shape, with numbers made up:

    topic body/joint_states
    declaration type=pai_msgs/JointState version=1 kind=latest period_ms=50 lifespan_ms=500
    publisher body pid=412 boot=9f3a6c1e04b7d25a alive_ms=312
    subscriber follow.420.0 listening
    latest source=body seq=412 age_ms=31 expired=no

`alive_ms` is how long ago the publisher refreshed its entry. A subscriber
whose process died is `stale`. What is missing is `declaration none`,
`publishers none`, `subscribers none` or `latest none`.

`drops [TOPIC]` prints one line for each subscriber of every topic, or of
TOPIC: `<topic> <subscriber> dropped=<n>`, the sum of what the topic's live
publishers say they dropped for it since each found it (above), `0` for a
subscriber none dropped for. It exits 1 for a TOPIC that is not on the bus.

`hz` listens for `--seconds` (5) and prints one line, and exits 1 if no
message came. The gaps are between one message's arrival and the next,
`missed` is the sum of the messages' `gap`, and a value the topic already
kept is not counted. A rate takes two messages: before that it is `-`. This
is what it printed on the Mac for five messages sent by hand a tenth of a
second apart:

    body/joint_states messages=5 seconds=1.00 rate_hz=8.69 gap_mean_ms=115.1 gap_max_ms=115.9 age_mean_ms=0.4 missed=0 expired=0

`tap` and `hz` say on standard error when the topic's source goes or it is
late. `latest` prints an expired value and says on standard error that it
has expired. `pub --type NAME` publishes as a publisher that declares the
topic: it joins a topic already declared as that type and kind without
changing what was promised of it, and exits 1 where the topic is declared
otherwise.

`record` appends to `DIR/<topic with / as _>.jsonl` until killed or
`--seconds` have passed, and stops a file at `--max-mb` (64 MiB) saying so.
A message is a line `{"header":{...},"payload_b64":"..."}`. A topic's
declaration is a line `{"topic":"...","declaration":{...}}`: the first line
if the topic was declared when the recording began, else the line before the
first message of the publisher that declared it. `record` cannot catch a
signal: SIGTERM ends it with whole lines on disk and its sockets left for the
next publish to remove. `replay` publishes the messages again as `replay`,
spaced by `at_us` over `--speed`, and declares each topic again where the
recording does: it fails at that line on a bus where the topic is declared
as something else. A recording without declarations replays as before. One
of a topic named the old way, with a `.`, is refused by the name rule.

## From another language

```python
import json, os, socket
name = f"/run/pai-bus/servos/subs/py.{os.getpid()}.0"
os.makedirs(os.path.dirname(name), mode=0o770, exist_ok=True)
sock = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
sock.bind(name + ".new")                    # a name publishers pass over
os.chmod(name + ".new", 0o660)
os.rename(name + ".new", name + ".sock")    # its own, now that it can be sent to
try:
    while True:
        head, _, payload = sock.recv(60001).partition(b"\n")
        header = json.loads(head)
        print(header["source"], header["seq"], json.loads(payload) if header["enc"] == "json" else len(payload))
finally:
    os.unlink(name + ".sock")
```

A publisher in another language sends that datagram to every `*.sock` in
`subs/`, without waiting. To be listed, and to be there while it is silent,
it keeps an empty file `pubs/<name>.<pid>.<16 hex>` and gives it a new time
every second (lines `<subscriber> <count>` in it, if it keeps any, are its
drops for `pai-bus drops`); to be held to a type it puts `type` in each
header.

## Services and actions

Your lamp is a set of programs. `pai-eyes` sees, `pai-ears` hears, `pai-voice` talks,
`pai-body` moves and `pai-tasks` runs longer jobs. Yours can join them.

Programs on the lamp share a bus. They can send news, ask a question or
start a job. Here’s how each exchange works.

```text
  TOPICS    One program shares news with anyone listening. Nobody waits.

     pai-eyes ──▶ room/presence ──┬──▶ a skill
                                   └──▶ your program

  SERVICES  One program asks and waits for one answer.

     pai-voice ──── schedule/call  "status" ──▶ pai-schedule
     pai-voice ◀─── 1 item ──────────────────── pai-schedule

  ACTIONS   Start work, follow it and get one result. You can ask it to stop.

     pai-skills ─── voice/say  "Hi there" ────▶ pai-voice
     pai-skills ◀── accepted, with a goal ID ── pai-voice
     pai-skills ◀── feedback (begun) ────────── pai-voice
     pai-skills ◀── result (spoken) ─────────── pai-voice
```

| Use | When | Does the sender wait? |
|---|---|---|
| A **topic** | Share a change or the latest state | No |
| A **service** | Ask one program for a short answer | Yes, up to a time limit |
| An **action** | Start longer work such as speaking or running a task | Only for acceptance. Progress and the result follow separately |

### How you build for it

```text
  YOUR LAPTOP                                 YOUR ROBOT
 ┌────────────────────────────┐    Wi-Fi     ┌────────────────────────────┐
 │  your program  (Python)    │              │           ┌─▶ pai-eyes    │
 │  pai           (terminal)  │◀────────────▶│  bridge ──┼─▶ pai-voice   │
 │  Mirror        (browser)   │              │           └─▶ pai-body …  │
 └────────────────────────────┘              └────────────────────────────┘
               │                                            ▲
               └─────────────── pai deploy ─────────────────┘
                     your program then runs on the robot, no laptop needed
```

The bridge gives your laptop access to the lamp's [topics and services](../../sdk/reference/).
For example, you can use the bridge's `voice/say` service to speak a line.
On the lamp, the `voice/say` action lets a permitted program follow the speech
and ask it to stop.

### Finding programs on the bus

Use `pai-bus topics` to see topics on the lamp. `pai-bus services` and
`pai-bus actions` list declared names and their types in name order.
A name in a list does not guarantee a live server.
The [bridge reference](../../sdk/reference/) describes the separate
interface available to programs on a laptop.

### Services

One server owns a name such as `schedule/call`. A second live server cannot
claim it. The service declares two event topics with matching types.
This example is a [private call](#private-calls) because reminders can
contain personal text. The declarations identify the service without
exposing the request or the reply.

| Topic | Type | Purpose |
|---|---|---|
| `schedule/call/request` | `pai_msgs/ScheduleCallRequest` | Ask the server to do one thing |
| `schedule/call/reply` | `pai_msgs/ScheduleCallReply` | Return the answer or an error |

The reply's `to` field echoes the request header's `source`, `boot` and
`seq`. Callers ignore replies addressed elsewhere. The server checks the
caller's unit and user ID against its allowed callers using credentials
from the kernel. A sender cannot grant itself access by choosing a name.

The caller sets a time limit with `expires_ms`. A missing server fails the
call immediately. A full queue allows a few retries within the limit.
The server skips expired requests and the caller stops waiting at the
deadline. A timeout alone cannot tell you whether a write took effect.
Reuse the same `call_id` on a retry so the server can return a recent
reply for that caller and ID without repeating the write.

A message must fit in 60,000 bytes. Refer to a picture or sound by its
topic and sequence number instead of copying it into the request, or send
its bytes as a private call's [attachment](#attachments).

### Following an action

For an action such as `tasks/run`, the caller first asks if the task can
start. Acceptance gives the caller a `goal_id` to follow through completion.
The program doing the work decides which goals can run together.
See [Actions](#actions) for the message types and server methods.

| Under the action name | Kind | What happens |
|---|---|---|
| `goal` | Service | Accept with a goal ID or refuse with a reason |
| `feedback` | Event | Report progress for that ID |
| `status` | Latest | List active goal IDs, including for a reader joining late |
| `cancel` | Service | The goal owner asks to stop. Confirm success only once work has stopped |
| `result` | Event | Finish an accepted goal once with `succeeded`, `cancelled` or `failed` |

If the worker cannot confirm a stop, it can refuse cancellation and keep
the goal active. A request to cancel alone does not finish a goal.

Discovery checks version 1 types in the `pai_msgs` package.
Both `goal` and `cancel` appear in the services list. The actions list
requires all seven declarations with matching types. These comprise
two request and reply pairs, two events and one kept status.

### Private calls

Use a private service when either side carries a person's words, identity
or memories. Only the server can listen for requests. It sends the reply
directly to the caller. Observers can record a content-free `<name>/done`
receipt with the caller's unit, outcome, sizes and duration.

The `voice/say` and `tasks/run` actions send the words through a private
goal service. Keep the words out of feedback, status, cancellation and
results. The `actions/call`, `schedule/call` and `eyes/who` services also
use private calls.

### Attachments

A private call can carry bytes that never go inside a message: a frame, a
face's crop, a JPEG (F3 of #10152's plan, `pai_bus::attach`). The caller's
`Client::call_attached` writes them into a new memory file
(`memfd_create`), seals it against writing, growing and shrinking, and sends
its descriptor with the request's one datagram (`SCM_RIGHTS`). The request
says the file's size (`"attached": N`). The server's
`Request::attachment(most)` reads it once into its own memory, taking only a
regular file of exactly that size, at most `most` bytes (4 MiB at most), and
on Linux only one sealed so: the sender can change nothing after the send.
`Server::reply_attached` answers the same way.

- **No path.** The file has no name in any folder. It lives while a
  descriptor to it does, so nothing is left on disk, no folder is hidden from
  other programs and nothing outlives the call.
- **Only the two ends.** A request goes only to the service's own socket,
  and a reply only to the caller's (above). A public call takes no
  attachment: `Client::call_attached` and `Server::reply_attached` refuse a
  public one (`InvalidInput`), since its request is observed and its reply
  published. A refusal carries none.
- **Never kept for a retry.** A reply with an attachment is not saved: a
  retry of the same `call_id` is told `attachment not kept`. The work is
  never done twice, and a body never comes without its bytes.
- **Who answers.** `Client::new_private_from(…, servers)` takes replies
  only from the units it names, as the kernel names each reply's sender
  ([writers checked](#writers-checked)): anyone else's is passed over before
  it is parsed, counted (`Client::refused`) and said once. Linux only.
- **Who is sent to.** The same caller sends only to a `service.sock` one of
  `servers`' users owns (its `st_uid`, checked on the socket it connected).
  The bus root is the bus group's to write, so another program of the group
  could make a call's request folder on a fresh bus and bind first; such a
  squatter is sent nothing, attachments least of all, and the call is
  `PermissionDenied`. A private socket's folder was already its owner's
  alone (`check_service`); this also names whose it must be.
- **A late reply is passed over.** A caller that stopped waiting at its
  deadline finds the late reply in its queue at its next call, sees it is
  addressed to the call before, and closes its file unread.
- **The copies are a socket's.** One write in and one read out each way, as
  a stream's write and read were. Off Linux an unlinked temporary file
  stands in, with no seals (development only).

Measured with `cargo test -p pai-bus --release --lib -- --ignored
a_looks_round_trip --nocapture` (2,000 asks of 245,760 bytes, each answered
at once with 53,760; 16 Dec, #11188). The two runs' output is in
[verification/bus-attach-bench-20261216](verification/bus-attach-bench-20261216/README.md):
`bench-bus-linux.txt` for the Linux column, `bench-bus-mac.txt` for the Mac's.

| | Linux (x86, a shared build box) | Mac (M-series, development) |
|---|---|---|
| a stream per ask, as faces.sock | p50 0.164 ms, p95 0.238 ms | p50 0.376 ms, p95 2.054 ms |
| a private call, both attached | p50 0.428 ms, p95 0.592 ms | p50 7.025 ms, p95 27.4 ms |
| the call alone, nothing attached | p50 0.106 ms, p95 0.119 ms | p50 0.196 ms, p95 0.284 ms |
| the two files alone, made, sealed, read | p50 0.160 ms, p95 0.180 ms | p50 3.705 ms, p95 10.2 ms |

On Linux a look's transport costs about a quarter of a millisecond more than
a stream: 0.264 ms at p50 (0.428 − 0.164) and 0.354 ms at p95. The two memory
files, timed alone, are 0.160 ms of that at p50 (0.180 ms at p95); the rest
was not timed apart. The call with nothing attached takes 0.106 ms at p50. A
Mac number says nothing about a lamp: its temporary files and its descriptor
passing are far slower than a memory file.

### Moving from sockets

Programs add bus endpoints alongside existing sockets. Each caller moves
after checks in the virtual lamp and on a lamp. The socket can go when
its last caller has moved. Secrets, locks and leases that carry no data,
camera device access and read-only settings stay off the bus.

## Bus design decisions

The last column distinguishes working features from plans.

| Design goal | How the bus meets it | In the crate |
|---|---|---|
| Names are `/`-separated lower-case tokens with underscores, grouped by the part the data comes from and named for the data, never for who uses it | Examples include `mic2/audio`, `camera/image`, `body/joint_states`. The `.` separator and `-` in a token are refused, in a publisher's or subscriber's name too | Yes |
| Check that both programs expect the same message type | Each topic carries a declaration written by its publisher (type name, kind, how often, how long a value lasts). A subscriber names the type it expects and is refused another. The types are Rust structures in one shared crate, sent as JSON | Yes. The bus compares names and does not check a payload against its type. The types of the first topics are in `pai-msgs` ([msgs.md](msgs.md)), and the parts publish with them: the voice's `voice/*` below, the body's, the ears', Controls' and the others' |
| Keep messages flowing if another program stops | The filesystem is the registry and each message goes straight to each subscriber's socket | Yes |
| A bounded queue per subscriber, so that one slow subscriber cannot hold the publisher or the others | A full queue drops the newest message for that reader and counts the drop | Yes |
| New subscribers need the current state | The `latest` kind: the newest value is kept and read by a late joiner. It also outlives its publisher | Yes |
| Liveliness and deadline: a publisher must show it is alive, a topic may promise a period, and missing either raises an event | Each publisher keeps a small entry it refreshes; the subscriber's library reports "the source has gone" and "this is late". This is how a part says whether it is ready | Yes: `pubs/`, a lease of 3 s, `Notice`. A subscriber is told when it asks, not called. The publishers call `alive()` between messages: the voice (`bus_out.rs`), the body, the ears, Controls, Expression, the eyes and the others |
| Limit the lifetime of a message | The header says how long the value lasts. `recv` skips expired messages and counts them. A kept value is returned marked `expired` | Yes |
| The graph: any tool can list topics, their types, who publishes and who subscribes | `pai-bus info TOPIC` and `pai-bus hz TOPIC` beside the tools there are | Yes, and `topics` shows each type. The same from a program: `Bus::declaration`, `publishers`, `subscribers`. Nothing says when the graph changes: a tool asks again |
| Topics, services and actions | A topic shares news. [Services and actions](#services-and-actions) use request and reply pairs. Actions add feedback, a result and a snapshot of active goals. | All three are in the bus library. Existing sockets remain while callers move. |
| Recordings store each message's type and when it was sent and received | `record` and `replay` exist; the type name is to be stored with each topic | Yes: a recording holds each topic's declaration and each message's type and send time, and `replay` declares the topic again. The time a message was received is not stored |
| Track who is here with permanent person IDs, temporary face and voice IDs and five levels of engagement | The eyes and voice could share what they know about people (`humans/...`). Engagement is what "is this said to me?" needs ([attention.md](attention.md)) | No |
| Several requesters, one actuator: priorities and time limits at the actuator's owner | For the ring, the servos and the speaker: the owner arbitrates, and a request that is not renewed lapses | The ring's light, with `PAI_LIGHT_REQUESTS=on` (#940); not the servos or the speaker yet |

The bus runs on one machine with one clock. Topic names and delivery
settings are fixed. Programs use the shared message types directly.
File ownership and permissions control access to the bus. A subscriber
can also [check who wrote a topic](#writers-checked) by accepting messages
only from the units and user IDs it names. Services check the caller.

### The first topics

Named by the rule above. Rates are those the parts already run at. The type
of each, and its kind and period as a declaration, are in
[msgs.md](msgs.md): a stream is declared as `event`, a latched topic as
`latest`.

| Topic | What it carries | Kind | Published by | How often |
|---|---|---|---|---|
| `mic1/audio`, `mic2/audio` | Sound, 20 ms at a time (16 kHz, one channel), as `json+pcm`: what the voice hears after its echo canceller | stream | The voice, only with `PAI_BUS=on` and `PAI_BUS_AUDIO=on` (`bus_out.rs`, `MicOut`); the capture worker itself never touches the bus | 50 a second |
| `camera/image` | Where the newest picture is, and when it was taken. The picture itself stays in a file. Read by the voice for take a look's picture (#10152, always since #10242; subscriber `voice_look`, only while a look waits, which the eyes take as a look pending; [second-voice.md](second-voice.md)) and by pai-seen, and by pai-control's fast camera stream (subscriber `control`, only while a computer's stream runs, #10547), and by pai-bridge's `camera/jpeg` (its kept message, `Bus::latest`, at each look while a kit client subscribes, the kit is on, the lamp is not private and the ring shows its mark: the PM's c7719145864 ruling 2; [developer-kit-product.md](developer-kit-product.md)) | latched | Eyes | Every frame the camera makes, 25 a second (its one rate since #10314) |
| `body/joint_states` | Position, speed and load of each joint | latched | Body | 10 to 20 a second |
| `humans/faces/tracked` | The faces in view: a passing id, where, and whether it is turned to the lamp | latched | Eyes | With each look |
| `humans/hands/tracked` | A hand in view: where, how wide, open or not, and how sure; never the picture | stream | Eyes, only while a hand is wanted, from their hands on the NPU (eyes.md, "Gestures") | One a look while a hand is wanted and seen |
| `humans/gestures` | A gesture seen: a raised hand of a person near the lamp (a thumbs-up, a point and a wave to come), where, how large and how sure; never the picture or who | stream | Eyes, from their hands on the NPU, only while a near face is seen (eyes.md, "Gestures") | One when a gesture is first held long enough |
| `humans/bodies/tracked` | The body in view: one person's 17 points (COCO's order) as shares of the whole frame, each with its score, the person's score, the frame's capture stamp and the model's id; never the picture ([eyes.md](eyes.md), "The body in view") | latched | Eyes: MoveNet on the NPU (pai-npu's `pose` on the faces socket) on each look's own picture, only while `room/presence` says someone (which a sure body holds) | With each look (2 to 4 a second, at most 10) while someone is at the lamp; nothing otherwise |
| `humans/hands/wanted` | Whether anyone wants a hand looked for. Read by the eyes from pai-control's service as `pai` alone ("Writers checked") | latched | pai-control | When a computer's look at a hand starts or ends, and every 10 s while one stands |
| `humans/familiar` | How familiar the remembered person at the lamp is, as a level, with no name | latched | Eyes, while `seen/opt_in` says yes (#1670) | At each recognition, every 2 s; `null` once, at once, when visits stop |
| `seen/opt_in` | Whether the owner's opt-in to seen activity stands as `pai-seen` holds it, yes or no, with no name or time (`SeenOptIn`, [msgs.md](msgs.md)). Read by the eyes, which count visits only while it says yes, from `pai-seen`'s service as `pai` alone ("Writers checked"; until #10152's topic rule, a file `pai-seen` kept for the eyes' unit) | latched | `pai-seen` ([seen.md](seen.md#the-opt-in-on-the-bus)) | Once a second and at once on a change, each good for 3 s; no once as it stops |
| `humans/seems` | How the near face seems, as a kind and a confidence, for measuring; Mood reads its kind (#1671, mood.md) | latched | Eyes, with `--seems` or `--seems-blendshapes` (#1671) | At most every 2 s while a face is near |
| `humans/doing_now` | What the person at the desk is doing now, as the lamp's own eyes read it: `working`, `reading`, `eating`, `drinking`, `on_a_call`, `resting` or `none`, and a confidence; stays on the lamp, and nothing reads it yet (#10529, eyes.md) | latched | Eyes, with `PAI_EYES_NPU`'s `,activity` and the seen-activity yes (#10529) | Every 5 s while a face is in view |
| `humans/doing` | What the person at the desk was last seen doing this sitting: seconds since a drink, eating or a stretch was seen (with `PAI_SEEN_BREAK_IS_STANDING=on`, the break since their return from a stand-up, not a stretch; from the desk arrival when none was, so always said), the last seen and how sure (#6543) | latched | `pai-seen` ([seen.md](seen.md), #6543 phase 2) | Every 30 s while a sitting lasts, and at once after a burst that saw something; each good for 90 s; begun again on `room/stood_up` |
| `humans/doing_seen` | One activity newly seen, drinking, eating or a break, and how sure (#6543) | event | `pai-seen` ([seen.md](seen.md), #6543 phase 2) | Once for each kind newly seen, not seen in the burst before |
| `humans/posture` | How the person at the desk has sat over the current window: its length, the share of samples read as bad, and the region most often bad (#6543) | latched | `pai-seen` ([seen.md](seen.md#phase-3-posture), #6543 phase 3; off unless `PAI_SEEN_POSTURE=on`) | Every 30 s while someone sits; each good for 90 s |
| `voice/heard`, `voice/said` | What was heard and what was said, as text | stream | Voice | With each thing said |
| `voice/state` | Resting, listening, thinking or speaking; with `PAI_SIMPLE_CALL=on`, a person's line is said resting until a call may make it the lamp's (#8875, second-voice.md) | latched | Voice | When it changes, and once a second |
| `voice/turn` | A turn's verdict: its request, and whether it was `answered` or its answer `held_back` as not said to the lamp, as the voice's journal says it (#1155, [policy.md](policy.md#the-quiet-counts-talk-to-the-lamp-1155)) | stream | Voice, on the bus as `room/state` is | Once for each turn the rule judged, as its answer is let out or held back; again, `held_back`, when the model declines the line (`not_for_me`) |
| `voice/decision` | What the lamp decided on a turn (#7267, `VoiceDecision`): `answered` with the functions it called (names only, at most 8, each at most 40 bytes); `handed` with the task's number, the engine it goes to (always named, 1..32 lowercase letters, digits or `_`), and its stage (`prepared`, `started`, `declined`); `held_back`; or `error` with a short code name. With `first_reply_ms` (words heard to first answer audio) and `host_request` (the earlier request it steers or joins) when known; a request may have several, the latest per request wins. Names and numbers only, never words | stream | The second voice, on the bus as `voice/turn` is | `answered` once a turn its model finished (or declined after a tool ran), with that turn's tools; `held_back` as `voice/turn` says it; `handed` once at each step of a hand-over: prepared, started (the yes taken in code, or the model's confirm), declined (the person's no, or a corrected ask replacing it); a turn that handed work over then ends as that hand-over with its tools and time added, never `answered`, so the latest per request still shows it |
| `voice/exchange` | A turn's exchange with the second voice's model (#9211, `VoiceExchange`): its request, each tool it called in the order called (names only on the bus, at most 16), and its stages' times as the session's `answer_stages` has them (`words_ms`, `cue_ms`, `chat_first_ms`, `first_answer_audio_ms`). Never words on the bus: the line sent, the reply and each call's arguments and result (each at most 2,048 bytes, cut on a whole character, saying so) go only to pai-peek's words socket, `/run/pai-peek/words.sock`, while it is in monitor mode (`peek/monitor`, read before each hand-over), to a listener the kernel names `pai-peek.service` as `pai` (`SO_PEERCRED` and its cgroup, as the eyes' frames go to pai-control alone, `pai_ipc::monitor`), and only for a turn the lamp answered. The Gemini Live route has none: its words heard and said are `voice/heard` and `voice/said` | stream | The second voice, with the bus on | Once a turn the lamp answered or that failed on its way, as it ends; none for a line held back or declined |
| `voice/tone` | How a line sounded against the person's own way of speaking: its request, its arousal (calm -1 to lively +1, from its prosody), how sure, and its valence (down -1 to glad +1, from its words, when a word says it). Numbers only | stream | Legacy topic, no current publisher | No scheduled events |
| `memory/forgot` | Memory has forgotten everything under a person, asked by the app or by voice: their id only, or none for every person ([memory.md](memory.md#forgets-told-on-the-bus-memoryforgot)) | event | Memory, with `--bus-root` | Once a forget |
| `voice/link` | Whether the provider can be reached | latched | Voice, with `PAI_BUS=on` (#830): unavailable once down for 5 s, reason `transport` | Once a second |
| `robot/online` | Whether the lamp can reach the internet, worked out from the parts' links | latched | Health, with `--online on` (#830) | Once a second |
| `room/state` | Quiet or busy | latched | Voice, later the situation | When it changes, and once a second |
| `room/presence` | Whether anyone is at the lamp: someone (a face or a voice within 20 s) and someone now (within 5 s), or nobody for how long; a face counts when the detector is sure of it (0.70) or it is near (0.10 of the picture tall), a sure body in view holds someone a face or voice showed, and a room the body runs see empty ends `someone` 3.5 s after a face that left with no body seen after it, 5 s after a body seen after the face or a voice, and only at 20 s after a body that held someone alone or in a dark picture (#1677, [presence.md](presence.md)) | latched | Eyes, with `PAI_PRESENCE=on` | Once a second while they look, and at once when someone comes or goes, or is no longer seen now or seen now again; each good for 3 s |
| `room/activity` | What the face at the desk shows: at the desk, leaning in, head down, or away, with how long and the sitting's length (#1678, [eyes.md](eyes.md)) | latched | Eyes, with `PAI_ACTIVITY=on` | Once a second while they look, and on a change; each good for 3 s |
| `room/stood_up` | Someone at the desk stood up and left, and the sitting's length (#1678) | event | Eyes, with `PAI_ACTIVITY=on` | Once each time |
| `eyes/camera_closed` | The camera is shut for a close the voice asked a receipt for, and whether the device's last stop released it (#1802, [onboarding.md](onboarding.md)) | latched | Eyes | Once per asked close, after the stop |
| `eyes/light` | How light the camera's picture is: the mean luma of the picture each look is made from, one number, never the picture ([eyes.md](eyes.md), "A dark picture") | latched | Eyes, with `PAI_BUS=on` | At the first look after the camera opens, then once a second and at once on a change of a fifth or more; nothing while it is shut |
| `voice/camera_permit` | Whether the camera may be open: the voice's yes or no, with a close's token when a no asks the eyes for a receipt (`CameraPermit`, [msgs.md](msgs.md)). Read by the eyes from the voice's service as root alone ("Writers checked"; until #10152 the eyes' `permit.sock`) | latched | Voice, while it is given eyes (`PAI_EYES_PERMIT_SOCKET`; `body_link.rs`, `EyesLink`) | Twice a second while the microphone is permitted; a no once, at once |
| `consent/state` | The lamp's yeses (face expressions, room sounds, seen activity), each as `pai_msgs::consent::allowed` reads its file in the consent folder, with a kept no, who kept it, when, and whether there is a file (`ConsentState`, [msgs.md](msgs.md)). Read from the voice's service as root alone ("Writers checked"), never from the folder or the kept file; none, run out or unreadable is no ([onboarding.md](onboarding.md), "The yeses on the bus") | latched | Voice, with `PAI_BUS=on` (`consent_out.rs`), its own writes and root's helper's seen by a watch on the folder | At once on a change (three times, 10 ms apart) and once a second; each good for 3 s |
| `voice/privacy` | Whether the microphones may capture now: a lease from the voice's privacy worker with its controller, microphone generation, whether the switch is closed (or unknown), and when it expires, at most 50 ms on (`MicrophonePrivacy`, [msgs.md](msgs.md)). Read by `pai-ears`, which captures only under a fresh lease, and by Expression, `pai-skills`, the add-ons and `pai-cloud`; and by pai-bridge (its kept lease at each look of `camera/jpeg`: private, or said 1 s ago or more, and the camera is not read) | latched | Voice, only with `PAI_PRIVACY_CONTROLS=on` or `no-slide` (`on` in the product; `privacy_bus.rs`) | On each change, and again once 10 ms have passed: about 56 a second through a turn on lamp-52e6 (stable 8670, 30 Oct), the busiest topic after the sound |
| `account/state` | Whether this lamp's login is no longer accepted, and for how long (`AccountState`, [msgs.md](msgs.md)) | latched | `pai-cloud`, with `PAI_SERVICES=on` | When it changes, and every 5 s |
| `character/energy` | How lively the lamp moves, 1 to 5, kept with the character words (`Energy`, [msgs.md](msgs.md), #6893) | latched | `pai-cloud`, always (inert data) | On a change (file read every 0.5 s, #7438), else every 5 s |
| `light/command`, `light/state` | The light asked for, and the light shown | latched | The executive and `pai-cloud` (the app's Light row); the ring's owner | When it changes, and once a second |
| `light/test`, `light/drawn` | A self-test's colour, shown for 2 s at most; the light the ring actually drew | latched | The self-test; the ring's owner | Asked once a colour; drawn when it changes, and once a second |
| `light/request` | A light asked for that lapses, with its asker, priority and time, how it moves (`pattern`: breathe, candle or one pulse, #940), and how slowly it is faded into (`fade_ms`, #1677) | event | Skills and other parts (`pai-cloud`'s preview, [cloud.md](cloud.md)) | Asked, and asked again to keep it, at most 30 s ahead |
| `light/reached` | A requested light the ring has shown at rest for 350 ms, with its asker (#1146) | event | The ring's owner, with `PAI_LIGHT_REQUESTS=on` | When a request's light has been shown 350 ms, and again after each renewal while it is; never inside a turn |
| `light/mark` | A computer seeing or hearing through the lamp: its asker, `camera` or `microphone`, and a `blink` for a snapshot ([control.md](control.md), "The camera"); `pai-seen`'s camera blink before each frame ([seen.md](seen.md)); and pai-bridge's camera mark while a kit client reads `camera/jpeg` (asker `bridge:camera`, [developer-kit-product.md](developer-kit-product.md)) | event | `pai-control`; `pai-seen`; `pai-bridge` (source `bridge`) | Each second while a stream runs, at most 3 s ahead; once for a snapshot; `pai-seen`, once for each frame it would send, 1 s ahead, and again each second while not drawn; `pai-bridge`, each second, 2 s ahead, while `camera/jpeg` has a client, the kit is on and the lamp is not private |
| `light/mark_drawn` | The ring drew an asker's mark: its `source` and when, on the boot's clock | event | the voice's ring worker | At most every 250 ms each, only after a frame with the mark is shown |
| `light/outranked` | A request the ring holds but doesn't show: its asker, and `by`, the asker shown over it or `person` (#940) | event | The ring's owner, with `PAI_LIGHT_REQUESTS=on` | When it is taken hidden, loses its place, or what is over it changes, and again after each renewal while it stays hidden |
| `diagnostics` | Each part's health: ok, warning, error or stale | stream | Every part | Once a second |
| `policy/decisions` | What the policy decided, with the probability and each judgement behind it, and whether it is only watching ([policy.md](policy.md)) | stream | The policy | With each thing heard |

## On the lamp

Programs use `/run/pai-bus`. The product's [tmpfiles rules](../deploy/product/pai.conf)
link it to `/run/lampos-bus`, the real directory the updater still uses.
Its owner and group are `root:pai` and its mode is 2770. The set-group-ID
bit makes new entries inherit the group. Use `pai-bus` to inspect topics.
A unit with `ProtectSystem=strict` needs `ReadWritePaths=/run/pai-bus`
to publish or subscribe.

The first time two users used one root, it failed: a topic made by root
could not be entered by the other user, and a kept value written by root
could not be read. A new directory's mode was set outright, which took
the bit off. A directory now keeps its parent's bit. After that, on the
lamp: an event in each direction between the two users, a kept value
written by each and read by the other, one message of 58,955 bytes, and
`hz` over twenty messages a tenth of a second apart (gaps of 103.6 ms on
average and 105.1 at most, 0.2 ms old on arrival, none missed).

The voice publishes `voice/state`, `voice/heard` and `voice/said` when
its unit has `PAI_BUS=on` (`crates/voice/src/bus_out.rs`), each declared
with its type from `pai-msgs`. The state comes when it changes and once a
second (on the lamp: one a second, gaps of 1,000.9 ms on average, 0.2 ms
old on arrival); `voice/said` carries the lamp's words a sentence at a time, with the
number of the request it answered; `voice/heard` carries what was heard, on
the second route one whole, finished message per line, with the number of
the turn whose input began last before it, and between things
said the voice says once a second that it is alive on them. Before it did,
their subscribers were told "no publisher is alive" before and after
every sentence.

The state is said from the voice's start, in every state (#9961). From
the start until a run says it, a thread of its own says `resting` once a
second (`StartingState`): a start can take tens of seconds before any run
publishes (lamp-dbda on 22140: 35 s, and Expression and Health heard
only the old OS's state). A wait with the microphones closed, by the
person's mute, the privacy switch or the restart guard, says `resting`
with each of its health reports (`WaitHealth`). A failed publish on any
voice topic is said once in the journal, and once more when that topic
is published again (`bus_out::loud`).

The four Voice bus fixtures for state cadence, heard/said routing, function
call filtering and room cadence subscribe before their first publication.
Subscription has bound and named the socket when it returns; first delivery
scans synchronously, so these fixtures need no startup delay for the 200 ms
rescan interval. Their original timestamps, exact event assertions, 30/100 ms
drains and 500 ms receive bound remain. The separate silence/lease scenario
still uses its real waits.

The eyes publish `humans/faces/tracked` the same way
(`crates/eyes/src/bus_out.rs`): with each look while the camera is open,
the faces in view, each with a passing id, its box as fractions of the
picture, how sure the detector was, and, for a face large enough to
measure, how far it is turned and whether that counts as turned to the
lamp. A list lasts two seconds. On the lamp, at night with nobody in the
office: an empty list 1.66 times a second. No list with a face in it has
been published yet, and the judgement of "turned to the lamp" uses V1's
numbers, which have not been checked on this lamp.

Since 2026-10-14 the lamp's other topics, each described with the part
that owns it:

| Topic | Published by | Read by |
|---|---|---|
| `room/state` | the voice's provider worker, on each change and once a second | the policy, and Expression |
| `consent/state` | the voice (`pai-voice serve`, `consent_out.rs`), at each change to the consent folder and once a second ([onboarding.md](onboarding.md), "The yeses on the bus") | pai-eyes (the seems read), pai-ears (room sounds' classes, no-slide lamps), pai-seen (the opt-in) and pai-skills (where a face looks, the desk cover), from the voice's service alone |
| `room/presence` | the eyes, with `PAI_PRESENCE=on`, from their looks, `voice/heard` and `humans/bodies/tracked` ([presence.md](presence.md)) | through `pai_msgs::HeldPresence` (20 s): `pai-skills` (Light out when you leave, Who was here's record #1685, made skills, Keep watch), `pai-seen`, `pai-world`; as said: `pai-body`'s fold, peek (Messages, #1673, reads none) |
| `humans/bodies/tracked` | the eyes, MoveNet on the NPU (pai-npu's `pose` on their faces socket) on each look's own picture, at most one each 100 ms, while `room/presence` says someone, which a sure body holds ([eyes.md](eyes.md), "The body in view") | the eyes' presence, read back off the bus as `eyes_presence`: a sure body holds `room/presence`'s someone for a person whose face is out of view, and runs that find nobody end its pause ([presence.md](presence.md)); the eyes' gestures (a wave, a raised hand, as they are built); a skill naming it in `[permissions] topics`, the private `body_pose` use (cloud.md) |
| `room/activity`, `room/stood_up` | the eyes, with `PAI_ACTIVITY=on`, from their looks ([eyes.md](eyes.md)) | `pai-skills` (Stretch break waits for a look up); "watches you leave" (#1669); with `PAI_DESK_TIME=on`, the wellbeing notes' `{sitting}` and the voice's `desk_time`, the current sitting only, told only when asked (#7694, second-voice.md) |
| `humans/doing`, `humans/doing_seen`, `humans/posture` | `pai-seen` (`lamp_seen`), from pictures sent to be labelled (#6543); declared in `pai_msgs::doing_topics()`; `humans/doing` and `humans/doing_seen` published by `pai-seen` from phase 2, `humans/posture` by nobody yet | memory, the policy and skills, each as it is built (#6543); a skill names them in `[permissions] topics`, the `seen` use ([cloud.md](cloud.md)) |
| `humans/doing_more` | `pai-seen` (`lamp_seen`), only with `PAI_SEEN_MORE_DOINGS=on`: tiredness, desk work as a coarse kind and celebrating, timed from the same bursts (#6543); declared in `pai_msgs::doing_topics()` | nobody yet; a skill names it in `[permissions] topics`, the `seen_more` use, apart from `seen` ([cloud.md](cloud.md)) |
| `voice/timing`, `voice/activity`, `voice/playout` | the voice, with `PAI_EXPRESSION_OUT=on` ([expression.md](expression.md), "What the voice says, as built") | Expression |
| `expression/rest_request` | `pai-skills`, with an enabled routine | Expression |
| `expression/rest_state` | `pai-expression` | Skills' routine manager |
| `expression/sleep_claim` | `pai-skills`, with the `night-sleep` folder, every 60 s | Expression: fresh under 180 s, the night is the skill's (#940) |
| `output/caps` | `pai-actions`, with `PAI_OUTPUT_CAPS=on` | Voice's ring worker, with `PAI_OUTPUT_CAPS=on` |
| `policy/decisions` | the policy ([policy.md](policy.md)) | the voice (the second route's policy and its holds, task news), `pai-skills`, the add-ons |
| `body/joint_states` | the body ([body.md](body.md), "On the bus") | Expression, the eyes, `pai-peek`; recorded to measure how the lamp moves |
| `light/command` | the actions program ([actions.md](actions.md)); `pai-cloud`, the app's Light row ([cloud.md](cloud.md)) | the voice's ring worker; `pai-peek`'s timeline, a change only ([peek.md](peek.md)) |
| `light/state` | the voice's ring worker ([ring-choreography.md](ring-choreography.md), "The lamp's own light") | the actions program; `pai-cloud`; `pai-peek`'s overview |
| `name/heard`, `name/rising` | `pai-name` (the lamp's name heard in `mic*/audio`: its final word, and the first sign while it is still being said, #782) | the voice (`name/rising` for the call's wait, `name/heard` in `body_ask.rs`), the body, Expression, `pai-mood`, the policy, `pai-control`, and skills whose `skill.toml` names it (`night-sleep`) |
| `name/step` | `pai-name`, only with `--steps SCORE` ([name.md](name.md)): each step's score at that bar or over, about every 80 ms while the score is up. The product's `pai-name.service` does not pass it | the voice's second route, only with `PAI_NAME_WORDS=on` (the words rule, [second-voice.md](second-voice.md)) |
| `name/quiet` | the voice's coordinator, only with `PAI_NAME_WORDS=on` and `PAI_NAME_QUIET=on`: a hearing of the name in no line that the quiet path rules a call ([second-voice.md](second-voice.md), "The quiet path"), a `NameHeard` with its top score. Never declared with the switch unset | the voice's second route, with the same two switches: the next line with words is that call's question |
| `stop/heard` | Reserved. The name listener no longer publishes this topic. | No product input |
| `voice/remarked` | Voice can publish a request number for a held remark. | No expression response |
| `voice/line` | the voice, one for each line the lamp says: a reply once it has played out (`cut` when it was talked over or stopped: the words are then what the model wrote, not all of what was said; `scope: owner` when the owner was alone in view throughout, `voice/src/said_scope.rs`), a computer's or a skill's word-for-word `say` or a cached phrase, as it begins to play; recordings and failure notices are not on it yet | pai-control, for `lamp.said` to a computer holding `speech` |
| `light/test` | the self-test (#812) | the voice's ring worker |
| `light/drawn` | the voice's ring worker, from its own write receipts ([ring-choreography.md](ring-choreography.md), "The lamp's own light") | the self-test |
| `light/request` | `pai-skills`, a skill's light, with `PAI_LIGHT_REQUESTS=on` ([skills.md](skills.md)); `pai-cloud`, the app's preview ([cloud.md](cloud.md)) | the voice's ring worker, with `PAI_LIGHT_REQUESTS=on` |
| `light/reached` | the voice's ring worker, with `PAI_LIGHT_REQUESTS=on` ([ring-choreography.md](ring-choreography.md), "The lamp's own light") | nothing yet; `pai-skills`, to wait for a skill's light before its look (#1146) |
| `light/mark` | `pai-control`, while a computer streams the camera or the microphone, and once for each snapshot ([control.md](control.md), "The camera", "The microphone"); `pai-seen`, a camera blink before each frame it would send ([seen.md](seen.md)); `pai-bridge`, while a kit client reads `camera/jpeg` (`bridge:camera`, [developer-kit-product.md](developer-kit-product.md)) | the voice's ring worker, whenever it has the bus: one small steady red dot over every face, a turn's included |
| `light/mark_drawn` | the voice's ring worker, after each frame it shows with the mark | `pai-control`: a camera frame or a microphone block goes only within 1 s of one for its computer, so an undrawn mark stops the pictures and the sound; `pai-seen`: no frame is asked for or passed unless the ring drew its mark after its ask and within 1 s ([seen.md](seen.md)); `pai-bridge`: a `camera/jpeg` frame is read and sent only within 1 s of one for `bridge:camera`, at or after its first ask ([developer-kit-product.md](developer-kit-product.md)) |
| `light/outranked` | the voice's ring worker, with `PAI_LIGHT_REQUESTS=on` ([ring-choreography.md](ring-choreography.md), "The lamp's own light") | `pai-skills`, a run's own subscription: the run says what was over its light in its journal and at its give-back ([skills.md](skills.md)) |
| `eyes/light` | the eyes, with `PAI_BUS=on` ([eyes.md](eyes.md), "A dark picture") | nothing yet: the room's light for the body or a skill to read |
| `diagnostics` | every part that says how it is: the voice, the eyes, the body, the policy, and the board through the health program | the health program |
| `robot/health`, `board/state` | the health program ([health.md](health.md)) | `pai-health`, the command; `pai-skills` (Not feeling well reads `robot/health`'s `level` and `quiet_ms`, [skills.md](skills.md)) |

The policy also reads `voice/heard`, `voice/said`, `voice/state` and
`humans/faces/tracked`.

The voice says how it is about once a second under the name `voice`: well
while it can reach the speech service or has lost it for under five
seconds (it loses it for a second or two at every start and every
renewal of its session), and otherwise `it cannot reach the speech
service, and keeps trying`, with for how long.

## Optional Expression topics (Third, 2026-10-14)

The new `pai-expression` process subscribes to existing context and new
`voice/timing`, `voice/activity` and `voice/playout` messages. It publishes `expression/state` and
its `diagnostics`, and only with `--enable` may publish leased
`expression/body` and `expression/light` requests. It does not publish on
the existing Actions-owned `light/command`. Their types, periods and
lifespans are in [msgs.md](msgs.md), with the contract in
[expression.md](expression.md). The voice publishes its three since
2026-10-14 when switched on. First has added Body's optional consumer;
the light and the resumable Voice contract still need First's integration.

The task 18 catalogue option `resumable_voice: true` selects the additive
`voice/progress` latest topic and `voice/sound` event topic in place of the
original timing/playout pair. The process subscribes to only its selected
pair; replay recognizes both but rejects a protocol mismatch. Progress carries
the complete state/readiness heartbeat, a positive audio generation and a
held flag. Sound carries that generation on each committed interval. A hold
discards earlier queued sound; a later resume cannot revive the old generation.
This is an optional producer/consumer contract, not a changed lamp publisher.
The existing bus transport and its per-topic ordering are unchanged.

The new payload timestamps explicitly use the shared host monotonic clock
and boot identity. This does not change the meaning of existing bus header
`at_us`: it remains a publisher-private timestamp unless the header also
says `clock`, which only a publisher that called `stamp_monotonic_clock`
does (Controls' state, queue #3997, C), and then it is this boot's
CLOCK_MONOTONIC. Expression's replay
importer warns when it estimates a shared timeline from legacy wall stamps.

`expression_topics()` also declares `expression/rest_request` (event,
one-second period, 500 ms lifespan) and `expression/rest_state` (latest,
200 ms period, 500 ms lifespan), and `expression/sleep_claim` (latest,
60 s period, 180 s lifespan, #940). Skills' request is a clock/session/episode
bound rest, wake or cancel intent with at most a three-second lease.
Expression publishes the correlated planning receipt; completed does not
prove that an actuator moved. The feature switches default off. Both
messages accept additive fields, including nested requests and stamps, but
refuse unknown operation or phase values. The owners still enforce freshness,
privacy and cancellation; declaring a topic grants no actuator authority.

## Optional output restrictions

`output_caps_topics()` declares `output/caps`, an Actions-owned latest
`OutputCaps` snapshot every second with a three-second admission lifespan.
It contains a persisted revision and up to eight source-owned light/volume
ceilings. With `PAI_OUTPUT_CAPS=on`, Actions publishes the full set, including
an empty set after release, and Voice's ring worker consumes it for ordinary
light output. Actions applies the volume ceiling itself. A lost heartbeat
does not release an admitted restriction; unknown wall time retains it.
Ceilings combine by minimum and do not grant output authority. Snapshot and
nested entry fields are additive; the separate private Actions socket
commands stay strict. See [msgs.md](msgs.md#optional-output-restrictions)
and [Bedtime and Morning](bedtime-morning.md) for the validation and clock
boundaries. These declarations are recognized by `declaration_of()` and
leave the original seventeen topics unchanged.

## Optional Controls topics (Third, 2026-10-14)

The additive [Controls](controls.md) contract names two topics, separate from
the original catalogue and from Voice's physical privacy worker:

| Topic | Kind | Published by | Intended readers |
|---|---|---|---|
| `controls/gesture` | event, 500 ms lifespan | `pai-controls` | Voice for Stop/SoftwareMute, body/output owners for Stop, Expression for Pet |
| `controls/state` | latest, 100 ms period, 300 ms lifespan | `pai-controls` | The same owners for independently retained latest Stop/mute identities; observers for input faults and hold feedback |

The [message types](msgs.md#optional-controls-contracts) carry shared monotonic
clock/boot stamps, a Controls session and increasing event identities. An event
and its retained copy are one request. A state heartbeat does not renew the
request's time, and a slow subscriber can still lose events on this bus. Owners
must deduplicate, reject stale or replaced sessions and retain any accepted
software inhibit themselves. Shadow messages cannot act; no Controls message
is a microphone/camera permit, an applied-mute receipt or proof of silence.
First wires the physical adapter and final owners; these topics have not been
observed on the lamp in this review.

## Optional Schedule topic (Third, 2026-10-14)

| Topic | Kind | Published by | Intended reader |
|---|---|---|---|
| `schedule/due` | latest, 1 s period, 3 s lifespan | `pai-schedule` | Voice, to discover due work before asking Schedule's private socket |

The additive [`ScheduleDue` message](msgs.md#optional-schedule-contract)
carries a shared monotonic `ClockStamp`, persistent store identity and
revision, enabled/ready status, bounded pending/waiting counts, and at most
one oldest notice. That notice contains only its item/delivery identity,
scheduled Unix time and lateness metadata. Reminder text stays off this
topic. A disabled or unavailable Schedule reports no oldest notice, even
when pending work remains.

Schedule's own persistent queue survives Voice being busy or down. The bus
does not supply that durability: an event can be lost and a latest value
replaces its predecessor. Publishing a value, reading it, or observing a
new heartbeat is not an acknowledgement of speech. The unchanged delivery
token remains offered until an explicit durable acknowledgement, cancel or
snooze is accepted over the private socket.

Before considering speech, the consumer checks the current host boot and
stamp, publisher identity and ordering, enabled/ready status, and expiry,
then retrieves the exact `store_id`/`id`/`delivery` from that socket. This
second check prevents a cancelled or superseded retained offer from being
treated as current work. It acknowledges only confirmed completion. Voice
remains the owner of privacy, turn admission and actual speaker output;
this topic grants none of them. First owns that integration. The existing
bus header clock, delivery statistics, lifespan grace and transport behavior
are unchanged.

## Optional tasks topic (second builder, 2026-10-15)

| Topic | Kind | Published by | Intended reader |
|---|---|---|---|
| `tasks/status` | latest, no period, no lifespan | `pai-tasks serve --progress` | The policy's progress question (`pai-policy --progress`); the voice's task news, for a task newly settled (#560, [tasks.md](tasks.md), "Telling") and, with `PAI_PROGRESS_NEWS=on`, for policy progress; `pai-peek`'s Tasks section and overview, read as the kept value ([peek.md](peek.md), #7208) |
| `tasks/step` | event, no period, no lifespan | `pai-tasks serve` while pai-peek is in monitor mode (`peek/monitor`), or with `PAI_TASKS_STEPS=on` (off unless set, off in the product; #9211): a watched OpenClaw task's prompt as handed over (step 0, `prompt`, once a run, #9211) and its steps read from its session in OpenClaw's SQLite (read-only) every second, from its own `seq` on; a call twice, running then with its result, the latest per `(task, n)` winning; at most 50 a task; never a skill's to read ([tasks.md](tasks.md), "An agent's steps", #7267) | `pai-peek`, in every mode. Never words on the bus since #9211: a step's arguments, result, reply (the agent's answer, up to 4,096 bytes) and prompt (up to 4,096) go only to pai-peek's words socket in monitor mode, as `voice/exchange`'s do |
| `tasks/engines` | latest, no period, no lifespan | `pai-tasks serve --progress` (#10724 step 1): the lamp's default agent (the engine choice) and each direct engine's `ready`, `why` (a fixed list) and `since_unix_ms`, at start and on each change, looked at every 250 ms without reading a file ([tasks.md](tasks.md#brain-data-on-the-bus-10724-steps-1-2)) | No reader in lampOS yet (later steps of #10724); `pai-bus latest tasks/engines`. Names and numbers only, never the gateway's words. No skill may read it (`pai-skills` `NEVER_READ`) |
| `brain/events` | event, no period, no lifespan | `pai-tasks serve --progress` (#10724 step 2): each task whose store revision moved (hand-over state, a result kept), every task at start ([tasks.md](tasks.md#brain-data-on-the-bus-10724-steps-1-2)) | The voice's task news, read at once on each and in place of its 10 s read while the topic is live ([tasks.md](tasks.md), "Telling"); ids and numbers only, the words stay on the tasks part's socket. No skill may read it (`pai-skills` `NEVER_READ`): a skill whose run hands work to a brain would be woken by its own hand-over |
| `brain/turn`, `brain/reply`, `brain/run` | event, no period, no lifespan | `pai-tasks serve`, always (#10724 step 3, `crates/tasks/src/brain_bus.rs`): copies of the brain's hops, which keep their own transport. `brain/turn`: each turn a direct engine (OpenClaw, Hermes, Codex, Claude Code) took (a spoken task, a skill's `do.task`, a make), and each `harness new`, `harness reply` or `harness close` pai-tasks ran. `brain/reply`: each direct turn's end as its engine told it (an end pai-tasks makes itself, a cancel, an expiry or a switch, is not copied), and each `harness show`/`harness wait` read. `brain/run`: each step of a direct run (its phase, its tool by name, tools done; a new text alone is no step), and each `harness watch` event. Numbers, ids and codes only, never words or a tool's arguments (the Lead's ruling 2 on #10724). Off every turn's path: a hop only tries a 64-copy queue (`try_send`) after it happened, one worker thread publishes, and a full queue or a slow or missing bus drops the copy, never the turn (the dropped count is said in the journal at the next quiet second after it changes). No skill may read them (`pai-skills` `NEVER_READ`): a skill's own `do.task` makes all three | None yet: meant for pai-peek and a recorder |
| `brain/calls` | event, no period, no lifespan | `pai-tasks serve` and `pai-skills`, always (#10724 steps 4 and 6): a receipt of each call between the lamp and its brain, said once answered; the call keeps its own transport, which checks its caller. `kind` `skill_call` (pai-skills: a skill tool called on its `call.sock` by a program that is not the voice: a brain's `pai-tasks skill call`), `skill_start` (pai-tasks: a skill's run started on `start.sock`), `harness_ps`, `harness_machines`, `harness_login` (pai-tasks ran that Harness call: status, readiness), `harness_engines` (pai-tasks wrote the computers' engines file). Who called (by its unit: `openclaw`, `hermes`, `tasks`, `other`), how it went (a code), bytes in and out, milliseconds. Never a tool's name, arguments or result. Off the call's path: a 64-receipt queue (`try_send`) and one worker a part. No skill may read it (`pai-skills` `NEVER_READ`) | None yet: meant for pai-peek and a recorder |
| `brain/cut` | event, no period, no lifespan | `pai-tasks serve`, always (#10724 step 5): each abort pai-tasks sent a direct engine's run (OpenClaw's `chat.abort`, Hermes' run stop, a Codex or Claude Code process group's signal), said once the engine took it or not: the engine, the turn's agent id, why (`stop`, `cancel`, `stuck`, `switch`), `ok`/`failed`, milliseconds. A copy: the abort keeps its way. On the brain mirrors' queue. No skill may read it (`pai-skills` `NEVER_READ`) | None yet |
| `tasks/approvals` | event, no period, no lifespan | `pai-tasks serve`, always (#10724 step 5): each exec approval prompt of OpenClaw (`exec.approval.resolve`) or Hermes (`/v1/runs/{id}/approval`) the fence policy decided, said as decided (before the answer is sent): the engine and `allow_once` or `deny`. Never the command asked. OpenClaw's plugin approval prompts, denied by its gateway session without the policy, are not said. On the brain mirrors' queue. No skill may read it (`pai-skills` `NEVER_READ`) | None yet |
| `cloud/model_calls` | event, no period, no lifespan | `pai-cloud`, always (#10724 step 5, `crates/cloud/src/hermes_llm.rs`): each request its loopback forwarder (`:7741`) answered, said after the answer's end: the route (`chat` for OpenClaw and Hermes, `responses` for Codex, `messages`/`count_tokens` for Claude Code, `gemini` for Gemini CLI, `models`, `search`, `other`), the HTTP status written (0 for none), the body's bytes, milliseconds. Never a body, a query, a token or a key. Off the request's path: a 64-receipt queue and one worker. No skill may read it (`pai-skills` `NEVER_READ`) | None yet: meant for a recorder and cost reports |
| `brain/config` | latest, no period, no lifespan | `pai-tasks serve`, always (#10724 step 6): what each engine is given and keeps, by its files' paths: its settings file, the lamp's guidance (`AGENTS.md`, OpenClaw and Hermes), the skills folder, its own memory folder (OpenClaw, Hermes; none for Codex and Claude Code, a fresh process each task), each with whether it is there, its size (a folder's entries) and last change; pai-tasks' store (`tasks.sqlite3`) and the brain copies dropped or not published. Looked at at start and every 30 s by the brain mirrors' worker, off every turn's path, published when it changed (a write that failed, again at the next look). Paths and numbers only, never a file's content. No skill may read it (`pai-skills` `NEVER_READ`) | None yet: meant for pai-peek and health |

The [`TaskStatus` message](msgs.md#the-tasks-contract) says, as typed state,
how each piece of work the lamp handed over is going; the agent's words stay
in the tasks part and are read from its socket only when the lamp will speak
([tasks.md](tasks.md#progress-on-the-bus-serve---progress-732)). One value
holds every task, so a subscriber that starts late has them all. Without
`--progress` the topic is never made.

The [`TaskStep` message](msgs.md#the-tasks-contract) (#7267) is one step an
agent took: the task's number, its engine, the step's number, when, its kind
(`call`, `reply`, `error`, or `prompt` for step 0, the task's prompt,
#9211), the tool called (at most 40 bytes), and whether it succeeded when
the transcript says. Its arguments and result (a call's or an error's at
most 120 bytes, a reply's or the prompt's at most 4,096, cut on a whole
character) are words, so on the bus they are always empty: they go only to
pai-peek's words socket in monitor mode (#9211, [peek.md](peek.md)). Its
publisher is switched and off unless set. The task's number is the same one
`tasks/status` and `voice/decision` give.

## Optional skills topic (seventh builder, 2026-10-16)

| Topic | Kind | Published by | Intended reader |
|---|---|---|---|
| `skills/events` | event, no period, no lifespan | `pai-skills` | People and the lamp's app: what each physical skill did and why ([skills.md](skills.md)); `pai-peek`'s timeline, skill and stage only ([peek.md](peek.md)) |
| `skills/tasks` | event, no period, no lifespan | `pai-tasks` (with `--progress`), `pai-skills` | `pai-peek`'s Tasks and Timeline (#7873): each skill's `do.task` run, its engine and end, and its answer held for its gate, then told or dropped ([msgs.md](msgs.md) `SkillTask`, [peek.md](peek.md)) |
| `skills/holds` | latest, no period, no lifespan | `pai-skills`, at a change and every 30 s while a hold is kept (#10709; `holds.json` in its runtime folder before) | `pai-skills` itself at its start, to take back a long held trigger and the nudges' limits on the same boot; the voice, for a skill's snooze, rest and last run (`skill_about`). Said `"unknown": true` when the holds can't be kept ([msgs.md](msgs.md) `SkillHolds`, [skills.md](skills.md), "A hold kept across a restart") |
| `skills/tools` | latest, no period, no lifespan | `pai-skills` with `--tools-dir`, once at its start (#10709) | The voice: the path of the skills' `tools.json`, read at each session and look (`tools::skills_catalog`); the file itself may be over the bus's cap ([msgs.md](msgs.md) `SkillTools`, [skills.md](skills.md), "Tools for the model") |

The [`SkillEvent` message](msgs.md#the-skills-contract) says one stage of a
run: triggered, asked, answered (with whether it was allowed) and done,
each with why in words. `pai-skills` also subscribes to the topics its
skills' triggers name; Welcome back's is `humans/faces/tracked`. Without
the service installed the topic is never made.

## Optional add-on topic (blue, 2026-10-21)

| Topic | Kind | Published by | Intended reader |
|---|---|---|---|
| `addon/proposal` | event, no period, no lifespan | `pai-skills`, with `PAI_ADDONS=on` | `pai-addons`, the add-ons' judge ([addons.md](addons.md)) |
| `addon/ask` | event, no period, no lifespan | `pai-addons`, with `PAI_ADDONS=on` | `pai-policy` with `--gate --addons`: an add-on's say to judge, with no words |
| `addon/decision` | event, no period, no lifespan | `pai-addons`, with `PAI_ADDONS=on` | People, the journal and the app: each proposal kept or dropped, and why |
| `mood/nudge` | event, no period, no lifespan | `pai-addons`, with `PAI_ADDONS=on` | `pai-mood`: a kept add-on's mood, held inside Mood's own bounds until its end (#2530) |

[`AddonProposal`](msgs.md): what a partner's add-on suggests, never an
order. Without `PAI_ADDONS=on` the topic is never made.

## Optional arrival topic (second builder, 2026-10-15)

| Topic | Kind | Published by | Intended reader |
|---|---|---|---|
| `voice/arrival` | event, no period, no lifespan | nobody since #2825 (`pai-voice` with `PAI_HELLO_ASKS_POLICY=on` before; the voice's own hello was removed) | The policy's hello question (`pai-policy --hello`) |

The [`VoiceArrival` message](msgs.md#the-arrival-contract) says that a
hello is due and held, with counts and times only. The answer comes back on
`policy/decisions`, naming the arrival. Without the switch the topic is
never made.

## Not shown

Everything in this section was run on one development Mac (x86_64); what
has run on a lamp is in the section above and is all that has.
On 2026-10-13 the crate's 64 tests passed ten times in a row there: 18 of
its parts, 2 of the tool's, 32 of the library through real sockets, 10 of
the built binary run and killed, and the 2 examples in its documentation.
The 32 alone then passed 40 times in a row, and 60 times run six at once.
The Python above was run once against this version, with its root changed
to a temporary directory.

On Linux this version has been type-checked for the lamp's processor
(`cargo check --target aarch64-unknown-linux-gnu`) and not run. The 43 tests
of the first version passed once, on 2026-10-13, as a Linux ARM64 build
under emulation in a container: that run is the first in which a
60,000-byte message was delivered and a bound socket was linked to a second
name on Linux. Everything since has run on the Mac only: the name rule,
declarations (put in place by a hard link), publishers' entries (whose
times the standard library sets), notices, lifespan, statistics, `info` and
`hz`. On a lamp, only what the section above lists: not the notices, a
lease running out, a lifespan, or a subscriber that falls behind.

Not exercised at all:

- A wall clock that is stepped, for liveness. The rule for an entry whose
  time is ahead of the clock is tested by setting a file's time, not the
  clock. For lifespan and lateness a step is played with a bus's own clocks
  (`Bus::clocks`, `tests/it/clock_step.rs`), not the host's.
- The lease of 3 s. The tests of liveness use leases of 150 to 300 ms so
  that they end quickly; the default was in use only where the tool was run
  against a publisher.
- What an entry costs a publisher (an open, a time set and a close, once a
  second) is read from the code, not measured. Nor is how late a notice is.
- The rates `hz` prints were compared with a publisher that sleeps 10 ms
  between messages, within wide bounds (10 to 101 a second), not against a
  clock.

Socket buffers are the system's defaults on Linux. On macOS the bus sets its
own (`room.rs`, sim-3-P3): the system sends a local datagram no longer than the
socket's send buffer, 2,048 bytes by default (`net.local.dgram.maxdgram`), and
takes in no more than the receive buffer, 4,096 (`recvspace`), so every
speaker, microphone and camera block was refused there. A publisher's socket
gets 64,096 bytes to send with and a subscriber's 256,384 to take in (four
longest datagrams, about Linux's default); both are the socket's own and need
no privilege. If the system refuses to raise one (a `kern.ipc.maxsockbuf` set
below them, say), the trouble comes at once, not at the first long message: a
subscriber is not made (`receive buffer of <its socket>: <why>`), and a
publisher stops linking at that subscriber: it and any not yet linked after it
get nothing until the publisher's next look tries again, and the publish says
so once, as it does any root it cannot use (the first builder's P3 on #6933;
one send size for all, so a refusal hits every new link alike). The test of a 60,000-byte message asserts delivery on both. Before
that change, a subscriber on a Mac that did not read held 25 messages of 141
bytes, or 5 pieces of sound, before the next was dropped; with the larger
receive buffer it holds more, and how many has not been measured. Each subscriber is sent to from a socket of its own
because Linux charges a queued datagram to its sender (`unix(7)`), so one
socket for all would let one stuck subscriber starve the rest: that is read,
not measured, and macOS charges the receiver, so no test here tells the two
apart. How many messages a subscriber that does not read holds on the lamp
is not known.

The Controls topic addition has not been measured on a lamp. This source review
does not establish hardware acquisition, consumer integration or hand-to-silence
latency, and adds no test or benchmark result to those above.

The Schedule topic adds a discovery contract, not a measured delivery path.
No Voice integration, power-loss recovery, clock accuracy or due-to-speech
latency on a lamp is established by this topic declaration.

## CLI test recording observation

The recording tests wait for a complete live snapshot before checking the
original record counts. A partially written final record means observation
is still pending; the post-exit reader still validates every byte as complete
JSONL. The kill/reap, replay, size and stale-socket assertions are unchanged.
[The #846 regression and gate evidence](verification/bus-live-lines-20261015/README.md)
cover this test-only change; no recording or crash-recovery guarantee changes.


## Guarded Event bytes

`Publisher::prepare_guarded_event()` performs discovery, presence refresh and
retired-link cleanup before the caller supplies sensitive bytes. It may do
filesystem I/O and must stay outside the microphone owner and slot lock.
`publish_bytes_guarded(at_us, enc, bytes, authorized)` then uses the prepared
links only: it checks the supplied authority before/after encoding and before
each send/retry, with at most two attempts per link. It performs no filesystem
maintenance in that path and rejects Latest publishers, which would persist a
payload. Existing publication APIs keep their behavior.

The guarded encoder has a bounded temporary buffer, cleared on return or
unwind; it does not leave sensitive bytes in the reusable publisher datagram.
This is best-effort application buffer clearing, not secure physical erasure.
`PermissionDenied` may follow partial delivery: earlier kernel/receiver copies
cannot be retracted. Callers must preserve original source permission in the
callback; a fresh heartbeat must not grant old samples a new lifetime. Neither
this API nor ordinary expiry grace establishes consumer retention authorization.

## Unplug completion (#1674)

The opt-in core skill uses kept `body/unplug_request` and three short-lived
receipts: `body/unplug_state`, `expression/unplug_state`, `ring/unplug_state`.
The request survives service restarts until reboot or a matching kept
`body/unplug_cancel` from Skills ("never mind"); each receipt expires after
500 ms and carries the matching request identifier. [unplug.md](unplug.md)
defines the payloads, ownership and proof. No readiness reader treats ordinary
`body/joint_states`, pause or successful publication alone as safe completion.

## `robot/did`: what the lamp did, and why (#7757)

An event for each outward action (spoke, moved, lit, started a task): who decided
(the part, and the skill or rule), a short fact in plain words as the reason (at
most 120 characters, what the lamp measured or decided, never a word a person
said), when and how it went (done, refused, cut). pai-skills reports each
run when it ends, including an immediate refusal. A skill made on the lamp
is called "a made skill" to avoid sharing a name that may carry a person's
words. The voice keeps no action history.

## `voice/turn_record`: a finished turn, without its words (#8726)

| Topic | Kind | Published by | Intended reader |
|---|---|---|---|
| `voice/turn_record` | event, no period, no lifespan | `pai-voice` (serve mode, with `PAI_DOCTOR_TURNS=on`, off in every unit), one for each turn that finishes | `pai-control`, which tells it as `turns.finished` to a running app that holds `turns` ([apps.md](apps.md), "Lamp Doctor's grants") |

[`TurnRecord`](msgs.md): the turn's number, its time in whole minutes, heard to first sound in milliseconds, its outcome, counts (tool calls, timeouts, errors, words heard and said), yes/no signals, each failed call as a case (what it was to, how it failed, the HTTP status or the voice's fault category, the milliseconds waited, the request number) and the route and build. Every string in it is a name from a fixed list: it has no field for a word anyone said, a name or a speaker. The voice counts the words of its transcriptions as they pass and keeps none (`crates/voice/src/turn_ledger.rs`). The topic is made when the first turn finishes with the switch on, and nothing reads it unless an installed, running app holds `turns`. The failed calls of a turn happen in the second worker, a process of its own, which sends them to the coordinator as `ProviderOutput::Cases` just before the request's `TurnComplete`; the coordinator's ledger takes them into the record.

Version 2 (#8830) is for the lamp's recorder, and pai-control tells an app version 1's fields only (`TurnRecord::APP_FIELDS`). Its key is `(epoch, seq)`: a random epoch drawn as the ledger starts, and a sequence from 1 for every record finalized, told or not, so a gap is a loss; a new epoch is drawn when the sequence runs out, never reusing a key. Unknown stays unknown: `terminal` is `completed` only when the provider's audio was written to the speaker (`speaker_first_write`), the output settled and the request completed, never from the legacy `audio_written*` outcome's name, which `had_audio` sets when the provider's audio arrives. A cancel's reason reads through one map (`turn_ledger::CANCEL_REASONS`, one reason not on it reads `cancelled_other`); there is no assertion at run time, because tests pass arbitrary reasons to `cancel_reply`. Tests list every reason passed at a call site of `cancel_reply`, `cancel_lapsed_reply` and `record_cancelled_reply`, the constants the receipts name, and the reasons both say guards cut with (the unplug proof's and `owner_not_alone`, all `cancelled_privacy`); a reason that reaches them through a variable and is on none of those lists is not seen by a test. Each sound turn's origin comes from its basis (`turn_ledger::SOUND_ORIGINS`): an app's or a computer's say, stream or skill sound is `app`, an offline timer or reminder ring is `task`, the lamp's own cues are `system`. The clock's trust is `pai_ipc::clock_synced()` read once as the record is finalized; the build and its id are read once by the publishing thread from `lamp-update`'s `state.json`. No value says the answer was right or that anyone heard it.

## `voice/turn_accounting`: the voice's account of its turn records (#8830)

| Topic | Kind | Published by | Intended reader |
|---|---|---|---|
| `voice/turn_accounting` | latest, no period promised, no lifespan | `pai-voice` (serve mode, with `PAI_DOCTOR_TURNS=on`, off in every unit), every ten minutes on the monotonic clock from the ledger's start, idle or not, and once on an in-order stop | the lamp's recorder (#8830); never an app |

[`TurnAccounting`](msgs.md): cumulative counts since the epoch (admitted, finalized, finalized with no admission, evicted, finished after eviction, told, refused, failed on the bus, lost at the queue, cases and proofs left out) and two gauges (open turns, records pending), with the last record's sequence, its own sequence and the one it follows (a gap is a lost snapshot), the clock's trust and a jump flag (the wall clock moved over two minutes against the monotonic one, or back, so its deltas belong to no one bucket), and `saturated` (a count stopped at its most; every count is then a lower bound). The publishing thread makes it after the records queued before it, so a record still queued is pending, never told. On an in-order stop the caller waits one second at most for the thread to reach the stop, which is queued behind the records already queued: the thread tells those first (each write as slow as the bus makes it), then the last snapshot with `clean_stop`. If the thread is behind a slow write, or the queue is full, past that second there is no final snapshot, and that is an unknown stop, not proof of a crash. Records not yet told stay `pending`; turns still open stay open. The ten-minute snapshot is due on the thread's own deadline, so a queue that never empties does not put it off. A missing `clean_stop` is an unknown stop, not proof of a crash. Best effort: it never waits on the voice.

## Direct-call receipts (#9145)

The `actions/done` contract uses `pai_msgs/ActionDone` v1 events with
no retained value or promised period. The six direct socket handlers
use `Reporter::from_environment`, which leaves reporting disabled.
An explicit `Reporter::new` creates a 64-entry queue. Its worker publishes
receipts asynchronously. A full queue loses a receipt and the command
continues. See [the contract and read-only audit](actions-done.md).

V2 adds a distinct `record=observation` shape on the same wire declaration;
it does not reinterpret a command reply or invent commands for physical and
automatic events. `actions/coverage` (`pai_msgs/ActionCoverage` v1 Event,
768 bytes) names supported owner paths and closes a sequence prefix, including
the quiet tail, with cumulative queue/publication/rejection losses. Both
publishers stamp the host monotonic clock; their header boots are distinct, so
the coverage payload names the observation publisher's boot. Old readers
refuse an unknown observation shape safely. The [v2 contract](actions-done.md#v2-owner-observations-and-coverage)
defines authoritative owners, deduplication, unknown intervals and why source
uptime is not exposure. The V2 environment constructor also leaves reporting disabled.

## Historical privacy capture

The opt-in `record-privacy` command preserves expired privacy metadata for offline
inspection without changing live subscribers. It uses fresh output, same-instance
counters, readiness/STOP witnesses and hashed final receipts. A locally complete
recording is not live permission or arm qualification. See the exact
[historical capture contract](bus-privacy-recording.md) and its
[Vietnamese counterpart](vi/bus-privacy-recording_vi.md).
