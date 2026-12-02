# Developer kit product lifecycle

The kit is independent of the app's **Connect SDK** setting (`control.set`).
Connect SDK controls lamp-control's network door and local agent setting; it
does not enable, disable, restart, or recover the kit. An app row for the kit
is a later change. The existing developer/monitor settings are not reused.

The kit's sole stored choice is `/etc/lampOS/kit/on`: a regular file owned by
root, mode **0644**, containing exactly `on\n`. Its directory is root-owned
0755, so `lampos` can read the choice but cannot change it. Missing, unreadable,
symlinked, wrongly owned, wrongly permissioned, or malformed flags fail closed.
`lamp_update::developer::on() -> bool` reads only this flag and returns false
on any validation error. It never reads Connect SDK state or an environment
override. A root-owned invalid existing flag is refused when enabling, rather
than silently adopted.

Root changes the choice with `lamp-setup kit on` or `lamp-setup kit off`.
There is no alternate path argument and no kit operation on the app's change
socket. The command requires effective uid 0 before creating records or making
service changes, then holds the updater lock through the complete transition.
It stops Bridge, atomically writes or removes the flag, reloads systemd,
restarts previously active Eyes/Tasks, and starts Bridge last when enabling.
Control is never restarted by a kit change. Repeating a successful On does
nothing; Off always stops a stray Bridge.

`lamp-setup kit check` is read-only and does **not** require root. It returns
success only when `developer::on()` is true. The product Bridge unit runs as
`User=lampos`, with `ConditionPathExists=/etc/lampOS/kit/on` and
`ExecCondition=/opt/lampOS/setup/current/lamp-setup kit check`. Thus a flag's
mere presence is insufficient to start Bridge. The 0644 file and 0755 folder
allow this unprivileged check under `ProtectSystem=strict`; no root execution
prefix or write access is granted. Bridge has no provider key or pairing step.

Before stopping any service, the helper writes and syncs
`/etc/lampOS/kit/pending`, recording which Eyes/Tasks readers were active.
A failed apply removes the flag, attempts all closures, stops a reader whose
off restart fails, and retains debt. A retry or the next updater round recovers
closed before fetching an update. It restores only readers previously active
or already owed by the interrupted transition. A failed state query changes
neither services nor the flag. Success is reported only after restoration and
the requested transition; the marker is then removed. Physical transition
latency has not been measured; the target remains below 10 seconds.

Skills from the kit: while the kit is on, the skills manage helper also takes
the bridge's three kit requests (install_kit, list_kit, remove_kit). It reads
the kit's own flag, /etc/lampOS/kit/on (root's, set by lamp-setup kit on), at
each request with lamp_msgs::kit::on(), the reader developer::on() uses, and
refuses them while it is off; lamp-control's developer.conf,
the app's Connect SDK, is never read for it, so turning Connect SDK on or off
changes nothing for the kit. The bridge stages each package in
/var/lib/lampos-bridge/skills. The kit turned on is the owner's yes to what a
kit skill asks, its camera yes included, kept as the app keeps it. Kit skills
stay installed and keep running when the kit goes off; the app removes them,
as lm skill rm does while it is on.
docs/skills.md, "Skills pushed from the developer kit", has the rules.

Install, upgrade, and rollback never create a kit flag or import an app choice.
They preserve an existing kit choice and remove only the recognized obsolete
`developer-kit.conf -> ../lamp-control.service.d/developer.conf` links.
No new shared drop-in links are created, including during activation. Foreign
drop-ins are preserved and refused, with every other owned link still cleaned.
The installer records reload debt before cleanup and retains its starts-nothing
rule. Legacy Connect SDK drop-in contents are left alone.

The original dangling-link failure was a filesystem-consumer failure. In
systemd v252, the [drop-in loader](https://github.com/systemd/systemd/blob/v252/src/core/load-dropin.c#L90-L110)
calls [config_parse](https://github.com/systemd/systemd/blob/v252/src/shared/conf-parser.c#L271-L284),
which logs ENOENT at debug level and returns zero. A dangling .conf link adds
no settings and does not itself fail unit loading. The new lifecycle removes
that dependency entirely rather than relying on missing-target behavior.

Reset stops `lampos.target`, including Bridge, then clears `/etc/lampOS/kit`
(flag, pending marker, and interrupted-write temporaries) and the entire
`/var/lib/lampos-bridge` application store. The Bridge unit creates its store
with `StateDirectory=lampos-bridge`, mode 0700, and sets
`LAMP_BRIDGE_APPS=/var/lib/lampos-bridge/apps`.

Bridge-bearing releases require updater level 14, since older compiled product
lists do not include Bridge. Kit implementation lives under `dev/`: `bridge`,
`mirror`, and this `product` lifecycle helper. Camera publication, Tasks'
think/fast endpoint, and the skills helper are separate implementation cuts;
they must use the independent kit choice. Physical privacy, software mute,
camera permits, and actuator safety remain authoritative. This lifecycle does
not grant a camera permit or create a second camera owner.

No device timing, publication, socket readiness, or privacy-revocation result is
claimed by host tests. The bridge's first cut does not implement `--version`.
`memory/call` remains explicitly refused; its 0600 socket belongs to
lampos-memory. This change neither alters memory permissions nor claims that
service as an integrated pass.
