# lampOS dev: handoff (2 Dec 2026, 20:36 GMT+7)

The Python library `lamp` and the guide, handed to the team builder `eighth`, who owns the pull
request and upkeep from here. Branch `first/kit-python`, from `lamp-voice` 6ec9b1353. The contract
is lampOS/dev's DESIGN (`~/lamp-tools/lamp-sdk/DESIGN.md`, 20:12 version), with the coordinator's
later changes: the name `lamp`, the module-level API, Mirror in the guide.

## Done

- `python/`: distribution and module `lamp` 0.1.0, Python 3.10+, one dependency
  (`websockets==16.1.1`), no console script.
  - `src/lamp/wire.py`: Foxglove ws-protocol v1 binary framing.
  - `src/lamp/client.py`: `Lamp`: `topics`, `services`, `listen`, `subscribe`, `latest`,
    `publish`, `call`, `think_fast`, `think_slow`, `move`, `close` and `with`.
  - `src/lamp/__init__.py`: the module is the lamp, rospy-style: `lamp.connect()` (or `$LAMP`)
    makes the default connection the module's functions use; a second `connect()` returns another
    `Lamp` and leaves the default alone.
  - `tests/`: `fake_bridge.py`, the server side written from the spec, which records anything a
    client does against it; 65 tests over every call, the examples and the module.
  - `examples/`: `sitting_nudge.py`, `think_fast.py`, `think_slow.py`, `joint_states.py`.
- `README.md`: the one-page guide.

## Test status

- 65 pytest pass on Python 3.12 (`python/.venv`); the 57 before `move` also on 3.10 and 3.11,
  and 12 of 12 repeat runs clean with `-W error`.
- Against Foxglove's own reference server (`foxglove-websocket` 0.1.4): connect, topics, services,
  listen, latest, publish and call all worked.
- Reviewer-three's two P2s on #9423 are fixed, each with a test (`test_backpressure.py`).
- Not tried yet: the real lamp-bridge, a real lamp, Mirror.

## Left, in order

1. The guide's one line for developer mode and the bridge, once lamp-bridge ships.
2. The suite's calls against the real lamp-bridge, then on a lamp: topics and types, the kept value
   first, a client publish on the bus, every DESIGN service, `camera/jpeg` frames within the
   64 MiB message bound, and `think_slow` end to end.
3. Settle with the bridge's author where `think/slow`'s answer comes from (gap 1 below).
4. A CI job for `lampOS/dev/python` (Python 3.10 and 3.12, `pip install -e '.[test]'`, `pytest`), as
   `lampos-sdk.yml` has for the old SDK: no workflow covers `lampOS/dev` yet.
5. Later, as DESIGN says: `record()` and `replay()`; mDNS (`lamp-xxxx.local` resolves only where
   the computer's own mDNS does). Perhaps `lamp.spin()` for callback-only scripts, as rospy has.

## Decisions and deviations

- **Names:** `think/fast`, `think/slow`, `think_fast`, `think_slow` from DESIGN at 20:12; an
  earlier message's `fast_brain/ask`, `deep_brain/ask` and `ask_deep` were renamed before it.
  The module is `lamp` (the product owner's call): the old SDK takes the import name `lampos`.
- **websockets 16.1.1** (2026-07-17): the newest that runs on Python 3.10 (17.x needs 3.11). Its
  sync server also runs the fake bridge, so the tests need only pytest.
- **Connecting:** refused unless the server takes the `foxglove.websocket.v1` subprotocol, as a
  browser refuses; never through a proxy (the lamp is on the same network); no compression.
- **Threads:** one reader and one writer per connection, and one per `subscribe()` callback, so a
  callback may call the lamp. Each listener keeps at most `queue_size` (100) messages, dropping
  the oldest and counting them in `.dropped`.
- **Sending (#9423):** at most 256 data frames and 4,096 control frames wait. A call's timeout
  covers both its wait to be sent and its answer. A subscribe still waiting is taken back by its
  unsubscribe, and a full control queue ends the connection with a `NotConnected` that says so.
- **`call()`:** 30 s by default; the bridge's `serviceCallFailure` raises `ServiceError`; an
  `{"error": ...}` answer (DESIGN's missing socket) is returned as it came, but `think_fast`
  raises on it.
- **Topics:** an unknown topic or service raises at once with a "did you mean"; a topic that
  goes and comes back is subscribed again by itself. `latest()` gives the newest message of a
  topic listened to, else subscribes and gives the first within 1 s (the kept value comes first),
  else None. Breaking out of a `for` over `listen()` lets its subscription go at the topic's next
  message; a `with` lets go at once. `close()` first sends what was published (up to 2 s).
- **`think_slow`** follows `tasks/step` and `tasks/status` (fields from
  `crates/msgs/src/tasks.rs`). Each step of its task but step 0 goes to `on_step`, and it ends at
  the task's `settled` entry. The answer is that entry's `answer` or `result` if there is one,
  else the last `reply` step's `result`, else lamp-tasks' own (`tasks/call`: `get_task`, then
  `get_observation`'s `data.answer` of the newest observation, as #9400 reads it). `failed` and
  `stopped` raise `ServiceError`, `needs_input` returns the agent's words, and a timeout raises
  `Timeout` while the task goes on.
- **`move()`** takes degrees from standing in a move's joint order (head pitch, head roll, base
  yaw, shoulder, elbow; `crates/body/src/moves.rs`) with the body's own signs (the pitch positive
  up, which is fewer counts; the others with more; docs/control.md and lamp-school's `body.ts`).
  It sends `body/mood` whole encoder counts (4,096 a turn), rounded as lamp-school's `toCounts`
  rounds, so a pose is the same counts on Mirror. It checks only the frames' shape; reach, speed,
  length and name are the body's to judge, and a refusal shows on `body/gesture`.

## DESIGN gaps, from the client's side

1. **Where `think/slow`'s answer comes from.** The bus carries no step words (#9211, #9231),
   `TaskSettled` has no answer, and #9400 (open) fetches it with `get_observation` for lamp-control
   alone. The client reads the three places above; the third works only if `tasks/call` reaches
   lamp-tasks' public `request.sock`.
2. **Early steps can be missed.** `tasks/step` exists only after a lamp's first step, and the
   bridge rescans every 2 s, so a first `think_slow` may miss its first steps. The bridge could
   advertise `tasks/step` and `tasks/status` from its start.
3. **Errors as answers.** A missing socket answers `{"error": ...}` as a normal response;
   `serviceCallFailure` would raise `ServiceError` in every client.
4. **No bus kind on a channel.** `latest()` can't tell a kept value from a live message, so on
   an event topic it may return the next message.
5. **No store with the task.** `think/slow` answers `task_id` alone, while steps carry
   `store_id`; after a store is made again, a task number alone may name another store's task.
