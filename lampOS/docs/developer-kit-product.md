# Developer kit product lifecycle

The app's existing **Connect SDK** setting (`control.set`) is the kit switch.
Turn it on to start Bridge; turn it off to stop Bridge. There is no new app
row, pairing step, or user SSH command. Organisers can additionally use root's
`lamp-setup kit on|off`; it changes the same setting, not an override.
A simulated lamp has no such setting: the one-line simulator starts with the kit on.

The sole stored choice is
`/etc/systemd/system/lamp-control.service.d/developer.conf`, containing exactly
`[Service]\nEnvironment=LAMP_CONTROL=on\n`. The shared `lamp_msgs::kit::on()`
checks this one file: root-owned, regular, mode0644, in a root-owned0755
folder, with a non-writable traversable systemd parent. Missing, unreadable,
symlinked, wrong-owner/mode or malformed settings fail closed.
`lamp_update::developer::on()` uses the same check. The former
`/etc/lampOS/kit/on` and environment opt-ins no longer enable the kit.

With the kit installed, the app and organiser command enter the same
updater-locked transition before reporting success. It stops Bridge first,
atomically writes/removes developer.conf, reloads systemd, restores previously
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

`lamp-setup kit check` is read-only and needs no root. Bridge runs as `lampos`
in `lampos-parts.slice`; its condition names developer.conf and its
`ExecCondition=/opt/lampOS/setup/current/lamp-setup kit check` verifies content
and metadata, so presence alone is insufficient. No provider key or privileged
Bridge execution is added.

Bridge runs what anyone on the lamp's network deploys as `lampos`, the user
other parts run as, so its unit hides the paths of every other part's state,
settings and credentials (`InaccessiblePaths=`): each product unit's state,
settings, private runtime folders, credentials and writable paths, the private
tmpfiles folders, everything the reset wipes, and the agents' homes and keys.
It keeps the bus, the sockets its services call, the eyes' sight file, its own
store, the lamp's skills folders (read only) and developer.conf. Bridge and its apps
together share `MemoryMax=1G`, `TasksMax=512`, `CPUQuota=200%` and Unix
and IP sockets only, with the kernel's modules, control groups and clock
protected. The updater crate's test
`the_bridge_reaches_no_other_parts_state_config_or_credentials` fails when
another product unit's direct path is left reachable. `OOMPolicy=continue`
leaves surviving processes running after an OOM kill; it does not choose the
victim or give each app a separate memory budget.

Direct-path mount restrictions alone do not isolate another process running
as `lampos`: `/proc/<pid>/root` can expose its mount view. The product unit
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

Bridge's `lamp/socket` reaches only the kit's own stream sockets, the ones its
other services call (`voice/say`, `actions/call`, `skills/call`,
`schedule/call`, `eyes/who`, `tasks/call`, `think/fast`); any other path is
refused before it connects. Root's helper sockets (restart, Wi-Fi, own keys,
settings change and apps manage) are hidden from the unit too, and the updater
crate's test requires every product socket unit's listening path to be hidden
or kept for a reason. One is kept: the skills manage helper's
`/run/lampos-skills-manage`, which Bridge's `skills/push`, `skills/list` and
`skills/remove` ask. That helper takes only the kit's three requests from the
bridge, and only while Connect SDK is on (docs/skills.md, "Skills pushed from
the developer kit").

The eyes' who socket checks its caller the same way (eyes.md, "Who is
there", who may ask): it takes the bridge's `eyes/who`, and a `lamp/socket`
line to that socket, from `lamp-bridge.service` run as `lampos`, only while
Connect SDK is on (read at each request), and only the four requests the
kit documents: `remember` (its `one_face` form too, which only narrows how
the face is kept), `forget`, `list` and `who`. A program the kit
deploys runs in the bridge's unit and is taken as the bridge is. With the
kit off, or for any other request (a face from a photo and its questions,
the waiting names, a visitor's yes), the eyes answer `{"error":"authority"}`.
The eyes check only that the bridge asks, never who asked the bridge: while
the kit is on, anyone who reaches the bridge's port (8765, no pairing), or any
process on the lamp that can, may remember, forget, list and ask who through
it.

The existing recovery record is
`/etc/systemd/system/lamp-control.service.d/developer.pending`. It is synced
before any service stop and records only previously active Eyes/Tasks. A record
that is invalid or names an unknown reader is read as both Eyes and Tasks
stopped: the next transition restores both, rewrites the record and removes it
on success, so it never blocks the app, the CLI or recovery. Failed
transitions close the shared choice and local-agent door, attempt all reader
closures, and retain recovery debt. The next updater round attempts recovery
before fetching. If recovery fails, or before the normal rollback the record
cannot be read or a state query fails, the round closes only the kit: it
removes both choices and stops Bridge. Control reads the choices only when it
starts, and removed files prove nothing about a running Control (a restart and
stop that failed, or a cut before the reload, leave it holding them). So unless
that round's change left Control restarted after both were removed and
reloaded, the round reloads systemd and restarts Control without its network
door, keeping its local product sockets. Control is stopped only when that
closure cannot be confirmed (the reload fails or a choice cannot be removed),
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
under10s; actual systemd/lamp timing remains unmeasured here.

Install, upgrade and rollback preserve the existing Connect SDK choice. No
second setting is created or imported. Reconciliation removes only recognized
obsolete `developer-kit.conf -> ../lamp-control.service.d/developer.conf`
links; it creates none. Foreign wiring is preserved/refused, while other owned
links are still cleaned. Reload debt is written first; the installer itself
starts nothing. An already-enabled Connect SDK choice is read directly by the
new runtime and Bridge unit on their next start.

The combined product reset plan has 68 paths within the 96-path bound; it also
retains the whole-person-folder and Voice-mark cleanup from #9332. Its new
hash is registered while all previously shipped plan hashes remain accepted.

Reset stops `lampos.target`, including Bridge, then clears developer.conf,
developer.pending, the local-agent choice, the obsolete `/etc/lampOS/kit`
folder, and the entire
`/var/lib/lampos-bridge` application store. The Bridge unit creates its store
with `StateDirectory=lampos-bridge`, mode 0700, and sets
`LAMP_BRIDGE_APPS=/var/lib/lampos-bridge/apps`.

Bridge-bearing releases require updater level 14, since older compiled product
lists do not include Bridge. Kit implementation lives under `dev/`: `bridge`,
`mirror`, and this `product` lifecycle helper. Camera publication, Tasks'
think/fast endpoint, and the skills helper are separate implementation cuts;
they must use the shared Connect SDK check. Physical privacy, software mute,
camera permits, and actuator safety remain authoritative. This lifecycle does
not grant a camera permit or create a second camera owner.

Skills from the kit: while Connect SDK is on, the skills manage helper also
takes Bridge's three kit requests (install_kit, list_kit, remove_kit). It
checks `lamp_msgs::kit::on()` at each request and refuses them while the kit is
off. Bridge checks and packs a skill with exactly the environment of the
product's lamp-skills.service and stages each package in
/var/lib/lampos-bridge/skills. Kit skills stay installed and keep running when
the kit goes off; the app removes them, as `lm skill rm` does while it is on.
docs/skills.md, "Skills pushed from the developer kit", has the rules.

No device timing, publication, socket readiness, or privacy-revocation result is
claimed by host tests. The bridge's first cut does not implement `--version`.
`memory/call` remains explicitly refused; its 0600 socket belongs to
lampos-memory. This change neither alters memory permissions nor claims that
service as an integrated pass.

Diagnostic exports count omitted Bridge journal lines under `lamp-bridge` in
`left-out.json`, matching the product unit census. Their text remains omitted.
