# Reachy Mini

The [PhysicalAI profile](robot.toml) for Reachy Mini Wireless uses Pollen’s
local daemon to drive the head and antennas. The [body process](body/README.md)
responds to voice, face and gesture events on the [OS bus](../../os/docs/bus.md).

<p align="center">
  <img src="images/reachy-icon.svg" alt="Reachy Mini" width="480"><br>
  <sub><code>images/reachy-icon.svg</code> is Pollen Robotics' artwork, used with attribution; not covered by this repo's license.</sub>
</p>

## Runs PhysicalAI

Since Thursday 17 December 2026 the office Reachy Mini Wireless runs signed
build 21827 beside Pollen's own software. From a laptop on the same network:

- `pai hello <robot>` reaches it and it nods.
- `pai say --robot <robot> "…"` speaks through the robot's speaker.

Name the robot in both, with the same address: without it, `pai` may pick a
simulator or another saved robot.
- Voice, ears, eyes and body run with their own parts only. Pollen's daemon
  keeps the motors, and hands the camera and audio over and back.

Still to confirm: a full spoken exchange with a person in the room ("Hey Lamp,
…"), and the camera's view through `pai`. The first run needed a few fixes,
listed in the [installation guide](INSTALL.md#first-install-that-worked).

## Install

Follow the [Wireless installation guide](INSTALL.md) or [Tiếng Việt](INSTALL_vi.md).
Keep Pollen’s operating system and daemon. Never flash a lamp image onto this robot.
The installer requires a compatible ARM64 build, a signed channel and its public
key. The Lite model has no onboard computer for this installation.

## Set it up

Use the checks in [Install and check](INSTALL.md#install-and-check) to verify
the services and media handover. Review the [motion limits](SAFETY.md)
and give the robot room to move before testing it.

## For developers

- [Robot capabilities](ROBOT.md) and [character](SOUL.md)
- [Body implementation](body/main.py) and [motion code](body/motion.py)
- [Developer kit](../../sdk/README.md) and [system architecture](../../os/docs/architecture.md)
- [Earlier hardware measurements](docs/runtime.md#first-boot-recon-measured-2026-07-29) from the original Wireless prototype
