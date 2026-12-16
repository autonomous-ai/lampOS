# Bring pai to a new robot in a day

> The updater `lamp-update` keeps its original program name, paths and settings.

Every robot needs two files in `robots/<id>/`. **`robot.toml` gives programs
the facts. `ROBOT.md` gives the brain its words.** Start with voice and add
one part at a time. Run commands from the repository root. Use a checkout
and signed image with the [two-file reader and installer](https://github.com/autonomous-ai/physical-ai/issues/10751#issuecomment-7735249433).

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

## 2. Write both files

Copy the [voice-only template](https://github.com/autonomous-ai/physical-ai/tree/main/robots/_template) into a new folder.
The reader reserves the exact ID `_template` for this example. Give the copy
an ID matching its folder and a display name matching its introduction.

```sh
id=desk-bot
mkdir "robots/$id" &&
  cp robots/_template/ROBOT.md "robots/$id/" &&
  sed "s/^id = \"_template\"/id = \"$id\"/" robots/_template/robot.toml > "robots/$id/robot.toml"
```

In **ROBOT.md**, say who the robot is, what it
can do and how it should behave. Write plain UTF-8, up to 4,096 bytes
including whitespace. End with `See robot.toml for my parts.` Keep device
settings, limits and parts lists out of the prose.

Voice adds the parts list from the tables at startup. Agents get the
same words and the path to the facts. For Lamp, keep the standalone copy
at `os/deploy/robots/lamp/ROBOT.md` byte-for-byte identical to `robots/lamp/ROBOT.md`.

In **robot.toml**, put the top-level fields before any table. Use up to
64 KiB of UTF-8. Each hardware table declares that part, even when empty.
Omit absent parts. Use the names from step 1 to override audio defaults.

| Field or table | What to put there |
| --- | --- |
| `id` | Match the folder. Start with a lowercase letter or digit. Use lowercase ASCII letters, digits, hyphens and underscores. |
| `name` | Display name. For IDs other than `lamp`, Voice matches this name in transcripts. The acoustic wake detector is separate. |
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
| `[agent]` | Optional. Set `default` to `"codex"`, `"claude"`, `"hermes"` or `"openclaw"`. Among available engines, the app choice comes first, then this preference, then the build order. This creates no part marker. |

Quote text values and keep them nonblank. Unknown fields fail validation.
Keep the description in `ROBOT.md`. Remove any old `describe` field.

## 3. Give motors one owner

```sh
pai-bus tap voice/state
```

On a running robot, watch a turn, then press Ctrl-C. Follow the
[Reachy body](https://github.com/autonomous-ai/physical-ai/pull/10774) pattern.
Keep reading during movement. Let one loop send poses to the local driver.

| Read | Reachy response |
| --- | --- |
| `voice/state` | Lean in, think or speak. Rest after 2.5 seconds without fresh state. |
| `name/heard` | Lift head and antennas for 450 ms. |
| `humans/faces/tracked` | Follow one face. Ease home after 1.2 seconds without it. |
| `mood/state` | Scale movement by energy. Sleep interrupts gestures. |

Accept named requests such as `{"gesture":"nod"}` on the local datagram
socket `/run/pai-body/mood.sock`. Publish the request with `state` set to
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
sudo cmp "robots/$id/robot.toml" /etc/pai/robot.toml
sudo cmp "robots/$id/ROBOT.md" /etc/pai/ROBOT.md
ls -1 /etc/pai/parts/
```

The installer reads both files from the same folder. Expect one empty
marker per part, just `voice` for Desk Bot. Startup uses these markers.
Reinstall with the same pair to repair an interrupted install
or remove stale markers. Without `--robot`, install keeps the current pair
or defaults to Lamp on a new machine.

A voice marker selects the service. It cannot grant microphone access.
Without a controls marker, the standard controls service is skipped.
Provide a live publisher of `controls/state` and match the privacy route
to the hardware. Even `no-slide` needs fresh state and controller permission.
Keep capture closed on missing state or mute. Ears needs Voice's fresh
microphone lease too.

For a body, install its program and dependencies separately. Point
`pai-body.service` at it and disable any competing serial driver before
starting the robot. Setting `program` alone launches nothing.

## 5. Check before and after startup

```sh
(cd os && cargo test --locked -p pai-selftest --test robots --bin pai-selftest)
```

Run this in the full checkout before installation. The
[profile tests](https://github.com/autonomous-ai/physical-ai/pull/10759) read
each pair. The [virtual robot check](https://github.com/autonomous-ai/physical-ai/pull/10787)
checks markers, health, skills and a reply offline in CI. It simulates
voice and the microphone lease. Hardware and privacy still need live checks.

After normal startup, run on the awake robot with bus access.

```sh
pai-selftest --check-parts --bus-root /run/pai-bus
sudo pai-health show
```

Expect exit 0 from the first command. It checks fresh reports and flags
running services for absent parts without moving or playing sound. Light
also needs fresh `light/state`. A fresh error still counts as a report,
so inspect health. Check fresh `controls/state` and `voice/mute` with
`pai-bus latest`. Verify that mute closes capture. Leave any existing
mute in place. Only when the owner allows capture, the slide is open
if fitted and Voice has a fresh lease, use the configured wake phrase and ask a question.
Confirm one audible answer.

## 6. Try the two examples

**Reachy Mini Wireless.** `ROBOT.md` tells Reachy how to express a reply
with a nod or tilt. `robot.toml` selects the camera, body program and
Codex preference. Use an installer that accepts the shipped `[agent]` table
([#10898](https://github.com/autonomous-ai/physical-ai/pull/10898)).
Follow the [Reachy installer guide](https://github.com/autonomous-ai/physical-ai/blob/main/robots/reachy-mini/INSTALL.md)
on Pollen's Debian 13 arm64 image. Prepare its matching tools, wheels,
signed channel and trusted key. Stop `pai.target` before reinstalling.

```sh
sudo robots/reachy-mini/install.sh /mnt/build file:///mnt/channel/ /mnt/trust/key.pub
```

Keep Pollen's motion daemon. The installer sets up the body and
`pai-reachy-privacy.service` for a robot without a slide. Audio and
the Pi camera wait for Pollen to release them. Complete setup before
starting `pai.target`. Expect `voice`, `ears`, `eyes` and `body`.
Run step 5 and check that sleep interrupts a gesture.

**Unitree Go2-W.** In `robots/unitree-go2w/`, `ROBOT.md` tells the robot
to stay put and help by talking. `robot.toml` declares just `[voice]`.
Stop after validating both files for now. Verify the developer
dock's Linux image and board. [Unitree](https://www.unitree.com/mobile/go2-w/) lists
several options including the Jetson Orin NX. Prove simultaneous audio
and live privacy handling on the dock, even with a USB speakerphone.
Built-in audio access and Go2 camera calls still need [Go2-W verification](https://github.com/autonomous-ai/physical-ai/issues/10751#issuecomment-7731213557).
Leave motion disabled. Before adding a body, require an explicit request
for every move, enforced speed and distance caps, obstacle protection,
a stop on lost contact and an independent emergency stop that always wins.
