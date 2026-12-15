# Robot profiles

Each `robots/<id>/` directory contains two required files. The installer
also carries the [standalone Lamp defaults](../deploy/robots/lamp/robot.toml).
Keep each standalone file byte-identical to the corresponding Lamp source.

- `robot.toml` holds facts for programs, up to 65,536 UTF-8 bytes. Provide
  id, name and a voice table. The optional schema number defaults to 1.
- `ROBOT.md` tells the brain who the robot is and how it behaves. Refer
  to `robot.toml` by that literal filename for hardware and limits. Keep
  the facts in one place. A hand-written parts list can drift.

The words must be nonblank, NUL-free UTF-8. Count every byte, including
whitespace and the pointer, toward the 4,096-byte maximum. This leaves
12,288 of the 16,384 bytes available to the voice instruction for the
generated parts list and runtime additions. Oversized files fail validation.

For example, a small desktop robot could have this `robot.toml`

```toml
id = "desk-robot"
name = "Desk Robot"
[voice]
```

Its `ROBOT.md` might read “You are a small robot sitting on a desk.
See robot.toml for my parts.”

Use `lamp_robot_file::RobotFile::read_robot(dir)` to check the pair and the
directory name against the id (lowercase ASCII letters, digits, hyphen and
underscore, starting with a letter or digit). `read(path)` takes the path
to a relocated TOML file and reads its sibling. `installed()` reads
`/etc/lampOS/robot.toml` and `/etc/lampOS/ROBOT.md`. Only a legacy
installation missing both returns None. An incomplete pair fails.
Use `parse(toml, words)` for already bounded inputs. The returned
`words` preserves the exact text. The old `describe` key is rejected.

Each part exists when its table exists. Empty tables use defaults. The Lamp
copy shows the device settings. Eyes also accepts a driver string and body
accepts a program path. The reader never launches programs. Air's bus number
is an unsigned byte. Light takes 1–159 pixels and a Linux SPI device path
such as `/dev/spidev3.0`. Other settings are nonblank strings.

The optional `[limits]` table maps names to finite numbers. It adds no
hardware. Consumers define the units and enforce the limits.
Use `robot.has(Part::Eyes)` or iterate `robot.parts()` in canonical order.
Unknown fields, duplicate tables, a parts array or a soul reference fail.

## Default task agent

Reachy Mini prefers Codex. To set a preference, add this table at the top level.

```toml
[agent]
default = "codex"
```

The choices are `codex`, `claude`, `hermes` and `openclaw`. This table creates
no part marker and installs no software. At startup, lamp-tasks reads the
installed file. It honors an available agent chosen in the app first, then
the robot preference if eligible, then the existing build order. If the
file is missing or unreadable, the build order still applies after the app
choice. Lamp omits this table and keeps Hermes first. Restart lamp-tasks
after changing the file.
