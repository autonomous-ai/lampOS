# lamp-bridge: hand-off (2 Dec 2026)

`lamp-bridge` (this crate, binary `lamp-bridge`) serves the lamp's bus topics
and service sockets over Foxglove's WebSocket protocol (`foxglove.websocket.v1`,
JSON) and the viewer's page, both on port 8765, every interface, fully open (no
pairing, grant or filter: the product owner's decision). The contract is the
developer kit's design, `~/lamp-tools/lamp-sdk/DESIGN.md` (outside the repo);
the code's own summary is `src/lib.rs`. Branch `first/kit-bridge`, from
`lamp-voice`. The team builder `nine` owns the pull request and upkeep from here.

## Run it

    lamp-bridge [--port 8765] [--bind 0.0.0.0] [--bus-root DIR] [--run DIR] [--think-fast SOCKET]

`--bus-root` defaults to `LAMP_BUS_ROOT`, else `/run/lampos-bus`. `--run` (default
`/run`) is where the lamp's runtime folders are: every service socket and the
eyes' sight file are found under it as the product's units name them (so a
simulator's folder works too). `--think-fast` (or `LAMP_BRIDGE_THINK_FAST`)
names think/fast's socket. SIGTERM or SIGINT stops it; its bus sockets are let
go within a second. Run as user `lampos` (bus group), as the design says.

## What is done

- **Channels**: every bus topic (`Bus::topics`), read again every 2 s; schema
  name the declared type or `json`; schema `{}`. A channel id stays with its
  topic and type; a type change is a new channel. Bridge-made: `camera/jpeg`
  (`foxglove.CompressedImage` with Foxglove's own JSON schema, base64 JPEG) and
  `think/slow/events` (JSON, from `slow::publish_event`). A bus topic with one of
  those two names is hidden.
- **Subscribe**: one bus subscriber per topic (named `bridge`), shared by all
  clients, on a thread of its own while anyone holds it; the kept value first
  (`Bus::latest`, sent even when expired), then each message, the kept one not
  twice. Payloads as the bus has them, never rewritten (`tasks/*` included);
  `json+pcm` as `{"audio": <header line, whole>, "pcm_b64": …}`; `none` as `{}`;
  any other encoding `{"enc", "data_b64"}`. Message Data's time is the
  header's `at_unix_ms` (when published).
- **Client publish**: `advertise` (json only) makes a bus publisher named
  `bridge`, kind `latest` if the topic is declared latest, else `event`; each
  `clientMessageData` must be JSON and is published with the monotonic clock
  stamped. Any topic.
- **Services** (ids 1 to 14, in this order): `voice/say`, `body/mood`,
  `body/gaze`, `actions/call`, `actions/tools`, `skills/call`, `skills/tools`,
  `schedule/call`, `memory/call`, `eyes/who`, `tasks/call` (lamp-tasks'
  `request.sock`), `think/fast`, `think/slow`, `lamp/socket`. Socket paths:
  `src/services.rs`, `Sockets::under`, checked against `deploy/product`.
- **HTTP on the same port**: a plain GET serves the files embedded from
  `viewer/dist/` at build time (`build.rs`, `include_bytes!`; `/` is
  `index.html`; types by extension; `Cache-Control: no-cache`, CORS `*`); with
  no `viewer/dist/`, `/` is a one-line placeholder page. A WebSocket upgrade gets
  the protocol, `Sec-WebSocket-Protocol: foxglove.websocket.v1` said back when
  offered (browsers require it). Build the viewer before the bridge: the files
  are taken at build time.

## What builds and passes (this Mac, macOS x86_64, Rust 1.96.0, offline)

    CARGO_TARGET_DIR=$HOME/lamp-tools/targets/kit-bridge
    cargo build --offline -p lamp-bridge                                     # ok
    cargo clippy --offline -p lamp-bridge --all-targets -- -D warnings       # ok
    cargo clippy --offline -p lamp-bridge --all-targets --target aarch64-unknown-linux-gnu -- -D warnings   # ok (check only, not linked)
    cargo test --offline -p lamp-bridge                                      # 11 unit + 2 cli + 6 end-to-end, all pass
    cargo fmt -p lamp-bridge -- --check                                      # ok
    cargo build --offline --locked -p lamp-bridge                            # ok

The end-to-end tests (`tests/bridge.rs`) run the bridge in-process on a
temporary bus root and fake Unix sockets, with a tokio-tungstenite client
speaking the protocol: channels, subscribe with the kept value then new ones,
a topic appearing later; client publish (event, and latest on a topic declared
latest); `voice/say`, `body/mood`, a missing `body/gaze`, `lamp/socket` (and a
missing path), a missing `schedule/call`, `think/fast`, the `think/slow` stub;
`camera/jpeg` from a sight file (base64 decodes to the JPEG); `think/slow/events`;
a plain GET of `/` and a 404. The tungstenite client refuses a server that
does not say the subprotocol back, so that is checked too.

With this crate in place, the census tests that read every crate still pass:
`cargo test -p lamp-msgs --test lamp_did_stays_home` (2) and `cargo test -p
lamp-update --test it scratch` (2). The names `lamp-ears`' and `lamp-setup`'s
census tests look for are not in this crate (searched, those tests not run).
The end-to-end tests passed 10 runs of 10 in a row.

## What is left, in order

1. **think/slow**: the team's Builder #4 writes `src/slow.rs` (a stub now,
   `{"error":"not yet"}`). Its hooks: `slow::service(req) -> Result<Value,
   String>` is called for every call (`Err(why)` answers `{"error": why}`), and
   `slow::publish_event(&Value)` sends on `think/slow/events`. For reference,
   the voice hands a job over (`crates/voice/src/agent_tasks.rs`): `status`,
   `prepare` with target `lamp` on `request.sock`, `status` again, `confirm`
   on `voice.sock` with the prepared id, digest and `summary.session_id`;
   `uncertain`, `busy` and `timeout` are asked again with the same line.
   `voice.sock` checks no peer, only its 0600 mode (user `lampos`).
2. **think/fast**: the bridge side is done (one JSON line `{"prompt",
   "system"?}` to `/run/lampos-tasks/think.sock`, its one line back). It answers
   `{"error":"no such socket"}` until lamp-tasks serves that socket (Builder #4).
3. **memory/call** answers `permission denied` on a product lamp: lamp-memory's
   socket is 0600, user `lampos-memory`, and the bridge runs as `lampos`. It
   needs a group socket from lamp-memory, or another user for the bridge.
4. **An ARM64 binary for the lamp**: `cargo zigbuild` and zig are not installed
   on this Mac, so none was built; build it the team's usual way
   (`--release --target aarch64-unknown-linux-gnu.2.36`).
5. **A unit** behind `LAMP_BRIDGE=on` (none in `deploy/product` yet, as the
   design says), with its `docs/switches.md` row and the census tests then.
6. **On a lamp** (never run here): port 8765 free, each socket reachable as
   `lampos`, a Foxglove or Lichtblick client and a browser against it, and the
   rates (audio at 50 a second, the camera at 5).

## Decisions, and where this differs from DESIGN.md

- `lamp/transforms` and the URDF are not built: dropped from the design on
  2 Dec (the viewer draws the lamp from `body/joint_states`).
- `think/fast` is a thin call to a configurable socket (the coordinator's
  instruction): the design's first route, lamp-tasks' `model.sock`, only pipes
  bytes to lamp-cloud's forwarder on `127.0.0.1:7741`, which refuses any request
  without the bearer token kept in a credential file (`docs/cloud.md`, "The
  local token"); the bridge reads no key or token file.
- `think/slow` is a stub and `think/slow/events` a bridge-made channel, both by
  the coordinator's instruction (Builder #4 owns them).
- `voice/say` sends the caller's fields over `{"skill":"bridge"}` (a caller may
  name another skill), and adds `"expires_in_ms": 30000` when none is given: the
  voice refuses a say without it, and 30 s is lamp-control's. It does not add
  `"exact": true`, which the design does not ask for: plain `text` goes through
  the model and waits for the voice's quiet (15 s after the last turn at normal
  priority); `"exact": true` says the words as sent, as lamp-control does for a
  computer. It waits for the outcome up to the expiry plus 5 minutes.
- `actions/call` and `skills/call` fill in `"op":"call"` and `"args":{}` when
  left out and pass every other field as given. `actions/tools` and
  `skills/tools` answer `{"error":"no such file"}` without a `tools.json`.
- `lamp/socket` answers `{"lines": [...]}`, each line as JSON or else as a
  string, with `"timed_out": true` when its wait ended it; it takes `line` (JSON,
  or a string sent as it is), `timeout_ms` (5 s unless given, 10 min at most)
  and `lines` (the most to read, 1,000 at most). It does not half-close after
  sending, since the say socket takes a close for the asker gone.
- Every fault reaching a socket is a normal response `{"error": …}`: `no such
  socket` for a missing one, `permission denied: PATH`, `nobody answers on
  PATH`, or a timeout. `serviceCallFailure` is kept for an unknown service id,
  an encoding other than json, a request that is not a JSON object, and more
  than 16 calls under way for one client.
- The camera reads the file `camera/image` names while its kept value is
  current and `jpeg`, else `/run/lampos-eyes/sight.jpg` (the eyes' and
  lamp-control's); each new frame once, at most 5 a second, only a whole JPEG
  (start and end markers) under 2 s old and at most 256 KiB, as lamp-control
  reads it. The bridge adds no privacy gate of its own (fully open): the eyes
  remove the file when the camera closes, which they do for the privacy switch.
- Limits: 64 connections (page loads included), 64 subscribed topics, 16 calls
  per client, 1,024 messages queued per client, 256 per topic's fan-out (a slow
  client loses its own oldest), a 16 MiB WebSocket message, a 16 KiB request
  head; a ping every 20 s.
- Dependencies: `lamp-bus`, `lamp-msgs`, `serde`, `serde_json`, `base64` 0.22,
  `tokio` =1.53.1, `tokio-tungstenite` =0.30.0, `futures-util` =0.3.34, all
  already locked; `Cargo.lock` gained only this crate's entry. `lamp-ipc` was
  not needed.
- No `docs/bridge.md` was written (not asked; the design is the contract).
