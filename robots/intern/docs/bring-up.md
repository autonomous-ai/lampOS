# Bringing up Intern 2 on Orange Pi 4 Pro

[Tiếng Việt](vi/bring-up.md) · [Profile](../robot.toml) · [Safety](../SAFETY.md)

[Intern 2](https://www.autonomous.ai/intern) is a pyramid with a glowing tip,
dual microphones and a 5 W speaker. The plan below was first run on a unit on
17 December 2026: see [First run on a real Intern 2](#first-run-on-a-real-intern-2).

## First gap — the tip light

The [v1 board map](https://github.com/autonomous-ai/physical-ai/blob/40fce18/hal/board/boards.json)
puts the WS2812 light on `/dev/spidev3.0` for `orangepi_sun60`.
[Voice](../../../os/crates/ring/src/linux.rs) opens that same device.
[Intern's v1 presets](https://github.com/autonomous-ai/physical-ai/blob/40fce18/robots/intern-v2/presets.json)
specify 16 pixels, while [Lamp](../../lamp/presets.json) and the [v2 encoder](../../../os/crates/ring/src/lib.rs)
use 32. Before declaring `[light]`, make the encoder honor `light.pixels`
even for black frames, preserve Lamp defaults and verify wiring, pixel count,
brightness limits and blackout on stop. If confirmed, use `pixels = 16` and
`spi = "/dev/spidev3.0"`. Keep `pai-expression` off for now.

## What the Lamp image shares

Both devices use the Orange Pi 4 Pro family. Start from the [image recipe](../../lamp/imager/README.md)
for the `golden-opi-dev.img.xz` base, ALSA, systemd, SPI3 and signed arm64 release.
The [Lamp builder](../../lamp/imager/build-orangepi-v2.sh) enables both
`spi3-cs0-cs1-spidev` and `i2c0`, selects Lamp rootfs files and variant overrides
from the [shipped list](../../../os/deploy/image/shipped.json) and runs
`lamp-update install --setup on` without `--robot`. On a fresh system the
[installer](../../../os/crates/update/src/install/profile.rs) then selects Lamp.
**Do not flash the stock Lamp image onto Intern.** Validate the base on Intern,
select its own audio and GPIO configuration and supply `robots/intern/robot.toml`
with ROBOT.md alongside it at installation.

## What runs

| Part | OS v2 program and limits |
| --- | --- |
| Text and tasks | [pai-tasks](../../../os/crates/tasks/src/main.rs) reads the OpenClaw preference. Provision the engine and its gateway separately. No Telegram, Slack or Discord account is connected by this profile. |
| Microphone and speaker | `pai-voice` handles conversation and playback. ALSA routing and provider setup are required. |
| Room sound | [pai-ears](../../../os/crates/ears/src/main.rs) reports level and sudden sounds. With no slide, sound classification needs separate consent. There is no generic sensing part. |
| Camera | Neither the product specifications nor the board map identify one. The v1 ROBOT.md says no camera. Camera and servo cues in the copied presets prove neither is fitted. Omit `[eyes]` and `pai-eyes`. |
| Button and privacy | The [v1 Intern button](https://github.com/autonomous-ai/physical-ai/blob/40fce18/robots/intern-v2/gpio_button.json) uses chip 1 line 9. [Lamp buttons](../../lamp/gpio_button.json) use chip 0 lines 99 and 100. Lamp assigns chip 1 line 9 to its [privacy slide](../../lamp/privacy_button.json). Intern 2's switch behavior is unverified. Omit `[controls]`. |
| Other hardware | No motion or display. No confirmed I2C0 air sensor. Omit `pai-body` and `pai-air`. |

Verify iMessage, the web dashboard and edition-specific agents separately.
For a Hermes owner, include `/root/.hermes/memories/` in the migration inventory.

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
   account's `~/harnesses/pai-tasks/lamp`. Keep v2's generated guidance and
   `/var/lib/pai-openclaw/state` intact. No automatic import of sessions,
   people or schedules was verified. Recreate approved jobs once, verify a
   familiar project and a private text reply with the owner, and retain v1.
   To roll back, stop v2 before returning to the old media.

## Stage the installation

Use separate media with Orange Pi 4 Pro compatible arm64 Debian, systemd,
ALSA tools, tar, zstd and room for the release and models. Check
`/proc/device-tree/model`, `dpkg --print-architecture`, `arecord -l` and
`aplay -l`. Stop if audio hardware is absent. Voice is required.

Follow the [Reachy installer](../../reachy-mini/install.sh) for the signed
update flow only. Its daemon and media handover are specific to Reachy.
Use a trusted arm64 updater with `--robot`, a matching signed channel with
part-aware units, and an independently supplied public key.
On reinstall stop `pai.target` first and verify the installed key and robot
identity match. The example assumes a fresh system and mounted release files.

```sh
sudo install -d /etc/lampOS/update
sudo install -m 644 /mnt/trust/key.pub /etc/lampOS/update/key.pub
sudo /mnt/build/lamp-update install --channel-url file:///mnt/channel/ \
  --key-file /etc/lampOS/update/key.pub --setup off \
  --robot "$PWD/robots/intern/robot.toml"
cmp robots/intern/robot.toml /etc/pai/robot.toml
cmp robots/intern/ROBOT.md /etc/pai/ROBOT.md
ls -l /etc/pai/parts/
```

Expect only two empty markers, `ears` and `voice`. **Keep the target stopped**
until the following configuration is ready. This folder supplies no installer.

- Compare [Lamp ALSA](../../lamp/rootfs/etc/asound.conf) with the actual devices.
  Map `device_micro1` to Ears, `device_micro2` to Voice and `device_speaker`
  to playback. Check simultaneous capture and clear the C-Media mixer
  pre-command if the card differs.
- If there is no slide, adapt the [pinless publisher](../../reachy-mini/reachy/pai-reachy-privacy.service)
  and [dependencies](../../../os/deploy/robots/reachy-mini/privacy.conf) for Intern.
  Remove Reachy paths and conditions. Set `PAI_PRIVACY_CONTROLS=no-slide`
  on the publisher, Voice and Ears. Keep the persistent mute record and require
  fresh `controls/state` for Voice and a fresh Voice lease for Ears.
- Review the [Voice unit](../../../os/deploy/product/pai-voice.service).
  Remove `--ring-channel-ceiling 30` in the Intern override and prevent
  unverified SPI writes. A missing light marker alone is insufficient.
  Provision owner, network, voice provider and agent. Never fake setup completion.

## Check after provisioning

```sh
sudo systemctl daemon-reload
sudo test -f /var/lib/pai-setup/done && sudo systemctl start pai.target
sudo systemctl status pai.target pai-voice pai-ears pai-tasks
sudo /opt/pai/selftest/current/pai-selftest --check-parts --bus-root /run/pai-bus
```

With consent, test a silent text exchange, a voice reply and a sound event.
Verify mute survives a service restart, lost privacy state stops capture
and `systemctl is-active pai-eyes` reports inactive. On failure run
`sudo systemctl stop pai.target`.

## First run on a real Intern 2

On Thursday 17 December 2026, an office Intern 2 (Orange Pi 4 Pro, Orange Pi
1.0.6 Bookworm, first-generation software installed) took signed build 21827
in place, on its own card, with the first generation kept able to come back.
`pai say` then spoke from a laptop. The steps, in order:

1. **Record and back up** v1's service states, `/etc/asound.conf` and the
   Wi-Fi settings. Nothing of v1 is removed or disabled.
2. **Install** with v1 still running, as in [Stage the installation](#stage-the-installation)
   (`--setup off --robot robots/intern/robot.toml`). Expect the `ears` and
   `voice` markers. On a unit with a v1 device key, the product carries it
   into Voice and Policy itself. Nobody copies keys by hand. The installer
   also enables `lamp-update.service` (automatic updates), and writes
   resolvconf, dhcpcd and time-sync settings.
3. **Privacy publisher.** Intern has no slide. Install a pinless publisher
   adapted from Reachy's (`pai-controls serve --enable` as `pai`,
   `PAI_PRIVACY_CONTROLS=no-slide`, conditions on the voice marker and no
   controls marker). Add a Voice and Ears drop-in that requires it and sets
   `no-slide`. It is not yet in this folder.
4. **Audio.** The unit's own `/etc/asound.conf` already names
   `device_speaker` (ES8389 codec), `device_micro1` (onboard microphone) and
   `device_micro2` (USB microphone, card id `Device`). v2 uses them unchanged:
   Voice listens on `device_micro2`, Ears on `device_micro1`.
5. **Stop v1, never disable it.** Voice refuses to start while `hal`,
   `os-server`, `led-boot` or `led-shutdown` is active:
   `sudo systemctl stop hal.service os-server.service`. Both sound cards are
   then free (`/proc/asound/card*/pcm0*/sub0/status` reads `closed`).
6. **Set up on the network it is on**, with no hotspot or Wi-Fi change:
   `pai-setup online` (#11413), with
   `os/crates/setup/fixtures/serve-own-page.json` as its settings file. A
   blank key keeps the one install carried over.

   ```sh
   echo '{"timezone": "Asia/Ho_Chi_Minh"}' |
     sudo pai-setup online --config os/crates/setup/fixtures/serve-own-page.json --enable
   ```

7. **Start:** `sudo systemctl start pai.target`. Install enables
   `pai-setup-done.path` but does not start it. Voice, ears, name, bridge,
   health, tasks and the publisher should be active, and eyes and body
   inactive.
8. **From a laptop**, naming the same robot in both:

   ```sh
   pai hello <intern>
   pai say --robot <intern> "Hello, I am Intern, now on the new OS."
   ```

   Without the name, `pai` may pick a simulator or another saved robot. A Mac
   may keep an agent's Python off the local network: forward the bridge's
   port over SSH (`ssh -N -L 8765:127.0.0.1:8765 <user>@<intern>`) and use
   `127.0.0.1:8765` as `<intern>` in both commands.

What it showed:

- **Light.** Voice opens `/dev/spidev3.0` and lights the tip during turns,
  with the 32-pixel frames of [First gap](#first-gap--the-tip-light) still
  unfixed. It needs a look at the tip.
- **`pai say`.** The first try returned `outcome: dropped`, `why:
  user_interrupted`: room sound counted as someone talking over it. The retry
  a few seconds later, with the same target, returned `outcome: spoken`.
- **`pai hello <intern>`** fails with "body/mood failed: no such socket".
  The bridge lists `body/mood` and `body/gaze` with no body part running, so
  the CLI tries to nod instead of saying the robot cannot (fix: #11450).
- **Name hears itself.** Each start of `pai-voice` plays the first greeting
  again, and the name fired on it both times (`not_while_speaking=off`).
- **Room sound opens lines.** Noise opens many short lines with no words
  (a median of 140 ms of speech each).
- **The microphone path is sound.** One of the robot's own English notices,
  played on its speaker and recorded through `device_micro2` at 16 kHz mono
  (the speech-to-text format), came back whole from
  `pai-voice stt-check`. A spoken exchange with a person is still to come.
- **Speaker** underruns now and then while idle and primes again.
- **Buttons** are not read: there is no controls part, and the USB
  microphone's media keys go unused.

To return the unit to v1: `sudo systemctl stop pai.target`, then
`sudo systemctl start hal.service os-server.service`.
Reboot caveat: v1 and `pai.target` are both enabled. At boot both start, and
Voice refuses beside the HAL.

## Older variant — Raspberry Pi 5

Use Raspberry Pi OS Lite Trixie arm64 on separate media as described in the
[v1 guide](https://github.com/autonomous-ai/physical-ai/blob/40fce18/scripts/imager/build-pi5-intern-v2.md).
Early `PI5_NO_AUDIO=1` units lack microphones and speakers and cannot use
this profile. For audio-equipped units follow the signed install above after
checking ALSA and privacy. The v1 button uses chip 0 line 17. The light uses
`/dev/spidev0.0` instead of SPI3. Pass `light.spi` to every device open in
addition to fixing frame length. Do not assume a camera. With permission,
check `/usr/bin/rpicam-vid --list-cameras` for CSI or `v4l2-ctl --list-devices`
and `lsusb` for USB. Check drivers and physical hardware if results are empty.
Leave Eyes off in this profile.
