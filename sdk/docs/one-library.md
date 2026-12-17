# One library: `pai` for programs and Store apps (DRAFT)

**Status:** a design for review by the PM, the owner and a security reviewer. Nothing here is built yet.
**Decision it follows:** "pai only", the owner's word (PM, #11258 c7800644019). Point 1's topics are the person's ask, for the owner's word. `lampos` folds into `pai`; nothing is removed until the last step.

## Today

| | A program | A Store app |
|---|---|---|
| Library | `physical-ai-sdk` (`import pai`, PyPI) | `lampos` (GitHub only) |
| Talks to | the bridge, `ws://<lamp>:8765`: every topic and service, no grants (`sdk/bridge/HANDOFF.md`) | pai-control's app socket, `/run/pai-apps/apps.sock`: ops, each needing a grant from `app.json` (`os/docs/apps.md`, "The app socket") |
| Runs on | a real lamp (`pai deploy`), `pai sim`, any computer | a real lamp (`lamp app push`, the Store), `FakeLamp` |
| On the lamp | the bridge's own user, beside the bridge | `pai-app@<name>.service`: its own user, no network (`PrivateNetwork=yes`, `AF_UNIX` only), or the internet without the LAN with `"net": true` |

An app cannot `import pai` on the lamp because the launcher's one SDK folder holds `lampos` and `websockets` only (`os/crates/update/src/sdk_tree.rs`, `os/crates/apps/launcher/run.py`).

## The design

**1. `pai`'s app mode: the same topics, by grant** (the person's ask, 17 Dec, for the owner's word). When `PAI_APP_SOCKET` is set (the launcher sets it, as it does for `lampos`), `pai.connect()` opens the app socket instead of the bridge. It speaks the socket's protocol as `lampos` does now: the WebSocket `/v1` on the unix socket, the lamp's `welcome`, a `hello` with no token, then `{"id","op"}` requests, `{"re","ok"}` replies and `{"ev"}` events. The lamp knows the app by its cgroup, never by what it says, so the app has only its manifest's grants.

An app reaches the same topics a program uses, raw ones included (`camera/jpeg`, `mic1/audio`, `body/joint_states`), as far as its `app.json` allows:

```json
"topics": {"read": ["camera/jpeg", "room/*", "voice/heard"], "publish": ["demo/*"]}
```

- **Read and publish are granted separately**, per topic or per group: a name ending in `/*` covers every topic under it.
- **The lamp enforces it.** pai-control gains two ops, `topic.subscribe` and `topic.publish`. Each checks the topic against the installed manifest's `topics` and refuses anything else `no_grant`, as every op is refused today.
- **In app mode, `pai.listen` and `pai.publish` work as in a program**, for the granted topics only. `pai.say`, `pai.light`, `pai.gesture` and `pai.move` use the ops they map to (`say`, `light`, `gesture`, `move`), with the grants those need today (`speak`, `light`, `body`).
- **Command topics too, through the ops' full gate.** An app may read and publish any topic it declares, `body/*`, `light/*`, `expression/*` and `voice/*` included. Every `topic.publish` to those passes the same checks the `move`, `gesture`, `light` and `say` ops pass today, applied by pai-control to each message. A raw publish on the bus today skips some of them (it passes only what the part reading it checks), so pai-control adds them. None is looser than the ops:
  - pai-control holds a `move` to 40 to 1,000 ms steps, home at both ends and the body's reach check (`pai_body::moves::check_reach`, `os/crates/control/src/protocol.rs`).
  - It then sends the move to the body's mood socket at `skill` priority. There the body plays it with its own move check, reach, speed and anti-tip limits, or refuses it when the person is using the lamp (`os/crates/control/src/parts.rs`).
  - Every arm goal is checked by `Bus::goal_refused` before it is written (`os/docs/body.md`).
  - A `light` goes out as a `light/request` at `skill` priority, under the ring's own night caps (`parts.rs`).
  - A `say` goes to the voice's say socket, through its quiet, privacy, pause and busy gates (`parts.rs`).
  
  On `topic.publish`, pai-control also rewrites each message's source to `skill:<app>` and its priority to `skill`, so an app can never claim `person` or `safety` priority (a raw `light/request` names its own, `idle` to `person`, `sdk/reference/topics.md`). It holds body moves to the `move` check and refuses while the person is using the lamp. No path goes around any of these checks.
