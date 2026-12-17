# Install pai on Reachy Mini Wireless

The updater keeps its original name `lamp-update`, paths and settings.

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
- Prepare a trusted directory with arm64 `lamp-update`, `pai-bus` and
  `wheels/`. On a matching arm64 Debian 13 build host, use
  `python3 -m pip wheel -w wheels reachy-mini==1.16.0 numpy scipy`
  from the repository root. Keep this directory and the checkout protected
  from untrusted writes. Supply the release public key independently.
- For recorded gestures, pre-populate the Hugging Face cache at
  `/opt/pai/robots/reachy-mini/huggingface` with the Pollen emotion
  library, readable by `pai`. Ordinary poses work without it.

## Install and check

On reinstall stop `pai.target` first. Use the actual channel folder URL
(HTTPS or a mounted file URL ending in a slash) and the matching public key.

```sh
sudo robots/reachy-mini/install.sh /mnt/build file:///mnt/channel/ /mnt/trust/key.pub
sudo systemctl status pai.target pai-voice pai-ears pai-eyes pai-body
```

The updater verifies the signed channel, installs product units, users, models
and binaries, copies `robot.toml` and `ROBOT.md` to `/etc/pai/` and reconciles
`/etc/pai/parts/`. The installer checks the results. The media unit
identifies a Pollen host to the updater, including later boots and rounds.
Keep it installed to leave DNS, clock, DHCP and sysstat under Pollen's control.

The installer starts the target only after provisioning has created
`/var/lib/pai-setup/done`. On a fresh robot, provision the voice credentials
and owner settings separately, then start `sudo systemctl start pai.target`.
Do not fake setup completion. The Lamp Wi-Fi hotspot is disabled here.

Reachy has no microphone slide. `pai-reachy-privacy.service` runs the
product `pai-controls` publisher without pins, touch input or a physical
Controls marker. Voice and Ears use the existing `no-slide` route. Voice
requires fresh `controls/state` and its controller's permission. It keeps
software mute in `/var/lib/pai/voice/mute/record.json`. Ears requires
Voice's fresh lease. A stopped publisher or a mute closes capture. Service
status alone cannot confirm microphone access.

Before starting, confirm Pollen reports `available: true`, `released: false`
and `no_media: false`. If another application such as HAL has already
borrowed the devices, the handover refuses to start. Arrange for that
application to return them first. Do not force acquisition. Keep other
clients closed throughout the handover because the status check and
release are separate requests.

Check motor status again after the previous controller stops. HAL can
return the camera and sound while leaving the motors disabled. A running
body service alone does not prove movement. If the mode is not `enabled`,
pause the motion test until the operator has cleared the desk and enabled
the motors through Pollen. Record and restore the prior mode before
restarting the previous controller.

Voice and ears use private ALSA aliases on card Audio. The camera and both
audio streams wait for Pollen to confirm release. The body runs separately
using the local daemon. To return the devices, run
`sudo systemctl stop pai.target` and check
`curl -fsS http://127.0.0.1:8000/api/media/status` for `released: false`.
Check `journalctl -u pai-reachy-media` if handover fails.

## Reproduce the fixture

In a **disposable** Debian 13 arm64 container without systemd as PID 1,
mount the checkout at `/src` read-only, install `python3 systemd alsa-utils
gcc libc6-dev`, and run `bash /src/robots/reachy-mini/reachy/test-container.sh`.
It writes to the container's system directories. It substitutes the channel,
SDK installation, camera tool, daemon and systemctl. It checks the generated
files and start requests. It cannot verify live media, boot or motion.
