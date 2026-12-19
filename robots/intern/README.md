# Autonomous Intern 2

[Intern 2](https://www.autonomous.ai/intern) is a desktop pyramid with a
glowing tip. People text it through Telegram, Slack, Discord or iMessage,
talk to it, or check work in the web dashboard.

<p align="center">
  <img src="images/intern.webp" alt="Black Intern 2 pyramid with a glowing blue tip" width="480">
</p>

## Product hardware

| Component | Specification |
| --- | --- |
| Size | 4.7 × 4.7 × 4.7 inches |
| Board | Orange Pi 4 Pro, eight cores (2 Cortex-A76 and 6 Cortex-A55), up to 2.0 GHz |
| Memory and storage | 6 GB LPDDR5, 64 GB storage with up to 256 GB expansion |
| Audio | Dual microphones with pickup up to 3 m, 5 W speaker |
| Power and connectivity | USB-C (5 V, 5 A), Wi-Fi 6, Bluetooth 5.4 |

The [product page](https://www.autonomous.ai/intern) lists Hermes and OpenClaw
as preloaded on the standard edition. The Developer edition comes ready for
Claude Code and supports installing Codex and OpenCode.

## Runs PhysicalAI

Since Thursday 17 December 2026 an office Intern 2 on Orange Pi 4 Pro runs
signed build 21827 beside its first-generation software. From a laptop on the
same network:

- `pai say --robot <intern> "…"` speaks through its speaker. The first try was
  dropped as `user_interrupted`, because room sound counted as someone
  talking; the retry spoke.
- Voice listens on the USB microphone. Ears reports room level from the
  onboard one. Both use the robot's existing ALSA names unchanged.
- Voice drives the tip light over SPI during turns. The log shows it; the
  pixel count (16 on Intern, 32 in the encoder) is still open.
- `pai hello <intern>` connects but fails with "body/mood failed: no such
  socket": the bridge lists body services on a robot with no body, so the CLI
  tries to nod (fix: #11450).

Name the robot in both commands, with the same address: without it, `pai` may
pick a simulator or another saved robot.

Still to confirm: a full spoken exchange with a person in the room, the
buttons (no controls part yet), and text channels and tasks. The steps that
worked are in [bring-up](docs/bring-up.md#first-run-on-a-real-intern-2).

## OS v2 port

The [profile](robot.toml) declares Voice and Ears and prefers OpenClaw for
tasks. It does not install agents, connect accounts or supply the dashboard.
No camera is documented for Intern 2. The microphone privacy publisher and the
light's pixel count are not yet in this folder.

- [Orange Pi 4 Pro bring-up, older Pi 5 and migration](docs/bring-up.md) · [Tiếng Việt](docs/vi/bring-up.md)
- [Voice instructions](ROBOT.md) · [Safety](SAFETY.md) · [Character](SOUL.md)
