# Developer kit product lifecycle

On macOS and Linux, `sdk/start.sh` installs the CLI and lists nearby robots by name. It leaves selection, gestures and simulator startup to you. Run `pai use lamp-1a2b` with the name on your label, or try `pai sim --background` and `pai mirror`. If the current terminal cannot find the installed CLI or finds another copy first, the installer prints a PATH command on its own line. When discovery finds no robots, the simulator commands follow the empty result directly.

After setup the robot serves the public SDK on port 8765 on its own network.
Any computer on that network can use the SDK and deploy programs without a
pairing code, approval or an app step. Use a trusted network. Run `pai robots`
and `pai doctor` from a computer on it. The separate TLS listener on port 7731
also starts by default and still requires pairing and grants.

Bridge checks the same local routes as Control before serving HTTP or
upgrading a WebSocket. It accepts loopback and peers directly connected
over physical Ethernet or Wi-Fi. A private address alone is insufficient.
Browser origin checks still apply.

The app's **Connect SDK** switch (`control.set`) closes or reopens both
network listeners. Root's `pai-setup kit off` and `pai-setup kit on` change
the same choice. The one-line simulator starts with the kit on.

The sole stored choice is `/etc/systemd/system/pai-control.service.d/developer.conf`.
A fresh installation defaults to On when the trusted settings path has no file.
During migration from 21233 or 21434, the old missing flag means Off.
Those versions stored Off by deleting the file. Migration records that
absence and writes an explicit Off before the Bridge can start. It also
preserves an existing On. Undo withdraws the matching migrated choice and
restores the original file or its absence.
If `developer.pending` exists but the choice is missing, access stays closed
during recovery. An explicit Off is `[Service]\nEnvironment=PAI_CONTROL=off\n`.
The original `[Service]\nEnvironment=PAI_CONTROL=on\n` remains valid.
`pai_msgs::kit::on()` validates the file when present. It must be a root-owned
regular file with mode 0644 in a root-owned 0755 directory under a traversable
systemd parent that only root can write. Unreadable, symlinked, malformed
or untrusted settings deny access. `pai_update::developer::on()` uses the
same check. Neither `/etc/pai/kit/on` nor an environment variable overrides it.

With the kit installed, the app and organiser command enter the same
updater-locked transition before reporting success. It stops Bridge first,
atomically saves the choice in `developer.conf`, reloads systemd, restores previously
active Eyes/Tasks, restarts Control, and starts Bridge last for On. Off also
removes the local-agent drop-in, as Connect SDK did before. Control keeps its
product-local sockets with the network door shut. Repeated On makes no changes
when Bridge is already running; a stopped Bridge is brought back. Off always
stops a stray Bridge. Before kit installation, the app keeps its existing
Control-only path. Both app On and Off acquire the updater lock before
checking installation, and keep it through any legacy write/restart. A kit
installed while a request waits is therefore handled by the kit transition;
an updater holding the lock past 8 s refuses the request without mutation.
The organiser command still requires effective uid0 before
any write and exposes no alternate path argument.

`pai-setup kit check` is read-only and needs no root. Bridge runs as `pai`
in `pai-parts.slice`. Its unit requires `/var/lib/pai-setup/done` and runs
`ExecCondition=/opt/pai/setup/current/pai-setup kit check` to check the
effective choice before startup. The unit does not require a settings file.

Bridge runs what anyone on the lamp's network deploys as `pai`, the user
other parts run as, so its unit hides the paths of every other part's state,
settings and credentials (`InaccessiblePaths=`): each product unit's state,
settings, private runtime folders, credentials and writable paths, the private
tmpfiles folders, everything the reset wipes, and the agents' homes and keys.
It keeps the bus, the sockets its services call, the eyes' `camera/image`
folder, its own store, the lamp's skills folders (read only) and developer.conf.

Since #10152 `camera/jpeg` is the eyes' newest `camera/image` frame, which
Bridge reads from `/run/pai-eyes-image/camera.jpg` with pai-control's
checks (the eyes' message, not expired, captured within 1 s, the file not a
link, at most 512 KiB, a whole sequential JPEG of the size its message says,
not replaced since) and sends as the camera made it, with no decode or
encode (1280 by 960 on the product), at most 5 a second, only while a client
subscribes. Scaling each frame to 320 across in libjpeg-turbo's DCT (p50 2.2
to 2.5 ms a frame on the builders' M1 Max, in 5,956 recorded frames:
`docs/verification/eyes-sight-gone-20261215/`, the path not taken) would have
cost about 5 to 6 points of a lamp core at 5 frames a second, an estimate from
#10547's lamp check, where halving each frame in pai-control cost 41.5% of a
core against 7.0% passed through (about 15 ms a frame, some 5 times the Mac's
time). What developers get instead: frames of about 104 to 136 kB (the means
of two recordings, `docs/verification/control-camera-topic-20261214/`), where
320 across was 11 to 17.5 kB, so about 0.7 to 0.9 MB/s of base64 to their
computer at 5 a second; `lamp.thumbnail` decodes more data, so it costs more on
their side; an agent's `"picture": true` gets the full frame. What it costs in
privacy: the unit no longer hides that folder. It runs as `pai` and, while
Connect SDK is on, runs programs anyone on the lamp's network deploys, so it
can read every camera frame the eyes write while the camera is open, at full
size, where before it could read only the eyes' 320-across still. Bridge sends
what any such program could read anyway.

