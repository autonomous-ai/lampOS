# Bringing up Intern on a Raspberry Pi 5

[Tiếng Việt](vi/bring-up.md) · [Profile](../robot.toml) · [Safety](../SAFETY.md)

This is a bench plan. No Intern was tested. The name `intern-v2` on the
[v1 branch](https://github.com/autonomous-ai/physical-ai/tree/40fce18/robots/intern-v2)
refers to the older stack. Its README mentions vision, its ROBOT.md says no
camera, and the [Pi 5 image guide](https://github.com/autonomous-ai/physical-ai/blob/40fce18/scripts/imager/build-pi5-intern-v2.md)
also covers early `PI5_NO_AUDIO=1` units. Check the hardware before installation.

## What runs

| Part | OS v2 program and limits |
| --- | --- |
| Text and tasks | [lamp-tasks](../../../os/crates/tasks/src/main.rs) reads the OpenClaw preference. Provision the engine and its gateway separately. No Telegram, Slack or Discord account is connected by this profile. |
| Microphone and speaker | `lamp-voice` handles conversation and playback. ALSA routing and provider setup are required. |
| Room sound | [lamp-ears](../../../os/crates/ears/src/main.rs) reports level and sudden sounds. With no slide, sound classification needs separate consent. There is no generic sensing part. |
| Camera | [lamp-eyes](../../../os/crates/eyes/src/main.rs) runs `rpicam-vid` for CSI under Voice's camera permit. CSI is an assumption. For a camera-less unit omit the entire eyes table. For USB, replace the driver with the verified `usb` vendor and product IDs. |
| Button and mute | v1 lists GPIO chip 0 line 17. No verified Intern pin map for `lamp-controls`. Omit physical controls. A software privacy publisher is still needed. |
| Ring | v1 presets specify 16 pixels. The [Pi 5 driver](https://github.com/autonomous-ai/physical-ai/blob/40fce18/hal/drivers/rgb/rgb_service.py) describes SPI0.0. Voice's [ring worker transport](../../../os/crates/ring/src/linux.rs) opens SPI3.0. Leave light and `lamp-expression` out pending a compatible driver and brightness checks. |
| Other hardware | No motion or display. Omit `lamp-body`. No confirmed air sensor for `lamp-air`. v1 music, Bluetooth and Buddy routes have no equivalent declarations here. |

## Preserve the person's work first

1. Stop new jobs and record any pending deliveries. Keep the original storage
   intact, offline and protected as the rollback copy. Work on separate media.
   Never run both installations against the same accounts at once.
2. Inventory the active agent and channels with the owner. The [v1 file list](https://github.com/autonomous-ai/physical-ai/blob/40fce18/docs/developer-guide.md)
   places device, network, model and channel settings in `/root/config/config.json`.
   Keep credentials on the original. Reauthorize accounts privately. The
   [updater](../../../os/crates/update/src/install.rs) can read an existing v1
   device key in place. A fresh card needs provisioning.
3. Copy approved, non-secret work from `/root/.openclaw/workspace/` to private
   staging on the new media. Include project files, USER.md, MEMORY.md, daily
   notes, custom instructions and skills. Check the actual workspace if another
   agent was active. Preserve relevant [session history](https://github.com/autonomous-ai/physical-ai/blob/40fce18/docs/agent-compaction.md)
   under `/root/.openclaw/agents/main/sessions/` and per-person metadata,
   preferences and logs under `/root/local/users/` only with consent. Keep
   sensitive originals offline. Review pairings, reminders and recurring jobs.
4. Compare file counts and checksums privately. Merge reviewed work into the
   [task workspace](../../../os/crates/tasks/src/runtime.rs) under the service
   account's `~/harnesses/lamp-tasks/lamp`. Keep v2's generated guidance and
   `/var/lib/lampos-openclaw/state` intact. No automatic import of sessions,
   people or schedules was verified. Recreate approved jobs once, verify a
   familiar project and a private text reply with the owner, and retain v1.
   To roll back, stop v2 before returning to the old media.

## Stage the installation

Use fresh Raspberry Pi OS Lite Trixie arm64 with systemd, ALSA tools, tar,
zstd and space for the release and models. From a trusted checkout check
`dpkg --print-architecture`, `arecord -l`, `aplay -l` and, with permission,
`/usr/bin/rpicam-vid --list-cameras`. Stop here if audio is absent or the
camera differs from the profile. Voice is required.

Follow the [Reachy installer](../../reachy-mini/install.sh) for the signed
update flow only. Its daemon and media handover are specific to Reachy.
Use a trusted arm64 updater with `--robot`, a matching signed channel with
part-aware units and rpicam support, and an independently supplied public key.
On reinstall stop `lampos.target` first and verify the installed key and robot
identity match. The example assumes a fresh system and mounted release files.

```sh
sudo install -d /etc/lampOS/update
sudo install -m 644 /mnt/trust/key.pub /etc/lampOS/update/key.pub
sudo /mnt/build/lamp-update install --channel-url file:///mnt/channel/ \
  --key-file /etc/lampOS/update/key.pub --setup off \
  --robot "$PWD/robots/intern/robot.toml"
cmp robots/intern/robot.toml /etc/lampOS/robot.toml
cmp robots/intern/ROBOT.md /etc/lampOS/ROBOT.md
ls -l /etc/lampOS/parts/
```

Expect only empty `ears`, `eyes` and `voice` markers. **Keep the target stopped**
until the following host configuration exists. This folder supplies no installer
or service overrides.

- Map `device_micro1` and `device_micro2` to shared capture and
  `device_speaker` to playback. Adapt the [ALSA example](../../reachy-mini/reachy/asound.conf)
  to measured devices and formats. Clear the Lamp mixer pre-command for Ears.
- If there is no slide, adapt the [pinless publisher](../../reachy-mini/reachy/lampos-reachy-privacy.service)
  and [dependencies](../../../os/deploy/robots/reachy-mini/privacy.conf) for Intern.
  Remove Reachy paths and conditions. Set `LAMP_PRIVACY_CONTROLS=no-slide`
  on the publisher, Voice and Ears. Keep the persistent mute record and require
  fresh `controls/state` for Voice and a fresh Voice lease for Ears.
- Keep Lamp USB reset and NPU units inactive, unset `LAMP_EYES_NPU` for Eyes,
  and check that no Lamp-specific output is driven. Provision the owner,
  network, voice provider and agent separately. Never create the setup marker
  by hand.

## Check after provisioning

```sh
sudo systemctl daemon-reload
sudo test -f /var/lib/lampos-setup/done && sudo systemctl start lampos.target
sudo systemctl status lampos.target lamp-voice lamp-ears lamp-eyes lamp-tasks
sudo /opt/lampOS/selftest/current/lamp-selftest --check-parts --bus-root /run/lampos-bus
```

With consent, test text without spoken playback, a voice reply, a sound event
and a current view. Verify mute survives a service restart, loss of privacy
state closes capture and withdrawing the camera permit closes the camera.
If a check fails, stop with `sudo systemctl stop lampos.target` and investigate
locally. Passing the passive check alone proves none of these interactions.
