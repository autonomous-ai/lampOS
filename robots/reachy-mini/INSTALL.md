# Install lampOS v2 on Reachy Mini Wireless

Keep Pollen's Debian 13 arm64 system, NetworkManager, daemon and motor control.
Never flash the robot. This installer runs locally as root. It does not install
v1 or change Pollen's Python environment. See [Tiếng Việt](INSTALL_vi.md).

## Prepare a build

Use a trusted checkout with the Reachy `robot.toml`, `ROBOT.md`, `body/main.py` and
`body/motion.py`. The signed channel **and** its matching arm64
`lamp-update` must include the robot installer, marker-aware units, the
Pollen host protections in this change and the rpicam driver. An older
updater can replace itself during installation. Do not use a Lamp-only build.

- On the robot, check `reachy-mini-daemon.service`, Python 3 with venv,
  systemd, ALSA, `flock`, `tar`, `zstd` and `/usr/bin/rpicam-vid`.
  Check free space against the release and models. The script checks a
  2 GiB minimum, not the size of an arbitrary channel.
- Prepare a trusted directory with arm64 `lamp-update`, `lamp-bus` and
  `wheels/`. On a matching arm64 Debian 13 build host, use
  `python3 -m pip wheel -w wheels ./lampOS/sdk/python reachy-mini==1.16.0 numpy scipy`
  from the repository root. Keep this directory and the checkout protected
  from untrusted writes. Supply the release public key independently.
- For recorded gestures, pre-populate the Hugging Face cache at
  `/opt/lampOS/robots/reachy-mini/huggingface` with the Pollen emotion
  library, readable by `lampos`. Ordinary poses work without it.

## Install and check

On reinstall stop `lampos.target` first. Use the actual channel folder URL
(HTTPS or a mounted file URL ending in a slash) and the matching public key.

```sh
sudo robots/reachy-mini/install.sh /mnt/build file:///mnt/channel/ /mnt/trust/key.pub
sudo systemctl status lampos.target lamp-voice lamp-ears lamp-eyes lamp-body
```

The updater verifies the signed channel, installs product units, users, models
and binaries, copies `robot.toml` and `ROBOT.md` to `/etc/lampOS/` and reconciles
`/etc/lampOS/parts/`. The installer checks the results. The media unit
identifies a Pollen host to the updater, including later boots and rounds.
Keep it installed to leave DNS, clock, DHCP and sysstat under Pollen's control.

The installer starts the target only after provisioning has created
`/var/lib/lampos-setup/done`. On a fresh robot, provision the voice credentials
and owner settings separately, then start `sudo systemctl start lampos.target`.
Do not fake setup completion. The Lamp Wi-Fi hotspot is disabled here.

Reachy has no microphone slide. `lampos-reachy-privacy.service` runs the
product `lamp-controls` publisher without pins, touch input or a physical
Controls marker. Voice and Ears use the existing `no-slide` route. Voice
requires fresh `controls/state` and its controller's permission. It keeps
software mute in `/var/lib/lampOS/voice/mute/record.json`. Ears requires
Voice's fresh lease. A stopped publisher or a mute closes capture. Service
status alone cannot confirm microphone access.

Voice and ears use private ALSA aliases on card Audio. The camera and both
audio streams wait for Pollen to confirm release. The body runs separately
using the local daemon. To return the devices, run
`sudo systemctl stop lampos.target` and check
`curl -fsS http://127.0.0.1:8000/api/media/status` for `released: false`.
Check `journalctl -u lampos-reachy-media` if handover fails.

## Reproduce the fixture

In a **disposable** Debian 13 arm64 container without systemd as PID 1,
mount the checkout at `/src` read-only, install `python3 systemd alsa-utils
gcc libc6-dev`, and run `bash /src/robots/reachy-mini/reachy/test-container.sh`.
It writes to the container's system directories. It substitutes the channel,
SDK installation, camera tool, daemon and systemctl. It checks the generated
files and start requests. It cannot verify live media, boot or motion.
