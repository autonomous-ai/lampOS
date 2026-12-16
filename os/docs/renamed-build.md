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

## Check an updater-only handover in a disposable guest

Start with the legacy product and real Hermes and OpenClaw installations. Let the old updater finish its first round and wait for the installer to exit. From the repository root inside the guest, save a baseline outside the measured folders.

```sh
python3 -B os/tools/agent_update_bench.py / > /var/tmp/agents-before.json
```

Repeat this comparison against that same baseline after the updater confirms itself and after its first service round, once the installer is idle.

Set SEQUENCE to the candidate’s signed release number. Check again after restarting the updater. The check requires a matching `self-confirmed-sequence` and no pending `self.json`. The original 21233 updater omits the sequence from its pending record, so use the shipped binary for this test.

```sh
python3 -B os/tools/agent_update_bench.py / --compare /var/tmp/agents-before.json --expect-confirmed "$SEQUENCE"
```

Any difference fails the check. It compares file contents, link targets, ownership and modes under the system unit directory, local launchers and both helper directories, plus install records and queued requests. It includes the recovery executable. Separately verify the running updater hash, unchanged product sequence and absence of a new harness start in the journal. Unchanged files alone cannot prove the new updater ran.
