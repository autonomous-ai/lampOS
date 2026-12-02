# lampOS dev: handoff (2 Dec 2026, updated 23:10 GMT+7)

The Python library `lamp`, its command `lm`, deploy's laptop side, and the start page, handed to
the team builder `eighth`, who owns the pull request (#9427) and upkeep from here. Branch
`first/kit-python`, from `lamp-voice` 6ec9b1353. The contract is lampOS/dev's DESIGN
(`~/lamp-tools/lamp-sdk/DESIGN.md`), with the coordinator's changes since. The tutorials are the
Tests builder's (#9436): a draft of nine pages, a runner and a fake bridge that acts like a lamp
is on the local branch `first/kit-tutorials-draft` (dd4246a6f). The concepts page and `lm`'s
reference are Builder #3's.

## Done

- `python/`: distribution and module `lamp` 0.1.0, Python 3.10+, one dependency
  (`websockets>=15,<17`), commands `lm` and `lampctl` (the same).
  - `src/lamp/client.py`: `Lamp`: `topics`, `services`, `listen`, `subscribe`, `latest`,
    `publish`, `call`, `think_fast`, `think_slow`, `move`, `deploy`, `apps`, `logs`,
    `start_app`, `stop_app`, `remove_app`, `close` and `with`. `src/lamp/wire.py`: the framing.
  - `src/lamp/__init__.py`: the module is the lamp, rospy-style: `lamp.connect()` (with no host,
    `$LAMP`) makes the default connection the module's functions use.
  - `src/lamp/cli.py`: `lm find`, `doctor`, `mirror`, `ls`, `echo`, `hz`, `pub`, `call`, `fast`,
    `slow`, `move`, `deploy`, `apps`, `logs`, `start`, `stop`, `rm`; `--lamp` or `LAMP`,
    `--json`; exit 0 ok, 1 the call failed, 2 usage, 3 can't connect. `python -m lamp` too.
  - `vendor/websockets/`: websockets 15.0.1's Python source, from its PyPI sdist (sha256
    82544de0…828dee), with its BSD licence; no C speedups. The bridge embeds it beside
    `src/lamp/`, so a program deployed on the lamp (Python 3.11, no websockets) imports `lamp`.
  - `tests/`: `fake_bridge.py`, the server side from the spec, with the bridge's apps/* services
    in `conftest.py`; 122 tests, including a deployed program run as the bridge would run it.
  - `examples/`: `sitting_nudge.py`, `think_fast.py`, `think_slow.py`, `joint_states.py`.
- `README.md`: the start page: install, `lm find`, a nod at the first command, `lm doctor`,
  Mirror and `lm`, a 10-line first program, think and move; every `$ lm` line checked.

## Test status

- 122 pytest pass on Python 3.12 with websockets 16.1.1 (`python/.venv`); the floor run is Python
  3.10 with websockets 15.0.1. The vendored copy runs under Python 3.11, the lamp's.
- Against the real lamp-bridge on a lamp, read-only, through a tunnel: the library (118 topics,
  14 services; presence, joints, air, camera, microphone) and `lm ls`, `echo`, `hz`, `doctor`.
  Nothing that speaks, moves, publishes or deploys was run on it.
- Fixed with a test each: #9423's two P2s; on #9427, Reviewer-three's two P2s, the Reviewer's
  P2s (expired calls admitted; events replayed; the topic wait past a caller's deadline; `lm pub`
  saying "published" for a topic the bus refuses), the second reader's points, Builder #3's
  store-reset case, and Tests' guide fixes.

## Left, in order

1. Deploy end to end on a lamp, once the bridge has its apps/* services: `lm deploy`, `lm apps`,
   `lm logs -f`, a restart, `lm rm`.
2. The calls that speak or move, on a lamp with someone there.
3. A CI job for `lampOS/dev/python` (Python 3.10 and 3.12, `pip install -e '.[test]'`, `pytest`):
   no workflow covers `lampOS/dev` yet.
4. Later, as DESIGN says: `record()` and `replay()`.

## Decisions

- **Names:** `think/fast`, `think/slow`, `think_fast`, `think_slow`; the module `lamp`, the
  command `lm` (the old SDK owns the import name `lampos` and the command `lamp`).
- **Connecting:** only to a server that takes `foxglove.websocket.v1`; never through a proxy; no
  compression; `host:port` and `[IPv6]:port` take their own port.
- **Threads and queues:** one reader and one writer per connection, one thread per `subscribe()`
  callback (so a callback may call the lamp); each listener keeps at most 100 messages. At most
  256 data frames and 4,096 control frames wait; a call's deadline covers its sending and its
  answer, and a frame whose deadline is spent is never queued. A frame that can't go out ends the
  connection, saying why (NotConnected); `lm pub` says "sent" only once its frame has gone out.
- **Calls:** a bridge fault (`serviceCallFailure`) raises `ServiceError`; a program's own answer
  comes back as it came, a say's being its outcome.
- **Topics:** a topic not advertised yet is waited for up to the caller's timeout (ROS's habit:
  listen first, then start the publisher), or 2.5 s without one, never past `seconds`. Only a `"lamp_kind": "latest"` channel has a kept value, which every listener gets
  first; an event's past messages are never replayed. `publish` keeps the bus's name rule
  (`crates/bus/src/name.rs`, ROS's) before sending, and `lm pub` says "sent", since nothing
  confirms a message; a refusal the bridge states in a status fails it (exit 1).
- **think_slow (#9433):** subscribes to `think/slow/events` first, matches both `task_id` and
  `store`, returns `finished`'s answer, raises `ServiceError` for failed, stopped, needs_input and
  unknown with an error, and holds one deadline throughout.
- **move:** degrees from standing in a move's joint order, converted to the body's counts and
  signs exactly as lamp-school's `toCounts` does; the body judges reach and speed.
- **Deploy:** `lamp.deploy(path, name=None, entry=None)` sends a file, or a folder's plain files
  (not hidden ones, `__pycache__`, `.pyc`, links or pipes), each read once with the 5 MiB counted
  in the bytes read, as `{name, entry, files: {path: base64}}` to `apps/deploy`, then
  `apps/start`; `timeout` is each answer's, from when the files have gone out. The name is the
  file's or folder's, as a-z, 0-9 and -; the entry the file itself, or `main.py`.
  `lamp.logs(name)` gives the bridge's kept lines (`apps/logs`, the last 200), and with
  `follow=True` each new one after, never one twice; `lm logs` the same with `-f`, marking
  `[stderr]` and `[bridge]` lines.

## For the bridge's author

1. **`python3 -I <entry>` can't import `lamp`:** `-I` ignores every `PYTHON*` variable, so the
   `PYTHONPATH` DESIGN gives is never read, and it leaves the program's own folder off
   `sys.path`, so a program of several files can't import its own modules either. What works,
   still isolated (`test_a_deployed_program_needs_no_host_and_reaches_its_lamp`):
   `python3 -I -c "import runpy, sys; sys.path[:0] = [APP, LAMP_SRC, VENDOR]; runpy.run_path('main.py', run_name='__main__')"`,
   with the program's folder as cwd and `LAMP=127.0.0.1:8765`.
2. **A log line's shape:** `lm logs` reads `{"stream", "line", "ts"}` (a plain string works too),
   and `apps/logs` `{name}` → `{lines}` for the kept tail (done on first/kit-deploy).
3. **Steps without words:** `on_step` sees what the agent did, never its arguments or results:
   the bus keeps them off (#9231).
