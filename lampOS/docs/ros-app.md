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

1. **Pair once**: `lamp pair CODE --pin PIN --host HOST`. The owner chooses the grants when they make the code (in the app): ask them to tick `bus`, and the grants of the topics you use (`look`, `body`, `light`, `speak`, ...). `lamp hello` shows what the pairing holds. A real lamp must run with the ROS layer on (`LAMP_CONTROL_ROS=on`, off by default), else `ros` is refused `off`; the virtual lamp has it on and gives `bus` to the pairing it prints.
   *No lamp yet?* `lamp fake --ros` is a fake lamp with the layer on, paired at once with every grant, `bus` included: with the same `LAMPOS_HOME`, `lamp hello` says `grants ... bus`, `lamp ls` lists its topics and services, `lamp echo room/presence` prints `someone: true`, `lamp call voice/say '{"text":"Hi"}'` answers `outcome: spoken`. For tests, `FakeLamp(ros=True, grants=[...])` (`lampos.testing`) is the same fake with the grants you choose.
2. **Write it.** A kit program ports with one line changed:

   ```python
   import lampos.ros as lamp          # was: import lamp

   lamp.connect()                     # the one paired lamp (or lamp.connect("lamp-xxxx.local"), or LAMP)
   for presence in lamp.listen("room/presence"):
       if presence["someone"]:
           lamp.call("body/mood", {"gesture": "nod", "source": "skill:hello", "priority": "skill"})
   ```
   Explore what this pairing may use: `lamp ls`, `lamp echo room/presence`, `lamp call voice/say '{"text":"Hi"}'`.
3. **Try it** on the fake above, then on your own lamp: the same program, the same pairing. (On the virtual lamp the ROS layer is on and its `pair` gives `bus` with body, light, speak, speech, look, hear, sound, air, device, notes and skills: `lamp pair` with the line it prints, then `lamp ls` just works. It gives no `agent`, `camera`, `microphone` or `speaker`, so `think/fast`, `think/slow` and `camera/jpeg` are not listed until you ask: `pair --grants body,light,look,bus,agent`. On a real lamp the owner ticks `bus` in the app and the lamp needs `LAMP_CONTROL_ROS=on`: the layer is off by default.)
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

## An app, whole: `sdk/examples/ros-hello`

The kit's `hello-nod` and `see-you` as one app (`sdk/examples/ros-hello`, and a copy in the template as `examples/ros-hello`). What it teaches:

- **Grants follow the topics and services it names:** `bus`, `look` (`room/presence`, `room/stood_up`), `body` (`body/mood`: the nod and the look), `light`, `speak` (`voice/say`). Nothing else is asked for.
- **`think_fast` is not an app's.** Its service has no grant an app can hold today (it is for paired computers), so an app's goodbye is one fixed line, and a kit program that calls `think_fast` needs that call taken out (or caught: it raises a `LampError`) to run installed.
- **Callbacks, not loops:** `lamp.subscribe(topic, fn)` runs `fn` on its own thread per topic, so a nod that waits for the body does not stop the next message on the other topic. `run(stop)` holds the subscriptions until `stop` is set, so a test drives it; `main()` is `lamp.connect_app()` and `run`.
- **A skill's manners:** every nod, look and light is asked as `source="skill:..."`, `priority="skill"`, so it gives way when someone talks to the lamp, and a refusal (asleep, someone talking, private) is a `LampError` that is printed and let go.
- **Test it with no lamp:** `python -m pytest tests` in the folder runs each test twice, on the kit's plain fake bridge and through the fake door above (pairing, `bus`, then the bridge).
- **Check and pack:** `lamp app check`, `lamp app pack` and `lamp app push` (which checks first) accept it (`bus` is a manifest grant), pack it and push it (checked on `lamp fake --ros`: `ros-hello 1.0.0 pushed, running`). `README.md` and `tests/` are not packed (an app's files are `src/`, `assets/`, `skills/`): each warns, nothing more.

## What was run for this page

Run once, against `lamp fake --ros`: `lamp hello`, `lamp ls`, `lamp echo`, `lamp call`, and `lamp app check`, `lamp app pack`, `lamp app push`, `lamp app list`, `lamp app remove` (all as written). Not run, for want of a real lamp or a Store account: `lamp pair` with a real code, `lamp login`, `lamp app submit`, and an installed app's `connect_app()` on a lamp.
