# The ROS-style door (`ros`)

A paired computer may ask the lamp to speak the kit's way: **topics** with types and a kept value, **services** by name, `foxglove.websocket.v1` JSON frames. It is the same door (`wss://<lamp>.local:7731/v1`, pairing, grants, limits); it is **not** the kit's open bridge. Status: DRAFT 1 (T0 of `runs/ros-style-worklist.md`), written before code; code is the truth when they differ.

## Connecting

1. TLS, WebSocket, the lamp's `welcome`, the client's `hello` (the pairing proof): all as in [control.md](control.md), unchanged.
2. The client sends `{"id": N, "op": "ros"}`.
3. The lamp answers `{"re": N, "ok": true, "ros": {"protocol": "foxglove.websocket.v1", "grants": [...], "caps": {...}}}` (`grants` sorted; `caps` is `hello`'s `limits.ros`: `protocol`, `connections`, `subscriptions`, `queued_max_bytes`, `ping_every_s`, `quiet_max_s`, `write_stall_s`; no topic or service counts: the lists come as `advertise` frames), or refuses (below).
4. From the next frame the connection carries **only** Foxglove frames (JSON text for the protocol's own ops, binary for data and service calls: see Frames), starting with the lamp's `serverInfo`. No door op is accepted on it, no door event is sent on it. A program that needs both opens a second ordinary connection (the SDK does this for it).

`ros` is refused with: `no_hello` (before `hello`), `no_grant` (the pairing lacks `bus`), `off` (developer access is off, or the owner switched the layer off in the app), `rate` (more than 16 `ros` connections of this pairing at once, the door's one per-peer number; `retry_ms` 1000), `bad_request` (a second `ros`, a field it does not know, or a socket that does not take it: the local agent's or a skill run's). A refused `ros` leaves the connection a normal door connection.

**What this means for tools** (h3's reading of `control`'s accept): the WebSocket subprotocol negotiated at the upgrade is our v1, not `foxglove.websocket.v1`, so Foxglove Studio and the kit's Mirror cannot connect here; only our SDKs do (they are the goal). The kit's browser `Origin` check is **not** copied: the door already has TLS and pairing. `ros::run` takes the same socket after the pairing proof, with the session's grants and limits; when it ends it takes the normal close path (leases released, run entries removed). The `bus` grant is checked at `ros` time, and the `private` flag is read again on each tick (a sensor topic goes silent and unlisted the moment the lamp turns private). The listener's `max_message_size` applies; the ping, idle and write timers are the ros writer's (T3).

### On the app socket (an installed app)

The app socket (`/run/lampos-apps/apps.sock`, `Lamp.connect_app`) takes the same op: `{"id": N, "op": "ros"}` after its `hello`, with **the manifest's grants** (so `bus` and any topic's own grant must be in the app's manifest). Everything else is as above; an app written for the ROS interface is packed, checked, pushed and published like any other (`lamp app check`, `lamp app pack`, `lamp app push`, the Store). `bus` is a new manifest grant name: the manifest reader (`lamp_skills::app_package`), `docs/apps.md`, the SDKs' `app check` and the Store's reader must all know it before an app can name it.

## Grants

- **`bus`**: the whole layer; the owner can leave it out of a pairing or switch it off in the app, as for `camera`.
- On top of `bus`, **each topic and service keeps the grant it has today** (`look`, `hear`, `air`, `body`, `device`, `light`, `speak`, `camera`, `microphone`, ...). `bus` alone lists the free topics only. What the pairing may use is what `topics`/`services` list; a name it may not use is **not listed, not subscribable, not callable** (`unknown topic`, as if absent), never a hint that it exists.

## What is listed (the allow-list)

One file in the repo, `crates/control/ros-allow.toml`, read at start. Per `[[topic]]`: `name`, `type` (`lamp_msgs/...` as the bus declares), `kind` (`latest` or `event`), `grant` (empty: `bus` alone), `max_hz` (1 to 100: what a client may be sent; the lamp drops the rest), `sensor` (true: silent and unlisted while the lamp is `private`), `repeat_s` (1 to 60, a `latest` topic only: its kept value said again that often). Per `[[service]]`: `name`, the door `op` it maps to (`gesture|move`, `agent.task`, ...), `grant`. `[[namespace]]` rows (`app/{id}/`, `demo/`, `direction = write`) say where a client may publish, and the one `[[command]]` row (`light/request`, below). A bus topic not in the file does not exist for this layer.

**Never listed, whatever the grant** (the door's own rule, `control.md` "Never readable"): `voice/heard` and any transcript, `humans/faces/*` (face prints), anyone's name, `memory/*`, and everything `lamp_msgs::STAYS_ON_THE_LAMP` names. **Raw `camera/*`, `mic*/audio`**: only with the `camera` and `microphone` grants, as streams as today, silent while `private`. A test enforces the list: it fails when a topic of that kind appears in the file.

The list today (13 topics, 6 services), with the grant each needs (none: `bus` alone) and `max_hz`: `room/presence` (`look`, 2, repeated every 1 s), `room/stood_up` (`look`, 2), `light/state` (none, 2, repeated), `light/drawn` (none, 2), `body/joint_states` (`body`, 15), `body/limits` (`body`, 1), `body/gesture` (`body`, 10), `air/state` (`air`, 1, repeated), `ears/sudden` (`sound`, 5), `expression/state` (none, 6), `lamp/state` (none, 2, repeated), `think/slow/events` (`agent`, 5), `camera/jpeg` (`camera`, 5). There is no microphone topic yet. Services: `voice/say` (`speak`), `body/mood` (`body`), `body/gaze` (`body`), `light/request` (`light`), `think/fast` and `think/slow` (`agent`; `think/fast` is refused to an installed app: "not for an installed app yet"). The sensor topics (`room/presence`, `room/stood_up`, `ears/sudden`, `camera/jpeg`) go silent while the lamp is private.

## Frames

The kit's, from `lampOS/dev/bridge/src/wire.rs` (`crates/control/src/ros/wire.rs`). Text (JSON) from the server: `serverInfo` (capabilities `clientPublish`, `services`; encoding `json`), `status` (level 1 warning, 2 error), `advertise`, `unadvertise`, `advertiseServices`, `serviceCallFailure`; binary from the server: Message Data (`0x01`) and Service Call Response (`0x03`). Text from the client: `subscribe`, `unsubscribe`, `advertise`, `unadvertise`; binary from the client: Client Message Data (`0x01`, a publish) and Service Call Request (`0x02`). There is no `unadvertiseServices`; parameters, time, the connection graph and assets are not offered. Each channel also says `lamp_kind` (`latest` or `event`, as the kit does) so a client never replays an old event; a `latest` topic's kept value is sent first on subscribe. The channel list is read again every 2 s and shows only what this pairing may use.

## Writing

- **Topics**: a client may advertise and publish **only in its own namespace**: `app/<client id>/...` or `demo/...`, names by the bus's rule (tokens `[a-z][a-z0-9_]{0,31}` joined by `/`, 96 bytes at most). Never `body/*`, `light/*`, `voice/*`, `expression/*` or any allow-listed topic: the actuators are reached only by a service, so leases, rate limits, quiet hours and the safety engine always apply. A refused publish is a `status` frame (level error) naming the rule; the connection stays.
- **One command topic**: the kit lights the ring by publishing a claim on `light/request` (`{"claim": {"source", "priority", "clock_id", "until_us"}, "light": {...}, "pattern"?}`), and `lamp.light()` does it. The allow-list has `[[command]] light/request`: a publish on it is not put on the bus but turned into the `light` service (colour, level, pattern; `for_ms` = `until_us` minus the lamp's now, at most 30000; an `until_us` already past releases). A refusal (rate, private, lease) is a `status` frame. A light with no `for_ms` of its own lasts 10 s. No other topic outside the own namespace takes a publish; `light/command` (the person's saved light) is not reachable.
- **Services** are routed by the lamp **to door ops, never to sockets**: `voice/say`->`say`, `body/mood`->`gesture` or `move`, `body/gaze`->`look`, `light/request`->`light`, `think/fast`->the fast model, `think/slow`->`agent.task` (its progress as `think/slow/events`). The lamp takes and renews the lease a call needs (`why` = the service) and gives it back. A reply has the **kit's shape**: `voice/say` `{"outcome":"spoken"}` once said (or `dropped`, `expired`, `refused`, `unsaid`, with a `why`); `body/mood`, `body/gaze` and `light/request` `{"sent":true}` (what became of a gesture is on `body/gesture`); `think/fast` `{"text"}` or `{"error"}`; `think/slow` `{"task_id","store"}`. What the lamp refuses at the moment (`muted`, `paused`, `asleep`, `private`, `quiet_hours`, `busy`, `rate`, `refused`, `no_lease`, `lease_lost`, ...) is an answer with the door's `why`; what the client did wrong (no grant, the layer off, a bad request) fails the call. The body lease a `look` or a `move` needs is taken at the first such call, renewed while calls come, and left to run out 20 s after the last. `body/mood` takes `gesture`, a `mood` with `level`, or a `move`; `body/gaze` takes `face` (an object: the lamp looks at the face it sees), or `yaw` and/or `pitch` in degrees. **Not exposed, ever**: `lamp/socket`, `memory/call`, `actions/call`, `skills/call`, `tasks/call`, `apps/*` (a call is `no such service`).

## Limits

Per connection: 8 MiB of queued frames (a slower reader is dropped), ping every 20 s, closed after 2 minutes (120 s) without a frame (a ping counts), a write that stalls 10 s closes it, 16 service calls under way at once, 16 advertised channels. Per pairing: 16 `ros` connections, 64 subscriptions, 16 advertised topics of its own, 20 published messages a second in all, a message of 64 KiB of JSON at most, `max_hz` per topic. The numbers `protocol`, `connections`, `subscriptions`, `queued_max_bytes`, `ping_every_s`, `quiet_max_s`, `write_stall_s` are in `hello`'s `limits.ros` and the `ros` ok's `caps`, so an SDK can keep under them; the others are in the code (`ros/publish.rs`, `ros/session.rs`).

## What differs from the kit (so a port knows)

- `body/gaze` looks at the face the lamp sees, or at a `yaw`/`pitch` of your own (our `look` has no picture coordinates).
- Publish only under `app/<id>/` or `demo/` (the kit's tutorial 04 publishes `tutorial/hello/...`: rename it), plus the one command topic above.
- Pairing first (`lamp pair`), no `LAMP` variable needed after it; the lamp's pin is checked as always.
- Our sensors speak **by edge** inside; the layer makes the kit's topics from them: a `latest` value, a message on change, and for the state topics a kit loop polls (`room/presence`, `light/state`, `air/state`) a repeat once a second (also `lamp/state`). `body/joint_states` comes at most 15 times a second, not promised to equal the kit's.
- A field the lamp does not have is left out and `topics` says which (`fields`), never made up.
- No `deploy`, `apps`, `logs`, no Mirror page, no `/pip`: apps are pushed and installed as today.

## Versioning

`ros.protocol` is `foxglove.websocket.v1`. A new field in `ros` or a status text is not a new version; a changed frame is.
