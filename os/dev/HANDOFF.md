# lampOS dev: handoff (2 Dec 2026, updated 23:55 GMT+7)

The Python library `lamp`, its command `pai`, deploy's laptop side, and the start page, handed to
the team builder `eighth`, who owns the pull request (#9427) and upkeep from here. Branch
`first/kit-python`, from `lamp-voice` 6ec9b1353. The contract is os/dev's DESIGN
(`~/lamp-tools/lamp-sdk/DESIGN.md`), with the coordinator's changes since. The tutorials are the
Tests builder's (#9436): a draft of nine pages, a runner and a fake bridge that acts like a lamp
is on the local branch `first/kit-tutorials-draft` (dd4246a6f). The concepts page and `pai`'s
reference are Builder #3's.

## Done

- `python/`: the distribution `physical-ai` (never PyPI's `lamp`, another project), imported as
  `lamp`, version 0.1.<n> (`src/pai/_version.py` and `pyproject.toml`, which the bridge reads;
  `tests/test_version.py` fails when the library changes without the next n). Python 3.10+, one
  dependency (`websockets>=15,<17`), commands `pai` and `pai` (the same).
  - `src/pai/client.py`: `Lamp`: `topics`, `services`, `listen`, `subscribe`, `latest`,
    `publish`, `call`, `think_fast`, `think_slow`, `move`, `deploy`, `apps`, `logs`,
    `start_app`, `stop_app`, `remove_app`, `close` and `with`. `src/pai/wire.py`: the framing.
  - `src/pai/__init__.py`: the module is the lamp: `pai.connect()` (with no host,
    `$ROBOT`) makes the default connection the module's functions use.
  - `src/pai/cli.py`: `pai find`, `doctor`, `mirror`, `fake`, `ls`, `echo`, `hz`, `pub`, `call`,
    `fast`, `slow`, `move`, `deploy`, `apps`, `logs`, `start`, `stop`, `rm`; `--lamp` or `ROBOT`,
    `--json` (failures too, as `{"error", "exit"}`); exit 0 ok, 1 the call failed, 2 usage, 3
    can't connect. `python -m pai` too.
  - `vendor/websockets/`: websockets 15.0.1's Python source, from its PyPI sdist (sha256
    82544de0…828dee), with its BSD licence; no C speedups. The bridge embeds it beside
    `src/pai/`, so a program deployed on the lamp (Python 3.11, no websockets) imports `lamp`.
  - `src/pai/testing.py` (0.1.34; the two Mac 3 teams, 3 Dec, built a game and a focus buddy
    against the tests' fake before any lamp): the simulated lamp, in the wheel. `FakeBridge`, the
    server side from the spec, quiet about a plain TCP probe (pai doctor's, pai mirror's: websockets
    said its handshake failed, with a traceback; a request sent and broken is still said);
    `lamp_bridge()` with a lamp's topics and voice/say, body/mood, think/fast (which refuses a
    request without a prompt, as lamp-tasks does, before any model). As the bridge (0.1.35,
    Builder #4's P2s on #9506): a plain publish on a topic declared latest keeps its value
    (client.rs at 9df893894e); a topic a client made goes 10 s after its last publisher left, at
    a 2 s rescan (`unpublished_for`, `rescan`, `rescan_once()`), unless latest, which stays with
    its value (a605cf6700); `record=False` keeps none of what clients send (`pai sim`'s: it
    kept every payload for ever), in `FakeBody` and `FakeAgent` too. `FakeBody` (body/gesture,
    body/limits, expression/state, the lamp's clock), `FakeRing` (the ring's word on each light),
    `FakeAgent` (think slow). It takes a lamp's time (0.1.38; two Mac 3 teams found the fake far
    quicker than a lamp, 3 Dec): a gesture its clip's (`GESTURE_SECONDS`, from crates/body's
    clips), a move its frames' time, a folded lamp's stand first (`STAND_UP_SECONDS`, 6.6 s:
    stretching took 13.1 s), a say 1 s and 0.06 s a character, think slow queued, starting and a
    progress line a second (kind progress, about) before its end; the lamp's clock goes on
    (expression/state every 200 ms); the ring holds one request a source, shows the newest of the
    highest priority, says it on light/drawn (1.2 a second; the person's own light, light/state,
    under it) and light/reached again every 4 s while it shows; body/limits has no gestures and no
    reach, as product lamps today. From 0.1.39 (the cli pages run against pai sim): the body says
    body/joint_states 12.5 a second, whole (name, position, velocity, effort, commanded), a move
    following its frames exactly and a gesture roughly as its clip moves (`GESTURE_MOTION`), a
    folded lamp's arm unfolding as it stands; actions/call serves the executive's light_colour as
    crates/actions answers it (the person's own light, light/state; "My light is blue now.",
    "already", "That is not a colour my light can show.") and refuses any other name ("I can't do
    that."), actions/tools listing it. `fast=True` (on the bridge; its parts follow it) is the quick
    one every unit test uses (the tests' `lamp_bridge`, conftest's too). `pai sim [--port]
    [--fast]` (`pai fake` until the owner, 3 Dec: "sounds weird"; no alias) starts all four until
    Ctrl-C and prints `export ROBOT=127.0.0.1:PORT` (`--json`: `{"lamp"}`); it waits in quarter seconds, since macOS
    may hand Ctrl-C's SIGINT to any of its threads and Python acts on it only when the main
    thread runs (an hour's sleep didn't end). `import pai` never loads it.
  - `tests/`: what the library is tested on, from `pai.testing`, with the bridge's apps/*
    services in `conftest.py`; a deployed program run as the bridge would run it. Kept for what
    loads them from elsewhere: `fake_bridge.py`, a shim (the showcase's and the examples' tests),
    and the fakes' names in `conftest.py` (the tutorials' tests load it by its path).
  - `examples/`: `sitting_nudge.py` (`pai.gesture("stretching")` and `pai.say`, word for
    word), `think_fast.py`, `think_slow.py`, `joint_states.py`.
