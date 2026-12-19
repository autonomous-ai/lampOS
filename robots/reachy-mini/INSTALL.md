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
- Pollen's daemon must be `reachy-mini` 1.16.0, the body's SDK version. If it
  is older, update Reachy through Pollen first. The installer refuses otherwise.
  Check free space against the release and models. The script checks a
  2 GiB minimum, not the size of an arbitrary channel.
- Prepare a trusted directory with arm64 `lamp-update`, `pai-bus` and
  `wheels/`. On a matching arm64 Debian 13 build host, use
  `python3 -m pip wheel -w wheels reachy-mini==1.16.0 numpy scipy`
  from the repository root. Keep this directory and the checkout protected
  from untrusted writes. Supply the release public key independently.
- For recorded gestures, including `pai hello`'s nod, pre-populate the
  Hugging Face cache at `/opt/pai/robots/reachy-mini/huggingface` with the
  Pollen emotion library, readable by `pai`. The body reads it offline. A
  robot that ran Pollen's apps has it in Pollen's own
  `~/.cache/huggingface/hub/`: copy that dataset folder, and leave Pollen's in
  place. Without it every gesture is dropped. Ordinary poses still work.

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

The installer starts the target only after setup has created
`/var/lib/pai-setup/done`. The Reachy is already on its network and the Lamp
Wi-Fi hotspot is disabled here, so use setup's existing-network route,
`pai-setup online`, never the hotspot page (below). Do not fake setup
completion. Then start `sudo systemctl start pai.target`: install enables
`pai-setup-done.path` but does not start it, so the marker alone starts
nothing until the next boot.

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

## First install that worked

On Thursday 17 December 2026, the office Reachy Mini Wireless took signed build
21827, the existing-network setup and the fixes in #11440. Then `pai say`
spoke and `pai hello` nodded from a laptop. The steps, in order:

1. **Room.** The installer needs 2 GiB free. A robot that ran the first
   generation may have less. Clear only regenerable caches: the old HAL's uv
   cache, root's and pollen's uv and pip caches, and apt's two package indexes.
   First check that nothing outside a cache links into it (the old HAL's venv
   keeps its files by hard link). Never remove Pollen's software, apps, models
   or recordings.
2. **Install** with the old runtime still running:
   `sudo robots/reachy-mini/install.sh BUILD_DIR CHANNEL_URL KEY`. On a robot
   that ran the first generation, the product carries the voice and Policy
   keys over itself. Nobody copies them by hand.
3. **Stop the old runtime whole, never disable it.** Voice refuses to start
   while `hal`, `os-server`, `led-boot` or `led-shutdown` is active ("explicit
   exclusive cutover required"):
   `sudo systemctl stop hal.service os-server.service`. Once HAL stops, Pollen
   reports `released: false` on `/api/media/status`. To return the robot,
   stop `pai.target` and start both again.
4. **Set up without Wi-Fi.** `pai-setup online` (#11413) reads one request
   line. A blank key keeps the one install carried over. Its settings file is
   the checkout's `os/crates/setup/fixtures/serve-own-page.json`, since a
   `--setup off` install writes none. Until a signed build carries it, use a
   build of that pull request.

   ```sh
   echo '{"timezone": "Asia/Ho_Chi_Minh"}' |
     sudo pai-setup online --config os/crates/setup/fixtures/serve-own-page.json --enable
   ```

5. **Start:** `sudo systemctl start pai.target`. Voice, ears, eyes, body, name,
   bridge, media and privacy should all be active.
6. **Motors.** The old HAL leaves Pollen's motors disabled, so the body cannot
   move. Check `curl -fsS http://127.0.0.1:8000/api/motors/status` and, within
   the [motion limits](SAFETY.md),
   `curl -X POST http://127.0.0.1:8000/api/motors/set_mode/enabled`.
7. **Gestures.** Copy Pollen's emotion library into the body's cache, as
   above, then `sudo systemctl restart pai-body`.
8. **From a laptop**, naming the same robot in both:

   ```sh
   pai hello <robot>
   pai say --robot <robot> "Hello, I am Reachy Mini, now on the new OS."
   ```

   The robot nods, then speaks. Without the name, `pai` may pick a simulator
   or another saved robot. A Mac may keep an agent's Python off the local
   network: forward the bridge's port over SSH
   (`ssh -N -L 8765:127.0.0.1:8765 <user>@<robot>`) and use `127.0.0.1:8765` as
   `<robot>` in both commands.

The fixes #11440 carries, measured on that robot:

- **Speaker and microphone buffers.** The card runs only at 16 kHz. Voice
  renders 24 kHz and accepts at most 10 ms periods and 40 ms buffers. The
  speaker is now a `plug` over the dmix, and both directions use period 160
  and buffer 640. The microphone still stalls 100–200 ms now and then: frames
  are dropped and listening resumes.
- **Name's CPU affinity.** The product pins `pai-name` to cores 6 and 7, which
  a 4-core Raspberry Pi 5 lacks (status 216/CPUAFFINITY). A drop-in resets it.

Reboot caveat: after this, the old runtime and `pai.target` are both enabled.
At boot both start, and Voice refuses beside the HAL. Stop the HAL again, or
decide which one the robot boots.

## Reproduce the fixture

In a **disposable** Debian 13 arm64 container without systemd as PID 1,
mount the checkout at `/src` read-only, install `python3 systemd alsa-utils
gcc libc6-dev`, and run `bash /src/robots/reachy-mini/reachy/test-container.sh`.
It writes to the container's system directories. It substitutes the channel,
SDK installation, camera tool, daemon and systemctl. It checks the generated
files and start requests. It cannot verify live media, boot or motion.
