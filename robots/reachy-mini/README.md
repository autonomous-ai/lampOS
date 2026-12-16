# Reachy Mini

The [PhysicalAI profile](robot.toml) for Reachy Mini Wireless uses Pollen’s
local daemon to drive the head and antennas. The [body process](body/README.md)
responds to voice, face and gesture events on the [OS bus](../../os/docs/bus.md).

<p align="center">
  <img src="images/reachy-icon.svg" alt="Reachy Mini" width="480"><br>
  <sub><code>images/reachy-icon.svg</code> is Pollen Robotics' artwork, used with attribution; not covered by this repo's license.</sub>
</p>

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