The PM ruled yes to that (Queue/PR comment c7719145864, ruling 2: the kit is
open on the local network and Connect SDK is its only switch), with three
conditions Bridge holds at every look of the camera, in this order
(`sdk/bridge/src/feeds.rs`; the unit's comment names their tests):

- **The kit on.** Asked before anything else: the Connect SDK switch,
  checked by `pai_msgs::kit` exactly as in Control and Setup. Off, Bridge
  reads nothing (neither `camera/image`'s
  message nor its file), sends nothing and asks no mark. A simulator names its
  own switch with `--kit-flag FILE` (a file of Bridge's own user, as pai-sim
  writes it for its pai-control); the product's unit never passes it.
- **Not private**, as pai-control judges it: the kept `voice/privacy` lease
  saying capture is not permitted or the switch is closed, or said 1 s ago or
  more (a stalled voice), is private. Bridge then reads and sends nothing and
  stops renewing the ring's mark. A lamp that never said a lease (no privacy
  worker) is not private.
- **The ring shows the camera in use** while any client reads, as for a
  computer's camera stream: Bridge asks `light/mark` (kind `camera`, claim
  source `bridge:camera`, priority skill, 2 s ahead) each second while a
  client is subscribed to `camera/jpeg`, and reads and sends a frame only
  within 1 s of the ring's `light/mark_drawn` for `bridge:camera`. It fails
  closed: the first second is held back while the ring starts drawing, and a
  ring that never says it drew the mark leaves the camera unread while Bridge
  keeps asking. When the last client lets go the mark lapses within 2 s.

Bridge and its apps
together share `MemoryMax=1G`, `TasksMax=512`, `CPUQuota=200%` and Unix
and IP sockets only, with the kernel's modules, control groups and clock
protected. The updater crate's test
`the_bridge_reaches_no_other_parts_state_config_or_credentials` fails when
another product unit's direct path is left reachable. `OOMPolicy=continue`
leaves surviving processes running after an OOM kill; it does not choose the
victim or give each app a separate memory budget.

Direct-path mount restrictions alone do not isolate another process running
as `pai`: `/proc/<pid>/root` can expose its mount view. The product unit
therefore gives Bridge `--app-namespaces`: each deployed program runs in its
own user, mount and PID namespaces with a private `/proc`, using util-linux's
`unshare` as the lamp's agents do. IDs map to themselves; the program keeps
its network, Bridge and own-folder access, while `/proc` lists only its own
processes. The bootstrap forwards stopping signals and reports signal N as
exit status 128 + N, which Bridge translates back to signal N. The option is
off by default off-lamp; a requested namespace that cannot be created never
falls back to an unisolated program.

`RestrictSUIDSGID` is omitted because bus-topic folders need their set-group-ID
bit. `ProtectKernelTunables` is omitted because its `/proc` mounts can prevent
an unprivileged user namespace from mounting its private `/proc`.

