# Developer kit product lifecycle

The app's existing developer setting, control.set, controls the bridge on
port 8765, camera/image publication and Tasks' think/fast socket together.
There is no new pairing or SDK dependency and no provider key in the bridge.
Kit implementation belongs under dev/: the bridge is in dev/bridge,
Mirror belongs in dev/mirror, and this product lifecycle helper is dev/product.
The first bridge cut is guarded by its product unit's exact LAMP_BRIDGE=on
ExecCondition; its command line also remains usable by hand.

The sole stored owner choice is
/etc/systemd/system/lamp-control.service.d/developer.conf. While enabled,
its fixed content sets LAMP_CONTROL, LAMP_BRIDGE, LAMP_EYES_CAMERA_IMAGE and
LAMP_TASKS_THINK to on. The bridge, eyes and tasks units read that same file
through their developer-kit.conf symlinks. These links are permanent product
wiring, not independently stored choices. A missing choice leaves every kit
flag off. An unknown local setting is refused instead of overwritten. A conflicting
shared drop-in is preserved, its reader is stopped, and closure stays pending
until that conflict is resolved.

A product change holds the updater lock before writing and through service
changes. It stops the bridge first, commits one atomic owner file, reloads
systemd, restarts previously active Eyes and Tasks, restarts Control, and starts Bridge last
when enabling. A repeated successful On restarts nothing. An Off always stops
a stray bridge, removes the owner and local-agent choices, and restarts only
readers whose enabled configuration changed. Control keeps serving its local
product sockets with the network developer door closed. The independent dev
monitor setting is unchanged.

The helper reports success only after applying the group. The normal change
latency target is below 10 seconds; physical timing remains unmeasured. Cloud
waits up to 120 seconds for control.set; timeout is failure, never success. A failed apply
removes the enabled choice and attempts every closure; a reader whose off
restart fails is stopped. It reports refusal and retains developer.pending
beside developer.conf, so a retry or the next updater round completes closure.
Before any stop, including an already-Off stray bridge, the marker is written
and synced. It records which Eyes/Tasks readers were active before the change;
On, Off and updater recovery restart those readers even if a failed transition
left them inactive. Readers already inactive without recovery debt stay inactive.
A failed state query refuses before changing services. The marker is cleared
only after restoration and the requested group change both succeed.
A failure never claims a closed or ready kit. A cut while a request is pending
is not an acknowledged setting change. The marker is removed on success and
wiped on reset. Reset stops lampos.target, including the bridge; shared links
without their target enable nothing at the next boot or setup in place.

The unit owns StateDirectory=lampos-bridge (0700) and sets
LAMP_BRIDGE_APPS=/var/lib/lampos-bridge/apps for developer-deployed programs.
Systemd makes that directory writable under ProtectSystem=strict. Reset wipes
the whole /var/lib/lampos-bridge store after stopping the target. App deployment
and supervision are a separate bridge implementation, not proven by this unit.

Skills from the kit: while the kit is on, the skills manage helper also takes
the bridge's three kit requests (install_kit, list_kit, remove_kit). It reads
the kit's own flag, /etc/lampOS/kit/on (root's, set by lamp-setup kit on), at
each request and refuses them while it is off; lamp-control's developer.conf,
the app's Connect SDK, is never read for it, so turning Connect SDK on or off
changes nothing for the kit. The bridge stages each package in
/var/lib/lampos-bridge/skills. The kit turned on is the owner's yes to what a
kit skill asks, its camera yes included, kept as the app keeps it. Kit skills
stay installed and keep running when the kit goes off; the app removes them,
as lm skill rm does while it is on.
docs/skills.md, "Skills pushed from the developer kit", has the rules.

Updater level 14 is required for bridge-bearing product releases: an older
updater's compiled product list does not contain the bridge. It must climb
before switching parts. Install and upgrade create the shared wiring and
migrate the previous fixed developer On text, so an already-enabled lamp does
not require a toggle. The camera and Tasks product units explicitly default
their new flags to off; their changed units are restarted in the ordinary
update transaction. Rollback preserves the owner's choice, and old binaries
ignore new environment flags. Install itself retains its starts-nothing rule.

The physical privacy switch, software mute, camera permits and local actuator
safety remain authoritative. Developer mode grants no camera permit and opens
no second camera owner. The camera implementation and Tasks think endpoint
are separate cuts: environment derivation is tested here, and on-device
publication, socket readiness, latency and privacy revocation need those cuts
and a device check. The bridge's first cut does not implement --version; its
binary-version/UNKNOWN handling in new build tooling is not inferred here.

Current service boundary: memory/call is explicitly refused by the bridge;
its underlying 0600 socket belongs to lampos-memory. Adding a group
alone does not solve that mode. This patch does not change memory permissions;
the first builder owns its explicit serviceCallFailure refusal for this cut
(#9419, 2 December 21:25). A developer-only memory hook is deferred until after
the hackathon. Do not count memory/call as an integrated passing service.
