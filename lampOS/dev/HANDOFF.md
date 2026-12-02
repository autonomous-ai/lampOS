# lampOS dev: handoff (2 Dec 2026, updated 21:31 GMT+7)

The Python library `lamp` and the guide, handed to the team builder `eighth`, who owns the pull
request (#9427) and upkeep from here. Branch `first/kit-python`, from `lamp-voice` 6ec9b1353. The
contract is lampOS/dev's DESIGN (`~/lamp-tools/lamp-sdk/DESIGN.md`, 20:12 version), with the
coordinator's later changes: the name `lamp`, the module-level API, Mirror in the guide, `move`,
and think slow as Builder #4's bridge gives it (#9433, the shape accepted on #9419). The
tutorials are the Tests builder's (#9436); a draft of nine pages, with a runner and a fake bridge
that acts like a lamp, is on the local branch `first/kit-tutorials-draft` (dd4246a6f).

## Done

- `python/`: distribution and module `lamp` 0.1.0, Python 3.10+, one dependency
  (`websockets>=15,<17`), no console script.
  - `src/lamp/wire.py`: Foxglove ws-protocol v1 binary framing.
  - `src/lamp/client.py`: `Lamp`: `topics`, `services`, `listen`, `subscribe`, `latest`,
    `publish`, `call`, `think_fast`, `think_slow`, `move`, `close` and `with`.
  - `src/lamp/__init__.py`: the module is the lamp, rospy-style: `lamp.connect()` (or `$LAMP`)
    makes the default connection the module's functions use; a second `connect()` returns another
    `Lamp` and leaves the default alone.
  - `tests/`: `fake_bridge.py`, the server side written from the spec, which records anything a
    client does against it; 83 tests over every call, the examples, the module and the guide's
    first program.
  - `examples/`: `sitting_nudge.py`, `think_fast.py`, `think_slow.py`, `joint_states.py`.
- `README.md`: the one-page guide: a venv, the install, Mirror, a first program that listens for
  5 seconds, says hello and ends, then every call as a reference.

## Test status

- 83 pytest pass on Python 3.12 with websockets 16.1.1 (`python/.venv`) and on Python 3.10 with
  websockets 15.0.1, the range's floor; repeat runs clean with `-W error`.
- Against Foxglove's own reference server (`foxglove-websocket` 0.1.4): connect, topics, services,
  listen, latest, publish and call all worked.
- Against the real lamp-bridge (`first/kit-bridge`) on a lamp, read-only, through a tunnel:
  connected in 0.02 s; 118 topics with their types, 14 services; `latest` and `listen` on
  `room/presence` (1 a second), `body/joint_states` (12.5 a second), `ears/level`, `camera/jpeg`
  (320 by 240, about 22 KB) and `mic2/audio` (20 ms of 16 kHz S16LE) all read as designed. Nothing
  that speaks, moves or publishes was run on it.
- Fixed with a test each: #9423's two P2s; on #9427, Reviewer-three's two P2s, the Reviewer's two
  P2s (an expired call admitted, in three variants; an event replayed to a later listener), the
  second reader's P2 and P3s, Builder #3's store-reset case (#9418), and Tests' guide fixes.

## Left, in order

1. The calls that speak or move, on a lamp with someone there: `voice/say`, `body/mood`, `move`,
   `think_fast`, and `think_slow` end to end on #9433's bridge.
2. Once the bridge advertises `lamp_kind` on every channel: run a second listener on a kept topic
   on a lamp (it gets the kept value), and one on an event topic (it gets nothing old).
3. A CI job for `lampOS/dev/python` (Python 3.10 and 3.12, `pip install -e '.[test]'`, `pytest`), as
   `lampos-sdk.yml` has for the old SDK: no workflow covers `lampOS/dev` yet.
4. Later, as DESIGN says: `record()` and `replay()`; mDNS (`lamp-xxxx.local` resolves only where
   the computer's own mDNS does). Perhaps `lamp.spin()` for callback-only scripts, as rospy has.

## Decisions and deviations

- **Names:** `think/fast`, `think/slow`, `think_fast`, `think_slow` from DESIGN at 20:12; an
  earlier message's `fast_brain/ask`, `deep_brain/ask` and `ask_deep` were renamed before it.
  The module is `lamp` (the product owner's call): the old SDK takes the import name `lampos`.
- **websockets >=15,<17:** 15.0 is the first whose sync client takes `proxy=None`; 17.x needs
  Python 3.11. Its sync server also runs the fake bridge, so the tests need only pytest.
- **Connecting:** refused unless the server takes the `foxglove.websocket.v1` subprotocol, as a
  browser refuses; never through a proxy (the lamp is on the same network); no compression.
  `connect("host:port")` and `[IPv6]:port` take their own port.
- **Threads:** one reader and one writer per connection, and one per `subscribe()` callback, so a
  callback may call the lamp. Each listener keeps at most `queue_size` (100) messages, dropping
  the oldest and counting them in `.dropped`.
- **Sending (#9423, #9427):** at most 256 data frames and 4,096 control frames wait. A call's
  timeout covers both its wait to be sent and its answer, and a frame whose deadline is spent is
  never queued, room or not. A subscribe still waiting is taken back by its unsubscribe, and a
  full control queue ends the connection with a `NotConnected` that says so.
- **`call()`:** 30 s by default. The bridge's own faults come as `serviceCallFailure` and raise
  `ServiceError`; a program's own answer is returned as it came, a say's being its outcome.
  `think_fast` raises on an `{"error": ...}` answer. Errors name themselves `lamp.UnknownTopic`
  and so on in a traceback.
- **Topics and kept values (#9427):** a topic not advertised yet is waited for 2.5 s (the bridge
  rescans every 2 s), then raises `UnknownTopic` with a "did you mean"; a topic that goes and
  comes back is subscribed again by itself. Only a channel the bridge advertises with
  `"lamp_kind": "latest"` has a kept value: the bridge sends it on subscribing, and a listener or
  callback added to such a topic already listened to here gets the newest message first. An
  `event` topic's past messages are never replayed, nor those of a channel with no `lamp_kind`
  (a bridge before it). `latest()` is None at once for an event topic; for a `latest` one
  listened to here, its newest message at once; else it subscribes and gives what comes first
  within 1 s, or None. Breaking out of a `for` over `listen()` lets its subscription go at the
  topic's next message; a `with` lets go at once. `close()` first sends what was published (up
  to 2 s).
- **`think_slow` (#9433, #9419):** it subscribes to the bridge's `think/slow/events` before
  calling `think/slow` with exactly `{"task"}`, takes `{"task_id": "<string>", "store": <32-hex>}`,
  and follows only events matching both, so another store's task of the same number is never
  its answer. A `working` event's `step` (the lamp's `tasks/step` message, without words) goes to
  `on_step`; `finished` returns its `answer` (untrusted text), or None; `failed` and `stopped`
  raise `ServiceError` with the event's `error`; `needs_input` raises `ServiceError`; `unknown`
  with an `error` raises `ServiceError` saying not to hand it over again, and without one goes
  on. One deadline holds throughout, and `Timeout` leaves the task going on on the lamp. A
  bridge with no `think/slow/events` raises `ServiceError` before anything is handed over. It no
  longer watches `tasks/step` or `tasks/status`, nor reads lamp-tasks itself: the bridge does.
- **`move()`** takes degrees from standing in a move's joint order (head pitch, head roll, base
  yaw, shoulder, elbow; `crates/body/src/moves.rs`) with the body's own signs (the pitch positive
  up, which is fewer counts; the others with more; docs/control.md and lamp-school's `body.ts`).
  It sends `body/mood` whole encoder counts (4,096 a turn), rounded as lamp-school's `toCounts`
  rounds, so a pose is the same counts on Mirror. It checks only the frames' shape; reach, speed,
  length and name are the body's to judge, and a refusal shows on `body/gesture`. Note
  `body/joint_states`' own order differs: `base_yaw`, `shoulder`, `elbow`, `head_roll`,
  `head_pitch`, in radians from each servo's middle.

## Gaps, from the client's side

1. **Steps without words.** #9433's `step` is the lamp's `tasks/step` message, whose words the bus
   keeps off (#9231): `on_step` sees what the agent did, never its arguments or results.
   Builder #4 proposes a developer-only step reader for the words (#9419), not in this cut.
2. **Kept values wait for `lamp_kind`.** Until the bridge advertises it, no later listener gets a
   kept value it missed: only the first subscription to a topic gets one, from the bridge itself.