Bridge's `robot/socket` reaches only the kit's own stream sockets, the ones its
other services call (`voice/say`, `actions/call`, `skills/call`,
`schedule/call`, `eyes/who`, `tasks/call`, `think/fast`); any other path is
refused before it connects. Root's helper sockets (restart, Wi-Fi, own keys,
settings change and apps manage) are hidden from the unit too, and the updater
crate's test requires every product socket unit's listening path to be hidden
or kept for a reason. One is kept: the skills manage helper's
`/run/pai-skills-manage`, which Bridge's `skills/push`, `skills/list` and
`skills/remove` ask. That helper takes only the kit's three requests from the
bridge, and only while Connect SDK is on (docs/skills.md, "Skills pushed from
the developer kit").

The eyes check their caller the same way (eyes.md, "Who is
there", who may ask): they take the bridge's `eyes/who`, a call on the bus's
`eyes/who` (#10152), and a `robot/socket` line to their who socket, from
`pai-bridge.service` run as `pai`, only while
Connect SDK is on (read at each request), and only the four requests the
kit documents: `remember` (its `one_face` form too, which only narrows how
the face is kept), `forget`, `list` and `who`. A program the kit
deploys runs in the bridge's unit and is taken as the bridge is. With the
kit off, or for any other request (a face from a photo and its questions,
the waiting names, a visitor's yes, who is known and a check of a yes to
being named, #10152), the eyes answer `{"error":"authority"}`.
The eyes check only that the bridge asks, never who asked the bridge: while
the kit is on, anyone who reaches the bridge's port (8765, no pairing), or any
process on the lamp that can, may remember, forget, list and ask who through
it.

The existing recovery record is
`/etc/systemd/system/pai-control.service.d/developer.pending`. It is synced
before any service stop and records only previously active Eyes/Tasks. A record
that is invalid or names an unknown reader is read as both Eyes and Tasks
stopped: the next transition restores both, rewrites the record and removes it
on success, so it never blocks the app, the CLI or recovery. Failed
transitions close the shared choice and local-agent door, attempt all reader
closures, and retain recovery debt. The next updater round attempts recovery
before fetching. If recovery fails, or before the normal rollback the record
cannot be read or a state query fails, the round closes only the kit: it
records Off, removes the local-agent choice and stops Bridge. Control reads
these choices at startup. A change on disk alone cannot close a running
listener. Unless Control already restarted with the new settings in this
round, the updater reloads systemd and restarts Control without its network
listener, keeping local product sockets. Control stops only when closure
cannot be confirmed (for example, a reload failure),
and a later round starts it again. Eyes and Tasks never read the choice from
their environment and are never stopped by this fallback, so a recovery that
keeps failing leaves Eyes, Tasks and Control running round after round. A part that a failed
transition's own rollback stopped comes back at the next successful recovery.
The round retains the debt, logs any incomplete closure, and continues fetching
and applying updates so a fixing build can arrive. Inactive readers are restarted only when the record contains their restoration
debt or an invalid record requires restoring both. A state-query failure in an
app/CLI transition changes nothing. Success is returned only after the requested transition;
the marker is then removed. Host fixtures cover On, Off, repeated live toggles,
locking and failure recovery. The request-to-completed-transition target is
under 10 s; actual systemd/lamp timing remains unmeasured here.

Install, upgrade and rollback preserve explicit Connect SDK choices. No
second setting is created or imported. Reconciliation removes only recognized
obsolete `developer-kit.conf -> ../pai-control.service.d/developer.conf`
links; it creates none. Foreign wiring is preserved/refused, while other owned
links are still cleaned. Reload debt is written first; the installer itself
starts nothing. The runtime and Bridge unit read the choice at next start.

The combined product reset plan has 68 paths within the 96-path bound; it also
retains the whole-person-folder and Voice-mark cleanup from #9332. Its new
hash is registered while all previously shipped plan hashes remain accepted.

Reset restores the default for the next setup. It stops `pai.target`,
including Bridge, then clears developer.conf,
developer.pending, the local-agent choice, the obsolete `/etc/pai/kit`
folder, and the entire
`/var/lib/pai-bridge` application store. The Bridge unit creates its store
with `StateDirectory=pai-bridge`, mode 0700, and sets
`PAI_BRIDGE_APPS=/var/lib/pai-bridge/apps`.

Bridge-bearing releases require updater level 14, since older compiled product
lists do not include Bridge. Kit implementation lives under `sdk/`: `bridge`,
`mirror`, and this `product` lifecycle helper. Camera publication, Tasks'
think/fast endpoint, and the skills helper are separate implementation cuts;
they must use the shared Connect SDK check. Physical privacy, software mute,
camera permits, and actuator safety remain authoritative. This lifecycle does
not grant a camera permit or create a second camera owner.

Skills from the kit: while Connect SDK is on, the skills manage helper also
takes Bridge's three kit requests (install_kit, list_kit, remove_kit). It
checks `pai_msgs::kit::on()` at each request and refuses them while the kit is
off. Bridge checks and packs a skill with exactly the environment of the
product's pai-skills.service and stages each package in
/var/lib/pai-bridge/skills. Kit skills stay installed and keep running when
the kit goes off; the app removes them, as `lm skill rm` does while it is on.
docs/skills.md, "Skills pushed from the developer kit", has the rules.

No device timing, publication, socket readiness, or privacy-revocation result is
claimed by host tests. The bridge's first cut does not implement `--version`.
`memory/call` remains explicitly refused; its 0600 socket belongs to
pai-memory. This change neither alters memory permissions nor claims that
service as an integrated pass.

Diagnostic exports count omitted Bridge journal lines under `pai-bridge` in
`left-out.json`, matching the product unit census. Their text remains omitted.
