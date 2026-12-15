# Bring lampOS to a new robot in a day

Start with a valid voice profile. Add optional parts one at a time.
Run commands from the repository root. Use a checkout and robot
image with the [robot file](https://github.com/autonomous-ai/lampOS/pull/10755),
[installer](https://github.com/autonomous-ai/lampOS/pull/10776) and checks below.

## 1. Check the robot

```sh
uname -sm
arecord -L
aplay -L
```

On the robot, look for Linux `aarch64`, a microphone and a speaker. Check
that the service user can use both at once. Keep the person's mute setting.
A camera, motors and a light are optional. Voice needs
live privacy permission for conversation. Add ears for separate listening.

## 2. Describe the parts

```sh
id=desk-bot
mkdir -p "robots/$id"
cat > "robots/$id/robot.toml" <<'TOML'
id = "desk-bot"
name = "Desk Bot"
describe = "You sit on a desk. You can listen and speak."
[voice]
TOML
```

Start in a new folder. Use at most 64 KiB of UTF-8. Put all
top-level fields before the tables. A table declares a part even when empty. Leave
absent parts out. Omitted device settings use defaults. Use the audio
names from step 1 when the defaults don't fit.

| Field or table | What to put there |
| --- | --- |
| `id` | Match the folder. Start with a lowercase letter or digit. Use lowercase ASCII letters, digits, hyphens and underscores. |
| `name` | The robot's display name. Keep “Hey Lamp” until its wake word is trained. |
| `describe` | Tell the brain what this body can do in one or two sentences, 1–512 characters. |
| `schema` | Optional. Defaults to `1`, the only supported version. |
| `[voice]` | Required. `microphone` and `speaker` are ALSA names. |
| `[ears]` | `device` selects the listening input. |
| `[eyes]` | `usb` identifies a USB camera, e.g. `"01da:5875"`. For Reachy's camera use `driver = "rpicam"` and omit `usb`. |
| `[body]` | `program` gives the body program path. `device` selects hardware such as a serial port. |
| `[light]` | `pixels` is 1–159. `spi` is a device such as `"/dev/spidev3.0"`. |
| `[air]` | `bus_number` is an integer from 0 to 255. |
| `[expression]` | `catalogue` points to the expression file. |
| `[controls]` | `pins` points to the button wiring file. |
| `[limits]` | Named finite numbers. Define units and enforce each bound in the body program. This table adds no part. |

Quote text values and keep them nonblank. Unknown fields fail validation.
Skip separate parts lists and v1 persona files.

## 3. Give motors one owner

```sh
lamp-bus tap voice/state
```

On a running robot, watch a turn, then press Ctrl-C. Follow the
[Reachy body](https://github.com/autonomous-ai/lampOS/pull/10774) pattern.
Keep reading during movement. Let one loop send poses to the local driver.

| Read | Reachy response |
| --- | --- |
| `voice/state` | Lean in, think or speak. Rest after 2.5 seconds without fresh state. |
| `name/heard` | Lift head and antennas for 450 ms. |
| `humans/faces/tracked` | Follow one face. Ease home after 1.2 seconds without it. |
| `mood/state` | Scale movement by energy. Sleep interrupts gestures. |

Accept named requests such as `{"gesture":"nod"}` on the local datagram
socket `/run/lampos-body/mood.sock`. Publish the request with `state` set to
`began`, `over` or `dropped` on `body/gesture`. Drop busy, unknown or
over-speed requests. Reachy takes at least 100 ms to change ordinary poses
and 0.8 seconds to approach a recording. Its recording check caps
rotation at 800°/s over 20 ms. Set limits for your hardware before powering
motors. Test clearance and stop behavior under supervision.

## 4. Install and inspect the markers

**Reachy Mini Wireless owners, skip the generic command and use step 6.**
For Desk Bot and Go2-W, stop at the profile test in step 5 until the
robot has working audio and a privacy service.

On a stopped robot with the base image, trusted update key and a signed
channel containing the port, set `CHANNEL_URL` to its HTTPS folder URL
ending in `/`. Set `id` to your robot folder name in the same shell.

```sh
sudo lamp-update install --channel-url "${CHANNEL_URL:?set CHANNEL_URL}" \
  --robot "robots/$id/robot.toml"
sudo cmp "robots/$id/robot.toml" /etc/lampOS/robot.toml
ls -1 /etc/lampOS/parts/
```

Expect one empty marker per part, just `voice` for Desk Bot. Startup uses
these markers. Reinstall with the same file to repair an interrupted install
or remove stale markers. Without `--robot`, install keeps the current file
or defaults to Lamp on a new machine.

A voice marker selects the service. It cannot grant microphone access.
Without a controls marker, the standard controls service is skipped.
Provide a live publisher of `controls/state` and match the privacy route
to the hardware. Even `no-slide` needs fresh state and controller permission.
Keep capture closed on missing state or mute. Ears needs Voice's fresh
microphone lease too.

For a body, install its program and dependencies separately. Point
`lamp-body.service` at it and disable any competing serial driver before
starting the robot. Setting `program` alone launches nothing.

## 5. Check before and after startup

```sh
(cd lampOS && cargo test --locked -p lamp-selftest --test robots --bin lamp-selftest)
```

Run this in the full checkout before installation. The
[profile tests](https://github.com/autonomous-ai/lampOS/pull/10759) read
every robot file. The [virtual robot check](https://github.com/autonomous-ai/lampOS/pull/10787)
checks markers, health, skills and a reply offline in CI. It simulates
voice and the microphone lease. Hardware and privacy still need live checks.

After normal startup, run on the awake robot with bus access.

```sh
lamp-selftest --check-parts --bus-root /run/lampos-bus
sudo lamp-health show
```

Expect exit 0 from the first command. It checks fresh reports and flags
running services for absent parts without moving or playing sound. Light
also needs fresh `light/state`. A fresh error still counts as a report,
so inspect health. Check fresh `controls/state` and `voice/mute` with
`lamp-bus latest`. Verify that mute closes capture. Leave any existing
mute in place. Only when the owner allows capture, the slide is open
if fitted and Voice has a fresh lease, say “Hey Lamp” and ask a question.
Confirm one audible answer.

## 6. Try the two examples

**Reachy Mini Wireless.** Follow the [Reachy installer guide](https://github.com/autonomous-ai/lampOS/blob/313b72960ad4cde0812d1d96710502f35f5446dc/robots/reachy-mini/INSTALL.md)
on Pollen's Debian 13 arm64 image. Prepare its matching tools, wheels,
signed channel and trusted key. Stop `lampos.target` before reinstalling.

```sh
sudo robots/reachy-mini/install.sh /mnt/build file:///mnt/channel/ /mnt/trust/key.pub
```

Keep Pollen's motion daemon. The installer sets up the body and
`lampos-reachy-privacy.service` for a robot without a slide. Audio and
the Pi camera wait for Pollen to release them. Complete setup before
starting `lampos.target`. Expect `voice`, `ears`, `eyes` and `body`.
Run step 5 and check that sleep interrupts a gesture.

**Unitree Go2-W.** For now, stop after the profile test for
`robots/unitree-go2w/robot.toml`. It declares just `[voice]`. Verify the developer
dock's Linux image and board. [Unitree](https://www.unitree.com/mobile/go2-w/) lists
several options including the Jetson Orin NX. Prove simultaneous audio
and live privacy handling on the dock, even with a USB speakerphone.
Built-in audio access and Go2
camera calls still need [Go2-W verification](https://github.com/autonomous-ai/lampOS/issues/10751#issuecomment-7731213557).
Leave motion disabled. Before adding a body, require an explicit request
for every move, enforced speed and distance caps, obstacle protection,
a stop on lost contact and an independent emergency stop that always wins.
