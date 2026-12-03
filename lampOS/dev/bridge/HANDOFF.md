# lamp-bridge: hand-off (2 Dec 2026)

`lamp-bridge` (this crate, `lampOS/dev/bridge`, binary `lamp-bridge`) serves the
lamp's bus topics and service sockets over Foxglove's WebSocket protocol
(`foxglove.websocket.v1`, JSON) and Mirror, the kit's viewer, both on port 8765,
every interface, fully open (no pairing, grant or filter: the product owner's
decision). All kit code lives under `lampOS/dev/`, away from the old SDK (the
product owner's rule). The contract is the developer kit's design,
`~/lamp-tools/lamp-sdk/DESIGN.md` (outside the repo); the code's own summary is
`src/lib.rs`. Branch `first/kit-bridge`, from `lamp-voice`. The team builder
`nine` owns the pull request and upkeep from here.

## Run it

    lamp-bridge [--port 8765] [--bind 0.0.0.0] [--bus-root DIR] [--run DIR] [--think-fast SOCKET] [--apps DIR]

Build it with `LAMP_BRIDGE_COMMIT=<commit>` to name the commit it is built from;
without, a build in a git checkout names its `HEAD`, and one outside git says
`unknown` (`/version`, below).

`--bus-root` defaults to `LAMP_BUS_ROOT`, else `/run/lampos-bus`. `--run` (default
`/run`) is where the lamp's runtime folders are: every service socket and the
eyes' sight file are found under it as the product's units name them (so a
simulator's folder works too). `--think-fast` (or `LAMP_BRIDGE_THINK_FAST`)
names think/fast's socket. `--apps` (or `LAMP_BRIDGE_APPS`) is where deployed
apps live, `/var/lib/lampos-bridge/apps` unless said: the kit's unit (#9438)
gives the bridge `StateDirectory=lampos-bridge` and sets that variable, and the
bridge makes the folder itself, mode 0700, on first use when it is missing.
SIGTERM or SIGINT stops it: the apps calls under way first (up to 1 s), then
its apps, each app's whole process group (SIGTERM, SIGKILL 2 s later to what is
left), then its bus sockets, within a second. Run as user `lampos` (bus group), as the
design says.

## What is done

- **Channels**: every bus topic (`Bus::topics`), read again every 2 s; schema
  name the declared type or `json`; schema `{"type":"object"}` (any object:
  Foxglove requires a JSON schema's root to be an object; a payload that is not
  an object is still sent as it is). Each channel also says `lamp_kind`, an
  extra field a Foxglove client ignores: `latest` or `event` as the topic's bus
  declaration says, `unknown` when it is undeclared, so a client never replays
  an old event to a new listener (the library's HOLD on #9427). A channel id
  stays with its topic, type and kind; a change of either is a new channel.
  Bridge-made (both `lamp_kind` `event`): `camera/jpeg`
  (`foxglove.CompressedImage` with Foxglove's own JSON schema, base64 JPEG) and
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
  client, so one client never holds every feed. Mirror subscribes on demand
  (#9490): a topic while its row is open, the camera while its pane is
  (it subscribed to every topic before: 118 on a lamp on 2 Dec; the bus
  could name about 141). The 256 holds exactly: a feed's thread counts until it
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
  nothing). The declaration stays with the topic on the bus (lamp-bus has no
  undeclare), so the other kind asked later is refused. A topic that was the
  lamp's is never declared here, so none of its programs is refused over a
  client's kind; one asked without `lamp_kind` stays undeclared. Each
  `clientMessageData` must be JSON
  and is published with the monotonic clock stamped, its publisher reading
  the topic's subscribers again before each message (lamp-bus otherwise goes
  on with those it read up to 200 ms before): a message a client sends after
  the bridge took on any client's subscribe reaches that subscriber (rc2's
  tutorial 04 lost one `listen` in twenty). A topic no channel had is
  advertised to every client at its first message, the bus read at once
  (reads one at a time, in order), not at the next 2 s read: tutorial 04's
  `listen` begins a median 24 ms after its first publish (200 runs here;
  0.8 to 1.8 s on a lamp before). Any topic but
  `camera/image`, the eyes' own (what it names is a file the bridge reads),
  refused; at most 128 channels per client.
- **Client topics go away** (the rc1 developer run: a lamp went from 118 to
  145 topics in an hour of tutorials): a topic a client brings onto the bus
  (none there before its `advertise`) is a channel while a client publishes
  on it and for 10 s after the last one stops (`Config::unpublished_for`, past
  an app's first restarts: unadvertised, or gone); then it is left out of the
  channels, `unadvertise` to every client, though the bus still lists it, until
  a client advertises it again. One declared `latest` never goes: a
  program's state keeps its channel and kept value (a tester's `lm pub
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
- **Services** (ids 1 to 20, in this order): `voice/say`, `body/mood`,
  `body/gaze`, `actions/call`, `actions/tools`, `skills/call`, `skills/tools`,
  `schedule/call`, `memory/call` (closed in this cut, below), `eyes/who`,
  `tasks/call` (lamp-tasks'
  `request.sock`), `think/fast`, `think/slow`, `lamp/socket`, and deploy's
  `apps/deploy`, `apps/start`, `apps/stop`, `apps/remove`, `apps/list`,
  `apps/logs` (below), each with
  `{"type":"object"}` both ways. Socket paths: `src/services.rs`,
  `Sockets::under`, checked against `deploy/product`. What the program answers
  is the response, its own `error` included (a say the voice refused). When the
  bridge itself cannot carry the call it fails as Foxglove's
  `serviceCallFailure` (`{op, serviceId, callId, message}`), so every client
  raises it: `no such socket`, `permission denied: PATH`, `nobody answers on
  PATH`, no reply in time, a body socket whose queue stays full for 1 s, a reply
  over 1 MiB (`the reply is over 1048576 bytes`; one of exactly 1 MiB comes
  whole), a `lamp/socket` wait that ends with no line, a request it cannot send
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
    app's folder, `LAMP=127.0.0.1:<the bridge's port>` and `LAMP_APP=<name>`
    (so a program can tell it is deployed), in a process group of its own; BOOT puts the app's folder and then the library on `sys.path` and
    runs the entry as `__main__` (`runpy`), the folders and entry as arguments,
    never in the code. The library is `dev/python/src/lamp/` and
    `dev/python/vendor/websockets/` (first/kit-python, websockets 15.0.1 with its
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
- **The library from the lamp itself** (`src/pip.rs`): a laptop installs the
  lamp library from the lamp, offline and in under a second (0.6 s here), with

      pip install --no-index --find-links http://lamp-xxxx.local:8765/pip/ --trusted-host lamp-xxxx.local --upgrade lampos-kit

  `GET /pip/` is a page of the two wheels for `--find-links` (with that line,
  the lamp named as the request's `Host` gave it); `/pip/simple/`,
  `/pip/simple/lampos-kit/` and `/pip/simple/websockets/` are a PEP 503 simple index
  of the same (`--index-url http://…:8765/pip/simple/`). The wheels are made in
  memory at the first ask from the library built in for deploy, and kept:
  `lampos_kit-<version>-py3-none-any.whl` (the distribution `lampos-kit`,
  imported as `lamp`) of `dev/python/src/lamp/` with `METADATA`
  (name, version, summary, licence, `Requires-Python`, `Requires-Dist:
  websockets>=15,<17` and the source URL, all read from
  `dev/python/pyproject.toml`, built in beside it), `WHEEL`, `entry_points.txt`
  (`lm` and `lampctl`, as `[project.scripts]` has them) and `RECORD` (each
  file's sha256 and size); `websockets-15.0.1-py3-none-any.whl` of
  `vendor/websockets/` with its BSD licence in its dist-info. Zips of stored
  entries written by hand (CRC-32 by hand, sha256 by `sha2`, already locked),
  every entry dated 1980-01-01 so the same files make the same bytes; each
  link carries the wheel's `#sha256=`, which pip checks. Without the library
  built in, `/pip/` answers 404 `the lamp library isn't built into this
  bridge`. Why the line has two more flags than a plain `--find-links`:
  `--trusted-host`, since pip ignores a plain-HTTP page from any host but
  loopback (`The repository located at lamp-test.local is not a trusted or
  secure host and is being ignored`, then `No matching distribution found`);
  and `--no-index`, so PyPI is never asked and the install is offline. PyPI
  has an unrelated project named `lamp`, 0.2.1 (`pip index versions lamp`
  lists 0.2.1, 0.2.0, 0.1.0.post1, 0.1.0), which pip took over the kit's
  0.1.0 whenever PyPI was in reach: the distribution is named `lampos-kit`
  for that (first/kit-python).
- **Versions** (`src/version.rs`, for `lm doctor` and the developer agents,
  RD-12): `serverInfo`'s `metadata` has, beside `bus_root`, `bridge_version`
  (the crate's, the workspace's `0.1.0`), `bridge_commit` (`LAMP_BRIDGE_COMMIT`
  at build time, else git's `HEAD` to 10 hex digits, else `unknown`; `build.rs`
  reads git again after a checkout or a commit), and with the library built in
  `library` and `library_version`, its distribution's name and version as
  `dev/python/pyproject.toml` gives them at build time: `lm doctor` says from
  them which GitHub release line of the library matches the lamp. Every value
  a string, as Foxglove's metadata is; a Foxglove client passes the extras by.
  `GET /version` answers the same fields as JSON (`application/json`), e.g.
  `{"bridge_commit":"a48690e17f","bridge_version":"0.1.0","library":"lampos-kit","library_version":"0.1.32"}`.
  The startup line names them too: `lamp-bridge 0.1.0 (a48690e17f): serving …`.
- **HTTP on the same port**: a plain GET serves Mirror's files, embedded from
  `lampOS/dev/mirror/dist/` at build time (`build.rs`, `include_bytes!`; `/` is
  `index.html`; types by extension; `Cache-Control: no-cache`, no CORS header);
  with no `dev/mirror/dist/`, `/` is a one-line placeholder page. A WebSocket
  upgrade gets the protocol, `Sec-WebSocket-Protocol: foxglove.websocket.v1`
  said back when offered (browsers require it). The bridge takes browser
  connections only from its own pages and local tools (`src/origin.rs`): an
  upgrade with no `Origin` (`lm`, the Python library, Foxglove's desktop app)
  is always taken; one with an `Origin` only when it is the bridge's own page
  (the address the connection reached, or the machine's host name or `.local`
  name, at the bridge's port: Mirror by address or by name) or on loopback
  (`localhost`, `127.0.0.0/8`, `::1`, any port: the simulator, a tunnel). Any
  other is answered 403 before the upgrade. Build Mirror before the bridge: its files
  are taken at build time; `build.rs` watches `dev/` until Mirror's folder is
  there, so its arrival rebuilds the list. Checked by building with a stand-in
  `dev/mirror/dist/` of two files (both embedded and served with their types)
  and again without it (the placeholder).

## What builds and passes (this Mac, macOS x86_64, Rust 1.96.0, offline)

    CARGO_TARGET_DIR=$HOME/lamp-tools/targets/kit-bridge
    cargo build --offline --locked -p lamp-bridge                            # ok
    cargo clippy --offline --locked -p lamp-bridge --all-targets -- -D warnings   # ok
    cargo clippy --offline -p lamp-bridge --all-targets --target aarch64-unknown-linux-gnu -- -D warnings   # ok (check only, not linked)
    cargo test --offline --locked -p lamp-bridge                             # 60 unit + 2 cli + 51 end-to-end + 1 reference-examples, all pass (with think slow)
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
`think/fast`, `think/slow` failing while Tasks is not there, `memory/call`
closed; failures for a
silent socket, a missing
`path`, a request that is not an object and a missing `tools.json`; a reply of
exactly 1 MiB whole and one over it failed (text and JSON); a body socket whose
queue is full to a fresh sender (filled sender by sender until a new one is
refused at once: on Linux one sender's own buffer runs out first, which is why
the first version of this test passed on the Mac and failed on the ARM64
runner, the Reviewer's HOLD on #9431) failed within its deadline, three calls
one after another and seventeen at once, while another call still answers;
`camera/jpeg` from a sight file (base64 decodes to the JPEG);
`think/slow/events`; a plain GET of `/` and a 404. The tungstenite client
refuses a server that does not say the subprotocol back, so that is checked
too. The unit tests add: a value published as a feed starts given once and
after the kept one (20 rounds), an expired kept value not given, nothing at or
below the kept count following it, capture stamps no clock can hold (1e30,
`f64::MAX`) falling back to the file's time, the most feeds held exactly while
let-go threads end (4 held, the fifth refused, 4 other topics waiting for
places, never more than 4 threads), a let-go feed taken back, and every
channel's and service's schema an object at its root. At the last head the
unit and end-to-end tests each passed 10 runs of 10 in a row (the feed tests
40 of 40 after the move to `dev/`). The queue-full fixture's Linux behaviour is
reasoned from the kernel's rules here, not run: the ARM64 runner is its
check. A first version of the take-back test failed 4 runs
in 20 while four other crates compiled beside it: it held its topic again in
the very moment a let-go thread was ending, which the most rightly refuses; it
now waits for that place to come free.

The wheels' tests: `pyproject.toml` read as TOML says (comments, arrays over
lines, literal strings, escapes; no version refused), CRC-32 against its check
value, both wheels unzipped by their central directory with every CRC and
size checked, their files, `METADATA`, `entry_points.txt` and every `RECORD`
line's hash, the same bytes twice, and the pages (`/pip/` with or without its
slash, the simple index, a name normalised as PEP 503 says, 404s, no wheels
made for any other path). End to end: the page read over the port, the
wheel's bytes matching its link's sha256, `HEAD`, the simple page, and 404
without the library. With real pip 25.0.1 on this Mac, against a bridge
binary with first/kit-python `836d95399a`'s `dev/python` built in (put in
place for the run, not committed): a fresh Python 3.12 venv installed both
wheels with the line above in 0.6 s, `lm --help` and `lampctl --help` ran,
`import lamp, websockets.sync.client` worked, `pip check` was clean, and
`--upgrade` again said already satisfied; a fresh Python 3.15 venv installed
from the simple index; and pip's own code, with only `lamp-test.local`
resolved to this machine, ignored the page without `--trusted-host` and
installed with it. The whole suite also passed with that library built in
(the real-library deploy test with it).

The census tests that read every crate now read the kit's Rust crates under
`dev/` too (those with a `Cargo.toml`, so not `dev/python` or Mirror's files):
`lamp-msgs`' `lamp_did_stays_home`, `lamp-ears`' `body_sounds_stay_home`,
`lamp-update`'s scratch paths and `lamp-setup`'s shutdown-switch readers. All
four pass with the bridge in `dev/`.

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
program that does `import lamp`, `lamp.connect()` and `lamp.publish()` with the
real library built in: it runs only when `dev/python` is there at build time.
It passed here with first/kit-python 16a9db483's `dev/python` put in place for
the run (57 files built in) and taken out again: not committed on this branch.

## What is left, in order

1. **think/slow** is implemented by Builder #4. `slow::service(&Shared, req)`
   returns admission after trusted Tasks prepare/confirm and keeps a bounded
   independent watcher. `Err(why)` is a `serviceCallFailure`; a missing confirm
   response retains the exact store/task watcher and never resends blindly.
   Final words require the newest matching observation, checked again after
   reading. The separate events contract and remaining physical qualification
   are in [think slow](../think-slow.md). No tool-step words in this cut.
2. **think/fast**: the bridge side is done (one JSON line `{"prompt",
   "system"?}` to `/run/lampos-tasks/think.sock`, its one line back). With
   Tasks enabled and `LAMP_TASKS_THINK=on`, lamp-tasks serves
   `/run/lampos-tasks/think.sock` (`crates/tasks/src/think.rs`); otherwise the
   call fails `no such socket`.
3. **memory/call** fails at once, `memory isn't open to the kit yet` (the
   coordinator's ruling for this cut): lamp-memory's socket is 0600, its own
   user's alone, and a developer-mode way in comes after the hackathon.
   `Sockets::memory` still names the socket for then.
4. **An ARM64 binary for the lamp**: `cargo zigbuild` and zig are not installed
   on this Mac, so none was built here; build it the team's usual way
   (`--release --target aarch64-unknown-linux-gnu.2.36`). Mirror ran against a
   build of `2a8d14e55b` on a real lamp (the coordinator's report).
5. **The product unit**: `deploy/product/lamp-bridge.service` exists, gated
   by the developer setting (it starts only with the lamp's `developer.conf`
   there) and `LAMP_BRIDGE=on` (its `ExecCondition`; off unless set), with
   `StateDirectory=lampos-bridge` and
   `LAMP_BRIDGE_APPS=/var/lib/lampos-bridge/apps` (#9438). `docs/switches.md`
   has its row, and the product reset wipes `/var/lib/lampos-bridge`.
6. **Under the product unit,** systemd's control-group kill also ends a killed
   bridge's apps; the bridge's own pidfiles (above) do it without systemd.
   `lamp-bridge` is optional in `deploy/package-binaries.json`: carried when
   built.

## Decisions, and where this differs from DESIGN.md

- `lamp/transforms` and the URDF are not built: dropped from the design on
  2 Dec (Mirror draws the lamp from `body/joint_states`).
- The design's `schema` `{}` is `{"type":"object"}`: Foxglove requires an object
  at a JSON schema's root (the Reviewer's fourth P2 on #9423).
- `think/fast` is a thin call to a configurable socket (the coordinator's
  instruction): the design's first route, lamp-tasks' `model.sock`, only pipes
  bytes to lamp-cloud's forwarder on `127.0.0.1:7741`, which refuses any request
  without the bearer token kept in a credential file (`docs/cloud.md`, "The
  local token"); the bridge reads no key or token file.
- `think/slow` now uses Tasks’ trusted prepare/confirm and exact observation
  reads. Admission returns `{task_id, store}`; `think/slow/events` carries states
  and the bounded, unverified final answer. Subscribe before calling and match
  both identifiers; no replay. The original Tasks bus stays unchanged. Tool-step
  words are deferred. See [the contract](../think-slow.md) (Builder #4 owns it).
- `voice/say` sends the caller's fields over `{"skill":"bridge"}` (a caller may
  name another skill), adds `"expires_in_ms": 30000` when none is given (the
  voice refuses a say without it; 30 s is lamp-control's), and adds `"exact":
  true` to a say with `text` unless the caller gives `exact` (the coordinator's
  ruling: a developer's say is what they wrote, as lamp-control does for a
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
- `lamp/socket` answers `{"lines": [...]}`, each line as JSON or else as a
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
  coordinator's ruling); apps live in `/var/lib/lampos-bridge/apps` (the kit's
  unit), not `/var/lib/lampos-dev/apps`; `apps/deploy` starts the app as well
  (the library calls `apps/start` after it, which then changes nothing); and an
  app stopped with `apps/stop` stays stopped when the bridge starts again.
  `apps/logs` is the library's ask, not in DESIGN.md.
- The install line adds `--no-index` and `--trusted-host` to the coordinator's
  `pip install --find-links http://lamp-xxxx.local:8765/pip/ --upgrade lamp`
  (FT-4), now `--upgrade lampos-kit`: without the first, PyPI is asked (its
  unrelated `lamp` 0.2.1 won while the kit had that name); without the
  second, pip ignores the lamp's page (both shown above with real pip).
- `memory/call` is in the list but fails `memory isn't open to the kit yet`
  for now (the coordinator's ruling); the design has it as a thin call.
- The camera reads the file `camera/image` names while its kept value is
  current and `jpeg`, and only when that file is in the eyes' own runtime
  folder, `/run/lampos-eyes` (every link followed: none out of it), else
  `/run/lampos-eyes/sight.jpg` (the eyes' and lamp-control's); each new frame once, at most 5 a second, only a whole JPEG
  (start and end markers) under 2 s old and at most 256 KiB, as lamp-control
  reads it, read through the opened file with a cap. A capture stamp is taken
  only when it is a time the clock can hold (else the file's time), so no stamp
  can end the shared camera feed. The bridge adds no privacy gate of its own
  (fully open): the eyes remove the file when the camera closes, which they do
  for the privacy switch.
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
  findings): a frame path swapped for a FIFO could block the camera thread's
  open; `tools.json`'s read on a blocking thread cannot be cut short.
- Dependencies: `lamp-bus`, `lamp-msgs`, `serde`, `serde_json`, `sha2` (the
  workspace's, for the wheels' hashes), `base64` 0.22,
  `tokio` =1.53.1 (its `process` too, for deploy), `tokio-tungstenite` =0.30.0,
  `futures-util` =0.3.34 and `rustix` 1.1 (`process`: a deployed app's group
  signalled with safe calls), all already locked; `Cargo.lock` gained only this
  crate's entry and its dependency list (unchanged by the move to `dev/`).
  `lamp-ipc` was not needed.
- No `docs/bridge.md` was written (not asked; the design is the contract).
