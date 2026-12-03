# An app with the ROS-style interface, from dev to ship

The SDK has two ways to talk to a lamp, and one pairing, one set of grants and one road to the Store for both:

| | the original interface | the ROS-style interface |
|---|---|---|
| import | `from lampos import Lamp` (async) | `import lampos.ros as lamp` (sync, the kit's calls) |
| what you call | ops (`say`, `gesture`, `light`...) and events (`person.arrived`...) | topics and services by name: `lamp.listen("room/presence")`, `lamp.call("voice/say", {...})` |
| a computer | `lamp pair`, then `Lamp.connect()` | the same pairing, then `lamp.connect()` |
| an installed app | `Lamp.connect_app()` | `lamp.connect_app()` |
| manifest grants | the door's grants | the same, plus **`bus`** |

Both can be used in one app. The door is the same ([docs/ros-door.md](ros-door.md)): what a program may read or do is what its grants allow, never more.

## From the first line to the Store

1. **Pair once** (a lamp or a virtual lamp): `lamp pair CODE --pin PIN --host HOST`, with the grants the program will use, **including `bus`** (the owner ticks it in the app, as for `camera`). `lamp fake` is a fake lamp already paired.
2. **Write it.** A kit program ports with one line changed:

   ```python
   import lampos.ros as lamp          # was: import lamp

   lamp.connect()                     # the one paired lamp (or lamp.connect("lamp-xxxx.local"), or LAMP)
   for presence in lamp.listen("room/presence"):
       if presence["someone"]:
           lamp.call("body/mood", {"gesture": "nod", "source": "skill:hello", "priority": "skill"})
   ```
   Explore what this pairing may use: `lamp ls`, `lamp echo room/presence`, `lamp call voice/say '{"text":"Hi"}'`.
3. **Try it** on `lamp fake`, then on the virtual lamp, then on your own lamp: the same program, the same pairing.
4. **Make it an app.** An app folder (`app.json`, `src/<name>/...`) whose manifest names `bus` and the grants of the topics and services it uses (`look` for `room/presence`, `body` for `body/mood`, ...). It connects with `lamp.connect_app()`; its grants are the manifest's. A topic it has no grant for is not listed, as on a computer.
5. **Check and pack**: `lamp app check FOLDER`, `lamp app pack FOLDER`: the same checker as any app.
6. **Push to your own lamp**: `lamp app push FOLDER` (needs the `skills` grant on the pairing); it runs on the lamp, no computer needed.
7. **The Store**: `lamp login`, `lamp app submit`: reviewed and signed like any app. The reviewer sees `bus` in the manifest and the topics it needs.

## What differs from the kit (read before you port)

- Pairing first; the owner decides the grants, and `bus` is one of them.
- No `deploy`, `apps`, `logs`, no Mirror page: apps are pushed and installed as above.
- **Publish only under `app/<id>/` or `demo/`** (names `a-z`, `0-9`, `_`, 96 bytes at most): the kit's tutorial 04 publishes `tutorial/hello/...`, which our door refuses (a status error naming the rule; nothing comes back), so rename it to `demo/hello/...`. The same goes for the kit's showcase `focus-buddy` (`focus/state`, `focus/start`) and `clap-light`, which publishes `light/command`, an actuator topic: ask the light by a service instead (`lamp.light(...)`).
- Actuators are reached by services (`body/mood`, `light/request`, `voice/say`), which keep leases, rate limits, quiet hours and the safety engine.
- Our sensors speak by edge; the layer gives each topic a latest value and a once-a-second repeat for the few state topics a kit loop polls. A field the lamp does not have is left out; `lamp.topics()` says which.
- Never available, whatever the grant: transcripts, face prints, names, memory.
