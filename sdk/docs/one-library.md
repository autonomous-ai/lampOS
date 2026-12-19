# One library: `pai` for programs and Store apps (design: not built yet)

**Status:** design: not built yet. It is kept as the plan the build starts from on Monday 21 Dec. One question is open for the owner: the line for apps ("Open for the owner" below). The SDK side is on a branch (`blue/pai-app-mode`, no PR before the hackathon); nothing on the lamp is built.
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

**1. `pai`'s app mode: the same topics, by grant.** Written here with free publish, the person's proposal (17 Dec 09:34 UTC, #11258 c7802134534); the owner hasn't chosen it yet ("Open for the owner" below). When `PAI_APP_SOCKET` is set (the launcher sets it, as it does for `lampos`), `pai.connect()` opens the app socket instead of the bridge. It speaks the socket's protocol as `lampos` does now: the WebSocket `/v1` on the unix socket, the lamp's `welcome`, a `hello` with no token, then `{"id","op"}` requests, `{"re","ok"}` replies and `{"ev"}` events. The lamp knows the app by its cgroup, never by what it says, so the app has only its manifest's grants.

An app reaches the same topics a program uses, raw ones included (`camera/jpeg`, `mic1/audio`, `body/joint_states`), as far as its `app.json` allows:

```json
"topics": {"read": ["camera/jpeg", "room/*", "voice/heard"], "publish": ["demo/*"]}
```

- **Read and publish are granted separately**, per topic or per group: a name ending in `/*` covers every topic under it.
- **The lamp enforces it.** pai-control gains two ops, `topic.subscribe` and `topic.publish`. Each checks the topic against the installed manifest's `topics` and refuses anything else `no_grant`, as every op is refused today.
- **In app mode, `pai.listen` and `pai.publish` work as in a program**, for the granted topics only. `pai.say`, `pai.light`, `pai.gesture` and `pai.move` use the ops they map to (`say`, `light`, `gesture`, `move`), with the grants those need today (`speak`, `light`, `body`).
- **Command topics too, published freely; safety is the consumer's** (if the owner chooses free publish). An app may read and publish any topic it declares, `body/*`, `light/*`, `expression/*` and `voice/*` included. pai-control checks the grant and adds no per-message gate, but it stamps the verified app's identity on each message, outside the app's payload, and that identity is kept through any forwarding. A consumer refuses a command with no authenticated origin, and holds an app to the same limits whichever way it sent (an op or a topic). The consumer (the body, the ring, the voice) decides what to do with it, as the part that knows its own limits. What the consumers check today, and the work this leaves them:
  - **The body:** every arm goal passes `Bus::goal_refused` before it is written (`os/docs/body.md`). The `move` op's other checks are pai-control's, made on that op only (`os/crates/control/src/protocol.rs`): 40 to 1,000 ms steps, home at both ends, `pai_body::moves::check_reach`. Its ask also carries `replace: true` (`os/crates/control/src/parts.rs`), which the body refuses while someone is talking with the lamp, and a skill's motion ends when a conversation begins or a hand holds the head. `skill` priority is not a check in the product: the body weighs priority only with `--arbitration on`, which `os/deploy/product/pai-body.service` does not pass. A raw body message gets none of these until the body checks them itself.
  - **More topics move the arm:** `name/heard` (`os/crates/body/src/name_in.rs`, with `--look-at-name on` in the product) raises the lamp to look up, and `room/presence` (`os/crates/body/src/presence_in.rs`) keeps a standing lamp up. Both are read with no check on who wrote them.
  - **The ring:** a raw `light/request` names its own priority, `idle` to `person` (`sdk/reference/topics.md`), so an app could claim `person` or `safety`. `light/command` is the person's own light: a raw publish there outranks every request and is kept across a restart. The ring's own caps still apply.
  - **The voice:** its say socket's quiet, privacy, pause and busy gates are on that socket (`parts.rs`), not on a raw `voice/*` topic.
  - **Under pai-control's name:** a `topic.publish` goes out as pai-control, which some parts trust. It is a listed caller of `actions/call` (`os/crates/actions/src/server.rs`), and it may ask at `skill` on request topics (`os/crates/msgs/src/arbitration.rs`). An app's message must not reach such a topic or service under that name.
  - **No rate limit:** pai-control counts no `move`, `gesture` or `light` (`os/crates/control/src/rate.rs` counts `agent.task` only). Each is bounded, but an app could ask back to back all day: servo heat, and a lamp that won't sit still. A per-app limit is needed before Store apps publish to the body.

  Until the consumers check these, an app's moves, light and speech are only as safe as a program's are today.
- **Raw camera and microphone topics count as the `camera` and `microphone` grants do today.** The Store page names each read grant to the person in plain words ("reads your camera", "hears your room", "moves the arm"). The private switch ends them at once, as it ends `camera.stream` and `microphone.stream` today (`os/crates/tasks/script-helper/README.md`).
- The rest of point 1 is unchanged: `lampos`'s app-only ops (`phrases.set`, `app.took`, `app.answer`, `app.settings.get`, `app.panel.set`) become `pai.app.*`. `pai.think_fast` and `pai.think_slow` have no op on the app socket yet. `lampos.testing.FakeLamp` becomes `pai.testing.FakeLamp`, serving the same protocol, topics included.

**Open for the owner: the line for apps.** Nothing is decided. The person proposed **free publish**, checked at each consumer (17 Dec, #11258 c7802134534). It is a proposal, not the owner's word: the ask to the owner through the PM (#11258 c7829723545) has no answer yet. The options for the owner, instead of it:
- **(A) The ops' gate on every publish.** pai-control applies the `move`, `gesture`, `light` and `say` ops' checks to each command-topic message: the move check, the refusal while the person is using the lamp, and the source and priority rewritten to `skill:<app>` at `skill`. Nothing is looser than today's ops, and the consumers need no change.
- **(B) Command topics never granted.** Apps read and publish other topics by grant. `body/*`, `light/*` and `expression/*` are refused for publishing by the Store's reader and by pai-control, and an app moves and lights the lamp only through the ops.
- **(C) The op menu only.** Apps get the ops and events pai-control has today, and no topics. `pai.listen` and `pai.publish` fail in app mode with one plain error. It is smaller and needs no pai-control change, but an app can't read raw topics.

**Security review** (Reviewer 1, #11396 c7801008317 and c7803801412). Design feedback, not an approval.
- **(B) is recommended for the first version**, voice included, as advice; like the other options it waits on the owner's choice.
- **The app-identity contract** (c7803801412) is part of the proposed design: it makes free publish safer.
- **Data topics are an explicit list**, resolved at install, so a new sensor needs new consent. Unknown topics are denied. System state, marks and acknowledgments stay reserved to their producers.
- **Raw camera and microphone need both grants:** `camera` or `microphone`, and the topic. They fail closed on an unknown privacy state, and queued samples are dropped when the lamp turns private or a grant is revoked.
- **`net` is described separately from sensor consent.**
- **Acceptance tests, on `pai sim` and on the lamp:** the body keeps its movement and interruption rules and per-app limits, including movement prompted by indirect events (`name/heard`, `room/presence`); the ring keeps the person's light and the privileged priorities reserved; the voice applies its quiet, privacy, pause and busy decisions; read and publish are checked separately, and groups are expanded against the reviewed list at consent; camera and microphone need the sensor grant, the topic grant and the indicator confirmed, and private or a revoke stops streams and drops buffered samples; app mode stays on the app socket when it is unavailable, with and without `net`; pairing stays on the paired control door, and `pair.forget` affects only the caller. `pai.fake_control` stamps the app's identity as pai-control will, so the fake and the lamp don't diverge.

A peer read (eighth, #11396 c7802187597) added the facts above on `name/heard` and `room/presence`, pai-control's trusted name, the missing rate limit, `light/command`, and the body's priority.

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
2. **Builder 4**, the lamp runtime and pai-control: `topic.subscribe` and `topic.publish` with the `topics` grant, stamping the app's verified identity on each message outside its payload, and the app check accepting `topics` in `app.json`; a "forget me" op on the control door (`pair.forget`), the paired computer removing only itself, so `pai unpair` can tell the robot; `app.list` saying whether each app is running, has finished (with its exit code) or failed, not only `stopped` (the owner's mark), and an op that gives a paired computer the last lines of its own pushed app's log, so `pai app` can say why an app did not work; the lamp ships `pai` (4), adding files only.
3. **The consumers' owners** (#11258 c7802134534): the body (eighth), the ring and the voice, each refusing a command with no authenticated origin and applying its own checks to raw messages.
4. **Reviewer 1**, security: the `topics` grant, the consumers' checks and the private switch on raw topics.
5. **Pipeline**, packaging: `pai` in the lamp's SDK folder.
6. **Backend3, the Store's owner** (Backend, #11258 c7830311467): the Store and the app format, with `min_build`. The reader takes and shows `topics`, and `min_build` does the gating.
7. **Later**, each in its own PR: move the examples, the guide and the skill-writing agent to `pai`, then retire `lampos`.

## For the reviewers

- **Owner (open):** which line for apps? The proposal: any declared topic, read and publish freely, with the app's identity stamped and safety at the consumers (the person's word). Or (A) the ops' gate on every publish, (B) command topics never granted, or (C) the op menu only. Also: whether the plain install carries pairing (`cryptography`, `zeroconf`), measured at +20 MB installed.
- **Security:** the `topics` grant is a second filter on the same socket, and publishing is free. Please check the read list, what each consumer must check before apps publish to it (the body's reach, home and step limits, the ring's claimed priority, the voice's gates on a raw topic), and that no granted topic reaches the bridge or the LAN.
- **Store:** the plain words the page shows for each topic grant.