- **Raw camera and microphone topics count as the `camera` and `microphone` grants do today.** The Store page names each read grant to the person in plain words ("reads your camera", "hears your room", "moves the arm"). The private switch ends them at once, as it ends `camera.stream` and `microphone.stream` today (`os/crates/tasks/script-helper/README.md`).
- The rest of point 1 is unchanged: `lampos`'s app-only ops (`phrases.set`, `app.took`, `app.answer`, `app.settings.get`, `app.panel.set`) become `pai.app.*`. `pai.think_fast` and `pai.think_slow` have no op on the app socket yet. `lampos.testing.FakeLamp` becomes `pai.testing.FakeLamp`, serving the same protocol, topics included.

**Two options for the owner**, instead of the design:
- **(A) Command topics never granted.** Apps read and publish other topics by grant. `body/*`, `light/*` and `expression/*` are refused for publishing by the Store's reader and by pai-control, and an app moves and lights the lamp only through the ops.
- **(B) The op menu only.** Apps get the ops and events pai-control has today, and no topics. `pai.listen` and `pai.publish` fail in app mode with one plain error. It is smaller and needs no pai-control change, but an app can't read raw topics.

**2. `pai app push` replaces `lamp app push`.** The same `app.push` op on the paired control door. It needs the owner's `skills` grant, and the package is unsigned, as today (`os/docs/apps.md`, `app.push`). `pai app check`, `pack` and `submit` are in `pai` already. `lamp app push` keeps working.

**3. `pai sim` runs an app folder with its grants.** `pai sim app <folder>` serves the app socket on the laptop with the manifest's grants and topics and runs the entry with `PAI_APP_SOCKET` set, served by `pai sim`'s simulated lamp. An op or topic without its grant is refused `no_grant`, as on the lamp. `pai deploy` of an app folder on `pai sim` does the same, instead of refusing.

**4. The lamp ships `pai` beside `lampos`.** lamp-update adds `pai`'s package to the launcher's SDK folder, next to `lampos` (`sdk_tree.rs`'s file list). Nothing is removed. An app built with `pai` sets a `min_build` from that build onwards, so an older lamp refuses it at install. Old apps, the 19 `lampos` examples and the skill-writing agent (`os/crates/tasks/src/skill_make_guide.md`) keep working. They move to `pai` later, one by one.

**5. What stays closed.** An app never gets the LAN bridge: not in app mode, not by a grant, not through `"net": true`.
- The app units have no network (`PrivateNetwork=yes`), or no loopback, LAN or link-local addresses (`IPAddressDeny` in `pai-app-net@.service`).
- `/run` is a private tmpfs with only `/run/pai-apps` in it, so the bus and the bridge's sockets can't be seen.

Apps reach topics only through the app socket: `topic.subscribe` and `topic.publish` are pai-control's, checked against the installed manifest, never a door to the bridge. Programs keep the bridge. A deployed program still runs beside the bridge with every topic and no grants, and it can't go to the Store.

## Order and owners

From Monday 21 Dec (the PM, #11258).
1. **SDK** (blue, sim-2): app mode (1), `pai sim app` (3), `pai.testing.FakeLamp`, then `pai app push` (2).
2. **Builder 4**, the lamp runtime and pai-control: `topic.subscribe` and `topic.publish` with the `topics` grant; the lamp ships `pai` (4), adding files only.
3. **Reviewer 1**, security: the `topics` grant, the ops' gate on every command-topic publish, and the private switch on raw topics.
4. **Pipeline**, packaging: `pai` in the lamp's SDK folder.
5. **The Store's owner** (named by the other team): the reader takes and shows `topics`, and `min_build` does the gating.
6. **Later**, each in its own PR: move the examples, the guide and the skill-writing agent to `pai`, then retire `lampos`.

## For the reviewers

- **Owner:** which line for apps? The design: any declared topic, read and publish, command topics included through the ops' full gate (the person's ask). Or (A) command topics never granted. Or (B) the op menu only.
- **Security:** the `topics` grant is a second filter on the same socket. Please check the read list, that every command-topic publish gets the ops' full gate and `skill:<app>` priority, and that no granted topic reaches the bridge or the LAN.
- **Store:** the plain words the page shows for each topic grant.
