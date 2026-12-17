# One library: `pai` for programs and Store apps (DRAFT)

**Status:** a design for review by the PM, the owner and a security reviewer. Nothing here is built yet.
**Decision it follows:** "pai only" (the person, 17 Dec). `lampos` folds into `pai`; nothing is removed until the last step.

## Today

| | A program | A Store app |
|---|---|---|
| Library | `physical-ai-sdk` (`import pai`, PyPI) | `lampos` (GitHub only) |
| Talks to | the bridge, `ws://<lamp>:8765`: every topic and service, no grants (`sdk/bridge/HANDOFF.md`) | pai-control's app socket, `/run/pai-apps/apps.sock`: ops, each needing a grant from `app.json` (`os/docs/apps.md`, "The app socket") |
| Runs on | a real lamp (`pai deploy`), `pai sim`, any computer | a real lamp (`lamp app push`, the Store), `FakeLamp` |
| On the lamp | the bridge's own user, beside the bridge | `pai-app@<name>.service`: its own user, no network (`PrivateNetwork=yes`, `AF_UNIX` only), or the internet without the LAN with `"net": true` |

An app cannot `import pai` on the lamp because the launcher's one SDK folder holds `lampos` and `websockets` only (`os/crates/update/src/sdk_tree.rs`, `os/crates/apps/launcher/run.py`).

## The design

**1. `pai`'s app mode.** When `PAI_APP_SOCKET` is set (the launcher sets it, as it does for `lampos`), `pai.connect()` opens the app socket instead of the bridge. It speaks the socket's protocol as `lampos` does now: the WebSocket `/v1` on the unix socket, the lamp's `welcome`, a `hello` with no token, then `{"id","op"}` requests, `{"re","ok"}` replies and `{"ev"}` events. The lamp knows the app by its cgroup, never by what it says, so the app has only its manifest's grants.
- The same calls work in both modes: `pai.say` (op `say`, grant `speak`), `pai.light` (`light`), `pai.gesture` and `pai.move` (`gesture`, `move`: `body`), and listening for events (`person.arrived`, `hand`, `touch`, `phrase.heard`, `air.changed` and the others pai-control sends).
- A call with no op behind it (`pai.think_fast` and `pai.think_slow` have none on the app socket today), or the raw bus (`pai.listen("body/joint_states")`, `pai.publish`, `pai.call` of any service), fails in app mode with one plain error: "an app can't do this; it needs <grant> / it runs only as a program". Nothing is passed through to the bus.
- `lampos`'s app-only ops (`phrases.set`, `app.took`, `app.answer`, `app.settings.get`, `app.panel.set`) become `pai.app.*`.
- **Work:** a second transport in `sdk/python/src/pai/client.py`, the op table above, and moving `lampos`'s socket client into `pai`. `lampos.testing.FakeLamp` becomes `pai.testing.FakeLamp`, serving the same protocol.

**2. `pai app push` replaces `lamp app push`.** The same `app.push` op on the paired control door. It needs the owner's `skills` grant, and the package is unsigned, as today (`os/docs/apps.md`, `app.push`). `pai app check`, `pack` and `submit` are in `pai` already. `lamp app push` keeps working.

**3. `pai sim` runs an app folder with its grants.** `pai sim app <folder>` serves the app socket on the laptop with the manifest's grants and runs the entry with `PAI_APP_SOCKET` set: the same op table, served by `pai sim`'s simulated lamp. An op without its grant is refused `no_grant`, as on the lamp. `pai deploy` of an app folder on `pai sim` does the same, instead of refusing.

**4. The lamp ships `pai` beside `lampos`.** lamp-update adds `pai`'s package to the launcher's SDK folder, next to `lampos` (`sdk_tree.rs`'s file list). Nothing is removed. An app built with `pai` sets a `min_build` from that build onwards, so an older lamp refuses it at install. Old apps, the 19 `lampos` examples and the skill-writing agent (`os/crates/tasks/src/skill_make_guide.md`) keep working. They move to `pai` later, one by one.

**5. What stays closed.** An app never gets the LAN bridge: not in app mode, not by a grant, not through `"net": true`.
- The app units have no network (`PrivateNetwork=yes`), or no loopback, LAN or link-local addresses (`IPAddressDeny` in `pai-app-net@.service`).
- `/run` is a private tmpfs with only `/run/pai-apps` in it, so the bus and the bridge's sockets can't be seen.

App mode adds no path to the bridge. It is a client of the socket that already enforces grants. Programs keep the bridge. A deployed program still runs beside the bridge with every topic and no grants, and it can't go to the Store.

## Order and owners

1. App mode (1) and `pai sim app` (3), with `pai.testing.FakeLamp`: SDK (blue, sim-2).
2. `pai app push` (2): SDK.
3. The lamp ships `pai` (4): lamp-update's owner. This is the one lamp-side change; it adds files only.
4. The Store: no change to the reader; `min_build` does the gating.
5. Later, each its own PR: move the examples, the guide and the skill-writing agent to `pai`, then retire `lampos`.

## For the reviewers

- **Owner:** apps keep the app socket's grants, and programs keep the bridge. Is that the right line, or should a program with a manifest also get grants?
- **Security:** app mode is a second client of `app_socket.rs`, and no new door is opened. Please check that the op table exposes nothing `lampos` can't do now.
- **PM:** step 3 needs lamp-update's owner named.
