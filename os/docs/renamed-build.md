# New names on the lamp

18 December 2026 · [Tiếng Việt](vi/renamed-build_vi.md)

**If you use the lamp, nothing changes.** The lamp works as before and keeps its network name. You don’t need to rename anything.

## If you build for the lamp

Use the new names in new work. `pai` names the software, `robot` names the machine and `lamp` still names the product.

**For one release, every previously published name for a setting, topic, message type, script helper socket setting or agent tool keeps working.** Use this release to update your integrations. If your scripts start services or read files directly, update those commands and paths when you upgrade.

| Example | Previous name | New name |
| --- | --- | --- |
| Voice program | `lamp-voice` | `pai-voice` |
| Voice service | `lamp-voice.service` | `pai-voice.service` |
| OpenClaw gateway service | `lamp-openclaw-gateway.service` | `pai-openclaw-gateway.service` |
| Programs | `/opt/lampOS` | `/opt/pai` |
| Configuration | `/etc/lampOS` | `/etc/pai` |
| Stored data | `/var/lib/lampOS` | `/var/lib/pai` |
| Bus setting | `LAMP_BUS_ROOT` | `PAI_BUS_ROOT` |
| Health topic | `lamp/health` | `robot/health` |
| Health message type | `lamp_msgs/Health` | `pai_msgs/Health` |
| Script helper control socket setting | `LAMP_CONTROL_SOCKET` | `PAI_CONTROL_SOCKET` |
| Agent tool for the light | `lamp_light` | `robot_light` |

For renamed environment settings, the `PAI_` value wins even when it’s empty. The program reads the `LAMP_` value only if the new name is absent.

In a skill script, call `await Lamp.local()` without a path. The lamp supplies both variable names for the same socket at `/run/pai-control/control.sock`. An explicit `path` overrides both settings. For one release, the old path `/run/lampos-control/control.sock` also points to that same socket inside a private skill run.

If you connect directly to the WebSocket bridge, send `X-PAI-Names: robot` to see the new names. Without that header you see the old names. Each topic appears once per connection.

The updater keeps its names and paths, including `lamp-update` and `/opt/lampOS/update`. Python scripts still use `import lampos`.

The offline copy preserves relative links inside Codex, Claude, OpenClaw,
Hermes and Tasks. The updater checks the complete chain without following
links on disk. An absolute link inside the original Hermes home is rewritten
relative to the copied home. No copy can point back into the backup.
A loop, escape, different owner or SELinux label, or an unsupported link
attribute stops the switch. Other private stores still reject symbolic links.

Only Hermes can contain hard-linked regular files. Every name of the inode
must appear inside the same store. The updater copies the file once and
recreates the other names from that private copy. The original and copied
groups share no inode. Verification checks the group membership as well
as the bytes. A missing alias or a link between withdrawal slots blocks
the operation.

## First switch on an installed lamp

The updater's migration job owns the lock and authorization. Its host adapter
accepts the reviewed 21233 and 21434 lamp profiles after setup. It records the
enabled units and exact versions of installed gateway units and helper scripts.
An edited unit, an unknown wrapper or an occupied destination stops the switch.
It never runs an agent installer.

With writers stopped, the job checks signed binaries and their companion files,
preserves the old boot rules and wrappers, and translates the two Control
drop-ins to the new variable and socket names. The updater's own unit, release
selection and recovery files stay in place. Device health requires the real
product units and a fresh health report. An explicit SDK Off can leave the
bridge inactive. For each gateway enabled before the switch, the job
checks the new activation link, exact unit, running process and local endpoint.
Hermes must return HTTP 200 on its health endpoint and OpenClaw must accept
a loopback connection on port 18789. Disabled gateways need not run.

Recovery uses the saved baseline under the same lock. It withdraws the staged
programs, restores the old settings and wrappers, then checks the original
unit inventory and activation links. A changed file stops automatic recovery
for inspection. Do not edit a receipt or clear a barrier by hand.

Before copying programs, the job reserves a private directory for the signed
build and records the device and inode of each empty file. Rollback checks
the remaining entries before removing them. It can resume after another cut.
A retry copies the programs again and checks them against the manifest.
For settings and launchers the job removes a temporary file only at a
reserved path with the expected owner, permissions and byte prefix. It
removes a settings directory only if it was absent before the switch and
is empty. Unknown entries or replaced program files require inspection.

Before copying or reversing the switch, the job installs the barrier,
stops activation sources and lists loaded services. It stops running and
transitioning instances of the reviewed templates under both sets of names,
including apps and accepted skill requests. It checks each instance's
identity, state and both process IDs, then lists services again. Unknown
active product instances, missing evidence or a late writer leave the
barrier in place. Errors omit instance names.
