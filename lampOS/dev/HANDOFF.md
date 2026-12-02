# lampOS dev: handoff (2 Dec 2026, updated 21:2x GMT+7)

The Python library `lamp` and the guide, handed to the team builder `eighth`, who owns the pull
request (#9427) and upkeep from here. Branch `first/kit-python`, from `lamp-voice` 6ec9b1353. The
contract is lampOS/dev's DESIGN (`~/lamp-tools/lamp-sdk/DESIGN.md`, 20:12 version), with the
coordinator's later changes: the name `lamp`, the module-level API, Mirror in the guide, `move`.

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
    client does against it; 87 tests over every call, the examples, the module and the tutorials.
  - `examples/`: `sitting_nudge.py`, `think_fast.py`, `think_slow.py`, `joint_states.py`.
- `README.md`: the one-page guide.
- `tutorials/`: nine step-by-step tutorials in the shape of ROS 2's beginner ones (goal,
  background, prerequisites, numbered tasks with the exact code and output, summary, next steps),
  with Mirror in turtlesim's and rqt's place. `tests/test_tutorials.py` runs every page's Python
  session against a fake bridge that acts like a lamp, and checks each output on the pages that
  speak, move or publish. The read-only pages (1, 2 and 7) ran on a real lamp too, by hand:
  `python tests/tutorial_runner.py <host:port>` prints their transcript from a lamp, and keeps no
  camera frame.

## Test status

- 87 pytest pass on Python 3.12 with websockets 16.1.1 (`python/.venv`) and on Python 3.10 with
  websockets 15.0.1, the range's floor; repeat runs clean with `-W error`.
- Against Foxglove's own reference server (`foxglove-websocket` 0.1.4): connect, topics, services,
  listen, latest, publish and call all worked.
- Against the real lamp-bridge (`first/kit-bridge`) on a lamp, read-only, through a tunnel:
  connected in 0.02 s; 118 topics with their types, 14 services; `latest`, `listen` on
  `room/presence` (1 a second), `body/joint_states` (12.5 a second), `ears/level`, `camera/jpeg`
  (320 by 240, about 22 KB) and `mic2/audio` (20 ms of 16 kHz S16LE) all read as designed. Nothing
  that speaks, moves or publishes was run on it.
- Fixed with a test each: #9423's two P2s; on #9427, Reviewer-three's two P2s (a second listener's
  kept value, think_slow's deadline), the Reviewer's P2 (an expired call admitted, three
  variants), the second reader's P2 and P3s, and Builder #3's store-reset case (#9418).

## Left, in order

1. Tutorial 10, recording and playback, once `record()` and `replay()` exist.
2. The calls that speak or move, on a lamp with someone there: `voice/say`, `body/mood`, `move`,
   `think_fast`, `think_slow` end to end once Builder #4's `think/slow` lands (#9419).
3. When #9419 lands: follow `think/slow/events` too, matching on both `task_id` and `store`.
4. A CI job for `lampOS/dev/python` (Python 3.10 and 3.12, `pip install -e '.[test]'`, `pytest`), as
   `lampos-sdk.yml` has for the old SDK: no workflow covers `lampOS/dev` yet.
5. Later, as DESIGN says: `record()` and `replay()`; mDNS (`lamp-xxxx.local` resolves only where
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
- **`call()`:** 30 s by default. The bridge's own faults come as `serviceCallFailure` (the bridge
  sends it since `b60396292c`) and raise `ServiceError`; a program's own answer is returned as it
  came, a say's being its outcome. `think_fast` raises on an `{"error": ...}` answer.
- **Topics:** a topic not advertised yet is waited for 2.5 s (the bridge rescans every 2 s), then
  raises `UnknownTopic` with a "did you mean"; a topic that goes and comes back is subscribed again
  by itself. Every listener and callback gets the topic's kept value first: the bridge sends it on
  subscribing, and a listener added to a topic already listened to here gets the newest message
  the connection has had. `latest()` gives that newest message, else subscribes and gives the
  first within 1 s, else None. Breaking out of a `for` over `listen()` lets its subscription go at
  the topic's next message; a `with` lets go at once. `close()` first sends what was published
  (up to 2 s).
- **`think_slow`** follows `tasks/step` and `tasks/status` (fields from
  `crates/msgs/src/tasks.rs`). Each step of its task but step 0 goes to `on_step`, and it ends at
  the task's `settled` entry. The answer is that entry's `answer` or `result` if there is one,
  else the last `reply` step's `result`, else lamp-tasks' own (`tasks/call`: `get_task`, then
  `get_observation`'s `data.answer` of the newest observation, as #9400 reads it). A reply step
  without words (the bus keeps them off, #9231) sends it to lamp-tasks at once; with no reply step
  it waits up to 1 s for one. The caller's deadline holds through all of it. The task's store is
  kept from start to finish (`think/slow`'s `store`, #9419, else its settled status), and a read
  from another store raises `ServiceError`, never answers. `failed` and `stopped` raise
  `ServiceError`, `needs_input` returns the agent's words, and a timeout raises `Timeout` while
  the task goes on.
- **`move()`** takes degrees from standing in a move's joint order (head pitch, head roll, base
  yaw, shoulder, elbow; `crates/body/src/moves.rs`) with the body's own signs (the pitch positive
  up, which is fewer counts; the others with more; docs/control.md and lamp-school's `body.ts`).
  It sends `body/mood` whole encoder counts (4,096 a turn), rounded as lamp-school's `toCounts`
  rounds, so a pose is the same counts on Mirror. It checks only the frames' shape; reach, speed,
  length and name are the body's to judge, and a refusal shows on `body/gesture`. Note
  `body/joint_states`' own order differs: `base_yaw`, `shoulder`, `elbow`, `head_roll`,
  `head_pitch`, in radians from each servo's middle.

## DESIGN gaps, from the client's side

1. **Where `think/slow`'s answer comes from.** The bus carries no step words (#9211, #9231),
   `TaskSettled` has no answer, and #9400 (open) fetches it with `get_observation` for lamp-control
   alone. The client reads the three places above; the third works only if `tasks/call` reaches
   lamp-tasks' public `request.sock`. #9419's `think/slow/events` may settle it.
2. **Early steps can be missed.** `tasks/step` exists only after a lamp's first step, and the
   bridge rescans every 2 s, so a first `think_slow` may miss its first steps. The bridge could
   advertise `tasks/step` and `tasks/status` from its start.
3. **No bus kind on a channel.** The client can't tell a kept value from a live message, so on an
   event topic a second listener or `latest()` gets the newest message the connection has had.