- `README.md`: the start page, one screen of navigation (the owner's structure, 3 Dec): set up
  (the one install line, the release's wheel on GitHub; Connect SDK; `pai doctor`), how the lamp
  works, Part 1 the `pai` command (tutorials/cli/), Part 2 Python (tutorials/), going further
  (`pai deploy`, `pai sim`, the showcase), how-tos, concepts and reference. `python/README.md`, the
  library's page: the first program (`hello.py`), the calls at a glance, what raises and what
  returns, moves, gestures, light and your own topics. `tests/test_guide.py` runs the start
  page's `pai` lines and install line, and the library page's first program, on the simulated
  lamp, fast.

## Test status

- 386 pytest pass on Python 3.12 with websockets 16.1.1 (`python/.venv`) and on the floor, Python
  3.10 with websockets 15.0.1. The vendored copy runs under Python 3.11, the lamp's.
- Against the real lamp-bridge on a lamp, read-only, through a tunnel: the library (118 topics,
  14 services; presence, joints, air, camera, microphone) and `pai ls`, `echo`, `hz`, `doctor`.
  Nothing that speaks, moves, publishes or deploys was run on it.
- Fixed with a test each: #9423's two P2s; on #9427, Reviewer-three's two P2s, the Reviewer's
  P2s (expired calls admitted; events replayed; the topic wait past a caller's deadline; `pai pub`
  saying "published" for a topic the bus refuses), the second reader's points, Builder #3's
  store-reset case, and Tests' guide fixes.

## Left, in order

1. Deploy end to end on a lamp, once the bridge has its apps/* services: `pai deploy`, `pai apps`,
   `pai logs -f`, a restart, `pai rm`.
2. The calls that speak or move, on a lamp with someone there.
3. A CI job for `os/dev/python` (Python 3.10 and 3.12, `pip install -e '.[test]'`, `pytest`):
   no workflow covers `os/dev` yet.
4. Later, as DESIGN says: `record()` and `replay()`.

## Decisions

- **Names:** `think/fast`, `think/slow`, `think_fast`, `think_slow`; the module `lamp`, the
  command `pai` (the old SDK owns the import name `lampos` and the command `lamp`).
- **Connecting:** only to a server that takes `foxglove.websocket.v1`; never through a proxy; no
  compression; `host:port` and `[IPv6]:port` take their own port.
- **Threads and queues:** one reader and one writer per connection, one thread per `subscribe()`
  callback (so a callback may call the lamp); each listener keeps at most 100 messages. At most
  256 data frames and 4,096 control frames wait; a call's deadline covers its sending and its
  answer, and a frame whose deadline is spent is never queued. A frame that can't go out ends the
  connection, saying why (NotConnected); `pai pub` says "sent" only once its frame has gone out.
- **Helpers (the hackathon team's asks, 3 Dec):** `pai.light(colour, level, seconds=None)` asks
  for the ring on `light/request`, its claim on the lamp's clock (`expression/state`'s stamp),
  asked again every 4 s for 10 s while held, and given back by `release()` or its `with` block
  (a claim until now); it waits 2 s at most for the ring's word, `glow.shown` True on
  `light/reached`, False on `light/outranked` (`outranked_by` its source), None for neither
  (`wait=False` doesn't wait). The ring's words name a source, not a request, so each light is
  its own claim there (0.1.36, Builder #4's P2s on #9506: 0.1.35's record of what each source
  asked could be lost past its bound, and a give-back held up past any wait withdrew the next
  owner's claim), named for its owner (`source=`, else `skill:NAME`), this run's random nonce
  and its number, as `skill:red#3fa9c1-2`, cut to the body's Source bounds (64 bytes, no
  control characters; 0.1.37, Builder #4's P2 on #9506: two processes both said `skill:move`,
  and one's give-back took the other's light): the ring's word, or a give-back however late,
  names that light alone, whatever else runs, and only a word received
  after its request's write (marked as a move's is) counts, `light/reached` only naming its
  light (Reviewer-three's P2 on #9493). `source=` is the light's owner here: a newer light of
  an owner on the same connection is asked for, then the older given back, its renewal in
  flight gone out first. One owner per program: one another open connection of the program
  holds a light of is a ValueError, checked and taken in one step under a lock across the
  program's connections (0.1.35, Builder #4's and Reviewer-three's P2s on #9506: two at once
  both took it); a light that couldn't be asked lets its owner go, or leaves the light it
  would have replaced held. `pai.gesture(name, timeout=)` has one deadline, the body's
  names read within it, and sends nothing past it. `pai.thumbnail(jpeg, w=40, h=30)`: a frame's grey thumbnail
  from its blocks' DC coefficients, pure Python (`src/pai/jpeg.py`, from the team's decoder;
  Pillow's block averages within 3 levels on synthetic fixtures of the camera's shape; 14 ms a
  frame on this Mac, about 35 ms on the lamp); it takes the camera/jpeg message itself, its
  data's base64 text or bytes. Every segment, table and size is checked against the data there
  is, as libjpeg checks them, before anything is made for the picture (the Reviewer's P3 on
  #9479): what it can't decode honestly (progressive, a first scan that isn't every
  coefficient at once, CMYK, YCCK, RGB, 12-bit, a quantisation step of 0, over 16 megapixels,
  a broken file) is a ValueError, never another error or a wrong picture; tested
  on pictures made block by block and on every cut and byte change of six small JPEGs. `think_slow` returns a SlowAnswer, a `str` with `.task_id`
  and `.store`. `pai.deployed()` reads `LAMP_APP`, which the bridge sets for what it runs from
  #9447 (first/kit-deploy) on; under an older bridge it is None on the lamp too. A program's
  moves are named after `LAMP_APP`, else its folder when its file is `main.py`, else its file.
  Each light a program asks for without a source has its own, `skill:NAME`, then
  `skill:NAME#2` and on (the ring keeps one light a source: one glow's release took another's,
  the second reader's P2 on #9479); a light given a source another of the program's holds
  replaces it; a release once a light is over does nothing. `pai --version`.
- **Think fast:** answers as the lamp (the bridge's `think/fast` puts the lamp's character before
  `system`, #9464); `persona=False` (`pai fast --no-persona`) is a plain model call, and the
  field is sent only then, so a bridge from before answers as it did.
- **Calls:** a bridge fault (`serviceCallFailure`) raises `ServiceError`; a program's own answer
  comes back as it came, a say's being its outcome. A call given up (its timeout, Ctrl-C) while
  its request still waits to go out is taken out of the queue, never sent ("it was never sent,
  so nothing was done"). `close()` ends the connection even when interrupted, and again does
  what was left; it always returns, shutting the socket when a lamp that stopped reading leaves
  the writer stuck sending. `publish()` waits 10 s at most for room to go out, and returns once
  its message is queued, not sent; `flush(timeout=10)` (0.1.34, the second Mac 3 team's readback
  found nothing) waits until all sent so far has gone out whole or been taken back (a subscribe
  with its unsubscribe, a call given up: Reviewer-three's P2 on #9506, it waited for ever on
  one taken back), Timeout past it, NotConnected when the connection ended with one unsent:
  what it waits for is the newest frame ever queued, never what is left in a queue that a lost
  connection empties (0.1.37, Reviewer-three's P2 on #9506: a flush that looked just after the
  peer went said all had gone out); nothing confirms the bridge took it. `say()` waits 35 s,
  past the bridge's own 30 s expiry of a line (`pai.say` and `pai call voice/say` too, one
  constant). A `.local` name is looked up IPv4 first (a lamp answers mDNS's A question, not
  AAAA, which stalls 5 s), by the library, `pai find`, `pai doctor` (which says to use the address
  when a lookup is slow) and `pai mirror` (which opens Mirror by the address that answered: a
  browser may find no `.local` name). When every IPv4 address fails, all its addresses are
  tried, IPv6 too, as connecting does; one deadline covers every connection and the handshake.
  A name lookup itself can't be cut short (the first may overrun, as before), but no fallback
  lookup starts once the time is spent, and one that overran is said as it ended: a name that
  doesn't resolve as that (on a Mac an unanswered name fails after about 5 s, past doctor's 3),
  with the label fix, and addresses found too late as found and never tried, with the address
  to use, in the library, `pai find`, `doctor` and `mirror` alike (the second reader's P2 on
  #9468). Mirror's address writes an IPv6 zone `%25`, as RFC 6874 has it. `think_slow` fails ("lost track of task N") if any of its events were lost for
  room, never waiting on an end it can't see.
- **Topics:** a topic not advertised yet is waited for (listen first, then start
  the publisher): without a timeout until it comes, a name near one there said once as a
  warning (the RC1 developer's run: an app listening for a teammate's topic crash-looped); with
  one, up to it, never past `seconds`, then UnknownTopic. A name no topic can have (a space, a
  capital) is a ValueError at once. Only a `"lamp_kind": "latest"` channel has a kept value,
  which every listener gets first; an event's past messages are never replayed. `publish`
  keeps the bus's name rule (`crates/bus/src/name.rs`) before sending; `latest=True`
  (`pai pub --latest`) advertises a topic it makes as `lamp_kind` latest (#9491), so programs
  share a state, the default an event; a topic programs made goes about 10 s after none
  publishes it. `pai pub` says "sent", since nothing confirms a message; a refusal the bridge
  states in a status fails it (exit 1).
- **think_slow (#9433):** subscribes to `think/slow/events` first, matches both `task_id` and
  `store`, returns `finished`'s answer, raises `ServiceError` for failed, stopped, needs_input and
  unknown with an error, and holds one deadline throughout. `on_state(state, seconds)` says each
  state as it changes (queued, starting, working) and every 10 s it stays one; `pai slow` prints
  them. A progress step (Builder #4's #9464: `kind` progress, `about` the agent's untrusted
  words) prints its words, every control or format character made a space and cut at 200
  characters; `--json` keeps them whole. `pai.say(text, retries=1)` says words exactly, again once after 2 s only when refused as
  "not rendered".
- **move:** degrees from standing in a move's joint order, converted to the body's counts and
  signs exactly as lamp-school's `toCounts` does. What the body asks of every move (name, 40 to
  1,000 ms steps, 1.5 to 10 s, standing at both ends) is checked first. Where `body/limits`
  gives a joint's move `reach` (#9484: counts each side of standing, what a move sent is held
  to), a frame past it is refused before sending (ValueError, naming the joint and the
  degrees); a frame that drives a joint past its least or most is a warning, and a lamp at
  rest outside a joint's window (folded) is no warning. It waits by default (`wait=False` only
  sends), as `pai move` and `pai call body/mood` with a gesture do (`--no-wait` not): the body's
  word on `body/gesture`, `over` returns, `dropped` raises `ServiceError` with its `reason`
  first (#9484: plain words on every drop and end), else its `why`, `asleep` said with the
  skill that holds the nights (`expression/state`'s `asleep`, `expression/sleep_claim`); only
  with neither, for a move, that its name may be one past the body's 64, said as a maybe.
  `pai.gesture(name)` plays one of the body's own, as its `body/limits` names them (#9484),
  else the six (`GESTURES`), refusing another at once with the name near it; one sent anyway
  is dropped at once, "not a gesture this body has". A program's moves are named after
  `LAMP_APP` on the lamp, else its folder when its file is `main.py`, else its file (`move`
  for `pai`), never anew each run: the body keeps 64 names until it restarts. The body's events
  carry no request id, so the reader numbers each message as it receives it (before it does
  anything with it), and the writer marks the request's write with that count, just before and
  just after: events numbered before
  the first mark are an earlier send's and left out; nothing is erased. A `dropped` from the
  first mark on fails it as the body said; a `began`/`over` between the marks (as it was written,
  or before the writer looked again) makes it "not sure whether NAME played", never played; an
  `over` counts only after a `began` since; a message lost for room since the write fails it
  too. Waiting for the second mark, and the reach reads, keep to the move's own timeout.
  `priority` (idle, skill, conversation, safety, person) and `source` (1 to 64 bytes, no
  character Rust's `is_control` calls a control) go to the body as its arbitration reads them;
  `pai move --priority/--source` too. A wait with a source takes no event that names another
  source. Why a move dropped is read within the move's own time.
- **The owner's walk through the guide (0.1.48, 3 Dec evening):** `pai.think_fast(..., say=True)` and
  `pai fast --say` have the lamp say the answer, word for word through voice/say, once it is had
  (a say not made is a warning in the library, exit 1 in pai); by default nothing is said.
  `pai.think_slow(..., say=True)` and `pai slow --say` send think/slow's `say: true` (#9418's
  {task, say?} contract: the lamp says the finished answer as its task news does, at a quiet
  moment with someone there), only when asked; a bridge from before it refuses the field
  ("expected {task: string}") before handing anything over, and the task goes again as
  {task}, its lamp saying the answer anyway; `pai slow` notes that a lamp from before the 3 Dec
  evening build says it, --say or not. pai sim's agent takes `say` and keeps each in
  `FakeAgent.says`. A command that takes nothing else takes the lamp plainly (`pai doctor
  lamp-340d`: doctor, mirror, ls, apps, skill ls, as find and forward did), two lamps said a
  usage error. `pai skill ls` says in a line that it lists skills pushed from a laptop, not the
  lamp's own. `pai call skills`, a group, lists its services and how to call one. `pai doctor` on
  a Mac under tmux or SSH (TMUX, SSH_CONNECTION, SSH_TTY) with No route to host gives the SSH
  tunnel (`ssh -N -L 8765:127.0.0.1:8765 <user>@<lamp address>`, then ROBOT=127.0.0.1:8765); the
  tests run as a shell under neither.
- **pai sim as a lamp, and #9566's holds (0.1.49, 3 Dec night):** the simulated body refuses a move
  past the product's reach (counts each side of standing: yaw 250, shoulder and elbow 350, head
  roll and pitch 200; `PRODUCT_REACH`, crates/body moves::FARTHEST), dropped as it is read in the
  body's words (`a move this body cannot play: move "far": frame 1 takes joint 2 341 counts,
  farther than 250, this lamp's yaw reach (--reach)`). pai sim runs a deployed program as
  `python -I -S` with only the lamp library (lamp and its websockets, linked into `.python`) on
  its path, site's `exit()` put back. `pai skill` on pai sim says it runs no Physical Skills. Its
  pages have one Content-Type. Its actions/call serves the light's seven functions in the
  executive's words (light.rs), and actions/tools lists them. A forked process keeps what the
  library holds per process (`client._Process`: the run's nonce, lights' numbers, connections,
  the owner and default locks) apart, found by pid where used, never in a fork callback: its
  lights take claims of their own; a parent's connection used there raises NotConnected saying
  whose it is, `closed` is True there and `close()` only lets go of its socket's descriptor; its
  `pai.connect()` makes its own default. Silent think slow sends `say: false`; refused by a
  bridge's old parser ("expected {task: string}", exactly), it goes again as {task}, a
  `pai.LampWarning` (in pai slow, a first `note:` line or `{"note"}`) said before; nothing else
  is resent. The tunnel hint keeps the lamp's own port.
- **The simulated lamp in 3D (0.1.50, 3 Dec night):** the wheel carries Mirror's pages as
  `pai/mirror`, copied from `dev/mirror/dist` at build time (`setup.py`), not kept in `src/pai`,
  which the bridge builds into every lamp. `pai sim` serves them unless `--mirror DIR`, so
  `pai mirror` shows the lamp in 3D with no clone. Its body says `body/joint_states` 12.5 times a
  second, moving through each gesture and move. A Mirror change takes a new library version.
- **Mac 3 test drivers (0.1.50, 3 Dec night):** pai sim's body drops a gesture it doesn't have, with
  the body's reason. Its voice refuses a say as the voice does: exactly one of note, text, from,
  sound, clip, recording and cue; text 1 to 900 bytes. Its bridge answers an unknown channel, a
  subscription id in use and an unknown service in lamp-bridge's words. `pai echo --seconds` ends
  after that long. `pai sim --drop` drops every gesture and move, to test a program's
  `except pai.ServiceError`.
- **Deploy takes this library along (0.1.46, build 17853's bridge carries 0.1.23):** when the
  lamp's library (serverInfo's `library_version`, else its /pip/ wheel's name, as `pai doctor`
  reads it) is older than this one, `pai.deploy` and `pai deploy` send this library's package and
  the websockets it runs on (their .py files, about 1 MB) in the program's folder, which the
  bridge's BOOT puts on sys.path before its own library (`sys.path[:0] = [app, lib]`, since
  the bridge's first apps, 2 Dec), so the program imports them; not with a program that has a `lamp` or
  `websockets` folder of its own, nor past 5 MiB, and `pai deploy` says which in one line. A lamp
  that says nothing of its library (pai sim) gets the program alone.
- **Deploy:** `pai.deploy(path, name=None, entry=None)` sends a file, or a folder's plain files
  (not hidden ones, `__pycache__`, `.pyc`, links or pipes), each read once with the 5 MiB counted
  in the bytes read, as `{name, entry, files: {path: base64}}` to `apps/deploy`, then
  `apps/start`; `timeout` is each answer's, from when the files have gone out. The name is the
  file's or folder's, as a-z, 0-9 and -; the entry the file itself, or `main.py`. The bridge
  (#9447) starts a program again only after a failure: an exit 0 is `finished`, said as done
  by `pai deploy`, `pai start` and `pai apps`; `always=True` (`pai deploy --always`) sends
  `restart: "always"`, and only then (a bridge before it restarts every program). The bridge
  starts a program as it deploys it and answers with its status: `apps/start` follows only an
  answer that doesn't say it started (0.1.40: asked anyway, a program that had already finished,
  the guide's own hello.py, could run twice).
  `pai.logs(name)` gives the bridge's kept lines (`apps/logs`, the last 200), and with
  `follow=True` each new one after: it listens first (waiting for a channel just made) and only
  then asks for the kept lines, and a kept line's own live copy, come before or after, is given
  once (an overlap of the kept lines, ended by the first line newer than them). `pai logs` the
  same with `-f`, marking `[stderr]` and `[bridge]` lines. `pai deploy` and `pai start` say the
  state the bridge answered: a program not running (a spawn that failed, one that exited at
  once) fails them (exit 1), with its last exit and `see pai logs NAME`.

- **0.1.41 (#9506's P3s, from the Reviewer-lead and Fifth, 3 Dec):** the JPEG decoder refuses
  an AC run past a block's 63rd coefficient ("an AC run past the block's end"), as it promises
  for every broken file, where it decoded a wrong picture; and every function of the module has
  its Lamp method's words, gesture, flush and features too (their `__doc__` was None). On this
  line, as #9506's own build stays the published 0.1.37.
- **The later queue (0.1.40, the owner, 3 Dec):** `pai.run(main)` runs a program's main and
  exits as it returns, 130 on Ctrl-C without a traceback, the module's connection closed either
  way (the looping examples use it; the tutorials' looping programs are the Tests builder's to
  change). `pai forward [lamp] [--port]`: the lamp's bridge on 127.0.0.1, bytes carried both ways
  with the standard library only, for Python a Mac keeps from the network (under tmux, SSH or
  an agent), until Ctrl-C; it prints `export ROBOT=127.0.0.1:PORT`. `pai.features()` and
  `pai doctor --features`: what the bridge says it does in serverInfo's metadata `features`
  (from the parked first/kit-python-5-parked), each said, what a page leans on that it doesn't
  noted; None, "an older bridge", until the bridge says them. `think_slow(..., wait=False)`
  returns a SlowTask at once, followed on a thread: `.status()` (queued, starting, working, then
  its end), `.answer(timeout)`, `.done`; no cancel, as the bridge's think/slow has none and
  lamp-tasks' cancel holds only before the hand-over. `pai pub` on a topic it makes, without
  `--latest`, says that a listener who comes later won't get the message, and its help says
  `--latest` keeps it for them (the Mac 1 team's missed one-shot). `pai sim` takes `pai deploy`:
  `pai.testing.SimApps` serves apps/deploy, start, stop, remove, list and logs as
  dev/bridge/src/apps.rs does (its name rule, 5 MiB, plain relative paths, the entry among the
  files, restart on-failure or always, the last 200 lines, a failed program again after 1 s
  doubling to 30 s, a finished one kept so), each
  program run for real as `python -I -u` with ROBOT the simulated lamp's and LAMP_APP its name,
  its lines and the bridge's on apps/<name>/log, all ended with the simulated lamp. However a
  program ends (a stop, a removal, a redeploy, the simulated lamp's end or its own exit), all of
  its process group ends with it, as the bridge's end_group: SIGTERM, SIGKILL 2 s later to what
  is left, and it is stopped or finished, or started again, only once none of the group is left;
  some of it outliving SIGKILL keeps it stopping, and a stop, start, redeploy or removal fails,
  saying so (0.1.45, Tests' P2 on #9519: a child that ignored SIGTERM outlived `pai stop`). The
  reflex tutorial (05), the showcase's four looping programs and cli.md's heartbeat run under
  `pai.run(main)`; the tutorials' tests run main in place.
- **Physical Skills (0.1.41, #9467):** `pai skill check|push|ls|rm` and `pai.skills`
  (`check_skill`, `push_skill`, `list_skills`, `remove_skill`), in modules of their own
  (`skills.py`, `skill_cli.py`) with one registration in `cli.py`. A folder's files are read
  once, here (512 files, 1 MiB), and sent to the bridge's `skills/check` and `skills/push`,
  which run the lamp's own `lamp-skills check` and its manage helper; `ls` lists only what the
  kit pushed, with why under its table for one the lamp doesn't load now. The lamp takes them
  only while the kit is on (Connect SDK), says so plainly otherwise, and `pai sim` has no
  skills/* services yet: Part 2's pages need a real lamp.
- **Find and doctor:** `pai find lamp-1a2b` resolves the label's name and tries the port (the lamp
  announces no mDNS service in this release); with no name, `--lamp`/`ROBOT`, else avahi's cache
  on Linux. `pai doctor` compares this library's version with the lamp's (serverInfo
  `metadata.library_version`, with `library` its distribution; else the wheel named at `/pip/`)
  and, to upgrade, the install line of the lamp's version, its release's wheel on GitHub; it notes, without failing, a lamp asleep, asked to stand low (`body/stand_asked`
  under 100) or folded, a hand the body feels (`body/hand` pushed: moves dropped until it lets
  go), and whether think fast runs (a `think/fast` call of `{}`, no prompt: the bridge passes it
  on as it came, and lamp-tasks' think socket refuses it, `invalid_request`, before any model is
  asked; the bridge says "no such socket" when that socket isn't there). Both try
  every address a name resolves to, in turn, as connecting does; `pai find` says an address
  given once. `pai mirror` exits 3 only for a name that doesn't resolve: where Python can't
  reach the lamp (macOS's Local Network allows each app on its own) it gives the page by
  address all the same, with why and the fix. The Local Network fix is the start page's words:
  quit the app and open it again; a new tab or window isn't enough. `--lamp` takes Mirror's
  own address too, `http://host:8765/`. Ctrl-C stopping a one-shot command exits 130
  ("interrupted before it finished"), `pai echo --once` too; a stream ends quietly. `--json` is
  JSON Lines, one document a line: `--version` too, a failed `find` its error objects, and a
  command line argparse refuses `{"error", "exit"}`. `pai call voice/say` fails (exit 1) a say
  the lamp didn't make (dropped, refused, muted, expired), its answer printed first. A closed
  port's fix is the one way to turn the kit on, the app's Connect SDK (the owner, 3 Dec: the
  lamp → `</>` → Connect SDK; `sudo lamp-setup kit on` is an organiser's fallback). The first program connects to `ROBOT`, as the guide's step 2 exports it,
  and says its hello word for word (`pai.say`).
- **Streams reconnect:** `pai echo`, `pai hz` and `pai logs -f` connect again when the connection is
  lost (a bridge restart), after 0.5 s growing to 10 s, saying "reconnected", and listen on,
  never past their own bounds (`--seconds`, `--once`'s one wait, `--timeout`): past them, exit
  3. After a reconnect, `pai logs -f` leaves out only the kept lines it said already (by stream,
  time and text, the last 256), a run at their start; every other line is said, in order. One-shot commands still fail at once (exit
  3), and so does the library: its own reconnect (listen, subscribe) is left to do.

## For the bridge's author

1. **`python3 -I <entry>` can't import `lamp`:** `-I` ignores every `PYTHON*` variable, so the
   `PYTHONPATH` DESIGN gives is never read, and it leaves the program's own folder off
   `sys.path`, so a program of several files can't import its own modules either. What works,
   still isolated (`test_a_deployed_program_needs_no_host_and_reaches_its_lamp`):
   `python3 -I -c "import runpy, sys; sys.path[:0] = [APP, LAMP_SRC, VENDOR]; runpy.run_path('main.py', run_name='__main__')"`,
   with the program's folder as cwd and `ROBOT=127.0.0.1:8765`.
2. **A log line's shape:** `pai logs` reads `{"stream", "line", "ts"}` (a plain string works too),
   and `apps/logs` `{name}` → `{lines}` for the kept tail (done on first/kit-deploy).
3. **The library's version in serverInfo:** done in the bridge's `src/version.rs`: metadata
   `library` (the distribution) and `library_version` (`[project]` of `dev/python/pyproject.toml`),
   also on `GET /version`. `pai doctor` reads them first, then an earlier draft's `lamp_library`,
   then the wheel's name at `/pip/`.
4. **Steps without words:** `on_step` sees what the agent did, never its arguments or results:
   the bus keeps them off (#9231).
