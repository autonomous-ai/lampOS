# lamp-bridge: hand-off (2 Dec 2026)

The `lamp-bridge` crate (`sdk/bridge`, binary `pai-bridge`) serves the
lamp's bus topics and service sockets over Foxglove's WebSocket protocol
(`foxglove.websocket.v1`, JSON) and Mirror, the kit's viewer, both on port 8765,
every interface, fully open (no pairing, grant or filter: the product owner's
decision). All kit code lives under `sdk/`, away from the old SDK (the
product owner's rule). The contract is the developer kit's design,
`~/lamp-tools/lamp-sdk/DESIGN.md` (outside the repo); the code's own summary is
`src/lib.rs`. Branch `first/kit-bridge`, from `lamp-voice`. The team builder
`nine` owns the pull request and upkeep from here.

## Run it

Build with `cargo build -p lamp-bridge` from `os/` and run `target/debug/pai-bridge`.
The names below use `X-PAI-Names: robot`. Clients without this header keep the
earlier WebSocket names, including `lamp/socket` for `robot/socket`.

    pai-bridge [--port 8765] [--bind 0.0.0.0] [--bus-root DIR] [--run DIR] [--think-fast SOCKET] [--apps DIR] [--kit-flag FILE] [--boot-id ID]

Build it with `PAI_BRIDGE_COMMIT=<commit>` to name the commit it is built from;
without, a build in a git checkout names its `HEAD`, and one outside git says
`unknown` (`/version`, below).

`--bus-root` defaults to `PAI_BUS_ROOT`, else `/run/pai-bus`. `--run` (default
`/run`) is where the lamp's runtime folders are: every service socket and the
eyes' folder for `camera/image`'s frame (`pai-eyes-image`) are found under
it as the product's units name them (so a simulator's folder works too, a
folder there that is a link to its own included). `--think-fast` (or `PAI_BRIDGE_THINK_FAST`)
names think/fast's socket. `--apps` (or `PAI_BRIDGE_APPS`) is where deployed
apps live, `/var/lib/pai-bridge/apps` unless said: the kit's unit (#9438)
gives the bridge `StateDirectory=pai-bridge` and sets that variable, and the
bridge makes the folder itself, mode 0700, on first use when it is missing.
`--kit-flag` names the kit's switch in a file of the bridge's own user, as a
simulator writes it (pai-sim's `DIR/kit-switch/on/developer.conf`, the one its
pai-control reads with the same flag); without it the bridge reads the lamp's
own, root's `/etc/systemd/system/pai-control.service.d/developer.conf`
(`pai_msgs::kit::on`), and the product's unit never passes it. Either is read
at every look of the camera ("The camera", below). `--boot-id` names the boot's
clock the ring's camera mark is asked on, else
`/proc/sys/kernel/random/boot_id` (macOS's boot session uuid); pai-sim passes
its own.
SIGTERM or SIGINT stops it: the apps calls under way first (up to 1 s), then
its apps, each app's whole process group (SIGTERM, SIGKILL 2 s later to what is
left), then its bus sockets, within a second. Run as user `pai` (bus group), as the
design says.

