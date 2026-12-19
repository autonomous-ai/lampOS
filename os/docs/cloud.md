# The lamp in the Autonomous app (`pai-cloud`, #1396)

> The updater `lamp-update` keeps its original program name, paths and settings.

The Autonomous app manages every device the company builds. A lamp shows as
online there once the backend sees it on the company's MQTT broker and
answering, and the app's device page asks it things through the same broker.
V1's os-server did this; `pai-cloud` does it for V2, on V1's wire, so the
backend and the app need nothing new to see a V2 lamp. **Off unless
`PAI_CLOUD=on`.**

The design was agreed on #1396 (the first builder, 17 Oct 21:52 and 22:00),
on V1's contract as Nine wrote it down from V1's code and El checked it
against lamp-06c1.

## What it does

- **Stays on the broker.** MQTT v5 (`rumqttc`, pinned) to
  `mqtt://{mqtt_endpoint}:{mqtt_port}` with the account's login, V1's client
  id `os-server-{device_id}`, a clean start and a 60 s session expiry, as V1.
  With `PAI_CLOUD_TLS=on` the connection is TLS (1.2 and 1.3, the webpki
  roots, as the backend's ping already is), on the account's port, which is
  then the broker's TLS port; if TLS cannot be set up it does not connect,
  never falling back to a plain connection. On in the product since #6854.
  **With it on, the broker's plain port is never connected to**
  (`online::port_for`, #7304): an account still naming 1883 is reached on
  the TLS port, 8883, on the same host, and the account is kept as the
  backend gave it, with one line, `the account names the broker's plain
  port 1883 with PAI_CLOUD_TLS on: connecting to its TLS port 8883, the
  account kept as it is`. The backend hands an account 8883 only past a
  release gate (Backend2, #7304, 16 Nov); the gate decides only what the
  ping's reply offers, not who may sign in on 8883, so a lamp that moves by
  itself never waits on it.
  **With it off, the broker's TLS port is never connected to**
  (`online::port_for`): an account naming 8883 is reached on the plain port,
  1883, and the account is kept as the backend gave it, with one line,
  `the account names the broker's TLS port 8883 with PAI_CLOUD_TLS off:
  connecting to its plain port 1883, the account kept as it is`. On a test
  lamp, 14 Nov, a rotated account named 8883 with TLS off: pai-cloud spoke
  plain MQTT to it, read the broker's TLS alert (`15 03 03 00 02 02 0a`) as
  "Promised boundary crossed, contains 768 bytes", and never came back online
  after a restart. A reply that can't be read as MQTT also has its first
  bytes said once a start (`online::first_bytes`): an anonymous MQTT 5
  CONNECT, no login, to the same plain port, and at most 8 bytes of its
  answer as hex within 3 s, `the broker's HOST:PORT answers an anonymous
  CONNECT with N bytes: …`, so the packet that tripped it is known.
  The keepalive is 60 s (V1 asks 65,535 s, which never notices a dead link).
  One connection, TCP to CONNACK, may take 10 s (`wss::CONNECT`).
  **Over WSS when TCP keeps failing (#6256, F9).** After 3 failed
  connections in a row (`wss::FAILURES`, none reaching CONNACK), and with a
  `wss://` address from the ping's `mqtt_ws_url`, the lamp goes over MQTT
  over WSS: the same login, client id and will, through a bridge on
  `127.0.0.1` (an ephemeral port) that carries the MQTT bytes as binary
  WebSocket frames, sub-protocol `mqtt`, over TLS with the webpki roots.
  No `rumqttc` websocket feature: the workspace's `tokio-tungstenite`. The
  bridge lives only while on WSS. Every 10 min (`wss::TCP_AGAIN`) it tries a
  TCP connection to the broker's port, and when one is taken the lamp goes
  back to TCP; a Wi-Fi move or a new account also starts again on TCP. Every
  lamp does this, whatever its region: the address comes only from the
  backend, and a healthy lamp never gets there. The journal says `the
  broker's TCP port failed 3 times in a row: on to MQTT over WSS, …` and
  `the broker's TCP port takes a connection again: back from WSS to TCP`.
  A new `mqtt_ws_url` alone never moves a connection; it is kept in memory
  only, as the first ping goes out at start. A healthy lamp is not slowed:
  TCP is always tried first. Where port 1883 is dropped (no answer), WSS is
  reached about 33 s after the first try (3 × 10 s, plus the 1 s and 2 s
  waits between), plus the WSS connection itself; where it is refused, about
  3 s.
  It takes, and tells the broker it takes, packets of up to about 11.7 MiB
  (`MOST_PACKET_BYTES`): a `faces.add_photo` with the largest photo, in
  base64, and 1 MiB more for the envelope and a sender writing `/` as
  `\/`. `rumqttc`'s own limit, 10 KiB, dropped the connection on every
  photo (Mobile on lamp-0c89, 20 Oct). The broker holds back a packet past
  it, so a photo that large gets no answer, not the "at most 8 MiB"
  refusal; the app sends at most 1 MiB.
  On every connection it subscribes to `fa_channel` at QoS 1 and says `info`
  unasked on `fd_channel`, so the backend sees it at once. A connection that
  fails, or a login the broker refuses, is tried again after a wait that
  doubles from 1 s to a minute, and the journal hears of it once, not on
  every try.
  Each
  connection also (#2636) leaves the broker a
  will: the identity with `"type": "offline"` on `fd_channel`, QoS 1, not
  retained, said 30 s after the broker finds the connection lost
  (`WILL_DELAY_S`, MQTT v5's will delay). The backend takes it as the lamp
  gone, and its next ping or `info` as back. Without it, the backend marks a
  lamp offline 5 to 8 min after its last ping or `info` (Backend3 on #2602,
  21 Oct 19:4x). The will's `time` (and its `timezone` and `local_ip`) are
  those of when the client was made, at start or on a relink after a Wi-Fi
  join; a reconnect inside the event loop keeps them. The backend reads only
  `type`, `id` and `device` of an `offline`, in the order the channel brings
  them (Backend3 on #3035). What it
  means in practice (the Reviewer on #2636, MQTT v5 3.1.2.5, 3.1.2.10,
  3.1.3.2.2):
  - **A reconnect inside the delay sends nothing.** The spec lets an ended
    session's will go at once, but the lamps' broker doesn't: on lamp-06c1
    (23 Oct 09:11:11), pai-cloud restarted with the will on and the backend
    got only the new connection's `info`, one second later, with no
    `offline` before it. So a restart that comes back within 30 s leaves the
    record online, with no flicker.
  - **A process killed or stopped** closes its connection, and the will goes
    30 s later. pai-cloud never sends a DISCONNECT, so a `systemctl stop`
    is an offline too, half a minute on.
  - **A lost network or a power cut** is found by the keepalive (60 s, about
    90 s in practice), then the 30 s delay, so up to about 2 minutes. That's
    still well under the 5 to 8 minutes without it.
  - **The session outlasts the delay.** The broker says a will at the
    earlier of its delay and the session's end, so the connection's 60 s
    session expiry (`SESSION_EXPIRY_S`, longer than `WILL_DELAY_S`, checked
    when pai-cloud is built) lets the 30 s hold.
- **Answers on `fd_channel`, at QoS 1, in V1's shapes** (`mqtt.md`): every
  reply carries `device` (`lamp`), `generation` (`lamp-v2`), `type`, `version`
  (the installed build, `<sequence>+<commit>`), `id`, `mac` (the lamp's
  `lamp-XXXX` name), `time`, `wakeword_enabled` and `voice_input_mode`, and
  `timezone` and `local_ip` when known.
  - **`version`** is the build the lamp runs now (#8874): the `running` that
    `lamp-update` last said on `update/status` in this boot (said at each
    round's end and again every minute), looked at with the address and zone
    every 15 s. So after an update the next ping and reply name the new
    build, with no restart of `pai-cloud`. A status that has gone quiet
    (older than its 180 s) still counts, so a quiet `lamp-update` never
    makes the lamp name an older build; when what is there cannot be read,
    the last build read this boot is kept (#8884). Only before `lamp-update`
    has said one this boot is it the build in `state.json` when `pai-cloud`
    started. Both are said the same way, the commit's first twelve
    characters after the sequence. The app's About (`firmware`, `build`)
    and the health and crash reports say the same build.
  - **`generation`** is how a Lamp 2 is told from V1's: the backend keeps one
    device type, `lamp`, for both, and routes a lamp by `device`, so that
    stays `lamp`. The backend keeps the `generation` of the unasked `info` on
    the device's record, and the app picks the Lamp 2 page by it (#1396, the
    first builder and the backend, 19 Oct). V1's readers pass over a field
    they don't know. Setup's status says the same (`docs/setup.md`).
- **Sends health and crash reports** with `PAI_REPORTS=on`, unless the
  person kept a no (#1683; on by default since 25 Nov 2026): numbers and
  listed names only, on `<fd_channel>/report` at QoS 1 ("Health and crash
  reports", below).
- **Pings the backend every 15 s**, as V1's `status_reporter`: `POST
  {base}/ping`, where `base` is `llm_base_url` with a trailing `/v1` cut,
  `?mqtt=true` while no broker is kept, with the voice's key as the bearer
  and V1's `PingPayload` fields V2 has. With `PAI_CLOUD_TLS=on` the body
  also says `"mqtt_tls": true`, so the backend can hand the lamp its TLS
  broker; with the switch off or unset the key is left out and the body is
  as before (#6031). The
  body also (#8881)
   says `engines.openclaw` and `engines.hermes`, each the
  agent's whole install state as `update.status` gives it (`{"state",
  "version"?, "reason"?, "at_unix_ms"?}`, "The lamp's agents" below) with
  `"installed"` beside it (true only for `installed`, kept for #8881's
  readers; #9210), and `harness`, `{"version", "installed"}` with `version`
  left out unless known, taken at each ping from lamp-update's kept
  `update/status` (the one `update.status` answers from) only while it is
  fresh; never a path or another field. `engines` also carries the default
  agent's `gateway`, `gateway_reason` and `gateway_at_unix_ms` as
  `update.status` does ("The default agent's gateway" below; pai-tasks
  asked on a blocking thread, the ping awaiting it within 2 s, left out
  when it can't be reached). Once said, `engines` is never left out: while lamp-update's
  status is stale or gone (a restart, a round), the last agents said go
  again with `"stale": true`, so an app never reads a missing `engines` as
  "not installed" (#9210); `harness` is then left out. With the switch
  off, or no fresh status since pai-cloud started, `engines` and
  `harness` are left out and the body is byte for byte as before. With
  the switch on, the journal says those two fields of the body
  sent, `pai-cloud: the heartbeat says {"engines":…,"harness":…}`, at the
  first ping and again only when they change. A reply that carries a different
  broker (`mqtt_server`, `mqtt_port`, `mqtt_usr`, `mqtt_pwd` and the
  channels) or a new `device_id` replaces the account: the connection is made
  again with it, and the rotated login is kept in `pai-cloud`'s own state
  folder (`/var/lib/pai-cloud/rotated.json`, 0600), preferred over
  setup's while its device id is the same. The reply's `mqtt_ws_url` (anything not a string reads as `""`) is the
  broker's WSS address (see "Stays on the broker"). The reply's `region` (`""` or
  `"CN"`; anything else reads as `""`, #6414) is no part of the account, so
  it never reconnects the broker: on a change it is written to `region` in
  the same folder (`/var/lib/pai-cloud/region`, 0644, written whole and
  renamed into place) and the journal says `the backend places the lamp in
  region "CN"`. It is kept across boots and read at start, so only a change
  is written; the voice reads it (`second-voice.md`), and on a change root's `pai-region.service` gives a lamp in `CN`, and only it, China's name and time servers (`install.md`, #6256). The reply's `seen_clip` (#7401), `{"every_s": N, "until_unix_s": T}` in whole seconds, the burst period the cloud asks of pai-seen, is kept the same way as `/var/lib/pai-cloud/seen-clip.json` (0644, written whole on a change, `ping::SeenClipKept`) and removed when a reply leaves it out; anything not exactly those two whole numbers reads as left out, and the rest of the reply is read as before. The cloud moves `until_unix_s` on with each reply, so while it sends one the file is written again on most pings; the journal says only a new `every_s` (`the backend asks a burst every 30 s (seen_clip)`) or its end (`the backend leaves out seen_clip`). pai-seen ignores it and keeps a minimum interval of one minute (seen.md, "One burst a minute"). A failing ping is said once, and
  once when it answers again. When the lamp's address moves, the HTTP
  client is made afresh, as V1 drops its idle connections.

## The device API

Over MQTT only: the app talks to the lamp through the broker, with the
device's credentials and topic ACLs (`mqtt.md`), so the page works away from
the home network, and V1's local admin, Fo, MCP and `/api/health/live`
routes are not served. Each kind is carried out by the part that owns it.

**Only the lamp's own account channel commands it** (`online::commanded`):
a message on any other topic is neither done nor answered, not its reply
channel, another lamp's, a longer or shorter topic, nor another case. That
is the one guard the owner's kinds rest on (`faces.add_photo`,
`face.remove`, the reminders' cancel, #2214, guard mode's `guard.on` and
`guard.off`, #2562, and `skills.make`, #2813, which
asks but never puts a skill on): whoever holds the lamp's
signed-in account speaks as its owner. **The owner's app acts for the whole
lamp, not one person at it:** it can cancel any reminder the lamp keeps,
one another person set by voice at the lamp included, as it can remove any
face the lamp knows, and any installed or made-here skill, one another
person made by voice at the lamp included (`skills.remove`); nothing at the
lamp says so.

| `cmd` / `kind` | Answer |
|---|---|
| `info` | the identity fields above |
| `system.info`, `system.version`, `system.network` | V1's shapes: the versions (`firmware`, which the app's About reads, and `build`, both the build the lamp runs now, as `version` says it; `pai-cloud`); the default route's interface, its address, MAC, Wi-Fi name (asked of `iw` within 0.5 s and kept a minute, so a hung `iw` never holds the keepalive; one that outlives its kill, asleep in the Wi-Fi driver, is never waited for: it is reaped at a later ask, and no other `iw` starts while it is there) and gateway; the host's name, device id, uptime, zone and the owner's language (`host.language`, #4473: `en`, `vi`, `ja`, `zh` or `ko` from `/etc/pai/setup/language`, always said, `en` with no file or one it doesn't know, so the app tells English from a lamp too old to say). None of it asks the voice: it is answered while `pai-voice` restarts after a new language, and `mic.get` too, from what the bus kept (`available: false` while the voice is down) |
| `system.info`'s `can` | the kinds in this table the lamp answers now (#2864): those with no switch always, each switched kind only while its switch is on (`chat.send`, `reports.*`, `skills.list`/`skills.remove`/`skills.off`/`skills.on`/`skills.camera`/`skills.files` with the page (#4099, #8629), `skills.seen_more` with the page and `PAI_SEEN_MORE_DOINGS=on` in pai-cloud's own unit (#6543), `skills.install`, `skills.make`/`skills.made`, `skills.share`/`skills.shared`/`skills.unshare`/`skills.visibility`, `skills.upload`, `attach` with `PAI_ATTACHMENTS=on` (#7659), `skills.secrets`/`skills.secret_set`/`skills.secret_unset` with `PAI_SKILL_SECRETS=on` while `pai-services`' admin socket is there, `wifi.set`/`wifi.confirm`, `keys.*`, the settings changes, `faces.add_photo`, `face.*`, `face.capture.get`/`face.capture.choose`/`face.capture.reach` with `PAI_FACE_ANGLES=on`, `schedule.*`, `guard.*`, `update.status`/`update.check`, `engines.install` and `engines.default` too (#6240, #6492), `system.reboot`, `system.shutdown`, `consent.get`/`consent.set`, `led.privacy.get`/`led.privacy.set` with `PAI_PRIVACY_LIGHT=on` and `PAI_SETTINGS_CHANGE=on` on a lamp with a slide (#8696), `desk_noticing.get`/`desk_noticing.set` (#6543), `services`/`services.list` while `pai-services`' admin socket is there too, `harness.sign_in` and `harness.sign_in.*` with `PAI_TASKS_SIGN_IN_APP=on`, #5198, `control.code`/`control.clients`/`control.revoke` with `--control-admin-socket` while pai-control's admin socket is there, `monitor.set`/`monitor.get`/`monitor.link` with `PAI_SETTINGS_CHANGE=on`, #5883), read without asking any part of the lamp. The same rule as the answers' own (`answer::on`), so the app shows only rows the lamp takes; an app that reads no `can` (or a lamp that sends none) keeps today's behaviour |
| `system.info`'s `developer` | `{"camera": bool, "microphone": bool, "speaker": bool}` while pai-control's admin socket is there (check `control.clients` → `listening` for network access), else no field: whether a camera, microphone or speaker stream is usable on this lamp (wired, and for the microphone and the speaker the owner's `--microphone on` and `--speaker on`), asked of pai-control (`{"features": true}`, "The developer door"). `true` means a stream is allowed, not that one starts now (the ears share their sound on demand). The app offers its grants screen only when the field is there and shows the `microphone` tick disabled while it is `false` (and, once it offers the `speaker` tick, that one while `speaker` is `false`); a pai-control too old to say reads as all `false`, and one from before the speaker reads `speaker` as `false` (App Only's C, 11 Nov 2026) |
| `system.info`'s `recovery` | `true` while a `pai-setup recover` that opens the hotspot on a loss runs (#3020; none does now; its file `/run/pai-setup-recover/on`): a lamp whose saved network is gone opens setup's hotspot after 90 s, so the app may name that step. No field otherwise, read as before. The app keeps the last one it heard, for a lamp it can't ask |
| `system.info`'s `character` | `{"energy_alone": true}` whenever `character.set` is taken (with `character_energy_supported`, #7566): the lamp takes the movement level alone, `{"energy": N}` with no `text`, and keeps the kept words ([chosen-voice.md](chosen-voice.md)). Missing on an older build, so the app keeps its "save the words first" path there |
| `system.info`'s `onboarding_done_at` | when the lamp's setup walk ended, in Unix ms (#5812): the voice's `onboarding/pending` heartbeat's `done_at_unix_ms`, said whenever it is known, so an app that missed `onboarding.done` opens Skills on its page's open if it hasn't for that `at`. No field while unknown: a walk not ended, a lamp set up before it was dated, or the voice not running ("Setup done, told to the app" below) |
| `system.info`'s `onboarding_done_supported` | `true` with a state folder: this lamp will send `onboarding.done`, so the app may wait for it (Mobile's ask on #5824). No field otherwise: an older lamp, or the switch off, never sends it, so the app doesn't wait ("Setup done, told to the app" below) |
| `system.info`'s `onboarding_step_supported` | `true` with the same switch: this lamp sends `onboarding.step` as each walk step ends (#5979), and, from a voice that says it, as each step begins (`outcome` `asked`, both walks). No field otherwise ("Each setup step, told to the app" below) |
| `system.info`'s `make_skill_most_chars` and `make_skill_most_bytes` | `7500` and `30000` while `can` names `skills.make`: the most characters of words it takes (#8630, 25 Nov: the lamp's one large safety bound, which the app follows with no counter and no cap of its own; 2,000 from #7245, 19 Nov; bytes, 2,000, from 18 Nov), and those in bytes at most, four a letter, for an app that still counts bytes. No fields otherwise, so the app holds a lamp that says nothing, an older one, to 480 bytes; past the bound the lamp says plainly, with no number, "what the skill should do is too long for the lamp to make as one skill: shorten it", a fallback the app normally never shows: it tells the person in their own language before it sends anything past the bound it read (Mobile, 17:00 on #8630) |
| `system.info`'s `update_events_supported` | `true` with a state folder: this lamp sends `update.started` and `update.ended` (#6284). No field otherwise ("An update, told to the app" below) |
| `system.info`'s `onboarding_page_supported` | `true` with the same switch: this lamp takes `onboarding.page` and sends `onboarding.page_done` (#6076). No field otherwise, so the app keeps its Next ("The app's onboarding pages, done on the lamp" below) |
| `system.info`'s `onboarding_page_version` | `2` with the same switch (#6366): which `onboarding.page` contract the lamp speaks. 2 is per-tap Add (`added: [id]`, one tap a message, the page done with its first installed skill's line) and the `done` page (#6353). No field means 1, #6076's: picks sent once as Add is left, done at once. A version-2 lamp still ends Add on a 1-era leave: an `added` of no ids or several. The app sends per-tap adds and `done` only when it reads `>= 2` |
| `system.info`'s `onboarding_walk_version` and `onboarding_walk_steps` | `2`, and the walk's steps after Wi-Fi in order (`["where_you_sit", "who_you_are", "touch", "how_you_sound", "try_skill", "make_skill"]`, the ones this lamp offers), while the voice's `PAI_ONBOARDING_WALK_V2` is on, with the same switch as `onboarding_done_supported` (#8871): Lamp leads the whole walk by voice, so the app shows progress only, Wi-Fi as step one. Read from the heartbeat's `walk_steps`. No fields otherwise: the walk is as before ("Setup done, told to the app" below) |
| `system.info`'s `reset` | whether the reset button's 5 s hold takes this lamp back into setup (#2937): `hold` when `/etc/pai/controls/controls-pins.json` names a `reset` line (a product lamp), `none` when not (a lamp moved from V1, whose pins never carry one: its way back is the hotspot, [setup.md](setup.md)). No field when the pins can't be read; the app reads a missing field as before, the hold. The app keeps the last one it heard, for a lamp it can't ask |
| `volume.get`, `volume.set` (`{"volume": 0..100}`) | through `pai-actions`' socket (`volume_level`, `volume_to`, `actions.md`), its only writer: `{"volume", "raw", "max_volume"}`, a set read back |
| `harness.sign_in.start`, `harness.sign_in.state`, `harness.sign_in.answer` | Harness signed in from the app by its 8-digit code or its QR link (#5198, `PAI_TASKS_SIGN_IN_APP=on`, the QR with no switch of its own, `crate::harness_sign_in`): handed to pai-tasks' app route (`/run/pai-tasks/app.sock`, `serve --app-socket`) as `app_sign_in_start` (`{"method":"code"}` or none, or `{"method":"qr"}`, whose view is `sign_in:"qr"` with `expires_in` and `expires_at` and no code; another method, or `qr` refused by a pai-tasks from before it, fails `method_not_supported`, "This lamp can't sign in to Harness that way. Use the code."), `app_sign_in_state` and `app_sign_in_answer` (`{"id","answer"}`). The view on the broker (`sign_in`, `id`, `revision`, `instance_id`, `by`, `method`, `answer_here`, `expires_in`, `expires_at`, `answer_within`, `answer`, `result`, `error`, `message`, `already_signed_in`, and `signed_in`: whether Harness is signed in, `yes`, `offline` or `no`, as pai-tasks last read it from Harness itself, right after a restart too, absent before its first read, #5524) never holds the code, the QR link or the email (`SECRET_FIELDS`): those go to the backend over HTTPS only (Backend2's `<base>/devices/harness/sign-in`, the same base and lamp key as `/devices/get-message`: `PUT` `{id, code, expires_at}` for any sign-in's code, again when `expires_at` moves; `PUT` `{id, qr_url, expires_at}` for a QR sign-in's link (Backend2, live 11 Nov), in the same hand-off and the same order, each time pai-tasks gives the link (once per telling, again on a keepalive), only when it is the Harness sign-in page (`https://harness.autonomous.ai/signin#k=` and a key of 1 to 512 letters, digits, `-`, `_`, `.` or `~`, `qr_url_ok`), which the backend requires (any other is its 400): another link is never sent, is said in the journal without the link, and is told to pai-tasks as a failed put (`relay_failed` below); `PUT` `{id, email}` for an app-started question, which replaces the code there; `DELETE ?id=N` once it ends; one call at a time, each after the last answered, in the order seen; an extension's new `expires_at` put as soon as Harness gives it; a 5xx (503 `unavailable` too) tried again once, then said in the journal without the body, and the sign-in goes on; after each put pai-cloud tells pai-tasks `app_sign_in_relay {id, delivered}`, so a failed put (5xx after its retry, 401, 400 (also an extension the backend finds already past), 409 `sign_in_old_id` (also after the 11 minutes)) gives the view `error:"relay_failed"` and the message "The sign-in code couldn't reach the app. Try again." with a new revision, cleared with another by the next put that works). Without the backend's base or key the kinds stay off. The sign-in's `id` only grows, across pai-tasks restarts too (`docs/tasks.md`). It is also pushed unasked as `harness.sign_in.state` whenever its `instance_id`, `revision` or `signed_in` moves (looked at every second while a sign-in is open, every 3 s otherwise, only while connected). A failure carries `error` and a plain `message`. No journal line or error holds the code, the QR link or the email |
| `mic.get` | `{"muted", "hw_switch_muted", "available"}`: the voice's own mute (`voice/mute`), the privacy switch (`voice/privacy`, `null` while unknown) and whether the voice is running. While muted, `muted_by` too (#4332), from `voice/mute`'s own `muted_by`: `sleep` (a hand held on the head), `button` (a mute with no reason an older build's hold of the button or the base left; since #9036 a hold is a `sleep`), `restart_guard` (the restart guard's mute after a fault, which a tap on the head clears) or `unreadable` (a mute record the voice couldn't trust, from a newer build or a cut write, read as muted). So a setup screen can tell the guard's mute from one the person chose. No field while listening, nor from a voice that doesn't say it, though a sleep's `reason` still reads as `sleep`. A paired computer's mute (`voice/mute`'s `control`, pai-control's `listen.set false`) is not passed on yet: alone, it reads `muted` with no `muted_by`. There is no `app` value: the app can't mute (`mic.set` only clears, #9036). Legacy `hears_name: true` is forwarded only when an older voice reports it during sleep. |
| `lamp.health` | `robot/health`'s `level` and `message`, and `stale`; its `items` (each part as `{name, level, message, age_ms}`, the worst first) and `missing` (parts expected and never heard from), passed through as they are (#7447) |
| `environment.status` | the air sensor's newest `air/state` in V1's environment snapshot (#9608, `crates/cloud/src/air.rs`; V1's `hal/drivers/environment/group.py`), so the app reads it as it reads V1's: `enabled`, `state` (`ready` while the reading is at most 15 s old, as `air/state` comes every 5 s; else `error`, with `robot/health`'s `air` warning as `last_error`, or `starting`), `stale`, `partial`, `last_error`, `age_s`, `sample` (V1's nine metrics, each to a tenth, `voc_index` and `nox_index` always null since the SEN63C has neither, and `timestamp`), `sources` (`sen63c` for each metric it has) and `metric_timestamps`. On a lamp with no air sensor (`robot/health`'s `air` item says "not fitted") it fails with V1's own "environment capability not declared", which keeps the app's Environment card hidden. Its temperature and humidity are the lamp's warm base's, not the room's ([air.md](air.md)) |
| `led.resting.get` | the person's own light (`light/state`, `docs/ring-choreography.md`), in V1's snapshot: `mode` (`off`; `default` while it is the light the lamp starts with, warm at the lowest level; else `custom`), `color` (`[r, g, b]` for `custom`, else `null`), `default` and `effective` (`{"effect", "color"}`), and `light`, the light by its own names (`on`, `colour`, `level`) |
| `led.resting.set` (`{"mode": "default" \| "off" \| "custom", "color": [r, g, b]}`) | asked on `light/command`, as the actions program asks it, and read back from `light/state` within 1 s; the snapshot of what is shown. `off` keeps the colour and the level, and black is `off`, as V1 |
| `led.resting.preview` (`{"color": [r, g, b]}`) | asked on `light/request` at `conversation` priority (over a skill's glow, under the person's own light), on the host's boot clock, holding 10 s unless asked again, so an abandoned screen leaves nothing behind (V1's 10 s); a save gives it back first. A light asked for at the lamp ("make your light blue") ends it, and a drag that goes on stays given way until it pauses past its 10 s (the reviewer on #1464). Answered only when it fails, as V1, so a drag does not flood `fd_channel`. Refused where the ring takes no lights that lapse (`PAI_LIGHT_REQUESTS`, on in the product) |
| `led.privacy.get` (`{}`), `led.privacy.set` (`{"look": "red" \| "dim" \| "off"}`) | with `PAI_PRIVACY_LIGHT=on`, `PAI_SETTINGS_CHANGE=on` and a slide (`pai-cloud`'s own `PAI_PRIVACY_CONTROLS` not `no-slide`; #8696, "The privacy light from the app" below): how the ring looks while the privacy slide is closed. Both answer `{"look": "red" \| "dim" \| "off"}`, red when none is kept. If the helper's answer names no look, a set answers its own look and a get answers "the lamp's settings named no privacy light look", never red. Both go through root's change helper, the get too (the light folder is root's alone), which takes them only from `pai-cloud`'s own process. `set` takes exactly one key, `look`, one of the three names, else "led.privacy.set takes exactly {\"look\": \"red\" \| \"dim\" \| \"off\"}" before the helper. With the slide closed a set shows on the ring within about 1 s, so the app may show the pick at once. Listed in `can` only with the switches; without them, V1's "not on this lamp" |
| `chat.send` (`{"message", "session_id", "speak"}`) | with `PAI_MESSAGES=on`: acked with `{"run_id", "session_id"}` and put on `chat/in`; the answer goes out after it as `chat.event`s, in V1's shapes ([messages.md](messages.md)). Refused at once when nothing on the lamp takes texts, and for a photo or a file, which aren't read yet. Without the switch, V1's "not on this lamp" |
| `reports.get`, `reports.set` (`{"share": bool}`) | with `PAI_REPORTS=on` (#1683, "Health and crash reports" below): `{"share", "since", "queued", "by", "held", "at"}`, whether reports are on (a kept yes, or no choice kept at all), since when (RFC 3339 UTC, or `null`), how many reports wait, and how the newest choice was made: `by` is `voice` (only ever a stop), `app` or `setup` (`null` for a choice kept before these were, or none kept), `held` is true for a voice's stop from a line whose answer was held, and `at` is when (as `since`), so the app's row can say "Stopped by voice at 3 pm" (#1880). A set takes only a JSON bool (else `"share must be true or false"`), is kept and read back; a no deletes what waits and leaves one `stopped`. The only way to turn reports on after setup. Without the switch, V1's "not on this lamp" |
| `consent.get` (`{}`), `consent.set` (`{"face_expressions": bool, "if": REV}` or `{"room_sounds": bool, "if": REV}`, exactly one key; `if` the key's `rev` from the last `consent.get` or `consent.set`, 1 to 64 printable ASCII characters) | always (#5500, "The two yeses from the app" below): the owner's face expressions yes and, on a lamp with no privacy slide only (`pai-cloud`'s own `PAI_PRIVACY_CONTROLS=no-slide`), the room sounds yes. A missing file reads as on only with `PAI_NOTICING_BY_DEFAULT=on` in `pai-cloud`'s unit and the old nos kept (the done mark `noticing-old-nos.done` in the folder, `pai_msgs::consent::read_or`), and as off otherwise; a kept no is off either way (#7767, slice 6). `consent.get` reads the files and answers at once, `{"face_expressions": bool, "rev": {"face_expressions": REV}}` on a slide lamp, `{"face_expressions": bool, "room_sounds": bool, "rev": {"face_expressions": REV, "room_sounds": REV}}` on one with none, and `seen_activity` beside them (and in `rev`, #6543). `consent.set` is a compare-and-set handed to root's helper, which changes the file only while the key's revision is still `if`: it keeps a yes (`"by":"app"`; a yes with no file that already reads as on writes nothing) and answers at once; its off keeps a no (`"by":"app"`) whenever the done mark is there, or with `PAI_NOTICING_BY_DEFAULT=on` in the helper's own unit (`pai-setup-change@.service`), and otherwise removes the file; `success` carries the same shape as `consent.get`, read after it, with the key's new `rev`, and `"stale": true` when nothing changed because the key's revision had moved on (a retry, or a change at the lamp since the app looked): the app then shows what it says and takes its `rev` for the next tap. A key's revision is the same whatever `PAI_NOTICING_BY_DEFAULT` says: a default yes is no file's, so it reads as the state's (`gone-REV`), and a lamp no (a kept one too) always renews it. Refused at once, before the helper: no key, two keys, a key this lamp lacks (room sounds on a slide lamp: "room sounds is not on this lamp: it has a privacy slide"), a value not `true` or `false`, no `if` or one that is not 1 to 64 printable ASCII characters ("consent.set takes if: the rev from the last consent.get or consent.set"). Listed in `can` only with the switch; without it, V1's "not on this lamp" |
| `desk_noticing.get` (`{}`), `desk_noticing.set` (`{"allow": bool, "request_id": N}`) | (#6543, "Desk noticing from the app" below), apart from `consent.set`: the owner's switch for pai-seen's desk noticing, as mute's. Both answer `{"desk_noticing": {"on": bool, "by": "app"|"voice"|"default"|null, "posture": bool}}`, read from `seen-activity.json` by the same rule as `consent.get` (a missing file is `on: true`, `by: "default"` only with `PAI_NOTICING_BY_DEFAULT=on` in `pai-cloud`'s unit and the done mark; a kept no is off either way); `posture` is `PAI_SEEN_POSTURE=on` in `pai-cloud`'s unit, so the app shows the disclosure naming posture. `set` needs `request_id`, the app's send time in Unix milliseconds, and hands `{"desk_noticing": {"allow", "request_id"}}` to root's helper (`"by":"app"`; off keeps a no whenever the done mark `noticing-old-nos.done` is there, or with `PAI_NOTICING_BY_DEFAULT=on` in the helper's own unit, `pai-setup-change@.service`, and otherwise removes the file, #7767, slice 6), which keeps a yes only with a `request_id` above the mark kept beside it, and answers with the file after it. `allow` that isn't a JSON bool is `allow must be true or false`; no `request_id`, or one that is no positive integer, `request_id must be the app's send time in Unix milliseconds`; a yes at or below the mark, `this request was sent before the lamp's last change: send a new one`; a yes with a `request_id` more than a day past the lamp's clock, `request_id is more than a day ahead of the lamp's clock: send the app's time in Unix milliseconds`. Listed in `can` only with the switch; without it, V1's "not on this lamp" |
| `skills.list` | (#1722, "The skills page" below): `{"version", "skills", "left_out"}`, every skill on the lamp as `pai-skills` loads it, each with its group (`core`, `installed`, `made_here`, and `pushed` for a skill a paired computer pushed), whether it can be removed or turned off, and what it may use in plain words. Without the switch, V1's "not on this lamp" |
| `skills.install` (`{"url", "sha256", "name", "version"}`, all but `url` optional) | with `PAI_SKILLS_STORE=on` and the separate Store public key ("Installing from the Skills Store" below): a Skills Store catalogue entry, passed to root's manage helper, which fetches the package over HTTPS and installs it only when it is signed with the Store's key (never a core skill or a core skill's name; `pai-cloud` writes and fetches nothing); the reply is `skills.list`'s, read after it. Without the Store switch or a valid key, V1's "not on this lamp" |
| `skills.remove` (`{"name"}`) | ("Removing a skill" below): an installed or made-here skill taken off on the person's tap, asked of root's manage helper over its local socket (`pai-cloud` never writes the skills folder), on a lamp installed before #2429 only after `lamp-update install` once; the reply is `skills.list`'s, read after it. A core skill, a name that is not a skill's and one not on the lamp are refused. Without the switch, V1's "not on this lamp" |
| `skills.files` (`{"name"}`, or `{"name", "path"}`) | (#8629, "A skill's files" below), read only, no switch of its own: `{"files": {"name", "source", "files": [{"path", "size"} | {"path", "link": true}], "cut"?: true}}`, the plain files under the skill's folder whatever its group (`source` is `built-in`, `store`, `made` or `pushed`), subfolders walked, sorted by path, at most 500 entries and at most 500 folders walked, then `"cut": true`; a link shown as one, never followed, and a skill whose folder is itself a link is no skill here; dot files, `lamp-skill.sig` and the skills state folder never listed. With `path`, `{"file": {"path", "text", "cut"?: true}}`, one UTF-8 text file, cut at 65,536 characters (the preview's cap) and said so, never refused for its length. Refused in plain words: `no skill named NAME on this lamp`, `no file PATH in NAME` (a folder, the signature or nothing there), `not a text file: PATH`, and `not a path in the skill` for `..`, a dot part, an absolute path or a link anywhere along it (the file is opened with `O_NOFOLLOW` too, so a link swapped in after the look fails the same way). Lamp 1's Go server answers a kind of the same name with another shape (`path`/`size`/`binary` rows keyed from the skills root, `mqtt.md`, "`skills.files`"); this is Lamp 2's, the one gated on `can` listing `skills.files`, so the app keys on `can`, never on the name. Without the switch, V1's "not on this lamp" |
| `skills.share` (`{"name", "author"?, "visibility"?, "sha256"}`, or `{"name", "visibility"?, "preview": true}`) | with an account base with a host and the lamp's key ("A made skill sent to the Skills Store" below, fourteen-P13): a skill made here and on, packed and sent for the Store's review, `{"sent": {"id", "name", "version", "review_status"}}`; with `"preview": true`, nothing sent, its files' text as it would leave and the package's `sha256`, both from one copy of the skill taken once, so a skill made again meanwhile can't pair one text with another package (Mobile's P2 on #4965). The files are read as they are: a skill the Store's packer refuses (a made skill with only `asks`) still answers its files, with `"sha256": null` and `"pack_refused": "<why>"`, and a send of it then refuses (#8629). `<why>` follows the owner's language as the told-only line does: for `vi`, the packer's own words in it are in Vietnamese (`share::pack_refused_in`, "A made skill sent to the Store" below); for any other language, it is the packer's line (Twelve's P3 on #8670). Only the packer's refusal is `pack_refused`: a package it wrote that can't be read back fails the preview, "the package: <error>", as it fails a send (`share::packed_bytes`). A send must give that `sha256`: without it, "show what would be sent first, then send that"; with another, as when the skill was made again since, "the skill changed since you looked: look again before sending", and nothing sent (the Reviewer-lead's P2 on #4948). Without them, "not on this lamp". An optional `visibility` (`public`, `unlisted` or `private`, #5209) says who can see it; the lamp sends none the app does not name, and the preview says the lamp's line for it ("`skills.visibility`" below) |
| `skills.shared` (`{}`) | as `skills.share`: this lamp's sent skills, the Store's newest 100, `{"shares": [...]}`, each with its `visibility` and `visibility_note` when the Store says them |
| `skills.unshare` (`{"id"}`) | as `skills.share`: a sent skill taken back from the Store, `{"unshared": ID}` |
| `skills.visibility` (`{"id", "visibility"}`) | as `skills.share`: who can see a sent skill, changed later, `{"visibility": {"id", "visibility", "visibility_note"?}}` (#5209). Listed in `can` only with the switch, and it is the key that says this lamp takes `visibility` in `skills.share`: a lamp without it ignores the field, so the app keeps Private hidden there |
| `skills.off`, `skills.on` (`{"name"}`) | (#2815, "Turning a skill off and on" below): a skill turned off or on on the person's tap, asked of root's manage helper as a remove is, and kept in `pai-skills`' `off` (a core skill shipped off turned on in its file and kept in `on`, #2585), so a round and a restart keep it; the reply is `skills.list`'s, read after it. A skill that is part of the lamp itself (a core grant), one that doesn't load, a name that is not a skill's and one not on the lamp are refused with why. Without the switch, V1's "not on this lamp" |
| `skills.camera` (`{"name", "allow": bool}`) | (#3504's piece C, "The owner's yes to a skill's camera" below): the owner's yes to the skill seeing the camera's picture, given (`allow` true) or taken back, past the app's warning, asked of root's manage helper as off and on are and kept in `pai-skills`' `camera`; the reply is `skills.list`'s, read after it, with `camera: {name, allowed}`, what was kept for that name, on the lamp or not (#4099). A name that is not a skill's is refused, and `allow` that isn't a JSON bool is `allow must be true or false`. Without the switch, V1's "not on this lamp" |
| `skills.seen_more` (`{"name", "allow": bool}`) | with `PAI_SEEN_MORE_DOINGS=on` in pai-cloud's own unit (#6543, "The owner's yes to a skill's seen_more" below): the owner's yes to the skill hearing `humans/doing_more` (when they last looked tired, worked at the desk and at what, or celebrated), given (`allow` true) or taken back, asked of root's manage helper as the camera's is and kept in `pai-skills`' `seen_more`; the reply is `skills.list`'s, read after it, with `seen_more: {name, allowed}`. A name that is not a skill's is refused, and `allow` that isn't a JSON bool is `allow must be true or false`. Without either switch, V1's "not on this lamp", and `can` doesn't name it |
| `guard.on`, `guard.off` | with `PAI_GUARD_FROM_APP=on` (#2562, [guard-mode.md](guard-mode.md)): guard mode turned on or off from the owner's app, handed to `pai-skills`' call socket (`/run/pai-skills/call.sock`) as `{"op":"guard","turn":"on"\|"off","deadline_us":...}`, which takes it only with the same switch in its own unit and only from `pai-cloud`'s unit (by `SO_PEERCRED` and cgroup); `pai-cloud` turns nothing itself. `deadline_us` is the moment `pai-cloud` sent the op plus the 2 s it waits (`watch::FROM_APP_WAIT`, shared), on the host's shared monotonic clock (`pai_ipc::monotonic_us`): that socket answers one connection at a time, so an op read at or past it, behind a voice call, is let go ("guard.on let go: it waited N ms behind another call, past the app's 2 s") and nothing is turned, as the app was told; one with no `deadline_us`, from an older `pai-cloud`, is let go too. `{"guard": "on"}` or `{"guard": "off"}`, or `pai-skills`' reason (the privacy switch closed, its mark not showable, paused under the person's light, not installed), or "guard mode can't be reached on the lamp now". The faint mark still shows, and nothing is counted until the ring confirms it. Without the switch, V1's "not on this lamp" |
| `skills.make`, `skills.made` | the voice's side always on (#2813, "A skill typed in the app" below; on in the product, fourteen-P15), and named in `can` only while pai-voice's maker answers `ready` (asked every 60 s; the lamp's own model makes it, so the voice says yes at once, and the button can show up to 60 s after pai-voice starts): `skills.make` (`{"words", "request_id"}`, the words at most 7,500 characters, the lamp's one safety bound (#8630), said in `system.info` as `make_skill_most_chars` (and, in bytes at most, `make_skill_most_bytes`), which the app follows with no cap of its own) hands the words to `pai-voice`'s app-make socket (`/run/pai-app-make/make.sock`), which makes the skill as the voice's own; `{"making": true, "request_id"}`, or why not in plain words. `skills.made` (`{"request_id"}`, or `{}` for the newest) tells what became of the app's own ask: `state` (`making`, `on`, `not_kept` with `why`; `left_off` only for an ask from before #5977, when a kept skill waited for a spoken yes), and once kept its `name`, `description`, `version`, `sha256` and `may_use` (the skills page's rows). Nothing from the app puts a skill on: only a spoken yes at the lamp. Without the switches, V1's "not on this lamp" |
| `skills.upload.<upload_id>` (`upload_id` the first 16 lowercase hex of the file's SHA-256; no file inline) | with `PAI_SKILL_UPLOAD=on` and the skills page, and the same switch in `pai-voice`'s unit ("A skill added from a file" below); `can` names it `skills.upload`: answered `starting` at once, which keeps the file on the backend; the file is taken from the backend's `get-message` for that kind, checked and handed to `pai-voice`, and a second reply of the same kind follows once it settles: `success` with `{"state": "on", "upload_id", "added": "file", "uploaded": true, "name", "description", "version", "sha256", "may_use"}` once it is on (at once, with no spoken yes, since #5977), with `"asks_left_out": [{"phrase", "why"}]` too when `pai-voice` left any of its trigger phrases out of its asks (`PAI_MADE_SKILL_ASKS`; absent with none), or `failure` with why (a check, or not put on at the lamp). Either deletes the file on the backend; with no reply it is gone after a day. Nothing from the app puts it on |
| `attach.<id>` (`id` the first 16 lowercase hex of the attachment's SHA-256; nothing inline) | with `PAI_ATTACHMENTS=on` (#7659, off unless set), in `pai-cloud`'s and `pai-voice`'s units; `can` names it `attach` ("A photo or a text from the app" below): answered `starting` at once; the attachment is taken from the backend's `get-message` for that kind, checked, written to `/run/pai-attachments/<id>` and told on `attachments/arrived`; a second reply of the same kind follows, `success` with `{"id", "kind", "bytes"}` or `failure` with why, so the backend deletes its copy. Off, refused as any kind this lamp doesn't take |
| `faces.add_photo` (`{"name", "photo"}`, the photo a JPEG in base64, at most 8 MiB) | with `PAI_PHOTO_FACES=on` (#1968, "A face from the app's photo" below): the photo is handed to the eyes, which keep its face **unconfirmed** until its person says yes at the lamp. `{"added": NAME, "unconfirmed": true}`, or `{"remembered": NAME}` for a face already theirs; else the eyes' reason in plain words. Without the switch, V1's "not on this lamp" |
| `face.list` | (#2192, "The faces it knows" below): `{"faces": [{"name": NAME, "waiting": BOOL}, …]}`, the names the eyes keep and, `waiting`, a face from a photo still to be confirmed at the lamp. Names only. Without the switch, V1's "not on this lamp" |
| `onboarding.start` (`{}` or `{"over": true}`), `onboarding.go` (`{"walk_id","step"}`), `onboarding.finish` (`{"walk_id"}`) | with `PAI_ONBOARDING_APP_LEADS=on`: the walk led from the app ("The walk led from the app" below) |
| `onboarding.get` (`{}`) | with a state folder (as `onboarding.step`): where the setup walk is now, the latest `onboarding.step` event (the step asked, else the last ended) and `ended`, every end this walk ("Each setup step, told to the app" below); "no setup walk is known now" when the voice says no walk |
| `face.capture.get` (`{}` or `{"capture_id"}`), `face.capture.choose` (`{"capture_id", "choice": "keep" \| "retake"}`), `face.capture.reach` (`{"walk_id", "reachable", "why"?}`) | with `PAI_FACE_ANGLES=on` ("Face photos chosen in the app" below): the capture awaiting the owner's choice, its `ready` fields with `local` (the URL, token and certificate pin to fetch the photo from the lamp over the local network), never the picture; the choice and whether the app can see the photos, each `{"taken": true}` and handed to the voice. Pushes `face.capture.start`, `ready`, `ended` and `done`. Without the switch, V1's "not on this lamp" |
| `face.remove` (`{"name", "entirely"}`) | the person off all of the lamp, the eyes' own forget and then everything memory keeps for them and their rules (`entirely` true or left out), or the face only (`"entirely": false`, `"memory": "not asked"`). `{"removed": NAME, "memory": "forgotten"}`, or `"memory": "kept"` with its `reason`; for a face already gone (a remove `entirely` after a face-only one, or a retry after `kept`), `"face": "already gone"` with `"memory": "by name only"` (memory was asked by the name's id only), or `kept`; with `"finishing": true` while set-aside records it waits for aren't searched yet. `the lamp doesn't know that face` for a name it doesn't keep. Without the switch, V1's "not on this lamp" |
| `schedule.list` (`{"after_id"?: n}`), `schedule.cancel` (`{"id": n}`) | always (#2195, "The lamp's timers and reminders" below): the list is a page of at most eight, `{"items": [{"id", "kind": "timer"\|"reminder", "text", "state", "local", "due_unix_ms", "repeat", "snoozed", "late"}], "next_after_id", "complete"}`, each as pai-schedule keeps it; a cancel is `{"cancelled": true, "id": n}`, the timer or the whole reminder series. A refusal is the reminder client's fixed sentence: no longer active, changed meanwhile (list again), or not confirmed (it may have happened). A bad `after_id` or an `id` that isn't a whole number above 0 is refused before pai-schedule is asked. Without the switch, V1's "not on this lamp" |
| `update.status` | always (#2194, "The lamp's software update" below): `{"running": {"sequence", "commit"} \| null, "now": "idle"\|"checking"\|"fetching"\|"switching"\|"watching"\|"restoring"\|"unknown", "last": {"outcome", "sequence", "at_unix_ms", "reason"?, "started_at_unix_ms"?} \| null, "stale", "round"?: {"started_at_unix_ms", "step_started_at_unix_ms", "target"?: {"sequence", "commit"}}, "auto": BOOL, "available"?: {"sequence"}}`, from lamp-update's kept `update/status`; `auto` the owner's Auto update and `available` the build waiting for Update now while it is off (#8769, `update.auto` below); `round` only while a round runs (#5473, "The round under way" below); `unknown` and nulls before lamp-update has said anything; with lamp-update's `LAMP_HARNESS_AT_ONBOARDING=on`, also `"harness"` ("Harness's install" below); with lamp-update's agents, also `"engines": {"hermes": {"state", "version"?, "reason"?, "at_unix_ms"?}, "openclaw": {…}, ENGINE: {…}…, "default"?: ENGINE, "default_chosen_in_app"?: BOOL, "gateway"?: "switching"\|"ready"\|"failed", "gateway_reason"?: "not_installed"\|"gateway_failed", "gateway_at_unix_ms"?}`, every other engine the lamp's Harness has too ("The lamp's agents" below; `default` from pai-tasks, left out when it is not reached, "The lamp's default agent" below; `gateway` and its fields, "The default agent's gateway" below). Without the switch, V1's "not on this lamp" |
| `update.check` (`{}`, or `{"retry": SEQUENCE}` for a refused build, #6266) | always (#4153, "Check for update" below): asks `lamp-update serve` for its next round now; a `retry` drops that build's refusal before the round, with the first update after setup on or off (#6800: with it on, the retry was heard and its refusal kept). `update.status`'s object with `"check": "started"`, or `failure` with `a round is running` (`now` is not `idle` or `unknown`), `asked less than a minute ago`, or `lamp-update is not listening for a check`. Without the switch, V1's "not on this lamp" |
| `update.auto` (`{"on": bool}`, #8769) | with `PAI_SETTINGS_CHANGE=on`, as the other settings changes: the owner's Auto update, on by default. Answered `starting`, then setup's change helper keeps it (`{"auto_update": bool}`: off writes `/etc/lampOS/setup/auto-update-off`, on removes it) and its result follows, `{"on": bool}`; anything but one boolean `on` is refused with nothing asked. `update.status` says it as `auto` (true unless the mark is there), and, off with a newer build waiting for Update now, `available` `{"sequence"}` for the app's banner. lamp-update reads it at its next round (updates.md, "Auto update") |
| `quiet.set` (`{"on": false}`, or `{"on": true, "from": "HH:MM", "to": "HH:MM"}`) | with `PAI_SETTINGS_CHANGE=on`, as the other settings changes: the owner's quiet hours, off by default. On, the lamp keeps quiet from `from` to `to` local each day (across midnight when `to` comes first; the two times differ). Answered `starting`, then setup's change helper keeps it (`{"quiet_hours": "HH:MM-HH:MM"}` writes `/etc/pai/setup/quiet-hours`, `{"quiet_hours": "off"}` removes it) and its result follows, `{"on", "from", "to"}`; anything else is refused with nothing asked. Nothing restarts: every part reads the file at each check (`pai_local_time::quiet_window`) |
| `quiet.get` (`{}`) | with the same switch: the owner's quiet hours as kept, answered at once, `{"on", "from", "to"}`; off says the window the app offers, 22:00 to 07:00, so a switch turned on starts there |
| `update.now` (`{}`) | with `PAI_UPDATE_NOW=on` (#7517, "Update now" below): the owner's Update now. Between rounds it starts one; a round waiting for its quiet moment (`update.status`'s `round.waiting` `quiet`) is taken over. Either way the switch waits for no quiet moment, only the voice's moment to say so (`round.waiting` `give_way`, at most 10 s). `update.status`'s object with `"check": "started"`, or `failure` with `the lamp is being set up; it updates by itself once setup is done` (the walk under way), `a round is running` (any other moment of a round, or a second tap), `the lamp could not mark the ask; try again`, or `lamp-update is not listening for a check`. Without the switches, V1's "not on this lamp" |
| `engines.install` (`{"engine": "hermes"}`, `"openclaw"`, `"codex"` or `"claude"`) | always (#6240, "The lamp's agents" below): asks `lamp-update serve` to install a missing agent at its next round. `{"install": "started"}`, or `failure` with `no such agent on this lamp` (lamp-update says no such engine), `the agent is not missing or failed` (its `state` is not `not_installed` or `failed`), `asked less than a minute ago`, `not installable from the app on this build` (an agent this build has no installer for: any but Hermes, OpenClaw, Codex and Claude Code), or `lamp-update is not listening for a check`. Without the switches, V1's "not on this lamp" |
| `engines.default` (`{"engine": "<engine>"}`, any engine Harness reports on the lamp) | always, as `engines.install` (#6492, "The lamp's default agent" below): the owner's choice of the lamp's default agent, handed to pai-tasks (`app_engine_default`). `{"default": "<engine>", "chosen_in_app": true, "gateway"?, "gateway_reason"?, "gateway_at_unix_ms"?}` (the gateway's fields as `update.status` gives them, #9210), or `failure` with pai-tasks' code and a `message` the app shows: `engine_unknown` (an empty or missing name, refused here before pai-tasks is asked, or a name pai-tasks does not know; "That isn't an agent this lamp knows."), `engine_not_installed` ("That engine isn't installed on the lamp."), `engine_default_unsaved` (pai-tasks could not keep it), or `unreachable` and other codes ("The lamp could not be reached just now. Try again in a moment."). Without the switches, V1's "not on this lamp" |
| `mic.set` | `{"muted": false}` clears a sleep or the voice's software mute (#9036): pai-cloud asks the voice's say socket `{"skill":"app","listen":true}` and answers `{"asked": true}` once the voice took the ask: that reply means only that the ask was served, not that the lamp is open; the app learns the outcome from `mic.get` (or `voice/mute`) once the clear is saved at the voice's next poll. Only pai-cloud may ask it: the voice takes `skill: "app"` only from a peer in `pai-cloud.service`'s cgroup (`say::Caller::Cloud`), since its user `pai` is the skills' too; a voice not running, or one with no software mute, is the error. It never opens the privacy switch. Anything else, `{"muted": true}` among it, is refused: "the app can only unmute this lamp; its privacy switch is moved by hand" (controls.md, "The app's `mic.set`") |
| `device.soft_reset` | refused until the owner says otherwise: a destructive act from anywhere is the owner's call |
| `keys.set` (`{"service": "deepseek" \| "deepgram" \| "elevenlabs" \| "openai_compatible", "key"?, "base_url"?, "voice_id"?, "model"?, "request_id"?}`, `key` absent only for ElevenLabs' voice alone, #8367; `base_url` and `model` both needed for `openai_compatible`, #8362; `openrouter`, `gemini` and `anthropic` too, with `model` needed and any `base_url` refused by the helper, #8420; `gemini_voice` as `elevenlabs`, a key and a Gemini voice name in `voice_id`, or the voice alone, #8754), `keys.remove` (`{"service", "request_id"?}`), `keys.get` (`{"request_id"?}`) | with `PAI_OWN_KEYS=on` beside `PAI_SETTINGS_CHANGE=on` (#2094, [own-keys.md](own-keys.md), the contract on #2094 at 11:13 and its additions after): `starting` at once (with `data.request_id`), then `success` with `{"service", "uses": "own", "code": "works" \| "works_no_tools", "answer"}` (#8735) (the answer names where the person's data goes), `{"service", "uses": "lamp"}` or `{"deepseek": "own" \| "lamp", "deepgram": …, "elevenlabs": …, "since": {"deepseek", "deepgram", "elevenlabs"}, "deepseek_host", "voice_id": {"elevenlabs", "gemini_voice"}, "openai_compatible": …, "openrouter": …, "gemini": …, "anthropic": …, "gemini_voice": …, "openai_compatible_host", "model": {…}, "checked": {…}, "in_use": {"model", "agent", "agent_why", "voice"}, "offers"}` (#8362; `agent` in `in_use` and each offer, #8735; #8754), or `failure` with `error` and `data.code`: `refused`, `voice_refused`, `unreached`, `not_kept`, `bad_field`, `busy`, `not_allowed` or `unavailable`. `request_id` is said back on every reply. The key is in no reply. Without the switch, V1's "not on this lamp" at once |
| `system.reboot` | always (#2193, "A restart from the app" below): asked of setup's change helper, never done by `pai-cloud`; `success` with `{"restarting": true}` once the helper has taken it, before the lamp goes down, or `failure` with the helper's reason ("an update is being installed: try again once it is done"). The lamp's parts restart (`pai.target`), not the machine. `data` is not read. Without the switch, V1's "not on this lamp" |
| `system.shutdown` | with `PAI_SHUTDOWN=on` (#3697, "The lamp turned off from the app" below): asked of setup's change helper, never done by `pai-cloud`; `success` with `{"shutting_down": true}` once the helper has taken it, before the lamp goes down, or `failure` with the helper's reason ("an update is being installed: try again once it is done"). `data` is not read. Once taken, asked again within 60 s (`lamp::YES_KEPT`) it is answered the same `success` and the helper is not asked again; after that the helper is asked again. Without the switch, V1's "not on this lamp" |
| `timezone.set` (`{"timezone": "Asia/Ho_Chi_Minh"}`), `person.name.set` (`{"name"}`, `""` removes it), `device.rename` (`{"name"}`, 1 to 64 characters), `language.set` (`{"language": "en" \| "vi" \| "ja" \| "zh" \| "ko" \| "fr" \| "da" \| "es"}`, #4473, fr #8381, da #9703, es #10520) | with `PAI_SETTINGS_CHANGE=on` (#1959, "Changed after setup" below): V1's `starting` at once, then `success` with what was kept (`{"timezone"}`, `{"name"}` or `{"language"}`), or `failure` with why. Without the switch, V1's "not on this lamp" |
| `control.set` (`{"on": true}` or `{"on": false}`, exactly that one field) | With `PAI_SETTINGS_CHANGE=on`, the app can close or reopen both network listeners. No request is needed at setup. The [shared transition](developer-kit-product.md) takes the updater lock and completes before success. Off closes Bridge, removes the local-agent choice and restarts Control with its network listener closed. Read `control.clients` → `listening` for Control's actual listener state. |
| `control.set_agent` (`{"on": true}` or `{"on": false}`, exactly that one field; **no user is ever named**) | with `PAI_SETTINGS_CHANGE=on` (the owner's local agent switch, [control.md](control.md) "The local agent"): V1's `starting` at once, then `success` with `{"on": bool}` or `failure` with why; anything but one boolean `on` fails at once, "on must be true or false, and the only field". Root's change helper (`{"local_agent": bool}`, [setup.md](setup.md)) writes or removes pai-control's second drop-in with fixed text and restarts pai-control; on is refused with the helper's words while developer access is off ("turn developer access on first: the local agent's socket is the developer door's"). Listed in `system.info`'s `can` with the other settings kinds |
| `monitor.set` (`{"on": bool, "request_id"?}`, no other field; its result says the `request_id` back in `data.request_id`, #7432), `monitor.get` (`{}`), `monitor.link` (`{"seal_to", "request_id"}`) | with `PAI_SETTINGS_CHANGE=on` (the owner's dev monitor, #5883, "The dev monitor" below): `monitor.set` as `control.set`, for pai-peek: `starting`, then `success` with `{"on": true}` once root's helper wrote pai-peek's drop-in (the page opens within moments, or once an update finishes), or with `{"on": false, "closed": true}` once pai-peek has stopped (`"closed": false` with a `note` if it would not stop); `monitor.get` answers `{"on": bool}` at once from the drop-in, with `since_unix_ms` and `off_at_unix_ms` while on, or `went_off_by_itself_unix_ms` once it turned itself off after its day (#7432); `monitor.link` answers a one-time link sealed to the app's key, `{"sealed": {"v", "enc", "ct"}, "until_unix_ms"}`, or why not ("the dev monitor is off on this lamp: turn it on first"). Without the switch, V1's "not on this lamp" |
| `owner.place` (`{"lat", "lon", "name", "set_at"}`, `set_at` ISO 8601 UTC), `owner.place.clear` (`{}`) | with `PAI_OWNER_PLACE=on` beside `PAI_SETTINGS_CHANGE=on` (#4333, [owner-place.md](owner-place.md), "The owner's place" below): rounded here to about a kilometre and handed to root's helper as the names are; `starting` at once, then `success` with what was kept (`{"name", "lat", "lon", "set_at"}`) or `{"cleared": true}` (also when none was kept), or `failure` with why; a request that doesn't fit fails at once. `name` is an area name (sub-locality and locality from the phone's geocoder), never a street address; `lat`/`lon` is where the lamp stands, set by the person at setup or with Update now, never resent as the phone moves, rounded by the app to 2 decimals. Listed in `can` only with the switch. Without it, `owner.place` gets V1's "not on this lamp", and `owner.place.clear` is still taken, unlisted (#4356) |
| `voice.set` (`{"provider"?, "voice", "language"?, "speed"?}`, V1's `tts.set` shape), `character.set` (`{"text"}`) | with `PAI_CHOSEN_VOICE=on` beside `PAI_SETTINGS_CHANGE=on` (#5394, [chosen-voice.md](chosen-voice.md)): checked here and handed to root's helper as the names are; `starting` at once, then `success` with `{"provider": "elevenlabs", "voice", "speed": 1.0}` or `{"text"}`, or `failure` with why. `provider` absent or `elevenlabs`; `voice` one of the lamp's voices (every name in `lamp-2-tts-catalog`), `""` for the default; `language` and `speed` are taken and left alone. `text` plain, one line, at most 200 characters, `""` clears. Listed in `can` only with the switch; without it, V1's "not on this lamp" |
| `voice.get` (`{}`) | with the same switch (#5394): answered at once with what the lamp keeps, read from `/etc/pai/setup/voice` and `character` as `language` is read, writing nothing: `{"provider": "elevenlabs", "voice", "text"}`, `""` for none kept and for a kept value that does not fit the rules (the default voice, no words, as the voice takes them). Listed in `can` only with the switch; without it, V1's "not on this lamp" |
| `tts.preview` (`{"text", "provider"?, "voice"?, "language"?, "speed"?}`, V1's shape) | with the same switch (#7485, [chosen-voice.md](chosen-voice.md) "The voice preview"): answered `starting`, then `success` once the lamp has said `text` whole in that voice, or `failure` with why (`the lamp is busy; try again in a moment` while someone talks with it past 15 s, or a second preview while one plays). Nothing is kept. Listed in `can` only with the switch; without it, V1's "not on this lamp" |
| `connector.set.<code>`, `connector.remove.<code>`, `services.list` | with `PAI_SERVICES=on` (Queue #4710, "A person's linked services" below, [services.md](services.md)): a service of the person's linked or unlinked, by V1's codes (`gmail`, `gmail-app`, `google_calendar`, `google_drive`, `notion`, `figma-api`, `figma`, `github`, `linear`, `asana`, `ahrefs`, `facebook`, `slack`, `mondaydotcom`, `hubspot`, `amplitude`); a set's data fetched from the backend, never carried. `starting` at once, then `success` with `{"connector", "scopes"}` (a remove `{"connector"}`) or `failure` with why; `services.list` is `{"connected": [{"code", "account", "expired"}]}`. `can` says `services` for the `connector.*` kinds. Without the switch, V1's "not on this lamp" |
| `apps.install`, `apps.list`, `apps.start`, `apps.stop`, `apps.remove`, `apps.settings.get`, `apps.settings.set` | with `PAI_STORE_APPS=on` (#7415 piece 4): the apps installed from the Store. `apps.list` is `{"apps": [{"id" (the manifest's name), "title", "version", "state" (`installing`, `removing`, `running`, `stopped`, `stopped_after_failures`), "grants", "net", "logs", "phrases", "triggers", "settings" (the schema), "values", "skills", "panel", "connected"}]}`, from the installed manifest (`current/lamp-skill.json`), the helper's marks, systemd (`systemctl show`, at most 2 s a call, killed past that, so a hung systemd leaves an app as stopped and never stalls the loop) and pai-control's `app_state`; `{"id"}` of the others; `apps.start`, `apps.stop` and `apps.remove` are refused while an install or remove of the app is under way; `apps.settings.get` says so when pai-control can't be reached or refuses (it never shows "nothing set"); `apps.remove` records the owner's yes in pai-control (`app_yes_record`, the installed version and package SHA-256, no grants, `net` and `logs` false) and then asks the helper, which waits until the app's processes are gone; `apps.settings.set` `{"id", "values"}` is checked against the schema by pai-control, all or nothing, and its refusal (the key and why, as pai-control says it) goes back to the phone as said, pai-cloud adding no check of its own. The list's `state` is `installing`, `removing` (the page says "Removing…"), `running`, `stopped` or `stopped_after_failures`. A helper that has not answered in 20 s is not a failure: `apps.install` then answers `success` with `"installing": true` (the staged file stays while the helper may read it, and pai-cloud's watcher deletes any staged `.tar` or `.part` left more than 10 minutes, the owner's yes window) and `apps.remove` `{"id", "removed": false, "removing": true}`; the list tells the truth, and a helper that never answers is covered by pai-control's yes expiring at 10 minutes: a fresh install that then never lands is not listed (an app is listed once its folder is there), its `installing` mark clears at the next boot's sweep, and the staged file is gone by the watcher's cleanup; the owner installs again. There is no cancel op. `apps.install` `{"id", "url", "sha256", "version"}` (an optional `request_id` said back; nothing else) is taken `starting` at once, one at a time: the Store URL checked as `skills.install`'s, the package fetched here into the staging folder (`/var/lib/pai-apps-staging/<sha256>.tar`, at most 18 MiB, no redirect), its SHA-256 and its manifest's name and version held to what was asked, the owner's yes recorded in pai-control for it (the key carries the `net` and `logs` the helper's record holds, like grants: an install what it turns on, an update only the grants, `net` and `logs` it newly asks, so an update turning the internet on is never a yes to "no new grants"), the helper asked to install the staged file by its path, the staged file deleted either way (an install that breaks off unexpectedly still answers `failure` and frees its place); then `success` with `{"id", "version", "updated"}` or `failure` with why. Pushes while it runs: `app.stopped` `{"id", "reason"}` once when an app gives up after its restart limit, and `app.panel` `{"id"}` when its panel moved (at most a minute apart per app); the first look after a start says nothing of what was already so. `can` says `apps` and each kind. **Who may ask:** only the lamp's own account channel (`online::commanded`), the owner's; no kind reads a person from the payload. `failure` carries the reason as the helper or pai-control gave it, in plain words. Without the switch, V1's "not on this lamp" |
| `control.code` (`{"grants": [...], "seal_to", "request_id", "say_pin"}`, `say_pin` optional, false when absent), `control.clients` (`{}`), `control.revoke` (`{"client": "c_1"}`), `control.code_cancel` (`{}`), `control.take_back` (`{}` or `{"client": "c_1"}`), `control.set_grants` (`{"client": "c_1", "grants": [...]}`) | with `--control-admin-socket` (#5299, "The developer door" below): a pairing code for a developer computer, sealed to the app's one-time key, as `{"sealed": {"v": 1, "enc", "ct"}, "until_unix_ms", "shown", "pin_said"}`, the lamp saying the start of its pin aloud; the code dropped, `{"dropped"}`; the paired computers as `{"clients": [{"id", "name", "grants", "paired_at_unix_ms"}]}`; a computer revoked, `{"revoked", "saved"}` (with `why` when `saved` is false); the lamp taken back from one computer or every one, `{"taken": N}`, the computers still paired. `failure` with a short reason the app shows as is. Listed in `can` only while pai-control's admin socket is there. **Who may ask:** only the lamp's own account channel, the same guard as `faces.add_photo` and `guard.on` (`online::commanded`), and that channel is plain too until broker TLS ("Limit" below). Without the option, V1's "not on this lamp" |
| anything else (`add_channel`, the other `skills.*`, the other `face.*`, `tts.*`, the other `led.*`, …) | V1's `failure`, `"not on this lamp: <kind>"` |

### News for the phone, unasked (`messages/out`)

With `PAI_MESSAGES=on`, or `PAI_SKILL_MESSAGES=on` (7 Nov, #1685: these
lines only, nothing else of texts), a skill's short line for the person's phone, as
guard mode's "Someone was at your desk at 14:31, for about 2 minutes.", goes
up on `fd_channel` with nothing asked first: V1's `chat.event` with no run,
its `data.event` a `task_news` event with its own `id` and `time` and the
skill's text whole, as the voice's unasked task news (`crate::unasked`,
[messages.md](messages.md), "Unasked texts"). At most 6 in any hour, in
order, one heard again dropped; at most 4 wait while the broker is away and
go on reconnect, each kept until the broker's ack. A named text (guard mode
with `PAI_GUARD_NAMES=on`, `MessageOut::unnamed` and `named`, #2562) goes
named only when it is sent as it is taken and the eyes' `tellable`, read
just then beside `PAI_CLOUD_KNOWN_FILE` (`pai_msgs::known::still_tellable`),
still has a yes from each one it names; else, and held or owed, it goes as
its unnamed words, so a late, held or retried text never names anyone who
took their yes back. It is also sent unnamed when a send of pai-cloud's own
is still not acknowledged, since the MQTT client may hold it behind that one
(a broker's receive maximum) past the eyes' word. The journal says each
once: "a named text sent as unnamed: the eyes did not confirm each yes as it
went", "a named text sent unnamed: an earlier send was still
unacknowledged", "a named text held as unnamed: the broker was away". The journal says one line
a piece, the skill and the count, never the text.

### The owner's desk and Hydrate bottles (`devices.*`, #7470)

With `PAI_DEVICES=on` (off unless set, `PAI_CLOUD` too) the lamp asks the
cloud about the owner's desks and Hydrates, the first kinds the lamp sends up
as questions. Each ask goes on the lamp's own channel in its envelope
(`{"type":"data","device":"lamp","id":<its id>,"kind":…,"data":{…,"req_id"}}`):
`devices.list.get`, `devices.state.get` `{device_id}` and `devices.command`
`{device_id, command, data}` (`goto_height` `{value:"110"}`, 60 to 132 cm, or
`stop`). The cloud's reply comes down as `cmd:"data"` with the same `req_id`:
`devices.list`, `devices.state`, `devices.command.result` (`ok`, `refused` or
`error`; `ok` means handed to the desk, not that it moved), and its news as
`devices.event` (`hydrate.sip`; `desk.height` later). The cloud checks that the
lamp's owner owns the device; the lamp holds no token. `pai-cloud` takes the
asks from the voice's `devices/ask` and puts the replies on `devices/answer`
and the news on `devices/event` ([msgs.md](msgs.md), "The devices contract"):
only a device the last list gave is asked about, a `stop` goes first and
cancels commands still waiting (it has its own limit of 60 a minute, apart from
the 20 of the others), an ask not answered in 8 s is answered `timeout`, one the
MQTT client would not take (its queue full) is answered `busy` at once, and
none is kept for a reconnect (`crates/cloud/src/devices.rs`).

### The light: V1's colours on this lamp's

V1's resting light is any `[r, g, b]`. This lamp's light is the person's
own, as a voice asks for it: on or off, one of ten colours by name, a
level from 1 to 5 (`pai_msgs::Light`). So a colour the app sends is the
nearest of the ten (its channels against each colour's tint, both scaled
to their brightest, `Light::TINTS`, the table the ring draws from), at the
level its brightest channel reaches, rounded up so a faint colour is the
lowest level and not off. A light is told to the app as its tint at its
level's share of 255, so each of the fifty lights read and saved unchanged
is the same light. Two differences from V1 the page should know:

- a colour between two of the ten comes back as the nearer one: the page
  shows what the lamp took, from the reply;
- the light lasts until the board restarts, as a voice's does
  (`docs/ring-choreography.md`), where V1 keeps the choice on disk; after a
  restart the page reads `default`.

## Where things are kept

- **Setup's account**, `/etc/pai/setup/backend.json`, root's, 0600:
  `device_id`, `mqtt_endpoint`, `mqtt_port`, `mqtt_username`,
  `mqtt_password`, `fa_channel`, `fd_channel` and `llm_base_url`, as the
  app's setup request sends them. Setup writes it (#1401, `setup.md`), and
  `tests/it/setup.rs` reads the product's own setup settings and setup's own
  writer, so the unit's path and the fields can't drift from setup's. The
  voice's key stays in `/etc/pai/voice/credential`.
- **The unit** (`deploy/product/pai-cloud.service`) runs it as `pai` and
  hands it those two files and `lamp-update`'s `state.json` (for the build
  until `lamp-update` says one on the bus) through `LoadCredential=`, so no file is widened. It starts only once all
  three are there and setup is done. It sets
  `PAI_CLOUD_KNOWN_FILE=/run/pai-eyes/known` (#2562): beside it, the
  eyes' `tellable`, read as guard mode's named text goes. Read only, as
  `pai`, under `ProtectSystem=strict` (`/run/pai-eyes` is 0755 and
  `tellable` the eyes' 0600 file of the same user); missing or unreadable,
  the text goes unnamed.
- **On in the product (#1815).** The unit itself carries
  `Environment=PAI_CLOUD=on`. V1's `os-server` holds the same client id,
  so the unit stops it as `pai-cloud` really starts:
  `ExecStartPre=-+/usr/bin/systemctl stop os-server.service`, as root, and
  going on where there is none.
  - **Not `Conflicts=`:** systemd queues that stop with the start job, before
    any condition is checked. So a `pai-cloud` skipped for want of setup's
    account (a lamp set up under V1, or put back to it) would still stop
    `os-server`, and the app would see the lamp offline. That breaks the
    #1418 rule that an off `pai-cloud` never stops it (the reviewer on
    #1909).
  - **Shown on lamp-c0a4** (systemd 252) with stand-in units:
    - `Conflicts=` with a condition that fails stopped the stand-in;
    - `ExecStartPre=-+` with the condition failing left it running;
    - with the condition met, it stopped the stand-in and started;
    - with no such unit, it started.
  - **What it leaves open:** with no `Conflicts=`, an `os-server` started
    later, by hand or by a V1 timer, is not stopped, and holds the same
    client id beside `pai-cloud`. Each then pushes the other off the broker
    in turn. That only happens on a lamp put back to V1 with lampOS's units
    still enabled, which should be masked there (the reviewer's P3 on
    #1909).
  Install enables it with the lamp, and `pai.target` starts it once
  setup's marker is there (`pai-setup-done.path`). Setup writes
  `backend.json` before the marker. So a Lamp 2 set up from the app shows
  online straight away, and again after a reboot, with no `cloud-on.sh`.
  To keep it off on a lamp, mask it (`systemctl mask pai-cloud`). A kept
  drop-in or edited `store.env` that sets `PAI_CLOUD` to anything but `on`
  leaves it saying `off: PAI_CLOUD is not on`; install and `check-units`
  name such a file ([install.md](install.md), step 5).
- **The lamp's name in the app**, `/etc/pai/setup/display-name`, root's,
  0644, one line, written only by root's helper after a `device.rename`
  (#1959). `system.info`'s `host.device_name` is it, else the host's name as
  before. The reset removes it.
- **Never printed:** the broker's password and the key appear in no journal
  line and on no bus topic; the account's debug form hides them.
- **The reset** empties `/var/lib/pai-cloud` (with the reports' queue and
  the person's later choice on them) and removes
  `/etc/pai/setup/backend.json` and `/etc/pai/setup/reports.json`
  with the rest of the person's data.

## A restart from the app (#2193, `system.reboot`)

Always answered (#4867).
`pai-cloud` restarts nothing itself: it
sends `{"restart":"lamp"}` to setup's change helper on
`/run/pai-setup-change/change.sock` (`pai-setup change`, root's, on every
lamp; [setup.md](setup.md), "Changed after setup"), and waits at most 2 s
for its one line back, as for the eyes' answer to a photo. A product lamp
has no keeper, so the keeper's own socket (`pai-keeper restart-asked`,
[keeper.md](keeper.md)) is not asked; both helpers share one copy of the
request, the answer and the update lock (`pai_keeper::restart`). The
helper refuses while an update installs, and otherwise answers first and,
holding the update's lock, restarts `pai.target` once the voice has
rested between turns (5 s; at most 45 s, then all the same), so the app's
`success` leaves before `pai-cloud` is stopped with the rest of the lamp.
A helper not there is "the lamp's settings are not running"; one that does
not answer within 2 s, "the lamp's settings did not answer in time".
Pinned in `tests/it/app_contract.rs`, with a stand-in helper that answers with
the helper's own code against a real update lock.

Whether the app's "restart" should reboot the machine, as V1's does, is
the first builder's answer on #2193; until then it restarts the lamp's
parts.

## The lamp turned off from the app (#3697, `system.shutdown`)

Off unless `PAI_SHUTDOWN=on` (the switch of every way a person asks to
turn the lamp off, `switches.md`), on in the product since the button's and the app's
checks (#3697, #3698; #4867). The app's off button (Mobile, #3698)
sends it. `pai-cloud` turns nothing off itself (it is not root): it sends
`{"shutdown":"lamp"}` to setup's change helper, as the restart above, with
the same 2 s bound. The helper takes lamp-update's lock without waiting:
held by an update, or not checkable, it refuses with why. Otherwise it lets
the lock go, answers `{"done":{"shutting_down":true}}` and starts
`pai-setup shutdown`, which says it is going to sleep, rests the lamp,
stops its parts, lets the body go, lights the ring and powers off
([shutdown.md](shutdown.md)). That runner takes the update's lock again
itself, waiting up to 5 s (`shutdown::LOCK_WAIT`) for the helper, which
lets go of it as it exits. An update that holds it past that is not cut:
the runner refuses and its journal says so (`pai-setup: shutdown:
refused: …`), and the app has already heard `success`. `pai-cloud` keeps
the helper's yes for 60 s (`lamp::YES_KEPT`): an app that asks again before
the lamp is down gets the same `success`, and the helper is asked once. A
lamp still on after that wasn't turned off, so the helper is asked again
and the app hears why. The runner's refusal never reaches `pai-cloud`, so
a tap within those 60 s still gets the kept `success`; 60 s is the bound. A refusal is not kept, so the app may ask again once
the update is done.

`system.info`'s `can` lists `system.reboot` and `system.shutdown` only while
their switches are on in `pai-cloud`'s unit. The helper is not probed: it
ships in the same build as `pai-cloud`, so the build that has the switch
has the helper that answers it.

The request and its replies, for the app (V1's `data` envelope):

- **Asked:** `{"cmd":"data","kind":"system.shutdown","data":{}}` (or
  `"kind":"system.reboot"`). `data` is not read.
- **Taken:** `{"cmd":"data","kind":"system.shutdown","status":"success","data":{"shutting_down":true}}`
  (`{"restarting":true}` for the restart), said before the lamp goes down.
  The lamp then drops off the broker; for the shutdown it does not come
  back until it is powered on again.
- **Refused:** `{"cmd":"data","kind":"system.shutdown","status":"failure","error":WHY}`,
  where WHY is one of: `an update is being installed: try again once it is
  done`; `the update's state could not be checked: …`; `the lamp's settings
  are not running` (the helper is not there); `the lamp's settings did not
  answer in time`.
- **Off:** `"status":"failure","error":"not on this lamp: system.shutdown"`,
  and the kind is not in `can`.
- **Asked again** after a `success`: the same `success`, nothing asked again.

Pinned in `tests/it/app_contract.rs` with the stand-in helper.

## A face from the app's photo (#1968, `faces.add_photo`)

Off unless `PAI_PHOTO_FACES=on`, with the photo folder
(`PAI_EYES_PHOTO_DIR`, the folder given to `pai-eyes --photo-dir`) and
the eyes' request socket (`PAI_EYES_WHO_SOCKET`). On in the product
since 9 Nov (#5750): pai-cloud's, the eyes' and the voice's product units
set all of it, pinned by `crates/update/tests/install.rs`.

- **The folder is `/run/pai-photos`**, `pai`'s at 0700, made at boot
  by the product's tmpfiles (`deploy/product/pai.conf`), and pai-cloud's
  unit may write it (`ReadWritePaths=-/run/pai-photos`). It belongs to
  neither unit, so it is there before both start, and an eyes or pai-cloud
  stop, crash or update removes it from under neither (Reviewer-lead on
  #2263). A folder in the eyes' own `/run/pai-eyes` was made by the eyes
  after pai-cloud's namespace could be set up, and went with every eyes
  restart: then read-only to pai-cloud under `ProtectSystem=strict`, and
  every `faces.add_photo` failed until pai-cloud restarted (reviewer-two
  and Reviewer-lead on #2263, Mobile on lamp-0c89).
- **A lamp switching it on** without the product units (a lamp-4ace or a
  moved lamp) sets both units, each in a drop-in. pai-cloud's takes the
  three variables:

      [Service]
      Environment=PAI_PHOTO_FACES=on
      Environment=PAI_EYES_PHOTO_DIR=/run/pai-photos
      Environment=PAI_EYES_WHO_SOCKET=/run/pai-eyes/who.sock

  The eyes' unit gives `--photo-dir` on its command line, so its drop-in
  clears `ExecStart=` and repeats the product's line (`systemctl cat
  pai-eyes`) with `--photo-dir /run/pai-photos` at its end:

      [Service]
      ExecStart=
      ExecStart=/opt/pai/eyes/current/pai-eyes ... --photo-dir /run/pai-photos

  The voice's asking at the lamp is its own switch (`PAI_PHOTO_FACES` on
  pai-voice, `docs/switches.md`).
- **On a lamp whose tmpfiles aren't yet the update's**, the folder isn't
  there: the `-` lets pai-cloud start anyway, the eyes start without photos
  (they answer `photos_off`, and their camera, presence and recognition run
  as before), and `systemd-tmpfiles --create /etc/tmpfiles.d/pai.conf`
  then a restart of pai-cloud makes it work. Run that before setting the
  eyes' `--photo-dir`.

pai-cloud and the eyes are both `pai`; the eyes refuse a folder open
to others, and make it at 0700 if it is missing (`photo::ready`).

- **Only the lamp's own account:** the kind comes over the lamp's `fa_channel`
  like every other, which only its signed-in account may publish to
  (`crate::online`).
- **The photo** is checked: a name of 1 to 40 characters, and base64 that
  decodes to a JPEG (`FF D8`) of at most 8 MiB (`photos::asked`). Then it's
  written as a **new** file, `app-<ms>.jpg`, at mode 0600 in the folder.
  The eyes are asked `{"remember":NAME,"photo":FILE}` with a 2 s deadline,
  kept short because it's waited for on the runtime that keeps the broker's
  connection alive.
- **Never kept:** the eyes read it once and remove it. pai-cloud removes it
  too afterwards, answered or not, so a photo the eyes never took doesn't
  stay (`photos::add`).
- **The answer** is the eyes': `added` (unconfirmed) or `remembered`.
  Otherwise their reason in the person's words: no face, more than one
  person, the face too small, not readable, known by another name, a name
  that can't be kept, no room, photos not taken. `the lamp's eyes did not
  answer` when they didn't.
- **Then at the lamp** the voice asks the person once (`PAI_PHOTO_FACES=on`
  in the voice, `docs/eyes.md`, "A face from a photo"). No answer or no
  deletes the face, and so do 30 days unconfirmed.

Tests (`photos.rs`): the switch needs both absolute places; the name and
the JPEG checked, too long, empty, not base64, not a JPEG and too large
refused; the photo written 0600 as a new file, the eyes asked for it by
name, and gone afterwards, also when nobody answers; the eyes' reasons said
plainly.

## The faces it knows (#2192, `face.list` and `face.remove`)

There wherever the eyes' request socket (`PAI_EYES_WHO_SOCKET`) is named. The Lamp 2 page's list of faces, and removing one:
the privacy half of the photo faces (Mobile on #1396, mobile-P3 item 3).
pai-cloud keeps nothing; both go to the eyes as the voice's own asks do.

With `PAI_ONBOARDING_WALK_V2=on`, Eyes accepts the existing app forget
request only from the kernel-qualified `pai-cloud.service` running as
`pai`. It resolves the identity against the current v2 inventory and queues
the same durable erasure writer used by typed Voice requests. A fresh face or
camera permission is not required to erase an identity. Capture and known-face
state are revoked before queued storage work; the reply reports success only
after that work completes. The existing two-second Cloud deadline and stable-ID
memory-removal fields remain. An unavailable or ambiguous identity inventory,
full queue or storage failure is a refusal, not a completed removal. Other
legacy mutations remain refused during the trial. This changes neither the
named-face inventory shown by the current app nor Voice's capture proof rules.

**Switch-on blocker:** this Eyes acknowledgement does not yet clear Voice's
v2 setup owner/receipt checkpoint. Its legacy `owner_gone` notification is
deliberately refused without the required receipt binding. Authenticated
checkpoint reconciliation is a separate required correction; the trial stays
off until it is implemented and read. Do not bypass that guard or describe
this scoped Eyes erasure as forgetting everywhere.

- **Only the lamp's own account,** over its `fa_channel`, as `faces.add_photo`.
- **`face.list`** asks the eyes `{"list":true,"waiting":true}`, an ask only
  pai-cloud makes, and answers each name with
  `waiting`: `false` for a face kept on its person's yes, `true` for one from
  a photo still to be confirmed at the lamp. Nothing else of the eyes'
  answer is passed on: never a print or a photo (`faces::listed`).
- **`face.remove`** takes the person off all of the lamp (the first builder
  on #2199, 13:08). It checks the name as `faces.add_photo` does, then asks
  the eyes `{"forget":NAME}`: their own forget, which takes the person's
  prints, their familiarity number, a face from a photo by that name, and
  their name in set-aside records. If set-aside records couldn't all be
  searched, the forget waits for them (#1586) and the answer says
  `finishing`. Then, unless the app asked for the face only, memory is
  asked `{"op":"forget_person","person":ID}` for the person's id
  (`faces::person_id`, the voice's `p-` and 16 hex digits of the name's
  hash), which forgets them and their rules (`r-`, the same digits) in one
  request (memory.md, "Forgetting a person"). With the stable memory id
  (#2176), the id the eyes say too, and the name's own only when the eyes
  say it is nobody else's (`name_id_free`, #2330; memory.md): one
  `forget_person` for each. Memory then tells the lamp's other parts on
  `memory/forgot`, as for "forget everything" by voice. `memory` says
  `forgotten` only when each was done, else `kept` with a `reason`: memory
  not reached, refused, or not given to pai-cloud (no
  `PAI_MEMORY_FORGET_SOCKET`), so the app never says gone when it isn't.
  "Forget my face" at the lamp stays the face only (eyes.md), but with the Days memory it takes the known person's memory
  too (#2850).
- **`entirely`** (agreed with the mobile app): `true`, or left out as
  before, is the eyes and then memory; `false` is the eyes' forget only,
  and the answer carries `"memory": "not asked"`; any other value is
  refused before the eyes are asked. A remove `entirely` of a face the eyes
  no longer know (after a face-only remove, or a retry after `kept`) still
  asks memory for the name's id while the eyes say nobody else holds it,
  and answers `"face": "already gone"` with `"memory": "by name only"` (a
  person renamed under `PAI_MEMORY_STABLE_ID` keeps theirs under their
  first name's id, which nothing could look up then) or `kept` (Third on
  #2563); a
  face-only remove of an unknown face is refused as before. `{"entirely": true}` with no name is
  refused by the name's check, ending `; entirely is taken`: that refusal
  is the app's probe for its two choices (Mobile on #2563). A lamp of
  before `entirely` refuses it plainly (and would forget memory too on a
  face-only remove), and a lamp without `face.remove` answers `not on this
  lamp`.
- **`PAI_MEMORY_FORGET_SOCKET`** is memory's narrow socket
  (`pai-memory --forget-socket … --forget-group …`): mode 0660 for one
  group, taking `forget_person` only, so pai-cloud can forget a person and
  read nothing; pai-cloud's user must be in that group. Memory's own
  socket (`PAI_MEMORY_SOCKET`, 0600) is no longer asked by pai-cloud,
  with no fallback to it. The product units set both (A8, #6852):
  `/run/pai-memory/forget.sock`, for `pai`, pai-cloud's own group,
  and asked on every removal. A lamp without them answers
  `kept`, and the app shows that the person's memories stay on the lamp,
  never "removed" alone.
- **A face already gone can't take its memories from the page.** After
  "forget my face" at the lamp, or a remove whose photo face couldn't be
  let go after the people's forget ran, the eyes no longer know the name:
  a remove then answers "the lamp doesn't know that face", and memory isn't
  asked. Their memories stay until "forget everything" at the lamp, or an
  ask for memory alone, which isn't built.
- **By hand on the lamp, with no app: `pai-cloud face-remove NAME`**
  (`face_remove.rs`, A8). The same remove the app's "Remove" makes with
  `entirely: true` (`faces::remove`): the eyes' forget, then memory's
  `forget_person` for each id the eyes' answer names, and no reminders: it
  has no schedule, while the product's app Remove also cancels the reminders they set. No switch, no broker and no
  socket of its own: it only connects to the eyes' socket
  (`/run/pai-eyes/who.sock`, or `PAI_EYES_WHO_SOCKET`) and memory's
  (`/run/pai-memory/memory.sock`, 0600 to memory's user, or
  `PAI_MEMORY_FORGET_SOCKET`'s narrow one). So it runs as root, in a login
  session (`sudo` over ssh), the one caller the eyes take a request from by
  hand (their who socket's caller check, eyes.md "Who is there"): any other
  user, `pai` included, is
  refused before a socket is touched (`refused: run as root`). Memory's socket is checked first
  (`access(2)`, write, as the real user): one this user can't open, or
  that isn't there (as root, only that), is refused before the eyes are
  asked anything, naming the socket and asking whether pai-memory is
  running, so the face
  never goes while memory keeps the person (Reviewer-lead's P3 on #6580).
  Stricter than the app's: a name the
  eyes don't list (`{"list":true,"waiting":true}`, any case) is refused
  with the names they know, and nothing is forgotten, so a mistyped name
  never forgets a by-name id. It prints one line, `removed: ` and the app's
  answer with `people`, the memory ids asked, or `refused: WHY`. The exit
  is 0 only when the face and memory both went, 1 otherwise (memory `kept`
  included), 2 for a wrong call. The units are left
  as they are.
- **The eyes check who asks:** they take `{"list":true,"waiting":true}`,
  `{"forget":NAME}` and `{"remember":NAME,"photo":FILE}` from pai-cloud as
  the kernel names it (`pai-cloud.service` run as `pai`). Of the other
  parts running as `pai`, only the developer kit's bridge may ask
  anything there, its four requests (`forget` among them) while Connect SDK
  is on; any other is answered `{"error":"authority"}` (eyes.md, "Who is
  there", who may ask).
- **2 s** for the eyes' answer, as `faces.add_photo`'s, for the same reason.

Tests (`faces.rs`): the switch needs the eyes' socket's absolute path; the
list as names and `waiting` only, an empty one, and the eyes' error
refused; a remove's name checked, and each forget answer said; memory's id
the voice's, asked for the person and their rules, and `forgotten` only
when both were done; both asked over the sockets, and nobody answering
said. `tests/it/app_contract.rs` pins what the page reads of both (`memory`,
and `reason` with `kept`), in V1's envelope, and both refused without the
switch. `online.rs`: only the lamp's own account channel commands it
(`commanded`). `face_remove.rs`: root only, the product's
sockets unless given absolute, an unknown name refused with nothing asked to
forget, a known one in any case removed from the eyes (in their spelling) and
memory with each id said, a waiting face removed, memory's refusal a failure,
memory out of reach refused before the eyes are asked, and eyes that don't
answer refused.

## The lamp's timers and reminders (#2195, `schedule.list`, `schedule.cancel`)

Always answered, on pai-schedule's default socket unless `PAI_SCHEDULE_SOCKET` names another (#6851). pai-schedule keeps every timer and
reminder (`/run/pai-schedule/call.sock`, 0600, the parts'
own user, which pai-cloud runs as; `PAI_SCHEDULE_SOCKET` names another).
pai-cloud asks it through `pai_actions::schedule::Adapter`, the client the
voice's `list_reminders` and `cancel_reminder` go through: a cancel first
reads the store's identity and revision, and is sent with them as its
compare-and-set guard; every page is checked; and its failures are fixed
sentences that never carry a reminder's words (`crate::schedule`). By
voice, each line hears and cancels only its own and the room's, the ones
set by no one (#4527's P2, #4710, [schedule.md](schedule.md)). The app
is the owner's view: it lists and cancels every one, and their words then
pass through the broker to the app, where before they left the lamp only to
the voice's model. With the switch, `face.remove` with `entirely` also
cancels every reminder the person set (`reminders: {"cancelled": n}`, or
`{"kept": …}` when the schedule could not be reached); without the switch
the answer is as before, with no `reminders`. Tests: `app_contract.rs`'s
`schedule_list_and_cancel_answer_with_the_switch_and_are_not_here_without`.

## The lamp's software update (#2194, `update.status`, `update.check`)

lamp-update says on
the bus, as a kept value, `update/status` (`pai_msgs::UpdateStatus`,
`pai_update::status`): the build its records say the lamp runs, what its
round is doing now (`checking` the channel, `fetching` and checking the new
build's files beside the old, `switching` at a quiet moment, `watching` the
parts for a minute after, `restoring` while a rollback puts the previous
build back and watches it, `idle` between rounds), and how the last round
ended, by the outcome's name (`up-to-date`, `switched`, `refused`,
`rolled-back`, `failed`, ...) and the build it was about. It carries no reason
text, which may name paths. A round that refused, failed, rolled back, was
unreachable or found no quiet moment also says where it stopped by a fixed
name, `reason`: the phase it was in (`checking`, `fetching`, `switching`,
`watching`, `restoring`), or `models` for a build whose models wait for the
models switch. A round's end says when it began, `started_at_unix_ms`. A
round that ends before its first phase, such as one that finds the update's
lock taken, has neither. A new lamp-update's confirmation of its own
switch is an end too, `self-confirmed`, after the `self-switched` that
began it. A restart restores the phase and verified target when recorded,
but omits the start time. A refused, failed, rolled-back or self-put-back
end also carries an optional fixed `last.cause` (see [update counts](#update-counts)).
Older records may lack these fields. pai-cloud answers from that value and never
reads lamp-update's records, which stay root's alone (0700). Before
lamp-update has said anything, `now` is `unknown`. Only a round that acts
(`--apply on`) says it. The last result is read back from lamp-update's own
log when it starts, so a restart, a reboot or its own switch never says it
as none. The value is said again every minute and lasts three: `stale` is
true when lamp-update stopped saying it (it died mid-round), and its `now` is
then not to be believed. Tests: `app_contract.rs`'s
`the_software_update_is_answered_from_lamp_updates_status`, and
`lamp-update`'s `status` tests and `a_round_with_nothing_to_change_only_checks`.

### The round under way (#5473, `round` in `update.status`)

For the app's Software update screen, which shows the build a round goes
to and the time left. While a round runs (`now` is not `idle`),
`update/status` also carries `round` (`pai_msgs::UpdateRound`):
`started_at_unix_ms`, when the round began (its `checking`);
`step_started_at_unix_ms`, when the phase `now` names began; and `target`
(`{"sequence", "commit"}`), the build it goes to. `target` is said once the
round has read the channel's build, checked its signature and channel, and
found it newer than the lamp's and not one put back on it. It is absent
before that, and in a round that ends without reaching it: the channel's
build is the one the lamp runs or older, unreachable, not published, refused
on those first checks, or needs a newer updater first. Later checks in the
same round (its units, models, settings and plan) can still refuse a build
already said as `target`. While `now` is `checking` the app may briefly
show it, and the round's end then clears it with `idle`. From `fetching` on,
`target` is the build being installed. In `restoring` it is still the build
that was tried. Times are the lamp's clock in Unix milliseconds. A
round that ends goes back to `idle`, with no `round`; the next starts
afresh. pai-cloud passes `round` on as lamp-update said it, and leaves it
out, without refusing the page, when it comes with `idle` or with a step
that began before its round. It only adds fields: a round does what it did
before, and an older app or reader passes over it. pai-cloud pushes none
of it, so the app reads it by asking `update.status`. Tests: pai-msgs'
`an_update_status_carries_the_round_under_way_only_when_set`,
lamp-update's `a_round_says_its_target_and_when_it_and_its_step_began` and
`a_new_build_is_installed_beside_the_old_and_switched`, and
`app_contract.rs`'s
`the_software_update_is_answered_from_lamp_updates_status`.

### Harness's install (#5197, `harness` in `update.status`)

With `LAMP_HARNESS_AT_ONBOARDING=on` in lamp-update's own unit (or unset on
a product lamp, on by the build's default, #5229), the status
carries `harness` (`pai_msgs::HarnessInstall`), Harness put on the lamp
before its sign-in (`docs/install.md`, "Harness before the sign-in"):
`{"install": "absent"|"installing"|"installed"|"failed", "revision",
"at_unix_ms", "version"?, "pinned"?, "error"?, "from_version"?, "message"}`. `error`, with
`failed` only, is one of `pin_unreadable`, `pin_fetch`, `pin_mismatch`,
`timeout`, `installer`, `no_user`, `not_started`, `serve` (a pinned
install's files not handed to the installer: no listener on 127.0.0.1, or
no file for its script), `version` (a pinned install whose `harness
version` is not the pinned one, or says none; Harness is there, but not as
pinned), `upgrade` (a move of an older Harness to a newer pin failed and
the older one was put back, #5957); `from_version`, the older version, is
there only with an `installing` that moves it ("Updating Harness on the
lamp.") or with `failed` and `upgrade`, and absent otherwise; `message` is fixed
plain English for `install` and `error` (`HarnessInstall::message_of`),
shown by the app as it is; `revision` goes up by one at each change and
never on a read. Without the switch, or from an older lamp-update, there
is no `harness`, and the app shows no Harness step. pai-cloud leaves out
a `harness` that fails `HarnessInstall::check` and answers the rest.
lamp-update says the value again within 2 s of a change of `harness`; the
app reads it by asking `update.status`, as pai-cloud pushes nothing of it.
A failed install is tried again after the next round that reaches the
channel, up to date or not, so `update.check` is its retry; an `installer`
or `no_user` failure only after 30 min; a `serve` failure at the next
round; a `version` failure stays while Harness is there; an `upgrade`
failure is tried with the same pin after 24 h. Tests:
`app_contract.rs`'s `the_software_update_is_answered_from_lamp_updates_status`.

### Check for update (#4153, `update.check`)

With the same switch, the app's Check for update asks `lamp-update serve`
for its next round now instead of after its wait (`--every-s`, 15 minutes).
pai-cloud only asks: it says one `update/check` (`pai_msgs::UpdateCheck`,
empty, a stream nothing keeps), and `serve` reads it between rounds, looking
once a second. The round is the same round: the same lock, a quiet moment
before any switch (nobody heard or answered for 45 s, or the lamp asleep or
muted), and `--apply` as set, so a tap never installs in the middle of a
conversation. The reply is `update.status`'s object with
`"check": "started"`; the app then follows the round on `update.status`.

**Failed start.** When present, `update.status.retry` carries only
`sequence`, `cause` (`part_unwell`) and `attempts` (1 or 2). It reports
installation attempts, including a successful retry. The original cause
stays separate from the last outcome. An owner check cannot clear this
refusal or renew a spent attempt. The next eligible round rechecks health.

**A refused build and the owner's retry (#6266).** `update.status` says
`refused` when the lamp has put back a build newer than the one it runs and
blocks it: `{"sequence", "reason", "at_unix_ms"}`, `reason` a
fixed name and never the refusal's text (which names paths and parts):
`cut_short` (switches cut short by power loss or a reboot, three in a row),
`held` (a part held still by a passing local state, a kept unplug request,
right after the switch), `part_unwell` (a part not well after it) or `other`
(the switch's own steps). Absent when none is. The app offers a retry:
`update.check` with `{"retry": SEQUENCE}`, a whole number. Outside the startup
limit this drops the refusal before the round, so the round takes it again. A sequence that
is not refused is a plain check, and a build that is really unwell is refused
again by the round itself, so a retry never loops. A `retry` that is not a
whole number is refused, `retry must be the refused build's sequence, a whole
number`, and nothing is sent. The same minute and the same refusals apply.

It is refused, in V1's failure shape with the reason the app shows:

- `a round is running`: `update/status`'s `now` is not `idle` or
  `unknown`. A stale value counts as it reads.
- `asked less than a minute ago`: pai-cloud took one within the last
  60 s (`UpdateCheck::AGAIN_AFTER`). A refused ask does not count.
- `lamp-update is not listening for a check`: nothing running reads
  `update/check`, so nothing would happen. That is an older lamp-update (one
  build apart, it never subscribes), a dry `serve` (without `--apply on`,
  which also says no `update/status`), or none running.

On `serve`'s side too a check that came while a round ran is dropped,
never kept for after it, and at most one a minute starts a round.
`started` means a running lamp-update has the check in its socket, not
that a round has begun: a lamp-update stopped between that and its next
look starts none, and the app sees it on `update.status` (`now` stays
`idle`, then reads `stale`). Tests: `answer.rs`'s
`the_app_asks_for_a_round_now_between_rounds_and_once_a_minute`,
`update.rs`'s tests, `app_contract.rs`'s
`the_software_update_is_answered_from_lamp_updates_status`, and
`lamp-update`'s `app_check` tests.

### Update now (#7517, `update.now`, `PAI_UPDATE_NOW`)

With `PAI_UPDATE_NOW=on` here and `LAMP_UPDATE_NOW=on` in `lamp-update` (both on in the product, `lamp-update` taking its switch from the carried
`/etc/lampOS/update.env`),
the app's Update now takes a build that waits for a quiet moment at once.

- **Who may ask.** Only the lamp's own account channel, as every kind
  (`online::commanded`: the whole `fa_channel` topic, which only the lamp's
  signed-in account may publish to). The bus keeps no list of who may say
  `update/check`, so pai-cloud first writes its mark,
  `{"at_unix_ms": <ms>}`, to `/var/lib/pai-cloud/update-now`
  (`pai_msgs::UPDATE_NOW_FILE`, 0600, in its own 0700 state folder, which no
  other part's unit may write), then says `update/check` with `"now": true`.
  `lamp-update` takes `now` only with that mark beside it: a plain file in a
  folder only its owner may write, at most 5 s old
  (`UpdateCheck::NOW_WITHIN`), each mark once (`update_now::Marks`). Any
  other `now` is a plain check, said in its journal with why.
- **When.** Never during the setup walk (`onboarding/pending`'s `walk`):
  the first update already runs before it (#6284), and the walk would be cut
  mid-step. Between rounds it starts one, not held to the check's minute; a
  round waiting for its quiet moment is taken over at its next look (once a
  second). A second tap, or any other moment of a round, is
  `a round is running`.
- **What the round does.** Everything as any round (the lock, the signature
  and refusals, the room on the disk, the reset and boot holds, the minute's
  watch and its put-back), but no quiet moment: it gives the voice up to
  10 s for 3 s of quiet (`round.waiting` `give_way`), then switches, quiet
  or not. With someone near, the voice ends its own reply and says once, in
  the owner's language, "I'm updating now. I'll be back in a minute." (vi
  "Mình cập nhật phần mềm nhé, một phút nữa mình quay lại."); a line heard
  meanwhile is answered with the same words and no chat. Nobody near, or
  the lamp asleep or muted: nothing is said, and it switches as soon as the
  voice is quiet (at once when muted).
- **What the app reads.** `update.status`'s `round` gains `waiting`
  (`quiet` while it waits for a quiet moment with the build installed
  beside, `give_way` during the voice's moment, absent otherwise) and
  `asked` (`now` for a round Update now asked for or took over). A wait for
  quiet that ran out (an hour) ends `not-quiet` with `reason` `switching`,
  its build still installed beside; Update now then starts a round that
  switches at once. `update.started` and `update.ended` carry
  `"asked": "now"` for such a round, from when it is seen. A put-back is
  `update.ended`'s `rolled-back`, `build` the build it went back to.
- **What survives.** Only the parts the build changes restart. Timers and
  reminders are pai-actions' on disk: one due while the parts restart is
  kept pending and said when the voice is back, marked late, never dropped
  (that is only 10 min past due, `TIMER_TOO_LATE_MS`; test
  `a_timer_due_while_an_update_restarts_the_lamp_is_kept_and_said_late_after`).

Tests: pai-cloud's
`the_owners_update_now_is_marked_and_asked_once_and_never_during_the_walk`,
`update_now_starts_a_round_or_takes_over_a_wait_for_quiet_and_nothing_else`,
`the_update_now_mark_is_written_whole_and_for_its_owner_alone` and
`an_update_now_round_says_so_in_its_events`; lamp-update's
`update_now::tests` (`a_now_check_counts_only_within_five_seconds_of_lamp_clouds_mark_and_once`,
`a_bare_now_from_anywhere_else_is_a_plain_check`) and the round's
`update_now_takes_over_a_wait_for_quiet_and_switches_within_ten_seconds_while_someone_talks`,
`update_now_from_the_start_waits_only_for_the_voices_moment` and
`without_update_now_a_talking_room_is_still_waited_for`; pai-voice's
`coordinator::give_way::tests`.

### The lamp's agents (#6240, `engines`)

Always (#6240), in lamp-update's own unit, the
status carries `engines` (`pai_msgs::EngineInstall` by name): the agents
the lamp's Harness has, for the app's agents screen: `hermes` always,
`openclaw` beside it (below), and every other engine Harness says the
lamp's own machine has (below; no fixed list, the lead's rule of 12 Nov:
"Harness has more than 10 agents"). The app draws one row per entry. Each is `{"state", "version"?, "reason"?,
"at_unix_ms"?}`; Hermes's is read from its install record
(`docs/install.md`, "Hermes on the lamp") as lamp-update keeps it:

| Hermes's record | `state` |
|---|---|
| Hermes off (its switch, or Harness's) | `off` |
| `absent`, or none | `not_installed`; `waiting` while a tap waits for a round |
| `installing` | `installing`; `frozen` while the install's watch holds it frozen (someone speaks) |
| `installed` | `installed`, with `version` |
| `failed` | `failed`, with `reason`: `no_memory`, `no_space`, `no_userns`, `interrupted` or `privacy_lost` as the record says, any other error `failed`; `waiting` while a tap waits for a round |

`at_unix_ms` is the record's, absent with `off` and with no record.

An agent the lamp has is never said `not_installed` (#9210; lamp-update's
`engines::runs`): with no record or an `absent` one, Hermes's or
OpenClaw's command there (`/var/lib/pai-hermes/.local/bin/hermes`,
`/var/lib/pai-openclaw/npm/node_modules/.bin/openclaw`, at any
version: an older build's, installed before the records) makes it
`installed`, with no `version`, even while a tap waits and while its
gateway has not started yet, so a switch to it is `switching`, never
`failed`/`not_installed` (Fifth's HOLD on #9578). No round of this build
leaves `absent` over a command it placed: an install that stopped part
way (npm placed the command, its config check never finished; a Harness
wait after an `installing`) writes `failed` with `interrupted`, tried
again in the next window. Over a `failed` record the command counts only
with its gateway unit (`pai-hermes-gateway`, `pai-openclaw-gateway`)
active as well (`systemctl is-active`, within 2 s, asked only then), so
the app still offers the install after one that stopped part way
(Seventh's HOLD on #9578). The command never changes the record
(`docs/install.md`).

`openclaw` is said as `hermes` is, always (#6240; V2's ask of 12 Nov,
since OpenClaw's installer #6226 landed): from OpenClaw's own install
record, `openclaw-install.json` in lamp-update's records (Hermes's shape,
with `node` beside `version`; written by OpenClaw's installer), none read
as `absent`. `off` with OpenClaw off on this lamp
(Harness's switch off); else `not_installed`, `installing` or `frozen` while the install's
watch holds a freeze, `installed` with `version` (the OpenClaw pin),
`failed`, and `waiting` while a tap waits for a round. Of OpenClaw's error
codes only `no_userns`, `privacy_lost` and `interrupted` are said as they
are, being in the app's list already; every other (`serve`, `timeout`,
`fetch`, `installer`, `version`, `old_node`, `config`, `entry`,
`gateway`, `not_started`, and any this build does not know) is `failed`,
so the app's `reason` list is the same for both agents. A record that does
not read is `failed`.

`codex` and `claude` (#9646, #9647, part 2) are said as `openclaw` is, from
their own records (`codex-install.json`, `claude-install.json`, without
`node`), but only while their switch is `tap` in lamp-update's unit or,
not set there, its carried `/etc/lampOS/update.env`
(`LAMP_CODEX_ON_LAMP`, `LAMP_CLAUDE_ON_LAMP`, `tap` in both in the product since
ROW #9671 #9947 kit-9646 on lamp-52e6 build 19938, 13 Dec, PASS,
`~/lamp-rows/agent-builder/kit-9646/row-AR-1213d-kai.log`:
https://github.com/autonomous-ai/physical-ai/pull/9947#issuecomment-7664944895) and
OpenClaw is on (under Harness, always since #10300; `docs/install.md`,
"Codex and Claude Code on the lamp").
Otherwise one Harness says installed stays as Harness says it, and one
Harness says anything else of is `off`; pai-cloud answers a tap for a
`codex` or `claude` that is `off` with `no such agent on this lamp`
(`update::TAP_ONLY`), as for an engine the lamp does not have. Each
is installed only on a tap: with no tap a missing one stays
`not_installed`, a failed one `failed`, and no round tries again. Their
own codes (`foreign_wrapper`, `pin_mismatch`, `no_user`, `no_node`, `installer`, `version`,
`entry`, `not_started`) are `failed`; `no_memory`, `no_space`,
`interrupted` and `privacy_lost` are said as they are.

Every other engine is Harness's own: lamp-update's `serve` (one that
acts) asks the lamp's Harness on a thread of its own every five minutes
(`engines::HARNESS_LOOK_EVERY`), as `pai` with `HOME=/var/lib/pai-tasks`
as its other Harness calls: `harness machines --json` once for the
lamp's own machine (the one `current`; again after a look that failed),
then `harness machines engines <that machine> --json`, within 35 s (lamp-
tasks' bound; 30 s for the machines list). Each engine Harness says of that
machine is `installed` (`installed: true`, with `version` when Harness
gives a plain one), or `not_installed` (an explicit `installed: false`
only); one Harness cannot say this time (`null`, with `installable: true`
or not) keeps what the last look said, or is left out. Harness's CLI says
`installed` only as `true` or `null`, and its `null` "is unknown, never
'not there'" (openharness `machineEngines.ts`): a login shell slower than
5 s an engine reads an installed one as `null` with `installable: true`,
so that is never said `not_installed` (#8286, as #8283 in pai-tasks). A computer's engines are never the lamp's. Hermes and
OpenClaw stay read from their own records, whatever Harness says of them.
A look that fails, runs out or is signed out keeps the last good one
(none before the first), said once in the journal: the status then has
Hermes and OpenClaw as above and no error. These carry no `at_unix_ms`.

Example, Hermes installed, OpenClaw failed, and Harness saying Codex and
Cursor installed and Claude Code not found on the lamp:

```json
"engines": {
  "hermes": {"state": "installed", "version": "0.22.2", "at_unix_ms": 1762850000000},
  "openclaw": {"state": "failed", "reason": "failed", "at_unix_ms": 1762851000000},
  "codex": {"state": "installed", "version": "0.58.0"},
  "cursor": {"state": "installed"},
  "claude": {"state": "not_installed"}
}
```
lamp-update looks at it every 2 s (Harness's part as its last look kept it)
and says the status again when it changes. pai-cloud gives `engines` as lamp-update says them, and leaves out an entry that fails
`EngineInstall::check`.

`engines.install` (`{"engine": "hermes"}`) is the app's tap to install a
missing one. pai-cloud reads the kept status first: only an agent whose
`state` is `not_installed` or `failed` is asked for, else `no such agent on
this lamp`, `not installable from the app on this build` (one with no
installer in this build, as every engine but Hermes and OpenClaw: the list
is Harness's, the installers are this build's; pai-cloud's `INSTALLABLE`
and lamp-update's `engines::INSTALLABLE` are `hermes`, `openclaw`, `codex`
and `claude`) or `the
agent is not missing or failed`. It says one
`update/engine_install` (`pai_msgs::EngineInstallAsk`, a stream nothing
keeps), at most one a minute (`EngineInstallAsk::AGAIN_AFTER`, `asked less
than a minute ago`), refused with `lamp-update is not listening for a
check` when no running lamp-update reads it; the reply is
`{"install": "started"}`. `lamp-update serve` (with its own switch on)
hears it beside the app's checks: a tap for Hermes, on and missing or
failed, ends the wait between rounds (one said during a round is kept), and
the status says `waiting`; a tap for OpenClaw, Codex or Claude Code the
same, each agent with its own minute (Codex and Claude Code only with their
switch `tap`; else refused by pai-cloud as above, or dropped with a line). An unknown engine, an agent off, or one not missing is dropped
with a journal line. A tap for OpenClaw opens `Window::Asked` for the next
round's OpenClaw step in the same way, which takes its turn after Hermes's
in Harness's one-shot. The next round's Hermes step then
opens `Window::Asked`: never while the setup walk is under way on a lamp
(as any round's, #5978; a robot whose installed profile names another id,
such as Reachy Mini, is not held: `walk::holds_agents`, #11537), and a recent failure does not hold it (a tap is a
deliberate retry; an install under way is still left alone). The install
is the same one-shot, with its memory and disk floors, its freeze while
someone speaks and its stop when the privacy reading is lost. The tap is
taken up once the record leaves `absent` and `failed`. Tests: pai-msgs'
`an_update_status_carries_engines_only_when_set_and_checked`, lamp-update's
`engines` tests, `the_engines_are_said_only_with_their_switch_and_at_once_when_they_change`,
`an_ask_from_the_app_opens_it_outside_the_quiet_stretch_and_the_clock`,
`an_ask_from_the_app_tries_a_recent_failure_again_but_not_an_install_under_way`,
`an_ask_from_the_app_tries_a_recent_openclaw_failure_again`,
`openclaw_is_said_as_hermes_is`, `a_tap_for_a_missing_openclaw_marks_it_pending`,
`engines_lists_every_engine_harness_says_the_lamp_has`,
`a_harness_that_fails_leaves_hermes_and_openclaw_as_they_are`,
`harness_engines_are_read_strictly`,
`the_harness_look_runs_on_its_own_thread_and_ends_with_the_engines`,
`a_tap_to_install_an_agent_ends_the_wait_and_is_kept_from_a_round`,
`answer.rs`'s
`the_app_installs_a_missing_agent_only_when_lamp_update_says_it_is_missing`,
`update.rs`'s tests, and `app_contract.rs`'s
`the_lamps_agents_are_answered_and_a_missing_one_installed`.

### The lamp's default agent

`engines.default` (`{"engine": "<engine>"}`, #6492) is the owner's
choice, in the app, of the agent the lamp uses by default: any engine
Harness reports on the lamp ("hermes", "openclaw", "claude", "codex", …;
Harness has many agents, so pai-cloud keeps no list of them). It is answered as `engines.install` is and, like every call on
`fd_channel`, only from the owner's app. pai-cloud checks only that a name is
given: an empty or missing one is refused with `engine_unknown`, and
pai-tasks is not asked. Any other name, trimmed, goes to pai-tasks' route for the app
(`/run/pai-tasks/app.sock`, the same socket and 2 s wait as Harness's
sign-in) as one line, `{"op":"app_engine_default","engine":"hermes"}`.
pai-tasks decides whether that engine is on the lamp, and keeps the
choice; its answer is the reply:
`{"default": "hermes", "chosen_in_app": true, "gateway": "switching",
"gateway_at_unix_ms": 1796007879145}` (the gateway's fields below, so the
app shows the switch at once). Its refusal's code is the
call's `error` as it is (`engine_unknown`, `engine_not_installed`,
`engine_default_unsaved`, or `unreachable` when pai-tasks does not answer), with a short `message` the
app shows ("That engine isn't installed on the lamp.").

`update.status`'s `engines`, when it is there, also carries the default as
pai-tasks says it (`{"op":"app_engine_default_state"}`): `"default":
"hermes"` and `"default_chosen_in_app": true` (false while the default is
pai-tasks' own and the app has not chosen one). When pai-tasks cannot be
reached within its wait, or says no default (`null`), both are left out,
and the status answers as before; it never fails for the default. With no
`engines` (either switch off, or lamp-update saying none), pai-tasks is
not asked.

```json
"engines": {
  "hermes": {"state": "installed", "version": "0.22.2", "at_unix_ms": 1762850000000},
  "default": "hermes",
  "default_chosen_in_app": true,
  "gateway": "ready"
}
```

#### The default agent's gateway (#9210)

The contract agreed with App Only on #9210 (SubDarren's c7298991796 as
amended by c7300023080; the app's side is ecm-sds-mobile #470). Beside the
default, `update.status`'s `engines`, the `engines.default` reply and the
heartbeat's `engines` say the default agent's gateway
(`engine_default::gateway_of`):

| `gateway` | When | With |
|---|---|---|
| `switching` | pai-tasks says it (`direct::gateway_said`): from the switch until the default's gateway answers, and also whenever that gateway is down or still starting with no switch (a crash and its restart, a try again, pai-tasks' own start) | `gateway_at_unix_ms`: since when, as pai-tasks gives it (the switch's start, or when the gateway was found down), left out before pai-tasks' first look at it |
| `ready` | the default's gateway answers, or the default has no direct session here (Harness's path waits on its own) | nothing |
| `failed` | pai-tasks says `switching`, and: the default's own install `state` is `not_installed` or `failed`; or its gateway unit (`pai-openclaw-gateway.service`, `pai-hermes-gateway.service`) is `failed` in systemd, past its start limit of 5 in 600 s (`systemctl is-failed`, within 2 s, asked only then) | `gateway_reason`: `not_installed`, or `gateway_failed` |

All three are left out when pai-tasks can't be reached or says no
`gateway`; the app then shows no switch line. The lamp keeps no timer of
its own: a gateway that runs but never answers stays `switching`, and the
app's own bound (about 10 min, then "Couldn't switch") covers it. So
does a broken install from before the records (`absent`, its command
there, told `installed`) whose gateway unit never reaches `failed`: the
lamp says `switching` for it with no limit (`direct.rs`, `gateway_said`). An
engine with no gateway unit here (any but OpenClaw and Hermes) is never
`gateway_failed`. The lamp says no line for a switch (pai-voice, #9210).

Tests: `engine_default.rs`'s
`the_default_is_handed_to_lamp_tasks_and_its_refusals_passed_on`,
`the_gateway_and_its_time_join_the_status_and_the_reply`,
`a_switch_that_cannot_end_is_said_failed_with_its_reason` and
`the_default_joins_the_engines_only_when_lamp_tasks_says_one`, `ping.rs`'s
`the_beat_says_each_agents_whole_install_state`,
`a_stale_status_sends_the_last_agents_said_marked_stale` and
`the_gateway_joins_the_beats_engines_only`, pai-tasks' `direct` tests
`the_gateway_says_switching_until_the_new_defaults_gateway_answers` and
`the_gateway_says_switching_while_the_defaults_gateway_is_down_with_no_switch`,
lamp-update's `a_running_agent_is_never_told_not_installed`,
`answer.rs`'s `the_app_chooses_the_default_agent_through_lamp_tasks`, the
`engines` row of the `can` test, and `app_contract.rs`'s
`the_lamps_agents_are_answered_and_a_missing_one_installed` (an empty name
refused in the reply the app reads, and the kind not here
without the switch).

## A skill typed in the app (#2813, `skills.make`, `skills.made`)

On with `PAI_MAKE_SKILL=on` in `pai-voice`'s,
whose side is always on (`crate::make_skill`; the voice's side is in
[skills.md](skills.md), "Asked for in the app"). The first builder's
contract on #2602 (22 Oct 10:3x); the app's screen (#2814) is unowned (#7570).

On in the product since fourteen-P15 (the first builder's yes, 30 Oct
15:5x). The lamp's own model makes it, with no computer and no tasks part
(#4914; the only maker since the first builder's 3 Nov ruling on the
Queue). `make_skill::watch` asks pai-voice's socket `{"ready": {}}` at
start and every 60 s (`READY_EVERY`) on a thread of its own, and `can`
names `skills.make` and `skills.made` only while the newest answer is
`{"ready": true}`; the voice answers yes at once, so the button shows on
the switches alone once pai-voice's socket answers. `system.info` never
waits on it. A make asked while it isn't ready is still taken on the
switch alone, so an app that asks anyway gets the voice's own reason. The
journal says each change, never more (`make_skill::ready_line`): "making
a skill is ready: the lamp's maker answers", or "making a skill is not
ready:" and the voice's own `why`, or "pai-voice's maker isn't
answering yet" when its socket doesn't answer (`make_skill::readiness`).
No computer or Harness is part of it; with pai-voice's
`PAI_MAKE_SKILL_AGENT=on`, a make the lamp's own model didn't make goes to
the lamp's own agent, Hermes, in a skill run's namespace, as a voice make's
does ([skills.md](skills.md), "The app's MAKE IT too"), and the app sees
`making` meanwhile. pai-voice binds the socket as it
starts, before its privacy wait, so it answers whatever the privacy
switch reads ([skills.md](skills.md), "Asked for in the app").

`skills.made` goes through these states: `making` while the model
writes and while the kept skill is put on, then `on` once it is on, with
no spoken yes (#5977; the owner, 10 Nov: the app's MAKE IT is the ask), or
`not_kept` with why: not made, not kept, or kept and not put on
([skills.md](skills.md), "Asked for in the app"). A new ask is never
`kept`, `asked` or `left_off`; only one asked about before #5977 and never
said yes to reads `left_off`. `pai-cloud` passes the state through as the
voice tells it.

- **`skills.make`** (`{"words", "request_id"}`): the words, trimmed, 1 to
  7,500 characters (`make_skill::MOST_WORDS_CHARS`, pai-voice's own
  `made_skill::MOST_REQUEST_CHARS`, held equal by a test; #8630, 25 Nov:
  the lamp's one large safety bound, sized to the agent's 48 KiB make
  rules with the request at four bytes a letter, [skills.md](skills.md),
  "A skill made by voice"; the app shows no cap of its own and follows
  `system.info`'s `make_skill_most_chars`; bytes before #7245: 480 from 6
  Nov, 180 before, 2,000 from 18 Nov, when a Vietnamese request was still
  cut at 160 to 240 letters; 2,000 characters from 19 Nov, so Vietnamese
  is as long as English, until 25 Nov),
  and a request id, are sent to `pai-voice`'s app-make socket
  (`/run/pai-app-make/make.sock`, in `ReadWritePaths` as
  `-/run/pai-app-make`) as `{"make": {"words", "request_id"}}`. The voice
  answers at once and makes the skill after, on its own thread, from its
  own brief: typing them in the app is the person's ask. The app is told `{"making": true, "request_id"}`, or
  why not in plain words: one already being made, the same request id
  again, no request id, the words too long, or "making a skill can't be
  reached on the lamp now" (no answer within 2 s). The journal never has
  the words.
- **`skills.made`** (`{"request_id"}`, or `{}` for the newest): the app's
  own ask only, never a skill made by voice. `state` is `making`, `on` or
  `not_kept`, with `why` in plain words (the maker's, or "it couldn't be
  put on: …"); `left_off` only for an ask from before #5977. A made skill
  with code of its own said back at the lamp, whose spoken yes is awaited
  now (#6307), is `not_kept` with `"awaits_yes": true` too, and turns `on`
  once that yes puts it on; the field is absent when it wasn't said back. Once kept:
  `name`, `description`, `version`, `sha256` (what the helper put on) and
  `may_use`, the skills page's rows (`skills::may_use`). With no ask,
  `{"state": "none"}`. A skill made here is also told with `needs_link`,
  the linked services it reads that weren't linked when it was made:
  `[{"code": "gmail", "name": "Gmail"}]`, or `[]` with none missing (and
  for a skill that reads none); absent when `pai-services` couldn't say, or before the check
  is kept ([services.md](services.md), "Not linked when it is made"). The
  skill is kept and put on either way; the app can show where to link it
  (open this lamp, then Settings, then Linked accounts).
- **Put on at once, with no spoken yes** (#5977; the owner, 10 Nov: the
  app's MAKE IT is the ask): kept and checked, the voice puts it on through
  the manage helper, which checks it again (its cap, `made: here`, its
  SHA-256), and the lamp then says one short line, "I made NAME, and it's
  on.", or why it couldn't.

- **The played check** (`MAKE_FROM=app tools/played/make-skill.sh LABEL
  FIXTURE both`, with `CLOUD=` an ARM64 `pai-cloud` from the same build):
  `pai-cloud make-skill make WORDS REQUEST_ID` and `made REQUEST_ID` ask
  the same `make_skill::make` and `made` the kinds call, on the same
  socket, and print `making` or `refused: WHY`, and `STATE SHA256`, one
  line, for the script to compare. No switch: it is run by hand on a lamp
  under test, as `pai`, `pai-cloud`'s own user, so the socket's group
  is what lets it in (`sudo -n -u pai`).

Tests: `make_skill::tests` (the line to the voice and its answer, refusals
before asking, no voice; `may_use` from the voice's `uses`; the played
command's plain words), the kinds' gates in `answer::tests`,
`switch::the_unit_may_reach_lamp_voices_app_make_socket`, and
`tools/played/make-skill-test.sh`'s app arms (kept with the same SHA-256,
then on or still off; another SHA-256, or on in the no arm, fails the check
and the run; no `CLOUD` changes nothing; no Python on the lamp).

## The skills page (#1722, `skills.list`, `skills.remove`, `skills.off`, `skills.on`, `skills.camera`, `skills.install`, `skills.files`)

The Autonomous app's Lamp 2 skills page (mobile's design on #1722, the
first builder's yes at 17:21 on 19 Oct): the lamp's skills as a phone's
home screen of apps. All its kinds but `catalog` are built: `skills.list`, read
only, `skills.remove` ("Removing a skill" below), `skills.off` and
`skills.on` ("Turning a skill off and on" below), `skills.camera` ("The
owner's yes to a skill's camera" below) and, behind a switch of
its own, `skills.install` ("Installing from the Skills Store" below);
`catalog` comes with the Store's server, and is refused as a kind this lamp
lacks until then.

**The switch.** The page answers with `PAI_CLOUD=on`. Without it the kind is answered as any this lamp lacks, `not on this
lamp: skills.list` (and `not on this lamp: skills.remove`), and the app
shows no Skills row. Its envelope is V1's, as `reports.*`'s.
`skills.install` needs `PAI_SKILLS_STORE=on` and a valid Store public key
as well; without either, `not on this lamp: skills.install`. The manage
helper checks both in its own process and refuses with the same words
([skills.md](skills.md), "The manage helper"). `PAI_ADDONS` is read the same way: without
`PAI_ADDONS=on` in `pai-cloud`'s unit, an add-on (`kind = "addon"`,
[addons.md](addons.md)) is listed with `loads: false` and `why: "add-ons
are off on this lamp"`, as `pai-skills` does not run it then.

**Where it reads.** `pai-skills`' own folder, `/var/lib/pai/skills`
(the product unit's `--dir`), with `pai-skills`' own loader
(`pai_skills::load_each`), so the page says what `pai-skills list` says,
a tool's name taken among them; no socket, topic or copy of the schema of
its own. The loader reads some of its switches from the process it runs in,
so `pai-cloud.service` carries the ones in `pai-skills.service` that change
whether or how a skill loads, `on` alike in both: `PAI_AGENT_SERVICES` (a
`do.task`'s connector grants, `gmail-read`), `PAI_MADE_SCRIPTS` (a made
skill's own code), `PAI_SKILL_WRITES` (a write step), `PAI_MADE_SKILL_LOOSE`
(a made skill's lamp-written limits left out), `PAI_UPLOAD_TO_AGENT` and
`PAI_NUDGES_PRESENT`. Without them a connector skill `pai-skills` runs was
listed `Doesn't load: grants: "gmail-read" is not a grant` (16 Nov).
`pai-cloud` runs no task, write or make by them; install's test holds the two
units alike ([switches.md](switches.md)). The folder is 0755 and its files 0644, so `pai-cloud` reads it as
`pai` under its unit's `ProtectSystem=strict` with nothing widened. On
this Mac the 13 skills of `skills/` are read in 32 ms (a debug
build; not yet timed on a lamp). A folder that can't be read is answered
"the lamp's skills can't be read now".

**A skill's files (#8629, `skills.files`).** The owner asked that every
skill's files be readable from its page, built-ins included (on lamp-9adf
a voice-made skill read "not packed" and a built-in showed none). With the
page on, and no switch of its own since it reads what the page already
shows for a made skill, `skills.files {"name"}` answers `{"files": {"name",
"source", "files": [...], "cut"?: true}}`: the plain files under the
skill's folder, each `{"path", "size"}`, sorted by path with subfolders
walked (`SKILL.md`, `skill.toml`, `agent.toml`, `scripts/`, `moves/`,
`sounds/`, `lights/`, `shows/`, `tests/`), and `source` saying where the
skill came from: `built-in` (a core skill, from the build), `store` (an
installed one), `made` (`made: here`) or `pushed` (a paired computer's, in
`skills-dev`). The name becomes a folder as the page's rows do (the lamp's
own folder first, then the pushed one), so the page and the read cannot
disagree. The first builder's three conditions (19:23, 25 Nov): **a link is
never followed** while listing, shown as `{"path", "link": true}` with no
size and never read through, and a path under one is refused as `..` is;
**at most 500 entries, and at most 500 folders walked**, then the walk
stops and the list says `"cut": true`, so one odd folder can't make a reply
the app chokes on nor keep the lamp walking thousands of empty folders; a
skill whose folder is itself a link is `no skill named NAME on this lamp`,
as a pushed row is no row; and **a long text is cut,
not refused**: `skills.files {"name", "path"}` answers `{"file": {"path",
"text", "cut"?: true}}`, UTF-8 text only, cut at 65,536 characters (the
preview's cap) with `"cut": true` so nobody edits a cut copy believing it
whole. Never listed or read: dot files (`.package.json`, `.pushed.json`,
`.yes.json`), `lamp-skill.sig`, and anything in the skills state folder
(yeses, counts, secrets), which is beside the skills folder and never under
a skill. The refusals, in plain words: `no skill named NAME on this lamp`
(a name that is not a skill's is refused without being said back, as
`skills.remove` does), `no file PATH in NAME` (nothing there, a folder, or
the signature), `not a text file: PATH` (a WAV or an ONNX; the list still
shows its size), and `not a path in the skill` for `..`, a dot part, an
absolute path or a link anywhere along it (each part is looked at as it
is, `lstat`, and the file is opened with `O_NOFOLLOW`, so a link swapped in
between the look and the open fails the same way). The app shows FILES for every skill when `can` lists
`skills.files`, and keeps the preview read on older lamps.

**The reply:**

```json
{"version": 1, "left_out": 0, "skills": [
  {"name": "dance", "title": "Dance",
   "description": "When someone asks the lamp to dance (…)",
   "group": "core", "version": "1.0.0", "sha256": null,
   "can_remove": false, "can_turn_off": true, "off": false,
   "camera_allowed": null, "loads": true, "why": null,
   "may_use": [
     {"name": "speak", "says": "speaks, or plays a short sound", "privacy": null},
     {"name": "light", "says": "changes the light", "privacy": null},
     {"name": "body", "says": "moves the lamp", "privacy": null},
     {"name": "hearing", "says": "hears what is said to it", "privacy": "the privacy switch stops it"}]},
  {"name": "desk-tutor", "title": "Desk tutor", "description": "…",
   "group": "installed", "version": "1.0.0",
   "sha256": "…",
   "can_remove": true, "can_turn_off": true, "off": true,
   "camera_allowed": false, "loads": true, "why": null,
   "may_use": [
     {"name": "speak", "says": "speaks, or plays a short sound", "privacy": null},
     {"name": "light", "says": "changes the light", "privacy": null},
     {"name": "body", "says": "moves the lamp", "privacy": null},
     {"name": "camera", "says": "uses the camera when it runs", "privacy": "the privacy switch stops it"}]}]}
```

- **`version`** is the reply's own: adding a field keeps 1; removing,
  renaming or retyping one is 2. A skill's own version is its `version`.
- **`skills`**, core first, then installed, then made here, by name in
  each; at most 64, the rest counted in `left_out`.
- **`name`** is the folder's (the skill's); **`title`** its `SKILL.md`'s
  first `# ` heading (at most 80 bytes), else the name; **`description`**
  its `SKILL.md` description (at most 1,024 bytes).
- **`group`**: `core` for `kind = "core"` (comes with the lamp); `made_here`
  for an installable skill whose `SKILL.md` front matter says `made: here`,
  what a skill a person makes on the lamp by talking to it carries (the
  first builder's 17:21: its own group, "Made on this lamp", removable);
  `installed` for any other. **`pushed`** is a skill a paired computer pushed
  (`lamp skill push`) that sits in `/var/lib/pai/skills-dev` beside the lamp's
  folder with its `.pushed.json`, read from there (never a link, never a name the
  lamp's own folder has): shown with `can_remove` and `can_turn_off` false, and
  `camera_allowed` the owner's yes to its seeing the picture (null when it asks
  none), and **`pushed_by`** `{"computer", "client"}`, the paired computer that
  pushed it as its `.pushed.json` says (the name the owner saw at pairing, at
  most 64 bytes, and its id as `control.clients` lists it), so the app can say
  where it came from and list it under that computer; every other row leaves
  `pushed_by` out. It is what `skills.share` also takes, when it is on, loads, and is not
  held. `skills.list` and each `skills.share` read the whole `skills-dev` folder
  with `load_each` (the list is capped by `MOST_SKILLS`): fine at today's sizes,
  to look at again if that folder grows. A core skill that says `made: here` is still
  core. Nothing writes `made: here` yet: the lamp skill creator will, when
  it makes one.
- **`sha256`** (#2801): for a skill put on from a package (from the Skills
  Store, by hand or made by voice), the SHA-256 of that package's bytes,
  64 lowercase hex, the one the Store's catalogue names beside the same
  `version`, so the app can tell the lamp runs the package the Store lists.
  Kept in the skill's folder at install ([skills.md](skills.md), "What an
  installed package keeps"); a newer package's replaces it. Null for a
  core skill, one put on from a folder, one installed before the lamp kept
  it, and one whose version was changed by hand since. It names the package
  installed, not the folder as it is now: a hand edit that keeps the
  version still lists the package's `sha256`.
- **`can_remove`**: false for a core skill, true for the others.
- **`uploaded`**: `true` only on a skill added from a file in the app
  (`made_here`, its `SKILL.md` front matter `added: file` beside `made:
  here`; "A skill added from a file" below), which the app labels "Added
  from a file, not from the Store"; left out on every other row. Such a
  skill is never listed as the Store's.
- **`can_turn_off`**: the skill loads and is not part of the lamp itself
  (#2815): true for every one but those granted a core operation (`core =
  [...]` in `[permissions]`: Night sleep, Onboarding, Prepare to unplug,
  `pai_skills::package::cannot_turn_off`), which `skills.off` refuses.
  The app's switch, on a core row and an added one alike.
- **`off`**: when it can be turned off, true when it is off: in the off
  file `pai-skills --state-dir` keeps (#1886, #2815,
  `/var/lib/pai-skills-state/off`, a name a line), or shipped off
  (`enabled = false`) and not turned on; false when it is not (it may be
  snoozed until the morning then, which `pai-skills` keeps only in
  memory). Null when it can't be turned off, or when the off file can't
  be read.
- **`camera_allowed`** (#3504's piece C): when it asks the camera's
  picture (its `may_use` has `camera`), true when it may see it: a core
  skill, or one the owner said yes to (`skills.camera`, kept in
  `/var/lib/pai-skills-state/camera`, a name a line, beside the off
  file); false when not, or when that file can't be read, as
  `pai-skills` then gives no picture. Null when it doesn't ask the
  picture.
- **`seen_more_allowed`** (#6543): only with `PAI_SEEN_MORE_DOINGS=on`
  in pai-cloud's own unit, and only on a row whose `may_use` has
  `seen_more` (it names `humans/doing_more`): true when the owner said
  yes to it hearing that (`skills.seen_more`, kept in
  `/var/lib/pai-skills-state/seen_more`, a name a line, beside the off
  file); false when not, or when that file can't be read. A core skill
  needs the yes too, but the four seen reactions (`seen-drink`,
  `seen-eat`, `seen-tired`, `seen-celebrate`, core), which are true while
  the owner's desk-noticing yes stands (`seen-activity.json`, the owner's
  call, 23 Nov on #7668), as `pai-skills` then gives them the topic.
  Left out of every other row, and of every row with the switch off, so
  the page is then as before.
- **`loads`** and **`why`**: whether the running `pai-skills` loads it, and
  if not, why, in its words on one line (at most 300 bytes). A skill that
  doesn't load stays in its group, with its kind, version and permissions
  as its `skill.toml` says them.
- **`written`**: `true` for a skill made here (`made_here`) whose
  `SKILL.md` front matter also says `written: app`: one its person wrote
  in the app in their own words, shown as written there,
  never as one from the Store. Left out otherwise.
- **`may_use`**: what its `[permissions]` give, each once, in this order,
  each with its line, and `privacy`, the privacy switch's line, for what
  the camera or a microphone gives:

  | `name` | `says` | `privacy` | From |
  |---|---|---|---|
  | `speak` | speaks, or plays a short sound | — | `speak` |
  | `light` | changes the light | — | `light` |
  | `body` | moves the lamp | — | `body` |
  | `output_limits` | caps the light and the volume at set hours | — | `output_limits` |
  | `messages` | sends a short message to your phone | — | `messages` |
  | `propose_say` | suggests its own words for the lamp to say, quoted; the lamp may say no | — | an add-on's `propose` naming `say`, or `say = "quoted"` |
  | `propose_light` | suggests a change of light; the lamp may say no | — | an add-on's `propose` naming `light` |
  | `propose_move` | suggests a small move; the lamp may say no | — | an add-on's `propose` naming `move` |
  | `propose_mood` | suggests a change of mood; the lamp may say no | — | an add-on's `propose` naming `mood` |
  | `camera` | uses the camera when it runs | the privacy switch stops it | `look` |
  | `faces` | notices faces in front of it, with the camera | the privacy switch stops it | `humans/faces/tracked` |
  | `known_faces` | knows whether a face is one it has met, never whose | the privacy switch stops it | `known_faces` |
  | `presence` | notices whether someone is at the desk, with the camera | the privacy switch stops it | `room/presence`, `room/activity` |
  | `body_pose` | sees where your head, shoulders, arms and hands are, with the camera | the privacy switch stops it | `humans/bodies/tracked` (the eyes, while `room/presence` says someone or a sure body was seen within 20 s) |
  | `hands` | sees your hands and the gestures you make, such as a raised hand, with the camera | the privacy switch stops it | `humans/hands/tracked`, `humans/gestures` (the eyes, only while a near face is seen or a computer wants a hand) |
  | `seen` | knows when you were last seen drinking, eating or stretching, and how you sat, from pictures sent to be labelled | the privacy switch stops it | `humans/doing`, `humans/doing_seen`, `humans/posture` (#6543; `pai-seen` publishes them, coming with phases 2 and 3) |
  | `seen_more` | knows when you last looked tired, worked at the desk and at what, or celebrated, from pictures sent to be labelled | the privacy switch stops it | `humans/doing_more` (#6543; `pai-seen` says it only with `PAI_SEEN_MORE_DOINGS=on`). Its own use, apart from `seen`: a skill given drinking, eating and breaks never receives tiredness or desk work; one names this topic, and the owner agrees to it |
  | `hearing` | hears what is said to it | the privacy switch stops it | `voice/heard`, `name/heard` |
  | `room_sound` | hears how loud the room is | the privacy switch stops it | `ears/level`, `ears/sudden` |
  | `touch` | feels a touch on the lamp | — | `controls/touch`, `controls/gesture`, `controls/pet` |
  | `air` | reads the air sensor | — | `air/state` |
  | `reminders` | knows when a reminder is due | — | `schedule/due` |
  | `tasks` | knows how the work you handed over is going | — | `tasks/status` |
  | `memory` | reads what you asked it to remember | — | `memory/rules` |
  | `lamp_state` | knows what the lamp itself is doing | — | any other topic (`voice/state`, `robot/health`, …) |
  | `actions` | uses the lamp's own controls | — | `actions` not empty |

- **`needs_link`** (App Only's proposal on #6059): on a row whose `[permissions]
  services` names a connector not linked now, those connectors as
  `[{"code": "gmail", "name": "Gmail"}]`, the codes and names a made
  skill's `needs_link` uses (either Gmail code links the other; an expired
  link is still linked). `pai-cloud` asks `pai-services`' admin socket
  (`{"op": "list"}`) once a list, only when a row names a service, waiting
  at most 1 s. Left out when all are linked, with the switch off, or when
  `pai-services` can't say: the list is answered all the same.

**A skill that needs a connector, told to the app** (`skills.needs_link`,
the same switch). When a `skills.install` (from the app or the Store) puts
on a skill whose row has `needs_link`, or a `skills.made` answer tells an
app make (not `not_kept`) with a non-empty `needs_link`, `pai-cloud`
sends one unasked event on the lamp's account channel, in V1's `data`
envelope:

```json
{"type": "data", "kind": "skills.needs_link", "status": "success", "data": {"skill": "desk-tutor", "title": "Desk tutor",
  "needs": [{"code": "gmail", "name": "Gmail"}], "why": "installed"}}
```

`why` is `installed` or `made`. An install sends it once; a make once,
however often the app asks `skills.made` (the last 32 makes are
remembered, in memory). Codes and names only, never a mail's text. It goes
only while connected, best effort, at most 8 waiting; the journal says
`skills.needs_link: handed to the client` or `not handed to the client,
not tried again`. The app opens that connector's Connect from it. A voice
make and a made skill's refused read (`why: "made"` from the voice,
`"refused"`) are not sent yet.

`tests/it/skills_contract.rs` pins the reply's fields by name and type, in
V1's envelope through JSON, from `Real` over `skills/`, and the
refusal's exact words without the switch.

### Removing a skill (`skills.remove`)

`{"name": "desk-tutor"}`, sent by the app when the person taps Remove on
an added skill's sheet and confirms. Only the person's tap removes a skill:
the voice has no function for it and the model can't ask for it (the
cloud's kinds come only from the app, over the broker). Whether the voice
should ever remove one is a separate decision, not taken.

- **Its camera yes goes with it.** The helper takes the name out of
  `pai-skills`' `camera` first, under the same lock, so a skill put on
  again by that name asks again (`skills.camera` below).
- **Who may be removed.** An `installed` or `made_here` skill, whether it
  loads or not, and a `pushed` skill the developer kit pushed (`lm skill
  push`, its `.pushed.json` naming the client `kit`): its row says
  `can_remove`, and the helper takes it off the pushed folder
  (`pai_skills::package::remove_kit_at`, [skills.md](skills.md), "Skills
  pushed from the developer kit"). A paired computer's push is its
  computer's to remove. A `core` skill is refused, `dance is a core skill: it comes
  with the lamp, so it can't be removed`, and `pai-skills` refuses it
  again under its lock. A `name` that is not a skill's, 1 to 64 lowercase
  letters, digits and hyphens (`pai_skills::package::skill_name_ok`), is
  refused before anything is read, `name must be a skill's name: 1 to 64
  lowercase letters, digits and hyphens`, and is not said back: `..`, `/`,
  NUL, a hidden `.NAME`, an upper-case letter, a `_`, over 64 bytes, a
  number, null or no `name` at all. A name the folder does not hold is `no
  skill NAME on this lamp`. A link named as a skill is `pai-skills`' to
  refuse (`… is not a skill's folder: left as it is`), and what it points at
  is never touched.
- **Who removes it: root's manage helper, never `pai-cloud`** (the first
  builder, 18:33 on #1722). `pai-cloud` talks to the network, and with
  `install` next, a part there that could write the skills folder would let
  a network message put code on the lamp. So `pai-cloud` stays `pai`
  under `ProtectSystem=strict` with no new writable path, and asks
  `{"remove": NAME}` over a local socket,
  `/run/pai-skills-manage/manage.sock`, one line each way, waiting at
  most 5 s for the answer ([skills.md](skills.md), "The manage helper").
  The helper checks the request again itself, whoever connects, and runs
  `pai-skills`' own remove (`pai_skills::package::remove`, what
  `pai-skills remove NAME` runs): no path of its own. Connecting to a
  socket is not a write to its file system, so the read-only `/run` of
  `pai-cloud`'s unit lets it connect.
- **What the remove does.** Under the folder's lock (so never across an
  install), the skill's folder is renamed aside to `.removed-NAME-PID`, so
  it is gone at once and whole for the running program, then deleted.
  `pai-skills` keeps no data per skill on `main` (a held dim is given
  back at its reload, and #1837's off file, `OFF_FILE` in `--state-dir`,
  is one line a skill), so nothing else is set aside: the folder is the
  skill. A removed skill's line in the off file stays, so a skill installed
  again under the same name starts off, as it was left. A remove
  killed between the two steps leaves `.removed-NAME-PID`, which the running
  program passes over and the next install deletes.
- **What the running lamp does.** Nothing is restarted. `pai-skills`
  looks at its folder every 2 s, loads the rest again, gives back what the
  removed skill held, stops its triggers and writes its tools for the voice
  again (`/run/pai-skills/tools.json`) without its function. The voice
  sees the catalog change within its next 2 s look and opens a new session
  without that function between turns, once the conversation has ended and
  at most once in 30 s ([tools.md](tools.md); a function taken away is not
  a "came back" change, so it waits for the conversation). Until then a
  call to it gets `pai-skills`' "No skill of mine does that just now."
- **The reply** is `skills.list`'s, the folder read again just after the
  remove: the page shows the list as the lamp now has it in one round trip,
  which is mobile's design ("Remove, confirm, then the list as the lamp now
  has it"), with nothing for the app to work out and no second kind to
  parse. It is chosen over `{"removed": NAME}` because that would be the
  app's guess of the page, not the lamp's. The running `pai-skills` lets
  the skill go within 2 s of the reply.
- **A refusal from the helper** is its own words on one line (at most 300
  bytes), and the skill stays whole; the journal says it in full
  (`pai-cloud: skills.remove from the app refused: …`), and a remove
  done says `pai-cloud: skills.remove from the app: removed NAME: …`, and
  the helper's own journal line (`pai-skills: asked: …`). A helper that
  can't be reached, or answers nothing a helper would, is `the lamp's
  skills can't be changed now`, with the error in the journal; nothing is
  then removed, and `pai-cloud` never falls back to the folder. The helper
  waits at most 4 s for the folder's lock
  (`pai_skills::package::ASKED_LOCK_WAIT`, under `pai-cloud`'s 5 s), and
  past that refuses in the same words, `the lamp's skills can't be changed
  now`, having done nothing, so a remove is never finished after
  `pai-cloud` stopped waiting for it.
- **Renamed aside but not deleted** (the second step failed) is a remove
  done: the skill is already gone for the running program, and the next
  install deletes `.removed-NAME-PID`. The app gets the list as usual; where
  the folder was set aside, and why it was not deleted, go to the helper's
  journal alone, never into the reply.
- **On a product lamp** the helper's two units
  (`pai-skills-manage.socket` and `pai-skills-manage@.service`) are in
  `lamp-update`'s install list (`install::PRODUCT`, #1685): the socket is
  enabled, the template never. A round never adds a unit, so a lamp
  installed before #2429 has it only after `sudo lamp-update install …`
  once; until then the remove is answered `the lamp's skills can't be
  changed now`.
- **How long.** A read of the folder before and after, a connection and
  the start of the helper (one process, started by systemd), two renames
  and a delete; it waits for the folder's lock while an install by hand
  runs (a package of at most 16 MB), at most 4 s, then refuses. Not yet
  timed on a lamp.
- **Known limit: a core skill whose `skill.toml` doesn't parse** counts as
  installable (`pai-skills`' `kind_of` reads the kind from the file), so
  it can be removed, by hand and from the app. It does not load anyway,
  and the next `lamp-update install` writes it back. Taking "core" from
  `lamp-update`'s list of shipped names instead would close it; not done
  here.

### Turning a skill off and on (`skills.off`, `skills.on`)

`{"name": "dance"}`, sent by the app when the person flips a skill's
switch on the My skills page (#2815, for #2816). The person's own choice,
kept as a `[stop]`'s off is, so an update round and a restart keep it.

- **The same path as a remove.** `pai-cloud` checks the name (`name must
  be a skill's name: …`, not said back) and asks root's manage helper
  `{"off": NAME}` or `{"on": NAME}` over its socket, waiting at most 5 s;
  it writes nothing itself ([skills.md](skills.md), "The manage helper").
  The reply is `skills.list`'s, read after it, the skill's `off` now true
  or false.
- **What is kept.** Off puts the name in `pai-skills`' `off`
  (`/var/lib/pai-skills-state/off`, a name a line), which a round never
  touches; the running `pai-skills` reads it again within 2 s and stops
  what the skill does by itself, as a `[stop]`'s off does (asked for by
  name in a talk, its function still answers). On takes it out. A core
  skill the build ships off is turned on in its `skill.toml` and kept in
  `on` beside `off`, so a round keeps it on (#2585); turned off again its
  file is the build's again, it leaves `on` and it is in `off`.
- **Refused, with why.** A skill that is part of the lamp itself, granted
  a core operation, `night-sleep is part of how the lamp itself works, so
  it can't be turned off` (its row says `can_turn_off: false`); one that
  doesn't load (`NAME does not load, so it can't be turned off or on: …`);
  one not on the lamp (`no skill NAME on this lamp`). A helper that can't
  be reached is `the lamp's skills can't be changed now`, as for a remove.
  The journal says `pai-cloud: skills.off from the app: turned NAME off`,
  or its refusal.
- **On a product lamp** the helper reaches `pai-skills`' state folder
  (`pai`'s, 0700, as the daily journal requires) with one capability,
  `CAP_DAC_OVERRIDE`, and a writable path in its unit, both from
  `lamp-update install`'s units: a lamp whose helper unit is from before
  #2815 fails closed, answering an off or
  an on with the helper's `Permission denied` (or the folder's read-only
  error) until `sudo lamp-update install …` once.
- Without `PAI_CLOUD=on`, `not on this lamp: skills.off` (and
  `skills.on`).

### The owner's yes to a skill's camera (`skills.camera`)

`{"name": "desk-tutor", "allow": true}` (#3504's piece C), sent once the
owner has read the app's strong warning for a skill that asks the camera's
picture ([skill-format.md](skill-format.md), "The camera"; the warning
screen is the app's), or `"allow": false` to take it back. As off and on:
`pai-cloud` checks the name and that `allow` is a JSON bool, asks the
manage helper `{"camera": NAME}` or `{"camera_off": NAME}`, writes nothing
itself, and replies with `skills.list`'s page, the skill's
`camera_allowed` now true or false, and beside it
`"camera": {"name": NAME, "allowed": BOOL}`: what the helper kept for that
name, read back from its file after the change (#4099). That holds for a
name not on the lamp yet too, which has no row on the page, so the app can
read back a yes given before `skills.install`. `allowed` is null only when
the file can't be read just then; the app takes that as no yes. A refusal
(a name that is not a skill's, `allow` not a bool, the helper's own) is
V1's `failure` with why, nothing kept and no `camera`.

- **What is kept.** The name in `pai-skills`' `camera`
  (`/var/lib/pai-skills-state/camera`, a name a line, beside `off`),
  which a round never touches. The name need not be on the lamp yet: a
  Store package that asks the camera is refused until its yes is kept
  (`not installed: NAME: it asks the camera, and the owner hasn't said
  yes`), so the app says yes before `skills.install`. `skills.remove`
  takes the name out with the skill, so one put on again by that name
  asks again.
- **What it does.** The running `pai-skills` reads the file at every
  call to a skill that asks the picture: a skill that is not core runs only
  while its name is there. Without it the whole call is refused, nothing
  moved, and the model is told `The owner hasn't allowed this skill's
  camera; they can allow it in the app.`. A yes taken back holds from the
  next call, nothing restarted ([skills.md](skills.md), "The manage
  helper"). A core skill needs no yes.
- Without `PAI_CLOUD=on`, `not on this lamp: skills.camera`.

### The owner's yes to a skill's seen_more (`skills.seen_more`)

`{"name": "sit-back", "allow": true}` (#6543), or `"allow": false` to take
it back: the owner's yes to a skill hearing `humans/doing_more`, when they
last looked tired, worked at the desk and at what, or celebrated. It copies
the camera's yes: `pai-cloud` checks the name and that `allow` is a JSON
bool, asks the manage helper `{"seen_more": NAME}` or
`{"seen_more_off": NAME}`, writes nothing itself, and replies with
`skills.list`'s page, the skill's `seen_more_allowed` now true or false,
and beside it `"seen_more": {"name": NAME, "allowed": BOOL}`, read back
from the helper's file (null only when it can't be read just then). A
refusal is V1's `failure` with why, nothing kept and no `seen_more`.

- **When it is there.** Only with `PAI_SEEN_MORE_DOINGS=on` in
  pai-cloud's own unit, the switch that has `pai-seen` say the topic,
  read from pai-cloud's own environment as `PAI_ADDONS` is: so a unit
  that switches it on sets the same line for pai-cloud. Off, `can` doesn't
  name `skills.seen_more`, it is answered `not on this lamp`, and no row
  carries `seen_more_allowed`: `skills.list` is byte for byte as before.
- **What is kept.** The name in `pai-skills`' `seen_more`
  (`/var/lib/pai-skills-state/seen_more`, a name a line, beside `off`
  and `camera`), which a round never touches and a reset deletes with the
  folder. The name need not be on the lamp yet. `skills.remove`, and an
  install not from the Store under that name, take it out, as they take
  the camera's.
- **What it does.** A skill that names `humans/doing_more` in its
  `[permissions] topics` receives nothing from it while its name is not
  there, core or not: no trigger on it, no `[[while]]` and no `sooner`
  reads it ([skills.md](skills.md), "The owner's seen_more yes"). The
  running `pai-skills` reads the file again within 2 s, as the off file.
  No shipped skill has the yes; the four seen reactions need none, since
  the owner's desk-noticing yes covers them while it stands (the owner's
  call, 23 Nov on #7668), and their rows show `seen_more_allowed` true
  then ([skills.md](skills.md), "The desk-noticing yes covers the four
  seen reactions").
- Without `PAI_CLOUD=on`, `not on this lamp: skills.seen_more`.

### Installing from the Skills Store (`skills.install`)

`{"name": "desk-tutor", "version": "1.0.0", "sha256": "…", "url":
"https://…/desk-tutor-1.0.0.tar"}`, a Skills Store catalogue entry (the
first builder's 22:23 on #1722), sent by the app when the person taps Add;
`url` alone is taken too. Only with `PAI_SKILLS_STORE=on` beside the
page's two switches and a valid Store public key: listing and removing
change nothing new on the lamp, and an install puts new code there, so the page can be on while the Store,
its server and its key are not. Without it, `not on this lamp:
skills.install`. Install writes `/etc/pai/skills/store.env` with the
switch on (since 2 Nov; `off` before, and an update round leaves a lamp's
file as it is), and both parts read it. The product cloud unit sets it on
too; without a valid key an install is still refused. `pai-cloud` reads
the key as the helper does (the build's
`/var/lib/pai/skills/store-key.pub`, else the factory's; #3692,
`pai_skills::package::store_keys`), but once, at its start: a round that
brings the first valid key needs `pai-cloud` started again before the
app is offered installs. The build that first ships the key also ships the
`pai-cloud` that reads it, and the round restarts that part, after the
settings are written; a later rotation needs no restart, since the helper
reads the key for every install. `pai-cloud` is not the only gate:
root's manage helper checks the switch and key itself and, off or without
a valid key, refuses an install with the same words whoever asked, while
a remove still runs. Its installed `store.conf` prepares the network even
while off, but the helper creates no HTTP client until both checks pass.
[install.md](install.md), "The Store, prepared but off", gives the factory
key step and the single shared switch to change after it.

- **What `pai-cloud` does: checks the shape and passes it on.** An
  https URL (`url must be an https URL of at most 2048 characters, with no
  spaces, no user and nothing but plain ASCII`), a SHA-256 as 64 lowercase
  hex, a skill's name, `MAJOR.MINOR.PATCH`, each refused in plain words
  before anything is asked, and nothing the app sent is said back. Then
  `{"install": {...}}` goes to the manage helper over its socket, as a
  remove does, and `pai-cloud` waits at most 40 s. It writes nothing and
  fetches nothing: a network message never puts code on the lamp through
  it (the first builder, 18:33).
- **What the helper does** ([skills.md](skills.md), "From the Skills
  Store"): checks the request again; reads the Store's key (a build's
  `/var/lib/pai/skills/store-key.pub`, else the factory's
  `/etc/pai/skills/store-key.pub`); fetches the package itself over HTTPS
  (redirects only to https, at most 18 MiB, within 25 s); checks the
  entry's `sha256` against the bytes; checks `lamp-skill.sig` against the
  key before the manifest is read; checks the package as any install does
  (plain files, no `..`, no absolute path, no link, the size and file
  bounds, each file's SHA-256), and its name and version against the
  entry's; then installs it under the folder's lock (waited for at most 4
  s, `ASKED_LOCK_WAIT`, as a remove's, then `the lamp's skills can't be
  changed now` with nothing written), loaded first and
  renamed into place, never core, never over a core skill, never older
  than the version installed (the same is a reinstall; `not installed:
  desk-tutor 1.10.0 is on this lamp, and this package is the older 1.2.3:
  a skill is never put back to an older version`), and never one that asks
  the camera's picture before the owner's yes to it is kept (`not
  installed: NAME: it asks the camera, and the owner hasn't said yes`;
  `skills.camera` above). Nothing is written before that last step.
- **The key: separate from updates.**
  `/etc/pai/skills/store-key.pub`, named by
  `pai_skills::package::STORE_KEY` and the helper unit's `--key-file`.
  Factory step 3 takes it with `--store-key FILE`, as a 32-byte Ed25519
  public key in base64. A build's key in the skills folder wins over it,
  one or two keys a line for a rotation ([skills.md](skills.md), step 2,
  #3692). No fallback reads the update key. The helper's explicit
  `--key-file` override remains available for a manual run.
- **The reply** is `skills.list`'s, read after the install, as a remove's.
  A refusal is the helper's words on one line (at most 300 bytes), for
  example `not installed: it carries no lamp-skill.sig: …` or `not
  installed: lamp-skill.sig does not match lamp-skill.json: the package
  was changed after it was signed`. A helper that can't be reached is `the
  lamp's skills can't be changed now`.
- **How long, and what waits.** The fetch's 25 s at most, then the checks,
  the folder's lock (at most 4 s) and the install, under the 40 s
  `pai-cloud` waits (a constant assert holds 25 s + 4 s under it). An
  install can't fit in a remove's 5 s, so it has its own wait. `pai-cloud` answers one command at a time, so the
  app's other commands wait behind an install; the broker's keepalive (60
  s, a lost link noticed at about 90 s) outlasts it. An answer of
  `starting` at once and `success` or `failure` after, as V1's
  `timezone.set`, would free it, and is not built. Not yet timed on a lamp.
- **Not built:** `skills.catalog` (the signed list the entries come from);
  the voice installing a skill.

## A made skill sent to the Store (fourteen-P13, `skills.share`, `skills.shared`, `skills.unshare`, `skills.visibility`)

On with the skills page (`PAI_CLOUD`).
`system.info`'s `can` names the three kinds only then, and only with the
backend's base and the lamp's key at start (`crate::share::Store`). The
first builder gave it to Fourteen on Queue #3997 (30 Oct 15:5x), and the
lamp's side is unowned (#7570) now; the Store's side is Backend3's (Queue comment 6516962994), live in production
since 30 Oct.

- **`skills.share`** (`{"name", "author"?, "sha256"}`): the owner's act from
  the app only, never by voice, and only of what they were shown: the
  app asks first with `"preview": true` (nothing sent; the files' text and
  the package's `sha256`), shows it, and sends that `sha256` with Send. The
  lamp packs again and sends only if the package's SHA-256 is the one
  given, so the bytes that leave are the bytes shown; none given or another
  is refused and nothing goes (the first builder's condition, the
  Reviewer-lead's P2 on #4948). The package carries no time, so the same
  files pack to the same bytes. `name` must be a skill made on this lamp (`made:
  here`, the page's `made_here` group) that is on; else "only a skill made
  on this lamp, or one a paired computer pushed, can be shared" or "turn the skill on before sharing it".
  **Or a skill a paired computer pushed** (`lamp skill push`, in
  `/var/lib/pai/skills-dev` beside the lamp's folder, with its
  `.pushed.json`): shared when it loads, is on, and, if it sees the
  camera's picture, the owner said yes to it (else "say yes to the skill
  seeing the picture before sharing it: it is held until then"); never an
  installed or core skill. The upload then carries a `made_with` form field,
  `sdk`, beside `author` (not in `lamp-skill.json`, which the Store refuses
  an unknown key in); an upload of a skill made here has none. The package
  is still packed again unsigned, and no dot file travels (`.pushed.json`
  and the owner's `.yes.json` stay on the lamp).
  `author`, when given, is a first name: trimmed, at most 32 characters, on
  one line; empty means none. The skill's folder is copied to a fresh
  folder in `pai-cloud`'s own `/tmp` (`PrivateTmp=yes`), without its dot
  files (`.package.json`) and with `made: here` taken out of `SKILL.md`'s
  front matter, since on another lamp it was not made there; packed
  unsigned with `pai_skills::package::pack` (the same checks as `pai-skills
  pack`), and the copy removed whatever happens. The package goes to
  `POST {host}/api/v1/skills/publish` as `multipart/form-data` (`file`, and
  `author` when given), with `authorization: Bearer` and the lamp's key, as
  the ping sends it. `{host}` is the scheme and host of the account's
  `llm_base_url` and nothing after: the Store's routes sit at the host's
  root, not under the ping's base, which ends in `/api/v1/ai/v1` (Backend3
  on #4570). The Store answers inside `{"status": 1, "data": ...}`, and a
  refusal (an HTTP error, or `"status": 0`) is told by its
  `error_message`, else its `error_code`, else its generic `message`.
  Answered `{"sent": {"id", "name", "version", "review_status":
  "pending"}}`, from the Store's `data`; a 2xx whose `data` has no id, name
  or state is "the Skills Store's answer couldn't be read", since the app
  could never take it back.
  **`"preview": true`** sends nothing: the same copy is made and read back
  as `{"preview": {"name", "sha256", "files": [{"path", "text"}]}}` (a file
  that isn't text gives its `bytes` only; at most 65,536 characters in
  all), so the app can show the owner exactly what would leave before Send.
  The files are read as they are, never through the Store's packing rules
  (#8629: a voice-made skill started only by its own words, `asks` with no
  trigger or tool, read "not packed: skill.toml needs a trigger or a tool"
  from its page): when the packer refuses the copy, the preview still shows
  the files, with `"sha256": null` and the refusal in `"pack_refused"`, and
  a send of it is refused as before, since the pack check stays the send's.
  Only the packer's refusal (an `Err` of `pai_skills::package::pack`)
  goes in `pack_refused`: a package it wrote that can't then be read back
  fails the preview itself with "the package: <error>", as it fails a
  send (`share::packed_bytes`, read by both `share::seen` and
  `share::pack`).
  `pack_refused` is in the owner's language, as the told-only line is
  (`share::in_language`): for `vi`, `share::pack_refused_in` gives the
  packer's line in Vietnamese by the first entry of
  `share::PACK_REFUSED_VI` it fits, the packer's own words translated and
  what the line names (a skill's name, a path, or words that are not the
  packer's: the system's error, the reader's reason, and the loader's
  reasons but the two below) kept as the packer said it; a line that fits
  no entry is kept whole. For
  any other language it is the packer's line, as before (Twelve's P3 on
  #8670). The entries: the loader's two reasons a copy meets once `made:
  here` is taken out (no trigger or tool; `asks` beside a trigger with no
  tool), the four made rules (`pai_skills::Skill::made_refuses`), a core
  skill, no version, any other `not packed:` reason (its words kept), a
  package packed then not read back, a name that is not UTF-8, a link, a
  path outside the skill's form, not a plain file, a file changed while it
  was read, and more than 512 files or 16,777,216 bytes. The told-only
  refusal still refuses the preview itself, in Vietnamese for `vi`.
  **Who can see it** (#5209, the first builder's three modes, Backend3's
  fields on the Store): `visibility` is `public` (everyone), `unlisted`
  (nobody browsing; anyone with its link) or `private` (the owner, on their
  own lamps), exactly in lower case, else "who can see it is public,
  unlisted or private" and nothing sent. It goes on the upload as the
  `visibility` form field **only when the app names one**, never `public`
  on the lamp's own: with none the Store uses `public` for a first share and
  keeps the owner's mode for a new version, so a default here would turn a
  private skill public. Every mode is reviewed the same way before any lamp
  can install it. The preview says the mode and the lamp's own line for it
  in `visibility_note`, in the owner's language (`en`, `vi`, `ja`, `zh`,
  `ko` from setup's language file, English for any other), to be read
  before the yes: where the skill goes, that it is checked, who can see it
  ("Private" says it goes to the Store, not that it stays on the lamp).
  The lamp's line is its own because the Store's `visibility_note` comes
  only with the answer to the upload, after the yes (the first builder on
  #5209: the lamp's wording is the lamp's to own; nothing is spoken, since
  sharing is the app's act). With no mode named the preview has
  `"visibility": null` and no line. The answer to Send carries the Store's
  own `visibility` and `visibility_note` when it says them, in English for
  now: the app compares the mode, and shows the Store's when the two
  differ. The three lines in the four other languages are machine-written
  until a reader has read them.
- **`skills.shared`** (`{}`): `GET {host}/api/v1/skills/mine?limit=100`,
  the Store's largest page, newest first: **only the newest 100** a lamp
  sent show (at the Store's 5 a day, about twenty days of them), the rows
  from the Store's `data.data`, answered
  `{"shares": [{"id", "name", "version", "review_status", "review_note"?,
  "visibility"?, "visibility_note"?}]}` (only those fields; `review_status`
  is the Store's `pending`, `approved` or `rejected`, `review_note` its
  reviewer's reason, and `visibility` and `visibility_note` the mode the
  Store holds and its line, which the app can read to say what a new
  version will inherit).
- **`skills.unshare`** (`{"id"}`, 1 to 64 letters, digits, `-` or `_`):
  `DELETE {host}/api/v1/skills/ID`, answered `{"unshared": ID}`.
- **`skills.visibility`** (`{"id", "visibility"}`, an id as `skills.unshare`
  takes one, a mode as above and required): `PUT
  {host}/api/v1/skills/ID/visibility` with `{"visibility": MODE}`. It
  applies to every version of that skill and needs no new review. Answered
  `{"visibility": {"id", "visibility", "visibility_note"?}}`, the mode the
  Store says, else the one asked for. A skill that is not this lamp's, or
  none, is the Store's "skill_not_found", told as its other refusals are.
  A lamp installs nothing again because of this: **copies already installed
  stay** when a skill turns private, a link stops working or its owner
  removes it, unless the Store's review takes it down for safety, as for a
  public skill (Backend3 on #5209).

**What leaves the lamp:** only the skill's own files (`skill.toml`,
`SKILL.md` and anything else in its folder that isn't a dot file), and the
first name the owner typed. What the lamp itself keeps doesn't leave: no
memory, faces, names it knows, recordings, pictures or settings are read
on this path. **But the skill's text is what its agent
wrote from the words it was asked in,** so a name or a detail in those
words ("remind Mai to take her pills at 8") can be in its description or
body, and goes with it. That is why the app shows the whole text (its
`preview`) before Send. The owner's app acts for the whole lamp, so it can
send a skill another person at the lamp made by voice; the preview shows
what it says either way. A reviewer at the Store reads it before
it is listed; only approval signs it with the Store's key
(`8717ddcdf9ac22fb`), and an unapproved package is never listed.

**Refusals and limits.** The Store's own reason is passed on in plain
words ("the Skills Store said: …", from its `error_message`, else its
`error_code`, else its `message`, at most 300 characters); `401` is "the Store didn't know this
lamp"; no answer is "the Skills Store can't be reached now". The key is
never in an answer or the journal. The Store holds each lamp to 5 sent a
day, 3 waiting at once and 20 attempts a day, and each owner to 10 a day
(Backend3, 30 Oct). Each exchange runs on a thread of its own with its own
runtime and waits at most 30 s (`share::WITHIN`), as `skills.install`
waits on the manage helper.

## A skill added from a file (`skills.upload.<upload_id>`, `PAI_SKILL_UPLOAD`)

Off unless `PAI_SKILL_UPLOAD=on` in `pai-cloud`'s unit, with the skills
page and `PAI_CLOUD`, and the backend's base and
the lamp's key at start (`crate::upload::Uploads`); `pai-voice`'s unit
needs the same switch, with `PAI_MAKE_SKILL=on` (the upload rides the
app-make socket, always on) and the say service. Both product units set
it, `pai-cloud.service` and `pai-voice.service` (#5080).
`system.info`'s `can` names `skills.upload` only then. The first builder
approved it on the Queue (3 Nov 14:33) with Backend3's rules; the contract
is Backend3's.

1. The person picks a file on their phone: a package as `pai-skills pack`
   makes it, or a bare `SKILL.md`. The app uploads it to the backend, which
   sends the kind `skills.upload.<upload_id>` (`upload_id`: the first 16
   lowercase hex of the file's SHA-256) with no file inline, as V1's privacy
   kinds and `connector.set`. `pai-cloud` answers `starting` at once, which
   keeps the file on the backend, and does the rest on a thread of its own;
   one fetch at a time. The kind comes from the file's SHA-256, so a second
   upload only touches the first when it is the same file: the same kind
   again while it is in flight (fetched, checked, waiting for the yes, or
   its result not yet acked by the broker) is answered `starting` again and
   joins it, and one result settles both. It is never answered `BUSY`,
   which would make the backend delete the one copy the first is still
   fetching. A different file while one is fetched is `failure`, "a skill
   from a file is still being added", and loses only its own copy. The same
   kind arriving after its result is sent but before the broker acks it
   still joins (the upload is in flight until the ack), so it gets no
   second reply of its own: the kind's one result, already sent, answers
   both.
2. **The message.** `GET <base>/devices/get-message?kind=skills.upload.<upload_id>`,
   `<base>` the account's `llm_base_url` with a trailing `/v1` cut off (as
   the ping's), with `authorization: Bearer` and the lamp's key and
   `x-device-id`; read up to about 1.6 MiB (`upload::MOST_MESSAGE_BYTES`),
   for this kind only. The backend answers V1's shape, the file inside:
   `{"status": 1, "data": {"cmd": "data", "kind": "skills.upload.<upload_id>",
   "data": {"upload_id", "name", "version", "format", "sha256", "size",
   "content_base64"}}}`. `format` is `package` or `skill_md`; `version` is
   empty for a `SKILL.md`; `name` is never used or logged. Anything else:
   "the backend didn't give the file to add".
3. **The file** (`upload::decoded`): at most 1 MiB decoded (`MOST_BYTES`;
   base64 longer than that is refused before it is decoded); its size, its
   SHA-256, and its `upload_id` against both the kind and the bytes must be
   what was said, else "the file isn't the one uploaded". `format` must be
   what the bytes are.
4. **Read.** A file that begins with a `---` line (`\n` or Windows'
   `\r\n`) is a bare `SKILL.md`; anything
   else must read as a package (`pai_skills::package::read_package_bytes`).
   A package carrying the Store's signature is refused, "this skill carries
   the Skills Store's signature: add it from the Skill Store": never added
   as the Store's on this route. A package with `run.py` is refused (no
   code), and so is one with any file but `skill.toml` and `SKILL.md`, or
   either longer than 8 KiB. A skill by its name on the lamp
   (`/var/lib/pai/skills`, core, from the Store or made) or pushed
   (`/var/lib/pai/skills-dev`) is refused, never replaced; one kept by
   `pai-voice` and left off holds no name once no manage helper can still
   put it on, and the new file takes its place there ([skills.md](skills.md), "Added from a file"; the audit's
   B1, 16 Nov). A made or
   added skill removed since (by the app or `pai-skills remove`) is
   dropped from the kept ones first (`made_skill::drop_gone`, as a voice
   make's name is), so the same file can be added again at once (lamp-9adf,
   15 Nov 16:14: refused as "already on this lamp" 3 minutes after the app
   removed it, until its record was dropped at 16:23).
5. **Handed to the voice** on `/run/pai-app-make/make.sock`:
   `{"upload": {"skill_md", "skill_toml"?}}`, waited for at most 25 s.
   `pai-voice` holds it to a made skill's checks and its own, keeps it,
   answers `{"kept": {...}}` or `{"refused": WHY}`, then puts it on at
   once, with no spoken yes (#5977), and says so aloud ([skills.md](skills.md),
   "Added from a file"). A kept answer's `asks_left_out`, the trigger
   phrases `pai-voice` left out of the skill's asks, each with why
   (`PAI_MADE_SKILL_ASKS`), is copied into the app's answer only when it
   is a list, as `secrets` is, so the app can say which and why; absent
   when `pai-voice` sends none.
6. **Settled** (`Uploads::settle`): `pai-cloud` asks `{"added": {"sha256"}}`
   every 5 s, for at most 2 h: `on` is `success`; `left_off` (since #5977,
   kept and not put on by the manage helper) is `failure`, said with
   `pai-cloud`'s own words, "it was kept but isn't on"
   (`upload::LEFT_OFF`), then `: ` and why when `pai-voice` says it
   (`{"state": "left_off", "why"}`: its `not_on` and the manage helper's
   own words, at most 400 bytes, `upload::left_off`; the audit's B2, 16
   Nov: the app showed no reason), as the skills page says why a skill
   doesn't load; the journal keeps "it was kept but isn't on" alone, as
   the why may name the skill (never asked about: "it was kept but never put on",
   `upload::NEVER_ASKED`); let go, or not on within the wait, is `failure` too. The next upload need not wait
   for it.
7. **The result** goes to the app as the kind's second reply, on the
   broker's own loop while online, and is said again if the connection
   drops before the broker's ack: the backend deletes the file on either.
   Once acked, the upload is no longer in flight (`Uploads::acked`).

**Across a restart.** What is in flight is kept in `uploads.json` in
`pai-cloud`'s state folder (`STATE_DIRECTORY`, `/var/lib/pai-cloud`;
0600, written whole as its other state, removed when nothing is in flight):
for each upload only `upload_id`, `kind`, `sha256` (the kept skill's, as
`pai-voice` told it; `null` before) and `state` (`fetching` or `asking`),
never the file's words or the skill's name. At start
(`Uploads::resume`), one `fetching` is fetched again (the backend still
holds the file, as no result was acked) and one `asking` is settled again
by `{"added": {"sha256"}}`, so the app still hears `success` or `failure`
after a restart. After a reboot `pai-cloud` may be up before
`pai-voice`'s socket is: a resumed fetch whose hand-over isn't answered
is handed over again every 5 s for the first minute (`upload::RETRY_WITHIN`),
the file fetched once; a resumed `asking` already keeps asking for up to
2 h. A resumed `success` carries `{"state": "on", "upload_id",
"added": "file", "uploaded": true, "sha256"}` only, the rest being
`pai-voice`'s (`skills.list` has it). A record that doesn't read as one
`pai-cloud` wrote is dropped. The backend drops a file nobody claims within
a day by itself.

The journal says the bytes taken, kept or not and why not, and whether a
yes put it on, never the file's words or its name (`upload::tests`).

Tests: `upload::tests` (the switch and the kind's id; a bare SKILL.md taken
from the message with the key and `success` only once on; left off (with why when told) or
never asked a failure; a package's refusal; a SHA-256, size, id or format
that doesn't match; too big; a Store-signed package; a bare card with
CRLF read as a card; `run.py` and other
files; a taken name; its result kept for the app; the same upload again
joining the one in flight, another file `BUSY`; a restart while asking and
while fetching still telling the app, and one before the voice is up
handed over once it is; the state file never naming the skill
or holding its words, 0600), and
`online::tests::a_skill_from_a_file_is_acked_starting_and_its_result_follows`.

### Run by the lamp's agent (`PAI_UPLOAD_TO_AGENT`, on in the product)

The owner's ask (12 Nov): a `SKILL.md` uploaded from the app runs through
the lamp's agent, as V1's did; the first builder's yes at 19:44. On in the
product since 13 Nov (the owner's ruling: the upload flow goes via the
agent), set in `pai-cloud`, `pai-voice`, `pai-skills` and
`pai-skills-manage@`. A skill granted `net` loads on the skills page too (#7200; a `net` run reaches the public web on 80 and 443 alone, and with lamp-update's one run path on, as in the product, its wrapper finds that way out by the run's id, docs/tasks.md, "On the one run path"). With `PAI_UPLOAD_TO_AGENT=on`
in `pai-cloud`'s unit (`upload::AGENT_ENVIRONMENT`, `Uploads::to_agent`),
a bare `SKILL.md` may be up to 64 KiB (`MOST_AGENT_BYTES`; past it,
`failure` with "its SKILL.md is longer than 64 KiB") and goes to
`pai-voice` whole, which makes it an agent skill (docs/skills.md, "Run by
the lamp's agent"). Its `success` carries `grants`, the task grants read
from the file (`["light", "speak", "camera", "net"]` for a photo booth),
null for any other skill. Off, a bare `SKILL.md` past 8 KiB is refused
for its length as before. The file's words never reach the journal.

### A skill's keys (`skills.secrets`, `skills.secret_set`, `skills.secret_unset`, `PAI_SKILL_SECRETS`, on in the product)

The first builder's ruling (12 Nov 19:44 on #6059): a file's keys go in
through the app, never by voice (docs/skills.md, "Its keys, given in the
app"). With `PAI_SKILL_SECRETS=on` in `pai-cloud`'s unit
(`skill_secrets::product`; on in the product's), with the skills page,
three kinds are taken over the lamp's own account channel and answered inline (`success` with
the data, or `failure` with the `error` below); `can` names them only
while `pai-services`' admin socket is there. An agent skill's upload
`success` carries `secrets`, the names its file needs, when pai-voice
says them.

| Kind | `data` | `success` data |
|---|---|---|
| `skills.secrets` | `{"skill"}` | `{"skill", "needed", "set"}`: the names the skill's `skill.toml` needs, and which of them have a value kept, in that order; never a value |
| `skills.secret_set` | `{"skill", "name", "value"}` | the same, after: `name` one of `needed`, `value` 1 to 4096 bytes with no control character; set again replaces it |
| `skills.secret_unset` | `{"skill", "name"}` | the same, after; a name not set is no failure |

The errors, exact: `the request has fields it doesn't take`; `skill must
be a skill's name: 1 to 64 lowercase letters, digits and hyphens`; `no
skill of that name is on this lamp`; `that skill doesn't need a key of
that name`; `the value must be 1 to 4096 bytes on one line`; `the key
could not be kept`; `the key could not be removed`; `the lamp's services
are not running`; `the lamp's services did not answer in time` (5 s);
and, off, `not on this lamp: <kind>`. The app polls `skills.secrets`
after an upload (whose own answer it sees only as pending) and reads `no
skill of that name is on this lamp` as not there yet, so those words stay
exactly as they are. `pai-cloud` keeps nothing: each
kind is one line to `pai-services`' admin socket (`op` `skill_secrets`,
`skill_secret_set`, `skill_secret_unset`), the value in that line alone,
never a reply, an error or a journal line. `skills.remove` drops the
removed skill's keys there too (`skill_secrets_drop`), and the services'
wipe takes them all. Tests: `skill_secrets::tests`,
`answer::tests::a_skills_keys_are_kinds_only_with_their_switch_and_the_page`.

## A photo or a text from the app (`attach.<id>`, `PAI_ATTACHMENTS`)

Off unless `PAI_ATTACHMENTS=on` (#7659 slice 1, the lamp side; Seventh's
contract on #7659 with the first builder's rulings of 18 Nov 10:24). While
it is on, `system.info`'s `can` names `attach`, so the app shows its
paperclip and share target; off, `attach.<id>` is refused as any kind this
lamp doesn't take, and `chat.send` refuses `images` and `file` as before
(messages.md). `crate::attach`.

1. The app uploads the photo or file to the backend, which sends the kind
   `attach.<id>` (`id`: the first 16 lowercase hex of its SHA-256) with
   nothing inline, as `skills.upload` does.
2. `pai-cloud` answers `starting` at once, then fetches
   `GET <base>/devices/get-message?kind=attach.<id>` with the lamp's own
   key (`upload::fetch_kind`, at most 320 KiB). The message's `data` is
   `{id, kind, mime, size, sha256, sent_at_ms, content_base64,
   request_id?}`.
3. It checks (`attach::decoded`): `kind` is `photo` (a JPEG, `image/jpeg`,
   at most 184 KiB: the app makes it small) or `text` (UTF-8, `text/plain`
   or `text/markdown`, at most 64 KiB; a PDF reaches the lamp only as the
   text the backend took out of it); `size`, `sha256` and `id` are what the
   bytes are. Any other is a `failure` with a fixed reason. `request_id`
   is reserved for "Lamp asks for the file" and ignored for now.
4. It writes `/run/pai-attachments/<id>` (0600, `pai`; the folder is
   0700, made at boot by `pai.conf` and writable in `pai-cloud.service`;
   tmpfs, so a reboot empties it). Only the newest is kept: any other file
   there is removed first.
5. It puts `attachments/arrived` on the bus (`pai_msgs::AttachRef`,
   msgs.md): a path, never the bytes. With no bus nobody is told, and the
   file is removed.
6. The kind's second reply follows on the next tick: `success` with `{id,
   kind, bytes}`, or `failure` with why. The backend deletes its copy on
   either (or after an hour).

One attachment is fetched at a time: another while one is fetched is a
`failure`, "another attachment is still being fetched". The journal says
only the id, the kind, the bytes and the ms, or the id and a fixed reason
(`attach::journal_line`), never what it holds. What the voice does with it,
and when it is let go, is in second-voice.md ("A photo from the app").

## Health and crash reports (#1683, step 1)

If something on a lamp breaks in a home, the company should know and fix it
in an update. The owner's verdict (`v1-verdicts.md`): "Health and crash
reports reaching the company: **System**, opt-in at setup: only health and
crashes, never sound, pictures or words." Agreed on #1683
([the design](https://github.com/autonomous-ai/physical-ai/issues/1683#issuecomment-6259598135)
and the first builder's yes; the backend agreed the record on #1683, with
[two changes](https://github.com/autonomous-ai/physical-ai/issues/1683#issuecomment-6259804444):
a sub-topic and `id`). This is the lamp side
(`crates/cloud/src/reports.rs`); the app's screen and the backend's store
are built by their own builders. **On by default since 25 Nov 2026** (the
product owner): health and crash reports are on unless a person kept a
no, at setup or later in the app.

**Off unless set.** No health or crash report is queued or sent unless all
three are on: `PAI_CLOUD=on`; `PAI_REPORTS=on` in `pai-cloud`'s unit
(and in the voice's, for the stop by voice), both on in the product units
since #2862; and the person's choice, read at each send, never kept past
a change: on unless they kept a no. Without the switch `pai-cloud` starts
no reports driver, subscribes to nothing for reports, writes no reports
file, and answers `reports.get` and `reports.set` as kinds it lacks.
With a no kept, the driver says
`reports/state` (`share: false`) and does not read health values or queue
crashes. It still consumes local exit notes and keeps their bookkeeping.
The separate local exit-note recorder below does not depend on these
switches or consent; recording a note grants no permission to send it.

### What is sent

Every field is a number, a boolean, an enum, an RFC 3339 time the lamp
writes, or a name from a fixed list, by construction: a part's or a unit's
name in a report is a `&'static str` taken from the list, never the name as
it came; a build is hex digits and `+`; and no type in a report holds text
that came in. So no `message`, `reason`, `values` or journal line can reach
a report, whatever a part writes on the bus or in an exit note. The canary
test (`no_secret_planted_in_any_input_reaches_any_report`) plants a
person's name, a Wi-Fi name, an address, the host name, the zone, a key and
words said in every input, and finds none of them in any report of any
kind, nor in the app's answer.

Every report has:

| Field | Type | From |
|---|---|---|
| `type` | `"report"` | fixed |
| `schema` | `"lamp-report/1"` | fixed: adding a field keeps `/1`; removing, renaming or retyping one is `/2` |
| `device` | `"lamp"` | as every other reply: the backend routes by it |
| `id` | string | the device's id, as `info` carries it: the backend finds the device by it, and drops a message without one |
| `generation` | `"lamp-v2"` | as setup's status says it |
| `kind` | `health`, `crash` or `stopped` | |
| `seq` | number | counts up on this lamp; starts again after a reset |
| `sent_at` | RFC 3339 UTC, whole seconds | set once, when the report is made, and kept on every send again: the backend drops a duplicate by `(device, seq, sent_at)` |
| `clock_synced`, `uptime_s` | bool or null, number | `board/state` (a crash and `stopped` say null and 0) |
| `build` | `<sequence>+<commit12>` or null | the build the lamp runs when the report is made, as `version` says it (#8884): a crash after an update is the new build's |
| `dropped` | `{queue_full, over_rate, too_big}` | the lamp's own counts of what it did not send |

- **`health`** adds `level` (`robot/health`; `stale` when it is past its
  lifespan), `parts` (`[{name, level, age_ms}]`, worst first, at most 32,
  named by the list; no `message`), `missing`, `other_parts` (names not in
  the list, and parts past 32), `board` (`cpu_load` 2 dp, `memory_used` and
  `disk_free` 3 dp, `hottest_c` 1 dp, `wifi_dbm`; zones' names are never
  sent; `cpu_c`, `throttled` and `throttled_s` are null in step 1, as they
  are only on the board's own diagnostic), `online` and `down_for_s`
  (`robot/online`), `selftest` (`{verdict, failed, other_failed,
  not_checked, build}`, part names only, never a reason or a value) and
  `restarts` (each unit's `NRestarts` since boot) and `failed_units` (a sorted,
  unique list of units whose `ActiveState` is `failed`, always `[]` when none
  are observed). Both use one `systemctl show` query within the existing 2 s
  command budget, with its success or failure cached for 60 s. Health also
  adds `waits`, only when something waits
  (`{unit: why}`, both fixed text): with `LAMP_UPDATE_SELF=on` in
  `pai-cloud`'s own environment too, `systemctl show` of
  `lamp-update-back.timer` within 2 s, and unless it is loaded, persistently
  enabled and active, `{"lamp-update.service": "independent recovery is not
  ready: no armed lamp-update-back.timer"}`: lamp-update's self-update waits
  for it (#2709, `updates.md`). It reads only the timer, not the fallback
  file or its service, which lamp-update checks too; a query that fails says
  nothing. Off (the switch unset), the field is left out and nothing is
  asked. An added field, so still `lamp-report/1`. Health also adds
  `skills`, the skills counted, when the skills folder was read ("Skills,
  counted", below).
- **`crash`** adds `unit`, `result` (systemd's `$SERVICE_RESULT`:
  `exit-code`, `signal`, `core-dump`, `watchdog`, `timeout`, `oom-kill`,
  `start-limit-hit`, or `other`), `exit_code` (with `$EXIT_CODE=exited`),
  `signal` (`SIGSEGV` and fifteen others by name, when `killed` or
  `dumped`), `ran_s`, `restarts_since_boot`, `level_before` (that part's
  level in the last `robot/health` read) and `panic`, null until step 2.
- **`stopped`** adds nothing: the last word when the person says no, so the
  backend deletes what it has of this lamp.

**The lists.** Parts: the product's `--expect` list
(`deploy/product/pai-health.service`) and those `pai-health show` knows
by name, plus `skills` and `cloud`. Units: the product's `pai-*.service` and `lamp-update*.service`
files, held the same by a test. Self-test parts: those `pai-selftest`
names.

**Manager query bounds.** The health queries and exit-note metadata query
accept a complete UTF-8 response through 256 KiB within two seconds. Closed
stdout does not end the deadline while the command still runs, and an exited
leader does not end it while a descendant holds stdout. A timeout, oversized
response, invalid UTF-8 or failed command supplies no observation; a prefix is
never interpreted as a successful complete response. Unit-query failures still
cache empty states for 60 seconds, recovery-query failures still omit `waits`,
and unavailable exit metadata still allows the exit note and service stop.
No report consent gate, text filtering or stop/restart allowance changes.

The private nonblocking reader retains the unreaped leader through output
validation and stops its owned group on failure. It never signals a group
after losing that identity to another reaper. A successful response does not
promise cleanup of detached descendants or descendants that closed stdout.
Kernel spawn/reap and filesystem operations have no new hard deadline, and
this per-query limit is not an overall health-report deadline.

The query tests include a writer that never closes stdout and one with a
pipe-holding child. Both must be refused at the size cap before the query
deadline, and their owned processes must be gone within the bounded probe.

`failed_units` is a current observation, not a count or a crash history. A
failed oneshot appears even with `NRestarts=0`; after it recovers, it leaves
the list on the next fresh successful systemd sample. The usual health
cadence and 60 s query cache still apply. Names must exactly match `UNITS`;
unknown names, unknown states, missing fields, malformed records and
duplicate `Id` or `ActiveState` fields do not name a failed unit. Repeated
records for a listed unit are ambiguous and omit that unit. The health
builder filters, sorts and deduplicates the names again. A failed query
produces an empty list and restart map, so `[]` alone does not certify that
every service is healthy. This additive field keeps `lamp-report/1`, needs
no extra switch or query, and is read only for a due or urgent health report
after the existing consent check and voice deferral. The separate `waits`
query and its self-update switch are unchanged.

**Never sent:** sound, pictures, anything said or typed, any name (the
person's, a face's, a speaker's), Wi-Fi names or passwords, addresses, the
host name, the zone, reminders, tasks, memory, skills' contents, any
message, reason or journal line, and the person's key. The other replies'
identity (`mac`, `local_ip`, `timezone`) is not used: a report has its own
builder. The 15 s ping is unchanged.

### Skills, counted

The owner's ask on #4710 (3 Nov): how many skills are on, how often they
run, and what became of the skills asked for by voice and from the app,
since a made skill never reaches the backend. Both makers' asks are counted
here, on the lamp, so the backend counts no app make itself and nothing is
counted twice. An added field under `lamp-report/1`,
`skills`, on a health report (Backend3, #4710: no new schema, the report
within its 4 KiB). It has no switch of its own: it goes with the reports'
three gates, and nothing is read after the person's no.

Only numbers, enums, dates and a Store package's SHA-256 (64 lowercase hex,
the id the Store's catalogue names it by). Never a skill's name, title,
words or files, nor a made skill's SHA-256.

```json
"skills": {
  "day": {
    "date": "2026-11-03",
    "on": {"core": 12, "store": 2, "made_voice": 1},
    "kept_off": {"made_app": 1},
    "made_by_voice": {"kept": 2, "on": 1, "refused": 1, "left_off": 1},
    "made_by_app": {"kept": 1, "refused": 1},
    "runs": {"core": 40, "store": 9, "made_voice": 3},
    "store": {"<sha256 of one>": 7, "<sha256 of another>": 2},
    "store_rest": 0
  }
}
```

| Field | What | Read from |
|---|---|---|
| `day.on`, `day.kept_off` | skills on at the day's last reading, and kept on the lamp but not on (turned off, shipped off, an add-on with add-ons off, or one that does not load), by source | the skills folder with `pai-skills`' own loader and its off file, as the skills page reads them; a made skill's maker from its own card |
| `day.runs` | runs that day (the lamp's local day), by source | `pai-skills`' running totals, `runs.json` in its `--state-dir` (`skills.md`, "Runs, counted"), made skills' by the maker on each card |
| `day.store`, `day.store_rest` | the Store's runs that day by package SHA-256 (`installed_from`), the 50 most run, the rest summed | the same file |
| `day.made_by_voice`, `day.made_by_app` | asks to make a skill that day, by voice and from the owner's app: `kept` (a made skill kept), `on` (put on, at once since #5977), `refused` (made nothing), `left_off` (kept and couldn't be put on, or asked about before #5977 and not put on) | the voice's running totals per maker (`counts.json` beside the made skills), asked on its app-make socket with `{"counts": {}}`, within 1 s; a voice from before it counted the app's says only `made_by_voice` |

- **Sources** are map keys: `core`, `store` (the Skills Store), `made_voice`
  and `made_app` (made on this lamp, asked for by voice or in the owner's
  app), `made_unknown` (made on this lamp before the maker was written on
  its card), `pushed` (by a paired computer) and `other` (put on from a
  folder or a file). A key not there is 0, so a later source (`uploaded`)
  is a new key under the same schema. So are the outcomes.
- **A made skill's maker is on its own card:** the voice writes `made_by:
  voice` or `made_by: app` beside `made: here` in its `SKILL.md` when it
  packs it, inside the package, so the SHA-256 it is put on by covers it
  (`pai_voice::made_skill::Maker`); a skill written in the app (`written:
  app`) is the app's too. `pai-skills` counts each run by the card it
  loaded, and the report reads the same card, so neither asks the voice
  and a skill's runs never move from one maker to the other. One made
  before the marker says neither: `made_unknown`, never guessed. A shared
  skill's package has the marker taken out with `made: here`.
- **A day** is the change in the running totals between two readings, one
  at each health report, put on the lamp's local day of the later one, in
  the system's zone (`/etc/localtime`, read at each reading through
  `pai-local-time`, so a zone changed in setup counts from the next one;
  UTC when it can't be read), so a day's edge is within one health, 15
  minutes. `date` is that local date. The first reading only begins the
  count, and a total that went down (a file begun again) counts from 0. The
  days are kept in the reports' own state (`reports/state.json`), at most 7,
  each with at most 64 Store packages apart.
- **Sent only once over:** each health carries the oldest local day that
  is over (by the zone of the last reading) and not yet acknowledged,
  whole; today is never sent, so two reports 15 minutes apart never tell a
  run between them. The skills on and kept off go only inside the day, as
  they were at its last reading (El's HOLD on #5096), so two reports never
  tell a skill made, put on or turned off between them either; with no day
  over the field is `{}`. Every day read is sent once over, its counts 0
  or not. A day is let go when the broker acknowledges the report that
  carried it, and the next day goes with the next health. A day
  acknowledged is never counted on again: a zone moved west across
  midnight puts what comes on it on the next date instead
  (`an_acknowledged_day_is_never_counted_on_again`).
- **A clock not set yet** (`clock_synced: false`) counts nothing: its
  reading would put the counts on a wrong date, even one already sent. The
  next reading with the clock set counts the change since the last one
  (`a_clock_not_set_counts_no_skills`).
- **A no** deletes the days with everything else, and asks the manage
  helper (`{"forget_counts": {}}`, root's, which owns both files) to
  delete `pai-skills`' `runs.json` and the voice's `counts.json`, each
  under its writers' lock. It is asked at once and, while not done,
  again after 20 s, 40 s, 80 s and so on, doubling up to 10 minutes
  (`FORGET_MOST`) between asks, until it says done
  (`reports/state.json` keeps that it is owed; a restart asks at once).
  `pai-cloud` asks one at a time and waits at most 5 s for each answer,
  so it holds at most one of the manage socket's four connections, and
  none between asks (#7967: asked every 10 s, the socket filled and the
  voice's skill runs were dropped). Once the helper can answer done (its
  locks bounded, #7907), the counts are forgotten within 10 minutes.
  Tests: `reports::tests::a_forget_not_done_is_asked_again_later_each_time`,
  `reports::tests::the_forget_holds_one_manage_connection_at_most_and_none_between_asks`.
  Runs counted in a running
  part's memory and not yet written (at most a minute's) begin the next
  file. Nothing is sent without a yes, and a yes again begins the count
  anew from its first reading.
- **Within 4 KiB** (with room for the longest `id`): the Store list is cut
  first, the least run summed into `store_rest`, so the Store's total stays
  whole; with none left, the day is left out, its skills on and off with
  it (and kept for the next report). Tested at the limit
  (`the_skills_field_is_cut_to_the_report_limit`).
- **Not read:** with no skills folder the field is left out; with no runs
  file there are no runs, and with no answer from the voice (its app-make
  socket runs only with `PAI_MAKE_SKILL=on` and the say service) no asks. The made
  skills' split does not depend on the voice
  (`made_runs_split_by_the_card_whoever_answers`).
- **Counting never waits:** a skill's run and a voice turn each add to an
  atomic in memory; a thread of their own writes the totals at most once a
  minute, so a restart loses at most a minute's counts. Reading happens only
  in `pai-cloud`, at a health report.
- **The canary** (`no_secret_planted_in_any_input_reaches_any_report`,
  with the skills now among its inputs, and
  `no_secret_planted_in_the_skills_reaches_a_report`) plants names and
  words in a core, a Store, a folder, an app-made and an older made
  skill's name, title, install record and off file, keys in the runs'
  file and fields in the voice's answer, and finds none in the report,
  while the counts are there. A pushed skill lives in the developer
  folder, which the report never reads; its runs count by source alone.

### Report counters (#6256 F8)

Vietnamese: [vi/report-counters_vi.md](vi/report-counters_vi.md).

For Backend's B10 dashboard by region (a lamp in China against the rest):
an added field under `lamp-report/1`, `metrics`, on a health report, in
the shape Backend posted on #6256 (12 Nov, with Twelve's `mqtt` block).
The shipped build omits `metrics`. Setting `PAI_REPORT_COUNTERS` has no
effect. Cloud counting and setup's Wi-Fi counters are disabled, and voice
starts without a timing publisher.

The example and collection rules below describe the implementation exercised
by tests with counting enabled. Reports still require consent and pass through
all three gates. The counters contain only numbers. The backend groups them
by region.

```json
"metrics": {
  "voice_turn_ms": {"edges": [500,1000,1500,2000,3000,5000], "counts": [0,4,9,3,1,0,0]},
  "ota_download_s": {"edges": [30,60,120,300,600], "counts": [0,1,0,0,0,0]},
  "wifi_setup": {"attempts": 2, "ok": 1, "fail_password": 1, "fail_no_ip": 0, "fail_other": 0},
  "mqtt": {"transport": "tcp", "reconnects": 0, "tcp_fail": 0, "wss_switches": 0}
}
```

A value is in the first bucket whose edge it is under, and past the last
edge in the last bucket. A block with nothing in it is left out; `mqtt` is
always there, zeros when nothing went wrong.

| Block | Measured by | How it reaches `pai-cloud` |
|---|---|---|
| `voice_turn_ms` | `pai-voice`: the end of speech decided to the answer's first audio, the trace's `answer_first_audio` `after_decision_ms` (a lamp's own line, with no end of speech, is not counted) | `voice/turn_time` (`pai_msgs::VoiceTurnTime {after_ms}`, an event), published only with an explicit bus publisher (`TurnTimeOut::on` in `turn_time_out.rs`) |
| `ota_download_s` | `lamp-update`'s `fetching` step: its `step_started_at_unix_ms` to the next step's in the same round; a round that ends in `fetching` (a failed download) counts nothing | `update/status`, read every second with the yes (`counters::Fetching`) |
| `wifi_setup` | `pai-setup`'s join (`wifi::join`): `ok`, `fail_password` (`wrong_password`), `fail_no_ip` (`no_dhcp`), `fail_other` (any other reason) | running totals in `/etc/pai/setup/wifi-setup.json` (0644, wiped by a factory reset), written by `wifi_counts::count` in tests. In setup, `wifi_counts::on()` returns false |
| `mqtt` | `pai-cloud`'s own connection (`online.rs`): `transport` now (`tcp`, or `wss` while F9's bridge lives), `reconnects` (every CONNACK after the first since `pai-cloud` started), `tcp_fail` (TCP connections that never reached a CONNACK), `wss_switches` (times it went over to WSS) | in process (`Reports::link`) |

- **Since the last report:** what is counted and not yet acknowledged is
  kept in the reports' state (`state.json`); a health carries it less what
  a health handed and not yet acknowledged carries, and the broker's ack
  takes away only what that report carried. A report lost on the way, or a
  restart, sends the counts again with the next one. Counts live in memory
  as they come and reach flash with the state's next write (a report put or
  acknowledged): no count adds a write of its own.
- **Setup's joins wait on the lamp** until a report takes them, so a lamp
  that joined after failures tells of them; what `pai-cloud` already took
  is kept as a base, so a join is sent once.
- **Only with the yes:** a voice wait, a reconnect or a download that comes
  while there is no yes is not counted (the voice's waits are still taken
  off the bus and dropped). A no deletes the counts, and setup's joins up
  to it are never sent.
- **Bounded:** the counts are a fixed set of numbers (21), whatever
  happens; `voice/turn_time` is read without waiting, each second.

### How often, and how it is sent

- **Health:** five minutes after `pai-cloud` starts, then every 15
  minutes. A part at `error` for 60 s sends one at once, at most once an
  hour for that part. It waits while `voice/state` is not `resting`, up to
  60 s.
- **Crash:** each exit note is read within 10 s and handed over at once,
  at most 12 an hour and 50 a day across every unit; past that only
  `dropped.over_rate` counts up.
- **Size:** at most 4 KiB, with room kept for the longest `id` and its
  key; `skills` is cut to fit first ("Skills, counted"), and one still over
  is not sent and counts in `dropped.too_big`.
- **The wire:** `pai-cloud`'s own connection and login, on
  **`<fd_channel>/report`**, at QoS 1. Below the reply channel, so a report
  is never handed to the app's side as a reply (the backend). No reply is
  expected. A report is handed to the client only while connected and kept
  until the broker acknowledges it: the client numbers its publishes in the
  order they are handed over, so each acknowledgement is matched to its
  report. A connection that drops first loses the client's copy (a clean
  start), and the lamp hands the report over again, with the same `seq`,
  once it is back.
- **The queue,** `/var/lib/pai-cloud/reports/`: crash reports are files
  there (0600), read back when `pai-cloud` starts. The newest ordinary
  health waits in memory. One health carrying update counts can also wait
  in the private queue state until acknowledgement, expiry or opt-out.
  Bounded at 64 reports or 256 KiB, nothing older than 7 days; when full,
  the oldest health goes first, and a crash only when nothing but crashes
  is left, each counted in `dropped.queue_full`.

### Crashes: the exit note

`lamp-update install` places the reserved
`/etc/systemd/system/UNIT.d/exit-note.conf` for every service in Cloud's
fixed `reports::UNITS` list, including its six templates. An install test
holds the installer list equal to Cloud's list and the product's service
files. Each drop-in runs `pai-cloud exit-note %n` as `ExecStopPost=` with
the existing `-+` prefixes (`deploy/product/exit-note.conf`): the recorder
runs as root and a failure never fails the service's stop. The installer
adds no reporting switch, consent, service write path or network access,
and starts no service. It records reload debt before writing these files;
a failed install retries it. A reinstall leaves identical files alone,
repairs a missing reserved file, and preserves every other drop-in,
including an earlier prefix trial file.
The recorder is appended to any existing `ExecStopPost` commands. If an
earlier stop-post command fails without `-`, systemd skips the later ones
([command ordering](https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html#ExecStopPost=));
installing a hook therefore cannot guarantee a note for every failure.

The recorder writes only systemd's
`$SERVICE_RESULT`, `$EXIT_CODE` and `$EXIT_STATUS`, the unit's name,
`systemctl show`'s restarts and run time, the monotonic time and the boot,
to `/run/pai-exits/<unit>@<at_us>.json` (root, 0644), the newest 8 per
fixed unit name. An instance of a listed template is stored under the
template name, such as `pai-setup-change@.service`; its instance text is
never in the note's contents, filename or report. The recorder still asks
`systemctl show` about the actual instance for its run time and restart
count. Empty or unrelated instances are refused. A `success`, or a unit
not on the list, writes nothing; no journal is read.

These bounded local notes can be written with sharing off. With its
reporting switches on, `pai-cloud` reads the folder every 10 s and takes
each note once, across its own restarts, until the next
boot, even without a yes; queueing and sending a crash still require the
person's current yes. The recorder itself never connects to Cloud.
Core dumps and backtraces are never sent; step 2's panic hook
(`{file, line}` only) comes after step 1 has run
a week.

### Update counts

With health reporting permitted, the health report can carry `updates`
independently of the optional timing metrics. For example,

```json
{"updates":{"rows":[{"target":21161,"outcome":"refused","cause":"skill_incompatible","count":2}],"overflow":0}}
```

Each row counts observed ends for one verified target sequence (null if
unknown), outcome (`refused`, `failed`, `rolled-back`, `self-put-back`) and
cause (`skill_incompatible`, `part_unwell`, `cut_short`, `self_unconfirmed`
or `other`). Older ends without a cause count as `other`. Eight groups fit
in the accumulator. Additional groups contribute only their number of
attempts to `overflow`. Rows that exceed the report byte limit wait for a
later report. The lamp remembers the last observed end across restarts,
counts repeated attempts even when alerts are suppressed, subtracts sent
counts on acknowledgement and clears pending counts on opt-out. The
outstanding report keeps its original payload, sequence and send time
across restarts and reconnects. New attempts wait for its acknowledgement.
Expiry discards its counts so they cannot get a second identity. A round
overwritten before pai-cloud observes it cannot be counted.

After normal report deduplication, sum `count` for rounds. Count distinct
values of the existing device field `id` per group for affected lamps. Two
refusals by one lamp count as two rounds and one lamp. No extra identifier,
skill name, path, diagnostic or utterance is sent.

### Software update alerts

When the lamp updates itself, the company is told at each stage, so a
refused or rolled-back update is seen without asking the person. It is not
a report kind: `pai-cloud` posts to the backend's alert endpoint, the
`/v1/alert` under the account's `llm_base_url`, whether that ends in `/v1`
or not, with the voice's key as the bearer and the body
`{"device_id", "type": "ops", "message", "ts", "alert_id"}`
(`crates/cloud/src/update_alerts.rs`). The health counts above travel separately.

**Off unless set,** by the same three gates as the reports: `PAI_CLOUD=on`,
`PAI_REPORTS=on`, and the person's choice (on unless they kept a no),
read at each send through the reports' own reading. Nothing is sent or
retried without them, and a stage seen while any gate is closed is
dropped, not kept for later. The small
file below is kept either way: it holds no personal data (outcomes, builds
and times) and is what stops a stage seen before the yes being sent after
it.

**One alert per stage of a round,** from `update/status`: `started` (the
first phase after `idle` that goes on to fetch; a round that only checks
says nothing), then `done` (`switched`, or `held`: kept with pai-body held as before, #6113), `failed`, `refused`, `rolled-back`
`self-switched` (lamp-update took its newer self; read below) or `self-confirmed` (its new
self confirmed that switch; a self-switch has this confirmation alert once
lamp-update says it, and it breaks a repeating streak like `done`), or `self-put-back` (the old
lamp-update was put back because the new one did not take, always told,
with no build, reason or time, and it breaks a streak like `done`). A lamp
whose put-back helper is older than lamp-update's change writes
`self-put-back` only to its journal, so it is not told there until a
confirmed lamp-update refreshes the helper. A round whose `started` was told and that ends with
nothing switched (`not-quiet`, `unreachable`, `would`, `up-to-date`,
`nothing-published`) ends as `not-switched`, with `code:` the outcome's
own name (`other` for a name not known), so no start is left without an
end. Those outcomes in a round with no `started` told are not alerts.

**`self-switched` is usually the whole update, not half of it.** lamp-update
names two round ends `self-switched` (`round::Outcome::kind`), and the alert
can't tell them apart:
- **`SelfSwitched`:** the parts switched to `to` *and* lamp-update took the
  newer self the build carries, in one round. It ends so whenever the build
  carries a lamp-update other than the running one. Builds are reproducible,
  but a promote spans many builds: 9 of the 10 stable promotes since 8327
  changed lamp-update's hash (8545 kept 8525's). So on a self-updating
  product lamp this, not `done`, is how most updates end: `started`,
  `self-switched`, then `self-confirmed`. `done` comes only from a round
  whose lamp-update is unchanged (Second, on #4370's run, 30 Oct). A round whose parts were
  already on `to` (`UpToDate`) ends the same way when lamp-update is not
  yet on that build's own self, e.g. after an `install` or a self put back
  (`round.rs`, `run.own`): there too the parts run `to`.
- **`Climbs`:** the build needs a newer updater than the one running, so only
  lamp-update was taken; the parts stay on the old build until the next
  round, and `to` is still the build it climbed for. That round is not a
  wait for the timer: once the new self confirms itself, `serve` goes
  straight on to a round (lamp-9adf at 8899: `confirmed` at 15:37:59,
  `up to date` at 15:38:01), so the parts' own end normally follows within
  minutes, on the same quiet terms.
  Since #4582 every product build asks for updater 9, so each lamp's first
  update from a build before it (updater 8 or lower) is a climb:
  `self-switched` (the climb, which goes on from `checking` with no phase
  that tells `started`), `self-confirmed`, then the parts' own round,
  `started` and **`done`**, since that round runs the lamp-update the
  build carries, unchanged (lamp-9adf, 8899 to 8999, 30 Oct; an end is told
  when it is first seen, even with the next round already going). Its
  updates after that end `started`,
  `self-switched`, `self-confirmed` as above.

So from the alerts alone, a `self-switched` with `to` doesn't prove the
parts run `to`: after a climb they do only once a later round ends `done` or
`self-switched` again (a climb's `self-confirmed` follows it the same way).
Telling the two apart in the alert would be a new stage name, which older
lamp-clouds would have to parse; that's the backend's and the first
builder's call (#4370). The message is a fixed template:

```
Software update lamp - done
from: 3309+4a39f04
to: 3310
took: 95 s
```

`from` is the build the lamp ran when the round began: its sequence, `+`
and the first seven characters of its commit (the sequence alone if the
commit is not hex), and `to` the build the round was about. A `code:` line (a fixed
reason name: the last phase the round said, or `models`) and the `took`
time (the end's time less `last.started_at_unix_ms`, the round's
`checking`, in whole seconds, never negative) come from lamp-update's
`last.reason` and `last.started_at_unix_ms` when it says them; absent, the
lines are left out. A reason that is not on `update_alerts::REASONS` is not
told. An optional `cause:` line gives the fixed decision code beside the phase. Every value is
typed so that no text that came in can reach an alert (the part, a build,
a stage, a number); a canary test plants secrets in every input.

**A repeat is told once.** A lamp that keeps being refused, failing, or
talked to through every update window would send the same alert each round.
A `refused`, `failed` or `not-switched` end is told once per stage, build,
code and cause (a missing field counts as its own value), and told again
only after a round ends some other way (`done`, `rolled-back`,
`self-switched`, or a different stage, build, code or cause). While such a streak
holds, the `started` of the next rounds is not told either, since its end
would not be. The streak is kept in `update-alerts.json` too, so a restart
mid-streak tells nothing again; a file from before this field loads as no
streak. So the end that breaks a streak is told without its start, and with
`took:` once lamp-update gives when the round began.

**Once, across restarts.** `update/status` says the last result every
minute and again whenever lamp-update or pai-cloud starts, and a round
restarts pai-cloud when it changed it. `update-alerts.json` in
pai-cloud's state folder (0600) keeps the last end told, keyed on outcome,
build and time, and the round whose start was told, so neither goes twice
and a start from the old pai-cloud and the end from the new one are joined.
With no such file the result found is taken as told. A factory reset empties
the folder with the rest.

**Best effort:** a 10 s timeout, one try, a failure said in the journal
(`an update alert was dropped: …`) and dropped; never queued or retried.

**The first build that carries alerts cannot send its own rollback:** a lamp
put back from it runs the previous `pai-cloud`, which has none. A
`rolled-back` is seen from the second such build onward.

### The person's choice

- **At setup**, `"share_reports"` in the setup request: only the JSON
  `true` is a yes, and any other value given is a no. Setup keeps that
  answer, a no included, in `/etc/pai/setup/reports.json`
  ([setup.md](setup.md)), which `pai-cloud` reads where it is. A request
  without the field gives no answer: nothing is written, and a no kept
  before stays. The lamp's own setup page asks too
  (#2862): "Send health and crash reports", a box that shows the answer
  setup's status says is kept, or ticked with none kept (reports are on by
  default, the product owner's call of 25 Nov 2026). It sends
  `share_reports` only when the person changed the box (#8642), so an
  untouched box keeps what was kept. Unticked, it keeps a no.
- **Later, in the app:** `reports.get` and `reports.set` (the device API
  above), the only way to turn reports on after setup: it is the person's
  own tap, from their account. `pai-cloud` keeps that choice in
  `/var/lib/pai-cloud/reports.json` (0600), which wins over setup's.
- **By voice:** "stop sending reports" calls `reports_stop`, a system
  function the voice declares only with `PAI_REPORTS=on`
  ([tools.md](tools.md)). It puts `{"share": false}` on `reports/request`
  and answers from `reports/state` within 2 s. **The bus can only turn
  reports off:** `pai-cloud` takes no `share: true` from it, since
  anything on the lamp can write there. There is no voice "on".
  **A held line's stop is done** (the first builder on #1722, 16:44):
  when the busy-room rule holds the line's answer, `reports_stop` still
  runs and the spoken answer stays held, since stopping only reduces what
  leaves the lamp ([attention.md](attention.md), "What happens to an
  answer that is held back"). It costs all of a no, below. **It is made
  visible, never silent** (the first builder on #1722, 18:44, on Third's
  read of #1880): the voice asks with `held: true`, and `pai-cloud` keeps
  the stop with `by: voice`, `held: true` and when, says them on
  `reports/state`, and returns them in `reports.get` for the app's row.
  The voice says it only when asked about reports: `reports_state`
  ([tools.md](tools.md)) answers "Someone asked me to stop them at 3:04 pm
  today. They can be turned back on in the app." It is never announced
  unasked. The ruling's example said "say 'start sending reports'", but the
  voice can only turn reports off, so it points to the app. A stop when
  reports are already off changes nothing, so the stop that stopped them
  is the one kept. The journal says `request N: reports_stop done though
  the answer was held (consent withdrawn)`. #1796's spoken
  stop on lamp-06c1 had shown the call dropped with the answer.
- **A no deletes:** every queued report and its file goes at once, and one
  `stopped` takes their place. It is kept, on flash too, until it is sent,
  never dropped offline, and sent once more on the next connection: the
  broker's ack is not the backend's store, and a no lost there would last
  until the reports expire (the backend; deleting twice is harmless). A yes
  again drops a `stopped` already through once, so it never comes after
  the new reports. Nothing else is sent after it.
- **Factory reset** removes `/etc/pai/setup/reports.json` and empties
  `/var/lib/pai-cloud` (the later choice and the queue); the next setup
  asks again, and with no answer reports are on.
- **On by default (the product owner, 25 Nov 2026):** neither record
  there (setup's and `pai-cloud`'s own both not found) reads as a yes
  nobody gave, with no `by` and no time (`read_consent_or` with
  `pai_msgs::consent::reports_by_default`; setup's status reads its
  record the same way, `kept_share_reports`). A kept `false`, setup's or
  the lamp's own, stays off, and so does a record this build can't read:
  the same rule as the consent folder's yeses (`pai_msgs::consent::allowed`).
  `PAI_NOTICING_BY_DEFAULT` (#7767) no longer reaches reports: it keeps
  desk pictures, face expressions and room sounds only.

### Its files, one release forward (#2052)

A build put back after a newer one ran reads what that build wrote
([updates.md](updates.md), "Every part's saved data, one version ahead").
Each case below is said once in the journal, as `pai-cloud reports: …`.

- **The choice, for privacy: what it can't read is off, never on.** Its own
  `reports.json` with a field it doesn't know (only `share`, `at`, `by`,
  `held` are), a `by` it doesn't know or a `held` that isn't a boolean
  reads as off, whatever its `share` says, and is kept as it is, so a roll
  forward reads it again. A newer record whose `share` isn't a boolean is
  not kept in place: this build can't read it, so at start it is set aside
  and an off written, as below. That fails safe; a roll forward reads the
  off. Setup's with a field beyond `share`, `asked` and
  `at` reads as off too; `asked` above 1 is still the re-ask, as before. A
  file it can't read at all (not JSON, cut short, no boolean `share`, can't
  be opened) reads as off: its own never falls through to setup's older
  yes. At start its own is set aside whole as `reports.json.unread-<s>` and
  an off (`by` null) written in its place; nothing is sent for it, not even
  `stopped`. Setup's is root's in `/etc`, which `pai-cloud` can't write,
  so it is left there.
- **A no over a record it can't settle:** a newer build's record or one
  spoiled while running reads as off here, but may be a yes to the build
  that wrote it, so it is not taken for a no already given. The voice's
  and the app's no are both written, delete what waits (the newer build's
  kept reports too) and queue `stopped`, sent twice as any no's.
- **The queue:** a report under `lamp-report/1` with a field it doesn't
  know is sent as is, the newer build's own report under the schema the
  backend agreed. A higher `schema`, or a `kind` it doesn't have, is kept
  where it is and **not sent**: the backend has agreed only `lamp-report/1`'s
  kinds, and one it can't take would be acknowledged by the broker and
  lost all the same; the newer build sends it when it is back. A no deletes
  those too. A file it can't read (not JSON, cut short, over 4 KiB, no
  `sent_at`) is set aside whole as `<seq>.json.unread-<s>`, never sent, and
  the rest are read. `state.json` reads a field added or gone; one it can't
  read is set aside whole as `state.json.unread-<s>`, and the next `seq`
  goes past every report still on flash. With the queue empty too, `seq`
  starts again at 1, so a seq can be used again; that is harmless, since
  the backend drops a duplicate by `(device, seq, sent_at)` and `sent_at`
  differs.
- **The exit notes:** a field added reads; a note it can't read is skipped
  and left whole, since the folder is root's and goes at the next boot.
- **The journal** names the file and why, and a JSON error by its kind,
  line and column only (#2061's rule): never a value from the file, a
  newer `by`, `schema` or `kind` included.

On the bus: `reports/request` (`ReportsRequest {share}`, an event) and
`reports/state` (`ReportsState {share, queued, by, held, at_s}`, kept,
every 5 s, lasting 15 s), in [msgs.md](msgs.md). `pai-cloud` keeps `by`,
`held` and `at` beside `share` in its own `reports.json`; when several
asks come in one second, the stop is kept as held only if every one was.

### Changes from the design

- Setup's file is read where it is (0644) rather than handed in by
  `LoadCredential=`: a credential whose file is missing stops a unit from
  starting, and no lamp set up before this has one. No unit line changes:
  `ProtectSystem=strict` leaves `/etc` and `/run` readable.
- Added under `/1`: `dropped.too_big`, `selftest.other_failed` and the
  `other` result.
- From the backend on #1683: the topic is `<fd_channel>/report`, not
  `fd_channel`; the payload carries `id` (the design proposed none);
  `stopped` is kept until it is sent and sent once more on the next
  connection, rather than dropped when offline.
- "Are you sending reports?" by voice is `reports_state` (above), declared
  beside the stop behind the same switch (`tools.rs`): two functions.

### The backend's side, as agreed

Reports are kept by device, apart from the account and the person's
profile, for 90 days, then deleted; not used for analytics, and report
bodies stay out of the backend's logs. Support reaches them only with the
lamp's id the person gives. `stopped` deletes that device's reports and
nothing more is kept until reports start again; removing a device from its
account deletes them too. **The store is up, in the test environment and in
production (#1683, 19 Oct)**, and the company broker takes a publish on
`/report`. What the backend reads from a report is in "What the backend
reads", below.

Not shown: no lamp has run it. The trial is on lamp-06c1 under a hold, with
a broker on the Mac first and the company's only once the backend says its
store is ready: turn latency with and without, `pai-cloud`'s CPU over an
hour (under 0.5 % added), bytes over 24 h (under 200 KB), no flash write
without a crash, a `kill -SEGV` reported within 60 s, a crash loop held at
12 an hour, delivery after 30 min offline, the stop by voice and by
`reports.set`, and the reset.

## Signed out

With `PAI_SERVICES=on` and a login, `pai-cloud` watches the ping replies
to detect a rejected login. This protects linked services and the owner's
voice print ([services.md](services.md)). The app gets no account field
and the voice continues taking turns.

- **What counts.** Only the ping's answer that refuses the login. A timeout, a
  failed connection, a failing backend, any other refusal, a redirect or a reply
  that isn't JSON says nothing about the login: it neither counts nor starts the
  count again.
- **How many.** 12 in a row (`REJECTED_IN_A_ROW`), so about 2 min 45 s from the
  first at one ping every 15 s. A login check that fails for a minute or two must
  not trigger a wipe.
- **What it does.** `pai-cloud` publishes `account/state` (`signed_out`, `for_s`)
  when it changes and every 5 s. The voice removes the owner's kept voice
  print on sign-out. The ping continues every 15 s.
- **Setup stays intact.** `pai-cloud` asks `pai-services` to wipe
  every token once a spell, again every 30 s while that fails ("A person's
  linked services" below). The lamp's one record of the spell is
  `signed-out.json` in its state folder: a short fingerprint of the login (never
  the login) and the spell's start, so a restart goes on with the same spell.
- **It ends** when a ping is accepted, or at a start with a different login: a
  new login reaches `pai-cloud` by restarting it, as setup does, since its
  credentials are handed in at start. The ping's next answer decides after that.

## What the backend reads

What the backend takes from a lamp's messages on `fd_channel`, and when
(#1396). Field names and meanings only. Each later change to this contract
updates this section in the same pull request.

- **The `info` message:** the one said unasked on each connection, and the
  reply to `cmd: info`. The backend keeps facts about the device from it:
  - `id`: the device it is about. A message without it is passed over.
  - `device` stays `"lamp"`: the backend sorts a lamp's messages by it, so
    another value would change how the lamp is handled.
  - `mac`, the lamp's `lamp-XXXX` name: kept on the device's record. An
    `info` without it is passed over.
  - `version`: kept as the installed build.
  - `timezone`: kept as the device's zone, when it is a zone name the
    backend knows.
  - `local_ip`: kept as the lamp's last known address on its network.
  - `generation`, `"lamp-v2"` (#1731): kept on the device's record as
    `os_generation`, which the app reads to tell a Lamp 2 from a V1 lamp.
  - `type` says which message it is; `time`, `wakeword_enabled` and
    `voice_input_mode` are not kept.

  A field left out, or empty, never clears a stored value: a message
  without `generation` keeps the `os_generation` there.
- **The reply to a `data` kind** (`system.info`, `volume.get`, …) is
  passed back to whoever asked, the app, and is not stored. So a field that
  rides every reply, as `generation` does, is kept only from `info`, and a
  fact said only in a `data` reply reaches the app's page but never the
  device's record.
- **A health or crash report** (#1683), on `<fd_channel>/report` only; the
  same message on `fd_channel` itself is not a report. The backend reads:
  - `type` must be `"report"`, and `device` exactly `"lamp"`: anything else
    on `/report` is dropped.
  - `id` must be the device in the topic; a report without it, or for
    another device, is dropped.
  - `kind`: `health` and `crash` are kept; `stopped` deletes every kept
    report of that device and is not kept itself.
  - `seq` (a number, 0 or more) and `sent_at` (RFC 3339) are both needed:
    a report already kept with the same `(device, seq, sent_at)` is
    dropped as a duplicate.
  - `schema` and `generation` are kept with the report.
  - The whole report is kept as it came, at most 4 KiB; a larger one, or
    one that isn't JSON, is dropped. The other fields of "What is sent",
    above, are kept in it and not read one by one.

  A report is kept for 90 days from its arrival and is never passed to the
  app as a reply. Nothing is sent back to the lamp, so a report handed over
  while the backend restarts can be lost after the broker has taken it;
  that is why `stopped` is sent once more on the next connection.

## Changed after setup (#1959)

The person changes a name, the lamp's time zone or its Wi-Fi from the app,
without a reset. Off unless `PAI_SETTINGS_CHANGE=on`, with `PAI_CLOUD=on`;
the Wi-Fi needs `PAI_SETTINGS_WIFI=on` too (below).

- **The kinds:** `timezone.set {"timezone"}` (V1's own kind and shapes),
  `person.name.set {"name"}` (the person's name setup asks for; `""` removes
  it), `device.rename {"name"}` (the lamp's name in the app),
  `language.set {"language"}` (the owner's language, #4473: `en`, `vi`,
  `ja`, `zh` or `ko`, exactly), `control.set_agent {"on": bool}` (the owner's local agent switch, [control.md](control.md) "The local agent"; the row in the kinds table above) and `control.set {"on": bool}` (the owner's developer setting: pai-control
  on or off, [control.md](control.md); the helper writes or removes its
  drop-in; on opens the door within moments after `success` (or once an
  update in progress finishes); off closes it before the app is told
  `success`, or is refused while an update installs).
  - **The lamp's name in the app never changes what the lamp answers to.**
    The wake word stays "Lamp"; only `host.device_name` reads it.
  - **A new language restarts the voice, after `success`.** The helper
    writes `/etc/pai/setup/language` and answers, so `host.language`
    reads the new value at once; then it waits for the voice to rest
    between turns (5 s, at most 45 s, as the app's restart waits) and runs
    `systemctl try-restart pai-voice.service`, which reads the file at
    start. The same language again restarts nothing. `system.info`,
    `mic.get` and the link stay answered through the restart: `pai-cloud`
    keeps running and none of them asks the voice. An old lamp lists no
    `language.set` in `can` and answers "not on this lamp: language.set".
    The helper holds lamp-update's lock through the write and the restart,
    and a language, voice or character set while it is held (by the change
    before it, until the voice has restarted, or by an update) waits for it
    up to 8 s (`change::CLOSE_LOCK_MOST`, under the 10 s here) and then
    applies (#5394); still held then, it is refused ("the lamp is still
    applying a change; try again in a moment") and nothing is written.
- **The ack at once, the result after:** the reply is `starting` as soon as
  the request is read, before anything is written. The result goes out as a
  second reply of the same kind, looked for every 50 ms on the loop texts use,
  once root's helper has answered (10 s at most, else `failure`, "the lamp's
  settings did not answer in time").
- **Who writes: root's helper, never `pai-cloud`.** `pai-cloud` stays
  `pai` and `ProtectSystem=strict`, with no new writable path. It sends one
  line (`{"timezone": …}`, `{"person_name": …}`, `{"display_name": …}` or
  `{"language": …}`) to
  `/run/pai-setup-change/change.sock` and reads one back, on a thread of its
  own so the broker's loop never waits. The socket is systemd's
  (`pai-setup-change.socket`: root's, group `pai`, 0660, `Accept=yes`, 4
  connections at most), and each connection starts `pai-setup change` as root
  (`pai-setup-change@.service`). The helper checks every request itself
  (`setup.md`, "Changed after setup"). **The socket's group is the gate:** the
  unit always passes `--enable`, so once installed any `pai` process can
  ask for a change; the switch only decides whether `pai-cloud` asks.
- **Refusals** are the helper's words, never the value asked: `name must be at
  most 64 characters on one line`, `name must be 1 to 64 characters` (a rename
  to nothing), `timezone must be a zone the lamp knows, such as
  Asia/Ho_Chi_Minh`, `language must be one of en, vi, ja, zh, ko`, and
  `the lamp's settings are not running` when the
  socket is not there.
- **Installed:** the helper's two units are in `lamp-update`'s install list
  (`install::PRODUCT`, #2853): the socket enabled, the template never.

### The owner's place (`owner.place`, #4333)

The app gives the lamp its owner's approximate place, so "near me" needs no
asking ([owner-place.md](owner-place.md) has the whole contract). Off unless
`PAI_OWNER_PLACE=on`, beside `PAI_SETTINGS_CHANGE=on` and `PAI_CLOUD=on`;
`can` lists `owner.place` and `owner.place.clear` only then. With it off,
`owner.place.clear` is still taken, unlisted, whenever the helper is there
(`settings::PLACE_CLEAR_KIND`, #4356), so a place kept while it was on
never outlives it. `name` is an area name, the neighbourhood, district or
city the phone's geocoder gives (the app joins sub-locality and locality),
never a street address; digits are not refused ("District 1"). `lat`/`lon`
is where the lamp stands, set by the person at setup (with the lamp) or when
they tap Update now, never the phone's position resent as the owner moves. The app
rounds `lat`/`lon` to 2 decimals before sending, so the exact position never
crosses the relay. `pai-cloud` checks and rounds the place (`pai_msgs::owner_place::fit`: latitude to
0.01°, longitude to a step at least 1 km wide), so what leaves it is never
finer than the grid, and hands `{"owner_place": …}` (or `null` to clear) to
`pai-setup change`, which rounds it again and keeps it beside the person's
name. The journal names the kind and its status only, never the place.

### The Wi-Fi (`wifi.set`)

V1 has no Wi-Fi kind on the broker (a V1 lamp changes Wi-Fi only on its
hotspot's `/wifi` page), so this one is new. Off unless
`PAI_SETTINGS_WIFI=on` **beside** `PAI_SETTINGS_CHANGE=on` and
`PAI_CLOUD=on`; without it, `not on this lamp: wifi.set`.

- **Asked:** `{"cmd":"data","kind":"wifi.set","data":{"ssid":"…","password":"…","request_id":"…"}}`.
  `request_id` is optional, the app's own, 1 to 64 printable characters, and
  said back. An open network has `"password": ""`.
- **Answered:** `starting` at once. Once the new network is proven, the
  link to the broker is dropped and made again at once over it (the old one
  is dead, and the keepalive alone would notice only after 60 to 120 s;
  #2617's P2-1), and on the new link, a kind of its own, **`wifi.joined`**
  `success` with `data: {"ssid", "confirm_within_s": 120, "request_id"}`:
  joined, confirm please. Then, as `wifi.set`, `success` with
  `data: {"ssid", "request_id"}` only once the app's confirmation has kept
  the network, or `failure` with `error` and `data: {"request_id"}`. An app
  that does not know `wifi.joined` never confirms, and the lamp goes back:
  it fails safe.
- **Confirmed by the app (#1959's P1, #2617's P2-2):** on `wifi.joined`, the
  app sends `{"cmd":"data","kind":"wifi.confirm","data":{}}`, which reaches
  the lamp only over the new network. A `request_id` in it must be the
  change's (`wifi.set`'s), else `failure`, `this wifi.confirm's request_id
  is not the Wi-Fi change's`, and nothing is handed on; one with none is
  taken as before (#2617's follow-up 5), and one with a `request_id` is
  taken for a `wifi.set` that had none, which has nothing to differ from
  (#2686's P3 5). **The window is the helper's**, sent
  in its `joined` line (`confirm_within_ms`, 120 s), and **starts when the
  broker acks `wifi.joined`**, not at the join: `pai-cloud` starts its copy
  then and tells the helper (`{"online": true}`), which starts its own, so
  `pai-cloud`'s never ends after the helper's. Its wait for that ack is the
  helper's bound less 1 s (`online_within_ms`, 60 s, so 59 s;
  `WIFI_ONLINE_MARGIN`), so it ends before the helper's, which started
  first (follow-up 2). A `wifi.joined` not yet said when that wait ends (the
  link not back in time) is dropped, never said after the lamp has gone
  back (follow-up 3). Within the window a
  `wifi.confirm` is answered `success` at once, and so is a second one (the
  app resends every 10 s); after it, or with no change waiting, `failure`,
  `no Wi-Fi change waits for a confirmation`. A confirmation is answered
  once: `success` and handed to the helper, or `failure` and not. Without
  one, the lamp goes back to its old network, the link is made again over
  it, and `wifi.set` `failure` follows, `the app did not confirm the new
  Wi-Fi within 120 s; the lamp is back on its old Wi-Fi`. The errors are
  setup's page's words (`a Wi-Fi
  password has 8 to 63 characters`, `the Wi-Fi name is longer than 32
  bytes`, …) or what the change came to: `wrong WiFi password: the router
  rejected the key; the lamp is back on its old Wi-Fi`, `connected to the new
  WiFi, but the lamp's server could not be reached; the lamp is back on its
  old Wi-Fi`, or `…; the old Wi-Fi did not come back after 3 tries, and the
  lamp keeps trying it`. Also `a Wi-Fi change is already under way` (one at a
  time) and `the lamp is not on its broker`.
- **The result may come only after the lamp is back online:** the lamp's link
  to the app is over the very network that changes. The helper is waited on
  10 min for each line over a local socket the network change does not touch, and results
  are handed to the broker only while connected, at QoS 1 on `fd_channel`
  (as every reply, `keys.*`'s too), and kept until its PubAck. One handed and
  lost with the old connection goes again, first, on the next one, with the
  same `request_id`. A change that never joined (a wrong password, a network
  out of range) leaves the old link alive, and its failure goes out on it
  (Mobile on lamp-0c89, #1959: the result lost there was the app's); if the
  broker does not ack it within 5 s (`WIFI_RESULT_ACK_WAIT`), the link is
  made again and the failure goes on the new one, rather than waiting up to
  2 min for the keepalive on a link the radio's switch killed (follow-up 3). Kept in
  `pai-cloud`'s memory only: a `pai-cloud` restarted mid-change loses its
  result (the change itself finishes in root's helper either way).
- **The journal (#1959):** one line per step of each change's result: `a
  change's result, KIND STATUS, request_id ID: handed to the client at QoS
  1`, `…: sent as packet N`, `…: acked by the broker, packet N`, or `…: no
  ack before the connection ended (packet N), said again on the next`. The
  kind, the status and the app's id only, never the data or the error.
- **Confirmed and the way back:** root's Wi-Fi helper (`setup.md`, "The
  Wi-Fi changed after setup") takes the new network only once it is joined
  with an address and a TCP connection to the broker `pai-cloud` is on (sent
  in its line) is made, within 60 s, and the app's `wifi.confirm` within
  120 s of the broker's ack of `wifi.joined`; else the old network comes back, `wpa_cli reconfigure` first and up
  to 3 tries of the radio, and never the hotspot. The lamp says what happened aloud, never
  the network's name or password. **The socket's group is the gate**
  (`pai-setup-wifi.socket`, group `pai`, 0660; the unit always passes
  `--enable`): once installed, any `pai` process can ask for a Wi-Fi
  change, and only one whose broker the new network reaches is kept.
- **The password** goes from the app's message into the helper's line and
  the lamp's network file, and nowhere else: never a reply, an error or a
  journal line (`pai-cloud` journals no payload). **The backend passes the
  password through to the lamp and never stores or logs it** (the backend's
  side, to be confirmed by them).

### A person's own keys (`keys.*`, #2094)

On in the product (#8367): off unless `PAI_OWN_KEYS=on` beside `PAI_SETTINGS_CHANGE=on` and
`PAI_CLOUD=on`. `pai-cloud` hands one line (`{"set", "key"?, "base_url"?, "voice_id"?}`,
`{"remove"}` or `{"which": true}`) to root's keys helper on
`/run/pai-setup-keys/keys.sock`, on a thread of its own, waiting 15 s at
most (the helper's one check is 5 s). The helper answers only a peer in
`pai-cloud.service` at `/pai.slice/pai-parts.slice/`, by its cgroup, since every part runs as `pai`. The
key goes from the app's message into the helper's line and the key's file,
and nowhere else: never a reply, an error or a journal line. **The backend
passes the key through to the lamp and never stores or logs it** (the
backend's side, to be confirmed by them). The rest is in
[own-keys.md](own-keys.md).

## Setup done, told to the app (#5812, `onboarding.done`)

Once per lamp setup, the app is told the walk ended, so it opens Skills. On with `PAI_CLOUD=on` and a
state folder (`STATE_DIRECTORY`); on in the product unit, the lead's call on
9 Nov (the design on #1711).

- **What.** One unasked `data` reply on `fd_channel`, in V1's envelope, as
  `harness.sign_in.state` is pushed:
  `{"type":"data","kind":"onboarding.done","status":"success","data":{"at":<unix ms>},"device":"lamp",...}`.
  `data` holds `at` only, the app's dedupe key. With the voice's
  `PAI_ONBOARDING_WALK_V2` on (#8871), and only then, `data` also holds
  `steps`, each walk step that ended to its outcome (`done`, `later`,
  `skipped` or `not_available`): `{"at": …, "steps": {"where_you_sit":
  "done", "touch": "later", "make_skill": "done", …}}`. No names and no
  words: the app shows generic rows, and the skill made from its skills
  list. A non-face step that exhausts its bounded attempts is `later` with that
  switch; it is not automatically offered indefinitely. Required face stays
  incomplete until its durable receipt and whole success playback
  (`onboarding_done::data_with_steps`).
- **When.** `at` is the voice's own date for the walk's done line, set
  once that closing line ("All done, <Name>! …") has finished playing, or
  at its cut (#6353: the app no longer moves on while the lamp still
  speaks), `onboarding/pending`'s `done_at_unix_ms` ([onboarding.md](onboarding.md)):
  kept through `redo_setup`, so a redo never sends it again, and wiped by a
  factory reset, so a new owner gets it. A lamp set up before it was dated
  has none and never sends it. pai-cloud reads the heartbeat's latest value
  at most once a second on its tick (`crate::onboarding_done`).
- **Offline.** Sent only while connected and kept until the broker's ack,
  as a change's result is: lost with the connection, it is sent again on
  the next. Once acked, `at` is written to `$STATE_DIRECTORY/onboarding-done`,
  so a restart doesn't send it again; a new `at` (a new setup) is sent.
  The journal says `onboarding.done: handed to the client, at <at>` and
  `onboarding.done: acked by the broker, at <at> kept`.
- **Missed.** An app that wasn't listening reads `system.info`'s
  `onboarding_done_at` when its page opens. It is said whenever the voice's
  heartbeat carries the date, with the switch or without it.
- **Will it come.** `system.info`'s `onboarding_done_supported: true` says
  the switch is on, so the app waits for the event only on such a lamp; an
  older lamp, or one with the switch off, says no field.

The app opens Skills once per `(device id, at)` on `kind == "onboarding.done"`,
and on its page's open if `system.info.onboarding_done_at` is an `at` it
hasn't seen; it ignores the event when there's no `at`.

Tests: `online::tests::the_walks_end_is_told_once_and_kept_after_the_ack`,
`the_walks_end_lost_before_its_ack_is_told_again_on_the_next_connection`,
`without_a_date_or_the_switch_the_walks_end_is_not_told`,
`onboarding_done::tests`, `answer::tests::the_kinds_this_lamp_has_are_answered_by_its_parts`,
and `app_contract.rs`'s `system.info` row.

## Each setup step, told to the app (#5979, `onboarding.step`)

As each step of the setup walk ends, the app is told, once. Sent with a state folder, as `onboarding.done` is.

- **What.** One unasked `data` reply on `fd_channel` per step, as
  `onboarding.done` is pushed:
  `{"type":"data","kind":"onboarding.step","status":"success","data":{"step":"touch","outcome":"done","at":<unix ms>,"walk_id":<unix ms>},"device":"lamp",...}`.
  `step` is one of `where_you_sit`, `who_you_are`, `touch`, `how_you_sound`;
  `outcome` is the walk's own: `done`, `skipped`, `failed` (touch with no
  touch felt, how you sound after its near-call misses) or `not_available`
  (no touch pads). `at` is the step's end. No names, no words: `data` holds
  these four keys only.
- **When.** From `onboarding/pending`'s `walk_id` and `steps_ended`
  ([onboarding.md](onboarding.md)), read at most once a second on the tick,
  only while connected, on the same look as `onboarding.done` and sent
  before it, so a heartbeat with the last step ended and the walk's end dated
  sends the step first, then `onboarding.done` (neither waits on the other's
  ack; `crate::onboarding_step`). Each step's end, `(step, at)`, once per
  `walk_id`: what was tried is written to `$STATE_DIRECTORY/onboarding-step`
  (`{"walk_id", "steps": [{"step", "at"}]}`), so a restart doesn't send it
  again. A new `walk_id`, a redo of the whole walk, starts it over. A redo of
  one step keeps the `walk_id`; the step's new end is a new `at`, sent
  again, and the app replaces that step's mark with it (Mobile on #5979).
- **Best effort** (the lead's rule on #5979). Tried once: one the client
  doesn't take is not tried again, and nothing waits for the broker's ack.
  An end first looked at more than 2 minutes after it (ended while offline)
  is let go. It never holds `onboarding.done`, which keeps its own
  kept-until-acked rule; the app never waits on a step event. The journal
  says `onboarding.step: <step> handed to the client, walk <walk_id>`, or
  `not handed to the client, not tried again`.
- **The step asked, in walk v1 too** (Mobile, 9 Dec: the app moved to step
  N on N-1's end, while the lamp had not begun N). With
  `PAI_ONBOARDING_WALK_V2` off, each step in the installed order is told
  once as the lamp **begins saying it**: its own first line (for
  `how_you_sound`, its call prompt) reaching accepted speaker playback, never
  when queued, never on the step before's end:
  `{"step":"who_you_are","outcome":"asked","at":<unix ms the line began playing>,"walk_id":<unix ms>}`.
  The same shape and value as walk v2's (below), so the app reads one
  contract: `outcome` `asked` is a step begun, any other `outcome` its end.
  No `onboarding_walk_*` fields and no `tries` in v1. A redo of one step
  tells it `asked` again with a new `at` (same `walk_id`) as its first line
  plays again; a redo of the whole walk has a new `walk_id`, and its first
  step's `asked` is the app's sign the walk restarted. `face.capture.start`
  comes only after `who_you_are`'s `asked`: the face phase begins after the
  name and its yes, inside the step.
  A full v1 walk, in order: `where_you_sit` asked, `where_you_sit` done,
  `who_you_are` asked, `face.capture.start`, `ready`/`ended` per photo,
  `face.capture.done`, `who_you_are` done, `touch` asked, `touch` done,
  `how_you_sound` asked, `how_you_sound` done, `onboarding.done`.
- **Where the walk is now** (`onboarding.get`, `{}`, on `fa_channel`, listed
  in `can` with this switch): for an app that opens or reconnects mid-walk.
  The latest step event as `onboarding.step`'s `data` (the step asked now,
  else the last step ended) and every end this walk as `ended`:
  `{"walk_id":<ms>,"step":"who_you_are","outcome":"asked","at":<ms>,"ended":[{"step":"where_you_sit","outcome":"done","at":<ms>}]}`.
  Before any step is asked, `{"walk_id":<ms>,"ended":[]}`; with no walk on
  the voice's heartbeat, "no setup walk is known now".
- **The step asked** (#8871, with the voice's
  `PAI_ONBOARDING_WALK_V2` on). The owner publishes `asking` only when the
  current ask first reaches accepted speaker playback, never when queued or
  merely bound. Cloud forwards it on the existing heartbeat look (at most
  once a second), best effort. `at` is the owner's playback-observation Unix
  timestamp. The initial 1.5-second mailbox/save settling bound is not an app
  readiness signal. An ask and an end at the same timestamp remain separate
  records. Every v2 `onboarding.step`, asked or ended, also carries
  `onboarding_walk_version: 2` and `onboarding_walk_steps` in the six-ID order.
  An empty/off walk adds neither field; legacy serialization is unchanged.
  A terminal step suppresses its cached ask, including on the first look or
  after reconnect, so a delayed heartbeat cannot reopen a closed app page.
  `system.info` uses the same switch-gated contract. `how_you_sound` keeps
  `tries_ok` 0 or 1 and `tries_need` 1; only the first accepted strict product
  call qualifies. Three completed misses or a three-minute opportunity end
  incomplete; unsaid prompts retry and never count as accepted calls.
  This changes no product call/window decision and proves no acoustic or
  phone-render latency.
- **Will it come.** `system.info`'s `onboarding_step_supported: true` beside
  `onboarding_done_supported`, with the switch on.

Tests: `online::tests::each_walk_step_is_told_once_beside_the_walks_end`,
`without_the_switch_no_walk_step_is_told`, `onboarding_step::tests`,
`answer::tests::the_kinds_this_lamp_has_are_answered_by_its_parts`, and
`app_contract.rs`'s `system.info` row.

## The walk led from the app (`PAI_ONBOARDING_APP_LEADS`)

The phone leads the setup walk step by step and the lamp only runs the step
it is told, then waits (the owner, 9 Dec). Behind `PAI_ONBOARDING_APP_LEADS=on`
exactly, in pai-cloud's unit (the kinds below, listed in `can`) and in the
voice's (the walk itself); off, nothing changes. Walk v1 only. The app's
asks go to the voice on its own socket beside the say service's
(`/run/pai-say/face.sock`, `face_capture::ask_voice`, taken from
pai-cloud's process alone), as `{"walk": {"start"|"go"|"finish": <data>}}`,
and the voice answers from the walk's own state, from the voice's start
on (read from the walk's file before its runner first ticks: it waits while
the privacy slide is closed).

**The order** stays four steps, these ids exactly: `where_you_sit`,
`who_you_are`, `touch`, `how_you_sound`. With `PAI_FACE_ANGLES` on (walk
v1) the four-angle photos are taken **inside `where_you_sit`**, once the
lamp sees the person sat facing it: `face.capture.start`, `ready`,
`ended` and `done` come between `where_you_sit`'s `started` and its `done`,
and `go where_you_sit` runs the sitting and the photos again. There is no
`face_photos` step id, and no face question anywhere: `who_you_are` is the
name only (asked, read back, one yes). The photos wait in the eyes' memory,
under no name, for that yes: `face.capture.done` then says `"saved":
false, "pending": true`, and once the name is confirmed the photos are kept
under it (replacing any face kept before for that name or face) and the app
is told **`face.capture.saved`** `{"walk_id", "saved": true}`; if
`who_you_are` ends with no name (skipped, failed, later, a redo, or more
than the eyes' 10 minutes), they are let go and it is `{"walk_id",
"saved": false}`. Nothing unnamed is kept. A walk keeps the order it began
with (in its own file): a restart never adds or removes a step.

- **`onboarding.start`** `{}` or `{"over": true}`: the app takes the lead.
  A walk under way keeps its id; one not begun is given a new one; a walk
  over, or `over: true`, is redone whole under a new id. The lamp says
  nothing until a `go`. Answer: `{"walk_id": <ms>, "order":
  ["where_you_sit", "who_you_are", "touch", "how_you_sound"]}`.
- **`onboarding.go`** `{"walk_id", "step"}`: the lamp runs exactly that step
  (its lines, its listening, the face phase inside `who_you_are`), then
  stops and waits. The same step after its end is a redo of it. Answer
  `{"taken": true, "walk_id", "step"}`, or, taken not, why:
  `{"taken": false, "busy": true, "step": <the step running>}`,
  `{"taken": false, "walk_id": <the current walk>}` for another walk's id,
  `{"taken": false, "order": [...]}` for a step not in the order.
- **`onboarding.finish`** `{"walk_id"}`: the steps not ended are left for
  later (`later`, offered again after the walk), the lamp says its closing
  line, and `onboarding.done` follows as today. Answer `{"taken": true,
  "walk_id"}`. While the app leads, the closing is said only on `finish`.
- **`onboarding.get`** `{}`: as above, with `order` and `controlled_by`
  (`app` or `lamp`) while the switch is on.
- **Pushes** (`fd_channel`): `onboarding.step` `{"walk_id","step",
  "outcome":"asked","state":"started","at"}` as the lamp begins the step's
  first line, and `{"walk_id","step","outcome":"done"|"skipped"|...,
  "state":"done","at"}` at its end; `face.capture.*` between
  `who_you_are`'s two; and **`onboarding.asked`** `{"walk_id", "redo":
  "all" | <step>, "at"}` when the person asks the lamp by voice to redo
  setup or a step, during a walk or after setup is done (then under the
  last walk's id): the lamp redoes nothing and says its own fixed line,
  in the owner's language, "To set me up again, open the app and choose
  Onboarding, then Re-onboarding." (vi "Để cài đặt lại, bạn mở ứng dụng,
  vào Onboarding rồi chọn Re-onboarding nhé."), and the app opens that
  screen. **Re-onboarding starts from the app** (the owner, 9 Dec): its
  Onboarding → Re-onboarding sends `onboarding.start {"over": true}` and
  drives the walk with `go`. A voice redo never falls back to a lamp-led
  redo; the 30 s fallback is only for the first walk after setup's Wi-Fi
  join and for the next step mid-walk.
- **Never stranded.** The app leads only while it is there: a walk not yet
  begun waits 30 s (`app_leads::WAIT_US`) for `start`, then the lamp leads
  itself; while the app leads, no `go` within 30 s of quiet after the
  lamp's last line of the step (or after `start`'s answer), at most 90 s
  in all (`app_leads::MOST_WAIT_US`), and the lamp goes on by itself to the
  next step (`controlled_by` `lamp`), its closing too once every step
  ended. An `onboarding.asked` left unanswered is never done by the lamp:
  its own lead goes on to the next step. A later `start` or `go` takes the lead
  back from the next step's start; the step running goes on.

A full walk led from the app:

```
app                               lamp
onboarding.start {}          ->   {"walk_id":W,"order":[...]}       (silent)
onboarding.go {W,where_you_sit} -> {"taken":true}
                             <-   onboarding.step where_you_sit started
                             <-   onboarding.step where_you_sit done
                                  (waits)
onboarding.go {W,who_you_are} ->  {"taken":true}
                             <-   onboarding.step who_you_are started
                             <-   face.capture.start / ready / ended ... / done
                             <-   onboarding.step who_you_are done
onboarding.go {W,touch}      ->   ... started, done
onboarding.go {W,how_you_sound} -> ... started, done
onboarding.finish {W}        ->   {"taken":true}
                             <-   onboarding.done {"at"}             (closing said)
```

## Face photos chosen in the app (`PAI_FACE_ANGLES`)

At setup the voice takes the owner's face from four angles, front, left,
right and down, and the owner keeps or retakes each photo in the app
([onboarding.md](onboarding.md#face-photos-from-four-angles-pai_face_angles),
[eyes.md](eyes.md#four-angles-at-setup-pai_face_angles)). Off unless
`PAI_FACE_ANGLES=on` in pai-cloud's unit, with the eyes' socket
(`PAI_EYES_WHO_SOCKET`) and a state folder; in no product unit yet
(`crate::face_capture`).

**The picture goes only from the lamp to the phone, over the local
network, never through the cloud.** MQTT carries control messages alone:
no MQTT message, push or answer, ever holds a picture. The phone fetches
the photo from the lamp itself over HTTPS.

- **The pushes,** unasked `data` replies on `fd_channel` in the
  `onboarding.step` envelope, read from the voice's `onboarding/pending`
  heartbeat (`face_capture`, [msgs.md](msgs.md)) on the tick, best effort,
  tried once, only while connected:
  - `face.capture.start` once a walk's face phase begins: `{"walk_id",
    "started_at", "angles_total": 4, "local": {"probe_url":
    "https://<Wi-Fi IPv4>:8443/face/probe", "token", "cert_sha256"}}`.
    `started_at` is the phase's start in the lamp's Unix ms. A redo of
    "who you are" (one step, the same `walk_id`) begins a new phase with a
    new `started_at`: it is told again from its `start`, with a new probe
    token, and the app drops what it showed of the phase before. A redo of
    the whole walk has a new `walk_id`.
  - `face.capture.ready` for each capture awaiting the owner's choice:
    `{"walk_id", "capture_id", "angle", "attempt", "angles_total",
    "angle_index", "decide_in_ms", "decide_by", "local": {"url":
    "https://<Wi-Fi IPv4>:8443/face/<capture_id>.jpg", "token",
    "cert_sha256"}}`. `decide_in_ms` is the time left as it is pushed;
    `decide_by` the lamp's Unix ms for the same end, for logs. **For
    Mobile:** `ready` is pushed as the lamp begins "Look at the photo in the
    app…", so its decide time is first an estimate, 4 s for the line plus
    10 s; once the line has played the lamp sets it to 10 s after the line's
    real end, and `face.capture.get` then answers the corrected
    `decide_in_ms`. The app may refresh its bar with a `get` after the
    push. `local` is
    left out when the listener could not open (no Wi-Fi address, no
    certificate, the port taken): the app then can't show the photo, and
    the lamp's 10 s default keeps it.
  - `face.capture.ended`: `{"walk_id", "capture_id", "angle", "outcome"}`,
    `outcome` one of `kept`, `kept_no_answer`, `kept_no_app`, `retake` or
    `not_seen`.
  - `face.capture.done`: `{"walk_id", "angles": {"front": "kept", "left":
    "kept", "right": "kept_no_answer", "down": "not_seen"}, "saved": true}`
    (at setup, `"saved": false, "pending": true` until the name, then
    `face.capture.saved` `{"walk_id", "saved"}`),
    once the phase is over and the eyes have answered. `saved` is whether
    the face was kept: false when the front was not seen (`angles` then
    holds only `"front": "not_seen"`), when the eyes refused the captures,
    or when the phase ran out of time (6 minutes; `angles` then holds only
    the angles that ended). With `saved` false the walk asks for the face
    again later, as after a refused save. Absent from an older lamp.
  - **No face phase at all.** The phase begins only when the walk's first
    face save is called, after a clear yes to the name said back. When no
    save comes (the yes never heard, the step skipped or failed), no
    `face.capture.*` is pushed for that walk: the app learns the step's end
    from `onboarding.step` `who_you_are` alone, with no `face.capture.start`
    before it.
- **The kinds** on `fa_channel`, listed in `system.info`'s `can` only with
  the switch:
  - `face.capture.get`, `{}` or `{"capture_id"}`: the awaiting capture's
    `ready` fields, `local` among them, never the picture. `{}` is the
    catch-up the app asks as the walk's screen opens and after each
    reconnect. With none awaiting while a face phase is known, what the app
    missed, told apart by its keys: mid-phase, the `start` fields (with the
    probe's `local` while the listener is open, so a late app can still
    probe and answer `reach`) and `"ended": [<each ended push's data>]`,
    with no `capture_id`; once over, the `done` fields (`angles`, `saved`).
    With no phase at all, "no photo is offered now"; for a capture no
    longer awaiting (another, ended, or past its time), "this photo is no
    longer offered".
  - `face.capture.choose`, `{"capture_id", "choice": "keep" | "retake"}`:
    `{"taken": true}`, once the voice took it (handed over on its own
    socket, below); at or after `decide_by`, or once the lamp has
    moved on from that capture, "too late: the lamp already moved on".
  - `face.capture.reach`, `{"walk_id", "reachable": true}` or `{"walk_id",
    "reachable": false, "why": "no_permission" | "not_same_network" |
    "other"}`: whether the app can see the photos, `{"taken": true}`,
    handed to the voice; for a walk whose face phase is not under way, "no
    face photos are being taken now". It may come again at any time.
- **To the voice, from pai-cloud alone.** The choice and the reach are
  handed to the voice as one JSON line, `{"choose": {"capture_id",
  "choice"}}` or `{"reach": {"walk_id", "reachable"}}`, on its socket beside
  the say service's (`/run/pai-say/face.sock`,
  `face_capture::tell_voice`), answered `{"ok": true}`. The voice takes it
  only from a peer in `pai-cloud.service`, by its cgroup, as it takes the
  app's `mic.set`; no bus topic carries it, so no other part can keep or
  retake a photo. A voice that doesn't take it is "the lamp could not be
  told just now".
- **The local listener** (`face_capture::TlsDoor`): HTTPS on port 8443
  (`face_capture::PORT`), bound to the lamp's Wi-Fi address alone (the
  default route's `wl…` interface, a private address: never `0.0.0.0` and
  never the setup hotspot, which has no default route), open from the face
  phase's start until `face.capture.done` or the phase gone from the
  heartbeat, then closed. One connection at a time, 3 s to say its request,
  a head of at most 4 KB.
  - `GET /face/<capture_id>.jpg` with `Authorization: Bearer <token>`: 200
    `image/jpeg`, the head crop of at most 320 by 320, about 40 KB
    (quality 80), made by the eyes; 401 for a missing or wrong token; 404
    when that capture is not the one awaiting its choice or its decide time
    is over.
  - `GET /face/probe` with the phase's token: 204, no body; 401 otherwise.
  - Every other path and method: 404. Nothing is ever listed.
  - Each capture has its own token (32 hex, random), good only for it and
    only until its decide time; the probe's is the phase's. Tokens are
    compared in constant time (`same_token`).
  - The certificate is self-signed, P-256, made once and kept in
    pai-cloud's own state folder, `face-photos/` (0700, the key 0600), as
    pai-control keeps its own; the app pins it by `cert_sha256`, the
    SHA-256 of its DER. A factory reset wipes it with the folder.
  - The preview is asked of the eyes over their socket, which answers only
    pai-cloud, once per capture, and held in memory only: let go when its
    capture ends, its time is over, or the phase ends.
  - The product has no firewall rules in `deploy/` (no nftables or
    iptables unit), so nothing is added for the port.
- **For the app.** On iOS the app needs the Local Network permission to
  reach the lamp. A phone on another network can't fetch the photo: the
  app says "connect to the lamp's Wi-Fi to see the photo", answers `reach`
  false, and the lamp goes on without the app step.
- **The name confirmed on the phone** (with the voice's
  `PAI_ONBOARDING_APP_LEADS` on too, walk v1). As "who you are" says the
  heard name back, and only when this walk's `face.capture.reach` was true,
  pai-cloud pushes **`onboarding.name`** `{"state": "ready", "url":
  "https://<Wi-Fi IPv4>:8443/name/<offer_id>", "token", "at"}` (the
  listener opens for it if no face phase holds it). `GET /name/<offer_id>`
  with that token answers 200 `{"name"}`; `POST` the same with
  `{"answer": "correct" | "wrong"}` or `{"answer": "typed", "name"}` (1–64
  characters, trimmed) answers 200 `{"state"}`; 401 wrong token, 404 id
  never offered, 409 settled, voided or already answered, 400 bad body. The
  first of the app's answer, a spoken yes or no, or 10 s with neither (the
  name kept) wins, pushed as `onboarding.name` `{"state": "confirmed" |
  "asking_again", "by": "app" | "voice" | "timeout", "at"}`. No MQTT
  message carries the name; unreachable or unknown, the step is voice-only.

Tests: `face_capture::tests` (the pushes field for field and no picture in
any, the catch-up `get`, `choose` before and after `decide_by`, `reach`,
the listener's 200/401/404 by token and time, the probe's 204 and 401, the
listener closed at done and with the phase gone, the certificate),
`answer::tests::the_kinds_this_lamp_has_are_answered_by_its_parts`.

## An update, told to the app (#6284, `update.started`, `update.ended`)

So the app can show "Updating" while a lamp updates (the product's call on
#6284: "MQTT when the update starts and when it ends"), pai-cloud pushes two
unasked events, as `onboarding.step` is pushed. On with `PAI_CLOUD=on` and a state
folder; on in the product's unit, after a run on lamp-e82d on 11 Nov. Otherwise
nothing changes. Not gated on the reports' yes: the update alerts
("Software update alerts") are the backend's, these are the app's own
screen (`crate::update_events`).

- **What.** One unasked `data` reply on `fd_channel` each, V1's envelope:
  `{"type":"data","kind":"update.started","status":"success","data":{"round":<unix ms>,"from":"812+4a39f04","to":"813+4a39f04","at":<unix ms>},"device":"lamp",...}`
  and
  `{"type":"data","kind":"update.ended","status":"success","data":{"round":<unix ms>,"outcome":"switched","build":"813+4a39f04","at":<unix ms>},"device":"lamp",...}`.
  `round` is the round's own start (`update/status`'s
  `round.started_at_unix_ms`), the same in both, the app's key. `from` is the
  build running when the round was seen to fetch, `to` the build it installs
  (`round.target`, `null` if not said), `build` the build running at its end
  (`null` if lamp-update says none). Builds are typed as the update alerts
  type them: digits, hex digits and `+`, the commit cut to 7, else the
  sequence alone. `outcome` is the round's outcome by its name as
  `update/status` says it, one of `switched`, `held`, `self-switched`,
  `self-confirmed`, `self-put-back`, `refused`, `rolled-back`, `failed`,
  `not-quiet`, `unreachable`, `would`, `up-to-date`, `nothing-published`,
  else `other`. `at` is when the start was first seen, and the end's own
  time. Nothing personal: `data` holds these four keys only.
- **When.** `update/status` (fresh, not stale) is read at most once a second
  on the tick, connected or not. `update.started` as soon as a round brings a
  newer build (`UpdateStatus::brings_a_build`: its `target` newer than the running build, read a few
  seconds into `checking`, or `fetching` on); a round that only checks
  and finds the lamp current sends nothing. `update.ended` when that round's
  end is said (`last` with its `started_at_unix_ms`, or, read back from
  lamp-update's records after it restarted itself, an end after the round
  began), only for a round whose `update.started` is owed or sent, and always
  after it. A round whose end was never seen (lamp-update stopped
  mid-round) ends as `other` once a later round is said, so the app is not
  left "Updating".
- **Offline, restarts.** Each is sent only while connected and kept until
  the broker's ack, as `onboarding.done` is: one the connection took before
  its ack is sent again on the next connection. What is owed and what was
  acked is kept in `$STATE_DIRECTORY/update-events`
  (`{"newest", "rounds": [{"round", "from", "to", "at", "started_acked",
  "end", "ended_acked"}]}`, at most 4 rounds owed), so a restart (a round
  that switches pai-cloud restarts it mid-round) neither repeats one acked
  nor loses the end. The journal says `update.started: handed to the
  client, round <round>` and `update.started: acked by the broker, round
  <round> kept`, the same for `update.ended`.
- **Will it come.** `system.info`'s `update_events_supported: true`, with
  the switch on. No field otherwise: the app doesn't wait.

Tests: `online::tests::without_the_switch_no_update_event_is_told`,
`an_up_to_date_round_tells_the_app_nothing`,
`an_updates_start_is_told_once_and_its_end_after_a_restart`,
`an_updates_end_lost_before_its_ack_is_told_again`, `update_events::tests`,
`update_alerts::tests::an_outcomes_name_is_one_this_build_knows`,
`answer::tests::the_kinds_this_lamp_has_are_answered_by_its_parts`, and
`app_contract.rs`'s `system.info` row.

## The app's onboarding pages, done on the lamp (#6076, `onboarding.page`)

After the walk, the app's pages (Try first skill, Add a skill, Create your
skill, and the last "skill master" screen) each get one line from the lamp,
tied to the app (#6353); the person taps Next. Sent with a state folder, as `onboarding.done` is; `system.info`
says `onboarding_page_supported: true` then, and `onboarding_page_version:
2` (#6366) for this contract.

- **The app tells the page.** `onboarding.page` `{"page": "try" | "add" |
  "create" | "done" | null, "added"?: [id], "walk_id"?}`, answered `{}`;
  `null` closes it; any other page is refused. One page open at a time. A
  page not done within 10 minutes is let go (an app killed before it sent
  `null`), and nothing is read from the bus while no page is open.
- **try.** Done by the first Try line run after the page opened: the light
  turned on or to another colour (`light/state`; `how: "turn_blue"` for
  blue, else `"light"`), or a `dance` run done (`skills/events`, a run not
  made doesn't count; `how: "dance"`). A light already blue as the page
  opened isn't seen to turn blue; the dance still counts. The line names
  the colour set: "Blue it is! That's your first skill. Tap Next in the
  app." (a fixed map of the ten light colours, `warm` said "Warm white");
  a dance or a colour not in it: "That's your first skill. Tap Next in the
  app." A turn said to the lamp (`voice/turn`, answered; never its words)
  that changes no light within 8 s gets, once per Try page: "Want to try a
  skill? Say turn blue."
- **add.** One message per tap, `{"page": "add", "added": ["<id>"]}`. The
  lamp says the skill by its own name from its installed skills (the
  `title` `skills.list` gives, never the app's words): the page's first
  "<Name> is on! Add more skills if you like, or tap Next to make your
  own.", each later one "<Name> is on too." An id not installed gets
  nothing (the app sends it again once the install lands); the lamp
  installs nothing. Next on Add sends nothing. An app that reads no
  `onboarding_page_version` (#6076's) sends its picks as it leaves Add;
  an `added` of no ids (`[]`) or several still ends the page: done with
  the first installed id's line, or at once with no line if none is
  installed. One id reads as a tap; no `added` opens the page.
- **create.** Nothing here: pai-voice says the made skill's own line as
  it puts it on ("I made <Name>, and it's on.", `made_skill::on_line`).
- **done.** `{"page": "done"}`: "You're a skill master now!", once (the walk's own closing already taught "Hey Lamp" and then the question).
- **The line.** Every line is in `crate::onboarding_page`, one constant
  each. Handed to the voice's say socket (`PAI_SAY_SOCKET`, else
  `/run/pai-say/say.sock`), skill `onboarding-app`, let go after 30 s:
  as written (`exact`, no chat) for an English owner; as a note said in the
  person's language otherwise, these lines having no translation. Only
  once nobody is talking and no other line is playing (the say service's
  gates), never waited for here.
- **The push.** One unasked `data` reply on `fd_channel`, kind
  `onboarding.page_done`, data `{"page", "how"?, "walk_id"?}`, once per page
  opened, as its first line is handed out (a nudge pushes nothing), on the
  tick while connected, best effort as `onboarding.step` is. The journal
  says `onboarding.page_done: handed to the client` or `not handed to the
  client, not tried again`.

Tests: `onboarding_page::tests`,
`answer::tests::the_kinds_this_lamp_has_are_answered_by_its_parts`.

## The privacy light from the app (#8696, `led.privacy.get`, `led.privacy.set`)

The owner's Privacy page shows, under the privacy switch, **Privacy light**:
Red / Dimmer / Off, with "The microphone and camera stay off whichever you
pick" (Mobile's words). It is shown only when `can` lists `led.privacy.set`.

- **The contract:** `led.privacy.get` (no data) and `led.privacy.set
  {"look": "red" | "dim" | "off"}`; both reply `{"look": NAME}`, what the
  lamp then keeps. If the helper says done but names no look, a set
  answers the request's own look and a get answers the error "the lamp's
  settings named no privacy light look", so the app never shows red while
  the ring shows the person's pick (the first builder's P3 on #8733). Red is today's breath and the default; dim is the same
  breath at red 1–4; off is dark ([ring-choreography.md](ring-choreography.md#the-persons-look-8696)).
- **Who may set it:** only the owner's app, through `pai-cloud`. Unlike
  `led.resting.*`, it never goes on the bus (any `pai` part may publish
  there, the agent's actions among them): both kinds are one line each to
  root's change helper, `{"privacy_light": NAME}` and `{"privacy_light_get":
  true}`, which takes them only from `pai-cloud`'s own process by its peer
  credentials ([setup.md](setup.md), "Changed after setup"). There is no
  pai-control op ([control.md](control.md) is unchanged), no voice or agent
  tool (with the slide closed the microphone is closed anyway) and no skill
  permission.
- **Fail safe:** a missing or unknown kept value reads as red, here and on the
  ring; a factory reset wipes it, so red again.
- **Off is the switch's:** `PAI_PRIVACY_LIGHT` is off unless `on` exactly,
  and on in the product's `pai-cloud` and `pai-voice` (the lead's call,
  27 Nov; switches.md). A lamp with no slide never lists the two kinds.
- **Tests:** `crates/cloud/src/privacy_light.rs` (the switches and a slide,
  the line handed on, an answer naming no look) and `led_privacy_get_and_set_answer_the_look` in
  `crates/cloud/src/answer.rs` (get, set and refusals through a stand-in
  helper).

## The two yeses from the app (#5500, `consent.get`, `consent.set`)

The owner's face expressions yes (pai-eyes reads how a near face seems)
and, on a lamp with no privacy slide, the room sounds yes (pai-ears notices
music and laughter), until now given only by a spoken yes at onboarding
([onboarding.md](onboarding.md), "The two yeses from the app"). On with `PAI_CLOUD=on`; on in the product unit
since the first builder's yes on 9 Nov, its lamp check still owed. Both yeses stay off by default.

- **Which yeses.** Face expressions on every lamp. Room sounds only where
  pai-ears reads it, a lamp whose privacy route is `no-slide`: `pai-cloud`
  reads its own `PAI_PRIVACY_CONTROLS` (no part tells it otherwise), so a
  no-slide lamp sets `PAI_PRIVACY_CONTROLS=no-slide` in `pai-cloud`'s
  drop-in beside Controls', Voice's and Ears'. Unset (every product lamp,
  which has the slide) is a slide lamp: no `room_sounds` in either reply,
  and a set of it refused. Seen activity (#6543, `seen_activity`) the same
  way: pai-seen reads its yes every 2 s, so
  nothing restarts ([onboarding.md](onboarding.md), "Seen activity").
- **Reading** (`consent.get`): the files in `/var/lib/pai/consent`, which
  `pai` may read (0750 `root:pai`, files 0640), with the readers' rule:
  a JSON object whose key is exactly `"yes"`, and each key's revision
  (`rev`), the state read before and after the files and all read again
  while it changed between (`pai_msgs::consent::snapshot`), so a yes and
  its revision go together. Nothing is asked of any part.
- **Revisions.** Each change to a yes through the folder's hold
  (`pai_msgs::consent::Held`: `flock` on the folder, one change at a time)
  first keeps a fresh revision for its key, 128 random bits as 32 hex
  characters, in `/var/lib/pai/consent/app-revs.json`
  (`{"version":1,"revs":{KEY:{"wrote":REV}}}`, a temporary renamed into
  place), then writes the yes with it
  (`{"version":1,KEY:"yes","at_unix_s":N,"by":"app","rev":REV}`) or keeps
  a no with it (`"no"` in place of `"yes"`, #7767), whose own write syncs
  the folder for both. A removal goes the other way: the yes first, then
  the fresh revision, the folder synced once for both (#8704). A no never
  waits on the revision: when the state can't be written (a full disk), the
  no is kept or the yes removed all the same, the key's revision said
  `unknown` and one journal line written, and a yes is refused (its
  revision is written before it, or no yes). So a held change costs one
  folder sync, as before revisions. A key's revision is `REV` while its file holds a yes with one;
  `yes-AT_UNIX_S` for a yes with none (a file from a build before
  revisions, `yes-0` with no time); `gone-REV` while no yes stands and
  `REV` was kept last (taken back, a kept no, a yes that failed after its
  state, or no file read as on by default: a default's yes is no file's); `unknown`,
  which no set matches, while no yes stands and the state is missing,
  can't be read or names no revision for the key. There is no revision
  for "never changed": whoever holds the folder first puts a fresh
  boundary in place (a fresh revision for every key, kept on disk before
  anything is compared or said; one that can't be kept fails), and the
  root writers that run at start do so: the voice's storage start and the
  change helper on each connection. So a lamp's first `consent.get`
  gives a real revision. Every explicit "no" or withdrawal renews the
  key's revision, even with no yes there: a spoken "no", the voice's
  "stop looking" while already off (#8704), a redo, a forget of
  everything, the reset and an app off that matched. Each makes the
  state when it is missing. Only a start or a write finding nothing to
  change writes nothing. No reader takes a yes from the state file (it is no key's file), and the
  `rev` in a yes changes nothing they read.
- **Setting** (`consent.set`): checked here, then one line,
  `{"consent":{KEY:bool},"if":REV}`, to root's helper `pai-setup change`
  on its socket, waited on at most 2 s (the broker's loop waits on it, as
  on `system.reboot`); the helper checks it again and, holding the folder,
  compares `if` to the key's revision now. Unequal: nothing changes, and it
  answers `{"stale":{KEY:bool},"rev":{KEY:REV}}`, what the lamp keeps
  ("asked from an older view in the app: left as it is" in the journal).
  Equal: the new revision first, then the yes or its removal, and it
  answers `{"done":{KEY:bool},"rev":{KEY:REV}}` before any restart (`REV`
  for a yes, `gone-REV` for an off; an off renews the revision even with
  no yes there, while a yes already standing changes nothing and answers
  the revision as it is). The reply is what
  the files say after it, the key's yes and `rev` as the helper said them,
  with `"stale": true` for a stale one. A helper not there is "the lamp's
  settings are not running", with nothing claimed.
- **What it guarantees.** A retry of a tap that applied (an MQTT QoS 1
  resend, an app retry) is stale: its revision moved on. A tap made before
  a later change at the lamp is stale, however many other sets follow
  (there is no list to fall out of), and even when the key reads as it did
  (a yes and a "no" at the lamp between), since each change keeps a fresh
  revision, a "no" while already off too. A yes that fails after its state fails the set and leaves the
  key `gone-REV`: every revision from before is stale. A state that can't
  be read (not its shape, over 4 KiB) or is missing is never read as
  empty: `pai-cloud`,
  which can't write, says `unknown` for a key with no yes, and the helper,
  holding the folder, first puts in its place a fresh boundary (a fresh
  revision for every key), so `unknown` and every revision from before are
  stale, and the next `consent.get` hands out one that applies. A take-back
  that fails keeps what the file held, read holding the folder, and its
  retry removes only that yes, never a newer one given since.
- **A reset.** The reset's plan wipes both yeses each through a fresh
  revision kept first (`reset::finish`), so a revision from before the
  reset never matches after it; the state file stays. The
  reset also unlinks the app, and the connection's clean start means
  nothing queued for the lamp while it was away is delivered later.
- **Effect.** pai-eyes reads its yes every 2 s, so face reads start or
  stop within that, with no restart. pai-ears reads the room sounds yes
  only at its start: after a new yes the helper restarts it
  (`try-restart pai-ears.service`) once no update holds lamp-update's
  lock; an off is followed within 2 s without one.
- **On by default** (#7767, slice 6, `switches.md`). With
  `PAI_NOTICING_BY_DEFAULT=on` in `pai-cloud`'s own unit
  (`consent::Place::by_default`) and the old nos kept
  (`noticing-old-nos.done` in the folder), `consent.get` reads with the
  readers' one rule (`pai_msgs::consent::read_or`): a missing file is
  `true`, a kept `"no"` is `false`. Root's helper reads the switch from
  its own unit, `pai-setup-change@.service` (the service
  `pai-setup-change.socket` starts, `change::apply`), not `pai-cloud`'s.
  With it on there, the helper's off keeps a no,
  `{"version":1,KEY:"no","at_unix_s":N,"by":"app","rev":REV}`, its fresh
  revision kept first as for a removal (the key reads `gone-REV`), in place of the
  removal, and does so once the old nos are kept with the switch off too,
  as the voice's stop does; a yes with no file, on already, writes nothing
  and restarts nothing. `system.info`'s `can` carries `"defaults_on"`
  (`consent::DEFAULTS_ON`, no kind: asked, it is refused as any unknown
  one) only with this section's switch on and the default on, so the app
  reads a missing or unknown answer as on only on a lamp that says it.
- **What takes it back besides the app:** a redo of setup or of the step
  and a later "no" at the lamp (when the voice first writes it, whatever
  the clocks say), a forget of everything and the factory reset, whoever
  gave it, each through the folder's hold with a fresh revision first (the
  voice's spoken yes too, a kept no, desk noticing's writes and the
  voice's stop, after the mark's lock where they take it). A take-back the disk refused is retried by the
  voice every 2 s until the file goes, without a fence or restart, the
  same way.
- **Tests:** `consent::tests` (`a_set_without_a_fit_if_is_refused_before_the_helper`,
  `a_get_says_each_key_this_lamp_has_from_its_file_with_its_rev`),
  `answer::tests::the_owners_yeses_are_read_and_set_through_the_helper_with_their_switch`,
  pai-setup's `change::an_old_rev_stays_stale_after_any_number_of_other_sets`,
  `a_corrupt_state_makes_every_old_rev_stale_and_a_fresh_get_works`,
  `a_yes_that_fails_after_the_state_leaves_the_old_rev_stale`,
  `a_retried_tap_is_stale_and_a_tap_after_a_get_applies`,
  `a_yes_and_a_no_at_the_lamp_after_a_get_make_its_rev_stale`,
  `a_no_while_already_off_still_makes_an_older_yes_stale`,
  `a_removed_state_never_lets_an_old_yes_apply` and
  `reset::a_reset_leaves_a_fresh_consent_boundary`, pai-msgs'
  `consent::tests` (`a_yes_with_a_rev_is_a_yes_and_the_state_file_is_none`,
  `a_keys_rev_follows_its_file_and_the_helpers_state`,
  `every_change_through_the_held_folder_is_a_new_rev`,
  `a_failed_take_back_says_what_it_withdrew_and_its_retry_spares_a_newer_yes`),
  pai-voice's `onboarding::storage::tests::a_retried_take_back_spares_a_yes_given_after_it_failed`
  and `a_start_keeps_the_consent_revisions`, and lamp-update's
  `install::the_product_takes_the_owners_yeses_from_the_app`.

## Desk noticing from the app (#6543, `desk_noticing.get`, `desk_noticing.set`)

The owner's switch for desk noticing (pai-seen looks now and then at whether
they eat, drink or take a break, and with posture on how they sit, and sends
those pictures to the perception service to be labelled), turned on and off
in the app like the mute (the owner's call on #6543, c6946201674; the first
builder's plan, c6946710545: the yes comes from the app button while the
voice offer stays off). Only with `PAI_CLOUD=on`; off, neither kind is in `can`, both are "not on this lamp", and
`can` and every other page are byte for byte as before. Off by default: no
file, no yes.

- **The same yes as the spoken one.** `seen-activity.json` in
  `/var/lib/pai/consent`, `{"version":1,"seen_activity":"yes","at_unix_s":N,"by":"app"}`,
  byte for byte the voice's file but for `by` (`pai_msgs::consent::bytes`),
  written whole by root's helper `pai-setup change` (0640 `root:pai`) from
  the line `{"desk_noticing": {"allow": bool, "request_id": N}}`, waited on
  at most 2 s. A yes already kept, the voice's too, is left as it is.
- **No yes after a later "no"** (Heron's P2 on #7551). `request_id` is
  required: the app's send time in Unix milliseconds, a positive integer,
  new for each tap (a retry of the same tap may keep it). The helper keeps
  a mark beside the yes, `seen-activity-mark.json`
  (`{"version":1,"after_unix_ms":N}`, written whole and renamed into place,
  in the yes's mode), and keeps a yes only with a `request_id` above it,
  refusing one at or below it: `this request was sent before the lamp's
  last change: send a new one`, nothing changed. Each request it takes, yes
  or off, raises the mark to its `request_id`; the voice's
  `stop_looking_at_my_desk` and any forget (with a yes or a mark there)
  raise it to the lamp's own now. So an MQTT QoS 1 resend or a late yes
  after an off stays off, and a yes the app sent before a "no" at the lamp
  is refused. An off is never refused, and never lowers the mark. A mark
  there but unreadable refuses a yes (`the lamp's last change could not be
  read: turn desk noticing off, then on`) until an off rewrites it. A send
  time, not a counter, since the lamp's own "no" has to be compared with
  it: with the phone's clock behind the lamp's, a yes right after a spoken
  stop is refused until the phone's clock passes it (the safe side); with
  it ahead, a yes sent less than that difference before the stop still
  lands.
- **Within a day of the lamp's clock** (Twelve's P2 on #7551, for
  Fourteen). A `request_id` more than a day past the lamp's now
  (`pai_msgs::consent::REQUEST_AHEAD_MOST_MS`, 86,400,000 ms; an app
  sending microseconds, or a phone's clock years ahead) is no send time: a
  yes with one is refused (`request_id is more than a day ahead of the
  lamp's clock: send the app's time in Unix milliseconds`), nothing
  changed, and an off with one still turns it off but raises the mark only
  to the lamp's now. So the mark never runs far ahead of the clock and
  refuses every later yes.
- **One writer at a time** (Twelve's P2 on #7551). Every writer of the yes
  holds the consent folder as well, after the mark's lock, and keeps a
  fresh revision first (#5500, "The two yeses from the app" above), so a
  `consent.set` of `seen_activity` made before a desk noticing change or a
  spoken stop is stale after it. Every writer of the yes
  or the mark holds the mark's lock, `seen-activity-mark.lock` beside it
  (an empty file, `flock`, made `O_NOFOLLOW` in the yes's mode, kept): the
  helper across its check of a yes against the mark and its writes, the
  check made again there after the one on the line it was sent, and the
  voice's stop and any forget across raising the mark and removing the
  yes. So a yes checked before a spoken stop is refused under the lock
  rather than kept after it, and two raises never interleave. The mark is
  read `O_NOFOLLOW | O_NONBLOCK`: a link or a FIFO in its place refuses a
  yes.
- **The reset** removes the mark with the yes (`reset-plan-product.json`),
  so a reset lamp takes the app's next yes whatever came before.
- **Off is the voice's stop.** `allow: false` removes the file, as
  `stop_looking_at_my_desk` does, whoever gave the yes. pai-seen reads it
  every 2 s: its gate closes, nothing more is sent, and the sitting it held
  (posture's window, the held sitting) is forgotten, as for a stop by voice.
  With `PAI_NOTICING_BY_DEFAULT=on` (#7767, switches.md), where a missing
  file is on, the off keeps a no instead,
  `{"version":1,"seen_activity":"no","at_unix_s":N,"by":"app"}`, under the
  same lock and with the mark raised as above, so a late yes still loses to
  it, and a later yes turns it back; with no file, a yes is on already and
  writes nothing. Once the old nos are kept (`noticing-old-nos.done`), an
  off keeps a no with the switch off too (on, off, on), as the voice's stop
  does (#7767, slice 6). The voice's stop keeps its own no the same way,
  and a forget then leaves a kept no in place, removing only a kept yes
  (`seen_yes::forget_takes`).
- **The read-back.** `{"desk_noticing": {"on": bool, "by": "app"|"voice"|"default"|null, "posture": bool}}`,
  from both kinds: `on` only while the file holds a yes, `by` `"app"` for the
  app's and `"voice"` for any other (a file from before `by` is the
  voice's), null when off; with `PAI_NOTICING_BY_DEFAULT=on` in
  `pai-cloud`'s unit and the old nos kept, a missing file is `on: true`,
  `by: "default"` (#7767, slice 6), a kept no still off; `posture`, whether `pai-cloud`'s unit has
  `PAI_SEEN_POSTURE=on` exactly, set beside pai-seen's and the voice's
  (in no product unit since 30 Nov, so `false` in the product),
  so the app picks the disclosure below.
- **What the lamp says.** Nothing new: pai-seen says its own on line once
  when the yes appears, whoever gave it, and its off line when it goes
  (`said_back::ON_LINE`, "I'll look now and then to see if you're eating,
  drinking or slouching. I keep none of the pictures."; with posture,
  `POSTURE_ON_LINE`; `OFF_LINE`, "Okay, I've stopped looking at the
  desk."), and no picture goes before the on line has begun.
- **What the app shows before the switch** (for the app, unowned (#7570)): the voice's
  disclosure, `SEEN_DISCLOSURE` in `crates/voice/src/seen_yes.rs`, as #7476
  words it with the lead's "you or anyone else":

  > I can notice when you eat, drink, take a break, look tired or
  > celebrate, and I react to what I notice. To do that, while you or anyone
  > else is at the desk I'd send a few pictures from my camera to
  > Autonomous's server to be labelled, and they're deleted once they're
  > checked. My light shows each time I send one, and you can tell me to stop
  > any time. Shall I?

  With `"posture": true` in the reply (`PAI_SEEN_POSTURE=on`),
  `SEEN_DISCLOSURE_POSTURE`:

  > I can notice when you eat, drink, take a break, look tired or
  > celebrate, and how you're sitting, and I react to what I notice. To do
  > that, while you or anyone else is at the desk I'd send a few pictures from
  > my camera to Autonomous's server to be labelled, and they're deleted once
  > they're checked. My light shows each time I send one, and you can tell me
  > to stop any time. Shall I?

  #7506 turns posture on with activity in the product, so that is the
  wording the app shows there, and the yes names everything the pictures are
  labelled for. "Deleted once they're checked" still waits on the backend's
  written retention confirmation (#6912).
- **Owed:** neither this yes nor the voice's records which disclosure was
  shown, so a changed wording does not ask again (a `disclosure` id in the
  set and the file, Heron's P3 on #7551).

## A person's linked services (Queue #4710, `connector.*`, `services.list`)

Off unless `PAI_SERVICES=on` beside `PAI_CLOUD=on`, with the account's base
and the lamp's key. `pai-cloud` keeps no token: it hands one JSON line to
root's `pai-services` on `/run/pai-services/admin.sock` (in the unit's
`ReadWritePaths=`), which answers only a peer in `pai-cloud.service` at
`/pai.slice/pai-parts.slice/`, by its cgroup.

- **`connector.set.<code>`** is V1's "privacy" type: the message carries no
  token. `pai-cloud` fetches the link's data from
  `GET <base>/devices/get-message?kind=connector.set.<code>` with the lamp's
  key (V1's `privacy_fetch.go`, 30 s, no redirect), checks it names the same
  `connector` and an `auth_type`, and hands it to `{"op":"set"}`. The data
  goes into that line and nowhere else: never a reply, an error, a journal
  line or a `Debug`.
- **`connector.remove.<code>`** asks `{"op":"remove"}`; **`services.list`**
  asks `{"op":"list"}` inline and passes on each service's `code`, `account`
  and `expired` alone.
- A set or a remove is `starting` at once and its `success` or `failure`
  comes on a later tick, from a thread of its own (at most 4 at once, each
  waited on 30 s), said again if the connection drops before the broker's
  ack. A code not among the 16 known is refused at once
  (`gmail-app`, a Lamp 2's send-only Google sign-in for Gmail, is one).
- `can` lists `services` and `services.list` only while the switch is on and
  the admin socket is there.
- **Signed out**: every token wiped once a
  spell with `{"op":"wipe"}`, and the voice removes the owner's kept voice
  print with them.

The services, their reads and writes, the voice's functions and its send
gate are in [services.md](services.md).

## The developer door (#5299, `control.code`, `control.clients`, `control.revoke`, `control.code_cancel`, `control.take_back`, `control.set_grants`)

**The first time the cloud-facing part can mint pairing codes and revoke
pairings.** pai-cloud, which takes the app's commands from the broker, now
reaches pai-control's admin socket, which until now only a person at the lamp
used (`pai-control code`, `revoke`). It is gated by the owner's developer
setting. The network listener starts by default after setup. Turning off
Connect SDK closes the listener but keeps the admin socket, so `code`
is answered `developer access is off on this lamp`, and `control.clients` says
`listening: false` (the admin socket is there whenever pai-control runs with a
skill's tasks on, as on every product lamp; the door's state is `listening`).

Off unless `pai-cloud` is started with `--control-admin-socket PATH`
(pai-control's admin socket, `/run/pai-control/admin.sock`; docs/control.md,
"Running the door"). The product `pai-cloud.service` passes it, with
`-/run/pai-control` in its `ReadWritePaths=`, and pai-control's own
product unit keeps its local socket even when network access is disabled.
Each request uses one JSON line, as `pai-control code`, `clients` and `revoke`
do on the lamp, with a 3 s wait. Check `control.clients` → `listening` for
network access.

- **`control.code`** (`{"grants": ["body", "light"], "seal_to": "<base64url, 32 bytes>", "request_id"}`):
  `seal_to` is the app's one-time X25519 public key, made for this request.
  `request_id` is the app's own, 1 to 64 printable characters. Both are
  checked, and the grants are a list of names, before pai-control is asked,
  since a new code voids the one out. pai-control's answer is sealed and
  the app is told:
  ```
  {"sealed": {"v": 1, "enc": "<base64url, 32 bytes>", "ct": "<base64url>"},
   "until_unix_ms": 1762300000000, "shown": ["can move the lamp's body", "can change the light"]}
  ```
  `ct` opens to `{"code": "12345678", "pin": "<64 hex>", "until_unix_ms": N}`.
  `until_unix_ms` (outside the seal too, for the countdown) is pai-control's
  own: the wall clock now plus the code's 5 minutes. `shown` is the pairing
  screen's words for each grant.
- **The spoken pin check** (Faye on #5299, 5 Nov 08:18: before customers):
  with a `control.code` that carries `"say_pin": true` (absent or anything
  else is no, the FB's 15:21 ruling of 18 Nov: no spoken check for now) the
  lamp itself says the first 8 characters of
  its pin aloud, in its own voice and exactly as written, in two groups of
  four ("My pairing check is 3 F 9 A, 0 B 2 C."), once nobody is talking with
  it. `pin_said` (outside the seal) says whether the voice took the line; an
  older pai-control says nothing, and it is `false`. The app shows the same
  8 characters from the opened pin. When they don't match, it sends
  `control.code_cancel`. The pin is in no journal line.
- **`control.code_cancel`** (`{}`): `{"dropped": true|false}`. The code out
  is dropped at once, so nobody can pair with it ("no pairing code is out"),
  and `dropped` says whether there was one. The app sends it on a spoken
  check that doesn't match, and when its screen closes before the code is
  used. The journal says `control.code_cancel from the app: the pairing code
  dropped (true)`.
- **`control.take_back`** (`{}`, or `{"client": "c_1"}` for one computer):
  `{"taken": N}`. The owner takes the lamp back: every lease of that
  computer, or of every computer, ends at once, and each holder is told
  `{"ev":"lease",…,"state":"lost","why":"taken_by_owner_app"}`. Leases have
  no renewal ceiling (#4579), so this is the owner's way back from the app.
  The computers stay paired; a revoke is what unpairs one. The journal says
  `control.take_back from the app: N lease(s) taken back from c_1` (or
  `every computer`).
- **`control.set_grants`** (`{"client": "c_1", "grants": ["body", "camera"]}`):
  `{"client", "grants", "added", "removed", "saved": true, "shown"}` (`shown`: the lamp's words for every grant it knows, by wire name, as `control.clients` says them once). The computer's
  grants become **exactly that list**, whole, with no new code: the app
  pre-ticks what `control.clients` says it has, the owner edits it and taps.
  **That tap is the consent**, the same channel and guard as a code; a pairing
  never gains a grant any other way. pai-control saves it at once; a camera or
  microphone stream whose grant goes ends at once, the computer's pushed skills
  are held to the new grants, its notes and clips stay, and its connections
  close so it reads the new grants at its next `hello` (a program sees `closed`
  and connects again; lamp-mcp relinks by itself). Refused, in plain words: `no such computer`, `a grant this lamp
  doesn't know`, `not saved, so the computer keeps the grants it had`, and
  `client must be a computer's id` / `grants must be a list of names` without
  asking the lamp. The journal says `control.set_grants from the app: c_1 now
  has N grant(s), added [...], removed [...]`. The app offers no `camera` or
  `microphone` tick yet; this kind accepts them like any grant (the first
  builder's yes, 11 Nov 2026, with them unticked by default).
- **The seal:** HPKE (RFC 9180), base mode, single shot, with
  DHKEM(X25519, HKDF-SHA256), HKDF-SHA256 and ChaCha20-Poly1305 (ids 0x0020,
  0x0001, 0x0003). `info` is `lampos/v1/control.code`; `aad` is the lamp's
  device id (every reply's `id`), a newline, then the `request_id`, so an
  answer moved to another lamp's or another request's context doesn't open.
  `enc` is the lamp's ephemeral public key, new for each code. The app opens
  it with a stock HPKE library (CryptoKit's `HPKE`, Tink's `HpkeDecrypt`) and
  drops its key, the code and the pin at `until_unix_ms`. Built from `ring`
  alone (`crate::seal`).
- **`control.clients`** (`{}`): `{"clients": [{"id", "name", "grants", "paired_at_unix_ms"}], "shown": {"body": "can move the lamp's body", …}, "listening": true}`. `listening` is whether the door listens on the network: false while pai-control serves only the owner's side and skill runs (`PAI_CONTROL` not on, #6059), when its admin socket is there with no door behind it, so the app shows the switch off or "not listening" and never "On" for the socket alone (absent from an older pai-control: the socket's being there is all the app has). `shown` is the lamp's words for every grant it knows, by wire name, once per answer (absent from an older pai-control), so the app never shows a raw wire name for a grant it has no label of its own for.
  Nothing in it is secret, so it is not sealed.
- **`control.revoke`** (`{"client": "c_1"}`): `{"revoked": true|false, "saved": true}`,
  `revoked` whether it was paired. It takes effect at once either way; when
  pai-control's file couldn't take it yet the answer is `"saved": false`
  with pai-control's words as `why` (a restart before a save succeeds would
  bring the computer back).
- **Refusals**, as `failure` with a short `error` the app shows as is:
  - no `seal_to`, or one that isn't 32 bytes of base64url, or a key no seal
    can be made to: `this app must seal the code: update the app`. An app
    that can't seal never gets a code, in the clear or otherwise, and the
    owner's code out is untouched;
  - no `request_id`: `this app must send a request_id with control.code`;
  - grants not a list of names: `grants must be a list of names`; a grant
    pai-control doesn't know: `a grant this lamp doesn't know`;
  - no or a bad `client`: `client must be a computer's id`;
  - the socket not there or refusing: `developer access is off on this lamp`;
    connected but no answer in time: `developer access did not answer on the lamp now`.
- **Privacy:** the code, the pin, `ct` and `seal_to` are in no journal line,
  error or telemetry. The journal says only `control.code from the app: a
  code for 2 grants, sealed`, and for the other two the count of computers,
  or the id revoked and whether it was saved. **The owner can see it:** each
  `control.code` (with its grant count) and each `control.revoke` (with the
  computer's id) is a journal line, so "who revoked my laptop?" is answered
  from the lamp.
- **Limit:** sealing keeps the code and pin from anyone who only reads the
  link (plain MQTT today: the broker and its logs see `enc` and `ct`, never
  the code or pin). It is **not end to end**: on a plain link the app's
  request and the lamp's answer are not authenticated. The lamp saying the
  first 8 characters of its pin aloud, matched by the owner in the app before
  the code is shown, checks the pin outside the broker; it does not protect
  the pairing code itself. Only the lamp's own account channel may ask
  (`online::commanded`), and that channel is plain too. Broker TLS
  (`PAI_CLOUD_TLS`, on in the product since #6854) closes the rest; with it
  off this is an accepted risk, and the pairing is never described as end to end.

## The dev monitor (#5883, `monitor.set`, `monitor.get`, `monitor.link`)

A developer who owns the lamp turns on a live page of its turns in the app
and opens it from a browser on the same Wi-Fi ([peek.md](peek.md), "Monitor
mode"). On with `PAI_CLOUD=on` and
`PAI_SETTINGS_CHANGE=on` (root's helper); the product's `pai-cloud.service`
sets it on every lamp (the lead's call, 16 Nov, #6401). That only lets the
app show its switch: the monitor stays off until the owner turns it on in the
app. Without it the three kinds are not in `can` and each is "not on this
lamp".

- **`monitor.set`** (`{"on": bool, "request_id"?}`, the result saying the app's `request_id` back, #7432) goes to root's helper as `control.set`
  does (`{"monitor": bool}`, setup.md, "Changed after setup"). On writes
  `/etc/systemd/system/pai-peek.service.d/monitor.conf`
  (`Environment=PAI_PEEK=monitor`) and restarts `pai-peek.service` once no
  update holds lamp-update's lock. Off stops it before the result, so no
  page stays open once the app says off; its sessions end with it, and
  every open `/events` stream ends at the stop, the unit within 2 s
  (`TimeoutStopSec=2s`, peek.md, #6401). The
  product installs `pai-peek.service` on every lamp, outside
  `pai.target`, and it exits at once without the drop-in. The reset
  wipes the drop-in. While on, pai-peek keeps its turns, 7 days in
  `/var/lib/pai-peek/turns.jsonl`, words only of the turns the lamp
  answered or began itself (#9211, peek.md); Off removes that file at once,
  once pai-peek has stopped (never before: its stop writes the last
  turns), and a removal that fails is answered with
  `change::MONITOR_KEPT_STAYS`'s note. The unit removes it too before any
  start without the drop-in, and the reset wipes the folder.
- **`monitor.get`** (`{}`) reads the drop-in: `{"on": true}` only while it
  holds exactly what the helper writes, then with `since_unix_ms` (the
  drop-in's time, when it was turned on) and `off_at_unix_ms` (when it turns
  itself off). Off, `{"on": false}`, with `went_off_by_itself_unix_ms` once it
  turned itself off and until it is on again, so the app can tell the owner
  when it went off.
- **Said in the lamp's health, and off after a day** (#7432). While it is on,
  pai-cloud says so on `diagnostics` every 2 s as the part `dev monitor`
  (`ok`, so the lamp's level is untouched): "on since 3 h 12 min ago, off by
  itself in 20 h 48 min" ([health.md](health.md)); once off, it says it
  stopped on purpose, so the item goes. A day after the drop-in was written
  (its file time) pai-cloud asks root's helper `{"monitor": false}`, as the
  app's off, says "the dev monitor was on for its day: turned off" in its
  journal, and keeps when in `monitor-off` in its state folder; a helper that
  refuses is asked again a minute later. Turned on again, it has a new day; on
  again while still on keeps the day it has. `PAI_APP_MONITOR_DAY_S` (whole
  seconds, 60 to 86400; anything else is a day) is a shorter day for a lamp
  row only. A clock set back counts as just on. While pai-cloud is stopped
  the item goes stale and nothing turns it off; it is turned off at the next
  look after pai-cloud starts. A pai-cloud that starts with it off (turned
  off or reset while pai-cloud was down) says once that it stopped on
  purpose, so a stale item left by the one before goes. The app is not pushed a notice: it reads
  `monitor.get`.
- **`monitor.link`** (`{"seal_to", "request_id"}`, both as `control.code`'s)
  asks pai-peek's admin socket (`/run/pai-peek/admin.sock`, pai and
  root only, waited on 2 s) for a code, good once for 5 minutes, and answers
  ```
  {"sealed": {"v": 1, "enc": "<base64url, 32 bytes>", "ct": "<base64url>"}, "until_unix_ms": N}
  ```
  `ct` opens to `{"url": "http://lamp-xxxx.local/in#<64 hex>", "code": "<64 hex>", "until_unix_ms": N}`.
  The seal is `control.code`'s, under `info` `lampos/v1/monitor.link`, with
  `aad` the lamp's device id and the `request_id` joined by a newline. No
  key, a key that is not one, no `request_id`, or the dev monitor off: refused
  before any code is made. A socket not there yet or refusing, as when the
  app asks the moment `monitor.set` said on and pai-peek has not bound it
  yet (#6401: 43 ms early on lamp-0c89), is tried again every 100 ms for up
  to 3 s. pai-peek still not there after that, or giving no code: "the dev
  monitor did not answer on the lamp now", the reason in the journal. The
  code and the link are in no journal line, error or clear part of the
  reply; the code rides only in the
  link's fragment, so the browser never sends it in a request line. The app
  shows the link and its QR; the page is on port 80, so the link names none.
- **Words on the page:** with the switch on, the page shows the words anyone
  says to the lamp, household and guests too; the app's switch says so in
  one line, "Words anyone says to the lamp show here while this is on."
  (the first builder on #5883).

Tests: `monitor::tests` (the switch, the set's line, the get from the
drop-in with since when and when it went off, the day and its row knob, the
health line, the turn-off through the helper kept and asked again, the link
sealed, bound to the lamp and the request and refused before a code is made,
pai-peek giving none, a socket that appears late waited for and one that
never does refused once the wait passes); setup's
`the_dev_monitor_writes_lamp_peeks_drop_in_and_the_reset_forgets_it` and
`the_dev_monitor_starts_once_unlocked_and_stops_before_the_reply`.

## Hermes' DeepSeek, forwarded on the lamp (#5978)

This forwarder now serves OpenClaw on the lamp too (#6226, below).

**On a desk or in a container, with no lamp.** `cargo build --release -p pai-cloud --example forwarder`
builds the forwarder alone (`crates/cloud/examples/forwarder.rs`): none of the rest of pai-cloud runs (no broker, no ping,
no reports, no admin socket). `PAI_RELAY_KEY=<the relay key> forwarder --state DIR [--second-json FILE]`: the key is read
from the environment only, never from the command line; `DIR` (made 0700) keeps `hermes-token` and `search-token`
(0600, made once), the files an agent reads its local token from (on a lamp: `/var/lib/pai-cloud`); `--second-json` is the
voice's `second.json`, as above. It listens on `127.0.0.1:7741` only, so an agent in a container must share its network
namespace, and runs until SIGTERM or Ctrl-C. Run on the 8x5090 server with a dummy key (2 Dec): it listens, `GET
/v1/deepseek/models` with the token reaches the relay (which refuses the dummy key, 401 in the relay's words), a wrong or
missing token is refused 401 in the forwarder's own words (`"type":"lamp_forwarder"`), another path is 404, and
no key is exit 2.

Hermes on the lamp (#5978) asks the lamp's own DeepSeek, through the
Autonomous relay, with the same key the voice uses, without that key ever
being in a file Hermes (user `pai`) can read. pai-cloud already holds the
key (its unit's `LoadCredential=key`), so it forwards Hermes' requests and
adds the key itself (`pai_cloud::hermes_llm`).

- **Always served**, #5978, #6226, while pai-cloud runs (`PAI_CLOUD=on`).
- **OpenClaw on the lamp** (#6226), the lamp's second engine beside Hermes (the default again since #6498), is served by
  the same forwarder: the same port, the same token file and the same
  paths. Its provider `lampos` has the base
  `http://127.0.0.1:7741/v1/deepseek`, the model `deepseek-flash` and the
  token as `${PAI_HERMES_TOKEN}` (docs/tasks.md, "OpenClaw's settings on
  the lamp"). Its requests go on the voice's key and are billed as
  Hermes's are. Shown only in tests
  (`hermes_llm::tests::either_engines_switch_serves_the_forwarder`,
  `hermes_llm::tests::the_product_unit_turns_on_both_switches`).
- **Where:** `127.0.0.1:7741`, loopback only, and a peer that isn't loopback
  is never answered. 7741 is used by no other lampOS part and by neither of
  Hermes' own ports (8642, 8645).
- **What:** only `POST /v1/deepseek/chat/completions`, to
  `<relay>/chat/completions`, `POST /v1/deepseek/responses` (Codex, below),
  Claude Code's and Gemini CLI's paths (below),
  and `GET /v1/deepseek/models`, to `<relay>/models`, with the voice's key
  as the bearer. The answer is sent
  back as it comes (chunked, so a streamed Server-Sent Events answer reaches
  Hermes piece by piece), with the relay's status and `Content-Type`. Any
  other path is 404, another method on those two 405, a chunked request
  body 411, and a chat whose JSON `model` isn't `deepseek-flash` (the
  voice's model) 400, so nothing dearer is asked on the voice's key.
- **Codex** (OpenAI Codex CLI 0.165 and later, `hermes_llm::responses`):
  Codex has dropped `wire_api = "chat"` and only calls `POST
  <base_url>/responses`, OpenAI's Responses API. Its provider has
  `base_url = "http://127.0.0.1:7741/v1/deepseek"`, `wire_api =
  "responses"`, the model `deepseek-flash` and the token as its key. The
  forwarder makes each request a chat, with the same token, bounds and
  `deepseek-flash` check, and sends it the chat's own way (the relay, or
  the person's own model, its 401 fallback, the day used and the journal
  line alike); the chat's stream comes back as Responses events
  (`response.created`, `response.output_item.added`,
  `response.output_text.delta`, `response.function_call_arguments.delta`
  and `.done`, `response.output_item.done`, `response.completed` with the
  chat's `usage`; an error in the stream, or a cut one, is
  `response.failed`). `stream: false` is one JSON response at the end. Taken
  from the request: `instructions`; `input`'s `message` (`developer` and
  `system` as `system`), `function_call` (parallel calls one assistant
  message), `function_call_output` and `reasoning` (sent back as
  DeepSeek's `reasoning_content`) items; `function` tools (Codex's
  `namespace` and `web_search` tools are dropped); `tool_choice`;
  `max_output_tokens` as `max_tokens`. `reasoning`'s effort, `include`,
  `store`, images and the other fields are not sent on. An upstream refusal
  passes as it is: its error JSON has the Responses API's shape. A person's
  own OpenAI key is translated too, not passed to OpenAI's own
  `/responses`. Tests: `hermes_llm::responses::tests`,
  `a_responses_request_goes_to_the_relays_chat_and_streams_back_as_events`,
  `a_responses_request_takes_the_own_route_and_an_upstream_error_passes`,
  `a_responses_request_refused_by_the_own_key_goes_to_the_relay`.
- **Claude Code** (Anthropic's Messages API,
  `pai_cloud::hermes_llm::messages`): with
  `ANTHROPIC_BASE_URL=http://127.0.0.1:7741/v1/deepseek` and the token as
  `ANTHROPIC_AUTH_TOKEN` (or `ANTHROPIC_API_KEY`, sent as `x-api-key`;
  either header holding the token is enough), `POST /v1/deepseek/v1/messages` is made a chat for
  `deepseek-flash` and sent as one, on the same path (the relay or the
  person's own model, the fallback, the bounds and the journal line), and
  its answer is made Anthropic's again: a stream as `message_start`,
  `content_block_*` (text, `tool_use` with `input_json_delta`, and the
  model's reasoning as `thinking`), `message_delta` (`stop` as `end_turn`,
  `tool_calls` as `tool_use`, `length` as `max_tokens`, with the usage)
  and `message_stop`; else one JSON message. Whatever model is asked
  (Claude Code's `claude-*`, or another set by `ANTHROPIC_MODEL`) is sent
  as `deepseek-flash` and answered as that name. `max_tokens` is capped at 8192 (DeepSeek's chat
  refuses more); images and documents are a one-line note, as the model
  reads text only; `thinking` and `top_k` are not passed. An upstream
  refusal is Anthropic's error JSON with its status, and an error inside
  the stream an `error` event, as is an answer cut on the way or one that
  ends with no `finish_reason`, so a cut answer never reads as a finished
  turn. A `tool_result` with `is_error` is sent as `Error: <its text>`.
  `POST /v1/deepseek/v1/messages/count_tokens`
  is answered here, not upstream, as a guess: a token per four bytes of
  the system, messages and tools (Claude Code reads it for its context
  meter only).
- **Gemini CLI** (Google's Gemini API, `pai_cloud::hermes_llm::gemini`,
  #10676): with `GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:7741/v1/deepseek`
  and the token as `GEMINI_API_KEY` (sent as `x-goog-api-key`; it, the
  bearer or `x-api-key` holding the token is enough), Gemini CLI signs in
  with no key of the person's own. Its paths carry the model, so they are
  matched by the prefix `/v1/deepseek/v1beta/models/`: `POST
  …/{model}:generateContent` (one JSON answer; Gemini CLI 0.73.0's model
  router classifier) and `POST …/{model}:streamGenerateContent?alt=sse`
  (the turn) are made a chat for `deepseek-flash` and sent as one, on the
  same path as any chat (the relay or the person's own model, the
  fallback, the bounds and the journal line); `POST …/{model}:countTokens`
  (Gemini CLI asks it only for a turn carrying media) is answered here as
  a guess, a token per four bytes of the contents, system instruction and
  tools. Another method under the prefix is 404, another HTTP method 405.
  Taken from the request: `systemInstruction`; `contents`' `text`,
  `functionCall` and `functionResponse` parts (a call with no `id` gets
  one, and its response is matched to it by name); a model turn's
  `thought` text as DeepSeek's `reasoning_content`; `tools`'
  `functionDeclarations` (`parametersJsonSchema`, else `parameters` with
  Gemini's upper-case types made JSON Schema's; Google's own tools such as
  search are dropped); `toolConfig`'s mode (`ANY` as `required`, or the one
  allowed function; `NONE` as `none`); `generationConfig`'s `temperature`,
  `topP`, `stopSequences` and `maxOutputTokens` (capped at 8192). A
  `responseMimeType` of `application/json` (the classifier's) asks the
  chat for `response_format: json_object`, its `responseJsonSchema` or
  `responseSchema` written into the system message. Media parts are a
  one-line note; `topK`, `thinkingConfig`, `candidateCount` and safety
  settings are not passed. The answer: Gemini's `GenerateContentResponse`,
  `candidates[0].content.parts` with the text as it comes and the
  reasoning as `thought` parts; the function calls whole, with
  `finishReason` (`stop` and `tool_calls` as `STOP`, `length` as
  `MAX_TOKENS`, `content_filter` as `SAFETY`) and `usageMetadata`, in the
  last chunk; the model asked said back as `modelVersion`. The reasoning
  of a turn that calls a function is kept in the first call's
  `thoughtSignature` (Gemini CLI keeps it in its history), so it goes
  back as `reasoning_content`. A stream is `data:` lines; else one JSON.
  U+2028 and U+2029 go out escaped (`\u2028`, `\u2029`): the SDK's
  line regex `.` stops at them, so a raw one would stall the stream.
  An upstream refusal is Google's error JSON (`code`, `message`,
  `status`) with its status; an error in the stream, a cut answer or one
  ending with no `finish_reason` is Google's `error` JSON sent bare, with
  no `data:` (`@google/genai` 1.30.0 throws an API error for a read that
  is that JSON alone, and throws an incomplete segment for one left in
  its buffer; a `data:` line holding it would read as an empty answer, a
  finished turn after a tool result), so it is never a finished turn. A
  stream cut only after its `finish_reason` was all received and ends as
  a finished one.
  `streamGenerateContent` is always answered as Server-Sent Events, its
  query dropped: one asked without `alt=sse` gets SSE too, not Google's
  JSON array (Gemini CLI always asks `alt=sse`). Not served: the key as a
  `?key=` query, and Gemini's other methods (embeddings, cached contents,
  files, the model list). **Context:** Gemini CLI compresses its history
  only at `model.compressionThreshold` (default 0.5) of its model's
  context, 1,048,576 tokens for any Gemini model name, about 524K tokens,
  while DeepSeek's chat holds about 128K (`HERMES_CONTEXT_TOKENS`,
  `crates/tasks/src/direct.rs`) and the forwarder takes a body
  of at most 2 MiB; so a long session's request would be refused before
  Gemini CLI compresses. The lamp's Gemini CLI settings (`settings.json`,
  #10685) set `"model": {"compressionThreshold": 0.1}` (about 104,858
  tokens, under DeepSeek's context with room for the 8,192-token answer);
  this route does not set it. Tests: `hermes_llm::gemini::tests`,
  `gemini_clis_stream_goes_as_a_chat_and_comes_back_as_geminis`,
  `gemini_clis_generate_content_is_one_json_answer`,
  `gemini_count_tokens_is_answered_here_and_wrong_asks_are_refused`.
- **Billing:** Hermes' requests go on the voice's key, so the relay bills
  and attributes them to the lamp exactly as it does the voice's own
  DeepSeek turns; it can't tell the two apart.
- **The relay's day used** (#7342): the forwarder reads each answer's `X-Usage-Day-Used` and each
  chat answer's `usage` and keeps them in `day-used.json` in its state
  folder, for pai-skills' bound on skills' runs, with one journal line a
  chat answer of its numbers. It still forwards every request as before
  (docs/tasks.md, "Skills' runs and the voice's share of the day").
- **The relay:** `<relay>` is the voice's DeepSeek: `second.json`'s
  `deepseek_base_url`, else the company relay's DeepSeek under its
  `llm_base_url` (`…/api/v1/ai/v1/deepseek`, as `second_config.rs`'s
  `relay_deepseek`), read from a `second` credential when the unit hands
  one in. The product unit hands in none yet, so it is the product
  `second.json`'s, `https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek`.
  It is only ever on the company relay's host (`campaign-api.autonomous.ai`,
  HTTPS): a `second.json` naming any other host gets that default, so the
  key never goes anywhere else.
- **The local token:** every request must carry
  `Authorization: Bearer <token>`, or it is 401 and the relay is never
  asked. The token is 32 random bytes in hex, made once into
  `hermes-token` in pai-cloud's state folder (`/var/lib/pai-cloud`,
  `pai`'s, 0700; the file 0600) and kept across restarts; a reset that
  empties the folder makes a new one. Hermes' `.env` holds only this token
  (docs/tasks.md, "Hermes' settings on the lamp"), so other local users
  can't use the forwarder, and nothing Hermes can read holds the relay's
  key. The token is compared in constant time and never leaves the lamp.
- **Bounds:** at most 16 connections being read at once (one more is
  closed); a request head at most 16 KiB, read within 10 s; at most 4
  requests at once and 60 started in any minute (429 past either), both
  taken after the token and path are checked and before a body is read,
  and a minute's start used only once one of the 4 places is held; a body
  at most 2 MiB (413 before it is read), read within 30 s; the relay
  connected within 10 s, each read of its answer within 120 s and the whole
  answer within 10 min; each write to Hermes taken within 30 s. An
  unreachable relay is 502. One request per connection.
- **Logs:** one line when it starts listening, or why it couldn't (no state
  folder, the port taken); one line per refusal it answers itself,
  `pai-cloud: the Hermes forwarder: refused <method> <path>: <status>
  <short words>` (`refused POST /v1/deepseek/chat/completions: 400 only the
  model deepseek-flash`; 401, 404, 405, 411, 413, 429, 502, 503 alike), the
  path without its query, and only one of the forwarder's own (a search
  path as `/v1/search/…`, its token never written; any other as `another
  path`); never a body, a header, the token or the key.
- **The person's own model** (#8735, with `PAI_OWN_KEYS=on`, which the
  product unit sets; docs/own-keys.md, "The lamp's agent"): when the person
  has given their own model key, the agent's chat goes to their model, not
  the relay.
  - **Which key:** the one the voice uses, in the one order every reader of
    the keys takes (`pai_msgs::own_model::PRECEDENCE`): OpenAI-compatible,
    then OpenRouter, Gemini, Anthropic, then DeepSeek. Each service's
    endpoint is in the same place (`pai_msgs::own_model`), for the keys
    helper, the voice and this forwarder alike.
  - **Only with tools:** only when that key's check at `keys.set` saw the
    model make a tool call (the second line of its `.checked` record is
    `tools`). Without it, OpenClaw and Hermes can't work, so the agent stays
    on the relay. A hearing or voice key alone (Deepgram, ElevenLabs), or
    no model key, is the relay too, as before.
  - **What is sent:** the agent still asks for `deepseek-flash` (its
    settings don't change, so no agent restart), and anything else is
    still 400. `model` is changed to the person's model, and the chat goes
    to `<their endpoint>/chat/completions` (Gemini's under `/openai`) with
    their key as the bearer. The rest of the body and the answer pass as
    they are, a stream too. `GET /v1/deepseek/models` is answered here,
    with `deepseek-flash` alone.
  - **Refused key:** if their endpoint refuses the key (401 or 403) before
    anything is passed back, that chat goes to the relay, said once in the
    journal. If it can't be reached, the answer is 502.
  - **Not counted:** the relay's day used (`day-used.json`) is not counted
    for these chats: the person pays for them.
  - **Journal:** one line at pai-cloud's start: `the agent's model:
    own openrouter google/gemini-3.6-flash at openrouter.ai`, or `the
    agent's model: relay (no model key of the person's)` with its reason.
    Never a key.
  - **Where it reads them:** pai-cloud holds only the model key and what
    goes with it, by credential, as it holds the relay's key. Its unit hands
    in each model service's `.key`, `.url`, `.model` and `.checked` from
    root's keys folder (`/etc/pai/voice/own`, root's, 0700) as the
    credential `own_<file>`. It never hands in the folder, a Deepgram key or
    an ElevenLabs key. Each has a blank `SetCredential=own_<file>:\n` first,
    so a lamp with no key of the person's still starts pai-cloud: systemd
    252 fails a unit whose `LoadCredential=` file is missing otherwise, as
    pai-skills' `owner` showed (lamp-75c9, 5 Nov). A blank credential is no
    key.
  - **When a change takes effect:** the forwarder reads the credentials
    once, at pai-cloud's start, and says the route then. After a model
    key's `keys.set` or `keys.remove`, the keys helper restarts pai-cloud
    (#8741), so the change takes effect then. **The cloud link drops for a
    few seconds on purpose** while pai-cloud restarts.
  - **A chat in flight at the stop:** on systemd's stop (SIGTERM), the
    forwarder stops taking connections and new chats (a 503, "the lamp's
    link is restarting") and gives the chats in flight up to 10 s
    (`DRAIN_ON_STOP`, well inside the 90 s stop timeout; the unit sets no
    `TimeoutStopSec=`) to end, then pai-cloud exits 0. Each one still
    running is cut and said: `pai-cloud: the Hermes forwarder: a chat in
    flight was cut by a stop (N ms in)`, after one line `the Hermes
    forwarder: stopped, N chats in flight ended, M cut; a chat sent before
    pai-cloud is back is refused`. The agent's next round, sent while
    pai-cloud is down, is refused at the closed port (docs/own-keys.md,
    "An agent task across that restart"). Before #8735 pai-cloud had no
    SIGTERM handler and exited at once. Tests:
    `a_stop_drains_a_chat_in_flight`, `a_chat_past_the_drain_is_cut_and_said`.
  - **Who can read the key:** pai-cloud's credentials are readable by its
    user, `pai`, as the relay's key is. The agent runtimes run as
    `pai` too, so they can read the person's model key, as they can read
    the relay's.
  - Tests: `hermes_llm::tests::an_own_model_takes_the_agents_chat_and_a_removed_one_gives_it_back`,
    `an_own_401_falls_back_to_the_relay`,
    `a_forged_model_is_still_a_400_on_the_own_route`,
    `the_route_is_the_voices_model_and_only_with_its_tool_check` and
    `the_unit_hands_in_only_the_model_keys_each_with_a_blank_fallback`.
- **The web search** (`hermes_llm::search`), for OpenClaw and Hermes on the
  lamp through their own SearXNG clients, with the base
  `http://127.0.0.1:7741/v1/search/<search token>`:
  `GET /v1/search/<search token>/search?q=<query>&format=json`
  (`pageno`, `language` and other fields taken but not used; every search
  is the first page). SearXNG's clients send no header, so the token is in
  the path: its own token, `search-token` beside `hermes-token` in the same
  folder, made the same way (0600, kept; one equal to the chat's token is
  made anew), so the chat's token is never in a URL. A client that sends a
  header may instead ask `GET /v1/search/search?q=…` with
  `Authorization: Bearer <search token>`. The chat's token in the search's
  path or as its bearer, or the search's token as the chat's or the
  models' bearer, is 401. The search token is made safe to leak (Hermes
  shows a tool's endpoint to its model on an error): it opens only the
  search, only from loopback, and only within the search's own bounds
  below.
  The answer is SearXNG's JSON: `{"query", "number_of_results", "results":
  [{"title", "url", "content", "publishedDate"?, "engine"}], "answers": [],
  "suggestions": [], "infoboxes": [], "unresponsive_engines": [[engine,
  reason], …]}`. No `q` (or a blank one), or a `format` but `json`, is 400;
  another method 405; a query is cut to 256 characters.
  - **DeepSeek first:** `POST <relay>/v1/tools/search` `{"query", "count":
    5}` with the voice's key, the same search the voice's second route uses
    (`second_provider::net::search`), so the person needs no key of their
    own; `summary` is given as `content`, `date` as `publishedDate`. Within
    6 s, its answer at most 512 KiB.
  - **DuckDuckGo after:** when DeepSeek times out, answers 429, 5xx or
    something unreadable, or the lamp's budget for it is used, the search
    goes to DuckDuckGo's page without scripts
    (`https://html.duckduckgo.com/html/?q=`), read into the same results
    (`engine` `duckduckgo`, ads left out), within 6 s, at most 1 MiB; it is
    free and needs no key, but is unofficial and rate-limited, so only a
    best-effort fallback (its challenge page, a 202, counts as failed).
    Both failing is 502 with no results and both engines named, each with
    its reason.
  - **Bounds:** DeepSeek allows 5 calls a second an account, so each lamp
    keeps each engine to one call a second (one more waits its turn, up to
    1 s; past that the engine is passed over) and 30 a minute, a budget of
    its own beside the chat's 60, which the search never uses; at most 2
    searches at once (429 past that), not among the chat's 4.
  - **Logs:** one line a search, of the engine, the count and why an
    engine failed; never the query, the token or the key.

## Not yet known, for the backend (#1396)

- Whether the backend's `connected` comes from MQTT, the ping, or both, and
  where the app's `lan_ip` comes from.
- Whether the issued port is plain MQTT (V1's `mqtt://`) or TLS, and v5 or
  3.1.1. The client is built with rustls, unused while the port is plain.

## Tests

`cargo test -p pai-cloud`: the account and its rotation, V1's shapes, each
kind's answer and refusal, each of the fifty lights back from its own
colour, the light asked of a stand-in ring on a bus (a save read back, a
preview at the person's priority for 10 s and given back before a save, a
ring that takes no previews or shows nothing in time said), a preview
answered only when it fails, the ping's URL, body and reply, and, against a
broker in the test built from `rumqttc`'s own codec: coming online as V1
(client id, keepalive, clean start, expiry, login), `info` on connect and
answers on `fd_channel`; a command sent first on five other topics (the
reply channel, another lamp's, longer, shorter, another case) done and
answered only once, from `fa_channel`; a `faces.add_photo` with the
largest photo read and answered, not dropped with the connection; a refused login backing off and said once; a dropped
connection made and subscribed again. A backend in the test checks the ping's
bearer and body, a failure said once, a rotated broker kept, and the
next ping after `lamp-update` says a new build naming it, with no restart. Not yet run
against the company's broker or on a lamp.

The three Wi-Fi reconnect fixtures keep their setup-helper socket open
until the scenario has stopped and awaited `pai-cloud`, then signal the
helper to finish and join it. A fifteen-second bound diagnoses a missing
finish signal; it is not a successful test's duration. The helper's former
three-second hold is gone. The real 300/1,600 ms join delays, one-second
broker acknowledgement delay, 2,400 ms backoff gate and every original
assertion remain: reconnect promptly, start the confirmation window only
at the acknowledgement, reset backoff, report rollback, and retain the
offline will on the replacement connection.

The no-join failure fixture observes the Wi-Fi worker's completion before
checking whether a result needs a relink. It keeps both acknowledged and
unacknowledged branches and the five-second result-ack contract. A
5.5-second watchdog bounds the event wait in place of the former fixed
5.5-second settling delay. The acknowledged branch ends when its worker
completes; a fixed sleep no longer determines either branch's end.

The reports (#1683): each kind's fields as sent; the canary; each of the
three gates closed sends nothing (a no, one unreadable, `"true"`, `1`, a
newer wording; a later no of the lamp's own), and no record at all sends
(on by default); the bus only
turning reports off; a no deleting the queue and its files with nothing
after but `stopped`; a no given offline kept across a restart, sent on the
next connection and once more on the one after; the bounds (12 an hour, 50
a day, 64 reports, healths before crashes, 7 days) and the 4 KiB cut; exit
notes (a success and a unit not lampOS's write nothing, 8 per fixed unit,
each taken once across a restart, a new boot starting again); a listed
template instance reduced to its fixed name in the note and report,
unrelated or empty instances refused, and a local note granting no
reporting consent; the drop-in's line; the lists against the product's
units; `reports.get` and
`reports.set` with and without the switch; `consent.get` and `consent.set`
(#5500) against a stand-in helper: off, on a slide lamp (no `room_sounds`,
its set refused before the helper), on one with none, each refusal, and the
helper not there; and against the test broker, a
report on `fd/…/report` with `info`'s id leaving the queue on the ack, and
sent again after a dropped connection. `tests/it/report_contract.rs` pins the
fields by name and type, the topic, and `sent_at` kept on a send again.
The failed-unit fixtures cover a failed oneshot becoming inactive while its
restart count stays zero; one shared restart/state query, cached success
and failure, no query without consent or before the due voice wait ends;
ambiguous records and an unknown-name canary; canonical names, recovery,
unchanged waits, retransmission, schema `/1` and the 4 KiB limit. The source
fixture runs a local stand-in command through the production query path;
it does not exercise a live systemd or a lamp.
One release forward (#2052): a choice it can't read (cut short, garbage,
empty, no boolean `share`, spoiled while running) is off, kept whole and
said once; a newer build's choice, own or setup's, reads off and is left
as it is; queued reports with a newer field (sent), a newer schema or kind
(kept, not sent, deleted by a no), cut short or garbage (set aside whole),
with the next `seq` past them all; `state.json` with a field added or gone,
or unreadable (set aside); exit notes unreadable (skipped once, left whole)
or with a newer field (taken). A no, the voice's and the app's, over a
newer build's yes or a choice spoiled while running is written, deletes
what waits and sends `stopped` twice; a value planted in `state.json`, a
queued report, an exit note and a newer `by` never reaches the journal.

The skills page (#1722): the reply's shape; a core skill never removable
and an installed one removable; a skill made here in its own group; each
permission's line and the privacy switch's; a skill that does not load, with
why; the switch for a skill that loads and the off file; the bounds; a folder that can't be read; the
switch's two gates and the refusal's exact words. `skills.remove`: a core
skill refused and left whole; a made-here skill removed, the reply the page
as it now is, and asked again, not there; an installed skill removed, and
one that does not load; an unknown name; every path trick (`..`, `/`, NUL,
a hidden name, 65 bytes, not a string) refused with the folder and the
folder beside it untouched; a link left as it is; a folder that can't be
changed leaving the skill whole; no helper, or one answering nonsense,
removing nothing; and off, `not on this lamp: skills.remove`. Each remove
goes through the manage helper's own code on a real Unix socket on a short
`/tmp` path. `tests/it/skills_contract.rs` pins the fields as sent, and
removes Desk tutor from a copy of `skills/` through `Real`, the
socket and the envelope. `skills.off` and `skills.on` (#2815): an installed
skill turned off, the page as it now is with it off and the off file
saying so, then on again; Night sleep, granted a core operation, offered
no switch and refused with why; a name that is not a skill's
(`a_skill_is_turned_off_and_on_and_one_of_the_lamp_itself_is_refused`).

Changes after setup (#1959): the switch's two words; each kind refused as
one this lamp lacks without it, `device.rename` and `control.set` included; each kind's line for
the helper; `control.set`'s one boolean `on`, its ack and its result; the ack `starting` within 100 ms while a stand-in helper takes
300 ms, then its result; a refusal, a helper not running and one that never
answers; through the test broker, `starting` then `success` on `fd_channel`;
and `host.device_name` from the helper's file, the host's name without one.

`tests/it/app_contract.rs` holds the fields the Autonomous app's device page
reads, by name and type (Fourth on #1396): `versions.firmware`,
`network.private_ip` and `host.hostname` of `system.info`; `volume`, `raw`
and `max_volume` of `volume.get` and `volume.set`; `muted`,
`hw_switch_muted` and `available` of `mic.get`. Each is checked in the real answer, as sent.
`mic_get_says_who_muted_the_lamp_only_while_muted` says each `muted_by` from
a `voice/mute` on the bus, none while listening, and none from a voice
before the field but a sleep's `reason`.
The app reads them leniently, so a renamed or retyped field would otherwise
go blank on its page unnoticed. `hw_switch_muted` is null while nothing reads
the switch (the app takes that as not known, so not blocked by the switch), and `versions.openclaw` and `versions.openclaw_detected` stay out
of the reply: only V1's "Starting" rule waits for them.
