# Robot file

Each robot supplies `robots/<id>/robot.toml`. The installer also carries the
[standalone Lamp copy](../deploy/robots/lamp/robot.toml). Keep the two Lamp
files byte-identical so a build from lampOS alone has the same defaults.

Use `lamp_robot_file::RobotFile::read_robot(dir)` on a robot directory.
It checks the directory name against the id (lowercase ASCII letters,
digits, hyphen and underscore, starting with a letter or digit).
`read(path)` reads a relocated file. `installed()` reads
`/etc/lampOS/robot.toml` and returns None only for a missing file.
Use `parse(text)` when reading through a bounded file descriptor.

Provide id, name, describe and a voice table. The optional schema number
defaults to 1. Describe the body to the brain in one or two sentences
(up to 512 characters). The robot supplies no separate persona file.

```toml
id = "desk-robot"
name = "Desk Robot"
describe = "You are a small robot sitting on a desk."
[voice]
```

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