Under the product unit (`deploy/product/pai-bridge.service`, #9438) the
direct paths to other parts' state, settings and credentials are hidden from
the bridge and all it runs, a deployed app included (`InaccessiblePaths=`);
it keeps the bus, the sockets its services call, the eyes' `camera/image`
folder (`/run/pai-eyes-image`, since #10152: "The camera", below, says
what that costs in privacy), its own store, the lamp's skills folders (read
only) and the Connect SDK setting its condition reads. Together they share at most 1 GiB of memory, 512 tasks
and two of the lamp's 8 cores, and Unix and IP sockets only.
`OOMPolicy=continue` leaves survivors running after an OOM kill; it does not
choose the victim or provide per-app memory isolation. lamp-update's test
`the_bridge_reaches_no_other_parts_state_config_or_credentials` holds every
product unit's paths to it. The unit gives `--app-namespaces`: each deployed
program runs in a user, mount and PID namespace of its own with its own
`/proc` (`apps::NAMESPACE_FLAGS`, util-linux's `unshare`, as the lamp's agents
are started), its ids mapped to themselves, so its `/proc` lists only its own
processes; `unshare` is the child the bridge sees and its group's leader, and
the bootstrap, the namespace's pid 1, runs the program as its child, passes a
stop's signals on and ends with the program's code (128 + N for signal N, told
as that signal). Its logs, stop, restart and pidfile work as before. Tested on
Linux by `a_program_in_namespaces_of_its_own_sees_only_its_own_processes`
(skipped where a user can't make the namespaces, as on macOS).
See the [lifecycle boundary](../../os/docs/developer-kit-product.md).

## What is done

- **Channels**: every bus topic (`Bus::topics`), read again every 2 s, but
  those that stay on the lamp (`pai_msgs::STAYS_ON_THE_LAMP`: a person's body
  sounds, #7685, what the lamp did, #7757, how a face seems,
  `humans/seems`, #1671, and what the person at the desk is doing,
  `humans/doing_now`, #10529), never channels, so no client reads one, switched on
  or not; the fields that stay on the lamp (`pai_msgs::FIELDS_STAY_ON_THE_LAMP`:
  `mood/state`'s `felt`) taken out of each message sent (`channels::payload`,
  `pai_msgs::leaving_the_lamp`); schema
  name the declared type or `json`; schema `{"type":"object"}` (any object:
  Foxglove requires a JSON schema's root to be an object; a payload that is not
  an object is still sent as it is, but on a topic with a field that stays on
  the lamp, where it goes as `{}`). Each channel also says `lamp_kind`, an
  extra field a Foxglove client ignores: `latest` or `event` as the topic's bus
  declaration says, `unknown` when it is undeclared, so a client never replays
  an old event to a new listener (the library's HOLD on #9427). A channel id
  stays with its topic, type and kind; a change of either is a new channel.
  Bridge-made (both `lamp_kind` `event`): `camera/jpeg`
  (`foxglove.CompressedImage` with Foxglove's own JSON schema, base64 JPEG: the
  eyes' newest `camera/image` frame, as the camera made it, only while the kit
  is on, the lamp is not private and the ring shows the camera's mark) and
  `think/slow/events` (JSON, from `slow::publish_event`). A bus topic with one of
  those two names is hidden.
- **Subscribe**: one bus subscriber per topic (named `bridge`), shared by all
  clients, on a thread of its own while anyone holds it. The feed takes the
  topic's kept value itself as it binds, before its thread starts, and keeps
  the newest `latest` value it has had; a client joins under the lock the feed
  tells under (`Feed::join`): that value first, unless it has expired or the
  topic is declared an event's (a kept value is only ever a `latest` message,
  and an event topic gives none even if an undeclared publisher left a file),
  then
  every later one, nothing at or below the kept value's count from its
  publisher instance. So no value falls between, none comes twice, none comes
  older than the one shown. Every subscription joins so: a client's second
  to a topic it reads already, or one again after letting go, is given the
  kept value first, as a fresh one is. Payloads as the bus has them, never rewritten
  (`tasks/*` included); `json+pcm` as `{"audio": <header line, whole>,
  "pcm_b64": …}`; `none` as `{}`; any other encoding `{"enc", "data_b64"}`.
  Message Data's time is the header's `at_unix_ms` (when published).
- **Up to 256 topics at once** (all clients together) and 192 subscriptions per
  client, so one client never holds every feed: Mirror subscribes to every
  topic (118 on a lamp on 2 Dec; the bus could name about 141). The 256 holds exactly: a feed's thread counts until it
  has ended, a let-go one too, and a feed let go a moment ago is taken back,
  socket and kept value as they were, while its thread still runs (a page
  loaded again subscribes to the same topics at once). Each feed thread has a
  256 KiB stack and wakes 5 times a second while idle.
- **Client publish**: `advertise` (json only) makes a bus publisher named
  `bridge`, kind `latest` if the topic is declared latest, else `event`; a
  client may ask for either with the channel's `lamp_kind` (`latest` so a
  program's state is given at once to one that subscribes later), refused
  where the bus declares the other (`… is declared event: it keeps no
  value`), or a word that isn't one. A topic clients made (none on the bus
  before a client's `advertise`, or one a client made before, while
  remembered) that nobody declared is declared with the kind asked for, type
  `kit/Json`: every client is then told that kind, which a library needs to
  give a second listener on one connection, or `latest()`, the newest value
  (rc2's pre-read: told `unknown`, `latest()` None and a second listener
  nothing). The declaration stays with the topic on the bus (pai-bus has no
  undeclare), so the other kind asked later is refused. A topic that was the
  lamp's is never declared here, so none of its programs is refused over a
  client's kind, nor is one of the lamp's own catalogue
  (`pai_msgs::declaration_of`) that isn't on the bus yet, after a boot or
  with its part off; one asked without `lamp_kind` stays undeclared. Each
  `clientMessageData` must be JSON
  and is published with the monotonic clock stamped, its publisher reading
  the topic's subscribers again before each message (pai-bus otherwise goes
  on with those it read up to 200 ms before): a message a client sends after
  the bridge took on any client's subscribe reaches that subscriber (rc2's
  tutorial 04 lost one `listen` in twenty). A topic no channel had is
  advertised to every client at its first message, the bus read at once,
  not at the next 2 s read, by the bridge's one scanner (`scanning`, which
  reads every 2 s too): a client's first message asks it
  (`Shared::scan_soon`), one read runs at a time and at most one more waits
  however many ask, the bridge owns it and ends it when it stops, and a
  client owns none (a review's probe: 64 first messages while a read was
  slow had left 64 reads behind a gone client). Tutorial 04's
  `listen` begins a median 24 ms after its first publish (200 runs here;
  0.8 to 1.8 s on a lamp before). Any topic but
  `camera/image`, the eyes' own (what it names is a file the bridge reads),
  and what stays on the lamp (`pai_msgs::STAYS_ON_THE_LAMP`, `… stays on the
  lamp: no client publishes on it`: one a client wrote would be taken as the
  lamp's own) refused; at most 128 channels per client.
- **Client topics go away** (the rc1 developer run: a lamp went from 118 to
  145 topics in an hour of tutorials): a topic a client brings onto the bus
  (none there before its `advertise`) is a channel while a client publishes
  on it and for 10 s after the last one stops (`Config::unpublished_for`, past
  an app's first restarts: unadvertised, or gone); then it is left out of the
  channels, `unadvertise` to every client, though the bus still lists it, until
  a client advertises it again. One declared `latest` never goes: a
  program's state keeps its channel and kept value (a tester's `pai pub
  --latest` value was gone 12 s after its publisher left); only an `event`
  or undeclared one goes. One that was on the bus before, or that something
  besides this bridge publishes, never goes either; the bridge remembers
  up to 1,024 such topics, past which the one unpublished longest is
  forgotten (and is a channel again).
- **A slow client**: each client's topics' messages and its calls' replies
  wait to be written up to 8 MiB (`MOST_QUEUED_BYTES`), all together, each
  counted until the writer has sent it. Past that a topic's message is
  dropped and counted, never waited for, so the forwarders and the other
  clients go on, a `latest` topic's newest kept back for the client and sent
  once there is room, and the client is told once (a `warning` status, "this
  client reads more slowly than its topics come: …"); that warning waits in a
  place of its own, never lost to a full queue, and is the first thing
  written once the socket takes it. A reply past the budget is not queued:
  its call fails, `the client isn't reading: the reply would pass the 8 MiB
  that may wait for it`. A call holds one of its client's 16 places until its
  reply (or failure) is written, so a client that never reads has at most 16
  calls taken and the next refused (`16 calls are under way already`).
- **Services** (ids 1 to 24, in this order): `voice/say`, `body/mood`,
  `body/gaze`, `actions/call`, `actions/tools`, `skills/call`, `skills/tools`,
  `schedule/call`, `memory/call` (closed in this cut, below), `eyes/who`
  (asked of the eyes on the bus's private `eyes/who` as
  `pai-bridge.service`, #10152; `robot/socket` still reaches their who
  socket until it goes), `tasks/call` (pai-tasks'
  `request.sock`), `think/fast`, `think/slow`, `robot/socket`, and deploy's
  `apps/deploy`, `apps/start`, `apps/stop`, `apps/remove`, `apps/list`,
  `apps/logs` (below), and the kit's skills, `skills/check`, `skills/push`,
  `skills/list`, `skills/remove` (`src/skills.rs`: the folder checked and
  packed by the lamp's own `pai-skills` in the bridge's stage, with exactly
  what the product's `pai-skills.service` sets (`pai-skills environment`
  reads the unit and its drop-ins), then asked of
  root's skills manage helper, which takes the bridge only while the kit is on
  (the app's Connect SDK, as `pai_msgs::kit` reads it);
  `sdk/guide/tutorials/skills/`; `PAI_BRIDGE_SKILLS_PROGRAM`,
  `PAI_BRIDGE_SKILLS_UNITS`, `PAI_BRIDGE_SKILLS_STAGE` and
  `PAI_BRIDGE_LAMP_SKILLS` move its program, the units, the stage and the
  lamp's skills folder for a lamp on a desktop), each with
  `{"type":"object"}` both ways. Socket paths: `src/services.rs`,
  `Sockets::under`, checked against `deploy/product`. What the program answers
  is the response, its own `error` included (a say the voice refused). When the
  bridge itself cannot carry the call it fails as Foxglove's
  `serviceCallFailure` (`{op, serviceId, callId, message}`), so every client
  raises it: `no such socket`, `permission denied: PATH`, `nobody answers on
  PATH`, no reply in time, a body socket whose queue stays full for 1 s, a reply
  over 1 MiB (`the reply is over 1048576 bytes`; one of exactly 1 MiB comes
  whole), a `robot/socket` wait that ends with no line, a request it cannot send
  or take (not a JSON object, a missing `path`, an encoding other than json, a
  17th call under way for one client (each is until its reply is written), a
  reply past the client's budget (`the client isn't reading: …`), an unknown
  service).
- **Deploy** (DESIGN's "Deploy", `src/apps.rs`): a program a developer sends
  runs on the lamp, supervised.
  - `apps/deploy` `{name, entry, files: {relpath: base64}, restart}`: `name` is
    1 to 32 of `a-z`, `0-9` and `-`; `entry` (`main.py` unless given) must be
    one of the files; `restart` is `on-failure` (unless given) or `always`
    (see Supervised); every path relative, of plain parts (never `..`, `/…`, `\` or the
    bridge's own `.lamp-app.json`); at most 5 MiB decoded in all. The files are
    written whole beside the app's folder (`.deploying-<name>`, the note last);
    then the old version is stopped, all of it, and put aside whole
    (`.replaced-<name>`), the new one moved into its place and started, and only
    then the old one deleted. Cut anywhere (a bridge killed, the power gone),
    the next bridge finds one whole version before it reads any app
    (`reconcile`): the new one once the old one was aside, else the old one;
    half-written versions and half-removed folders are deleted. A version
    beside the app's folder is deleted only where a whole one is known in
    place, or when it is known never finished (no note): one that cannot take
    its place, a rename refused (`EACCES`, say), or that cannot be told whole
    or not (its note or the app's own unreadable, say), is kept as it is and
    said on the bridge's log, for the next start, and a deploy then refuses
    rather than write over it; a deploy whose last rename fails keeps both versions the
    same way, and a deploy over an app with no whole version in place puts
    the new one beside a kept one and deletes that only once the new one is
    in. No fsync: this holds for a process cut, not proven for a power cut. Answers its
    `apps/list` entry once it runs (or failed to start), at most 5 s. The app's
    log channel and its kept lines go on across a redeploy: a client
    subscribed to the old version hears the new one on the same channel.
  - `apps/start`, `apps/stop`, `apps/remove` `{name}`; `apps/list` answers a
    bare array `[{name, state, pid, started, restarts, last_exit}]` (`state`
    `starting`, `running`, `stopping`, `restarting`, `finished` or `stopped`,
    `finished` and `stopped` only once nothing of the app runs; `started` seconds since
    1970; `last_exit` `{code, signal, at}`); `apps/logs` `{name}` answers
    `{lines: [...]}`, the app's last 200 lines, oldest first.
  - Each line an app writes goes out on the bridge-made `event` channel
    `apps/<name>/log` as `{"stream": "stdout"|"stderr"|"bridge", "line", "ts"}`
    (`ts` seconds since 1970); `bridge` lines say `deployed`, `started, pid N`,
    `exited with code C` (or `ended by signal S`), `restarting in N s` and
    `ended pid N and its group, left running by an earlier bridge`. A line over
    16 KiB is cut into pieces. `apps/start` and `apps/stop` wait for a deploy or
    removal under way, one change of an app's folder at a time. An apps call
    that changes something (`deploy`, `start`, `stop`, `remove`) is the
    bridge's own job: it runs to its end, its caller there or gone (a client
    that leaves part way through a redeploy no longer leaves the old version
    stopped and the new one not started; its answer simply goes nowhere). At
    most 8 are under way at once, every client's together, one at a time in
    the order they came; one past them is refused, `8 apps calls are under way
    already; try again once one has ended`. When the bridge stops, no apps call
    is taken (`the bridge is stopping`), those under way end at a safe point
    (a deploy before anything of the app has changed, or with its old version
    stopped in place) or are ended after 1 s, and only then is every app
    stopped, so nothing starts after the bridge has stopped.
  - Run as the bridge's own user: `python3 -I -u -c BOOT APP LIB ENTRY`, cwd the
    app's folder, `ROBOT=127.0.0.1:<the bridge's port>` and `PAI_APP=<name>`
    (so a program can tell it is deployed), in a process group of its own; BOOT puts the app's folder and then the library on `sys.path` and
    runs the entry as `__main__` (`runpy`), the folders and entry as arguments,
    never in the code. The library is `sdk/python/src/pai/` and
    `sdk/python/vendor/websockets/` (first/kit-python, websockets 15.0.1 with its
    BSD licence), built in by `build.rs` like Mirror and unpacked into
    `<apps>/.python` at start (or at the first deploy into a new folder). Not
    built in, a deploy fails `the lamp library isn't built into this bridge`.
  - Supervised: started again after a failure (an exit code other than 0, a
    signal), 1 s, then 2, 4 … up to 30 s (back to 1 s after a run of 30 s). An
    exit 0 is the program done (ask, speak, exit): `finished`, said on its log
    (`finished (exit 0): not started again until apps/start`) and in its note,
    so it is not started again, nor at the bridge's next start, until
    `apps/start` or a redeploy. Deployed with `restart: "always"` (a program
    that should keep running), it is started again after any exit, exit 0
    too, with the same waits. A note from an earlier bridge has no `restart`:
    `on-failure`. However it ends (a stop, a removal, a
    redeploy, the bridge's own stop, or its own exit or crash), its whole
    process group ends with it: SIGTERM to the group, SIGKILL 2 s later to
    what is left, then up to 1 s until none of the group is left (the leader
    reaped meanwhile), and only then is it `stopped` and does a stop answer;
    a child that ignores SIGTERM never outlives it, nor piles up over restarts.
    When some of the group cannot be proven ended even then (a process stuck
    in the kernel past SIGKILL), the app stays `stopping` with that pid,
    nothing more of it starts, the group is tried again every 2 s, and a stop,
    start, redeploy or removal fails, saying `… not all ended after SIGKILL`
    (a redeploy or removal changes nothing, the app as it was); the same
    holds for a killed bridge's leftover, a stopped app's too.
    Its lines are read for up to 500 ms more, then the readers are ended. A
    process that leaves the group (`setsid`) is beyond this; under the product
    unit, systemd's control group is. When the bridge starts, every deployed
    app starts again except one stopped by `apps/stop` or finished (each
    kept in its `.lamp-app.json`, with its `restart`), and its log channel is
    advertised.
  - No duplicates after a bridge killed outright (SIGKILL), which leaves its
    apps running: each running app has a pidfile, `<apps>/.run/<name>.pid`
    (`{pid, start, boot}`: the process's start time, Linux's
    `/proc/<pid>/stat` field 22, elsewhere `ps -o lstart=`; the boot, Linux's
    `boot_id`, macOS's `kern.bootsessionuuid`). Before anything else of an
    app, whether it is to run or was stopped (a stop keeps an app from
    starting again, never from being cleaned up), what its pidfile names is
    ended, its whole group, while the app is `stopping` with that pid: when
    the pidfile is of this boot and the pid is still that process (the same
    start time) or no process at all (its descendants live on in the group,
    and no new process is given the id of a group that is left). A later
    process given the pid is left alone, and so is init's group and the
    bridge's own. A removal or redeploy ends what is left too. The pidfile
    goes once none of the group is left.
- **Versions** (`src/version.rs`, for `pai doctor` and the developer agents,
  RD-12): `serverInfo`'s `metadata` has, beside `bus_root`, `bridge_version`
  (the crate's, the workspace's `0.1.0`), `bridge_commit` (`PAI_BRIDGE_COMMIT`
  at build time, else git's `HEAD` to 10 hex digits, else `unknown`; `build.rs`
  reads git again after a checkout or a commit), and with the library built in
  `library` and `library_version`, its distribution's name and version as
  `sdk/python/pyproject.toml` gives them at build time: `pai doctor` says from
  them which GitHub release line of the library matches the lamp. Every value
  a string, as Foxglove's metadata is; a Foxglove client passes the extras by.
  `GET /version` answers the same fields as JSON (`application/json`), e.g.
  `{"bridge_commit":"a48690e17f","bridge_version":"0.1.0","library":"physical-ai","library_version":"0.1.32"}`.
  The startup line names them too: `lamp-bridge 0.1.0 (a48690e17f): serving …`.
  No wheels and no `/pip/`: installing the library from the lamp was dropped.
- **HTTP on the same port**: a plain GET serves Mirror's files, embedded from
  `sdk/apps/mirror/dist/` at build time (`build.rs`, `include_bytes!`; `/` is
  `index.html`; types by extension; `Cache-Control: no-cache`, no CORS header);
  with no `sdk/apps/mirror/dist/`, `/` is a one-line placeholder page. A WebSocket
  upgrade gets the protocol, `Sec-WebSocket-Protocol: foxglove.websocket.v1`
  said back when offered (browsers require it). The bridge takes browser
  connections only from its own pages and local tools (`src/origin.rs`): an
  upgrade with no `Origin` (`pai`, the Python library, Foxglove's desktop app)
  is always taken; one with an `Origin` only when it is the bridge's own page
  (the address the connection reached, or the machine's host name or `.local`
  name, at the bridge's port: Mirror by address or by name) or on loopback
  (`localhost`, `127.0.0.0/8`, `::1`, any port: the simulator, a tunnel). Any
  other is answered 403 before the upgrade. Build Mirror before the bridge: its files
  are taken at build time; `build.rs` watches `sdk/` until Mirror's folder is
  there, so its arrival rebuilds the list. Checked by building with a stand-in
  `sdk/apps/mirror/dist/` of two files (both embedded and served with their types)
  and again without it (the placeholder).

## What builds and passes (this Mac, macOS x86_64, Rust 1.96.0, offline)

    CARGO_TARGET_DIR=$HOME/lamp-tools/targets/kit-bridge
    cargo build --offline --locked -p lamp-bridge                            # ok
    cargo clippy --offline --locked -p lamp-bridge --all-targets -- -D warnings   # ok
    cargo clippy --offline -p lamp-bridge --all-targets --target aarch64-unknown-linux-gnu -- -D warnings   # ok (check only, not linked)
    cargo test --offline --locked -p lamp-bridge                             # 40 unit + 2 cli + 51 end-to-end + 1 reference-examples, all pass
    bash tools/package-binaries.sh deploy/package-binaries.json $CARGO_TARGET_DIR/debug   # ok (failed before lamp-bridge was classified)
    cargo fmt -p lamp-bridge -- --check                                      # ok

The end-to-end tests (`tests/bridge.rs`) run the bridge in-process on a
temporary bus root and fake Unix sockets, with a tokio-tungstenite client
speaking the protocol: channels (object schemas, `lamp_kind` latest, event and
unknown, the bridge's own event), a kept value given for a `latest` topic and
none for a declared event topic (an old event and a stray kept file both
withheld, its next event delivered), subscribe with the kept
value then new ones, a topic appearing later, 150 subscriptions at once (each
its kept value, no refusal); client publish (event, and latest on a topic
declared latest); a program's `latest` topic declared and told `latest` to
every client, its value given to a second subscription and to one again, the
other kind refused, and only a topic clients made declared; a topic a client
made going once no client publishes on it, and one declared `latest` staying,
its value still given; `voice/say` (`exact` added, the caller's own kept, none
without text, the voice's refusal a response), `body/mood`, a missing
`body/gaze`, `lamp/socket` (and a missing path), a missing `schedule/call`,
`think/fast`, the `think/slow` stub, `memory/call` closed; failures for a
silent socket, a missing
`path`, a request that is not an object and a missing `tools.json`; a reply of
exactly 1 MiB whole and one over it failed (text and JSON); a body socket whose
queue is full to a fresh sender (filled sender by sender until a new one is
refused at once: on Linux one sender's own buffer runs out first, which is why
the first version of this test passed on the Mac and failed on the ARM64
runner, the Reviewer's HOLD on #9431) failed within its deadline, three calls
one after another and seventeen at once, while another call still answers;
`camera/jpeg` from the eyes' `camera/image` frame (1280 by 960, sent as its
own bytes with its capture time; the kit on, and a stand-in ring saying it drew
the camera's mark, as the voice's ring worker does); none from another publisher's message, a file
outside the eyes' folder, a link in the file's place, a frame of another size
or a file written after its message, each watched for 300 ms (15 looks), with
the run folder's `pai-eyes-image` a link to the eyes' folder, as a virtual
lamp has it; the eyes' own then sent once;
`think/slow/events`; a plain GET of `/` and a 404. The tungstenite client
refuses a server that does not say the subprotocol back, so that is checked
too. The unit tests add: a value published as a feed starts given once and
after the kept one (20 rounds), an expired kept value not given, nothing at or
below the kept count following it, the camera's frame refused for each of its
checks (not the eyes', not `jpeg`, another file in the folder or the file in
another folder, a link or a folder in its place, captured over 1 s before, a
stamp that is no time, another size, cut short, over 512 KiB, gone, the folder
hidden, written after its message, progressive) and taken through a folder
reached by a link, a 1280 by 960 frame and a 320 by 240 one each sent as the
file's own bytes, a stamp later than its message sent at the message's
time, no frame without a message and each frame once, the most feeds held exactly while
let-go threads end (4 held, the fifth refused, 4 other topics waiting for
places, never more than 4 threads), a let-go feed taken back, and every
channel's and service's schema an object at its root. At the last head the
unit and end-to-end tests each passed 10 runs of 10 in a row (the feed tests
40 of 40 after the move to `sdk/`). The queue-full fixture's Linux behaviour is
reasoned from the kernel's rules here, not run: the ARM64 runner is its
check. A first version of the take-back test failed 4 runs
in 20 while four other crates compiled beside it: it held its topic again in
the very moment a let-go thread was ending, which the most rightly refuses; it
now waits for that place to come free.

The census tests that read every crate now read the kit's Rust crates under
`sdk/` too (those with a `Cargo.toml`, so not `sdk/python` or Mirror's files):
`lamp-msgs`' `lamp_did_stays_home`, `lamp-ears`' `body_sounds_stay_home`,
`lamp-update`'s scratch paths and `lamp-setup`'s shutdown-switch readers. All
four pass with the bridge in `sdk/`.

Deploy's tests run real `python3` programs through the bridge: one that
imports a module of its own and publishes `kit/hello` (on the bus as the
bridge), its lines on `apps/hello/log` and in `apps/logs`, stopped, started and
removed; one that exits with code 3 every time, started again after 2 s and
then 4 s (`restarting in 2 s` in its kept lines, `last_exit.code` 3); one
removed while it runs (its process gone, its folder gone, its log channel
unadvertised); the limits (a bad name, `..` and absolute paths, an entry not
among the files, bad base64, no files, 6 MiB in two files, nothing made of
any); a bridge without the library refusing a deploy; a bridge binary killed
outright (SIGKILL) whose app outlives it, and a second bridge that ends that
leftover before starting the app again, one app running after, ended with
the second bridge's clean stop; and a pidfile naming a live process of
another start time left alone (5 runs of 5 each). They use a lamp
library of the standard library alone (in the test).

The Reviewer's four on #9447 each have a test with a program that starts a
child which ignores SIGTERM (`family` in the tests): a stop answers
`stopped` only once that child has ended too (it had its 2 s), and a removal
the same; a program that exits by itself leaves no child behind, so runs
never pile up; a bridge killed outright, started again, ends the leftover
program and its child before the app runs again, and its child alone when
the program that started it had already ended; a stop cut short by a bridge
killed in its 2 s is finished by the next bridge, which keeps the app stopped
and says `stopped` only once nothing of it runs (`stopping`, with the old
pid, until then); a bridge started over a deploy cut between putting the old
version aside and moving the new one in runs the new one; and a client
subscribed to the old version's log hears the new version after a redeploy,
on the same channel. Each of the seven failed on the reviewed head
`a23573c398` with these tests put beside it (the bystander's only for the
pidfile's new `boot`), and passes here: the whole suite 3 times, the
end-to-end tests 8 times, nothing left running or in `/tmp` after. Unit
tests check what `reconcile` makes of each place a deploy or removal can be
cut, and that a swap keeps the old version whole until the new one is in
place.

The Reviewer's two on #9447 at `14db07cb23`: a unit test makes the apps'
folder 0500 with a deploy cut between its two renames, and `reconcile` keeps
both whole versions (and puts the new one in place once the folder allows
it); on the reviewed head it deleted both programs. Two end-to-end tests make
an app's process group outlive SIGKILL through a hook of the bridge's
(`test_stick_group`, the tests' only, the Reviewer's fault injection): the
app stays `stopping` with its pid, its stop, start, redeploy and removal fail
and change nothing, and once the group has ended it starts as the start
asked; and a stopped app's leftover from a killed bridge is never said
`stopped` until it has ended. All three failed on the reviewed head with only
the hook added, and pass here (the whole suite 3 times).

The Reviewer's one on #9447 at `aafb3b479d`: a note that can't be read is no
longer taken for one that isn't there. A unit test makes both versions'
notes mode 000 with nothing in the app's place, and `reconcile` keeps both
(the new one goes in once they read again); it also keeps an unreadable one
beside a whole version in place, and a swap keeps the version beside an app
whose own note is unreadable. An end-to-end test puts a whole version with an
unreadable note beside a running app, and a redeploy refuses, writing over
nothing, then goes ahead once it reads. Both failed on the reviewed head (it
deleted both versions; its deploy wrote over the kept one), and pass here
(the whole suite 3 times). An earlier bridge's new version
(`.deploy-<name>-<pid>`) is no longer deleted unread: it is taken as the
app's new version beside it.

The Reviewer's one on #9447 at `7af93e2fe0`: a removal now removes every
version a start would find for the app (its folder, `.deploying-<name>`,
`.replaced-<name>` and an earlier bridge's `.deploy-<name>-<pid>`), each
version's note first, and fails saying why when the apps' folder can't be
read or anything can't be removed, so `removed` never leaves a version a
start would run; a removal also takes what is left of an app that isn't
registered. An end-to-end test seeds a stopped app, a whole new version
beside it and an earlier bridge's whole new version that is to run, removes
the app through the bridge binary and starts the binary again: nothing of it
comes back or runs. It failed on the reviewed head (the earlier bridge's
version came back and ran) and passes here; a unit test checks a removal
takes those versions and no other app's, and fails, its notes gone first,
when the apps' folder refuses it. One more test deploys a
program that does `import pai`, `pai.connect()` and `pai.publish()` with the
real library built in: it runs only when `sdk/python` is there at build time.
It passed here with first/kit-python 16a9db483's `sdk/python` put in place for
the run (57 files built in) and taken out again: not committed on this branch.

## What is left, in order

1. **think/slow** is implemented by Builder #4. `slow::service(&Shared, req)`
   returns admission after trusted Tasks prepare/confirm and keeps a bounded
   independent watcher. `Err(why)` is a `serviceCallFailure`; a missing confirm
   response retains the exact store/task watcher and never resends blindly.
   Final words require the newest matching observation, checked again after
   reading. The separate events contract and remaining physical qualification
   are in [think slow](../guide/think-slow.md). No tool-step words in this cut.
2. **think/fast**: the bridge side is done (one JSON line `{"prompt",
   "system"?}` to `/run/pai-tasks/think.sock`, its one line back). It fails
   `no such socket` until pai-tasks serves that socket (Builder #4).
3. **memory/call** fails at once, `memory isn't open to the kit yet` (the
   coordinator's ruling for this cut): pai-memory's socket is 0600, its own
   user's alone, and a developer-mode way in comes after the hackathon.
   `Sockets::memory` still names the socket for then.
4. **An ARM64 binary for the lamp**: `cargo zigbuild` and zig are not installed
   on this Mac, so none was built here; build it the team's usual way
   (`--release --target aarch64-unknown-linux-gnu.2.36`). Mirror ran against a
   build of `2a8d14e55b` on a real lamp (the coordinator's report).
5. **Product unit.** The optional `pai-bridge` executable ships with
   [pai-bridge.service](../../os/deploy/product/pai-bridge.service).
   The unit requires setup and the developer switch. It sets
   `StateDirectory=pai-bridge` and `PAI_BRIDGE_APPS=/var/lib/pai-bridge/apps`.
6. **Under the product unit,** systemd's control group also stops the apps
   when the bridge stops. Outside systemd the bridge uses its own pidfiles.

## Decisions, and where this differs from DESIGN.md

- `lamp/transforms` and the URDF are not built: dropped from the design on
  2 Dec (Mirror draws the lamp from `body/joint_states`).
- The design's `schema` `{}` is `{"type":"object"}`: Foxglove requires an object
  at a JSON schema's root (the Reviewer's fourth P2 on #9423).
- `think/fast` is a thin call to a configurable socket (the coordinator's
  instruction): the design's first route, pai-tasks' `model.sock`, only pipes
  bytes to pai-cloud's forwarder on `127.0.0.1:7741`, which refuses any request
  without the bearer token kept in a credential file (`docs/cloud.md`, "The
  local token"); the bridge reads no key or token file.
- `think/slow` now uses Tasks’ trusted prepare/confirm and exact observation
  reads. Admission returns `{task_id, store}`; `think/slow/events` carries states
  and the bounded, unverified final answer. Subscribe before calling and match
  both identifiers; no replay. The original Tasks bus stays unchanged. Tool-step
  words are deferred. See [the contract](../guide/think-slow.md) (Builder #4 owns it).
- `voice/say` sends the caller's fields over `{"skill":"bridge"}` (a caller may
  name another skill), adds `"expires_in_ms": 30000` when none is given (the
  voice refuses a say without it; 30 s is pai-control's), and adds `"exact":
  true` to a say with `text` unless the caller gives `exact` (the coordinator's
  ruling: a developer's say is what they wrote, as pai-control does for a
  computer). Not with `cache`, `made`, `turn`, `listen`, `stream` or `task_yes`,
  which the voice refuses beside `exact`. An exact line is rendered straight to
  speech, no model, and does not wait for the voice's 15 s quiet after a turn:
  only while the lamp speaks, someone talks with it, an answer is owed or a
  reminder is said first; it is refused paused or muted (`say::may_play_exact`).
  `"quiet": true` makes it wait for that quiet as a say does; `"exact": false`
  gives the words to the model, under the quiet (15 s at normal priority, 1 s
  from priority 8). The bridge waits for the outcome up to the expiry plus 5
  minutes.
- `actions/call` and `skills/call` fill in `"op":"call"` and `"args":{}` when
  left out and pass every other field as given. `actions/tools` and
  `skills/tools` fail `no such file` without a `tools.json`.
- `robot/socket` reaches only the kit's own stream sockets
  (`Sockets::streams`: those `voice/say`, `actions/call`, `skills/call`,
  `schedule/call`, `eyes/who`, `tasks/call` and `think/fast` call), each
  named exactly; any other path is refused before anything connects (the
  laptop team's read of #9438, 3 Dec: root's helpers, restart, Wi-Fi, keys,
  settings and apps, are hidden from the unit too; the skills manage helper's
  folder stays open for `skills/push`, `skills/list` and `skills/remove`, and
  `robot/socket` refuses its socket all the same). It
  answers `{"lines": [...]}`, each line as JSON or else as a
  string, with `"timed_out": true` when its wait ended after some lines (with
  none, the call fails); it takes `line` (JSON, or a string sent as it is),
  `timeout_ms` (5 s unless given, 10 min at most) and `lines` (the most to read,
  1,000 at most). It does not half-close after sending, since the say socket
  takes a close for the asker gone. Every reply is read through a cap one byte
  past 1 MiB, so a reply over it fails rather than coming back cut.
- The design's `{"error":"no such socket"}` is a `serviceCallFailure` with that
  message (the coordinator's ruling, so every client raises it); a program's
  own `error` replies stay responses.
- Deploy differs from DESIGN.md in four places: the launch is the `runpy`
  bootstrap above, since `python3 -I <entry>` ignores `PYTHONPATH` and leaves
  the app's folder off `sys.path` (the library's own finding, the
  coordinator's ruling); apps live in `/var/lib/pai-bridge/apps` (the kit's
  unit); `apps/deploy` starts the app as well
  (the library calls `apps/start` after it, which then changes nothing); and an
  app stopped with `apps/stop` stays stopped when the bridge starts again.
  `apps/logs` is the library's ask, not in DESIGN.md.
- `memory/call` is in the list but fails `memory isn't open to the kit yet`
  for now (the coordinator's ruling); the design has it as a thin call.
- The camera (`camera/jpeg`) is the eyes' newest `camera/image` frame
  (#10152, the product owner's rule: the eyes alone own the camera and say
  each frame on that topic, and every other program takes its pictures from
  it). The eyes' private still is read no more. At each look, every 200 ms
  while a client holds the feed, the bridge reads the topic's kept message
  (`Bus::latest`: it subscribes to nothing) and takes its frame only if the
  message is not expired, its source is exactly `eyes`, `ImageRef::check`
  passes, its encoding is `jpeg`, it names `camera.jpg` in
  `RUN/pai-eyes-image` (`/run/pai-eyes-image` on a lamp; the message's
  folder and the bridge's compared with every link in them followed, so a
  virtual lamp's `kit-run` link and macOS's `/tmp` still match) and the frame
  was captured no more than 1 s before (its stamp against when it was said, on
  this boot's monotonic clock, as pai-control and the voice judge it). The
  file itself is opened never through a link and never waiting
  (`O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC`), and taken only if it is a regular file
  of at most 512 KiB (pai-control's most), read with a cap, a whole JPEG (a
  start and an end of image) whose frame header says the message's width and
  height, baseline or extended sequential (a progressive one is not a camera
  frame), and written no later than 1 ms after its message was said: a file
  renamed over it since is the next frame, tried again at the next look with
  its own message. Each frame goes once, by its capture stamp, at most 5 a
  second, its timestamp the capture's (never later than its message). These
  are pai-control's checks for its fast stream (`src/camera_topic.rs`, from
  `pai_control::camera_topic`). The eyes say `camera/image` only while the
  camera is open, and remove the file when it closes, which they do for the
  privacy switch.
- Each look holds to the PM's three conditions for the lift (Queue/PR comment
  c7719145864, ruling 2), in this order (`src/feeds.rs`, `look`):
  - **The kit on**, asked before anything else (`KitGate`): the Connect SDK
    switch, validated as pai-control validates it (`pai_msgs::kit`), the
    lamp's own or the file `--kit-flag` names. Off, nothing is read
    (`camera/image`'s message or its file), nothing sent and no mark asked.
    Test: `with_the_kit_off_no_frame_is_opened_or_sent_and_no_mark_asked_until_it_is_on`
    (files opened counted, as pai-control's `Topic::reads`).
  - **Not private**, as pai-control's watch judges it (`feeds::private`,
    from `watch.rs`'s `kept_of` and `lapse`): `voice/privacy`'s kept lease
    says capture is not permitted or the switch is closed, or it was said 1 s
    ago or more by its header's time (a voice that stalled), and the lamp is
    private: nothing is read or sent and the mark is not renewed, so it lapses.
    A lamp whose voice never said a lease (no privacy worker) is not private;
    one that can't be read is. Test:
    `a_private_or_stale_lease_opens_and_sends_nothing_and_no_lease_is_not_private`.
  - **The ring's mark**, as pai-control asks it for a computer's camera
    stream (`feeds::Mark`): `light/mark` (`pai_msgs::RingMark`, declared as
    pai-control declares it, source `bridge`), kind `camera`, claim source
    `bridge:camera`, priority skill, until 2 s on, each second while the feed
    runs; and a frame is read and sent only within 1 s of the ring's
    `light/mark_drawn` for `bridge:camera` (its own source,
    `voice_ring_mark`, on this boot's clock, at or after the first ask). It
    fails closed: the first second is held back while the ring starts
    drawing, and a ring that never says it drew it leaves the camera unread
    and nothing sent while the mark is still asked. Once the last client lets
    go the feed's thread ends within its next look, the mark is asked no more
    and lapses within 2 s. Tests:
    `the_camera_mark_is_asked_each_second_while_subscribed_and_stops_after`,
    `without_the_ring_s_word_nothing_is_opened_or_sent_and_with_it_frames_flow`
    and `a_word_not_the_ring_s_or_not_this_mark_s_is_no_word`.
  The kit and privacy are asked again once a frame is read, before it goes.
- A frame sent is the camera's own, as it made it: the file's bytes, 1280 by
  960 on the product, with no decode or encode. Scaling it to 320 across, as
  the eyes' still was, was the first design and is not done. libjpeg-turbo's
  1/4 decode in the DCT and an encode again took p50 2.49 and 2.21 ms a
  recorded 1280 by 960 frame on the builders' M1 Max (p95 3.21 and 3.13, best
  of 5, load 70 to 112, two recordings of 4,343 and 1,613 frames:
  `docs/verification/eyes-sight-gone-20261215/`, the Mac measurement of the
  path not taken). On the lamp, halving each frame in pai-control cost 41.5%
  of a core against 7.0% passed through (#10547's lamp check), about 15 ms a
  frame, some 5 times the Mac's time; by that ratio the bridge's scaling
  would have cost about 5 to 6 points of a lamp core at its 5 frames a
  second (an estimate; not measured on a lamp). #10547 moved pai-control to
  pass-through at every size, and the bridge, a developer's tool alone, does
  the same.
- What developers lose and gain with it: a frame is about 104 to 136 kB (the
  means of the two recordings,
  `docs/verification/control-camera-topic-20261214/frame-bytes.txt`), where
  320 across was 11 to 17.5 kB, so at 5 a second `camera/jpeg` is about
  0.7 to 0.9 MB/s of base64 to the developer's computer. `pai.thumbnail` decodes
  more data, so it costs more on the developer's side. An agent's
  `"picture": true` gets the full frame. The lamp still reads, base64-encodes
  and sends each frame, now of about 8 to 9 times the bytes, but decodes and
  encodes nothing (not measured on a lamp). A client's 8 MiB queue (below)
  holds about 45 such frames, some 9 s of them.
- What the camera costs in privacy: the product unit no longer hides
  `/run/pai-eyes-image` (`InaccessiblePaths=`, as it had since #10303).
  The unit runs as `pai` and, while Connect SDK is on, runs programs anyone
  on the lamp's network deploys, so it can read every camera frame the eyes
  write while the camera is open, at full size (1280 by 960), where before it
  could read only the eyes' still, 320 across. The bridge itself reads one
  frame only while a client subscribes to `camera/jpeg`, at most 5 a second,
  and sends it as the camera made it, at full size: what any program deployed
  under the unit could read from that folder anyway. The PM ruled yes
  (c7719145864, ruling 2: the kit is fully open and developer
  mode is its only switch), with the three conditions above, and the unit's
  comment says why and names their tests.
- Limits: 64 connections (page loads included), 256 topics, 192
  subscriptions, 128 published channels and 16 calls per client (each until
  its reply is written), 1,024 messages and 8 MiB of topics' messages and
  calls' replies queued per client, 256 per topic's fan-out (a slow client
  loses its own), an 8 MiB WebSocket message (`apps/deploy` carries up to
  5 MiB of files, base64, in one), a 16 KiB request head, a 1 MiB reply, 1 s
  for a body datagram; a ping every 20 s.
- Reviews answered here: the Reviewer's HOLD on #9447 at `7af93e2fe0` (a
  removal leaving an earlier bridge's version a start would run),
  the Reviewer's HOLD on #9447 at `aafb3b479d` (an
  unreadable note taken for no note, so both whole versions deleted),
  the Reviewer's HOLD on #9447 at `14db07cb23` (a
  refused rename in `reconcile` deleting both whole versions; a group not
  proven ended still giving `stopped`, a success or a replacement),
  the Reviewer's HOLD on #9447 at `a23573c398` (an
  app's descendants outliving a stop, a removal, its own exit and a killed
  bridge's recovery; a stop cut short skipping that recovery; a redeploy cut
  short leaving neither version; a redeploy stranding its log's listeners),
  the Reviewer's and Reviewer-three's HOLDs on #9431
  at `1e77fb21b7` (service replies outside the budget, their places let go
  once queued, so a client that never reads could have them pile up; the one
  warning lost to a full queue; a camera test that could pass seeing no
  frame), the Reviewer-lead's HOLD on #9431 at `665d03eba7` (a
  client that stops reading holding up to 1,024 messages, camera frames
  among them; a client naming any file for the camera's frame; the 16 MiB
  message, the uncapped publishers and one client's hold on every feed), the
  Reviewer's HOLD on #9431 at `07f43be4c` (the
  package classification; a queue-full fixture that did not reach a full
  queue on Linux), Reviewer-three's two P2s at `bd4c2a11c` (a kept value
  taken unseen at feed start; a reply cut at 1 MiB), the Reviewer's four on
  #9423 at the same head (the same feed start, a capture stamp that ended the
  camera feed, let-go threads past the cap, schemas without an object root),
  Builder #3's expired kept value, and the coordinator's datagram deadline and
  older-after-kept ordering. Not done (leads from a source audit, not
  findings): `tools.json`'s read on a blocking thread cannot be cut short. (A
  frame path swapped for a FIFO no longer blocks the camera thread: since
  #10152 its file is opened `O_NONBLOCK` and taken only as a regular file.)
- Dependencies: `pai-bus`, `pai-msgs`, `serde`, `serde_json`, `base64` 0.22,
  `tokio` =1.53.1 (its `process` too, for deploy), `tokio-tungstenite` =0.30.0,
  `futures-util` =0.3.34 and `rustix` 1.1 (`process`: a deployed app's group
  signalled with safe calls), all already locked; `Cargo.lock` gained only this
  crate's entry and its dependency list (unchanged by the move to `sdk/`).
  Since #10152 also `libc` 0.2 (`O_NOFOLLOW`, `O_NONBLOCK`: the frame's file
  opened as pai-control opens it) and, for the tests' frames only, the
  dev-dependency `jpeg-encoder` =0.7.1, both already locked for pai-control:
  the lock's change is two names in this crate's list. No code of the crate's
  is unsafe.
  `lamp-ipc` was not needed.
- No `docs/bridge.md` was written (not asked; the design is the contract).
