# Autonomous Intern

Intern is a small black pyramid with patterned sides and a translucent tip
that glows blue in the product photos. People usually text it to get work done.
It can also listen and speak. It has no moving body or display.

<p align="center">
  <img src="images/intern.webp" alt="Autonomous Intern" width="480">
</p>

This [OS v2 profile](robot.toml) targets a Raspberry Pi 5 with audio and a
CSI camera. It selects Voice, Ears and Eyes and keeps OpenClaw as the preferred
task agent. A chat account still needs a working connection.

**Status** — The profile passes the repository checks. The camera interface,
audio routing, privacy controls and end-to-end chat still need a bench test.
This profile cannot drive the tip light yet. Check the actual unit for
audio and a CSI camera before installing.

- [Pi 5 bring-up and migration](docs/bring-up.md) · [Tiếng Việt](docs/vi/bring-up.md)
- [Voice instructions](ROBOT.md) · [Safety](SAFETY.md) · [Character](SOUL.md)
