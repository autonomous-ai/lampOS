# Work through the bridge

The kit opens a WebSocket on the robot's bridge (normally port 8765)
using `foxglove.websocket.v1`. Keep it on a trusted network. A program
uses the names the bridge advertises, without opening local bus sockets.

```sh
pai ls
pai echo room/presence --once
pai pub demo/status '{"phase":"ready"}' --latest
pai echo demo/status --once
```

- **Latest** topics keep a value. Read `room/presence` with `pai.latest`.
  An absent value is unknown. `someone: false` is nobody now; to act on a
  leaving, wait for `nobody_s` 20 or more after someone, since `someone` can
  end 5 s after a person turns away.
- **Event** topics such as `ears/sudden` have no backlog. Start a listener
  first. Close it with a context manager or close the subscription you created.
- **Publishing** uses an event by default. Choose `latest=True` for state.
  Keep one kind per topic and use a name your program owns. A temporary
  topic can disappear after its publisher leaves. `flush` waits for outgoing
  messages, not for a subscriber to act on them.

```python
import pai

with pai.connect():
    pai.publish("demo/status", {"phase": "ready"}, latest=True)
    pai.flush()
    print(pai.latest("demo/status"))
```

Check [topic schemas](https://github.com/autonomous-ai/physical-ai/blob/main/sdk/reference/topics.md)
for kind, units and fields. For other languages, see the
[wire guide](https://github.com/autonomous-ai/physical-ai/blob/main/sdk/reference/wire.md).
Use the new channel and service IDs from each connection's `advertise`
and `advertiseServices` messages. A channel ID is local to a connection.
