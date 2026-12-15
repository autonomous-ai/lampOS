# Robot body file (schema 1)

Each robot supplies `robots/<id>/body.toml`. The installer can also use the
[standalone Lamp copy](../deploy/bodies/lamp/body.toml). Keep the two Lamp
files byte-identical. The copy allows a build with only the lampOS tree.
The v1 ROBOT.md remains the description and v1 contract.

Use `lamp_body_file::BodyFile::read_robot(dir)` on a robot directory.
It checks the directory name against the id (lowercase ASCII letters,
digits, hyphen and underscore, starting with a letter or digit).
`read(path)` reads a relocated file. `installed()` reads
`/etc/lampOS/body.toml` and returns None only for a missing file.
Use `parse(text)` when reading through a bounded file descriptor.

Provide integer schema 1, id, display name, parts and soul. Each lowercase
part in the array must have exactly one matching table. Empty tables use
defaults. Unknown fields, duplicate parts and tables for absent parts fail.
The table keys in the Lamp copy are the available settings. Air's bus number
is an unsigned byte. Light takes 1–159 pixels and a Linux SPI device path
such as `/dev/spidev3.0`. Other settings are nonblank strings.

Soul names a file beside the manifest. For new robots use a v2 instruction
file such as SOUL-v2.md, nonblank UTF-8 up to 16,384 bytes. Lamp retains
its existing camera-aware instructions and private overrides. Its SOUL.md
reference identifies the v1 source and is never substituted for those
instructions.
