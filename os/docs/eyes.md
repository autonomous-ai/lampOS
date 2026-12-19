# The lamp's eyes

> The updater `lamp-update` keeps its original program name, paths and settings.

`pai-eyes` (crate `pai-eyes`: `src/picture.rs`, `src/faces.rs`,
`src/sight.rs`, `src/kept.rs`, `src/camera_image.rs`, `src/main.rs`) owns the camera in the lamp's
head, finds a face in what it sees and tells the body where in the picture
that face is. The body (`pai-body`, [body.md](body.md), "Looking at a face")
turns the head toward it while the lamp listens or speaks. With the bus on
it also says each frame the camera makes on `camera/image`, and that topic
is the one way any other program on the lamp takes a picture (#10152): take
a look's picture, which lets the lamp say what it sees, is one of its
frames. The eyes keep no sight file since #10152 ("What the model sees").

Status on 2026-10-13: running on lamp-4ace since that morning. With a
photograph of a face on a screen in front of the lamp it reported the face in
66 of 66 looks, 53 to 55 ms a look. With people standing at the lamp for
seven minutes it reported a face in 580 of 2,732 looks, and the body turned
toward one as far as its yaw reach goes (250 counts) with the face still at
0.44 to 0.75 of the half-picture off centre: they stood further round than
the head turns. How the model gets a picture is under "What the model
sees".

## Reachy Mini and the Pi camera

In the installed `/etc/pai/robot.toml`, use this table for the CSI camera.

```toml
[eyes]
driver = "rpicam"
```

Leave out `eyes.usb` and `--device`. Release Pollen's camera before starting
`pai-eyes.service`. The unit needs access to the sensor and
`/usr/bin/rpicam-vid`. Its legacy `--usb` and `--camera-helper` defaults
are ignored on CSI. This mode never searches USB, resets a USB device or
falls back to a second camera. It requests 1280 by 720 at 15 frames per
second, with the usual working-size fallback. Readers share the frame
on `camera/image` and do not change the capture size.
The pipe carries neither exposure timestamps nor a measured frame rate.
The camera image topic uses the host publication clock for undated frames.

Install `robot.toml` and `ROBOT.md` together. A robot file without an eyes
table cannot start the eyes. With neither file, the existing USB command
line still applies. With an eyes table
and no driver or `driver = "uvc"`, use the table's `usb` identity or the
command line's identity. An explicitly pinned port must agree with the
robot. See [the capture contract](camera-runtime.md) for lifetime and faults.

## What it does and does not do

- On a lamp, one process owns the USB camera. It opens it through `pai-camera`'s Linux
  port, which checks the device against the USB identity given (vendor,
  product and port) and takes the camera's lock before the first frame:
  320 by 240 MJPG at ten frames a second.
- It looks at the newest frame at most every 250 ms while there is a face
  to follow and for four seconds after the last one, and every 600 ms with
  nobody there: decode the JPEG (by libjpeg-turbo at half scale for the
  product's 1280 by 960, or whole with the gaze on, "The look's decode"
  below; `zune-jpeg` whole for a frame it refuses), put it into a 320 by
  256 picture, run the face
  detector, pick one face. It was every 150 ms
  always, and a look takes 52 to 55 ms of one core on lamp-4ace. Measured
  there on 2026-10-13: the processor read 63 to 64 degrees C with the eyes
  stopped and 70 to 75 with them looking six times a second, above the
  70 degrees at which its kernel's first thermal trip point sits. The voice
  service had ended once that afternoon on a late audio reference, in the
  same second as the SD card retuned itself; whether heat had a part in
  that is not known.
- Face detection runs on every scheduled look, even if the frame has
  barely changed. A small stationary face remains eligible. The old
  change detector and glance recorder are no longer command-line options.
  Offline tools can still read previously recorded scores.
- It sends one datagram per look to the body's gaze socket and nothing else
  anywhere. Three kinds of look send none: a frame that cannot be read, a
  look while the face being answered is out of view (with `PAI_BUS` and
  `PAI_EYES_SPEAKING`, while the voice answers; #1810), and a look passed
  over in the dark ("A dark picture"). The body keeps its last aim for
  each:

  ```json
  {"face":{"x":0.05,"y":-0.43,"size":0.41,"turned":0.04}}
  {"face":null}
  ```

  `x` and `y` are the face's centre from the middle of the picture, -1 at the
  left or top edge to 1 at the right or bottom. `size` is its height as a
  share of the picture's. `turned` is how far its nose is from the point
  between its eyes, in eye distances: about 0 for a face turned to the
  camera.
- No frame is written anywhere other than the camera stream's file ("The
  camera stream" below), kept between looks or sent anywhere, but for one:
  with `PAI_EYES_NPU=shadow` or `on`, each
  look's 320 by 256 picture goes to pai-npu's `faces` socket for the
  detector's run (with `,mesh` a meshed face's crop, with `,print` a
  checked face's aligned crop, with `,expression` the near face for the
  mood, with `,activity` the square around the look's tallest face scaled
  to 256 at most every 5.25 s while a face is in view and the seen-activity
  yes holds) and
  is kept by neither side past the ask ("YuNet on the NPU" and "The
  activity read", below). The sight file the eyes kept until #10152
  is gone ("What the model sees", below). A line in the journal every ten
  seconds says how many frames came, how many were looked at, in how many
  there was a face and the mean time per look. The product passes
  `--full-look 1280x960` since #2791's product half: on lamp-75c9 a look
  went from about 125 ms at 320 by 240 to 137.5 ms (an empty desk, 4
  minutes each, the sight file still written then), for a "what do you
  see" still 1024 across instead of 320 (the eyes' still then; since
  #10242 the camera's own 1280 by 960 frame). Until #10152 each look also
  wrote a 320-across working frame to the sight file: with
  `--sight-from-look on`, the product's since #2791's product half,
  encoded from the look's own picture (`full_look::working_from_picture`:
  0.72 ms on an x86 laptop against the 5.9 ms a decode and shrink of the
  1280 by 960 frame took, Ten on #2602, 22 Oct; one encode a look since 8
  Dec). Every reader takes `camera/image` now ("What the model sees",
  below), so the eyes no longer encode and write that frame, and
  `--sight-file` and `--sight-from-look` are taken once and ignored.
- It never moves anything and decides nothing about the conversation. It
  recognises a face only for someone who asked the lamp to remember them
  ("Who is there", below), and nobody else.

## When the camera is open

Only while the voice service says so. `pai-voice serve`, when
`PAI_EYES_PERMIT_SOCKET` is set (the product sets `voice/camera_permit`),
says yes on the bus's `voice/camera_permit` (`pai_msgs::CameraPermit`,
`{"allowed":true}`) twice a second while the microphone is permitted, and no
(`{"allowed":false}`) once, at once, when it is not
(`crates/voice/src/body_link.rs`, `EyesLink`). The eyes open the camera on
the first yes and close it on a no or when no yes has come for 1.5 s. A mute
(the switch, the button or a head put to sleep) tells the eyes no at once, as
the voice's conversation ends and before anything is written about it, and so
does any other end of that conversation (a fault, a stop): the camera closes
on the mute, not 1.0 to 1.5 s after it (#1802). The no is a datagram to the
eyes' subscriber that the voice never waits on, said at once and again twice,
10 ms apart, from a thread of the voice's own, so one lost on a full queue
still closes the camera at once; anything the voice says meanwhile (a yes, a
receipt's ask) stops the repeats, so no no ever follows a newer yes. With no
eyes listening it is nothing. The journal marks it with `pai-voice: the eyes are
told no at once: software mute` (or `head sleep`, `physical mute (privacy
event)`, `physical mute (privacy gate)`), and the eyes' own `pai-eyes:
camera closed: not permitted` marks the camera shut. A voice service killed
outright says nothing, and the eyes close on the 1.5 s. The rule is the same
as for its ears: the camera may look exactly while the microphone may
listen.

Until #10152 the grant came as datagrams on the eyes' own socket,
`/run/pai-eyes/permit.sock` (`{"camera":true}`, `{"camera":false}`,
`{"close_receipt":N}`), under the same check; the owner's strict rule puts
all vision data on bus topics (#10152 c7726864919), so the socket is gone. A
unit from before it still passes `--permit-socket` to the eyes, which is
taken once and ignored, and still sets `PAI_EYES_PERMIT_SOCKET` to the
socket's path, which the voice takes as before for "given eyes" and says once
it no longer uses. The eyes subscribe as they start; after a start the camera
opens with the voice's next yes, within 0.5 s. Two dev lamps keep the socket
for now: lamp-4ace's and lamp-52e6's own units (`deploy/lamp-4ace`,
`deploy/lamp-52e6`, owned by first and fifth) pin October voice and eyes
builds that pair over it, and are left as they are until both parts are
re-pinned together; one re-pinned alone would leave the camera shut there
(`only_a_dev_lamp_pinning_both_parts_still_names_the_permit_socket`, and the
socket's row in `tools/private-path-check/paths.tsv` stays `keep` until
then).

**Only the voice service is heard there.** Any part in the bus's group
(`pai`: pai-skills, pai-cloud, pai-tasks' agents and the rest) and
root can publish on any topic, so the eyes take the grant from its one
writer only: they subscribe with `pai_msgs::CameraPermit::WRITERS`,
`pai-voice.service` run as root (`pai_bus::Bus::subscribe_from`,
[bus.md](bus.md), "Writers checked"). The kernel names each datagram's
sender. The subscriber's socket passes credentials from before it is bound
(`SO_PASSCRED`, `pai_bus::caller::bind_passing_credentials`), and each
datagram comes with its sender's pid and uid (`SCM_CREDENTIALS`,
`recv_with_caller`). Only root can attach credentials other than its own.
The sender's unit is read from its pid's cgroup when the datagram is read
(`pai_bus::caller::unit_of`). A datagram from anyone else, or from a sender
the kernel did not name, is passed over before it is parsed: it never
opens, keeps or extends the camera, and asks for no close receipt. Each one
is counted (`Permit::refused`). The first from each sender (by unit and uid,
up to 16 senders) is said once, by the bus in the eyes' journal, with
numbers and a unit name only, never what it sent:

```
pai-bus: voice/camera_permit: a message from pai-skills.service as uid 990 refused: only pai-voice.service as root may write it (1 refused so far)
```

The topic's kept file (`latest`), which any group member can write, is never
read by the eyes: a grant comes only as a datagram. There is no switch:
every lamp has the check, as it had on the socket (#10556). The check reads
one small file in `/proc` per datagram, about two a second. Credentials are
attached when the datagram is sent, but the unit is read when it is
received. A voice that says no and is gone before the eyes read it names no
unit, so that no is dropped and the camera closes on the 1.5 s. Only a stop
that ends the process that fast can do this; a mute leaves the voice
running. The eyes' unit must not hide other users' processes
(`ProtectProc=invisible`), or no sender would be named and the camera would
never open. Off Linux no sender is named, so nothing is heard. The simulator
and the virtual lamp don't run pai-eyes; their stand-in eyes
(`crates/sim/src/eyes.rs`) subscribe to `voice/camera_permit` with no writer
list, since one user runs the whole virtual lamp. Tests name the sender
themselves (`Bus::subscribe_from_naming`).

From the voice's send to the eyes' permit changing, a yes or a no takes
about 50 µs at p50 and 120 to 150 µs at p95 on the topic, against the
socket's 12 to 22 µs and 30 to 110 µs (Linux in a container on an M-series
Mac, release builds, 3 rounds of 500 each, `permit::tests::grant_latency`, a
bench run by hand; #10152). The topic adds its header, the publisher's look
at `subs/` (with each yes, as the voice says one every 0.5 s) and the
subscriber's checks: some 30 µs, against the 1.5 s a grant lasts and the
eyes' loop, which acts on a no at its next turn. A lamp's numbers are its
kit's.

For the onboarding privacy step the voice may follow its no with a no that
asks for a receipt (`{"allowed":false,"close_receipt":N}`). Once the camera
is shut, after the device's stop has
returned and never while it is open, the eyes say so on `eyes/camera_closed`
(`pai_msgs::CameraClosed`, `{"close":N,"released":true|false}`, with
`PAI_BUS=on`): `released` is whether that last stop (STREAMOFF, buffers
freed, file closed) returned without a fault; a camera not opened since the
eyes started is released. An ask that comes while the camera is open waits
for the next close. The eyes hold one ask at a time: a second ask before the
first is answered replaces it, and the first is never answered. Onboarding
then reads the first close as camera not proven when its 2 s wait ends,
which is the safe side. The publisher is kept alive on every turn of the
eyes' loop, camera open or shut (before, the looks kept only the faces'
alive, so with the camera open it lapsed), which is how the voice knows
these eyes give receipts
([onboarding.md](onboarding.md#physical-privacy-step-841)).

This is a narrower arrangement than the camera worker described in
[camera-runtime.md](camera-runtime.md), which takes its permission from the
interaction authority's own camera grant and hands frames to other
processes. The eyes use that crate's port for the device and nothing of its
frame link. Joining the two is still to do.

### The loop's pace (#8964, 15 Dec 2026)

While the camera is open the eyes' one loop reads the camera, writes
`camera/image`, offers Light-ASD its frames, makes the looks and keeps its
bus entries and sockets. It turned every 5 ms whatever came: 150 to 170
turns a second on lamp-6baf. On the looptimers diagnostic (lamp-vision-evals
`data/eyes-cpu-20261215/looptimers/`, 15 Dec 19:32) the turns' own work came
to about 4 points of a core with or without a face. That was the reads with
their real-time raise 1.36, the upkeep 0.88, the who socket 0.73, and the
checks, joints, permit and the time between turns about 1.3 together. A
frame comes only every 40 ms, and a look only follows one.

So the loop sleeps between the moments something is due (`pace`):

- **The next frame.** Its capture is the last frame's capture plus the
  frames' interval: the smallest gap between the captures of the last 50
  frames, and the opened mode's own (40 ms at 25 a second) until five gaps
  are known. A camera slower than its mode (a dim room, 15 a second in a
  mode of 25) is not polled for frames that are not coming, and one faster
  than its mode says is read on time. It can be read the smallest read delay
  of the last 50 frames after that. The loop
  wakes then (`pace::EARLY`, none before), but 5 ms early for the first of
  each 50 frames, and again for the next while that finds a frame sooner than
  the delay it learned: a slow first read does not stay the delay learned
  (`pace::tests::a_slow_first_read_does_not_stay_the_delay_learned`). It
  costs one empty turn every 2 s. Counting from the capture, not from
  when the last frame was read, keeps a long turn from making every later
  frame late too (a look takes 50 to 90 ms on the lamp, and the frames queued
  behind it are all read at the next turn).
- **A look.** While a frame is held, the loop wakes when the look is due
  (`LOOK_EVERY`, 250 ms, while following; `GLANCE_EVERY`, 600 ms, with nobody
  there). So the looks keep their cadence (four a second while following,
  `pace::tests::the_looks_keep_their_cadence`) and take the newest frame, as
  on the old pace. A look begun within 5 ms of its due time counts from that
  time (`pace::look_start`), so a turn's own work never pushes the next one
  later.
- **At most 40 ms apart** (`pace::MOST`). Once something is due or late,
  every turn is 5 ms apart as before (`pace::POLL`), and the same with no
  frame read yet.

At 25 frames a second and four looks, the loop turns 23 to 29 times a second
(looks of 10 to 86 ms; the frames that come during a long look are read
together after it)
(`pace::tests`).

**The camera still closes at once.** The sleep is the camera grant's own
wait (`permit::Permit::wait`). Any grant the voice gives (a yes, a no, a
receipt's ask), on `voice/camera_permit` or the `eyes/permit` service, ends
it as it is taken (`permit::Permit::apply`), so a no is acted on as soon as
it is heard, not at the sleep's end; and the sleep never outlasts the
permission (`permit::Permit::remaining`), so one that runs out (the voice
gone) closes the camera on time
(`permit::tests::the_loops_sleep_ends_when_the_voice_takes_the_camera_back`,
`services::tests::a_no_on_the_service_ends_the_loops_sleep_at_once`).

**What it costs:**

- A frame on time is read within 5 ms of becoming readable, as before: the
  loop wakes when it can be read. One that comes earlier than its fellows
  waits for the turn at the time its fellows are read.
- The bus's who calls (`eyes/who`, `eyes/known`; the who socket until
  #10152) and its queued messages are read at each turn. A who ask waits
  up to 40 ms for its turn instead of 5, well inside its callers' 300 ms.
- The ten-second line says the turns and how long after its capture each
  frame was read (p50 and p95): `N turns, each frame read p50 X p95 Y ms
  after its capture`.

### The runtime folder (#10243)

`/run/pai-eyes` holds what the eyes write while they run: nothing now (no
`who.sock` since #10152: every part asks the eyes on the bus's `eyes/who`
and `eyes/known`; no `frames.sock` since #10547; no `known` or `tellable`,
no sight file, `sight.jpg`, and no full look, `look.jpg`, since #10152). pai-seen and pai-npu
run as the same user (`pai`) and still hide it
(`InaccessiblePaths=-/run/pai-eyes`), a precaution now that it holds
nothing. A `-` path is skipped when it
is not there as the part starts, so the folder is made at boot by the
product's tmpfiles (`pai.conf`, `pai`'s, 0755), before any part
starts: pai-seen starts before the eyes. And the eyes' unit keeps it
across a stop (`RuntimeDirectory=pai-eyes`,
`RuntimeDirectoryPreserve=yes`): a folder removed under another part's
hide takes the hide with it (the kernel detaches a mount on a removed
folder), so the folder made again at the next start would be open to that
part. In place of the removal, the unit empties it at each start and after
each stop, a crash or a kill included (`ExecStartPre=` and
`ExecStopPost=`, `find /run/pai-eyes -mindepth 1 -delete`, as
`pai`), so no frame, full look, known name or socket outlives the run
that wrote it, as when systemd removed it. Nothing in it was ever kept
across a restart: the sitting is in `/run/pai-eyes-kept` ("A sitting
kept across a restart") and `camera/image`'s file in
`/run/pai-eyes-image` ("The camera stream"), each a folder of its own. A
reset that starts setup in place empties it too, the folder kept
(`reset::VOLATILE`, setup.md, "The reset"). Before this the folder was the
eyes' `RuntimeDirectory=` alone, and both gaps were open in the product: at
boot pai-seen started with no hide, and after any stop of the eyes (an
update, a restart on a crash) pai-seen and pai-npu were without it until
their own next start. That is read from the units and the kernel's rule,
not yet shown on a lamp.

## What the model sees

People standing at lamp-4ace on 2026-10-13 asked it "What you see in front of
you?" within their first minutes, and it answered that it could not see.

The model sees a picture only when the lamp takes a look. Take a look's
picture is a `camera/image` frame that the voice takes itself, 1280 by 960
on the product ("A full look" and "The voice's look from `camera/image`",
below; [second-voice.md](second-voice.md), "A look's picture from
`camera/image`"). The eyes keep no frame of their own for it, nor for any
other program: by the topic rule (#10152) every reader takes its picture
from `camera/image` ("The camera stream", below). The camera's frames are
complete JPEGs: checked on lamp-4ace at 320 by 240, 12 to 17 KiB, each
carries its own Huffman tables.

**The sight file, gone (#10152).** Until #10152, with `--sight-file PATH`
(`/run/pai-eyes/sight.jpg` on a lamp), the eyes kept the frame each look
was made from in that one file, 320 across, mode 0600, at most 64 KiB,
replaced whole at each look and removed when the camera closed. Its
readers have each moved to `camera/image` or gone:

- the voice's picture offered as a person begins to speak
  (`PAI_EYES_SIGHT_FILE`, the worker's `--eyes-sight`; off in the
  product): removed;
- pai-policy's picture with each attention question, in shadow
  (`--images`, `--sight-file`): removed;
- pai-control's `camera.snapshot`, and a camera stream with no binary
  frames: `camera/image`'s newest frame, as the camera made it (1280 by
  960, where the sight file was 320 across; [control.md](control.md), "The
  camera");
- pai-bridge's `camera/jpeg`: `camera/image`'s frame, as the camera made
  it (#10152).

So the eyes keep no sight file, and no longer encode and write a
320-across frame each look. `--sight-file PATH` and `--sight-from-look
on|off`, which units from before #10152 pass, are each taken once and
ignored, their values never read, with one journal line at start:

```text
pai-eyes: --sight-file is no longer used: the eyes keep no sight file, and every reader takes the camera's frame from camera/image (#10152)
pai-eyes: --sight-from-look is no longer used: the eyes keep no sight file (#10152)
```

Either one given twice is refused, as any option is ("unknown or duplicate
option"). The product unit (`deploy/product/pai-eyes.service`) and the
template (`deploy/units/pai-eyes.service`) pass neither. lamp-4ace's and
lamp-52e6's units pin eyes builds from before #10152 and still pass
`--sight-file /run/pai-eyes/sight.jpg`, so those builds still write it.

An update switches the parts one at a time, so old and new builds meet. A
new pai-control with old eyes works: old eyes say `camera/image` too. An
old pai-control with new eyes refuses every snapshot, and every stream
without binary frames, as "the camera is closed" until it is updated too:
it read the sight file. Old eyes keep writing `sight.jpg` until they are
updated.

Why the picture as a person begins to speak stayed off: a picture is
counted as tokens of the conversation and billed again with every turn
(over a request with two pictures the prompt outside audio grew by 506
tokens, lamp-4ace's first run), and it makes answers later. Measured on
lamp-4ace on 2026-10-13 with `sight_cost.sh`, first sound came a median
1.32 s after the end-of-speech decision without pictures (19 replies) and
1.78 s with one in every question (20 replies), and once a session's
history held one picture, every later answer in it was about as slow. So
it was switched off on lamp-4ace that day, and it stayed off in the
product: the model gets a picture only with a look.

A look's picture goes to the provider with what was said; with
`PAI_VOICE_SECOND_CONFIG` set and Gemini away, it goes to the second
voice's `llm_base_url` instead. The camera is still open only while the
microphone is permitted.

The character file has to say the lamp can see
([character.md](character.md)); without that the model has the picture and
still answers that it cannot.

### A full look (#836, off unless set)

At lamp-4ace on 2026-10-15 the owner held something up and asked "Hey Lamp,
what do you see?". The picture that went with the look was the working
frame, 320 by 240: the office, the person side-on, and nothing to tell what
was held up. The answer was wrong.

With `--full-look WIDTHxHEIGHT` the eyes' stream is opened at that size
instead of 320 by 240, and nothing else about the faces changes: the
detector shrinks every frame to its own 320 by 256, as it always could, and
every face size is a share of the picture. That size is the size of
`camera/image`'s frame ("The camera stream", below), which is take a
look's picture: the product passes `--full-look 1280x960`. Until #10152
the eyes also kept a working frame at 320 across in the sight file at each
look, for `pai-policy --images` (#873) and its other readers; they keep
none now ("What the model sees", above).

The eyes make no still of their own for a look (#10152). Take a look's
picture is a `camera/image` frame that the voice keeps itself ("The voice's
look from `camera/image`", below). Until #10242 the voice asked the eyes
for a still (`{"look_full":ID}` on the eyes' permit socket, gone since #10152), and the eyes waited
for the head to settle, made the still to fit 64 KiB and 1024 across (184
KiB at an asked side), marked it with the ask's id and kept it in
`--full-look-file` for 15 s. All of that is gone:

- `--full-look` alone sets the camera's size; it no longer needs
  `--full-look-file`.
- `--full-look-file PATH` and `--full-look-movement on|off`, which older
  units still pass, are each taken once and ignored, their
  values never read, with one journal line at start:

  ```text
  pai-eyes: --full-look-file is no longer used: the eyes make no still for a look, whose picture is a camera/image frame (#10152)
  pai-eyes: --full-look-movement is no longer used: the eyes make no still for a look (#10152)
  ```

  Either one given twice is refused, as any option is ("unknown or
  duplicate option").
- `{"look_full":ID}`, which a voice from before #10242 sent on the eyes'
  permit socket, asks nothing: that voice gets no still, and its look says
  the eye was shut. The socket itself is gone since #10152 (the grant is
  `voice/camera_permit`, "When the camera is open").
- Nothing is written to `/run/pai-eyes/look.jpg` or
  `/run/pai-eyes/full-look.jpg`, and the full look's journal lines ("a
  full look: W by H, N bytes, the head waited for N ms, made in N ms", "no
  full look: ...", "a full look asked for with the camera shut") are gone.
  The sight file (`/run/pai-eyes/sight.jpg`) went after them, once its
  readers had moved to `camera/image` ("What the model sees", above).

**The head's settling** (`pai_msgs::head_settle`, re-exported in
`pai_eyes::full_look`, where its tests and
`crates/eyes/tests/full_look_replay.rs` stay). A look's picture is taken
once the head has settled. The rule was first written for the eyes' still
(#842, #1251); the voice's look from `camera/image` waits by it now, and the
eyes wait for nothing.

1. The head is the body's. It already turns to the face the eyes see
   (`--gaze-socket`) and to a call (`--look-at-name on`); nothing new is
   asked of it. A look waits only while the head moves, as
   `body/joint_states` on the bus says:
   `base_yaw`, `head_pitch` or `head_roll` turning faster than 25 counts a
   second (two counts in the 80 ms over which the body works out a joint's
   speed), or asked to a place more than 64 counts from where it stands,
   with a reading older than 160 ms (two of the body's 80 ms periods)
   taken as moving. A head that has not moved since the ask and was not
   asked to is taken at once, with no fixed wait: the build before waited
   for 0.3 s of stillness on every look with a body (366 and 836 ms on
   lamp-52e6 with a turn, `verification/full-look-held-lamp-52e6-20261016`),
   and the first build also wanted each joint within 6 counts of its goal,
   so on lamp-4ace every still waited the whole 2 s (2,000 to 2,125 ms,
   #842). A head at rest stands short of its goal under its own weight
   (`head_roll` 7 counts on lamp-4ace,
   `verification/rest-glance-lamp-4ace-20261014/journal.txt`; `head_pitch`
   up to 36 counts on lamp-52e6,
   `verification/look-at-name-lamp-52e6-20261014`), and the body nudges its
   resting goals by up to 7 counts, all inside 64. Once the head has moved
   since the ask, a slow reading may be a pause inside the move (52e6 at
   18.88 s: base_yaw at -263 counts a second, then -25 and 0, then +225),
   so the look waits for 0.3 s with each head joint within 6 counts
   (0.0092 rad) of where it stopped, as it does when the body does not say
   how fast the joints turn. Replaying that 52e6 file (an ask every 10 ms,
   joints read at the ask and every 50 ms, a frame every 33 ms), a picture
   taken while the head turned: 15 of 522 asks with the head turning at the
   ask (15 before), 174 of 531 with it moving within 300 ms (82 before), 0
   of 3,070 with it still (73 before), and ask to still 17 ms at rest (349
   before). A head that moves again before the
   frame comes is waited for again. It waits at most 2 s in all. With no
   joint states on the bus (no body, `PAI_BUS` off on either side) it does
   not wait; a paused body's joints do not turn.

   With `head_of`'s `movement` argument (the eyes' `--full-look-movement
   on` while they made a still; no flag sets it now, and the voice's look
   passes it off) the head settles on
   movement only: no joint's distance to its goal counts, and what is
   waited for is the camera's aim turning faster than 25 counts a second
   about any axis: base yaw, head roll, and in the arm's plane head pitch
   plus shoulder less elbow (the three turn about parallel axes, the
   elbow's the other way round, `robots/lamp/urdf/lamp.urdf`). By speeds
   only; a reading without speeds watches the head's drift alone. An arm
   standing up raises the shoulder and the elbow together (lamp-52e6: both
   at about 150 counts a second, 551 and 474 counts in all, the aim 77
   counts off at the end) and carries the head up with its aim nearly held,
   so it is not waited for; the shoulder or the elbow alone, or one leading
   the other, is. Judged joint by joint, as #1251 first built it, the stand
   held the still to the 2 s bound: replayed on lamp-52e6's
   `look-at-name-lamp-52e6-20261014` (one ask every 10 ms, the joints read
   every 50 ms, a frame every 33 ms; `crates/eyes/tests/full_look_replay.rs`),
   waits at the bound were 14 of 4,113 off, 329 joint by joint and 36 by the
   aim. Of the 315 that only waited joint by joint, 307 were the stand and 8
   a shoulder easing back 25 counts at 38 to 100 counts a second; none was
   noise or a slow creep (a count of jitter reads 12 counts a second). On
   lamp-06c1 playing V1's roll the aim itself turns at 140 to 260 counts a
   second: 188 off, 451 joint by joint, 400 by the aim. The camera's rise as
   the arm carries it is not counted: at 0.24 m of arm and 160 counts a
   second it is under a pixel a frame at 1 m and 1024 across. The 0.3 s wait
   after a move, the 160 ms freshness and the 2 s bound are as above. Off,
   the head settles as described above and the arm is not read.
2. The picture is the first frame captured after that. No frame within
   2.5 s of the ask (`head_settle::GIVE_UP_US`) and there is none: the
   look then says the eye was shut (`NO_LOOK_NOTE`), rather than guess
   from nothing.

**The voice's look from `camera/image`** (#10152, the product owner's rule
that every program but the eyes takes its pictures from the camera's topic;
always so since #10242, with no switch). The voice never sends
`{"look_full":ID}` and reads no file of the eyes' for a look but
`camera/image`'s own; the eyes make no still for it. The voice waits for
the head itself, by the rule above (with `movement` off), reading
`body/joint_states` with every frame that comes (25 a second since #10314)
and every 50 ms without one, and the still is the first `camera/image`
frame captured after the reading that found the head settled: the
camera's own 1280 by 960 MJPEG (a median of 136 KB in the eyes'
recordings), as it is when it fits 184 KiB with the ask's id
(`pai_gemini::MAX_LOOK_IMAGE_BYTES`). One that does not (1.6% of the
recorded frames) is decoded and encoded again (`jpeg-encoder`, pure Rust)
at quality 85, 75, 65 or 50, the first that fits, each size tried at 50
first and shrunk by a quarter, by averaging, when even that does not fit
(`look_topic::fit`, as the eyes once made their still fit). It is marked
with the ask's id, a JPEG comment right after the start of the image,
`pai-look ID` (`look_topic::tagged`), so a still of an earlier ask kept
late is never taken for a newer one, and kept in the voice's own
`/run/pai-voice/look.jpg` (0600, its time the frame's capture). It is
removed 15 s after it was kept (`look_topic::KEPT`, as long as the worker
takes it for), or as soon as the camera's permission ends. 15 s is how
long a look may wait to begin (`sight::LOOK_BEGINS_WITHIN`): the eyes'
first build removed their still after 3 s, and on lamp-4ace on 2026-10-16
a look that began late went without it (#842). No picture is logged. A
side asked (`{"side":N}`, #941) is not made: the frame is the camera's
size. The eyes publish `camera/image` always with the bus since #10156
(before it, only with `PAI_EYES_CAMERA_IMAGE=on`). The eyes take a look
as pending while the voice listens on `camera/image` by its look's name
(`voice_look`, `ImageRef::LOOK_SUBSCRIBER`), which it does only while a
look waits (`full_look::look_listens`, read only when a try at the full
size is due): a stream fallen back to 320 by 240 is not closed to try the
full size (`full_look::Upgrade`) in the middle of a look. The voice's side,
its checks on each frame and its timing are in
[second-voice.md](second-voice.md) ("A look's picture from
`camera/image`"). The virtual lamp's stand-in eyes say `camera/image`
frames for its voice's looks as the eyes do
([simulator-lamp.md](simulator-lamp.md), "Take a look"). The sight file
is out too, since its last readers moved (#10152; "What the model sees",
above).

The stream is not switched to a larger mode for a look and back. On UVC a
mode switch is a stop and a start, and lamp-52e6's camera often fails to
start again for 6 to 18 minutes (#763), which would leave the lamp unable to
see faces. One mode, opened once, costs a larger decode on every look
instead, and nothing at the moment of asking.

A camera that does not open is tried at the full size six times (thirty
seconds, one try every five), then at 320 by 240 and the full size in turn
(`full_look::full_next`): a moment's refusal still ends at the full size,
and one that lasts minutes (lamp-52e6 and lamp-4ace refused StreamOn for 6
to 18 minutes after a close, #763; lamp-4ace 169 times in 14 minutes on
2026-10-16) lets the eyes see at 320 by 240 as soon as the camera allows,
with a look's picture then whatever that stream gives. A stream at 320 by 240 for
want of the full size is closed and tried at the full size once
(`full_look::Upgrade`) after it has run 10 minutes with nobody in view and no
look waiting for its frame, so nobody sees the eyes shut; if that does not open, it is
back at 320 by 240 by the turns above and the next try is 30 minutes later,
then every hour. One journal line for each try ("closing the camera to try
the full size again (try N)") and the usual "camera open, W by H" after it.
After six opens in a row that did not open, the tries come every 15 s
instead of every 5 (`reopen::retry_after`), said once ("the device seems
stuck"), and "camera open again after N opens in a row that did not" when it
opens: on lamp-52e6 on 2026-10-20 a mute was followed by opens refused at
`StreamOn`, `SetInterval`, `RequestBuffers` or `Controls` until a reboot, a
restart of pai-eyes included (#1941, row 17). Each ioctl returned, only
late: pai-eyes was not hung, the device was. A stuck camera's USB
device is reset (`pai_camera::linux::reset_usb`, USBDEVFS_RESET), as an
unplug would: at the sixth failure, then at most once every ten minutes
(`reopen::reset_now`), never a reboot. It is found by `--usb`'s topology, or with the ids alone the port the camera was found on at that open (also when it has since lost its capture node, as a probe failing after a reset would leave it)
and reset only when its vendor and product are the expected ones; the
journal says "camera's USB device … reset" or why not, and health counts it
(`camera_resets`). The eyes' user needs write access to the camera's USB
node, which the lamp's udev rule gives `video`
(`robots/lamp/rootfs/etc/udev/rules.d/99-lamp-device.rules`). A lamp that
gets the rule by update has it only after its next boot or a replug of the
camera (an update reloads rules and triggers nothing,
[install.md](install.md)); until then each reset says `not reset: Io(13)`. A
reset is never done while seeing is not permitted (a mute or the switch
closed): one that falls due then waits for the first failure after seeing is
permitted again. Health counts the resets since the camera last opened.

**The camera's helper** (#2892, `--camera-helper`, `camera_helper.rs`). On
lamp-52e6 on 22 Oct (11:11, Sixth) a voice restart that dropped the camera's
permit left every open refused (`DeadlineExceeded` at `StreamOn` or
`Controls`) until the camera's USB device was **re-authorized** by hand, a
step stronger than the reset, and lamps whose udev rule predates the line
above (lamp-75c9's) can't reset it at all. So with `--camera-helper` (the
product's, `/run/pai-eyes-camera/camera.sock`), after three opens in a
row that did not open (about 10 s at the 5 s retry) while seeing is
permitted, the eyes ask the camera's helper, on a thread of their own so the
loop never waits (at most 5 s for its answer), then at most once a minute
while they go on failing (`camera_helper::ask_now`), and say its answer once
("its helper asked to re-authorize its USB device: …"). The reset above runs
as before.
- **The helper** is `pai-eyes reauthorize-camera --usb
  VENDOR:PRODUCT[@TOPOLOGY]`, root's, started by `pai-eyes-camera.socket`
  (`deploy/product/`, root and the group `pai` may connect) for each ask
  as `pai-eyes-camera@.service`, with the same camera as pai-eyes' own
  unit (`01da:5875`, held by the install test). With a port
  named it acts at that port only, never at a camera with the same ids
  elsewhere, and checks that the device there under `/sys/bus/usb/devices`
  has that `idVendor` and `idProduct`. With none (#4074: the camera is on
  `3-1.1.4` on lamp-4ace and lamp-52e6, `3-1.3.4` on lamp-a63e and
  lamp-dbda), it finds the one USB device with those ids on any port,
  looking only at devices' own entries (not a root hub's `usbN`, not an
  interface's `3-1.1.4:1.0`), and touches none when there is none or two
  (`camera_helper::reauthorize_any`), the eyes' own rule. Then it writes
  its `authorized` 0, then 1 half a second later, as an unplug and a plug
  would, and answers one line: `{"reauthorized":true}`, or `false` with why
  (`too_soon` with `ago_s`, `no_device`, `not_the_camera`, `several`,
  `error`). The product's helper unit names `01da:5875` with no port, as
  the eyes do: every channel carries a helper that takes the ids alone since
  stable 8250 (#4077), so a lamp whose camera is on another port is
  re-authorized too.
- **Narrow:** it reads nothing from whoever connects, so it can't be pointed
  at another device; a port that isn't digits, `-` and `.` makes no path; at
  most once a minute by the time it keeps in `/run/pai-eyes-camera/last`,
  written before the device is touched; no capabilities, no network, nothing
  else writable but that folder and sysfs.

The size is at most 3264 by 2448, the camera runtime's bound
([camera-runtime.md](camera-runtime.md)); larger is refused at start. On
lamp-52e6 on 2026-10-15 the first build asked for 1280 by 960 against the
runtime's old bound of 1280 by 720: every open at the full size was refused
before the device was touched ("camera did not open: InvalidData None"),
and the eyes ran at 320 by 240. With the height raised, the second run was
refused at SetFormat: the camera sizes a 1280 by 960 MJPG buffer at
2,457,600 bytes (two a pixel; `v4l2-ctl` on lamp-52e6), over the runtime's
2 MiB frame bound, then 4 MiB. The eyes' frame buffer is that size. Since
#941 the bound is the camera's largest listed mode, 3264 by 2448, and the
frame bound 16 MiB (two bytes a pixel is 15,980,544 there; the frame buffer
is allocated zeroed, and only what a frame uses is touched).

Measured on a laptop (Apple M-series, release build), not on a lamp,
while the eyes made a still (before #10152): a 1280 by 960 synthetic frame
of 548 KB made into a 768 by 576 still of 58.5 KB in 38 to 65 ms. The
voice's look now sends the camera's own frame when it fits 184 KiB, and
fits the rest the same way ("The voice's look from `camera/image`",
above). What the larger decode costs on every look, in time and heat, is
to be measured on the lamp before the switch is left on (the eyes' ten-second line gives the
milliseconds a look): at 320 by 240 a look takes 64 to 81 ms on lamp-52e6
today, and a frame of 1280 by 960 has sixteen times the pixels to decode.
That time is how quickly the head follows a face and what is left for the
voice. Compare it, and the eyes' processor time, at both sizes on lamp-4ace
and lamp-52e6 and write the numbers here; if the full size is too slow,
640x480 is the knob.

On the voice service's side, a look's still is taken from `camera/image`
by the voice itself, when the lamp says it will look, or when a skill's
tool that looks is called (#941), whatever the model says then ("The
voice's look from `camera/image`", above;
[speaking-first.md](speaking-first.md), "Taking a look"). `--full-look`
sets the camera's size, which is the size of that frame. Privacy is
as before: the still goes with the one look it was taken for, is on the
lamp for at most 15 s, in memory, and is never kept or logged.

#### A larger picture for writing on paper (#941)

Desk tutor reads handwriting, which a 1024-across still of a page (the
eyes' still, until #10242) did not keep. A look's picture is the camera's
own frame, as large as `--full-look` runs it (the whole frame of a camera
run at `--full-look 3264x2448`), up to 184 KiB instead of 64. Why 184
KiB: the provider worker sends a still as base64 in one websocket message, and `pai_gemini` bounds every message at
`MAX_WIRE_BYTES`, 256 KiB (its write buffer `MAX_WIRE_BYTES` + 4 KiB, so a
larger message fails to send). 184 KiB is 245 KiB as base64, which leaves
room for the look's note (`MAX_NOTE_BYTES`, 1 KiB) and the JSON. Google's
own request bound is far above that; the 256 KiB message bound is the real
one. The voice takes it: a full look's still is read up to 184 KiB
(`sight::fresh_up_to`) and goes in the look's written turn up to
`pai_gemini::MAX_LOOK_IMAGE_BYTES`, 184 KiB, the turn refused if it is not
one message under `MAX_WIRE_BYTES`. Pictures with speech (`try_image`) stay
at 64 KiB. One look may still ask a side (`sight::Look::side_next`, a
skill tool's `look = { side = N }` once #984 carries it;
[speaking-first.md](speaking-first.md)). No side is made: the picture is
the camera's own frame, and the voice's journal says a side was asked. The
eyes made a still at an asked side until #10242; `PAI_LOOK_FULL_SIDE=N`,
which asked a side for every look, went with it (#10152).
What the model makes of it is set by its own media resolution:
`small_pictures` (`MEDIA_RESOLUTION_LOW`) would undo the detail.

The camera runs at the large size all the time rather than switching for
the one look. A switch is a stop (`DRIVER_TEARDOWN_BUDGET_US`, 250 ms
bound, #921) and a start (about 50 ms on lamp-52e6, past 100 ms for minutes
after some closes, #911, up to `OPEN_BUDGET_US` 2 s), then the first frames
while exposure settles, and the same again to go back: from about 0.3 s to
past 4 s added to a look, and on lamp-52e6 and lamp-4ace a start after a
close is refused for 6 to 18 minutes now and then (#763), which would leave
someone sitting at the desk with the lamp unable to see them. One mode costs
the decode instead, on every look. Measured on a laptop (Apple M-series,
release build, `full_look::tests::the_camera_s_largest_frame_fits_the_larger_bound`,
a test that went with the eyes' still, #10152), a synthetic 3264 by 2448
frame of 3.27 MB, noisier than a page of paper: the detector's decode 37
to 50 ms (one run 227 ms), the working frame 41 to 62 ms, and the eyes'
still of 1377 by 1033 and 186,605 bytes in 222 to 509 ms (500 ms before
the quality-50-first order). That is six and a half times 1280 by
960's pixels, and a look decodes the frame twice (detector and working frame); at
320 by 240 a look takes 64 to 81 ms on lamp-52e6, so expect several hundred
ms a look on the lamp, fewer looks a second while a face is followed, and
more heat. Still to be measured on lamp-52e6: the rate the camera gives at
3264x2448 (the eyes ask for 25 a second, their one rate since #10152), a look's ms and the eyes'
processor time at 1280x960 and 3264x2448, and how long the voice takes to
fit a frame that large (`look_topic::fit`). A
still that takes longer than the voice service's `STILL_WAIT` (2.6 s from
the ask, with up to 2 s of it settling) goes unsent. If the large size is
too slow, 2592x1944 or 2048x1536 are the knob.

### The look's decode: half scale, the face's own pixels at full size (#8964)

A look used to decode the whole frame with `zune-jpeg` and keep one pixel
in sixteen for the detector's picture. At the product's 1280 by 960 that
decode was the main thread's largest cost on lamp-6baf (15 Dec looptimers):

- 23.2 ms of CPU a look with a face, 6.80 points of a core;
- 27.5 ms with nobody in view, 4.57 points.

The whole frame was decoded each look because the known hold aligns a print
check's face at the frame's size. The camera stays at 1280 by 960 (the
product owner, 15 Dec); only the look's own decode changed
(`look_decode.rs`):

- **The detector's picture** is decoded straight at a DCT scale by
  libjpeg-turbo (`mozjpeg-sys`, already linked for Light-ASD). It uses the
  largest scale that still leaves twice the picture's size each way
  (`look_decode::denominator`): 1/2 for 1280 by 960, so 640 by 480. Every
  other pixel is then taken (`Picture::from_rgb`). Each of the picture's
  pixels is so the mean of the two by two frame pixels at the one the whole
  decode took, where it used to be that single pixel. The mesh and Blendshape
  V2 crops are cut from this picture, as before.
- **The face's own pixels at the frame's size** are decoded only when the
  look reads them (`LookPixels`, `look_decode::region`). Before decoding, the
  frame is cut at its restart markers to the rows needed (`asd::rows`, as
  Light-ASD does), with a margin of 24 pixels kept round them. The readers
  are:
  - a print check under the known hold (`who::align_full_region`);
  - the sitter's print and FER+'s face, through the old picture's nearest
    mapping (`Region::nearest`), so they read the very pixels they read
    before;
  - the mouth's crop with `PAI_EYES_MOUTH_FULL_LOOK=on`.
- **A frame libjpeg-turbo refuses or warns on** is decoded whole by
  `zune-jpeg`, as before.
- **The ten-second line** ends with both counts: `; N face regions decoded at
  the frame's size, M whole frames for want of libjpeg-turbo's`.
- **Nothing is kept past the look.** A region's cut is zeroed as soon as it
  is read.

**Measured on this Mac** (`examples/look_half_check.rs`, on the recorded look
frames with a near face in `solo-20261202`, `two-person-20261204` and the
monitor run `talk10-20261210`; the models on the CPU on every third frame),
against the whole decode (A):

- **The decode, p50:** 4.34 to 3.13 ms (solo), 4.28 to 3.06 ms
  (two-person) and 3.74 to 2.65 ms (monitor). A print check's look, with
  its region, took 4.05, 3.99 and 3.58 ms.
- **What is measured, H against A:** the half-scale picture's (H) largest
  face, its five marks, the mesh's mouth openness and the print aligned at the
  frame's size.
- **The noise those measures have:** an equally right picture of the same
  frame, shrunk from the next pixel each way (S). S moves further from A than
  H does on every measure:
  - IoU: 0.964 against 0.941 (solo), 0.964 against 0.943 (two-person),
    0.974 against 0.961 (monitor);
  - the marks' shift, p50: 0.47 against 0.83 picture pixels (solo), 0.42
    against 0.78 (two-person), 0.30 against 0.56 (monitor);
  - the print's likeness to A's, p50: 0.979 against 0.958 (solo), 0.980
    against 0.959 (two-person), 0.989 against 0.978 (monitor).
- **Near faces counted differently:** in 5 of 1,451 frames against S's 8
  (solo), 25 of 1,349 against 34 (two-person), and 0 against 0 (monitor).
- **The person moving, for scale:** A's print against the last modelled
  frame's, about a second earlier, is 0.89, 0.86 and 0.82 p50.

#### With the gaze on: the whole frame, by libjpeg-turbo (18 Dec)

With the gaze on (`PAI_EYES_NPU`'s `,gaze`, the product's), the gaze's crop
is cut from the frame at its own size, so each look decodes the whole frame
and shrinks the detector's picture from it (`look_decode::whole`), the
picture's pixels as `Picture::from_jpeg_full` takes them. That decode was
`zune-jpeg`'s, the eyes' largest cost with a face on lamp-9e5f (17 Dec,
eyesprof2: 5.8 points of lamp-eyes' 37.5;
`eyesprof2/categories-1217-1750-face.txt` and
`eyesprof2/eyesprof2-1217-1750-summary.txt` in the pre-release
`lampos-rows-11518`, which holds every file this section's figures come
from). It is now libjpeg-turbo's, the
same `mozjpeg-sys` the half-scale picture and Light-ASD use, with its
defaults: the accurate integer IDCT and fancy upsampling, NEON on the lamp.
A frame libjpeg-turbo refuses, warns on or gives fewer rows of is
`zune-jpeg`'s whole frame, as before, and counted in the ten-second line's
`M whole frames for want of libjpeg-turbo's`.

A look the hands want (`hands_look`, #10791's palm and hand, which came to main
after this section's lamp figures were taken) decodes the same whole frame, so
it is libjpeg-turbo's too, with the gaze on or off. The figures below were
measured with the gaze's whole frame only.

- **Its cost on the lamp** (lamp-9e5f, 18 Dec 09:13, `examples/decode_bench.rs`
  on 30 of the camera's own 1280 by 960 frames, read in memory from
  `camera/image`'s file and never written; CPU ms a frame, p50, the eyes
  running beside it; `decodebench-1218-0913.txt` in `lampos-rows-11518`):

  | | small core (cpu 0, A55) | big core (cpu 6, A76) |
  |---|---|---|
  | `zune-jpeg` and the picture (before) | 31.61 | 11.17 |
  | libjpeg-turbo and the picture (now) | 22.65 (−28%) | 10.16 (−9%) |
  | `zune-jpeg`'s decode alone, into a buffer kept | 27.48 | 9.48 |
  | libjpeg-turbo's decode alone | 19.50 (−29%) | 9.06 (−4%) |

  The look's main thread ran on the small cores in all 25 of its core
  readings (`eyesprof2-1217-1750-summary.txt`, "main ... little:25"). The
  picture's shrink from the frame (`Picture::from_rgb`) is the same on both
  sides: about 3.1 ms there (22.65 against 19.50), 1.1 on the big core.
- **Not the same bytes:** on the camera's frames (1280 by 960, 4:2:2), of
  the frame's RGB bytes 2.6% differ from `zune-jpeg`'s, by at most 8 or 9
  levels, 0.034 on average over all bytes; the picture's 3.0%, by at most 7.
  These bounds hold for those frames only: 4:2:0 frames and sizes not a
  whole number of MCUs differ more (the review's estimate, at a frame's
  edges above all; not measured here). Where: the two IDCTs differ by one level
  in 0.39% of luma bytes (grey alone); chroma upsampling adds the most (in
  YCbCr after upsampling 1.8% differ, at most 4, 93% of them chroma); the
  colour conversion's rounding the rest. The detector, the mesh's mouth
  crop and the gaze read that picture or that frame. A print and the
  full-look mouth read their own region at the frame's size (`LookPixels`),
  libjpeg-turbo's on main as here, so only the marks they are aligned by
  can move.
- **What the eyes decide** (`examples/look_whole_check.rs`, offline on this
  Mac, the models on the CPU standing in for the NPU's, on every look of
  `solo-20261202` (4,952 looks), `two-person-20261204` (4,344) and the
  monitor run `talk10-20261210` (1,613); `look-whole-check-2.txt` in the
  pre-release `lampos-rows-11518`, which holds every file this section's
  figures come from): libjpeg-turbo's frame (W) against `zune-jpeg`'s (A),
  beside S, `zune-jpeg`'s frame with the picture taken from the next pixel
  each way, as right a picture as A's, so the noise any change of picture
  brings. Each reader reads as the look does: the picture for the detector
  and the mouth's mesh, the frame for the gaze, and a print, as the look
  reads it, libjpeg-turbo's region (`LookPixels`) aligned by that way's
  marks. The picture's bytes differ from A's in 2.8 to 3.4% (at most 8 to
  23 levels, 0.04 on average) for W, 47 to 59% (at most 242, 3.1 to 4.5)
  for S. W moves a few looks that sit on a bar, 5 to 25 times fewer than
  S; it never changed the name the eyes decide:

  | looks whose decision differs from A's (W, S) | solo | two-person | talk10 |
  |---|---|---|---|
  | the count of near faces | 1, 25 | 7, 113 | 0, 1 |
  | a reported face in one and not the other | 0, 17 | 7, 97 | 1, 21 |
  | the lips' state (open, between, shut) | 106, 884 | 95, 689 | 39, 243 |
  | the speaking read (STEADY and the lips, a line heard) | 7, 132 | 12, 151 | 28, 168 |
  | a print over the match bar (0.363), look by look | 5, 63 | 44, 390 | — |
  | a print over the hold's bar (0.30), look by look | 4, 48 | 17, 187 | — |
  | the gaze's voted looking | 16, 283 | 11, 199 | 4, 30 |
  | what the activity says | 0, 20 | 0, 83 | 0, 560 |

  The speaking read is the eyes' own (`bus_out::message`, the product's
  STEADY and HEARD) with a line heard at every look and no Light-ASD: the
  read as it decides when Light-ASD has no verdict; it said yes in 88, 157
  and 457 looks on A and 86, 158 and 451 on W. SPAN, which decides from
  the voice's line and the one near face, moves only with the count of
  near faces above. The reported face's IoU with A's, p50: 0.9985 (S
  0.953); its marks 0.026 picture pixels apart (S 0.82); the print's
  likeness to A's 0.9997 (S 0.958); the gaze's angle 0.11 degrees apart
  p50, 0.94 p95 (S 1.29 and 7.4); the same stood-up events. The identity
  decision itself (`pai-eyes-replay --decode turbo` against `zune`, the
  product's unit; `compare-identity.txt`): the same name in all 4,952 and
  4,344 looks; in two-person the near face differs in 6 looks (two faces
  near the same size, or one at the size bar) and the path in 1, nobody
  named either way. The replay prints from each way's whole frame, its own
  path, so it moves the print more than the look, whose region is
  libjpeg-turbo's on both sides. Light-ASD's crops are its own grey
  decode, untouched; only the looks' boxes could move. On the AMI meetings
  it was measured on (352 by 288; no 25-a-second lamp recording at 1280 by
  960 is kept; `asd-boxes-*.txt`, `compare-asd.txt`), its boxes moved 0.06
  to 0.09 pixels p50 (S 1.9 to 2.2) and its speaking verdict differed in
  10 of 817 seconds and 1 of 963 (S 33 and 9).
- **Tried and not taken:** libjpeg-turbo's merged upsampling (19.50 to 17.49
  ms on the small core; its bytes up to 20 levels from `zune-jpeg`'s; in the
  check above about as many decisions as W, the activity's in 8 looks of
  two-person against none, and a little further on each measure), its
  fast IDCT (14.93 ms, 58% of bytes differ) and `zune-jpeg`'s grey (15.22
  ms): every reader of this frame needs its colour.
- **Its lamp check comes before the merge:** the eyes with and without it,
  ABBA with the face clip and its voice (lamp-vision-evals
  `data/eyes-decode-20261218/run.sh`); its figures come here then. The
  figures above are the bench's and the expected points, not the eyes'
  own share of a core.

## Which face

The detector is YuNet (`face_detection_yunet_2023mar.onnx`, 232,589 bytes,
SHA-256 `8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4`),
the model the old runtime used, run with `tract-onnx` as the endpoint worker
runs its model. The file is checked against that size and digest before it is
parsed; it is not in this repository (`hal/drivers/tracking/models/` in the
old runtime's tree has it).

A detection counts as a face from a score of 0.6. Boxes that overlap by more
than 0.3 are one face; a box that is not a number or lies off the picture is
dropped. Of the faces left, the largest whose height is 15% of the
picture's or more is the one reported: somebody at the lamp, not somebody
across the room. With several people near, that is whoever is nearest the
camera, and it can change from look to look.

### YuNet on the NPU (`PAI_EYES_NPU`, #8964, off unless set; on in the product)

The same detector can run on the lamp's NPU instead of the CPU. The CPU
run (tract) takes about 57 ms a look on lamp-dbda; the NPU about 2 ms
(lamp-6baf, 4 Dec, below). `PAI_EYES_NPU` is `off` (unset, empty or `off`;
anything else is off and said once in the journal), `shadow` or `on`.
The product sets `on,mesh,print,asd,gaze,expression,activity` in both
`pai-eyes.service` and `pai-npu.service` (`on,mesh,print` since 8 Dec,
`,asd` since #9157's switch-on, `,gaze` since #10529's, [whether a face
looks at the lamp](#whether-a-face-looks-at-the-lamp-gaze-10529),
`,expression` since #1671's: the seems read's expression model, "The mood:
the expression model beside Blendshape V2" below; `,activity` since
#10529's: "The activity read" below):

- **off:** nothing of this runs. Each look runs the CPU detector alone,
  exactly as before (`pai_eyes::npu::Npu::from_environment` is `None`, and
  the look calls the detector as it did).
- **shadow:** each look runs the CPU detector as before, and its faces are
  the look's: the body, the bus and recognition see only them. The same
  picture is also sent to pai-npu's `faces` socket and the answer compared.
  Every 10 s the journal says, in one line: the looks compared; the faces
  each found; the faces both found, those the NPU missed and its extras
  (paired one to one, best overlap first, at an IoU of 0.5 or more); the
  pairs' mean and least IoU; the five marks' mean and largest drift in the
  picture's pixels; each path's p50 and p95 time; and the NPU's failures by
  why. Nothing is said for 10 s without a look.
- **on:** the NPU's faces are the look's. A look the NPU gives none for (no
  socket, a refusal such as `private`, `rate`, `busy` or `unavailable`, an
  answer later than 150 ms, cut short or of the wrong shape) is the CPU
  detector's instead; a `faces` `rate` with 40 ms or less to wait is waited
  out first ("Waiting out the pace", below). Every 10 s the journal says how many looks each
  answered and why the NPU failed.

What goes and what comes back (`crates/eyes/src/npu.rs`):

- **The picture as it is.** The picture's planes, 320 by 256, blue, green
  and red, each value 0 to 255 (`picture.rs`), go as 245,760 bytes, after
  one JSON line naming them. Nothing else of the look goes, and nothing is
  kept.
- **YuNet's raw outputs back.** pai-npu answers with the model's twelve
  output tensors, not faces (npu.md, "faces"). They are read through their
  own quantisation (int16 fixed point), each output's channels put back in
  the ONNX model's order, and decoded by `faces::decode`: the same function
  the CPU's outputs go through, with the same 0.6 score, 0.3 overlap and
  sanity checks. One decode serves both, so the two paths can't be judged by
  different rules.
- **Bounded.** One ask at a time on the look's thread, connected, written and
  answered within 150 ms; in `shadow` the CPU still runs, so a look is the
  CPU's time plus the NPU's (about 3 ms).
- With `,asd`, the eyes still send `next_ms` and `shares` for compatibility
  with older NPU services. The current service ignores them and the eyes
  keep their normal cadence and existing encoder wait.

**The face mesh too (`,mesh`).** With `shadow,mesh` or `on,mesh` (`,mesh`
after `off`, or alone, is off and said), the mesh of the largest face is also asked of
pai-npu's `mesh` on the same socket (npu.md, "`mesh`"): its crop as
`mesh::crop_of` cuts it, as bytes (each value times 255, rounded), and its
1434 landmark numbers back, the same numbers in the same order as the CPU's
mesh gives them, so `mouth_open`, the speaking read, Blendshape V2's points
and everything after them take them unchanged.

- **The eye gate:** only a face whose eyes are `MESH_LEAST_EYES_PX` (12) px
  or more apart in the picture the detector ran on goes to the NPU; a
  smaller one is meshed on the CPU, as before, and counted. On lamp-6baf's
  pack of 252 crops from a recorded session (4 Dec), from 12 px the NPU's
  landmarks were 0.15 px mean and 0.33 px p95 from the CPU's (every step's
  p95 under 1 px, the worst 0.75 with the head down) and `mouth_open` within
  0.0036; under 12 px, single points up to 28 px off. There the CPU's own
  mesh moves as much for one level of camera noise (the float model's p95
  5 to 11 px in the dim, head-down and working steps): the small faces are
  not trusted to either path. The speaking read judges faces from 16 px
  (`LEAST_MESHED_EYES_PX`), so every face it reads is on the NPU's side of
  the gate; the seems read takes faces from 10 px (`READ_EYES_PX`), so its
  10 to 12 px faces stay on the CPU's mesh.
- **`PAI_EYES_MESH_SMALL_SKIP=on`** (off unless set; on in the product's eyes unit since #9750, where it acts with #9746's `PAI_EYES_NPU=on,mesh,print`; only with `,mesh`):
  a face under `MESH_LEAST_EYES_PX` is not meshed on the look at all,
  instead of on the CPU, and the mesh's minute line ends with how many
  (`N faces under MESH_LEAST_EYES_PX not meshed`). No reader of the look's
  mesh takes such a face: the speaking read judges meshed faces from 16 px
  in the mesh's pixels (with `PAI_EYES_MOUTH_FULL_LOOK`, off in the
  product, a face whose eyes reach 16 px in the full frame's pixels is
  never skipped: `Npu::skips_mesh` takes the mesh's scale), and a
  Blendshape V2 seems read due on one (10 to 12 px) meshes its crop
  on the seems thread, at most every 2 s, as for any face the look did not
  mesh, so its reads stay as they were. What changes is a speaking window
  with such a look in it: it is no longer meshed on every look, so it is
  judged on the corners' 24 px floor (`LEAST_EYES_PX`), not the mesh's
  16 px. Why: on lamp-6baf's soak B (7 Dec, `on,mesh,print`) pai-eyes
  took 40% of a core at the median of 103 minutes with a face, and in the
  13 minutes that logged the mesh it was 19.7% + 0.119% for each CPU mesh
  a minute (r = 0.98): about 71 ms of a core each, about 170 a minute for
  a face side-on at the desk. Measured: on lamp-6baf (8 Dec, #9750's ROW
  at `5e2523063a`), the owner side-on, pai-eyes 47.2% of a core at p50
  without it and 17.3% with it, the same sitting; and the 2 to 4 Dec attention recordings replayed with the skip
  simulated (the largest face under 12 px left unmeshed: 8,808 of 18,008
  looks) read speaking the same as without it, 14 of 31 talking
  stretches caught and 2 of 377 silent ones flagged either way, 20 of
  19,884 looks changing state.
  Set without the NPU's mesh it does nothing: with `PAI_EYES_NPU` off
  nothing is said, and with the NPU asked without `,mesh` the eyes say so
  once at start (`npu::small_skip_note`).
- **`shadow,mesh`:** the CPU's landmarks are used; the NPU's are compared,
  and every minute the journal says, in one line: the faces compared, the
  landmarks' mean and largest drift in the crop's pixels, `mouth_open`'s
  mean and largest difference and how many reached half the speaking bar
  (0.0075), both paths' p50 and p95, the faces under
  `MESH_LEAST_EYES_PX` kept on the CPU, and the NPU's failures by why.
- **`on,mesh`:** the NPU's landmarks are used; a face the NPU gives none for
  (a refusal, no socket, an answer later than 150 ms or of the wrong shape)
  is meshed by the CPU instead, and every minute the journal says how many
  faces each meshed and why the NPU failed.
- **What stays on the CPU:** the crop (the turn to the eye line and the
  bilinear 256 square), `mouth_open` and everything after the landmarks,
  the Blendshape V2 model (on its own thread; its input is 146 points, not
  a frame), and the seems thread's own mesh of another face's crop.

The models are the int16 conversions made by `models/training/npu-yunet/` and
pinned by pai-npu (npu.md, "faces", "`mesh`" and "`print`"). In ACUITY's simulator and then on lamp-6baf, it
matched the float model's faces. On lamp-6baf (4 Dec, the vision builder's
pack of 150 frames from a recorded session) it found all 129 faces the
float model found, with no misses or extras, a mean box IoU of 0.9988
(least 0.890), landmark drift of 0.020 px mean (1.87 px largest) and
scores within 0.0005, in 1.8 ms p50 and 2.3 ms p95 on the NPU (2.0 and
2.6 ms wall). The EVAL is on #8964. The live switch ran on lamp-6baf on
4 Dec, through drop-ins on #9605's build, with its person at the desk. In
`shadow` the NPU agreed with the CPU on every face: in one 10-minute run,
all 2,666 faces of 2,647 looks, none missed or extra (IoU 0.9994 mean,
0.867 least), 58.6 ms p50 a detection on the CPU against 6.3 ms on the NPU;
in another, IoU 1.000 mean and least and landmark drift 0.00 px mean
(0.05 px largest), 67 ms p50 on the CPU against 7.0 ms. In `on` the NPU
answered every look, 39 to 40 each 10 s, with no fallback to the CPU, and
pai-eyes went from about 70 % of one core to 56 %.

**Where the models come from.** pai-npu fetches both from the Store, as
`pose`'s model is fetched, while `PAI_EYES_NPU` in its own environment asks
for them: the same switch, the same line in `pai-npu.service` and
`pai-eyes.service`, off in both (npu.md, "`faces`" and "The product unit").
Only the models this build pins by SHA-256 are fetched and run, and they are
kept in `/var/lib/pai-npu/models/`, which a reset wipes. Until a model is
kept (its first fetch, or the Store not yet serving it), the NPU answers
`unavailable` and the eyes use the CPU's detector and mesh for those looks,
counted as any fallback is.

`,mesh` ran live on lamp-6baf the same day, through drop-ins on #9611's build.
In `shadow,mesh`, 12 faces from 12 px were compared: landmark drift 0.43 px
mean (4.33 px largest) and `mouth_open` within 0.0011 of the CPU's, under a
tenth of the speaking bar (0.015). In `on,mesh`, with its person at the
desk, the NPU meshed 200 faces in a minute with no fallback, a look took
0.08 to 0.15 s instead of about 0.2 s, and pai-eyes went from about 70 % of
one core to 51 %.

**The face print too (`,print`).** With `,print` after `shadow` or `on`
(`on,mesh,print`, `shadow,print`), or `,print=shadow` for the print's own
mode while the rest is `on` (`on,mesh,print=shadow`), each recognition
check's aligned face (`who::align`, or `align_full`) is also asked of
pai-npu's `print` on the same socket (npu.md, "`print`"): the face's f32
values, and back its print (SFace's 128 numbers), made of length one as the
CPU's is. `print` alone, after `off`, twice, or any other word is off and
said.

- **Only recognition checks.** The sitter's print (`activity`) and photos
  stay on the CPU. A print that may be kept is the CPU's too
  (`npu::print::may_ask`):
  - while a face is being remembered;
  - while a face from a photo waits for its person's yes: a check's print
    that matches it is kept with it on that yes.

  So every kept print stays a CPU print. That is what the NPU's prints were
  measured against.
- **`print=shadow`:** the CPU's print decides, and the NPU prints the same
  face. Every minute the journal says, naming nobody:
  - the faces compared;
  - the cosine of each face's two prints, p5 and least;
  - the likeness difference to everyone known: mean, p99 and largest;
  - the checks on the other side of a bar than the CPU's, by bar (0.30,
    0.36, 0.363, 0.45), each with its margin;
  - the checks with someone within `PRINT_BORDER` of a bar;
  - both prints' p50 and p95 times;
  - the NPU's failures, by why.
- **`print=on`:** the NPU's print decides, with two exceptions, each
  counted every minute.
  - **A failure:** a refusal, no socket, or an answer later than 150 ms or
    of the wrong shape. The CPU prints that check.
  - **A likeness at a bar:** the CPU prints that check too, and its print
    decides, when any likeness the check decides by is within
    `PRINT_BORDER` (0.005) of any of the four bars (`npu::print::BARS`).
    Those likenesses are the print's to each person kept and, after a gap,
    to the held face's last print (`who::decision_likenesses`). The NPU's
    largest difference on lamp-6baf's 2,635 recorded checks was 0.0011. The
    held face's last print, in memory only, may be the NPU's too, which at
    most doubles that, still under half the border. So no name differs from
    the CPU's. 2.7 % of those checks had someone within 0.005 of a bar.
- **Before `,print` is switched on** on a lamp, run its crop parity check
  (npu.md, "`print`") with the model file it will use. Nothing in the code
  checks the normalisation the `.nb` has built in.
- **Measured** with `vpm_run` on lamp-6baf (npu.md, "`print`"):
  - the likeness within 0.0006 of the CPU's at p99, and 0.0011 at most;
  - 6.2 ms a print on the NPU, against the CPU's 165 ms p50 on the look's
    thread.
- **Live** on lamp-6baf with `on,mesh,print`:
  - #9622's row (7 Dec 12:45 to 12:55, its person at the desk): 300
    checks printed by the NPU, 19 by the CPU at a bar, 0 because the NPU
    failed, 0 restarts;
  - soak B (5 Dec 22:19 to 7 Dec 12:41): 39,993 looks on the NPU, 0 back
    on the CPU.

**Light-ASD's encoders (`,asd`, #9157).** `,asd` after `shadow` or `on`
(the same line in both units) is pai-npu's: its `faces` socket then also
answers Light-ASD's `asd_visual` and `asd_audio` (npu.md, "`asd_visual` and
`asd_audio`"). The looks, meshes and prints above are asked and used as
without it, save that a look's op pai-npu answers `busy` while an encoder
runs is made on the CPU (never against the breaker). In the eyes `,asd` is
one of what `PAI_EYES_SPEAKING_ASD` needs ("Light-ASD while a line is
heard", below); without that switch the eyes ask nothing of the encoders.

**When the NPU doesn't work.** Each op (`faces`, `mesh`, `print`) falls
back to the eyes' own CPU model for that look, face or check, whatever the
failure; no look is skipped. The hands' two (`palm`, `hand`) have no CPU
model: a failure leaves that look without hands, behind breakers of the
same kind ("Gestures"). The CPU models (the detector, `--mouth-model`,
`--recogniser`) are loaded at start in every mode and kept, as before: the
eyes do not start without them, so a fallback never waits for a load. Each
op also has its own breaker (`npu::Breaker`):

- **Opening:** after `BREAK_AFTER` (3) failures in a row, that op is the
  CPU's alone for `COOL_OFF` (30 s), with no ask and no wait.
- **Trying again:** then one ask tries the NPU. An answer closes the
  breaker; a failure opens it for another 30 s.
- **What counts:** a refusal that shows pai-npu alive (`rate`, `busy`,
  `private`) falls back but does not count. A refusal pai-npu gives from
  the ask's line alone, before it reads the bytes (three of Light-ASD's
  asks already waiting: `busy`), and then closes under the eyes' write is
  still read once the write fails, and counts as its code, not as a failed
  ask (`npu::exchange_gated`).
- **Connecting:** the eyes connect without waiting (`npu::connect_now`), so
  a pai-npu whose queue is full fails at once.
- **Waiting out the pace** (`on` only). pai-npu's heat budget lets one
  look through each 250 ms when the board is warm, counted from the ask it
  last took, and a look's jitter meets that a few ms early.
  - **The wait:** a look's `faces` ask refused as `rate` waits the
    `retry_ms` pai-npu said and 1 ms more (`npu::exchange_paced`,
    `npu::pace_wait`), when that comes to at most `PACE_WAIT_MOST` (40 ms: a
    `retry_ms` of 39 or less) and leaves at least `PACE_LEAST_ASK` (25 ms) of
    the ask's `WAIT` (150 ms) for one more ask; then it asks once more, before
    the CPU's. Answered, the look stays on the NPU and ends sooner than on
    the CPU.
  - **Else the CPU:** a longer wait (pai-npu hot, one look a second), too
    little time left before or after the sleep, or a second refusal is the
    CPU's. A longer wait, or too little time before the sleep, goes at once;
    the others cost the wait as well as the CPU's run, at most 40 ms more.
  - **The wait moves the look grid** (`npu::after_look`, `pace::look_moved`,
    at the end of the look, after the gaze took its start): by the time from
    the refused ask's start to the answered one's, the wait and the refused
    ask's own round trip, which is what pai-npu saw between them. On the grid
    as it was, the next look would come that much early and wait longer each
    time, up to the CPU. A simulation of pai-npu's rule (lamp-vision-evals
    `data/npu-ratewait-20261217/ratchet.py`, a look's jitter 1 to 10 ms, a
    refused round trip 0.5 to 4 ms) puts half the looks waiting, 2 to 12 ms
    on average, and 0.08% at most on the CPU; on the grid as it was, 67 to
    93% waited about 21 ms each, and 2.6 to 10.8% still went to the CPU.
  - **The mesh is never waited for:** a mesh `rate` is the CPU's, as before.
    The look is pai-npu's only `mesh` asker (the Blendshape V2 read meshes
    its crops on the CPU), and the look's own pace never meets the mesh's at
    ok or warm (one each 50 and 125 ms, against the looks' 250); hot (500 ms),
    a mesh waited for would move no grid and come later each time.
  - **What it was for:** on lamp-6baf, warm, 15 Dec (before #10826's
    pacing), 222 of 973 looks went to the CPU (811 of 974 with a face in the
    ten-second lines), 221 of them for `rate`, at 66.8 to 90.2 ms each at p50
    in each 10 s line; 0 to 4 meshes a minute went to the CPU at 112 to 154
    ms at p50.
  - **Not paced:** `shadow`, which keeps the CPU's, the mesh, and the gaze's
    own asks, which have their own deadline (`gaze_worker`).
  - **Counted** in the faces' line, the waits as slept: `; N asks waited out
    pai-npu's pace (M ms in all, the longest K ms), A then answered by it, C
    then on the CPU`. An ask counts as answered once its answer is read
    whole and sane. The NPU's p50 and p95 there are the frame's making and
    the answered ask's own time, as before; the look's detection p50 and
    p95 hold the wait and the refused ask too.

| What fails | What the eyes do | How long it costs | Journal |
|---|---|---|---|
| pai-npu stopped, not installed, or its socket gone | CPU at once (no socket); the breaker opens after 3 | nothing a look; back on the NPU at the first ask after it answers again, within 30 s | `PAI_EYES_NPU faces: 3 failures in a row (failed): the CPU's alone for 30 s (breaker open)`, then each 30 s `the NPU failed again (failed)`, then `the NPU answered again after N s: back on the NPU (breaker closed)`; the 10 s line counts `breaker open N, failed N` |
| pai-npu hung (stopped by a signal, a stuck driver): it takes the ask and never answers | CPU after the wait; the breaker opens after 3 | 150 ms (`WAIT`) on each of the first 3 asks per op, then nothing, then one 150 ms ask each 30 s; its watchdog ends a run past 2 s and systemd restarts it | the same lines, `failed` |
| pai-npu's queue full | CPU at once (`connect_now`) | nothing | `failed` |
| a model missing, not the pinned one, or no `/dev/vipcore` | pai-npu refuses `unavailable` at once and tries the load again each 30 s; CPU; the breaker opens after 3 | nothing a look; back within about 30 s of the load working, plus the cool-off | `unavailable N`, the breaker's lines |
| the heat budget (`rate`), with `on`, a look's `faces`, a wait of 40 ms or less (`retry_ms` 39 or less) and 25 ms of the 150 ms left after it | waits it out and asks once more: the NPU's; the next look comes as much later; the breaker stays closed | that wait, at most 40 ms | `N asks waited out pai-npu's pace (M ms in all, the longest K ms), A then answered by it, C then on the CPU` in the 10 s line |
| the same, refused again after the wait, or under 25 ms left once it is slept | CPU for that look; the breaker stays closed | the wait (at most 40 ms) and the CPU's run | `rate N`, and `C then on the CPU` |
| the heat budget (`rate`) with more to wait or too little time left, the mesh, `shadow`, a run under way (`busy`), private (`private`) | CPU for that look; the breaker stays closed | nothing | `rate N`, `busy N`, `private N` in the 10 s and minute lines |
| an answer malformed, of the wrong shape, or not sane: a value not a number, a box off the picture, landmarks off the crop, a print of no length | CPU for that look; counts toward the breaker | at most the answer's time | `failed N` |
| an older pai-npu without `mesh` or `print` | `bad_request`; CPU; the breaker opens after 3 | nothing | `bad_request N`, the breaker's lines |
| `print=on`, the NPU's likeness within 0.005 of a bar | the CPU prints that check and decides (not a failure) | one CPU print, about 165 ms | `N by the CPU within PRINT_BORDER (0.005) of a bar` |

`tools/npu-faults.sh` runs these faults on a lamp in turn, and times them
from this journal (`tools/npu-faults.md`).

### A dark picture (always on, no switch)

In an evening room the camera's own exposure runs out (it already slows to
about 15 frames a second to expose longer), and the picture comes dark.
YuNet misses faces in it that it finds in the same picture brightened.
Each look therefore measures its picture's light (`crates/eyes/src/dark.rs`):
the mean luma (BT.601, 0 to 255) of the part the frame fills, from every
second row and column. In office light the camera holds it near 120.

- **The lifted picture, the look after a miss.** When a look finds no face
  and its picture's luma is from 1 to under 70, the next look is made from
  its picture lifted: every value times 110 / luma, at most 8 times,
  rounded and held at 255 (`dark::Lift`). While a lifted look finds a face
  the looks go on lifting; one that finds none hands back to the plain
  picture.
  - A face found in the lifted picture is the look's, in the same picture's
    places: the body's aim, `eyes/near` and the hold take it as any face.
    No mouth mesh is made from it (`mesh::face_to_mesh`): the mouth's crop is
    cut from the plain picture, near black there, so its `opens` stays none,
    as for a face too small to mesh, and no speaking is read from its mouth.
    Nor does Light-ASD crop it (`asd::faces_to_crop`): its crops come from
    the camera's own frames, near black too, so a lifted look gives the read
    no faces, no frame is offered until a plain look finds one, and the
    speaking read goes on as with no Light-ASD verdict.
    No print is made from a lifted look: no recognition check, no
    remembering (`taking`) and no sitter's print. A lifted dark crop is not
    the face its person is known by, and "remember me" in the dark would
    keep a dark print. Nor is a lifted look's face read for how it seems
    (`seems::face_to_read`): FER+ and Blendshape V2 take it from the plain
    picture, near black there, so nothing goes on `humans/seems` until a
    plain look finds the face. Only faces at least 8% of the picture tall count
    from it: someone at the desk is about 20%, and the lift otherwise turns
    up specks of 4 to 5% in empty dark pictures.
  - **Recognition waits for a plain look** (`dark::PrintDue`,
    `dark::print_due`). A print is due for a check each 2 s, a newly seen
    face, an unsure hold, a re-found id not yet printed
    (`PAI_FACE_REFOUND`), or the sitter's print. These are judged before
    the look, from the last look's near face. While one is due and the lift
    is on, a plain look is tried half a second after the last plain look,
    and the lifted looks follow the face in between. The look after a plain
    miss in the dark is always lifted, however late it comes (a look can
    wait up to 650 ms for Light-ASD's read). While someone is being
    remembered, every look is plain.
  - A plain try that finds the face keeps the plain picture, and the check
    runs on it.
  - A plain try that misses while the lift was following a face is passed
    over, as a frame not read (`dark::Looked::PassedOver`, which carries no
    faces). Nothing is told for it: no "no face" for the body's gaze, no
    miss for the hold, no sitter lost. The next look is lifted again.
  - After a missed try the next waits 1 s, and a plain look that finds
    the face starts again from half a second. In a room where only the lift
    finds the face, the gaze gets three sights in four looks. With looks
    every 250 ms the tries come at looks 2, 6, 10 and so on.
  - So in a room dark enough that only the lift finds the face, the face
    is followed, and a name already held stays held for as long as the
    hold keeps it. No new check can name or confirm anyone there; on the
    base the face is not even seen.
  - **The hold while only the lift finds the face.** Who is held is
    decided by a check, and no check is made from a lifted look or a
    passed-over try. So while the lift follows the face the hold neither
    renews nor lets go: who is known stays as the last check kept it in the
    eyes' memory (`known_now`), not renewed and not let go. Every ask and
    subscriber is told its age and judges it by that, so for them the name
    lapses as it would with no look at all, and no one else can be named
    meanwhile, since nobody is checked. The next plain look with the face
    checks it again; a closed camera lets the hold go at once.
  - The look loop's whole step is `dark::Dark::look`: what asks for a
    print, the look and what it found. It is tested with a fake detector.
  - A `--record` look says `"lifted": true` when it was lifted and
    `"passed_over": true` when it was passed over. The replay makes no
    check on a lifted look and nothing of a passed-over one.
  - The 10 s journal line (`looked at N, a face in F, U unreadable, M ms a
    look`) counts a passed-over look apart, as `, P passed over in the
    dark` at its end, and only when there was one.
  - Each look is still one picture and one detector run, on the NPU or the
    CPU as before, in every `PAI_EYES_NPU` mode. pai-npu takes one
    `faces` run each 100 ms (more apart when warm), so asking it again for
    the same look would only be refused. The lifted copy is made only for a
    look that uses it.
  - A plain look's face is never given up for the lift: it keeps the plain
    picture. The lifted picture alone burns out a face lit by a screen in a
    dark room, so it is only looked at after a miss.
  - A black picture (luma under 1, as the first frame after an open) and
    any picture of 70 or more are always looked at plain. A camera that
    closes or reopens starts plain.
- **The journal**, once a minute with a dark picture in it, numbers only:
  `dark pictures: N of M looks under 70 (luma median L); P plain, F found a
  face; Q lifted, G found a face`.
- **The light on the bus**, with `PAI_BUS=on`: `eyes/light`
  (`pai_msgs::EyesLight`, `{"luma": 23.4}`, [msgs.md](msgs.md)) at the
  first look after the camera opens, then at the first look of each second
  of the clock, and at once when the luma moves by a fifth or more (at least
  3 levels) from what was last said. So each second the eyes look has it. Nothing is said while the camera is shut, and the last value runs
  out in 3 s. One number: no picture, place or person.
- **What it costs** (`examples/dark_cost.rs`, p50; the dim light kit runs
  it on the lamp):

  | Work | lamp-6baf | This Mac (loaded) |
  |---|---|---|
  | Every look: the luma, and whether the light is due | 91 us | 24 us |
  | A whole look in full light with a face, as the look loop makes it, against the base's: the luma, the clocks, whether the light is due, what asks for a print and the look's order, around one stand-in detector | not yet measured there | +24 us |
  | A lifted look, besides: the lifted copy | 0.7 ms as first written (a copy, then a pass); now one pass | 0.05 ms |
  | Saying `eyes/light`, once a second | not yet measured there | 0.31 ms |

  - No detector run and no NPU ask is added: a lifted look takes a plain
    look's place.
  - **In normal light** the whole added path is the luma: about 0.3 ms of a
    second at 3 looks a second, plus the saying. That is 0.04 points of a
    core on this Mac; on the lamp's cores, with the luma's 91 us there and
    the saying taken at the luma's ratio (3.8 times the Mac's), about 0.15.
  - **In the dark,** at most 4 lifted looks a second add about 3 ms: about
    0.3% of a core.
  - **Measured against the base** on lamp-6baf (15 Dec 16:35, a lit room,
    so no lifted look ran): +0.3 and +0.9 points of a core with no face in
    view, and +4.1 to +8.2 with a face. The change's own work does not
    explain it: it runs on every look, face or not, and is a hundredth of
    that. The difference came only with a face, when Light-ASD reads, and
    pai-npu, which runs Light-ASD's encoders, rose with it (+0.2 to +0.6
    points, none without a face). The base's block ran first and the
    branch's second, so the room's speech (which drives Light-ASD) and the
    board's warming fell on the branch alone. The lamp kit now runs base,
    branch, branch, base, keeps the board's temperature and clock and
    Light-ASD's and the speech detector's minute lines, and splits the
    eyes' CPU by thread, judging pai-eyes without Light-ASD's and the
    speech detector's threads.
- **What it gains** (lamp-vision-evals `data/dim-light-20261215`, the
  eyes' own path offline, YuNet under tract standing in for the NPU's):
  - **Desk recordings darkened in software** (150 seconds with someone at
    the desk, the looks played in order, in the camera's own low noise),
    seconds seen without it and with it:

    | Mean luma | 25 | 15 | 10 | 6 |
    |---|---|---|---|---|
    | without | 148 | 145 | 140 | 79 |
    | with | 150 | 149 | 148 | 146 |

    With three and a half times that noise, 113 become 143 at luma 10, and
    10 become 91 at luma 6. Measured again on 16 Dec with the code as it
    is (`dim_score`'s `lifted`, the looks in order with the print tries):
    the same figures in the camera's own noise, and DARK FACE the same.
  - **DARK FACE's night photos** framed as at the desk, a plain look then a
    lifted one: 1,418 of 4,000 found without it, 2,643 with it.
  - **MPIIFaceGaze's dim webcam photos** (faces lit by the screen): 3,649
    of 3,651 without it, 3,650 with it.
  - **Empty rooms** (1,618 looks, 16 minutes of three empty stretches,
    darkened to luma 25, 10 and 15), looks with a face: 2, 0 and 1 without
    it, 2, 0 and 0 with it. No phantom face is added.
  - **Holds:** in a sitter's 1,800 looks played in order, the runs of more
    than two looks with no face (each lets a held known person go) go from
    7, 19 and 12 to 6, 6 and 7. A lifted miss handing back to the plain
    picture drops no more sitters than the base.
  - **Recognition** in the same runs, with a check due each 2 s on a plain
    face and the name lapsing 3 s after the last. Seconds the name had
    lapsed, over 215 and 280 s:

    | Mean luma | Branch | Base |
    |---|---|---|
    | 25 | 1 and 9 | 1 and 9 |
    | 15, 3.5 times the noise | 6 and 17 | 5 and 16 |
    | 10 | 11 and 16 | 8 and 16 |

    The branch is as the base at 25 and 1 s worse at 15. At 10 it is 3 s
    worse in one run and level in the other. The other choices measured,
    at luma 25, 15 and 10:
    - tries always half a second apart: 1 and 9, 5 and 15, 11 and 15,
      with fewer sights for the gaze where only the lift finds the face;
    - a back-off to 2 s: 1 and 9, 8 and 17, 11 and 21;
    - before the look after a plain miss was always lifted, tries 1 s
      apart gave 2 and 9, 8 and 19, 10 and 18, and tries 2 s apart gave 3
      and 12, 10 and 19, 13 and 25.

    The seconds seen were the same for each. Without the plain try, the
    name lapsed for 152 to 272 s.

## Required face setup trial (#8971)

The camera service refuses required-face setup requests. The following
trial design is retained for offline tests and old recordings only.
It introduces no trained model and has not been qualified on a lamp.
The older recognition and enrollment paths described under "Who is there"
remain the behavior with this switch off.

**What a trial observation means.** The authorized profile is
`Gate::TrialCueFitAlone`: a single face with suitable geometry responded to
the ordered cues. It is not `ConfirmedFitAlone`, a proof of a live person,
or resistance to a screen or replay. Fourth's shared quality helper has no
calibrated default blur threshold or confirmed-person verdict. The trial
deliberately applies no blur gate; its narrower geometry reuse and source
pins are in [reuse-decisions.md](reuse-decisions.md#required-face-setup-reuses-the-walk-and-native-geometry-8971-2026-11-29).

The runtime sees the complete YuNet detection list before stationary-face
suppression, and binds it to the original acquisition sequence, timestamp,
camera boot/epoch and one passing candidate. The detector's working canvas
is still 320 by 256, padded with black after a nearest-sampled reduction
that never enlarges a frame. This is not the camera's native resolution.
The trial retains that frame's decoded native RGB and checks its dimensions,
filled canvas and exact scale before measuring native eye distance or using
`who::align_full` for the 112 by 112 SFace input. A resized crop cannot be
substituted for native pixels.

The tracked product unit requests 1280 by 960: its filled detector image is
320 by 240, so 48 native eye pixels equals 12 working pixels. First confirmed
this capture mode on the trial lamp on 29 November; a smaller capture or the
existing 320 by 240 camera fallback has a different conversion. No upsampling
can restore missing native detail. The local journal records the first accepted
`Seat` and `Closer` anchors once per attempt as `required-face size`, with
`native_eye_pixels`, original `capture_us` and the decoded `native=WIDTHxHEIGHT`.
These two bounded records contain no identity, descriptor or image. They are
observed image sizes, not inferred distances in metres; a phase with no accepted
anchor has no size record. Cancellation clears any undrained records.

| Trial requirement | Exact rule |
|---|---|
| Face count | Exactly one in the complete current detector result |
| YuNet confidence | At least `0.85` |
| Native eye distance | At least `48` pixels, measured before model alignment |
| Geometry | Finite, positive box wholly inside the filled image; all five marks inside that box; matching native frame |
| Yaw bins | Existing five-mark estimate: front `abs(yaw) <= 15` degrees; left and right `15 < abs(yaw) <= 40`, signed by the same eye-line/nose projection |
| Closer | A front observation with eye distance at least `1.4` times the first accepted front-seat observation; that reference never changes |
| Capture freshness | Original capture at most `1.2` seconds old, checked again after inference; strictly increasing capture sequence and time |

Yaw is an uncalibrated landmark proxy, not a physical head-angle
measurement. Turning the head cannot establish the closer distance.
An unavailable measurement is never an accepted observation.

**One bounded recipe.** Eyes reserves the exact attempt first. Voice must
finish the entire approved notice and receive the matching cue acknowledgement
before `Begin`. A queued `Begin` reports `admission_pending`; the first
eligible observation records the actual admission timestamp separately.
The current runtime asks for nine immutable 128-value unit prints, in order:

1. Two front-seat anchors after the notice.
2. The single closer cue, completed in playback, then three front-closer
   anchors satisfying the fixed size change.
3. The single complete turn line, "Now turn your head a little to the left…
   and to the right. Perfect!", then two left and two right anchors. These
   belong to the already established closer phase; side eye distance does
   not establish another distance.
4. A new in-view side observation and a later front observation, the
   look-away and look-back evidence. They are observations without additional
   spoken cue tickets. Losing the camera/candidate does not count as looking
   away and back. Motion wholly during a cue's playback does not count and
   can leave the trial waiting.
5. Exactly three new front verification prints against the frozen anchors:
   the new bank for a new identity, or the original stored bank for an
   existing identity, including its first setup after v1 import.
   Each one's maximum anchor cosine must be at least `0.50` and at least
   `0.15` above the best print of every other known identity. The target's
   own old prints are excluded from that competitor calculation. A complete
   gallery with no other identity has no margin comparator; an unavailable
   gallery does not get that exception.

Print acquisitions are at least `0.5` seconds apart. Held prints, repeated
frames and a best-three selection are refused. Each score is checked using
the stored float32 values promoted separately to float64, without rounding
or an epsilon at the margin. The shared proof accepts only 8–10 anchors
covering all three yaw bins and both distances; it does not require six
yaw-by-distance cells. A failed verification does not silently restart the
triple. After three minutes without progress the journal records a typed
stall reason; no timer can complete the setup.

**One durable owner.** Voice supplies an attempt, never a new person's ID.
Eyes returns the authoritative binding and allocates a stable ID for a new
person. `display_name` is optional: declining a name does not block face
setup and an ID is never substituted for a human name. Existing IDs survive
re-enrollment. All v2 mutations run on one bounded writer thread with eight
queued work slots and at most four pending socket callers.

For every existing identity, Eyes binds `verification_bank` to a digest of
its stored ordered anchors and identity revision. An imported v1 identity
keeps its original 1–5 prints and revision `0`; a v2-created identity keeps
its first 8–10-print setup bank. All three new
verification prints must match that bank; the newly observed coverage prints
cannot substitute for it. First setup of an import and every redo keep the
stable ID, identity revision, anchors, spares and metadata unchanged. A face
recognized at the trial's `0.395` bar must still pass the separate `0.50`/`0.15`
verification rules. Previously overwritten imported banks or receipts without
the original bank are refused, without automatic migration or rewriting.
The canonical v1 file remains untouched.

Corrected Voice rejects an Existing reservation without a matching target and
original bank before checkpointing or capture, and retains the returned ticket
for cancellation, including uncertain acknowledgements. Older Voice rejects
the revision-0 bank binding. Imported setup therefore needs corrected Eyes and
Voice; neither compatibility path falls back to enrollment without the bank.

The version-2 gallery is `<people path>.required-face-v2`, capped at 2 MiB,
with at most 20 people, ten anchors and ten spares per person, and 128 retained
attempt receipts. Each receipt keeps its own fresh coverage coefficients
separately from the recognition bank. Both receipt count and byte capacity
fail closed; no earlier receipt or bank is evicted to make room. On first use
it validates/imports the v1 gallery, capped at 256 KiB, and pins its source
bytes. Ordinary operations leave that canonical v1 file unchanged; durable
forget is the journaled exception below. During the entire v2 runtime,
legacy enrollment, photo, visit and periodic gallery writes are
fenced; they cannot race the sidecar owner or overwrite its stable IDs.

`Release` accepts only the exact completed binding and durable receipt ID.
Its acknowledgement frees that completion reservation for a later explicit
`Existing` attempt; it deletes neither the identity nor its proof history.
An exact retry is idempotent, including after an uncertain same-authority
write. A stale binding, wrong receipt ID or old authority is refused. Local
pause/recovery queries the same attempt instead of releasing it. A new
verification attempt still requires the complete notice, cues and fresh
evidence.

The sidecar owns durable privacy/reset generations. Startup advances its
privacy generation before publishing `State`; this is distinct from a
microphone hold number and from the Voice attempt's boot. Privacy revocation
immediately suppresses capture and stale replies. Each write checks its
current generation and permission immediately before rename, holding that
permit through directory sync. A write already holding the permit precedes
revocation; a queued write is not a completed write. Counter exhaustion
fails closed.

An uncertain ordinary commit withholds readiness. `Query` can reconcile
only the known original or attempted digest under the same authority. If
the original reservation survived, the writer retries its retained staged
proof and original receipt ID; if the new file survived, it returns that
receipt. Unknown file drift is refused. An uncertain authority transition
instead requires reopening the sidecar and a fresh durable advance; it must
not republish an assumed old generation. Only the writer's durable receipt
can produce `Verified`.

Typed Voice forget keeps its kernel-qualified `required_face_v1` endpoint.
The app's existing legacy forget request is also accepted, only from
`pai-cloud.service` running as `pai`. It resolves a unique name, alias or
stable ID in the current inventory and uses the same off-thread writer. No
fresh face or camera grant is needed for this authenticated app erasure.
Other legacy mutations stay refused. Immediate revocation clears capture and
known projections; only the matching durable writer reply can report success.
Unavailable inventory, ambiguous lookup, full queue and storage failure are
refusals. The app retains the stable identity and `name_id_free` metadata needed
for its existing memory-removal flow.

Forget removes the target's sidecar row, templates, spares, receipts and
reservation, its canonical v1 identity, and matching searchable set-aside
records. Unrelated identities, their IDs and verification banks remain.
A transient erasure journal records the sanitized surviving canonical state
and hashed matching obligations before the canonical write. Pending erasure
withholds recognition and ordinary writes, including after restart. Recovery
accepts only the recorded before/after source states and completes the durable
writes before readiness. Each rename reacquires its authority fence; storage
work does not hold the foreground revocation lock throughout the operation.
Unsearchable records or failed cleanup leave erasure pending and unavailable.

Completion advances the pinned canonical source digest and removes the
transient erasure hashes; it retains no per-person tombstone. Surviving
canonical identities receive their existing explicit IDs so name-based ID
allocation cannot shift after a deletion. The reset generation contributes to
the namespace for newly generated identities. Older strict readers refuse a
pending erasure field. Old per-person tombstone sidecars remain refused without
automatic migration. Unrelated source drift is still refused.

The private typed `inspect_target` operation reads the full durable inventory
by the saved target digest. It runs on the existing writer, with no camera
grant or face observation, and includes pending reservations and retained
receipts as well as live identities. The reply echoes a fresh query token and
target with current authority, revision and presence. A released reservation
does not imply an erased identity. Canonical/sidecar drift, a pending erasure,
uncertain storage, stale generation or exhausted queue returns unavailable,
never absence. A fresh generation permit follows storage inspection and the
foreground checks it again before delivery. This uses the same authenticated
Voice endpoint and four-pending-socket limit; it adds no public event, model
tool, camera access or deletion ledger.

Voice uses the authenticated target read to reconcile its retained v2 setup
owner/receipt checkpoint. Its receipt-bound notification guard stays intact;
neither a legacy mailbox message nor a name lookup can authorize cleanup.
The [checkpoint transaction](onboarding.md#required-face-checkpoint-erasure)
has its own crash recovery and two exact-head privacy reads. The trial stays
off pending those reads and the existing run approval.

External retained copies and opaque identifying root metadata are outside the
store's scoped erasure. Under the [owner-confirmed trial erasure policy](https://github.com/autonomous-ai/physical-ai/pull/9013#issuecomment-7267794462),
the lamp holder must erase the participant's identifying records from every
retained trial copy as well. Keep only aggregates and a non-identifying erasure
record; never restore an erased snapshot or its old legacy data. The product
operation preserves opaque root additive metadata rather than guessing which
person it belongs to. See [the trial erasure procedure](setup-required-face-trial.md#retention-decision-and-rollback).
This is scoped logical erasure, not forensic storage erasure.

**Recognition after setup.** The runtime recognizes against the complete
imported-v1 plus v2 snapshot, using a frozen `0.395` maximum-print threshold
for this trial. This is First's [29 November trial setting](https://github.com/autonomous-ai/physical-ai/issues/8971#issuecomment-7254559663),
applied to the complete v2 snapshot, including imported identities. The legacy
reader retains `SAME_PERSON = 0.363` when the switch is off. The stricter
`0.50`/`0.15` rules above remain setup verification rules. A new print uses the
same trial geometry/native path.
Each retained required-face frame carries the unchanged permission hold sampled
around its camera dequeue; later processing cannot assign a newly granted hold.
This additional binding is exclusive to the trial runtime. Existing face readers
keep their original processing-time permission checks with the trial on or off.
Recognition requires the driver's original host-monotonic capture time to
be after the runtime's most recent observed permission/generation change,
not in the future, and at most 1.2 seconds old. Unknown timestamp domains
are unavailable. These checks run before and after inference. A result that
ages out with unchanged authority cancels that capture attempt and clears
its observation while preserving the durable gallery for later fresh looks.
Permission/generation changes still revoke the foreground snapshot.
Fresh `Who` exposes a stable ID with an optional display name. Legacy List
and ListWaiting expose only actual names, never an anonymous ID inventory.
The eyes keep, in their own memory, a strict
`required_face_known_v2` observation with the actual kernel clock ID,
camera lineage and original capture time, and give it to the voice alone
as `v2` in their answer to `{"known":true}`
([below](#who-is-known-asked-10152); until #10152 it was the file
`known-required-face-v2` beside `--known-file`; the eyes give none since
their required-face trial was removed). A short same-candidate
hold never renews that timestamp. Its projection also requires the
original runtime generation and permission hold: revoke-and-regrant, a
changed camera epoch or unavailable storage clears the record even if the
camera is permitted again. Main checks this after polling and before returning Who/list.
A missing name stays absent; this observation says
neither who is speaking nor that the person is live. See the exact
[local wire contract](msgs.md#required-face-local-contract-8971-not-a-bus-topic).

Disk sync is off the camera loop, but the inherited socket reader can wait
up to 200 ms per accepted caller, and alignment/SFace inference still runs
in the frame path. These are not measured feedback/readiness latencies.
Generated fixtures cover the recipe, numerical boundaries, source continuity,
revocation and recovery; their execution status belongs to the change's
validation record. No first-use, repeated-use, slow-storage or ARM64 lamp
timing is claimed by this documentation.

## Who is there

Since 2026-10-15 (#759; `docs/brain-build.md` step 4). "Lamp, remember my
face. I'm Minh." Later, sitting down: "Hey Minh." Until someone asks,
nobody is recognised: `docs/memory.md` decided that everything is "said in
this room" until someone asks to be recognised.

- **The print.** OpenCV's SFace recogniser
  (`face_recognition_sface_2021dec.onnx`, Apache-2.0, 38,696,353 bytes,
  SHA-256 `0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79`,
  fetched separately and checked before it is parsed) runs on tract as
  YuNet does. The near face is cut out upright from YuNet's five marks onto
  OpenCV's 112 by 112 reference (`who::align`). It gives 128 numbers of
  length one, and two prints of one person have a cosine of 0.363 or more
  (OpenCV's own threshold for this model). One print takes 152 ms on
  lamp-4ace's processor (236 ms the first time, 320 ms to load and
  optimise the model; 68 ms on the development Mac), and the 128 numbers
  were the same to the last digit on both. At one print every two seconds
  while someone is at the lamp that is about 8 % of one core.
- **When.** Only for the largest face that is at the lamp: at least a tenth
  of the picture's height (people at lamp-4ace's desk were 0.12 to 0.27).
  At most every two seconds, or at every look while someone is being
  remembered, and at the first look after someone is remembered at the
  lamp, so the eyes' answer of who is known names them within one look, not two seconds
  later (#3108; `who::recognise_due`). With `PAI_FACE_REFOUND=on` (off
  unless set, #4486; on in the product unit since C65) a check is also due at once when the near face's
  passing id is not among the ids a print was read for (the newest 16), so
  a face turned away and back, which comes back with a new id, is known in
  its first look. A face too small to be near has no near id and forces
  nothing; while its alignment or print fails (turned) the id is asked
  again at most every half second (`REFOUND_RETRY`), and once one is read,
  every two seconds again, so two near faces whose largest flips look to
  look force one check each, not a print every look
  (`who::recognise_due_near`). It needs a passing id, so `PAI_EYES_SPEAKING`;
  off, the two seconds stand as before. With `PAI_FACE_KNOWN_HOLD=on` as
  well, that first check of a new id that follows the held one carries the
  hold to it ([below](#held-through-a-miss), #4885). A face from a photo is not: it is
  named only on its person's yes. The detector's picture is 320 by 240, so a face at the desk is 35 to
  65 of its pixels tall. With the hold on, the face is cut from the camera's
  frame at its own size instead (`who::align_full`,
  [below](#held-through-a-miss)). The product enables the hold with
  `PAI_FACE_KNOWN_HOLD=on` (`who::known_hold_on`), so on a product
  lamp with `--full-look 1280x960` every print is cut from the 1280 by 960
  frame, a seated face about 140 to 260 of its pixels tall (found reading
  the code for the replay, scholes, 2 December 2026).
- **The score, in the journal.** Each check with a face in view, outside a
  remembering, says two lines, at most every two seconds (with
  `PAI_FACE_REFOUND=on`, also at a forced check above):
  `recognition best 0.341 height 0.152 width 0.114 turn -0.18 across 0.712 prints age 86400 s (near at 0.1, same at 0.363)`,
  the best cosine against anyone's kept prints (`none` with nobody remembered
  or no face near enough), the largest face's height and width as shares of
  the picture's (the near face the print was read from, whenever there is a
  best), its turn (the nose's offset from the eyes' middle over the
  eyes' span: 0 front-on, about ±0.5 well turned, the sign the side; `none`
  with the eyes on one point), its box's centre across the picture (0 the
  left edge, 1 the right), how many seconds ago the closest person's prints were
  added (their `added_unix_s`: people.json keeps one time per person, not
  per print; `none` with the best), the near gate and the threshold. No
  name, no id: only numbers, always on (#3126; width, turn, across and age #7424).
  Beside it, the sticky plan's T0 line (`who::recognition_told`):
  `recognition best 0.341 height 0.152 (near at 0.1, same at 0.363) second 0.120 eyes 14.2 px turned -12 deg score 0.91 print 152 ms path held`,
  the best likeness and the largest face's height again, then `second` (the
  best cosine against anyone else's prints), `eyes` (the near face's eye
  distance in pixels), `turned` (its turn in degrees), `score` (the
  detector's), `print` (the print's time in ms), each `none` when not
  measured, and `path`, the way the check went (`identity::Path`: `found`,
  `held`, `let_go`, `mismatched` with PAI_FACE_MISMATCH_LETS_GO, and the
  rest, as the recording names them; scholes-P1's F3), said once the check
  has decided, so a journal shows why a name was kept or let go. Numbers
  and the path only, never a name.
- **Kept.** `--people FILE` (on lamp-4ace `/var/lib/pai-eyes/people.json`,
  in a directory of mode 0700 and a file of mode 0600). Per person: the
  name, up to five prints and when they were added; with
  `PAI_MEMORY_STABLE_ID=on` (on in the product's unit since 4 Nov, the
  memory owner's yes on #4710), their memory `id` too (#2176), kept through a
  rename, `person_id` of the name for anyone remembered before it, never
  two people's (ids already held are kept first, then the rest given one;
  the voice follows the eyes' switch) ([memory.md](memory.md#each-persons-own-764)). At most 20 people. No
  picture is kept, and no print leaves the lamp. With `PAI_ACTIVITY=on`
  the sitter's prints (up to six, for telling the sitter from others) are
  held in memory for the sitting only, never in this file
  ([below](#what-the-person-at-the-desk-is-doing-pai_activityon-1678)). **Read one release
  forward** (#1505, harm 3): a field a later build added, on the file or on
  a person, is read past, and the next save writes this build's fields.
  What this build cannot read is **set aside, never dropped or guessed
  at**, in `set-aside/` beside the file (a folder of mode 0700, files of
  mode 0600): a person it cannot read (a field of the wrong type, a name
  or prints it does not keep, a second of one name, a twenty-first) is
  written there and the rest saved back without them; a file it cannot read
  at all (too large, not JSON, a `version` above 1, no list of people) is
  moved there whole, and the eyes start knowing nobody. One journal line says each, with a
  count and never a name. While anything is there, the eyes' health is
  `Warn`, "the eyes set aside N people's records they couldn't read"
  (counted once a minute), so a person the lamp no longer knows is told
  why. The product reset empties `set-aside/` with the file: these are face
  prints. Only a failure to set aside, or to save back the rest, stops the
  eyes. A set-aside file is named by a hash of its bytes, so the same
  record set aside again after a crash is kept once; an existing
  `set-aside` is set to 0700 and a link there is refused; a file moved there
  is linked and then unlinked, never replacing one, and set to 0600.
- **The rule for the next field** (the reviewer on #1558, as #1512's for
  tasks): an optional field that only adds to what is known may come
  without a bump. A field that narrows what the lamp may do with a face (an
  expiry, "don't greet me by name"), or any new required field, bumps the
  file's `version` in the same change, so an older build sets the file
  aside whole instead of recognising more widely and then dropping the
  field at its next save.
- **Asked.** One call on the bus's private `eyes/who`, its body a line of
  JSON as the who socket took (only lamp-4ace's pinned eyes still bind
  `/run/pai-eyes/who.sock`), and its answer back:
  - `{"remember":"Minh"}` takes five prints over the next looks while that
    one face is at the lamp and answers `{"remembered":"Minh","replaced":[]}`:
    `replaced` names the people that remembering forgot to keep it, as
    they were kept (only with `replace`, below; `[]` when none, and only
    names whose removal was written). The journal line counts them, never
    names them. With no face
    in view at all it answers `no_face` after 1.5 s. With a face too far
    away, or two at the lamp, it gives them four seconds and then answers
    `too_far` or `two_faces`.
  - `{"forget":"Minh"}` answers `{"forgot":true}` once the file no longer
    has it, nor any set-aside file with a list of people (#1505: each is
    rewritten 0600, or removed when nothing is left in it). A set-aside
    file that cannot be searched might hold the face: one that is no JSON,
    one with something in it but no list of people (a newer build's
    shape), or one with a person whose `name` is no plain string. JSON that
    holds nothing (`{}`, `[]`, a number, `null`) holds nobody and counts as
    searched (#2850: a 2-byte `{}` set aside on lamp-c0a4 kept every forget
    waiting). **Then the
    forget waits for it** (#1586): the answer is `{"forgot":…,
    "unsearched":N}`, never "not known" and never a fault.
  - **The memory keys, with the answer** (#2176, #2330). With
    `PAI_MEMORY_STABLE_ID=on` the answer says the person's memory `id`.
    Every answer says `name_id_free`: whether `person_id` of the name
    (the voice's key without the stable id) is nobody else's once they are
    forgotten. It is `false` only with the switch on and another record,
    someone renamed from that name who kept its id, holding it ("Lan"
    renamed "Mai" keeps `p-` of "Lan"; a later "Lan" forgotten is then not
    free). Off, always `true` (`People::name_id_free`). The app's remove
    forgets `person_id` of the name only when it is free (cloud.md).
    - **What's kept:** a hash of the name, which a guess can undo, with when
      it was asked, in `set-aside/forgets-pending` (0600), until the forget
      finishes or a factory reset. The hash is a plain SHA-256 of its lower
      case: the lamp has to match the name later, so for anyone with the
      lamp's disk it is the name, lightly hidden, beside set-aside files
      that hold names in plain text anyway (the reviewer and Twelve on
      #1767). A file from a later build is read past what it doesn't know.
      One that can't be read at all is set aside beside it as it was
      (`forgets-pending.unreadable-<unix s>`), never counted as anyone's
      records, with a line that counts only, and forgetting goes on (#1680,
      #2052's audit): before, every `forget` failed while it couldn't be
      read. At each start a set-aside list that can be read now (the build
      that wrote it, back after a step back) has its waits merged back, the
      later word kept for a name in both, and the copy goes, so a face read
      back from a set-aside file is still forgotten (the reviewer on #2070).
    - **Finishing it:** at each start and each forget, a face of a waiting
      name **kept before the forget was asked** is dropped: read back into
      the people file, or in a set-aside file that can be searched now
      (one that says no time it was kept counts as before). Someone
      remembered after they asked is kept, since their later word stands
      (Twelve's P2 on #1767). Once nothing is left that cannot be searched,
      the forgets are done and the file goes. The times are the wall
      clock's: a lamp whose clock went back after a forget (a start before
      the time is synced) would date a later "remember me" before it and
      drop it once more. That's rare, and it errs toward forgetting (the
      reviewer on #1767).
    - It's never counted or searched as anyone's records, and the reset
      empties it with the folder. While anything waits, each forget reads
      every set-aside file again: a few files of at most 256 KiB today,
      worth a look if set-aside grows. A rewrite's temporary file a
    crash left there (`….json.new`) is neither searched nor counted, and a
    `set-aside` that is a link is never followed (`forget` refuses with
    `{"error":"storage"}`, health counts it as one).
  - `{"list":true}` answers the names (`people`), and never a face from a
    photo still waiting for its yes. `{"list":true,"waiting":true}`, which
    only pai-cloud asks for the owner's own page (`face.list`, #2192), and
    only pai-cloud is answered ([who may ask](#who-is-there)), names those
    too (`waiting`). They are never said at the lamp, counted
    or greeted.
  - A forget also lets go a face from a photo by that name, and one let
    go is a face forgotten (`forgot: true`). A let-go its file couldn't be
    written for answers `{"error":"storage"}`, as a failed forget does.
  - **A forget is the face only, the eyes' side.** The eyes forget the
    face alone. "Forget my face" at the lamp leaves what memory keeps for
    that person, unless they also say "forget everything", or the voice has the Days
    memory (#2850): then, once the eyes forgot the face
    of the known person whose line it is, the voice empties their memory as
    their `forget_everything` would (their scope only, never the room's;
    memory.md). The voice asks the eyes for that person under the name the
    eyes keep, read from their answer to `{"known":true}`, never the model's guess, and never
    for anyone else's face (voice-side, `known_faces::forget_name`). A
    room's line (no known person's) sends a forget only when it is that
    person's own: the eyes judged speaking through it (`PAI_EYES_SPEAKING=on`,
    which the voice needs in its own unit too: without it every room's
    forget is refused; the product's `pai-voice.service` pins it, #3038),
    the eyes' answer, fresh when the line was heard, named the person the
    model asked for, and their face (the answer's `face`) was the only
    one seen saying it. The ids are compared with the eyes' boot: the
    speaking faces' with the boot their frames came under, and
    the answer's face, a bare id, with the newest boot the voice
    read a frame of strictly before the eyes wrote it (its age back from
    when the answer came), with no tolerance:
    after the eyes start again a name heard before, or one written at the new
    boot's first frame, names none of the new faces, and in doubt the forget
    is refused (#3037, Fourth's P2 on #3038). The eyes' own `known-speaker`
    file (Fourth's) is to replace this binding. The second route only: Live never records who was seen saying
    a line, so there a room's forget is always refused. A visitor or a screen saying it while they sit
    nearest, two faces speaking, no face read speaking, a line not judged,
    or an eyes' name stale when it was heard sends nothing, and the model
    hears that only the asker's face, seen at the lamp, can be forgotten
    (the first builder on #2602, El's P2 and P3 on #3018). The words are
    judged at the line's end, so someone who sat down during a slow turn
    did not say it. Speaking is read from a face's mouth, not its
    liveness: a photo or a screen showing their face is not told from them.
    A remove from the owner's page (`face.remove`) takes their
    memory too (cloud.md, "The faces it knows"). Memory names a person by
    their name's hash, so until person ids are stable (#2176 row 3), a new
    face kept under the same name would be given those memories.
  - `{"who":true}` answers who is at the lamp now, or `null`.
  - `{"known":true}` answers the one known at the lamp as the eyes keep
    them, and `{"tellable_check":[IDS]}` whether each still said yes to
    being named ([below](#who-is-known-asked-10152), #10152).
  - Remembering someone already known replaces their prints.
- **Who may ask.** Each call on `eyes/who` is taken only from the part
  that asks it on a product lamp, as the kernel names the caller
  (`SCM_CREDENTIALS` and its pid's cgroup, read by the bus;
  `src/who_callers.rs`), never from anything the line says. The socket was
  a direct service with this caller check (the PM's ruling, Queue
  c7688637392) until #10152 moved every caller to the bus, where the same
  check holds each call.

  | Request | Who may ask | Why |
  |---|---|---|
  | `remember` (plain, or `one_face`) | the voice; the kit's bridge | `remember_my_face`; the kit's documented `eyes/who` remember |
  | `remember` with `photo` | pai-cloud | an older pai-cloud's file ask, answered `photos_off` since #10152; the app's photo comes on `eyes/photo` |
  | `photo_here`, `photo_asked`, `photo_yes`, `photo_no` | the voice | asked of the person at the lamp |
  | `visits_yes`, `visits_no` | the voice | a yes or no said at the lamp; nothing sends them today |
  | `forget` | the voice; pai-cloud; the kit's bridge | `forget_my_face`; the app's `face.remove`; the kit's forget |
  | `list` | the voice; the kit's bridge | the voice's names (`known_faces::names_known`); the kit's list |
  | `list` with `waiting` | pai-cloud | the owner's page (`face.list`) |
  | `who` | the voice; the kit's bridge | the voice's who is here; the kit's who |
  | `known` | the voice (in full); pai-skills (the name, its id, its age and `names_rev` alone) | who is known at the lamp, read in place of the old known file ([below](#who-is-known-asked-10152)) |
  | `tellable_check` | pai-cloud | whether a named text from an older sender may name those it names: a yes or no, no name |

  - The voice is `pai-voice.service` run as root; pai-cloud is
    `pai-cloud.service`, pai-skills `pai-skills.service` and the kit's
    bridge `pai-bridge.service`, each run as `pai` (its uid read from
    `/etc/passwd` at start: with none, none of them may ask). The bridge only while the app's Connect SDK is on
    (`pai_msgs::kit::on`, read at each of its requests, as the skills'
    manage helper reads it; [developer-kit-product.md](developer-kit-product.md)).
    The programs the kit deploys run in its unit, and are taken as it is.
  - **With the developer kit on, the bridge's callers are not checked.**
    The eyes check only that the bridge asks and that Connect SDK is on,
    never who asked the bridge. While the kit is on, the bridge serves
    `eyes/who` on the lamp's network (port 8765) with no pairing, so any
    host that reaches it, or any process on the lamp that can, may
    remember, forget, list and ask who through it. This is the kit's own
    exposure, not widened here; with the kit off, nothing reaches the eyes
    that way.
  - Root by hand, a person's own root shell (`sudo` over ssh), may ask
    anything, on positive evidence only: the caller is root in no system
    unit, and its cgroup, read when it connected, is a login session's
    scope, exactly `/user.slice/user-N.slice/session-M.scope`
    (`who_callers::login_session`, as `pam_systemd` places an ssh login).
    Root can read and write the people file anyway, as can some `pai`
    parts this check refuses (what it can't stop, below). It keeps `pai-cloud
    face-remove` (root only, cloud.md) and the identity session's
    `pai-vision-eval session --remember` (run as root,
    [vision-eval.md](vision-eval.md)) working. A lamp whose ssh logins are
    not placed in a session scope (no `pam_systemd`) takes nothing by hand.
  - Anything else is answered `{"error":"authority"}`, the v2 frames'
    answer, before anything is done with its request: another part running
    as `pai` (a skill, an agent's program, a Store app), a transient unit
    (`systemd-run --uid=pai`), `pai` or anyone but root in a login
    session, a unit run as another user than its own, root in any other
    cgroup (another system unit, a `run-*.scope` from `systemd-run --scope`,
    a `docker-*.scope`, `init.scope`) or one whose cgroup could not be read
    (gone before it was read: it fails closed), or a caller the kernel could
    not name. A line that is no request is refused from them too, and
    answered `not_understood` to an asker as before.
  - The journal says each caller's first refusal, once: the request's kind
    (`list`, `forget`, …), the unit (or `no system service as uid N`) and
    its uid, and how many were refused in all; never a name the line
    carried. At most 16 callers are counted apart, the rest together. While
    any are refused, once a minute: `pai-eyes: eyes/who, last minute: N
    requests refused for their caller (…)`.
  - Each call is taken by `services::who_call`: the bus has checked its
    caller against the service's list before a byte is read, and the call
    is then held to what that caller may ask (`who_callers::takes`); a v2
    frame goes to the v2 path. Its tests drive a real bus.
  - The check is the bus's read of the caller's credentials and cgroup a
    call (a second for root in no unit; and the kit's setting for the
    bridge). Its cost on a lamp, with the cgroup reads: owed.
  - **What the check can't stop.** It holds against a part that connects
    itself, not against one that controls an asker or reaches what the eyes
    keep another way:
    - A `pai` process that can attach to `pai-cloud`, `pai-skills`
      (who is known, #10152) or `pai-bridge` (same user, with
      `kernel.yama.ptrace_scope` at 0) can make it ask,
      as [own-keys.md](own-keys.md) says of its own check.
    - The people file itself. The eyes run as `pai` and keep it in
      their own folder (`/var/lib/pai-eyes/people.json`, the folder
      0700 to `pai`), and only pai-bridge, pai-seen and pai-npu hide
      that folder (`InaccessiblePaths=-%S/pai-eyes`). pai-skills and
      pai-tasks run as `pai` and don't, and nothing keeps them from
      the eyes' process: a skill refused `list` here can still read the
      file, names and face prints, and signal the eyes, and pai-tasks,
      with no `ProtectSystem`, can also rewrite the file. Hiding the
      folder from them is the next step, a change of its own.
    - A reused pid. The unit is read from the connector's pid when it
      connects: if that connector is already gone and its pid reused, the
      unit read is another process's, as `pai_ipc::caller` says of its
      best effort.
    - Root can do anything here anyway.
  - The v2 frames ([above](#required-face-setup-trial-8971)) keep their
    own check, the voice's alone, and are then refused as disabled.
- **Said.** The name of the known person at the lamp is kept in the eyes'
  memory alone (`known_now::KnownNow`) and renewed every two seconds while
  they are there; nobody is kept when nobody is near (with
  `PAI_FACE_KNOWN_HOLD=on`, once the hold is over, [below](#held-through-a-miss)).
  It is asked of the eyes on the bus, `{"known":true}` on `eyes/who` and the
  waits on `eyes/known` (the voice's and pai-skills'), never read from a
  file ([below](#who-is-known-asked-10152)). With `PAI_MEMORY_STABLE_ID=on`
  the person's memory id is given beside the name (`id`); off, the name
  alone, as before.
- **Their face.** With `PAI_EYES_SPEAKING=on` and `PAI_BUS=on` too, the
  answer's `face` is the passing id their face has on
  `humans/faces/tracked` (`f3`), kept with the name and gone with it
  (`KnownNow::keep`). Only that id: no picture, print or name. It is what
  lets the voice tell whether the face seen speaking is the known
  person's ([memory.md](memory.md#how-the-voice-uses-it)). Only the voice
  is given it.
- **Permission to name a visitor in guard mode** (#1997, #2562).
  The eyes still take these requests on `eyes/who`, from the voice (or root
  by hand: who may ask, above). The voice does not offer tools to make them.
  - `{"visits_yes":NAME}` keeps a remembered person's yes to being named to
    others: `tell_visits` on their record, absent for no, an optional field
    that an older build drops (which only narrows). It's taken only from
    the known face at the lamp now (`photo::is_here`'s rule, `not_here`
    otherwise), so nothing elsewhere can say yes for someone.
  - `{"visits_no":NAME}` takes it back, at any time, since a no only narrows.
  - Answers: `{"visits":"yes"|"no"}`, or `not_known` or `storage`. The
    journal says yes or no, never the name.
  - The eyes keep the names of those who said yes in their memory
    (`KnownNow::keep_tellable`), taken from the people file at start and
    after every request on the socket. So a no, a forget or a rename
    counts at once. They are counted only when they change (#4493): the
    answer's `names_rev` is that count, which the voice takes as a change
    of who said yes and which makes its face cache cold, so a `who` or
    `list` ask leaves it as it was. Nothing of them is written to a file.
    A new remembering, even under a name that had a yes, starts without
    one: the prints are whoever is at the lamp then. The reset wipes their
    record.
  - pai-cloud asks `{"tellable_check":[IDS]}` for a named text from an
    older sender ([cloud.md](cloud.md)): a yes or no, never a name
    ([below](#who-is-known-asked-10152)). Guard mode names nobody now.
- **The voice** (`crates/voice/src/known_faces.rs`, when
  `PAI_EYES_WHO_SOCKET` is set, its on-switch for the eyes: it asks them
  on the bus, #10152):
  - The model has two functions, `remember_my_face` and `forget_my_face`,
    each with the name. They are called only when the person asks.
  - A forget that waits for set-aside files (#1586) is told as what it is,
    never "My eye could not do that just now": forgotten, or not known by
    that name, and that a few old face records the lamp couldn't read are
    kept apart, forgotten in too if they ever come back, and cleared by a
    factory reset (`known_faces::FORGOTTEN_SOME_KEPT_APART`,
    `NOT_KNOWN_SOME_KEPT_APART`).
  - The hello for someone known is by name. With no known face, it is by
    the name typed at setup, when `PAI_PERSON_NAME` gives one
    ([speaking-first.md](speaking-first.md), #806).
  - What a known person says is told their name and role once a session
    ("The person at the lamp now is Minh, the lamp's owner: you know their
    face.", or "Minh, someone the lamp knows, not its owner" outside the
    private room; on the product (`PAI_PRIVATE_ROOM=on`) only the owner's
    face is told a role; no role while no owner is known,
    `known_faces::note`).
  - With a memory, what a known person asks it to keep and what they say
    goes to their own scope, and a recall asks theirs first, then the
    room's (#764, [memory.md](memory.md#each-persons-own-764)). Forgetting
    a face does not forget what that person said.
  - With a memory, each provider session is one person's: when the known
    person changes (someone else known after 10 s with the one before
    unseen, or at once when the one before was last seen 30 s ago; nobody
    after 30 s unseen and two minutes with nothing said), a new
    session is opened between turns and told only their thread and kept
    things ([memory.md](memory.md#a-session-for-each-person-764-follow-up)).

On lamp-4ace on 2026-10-15 at 08:22, with the office empty, the socket
answered `list` and `who` at once, `remember` with `no_face` after 4.0 s,
and `forget` of an unknown name with `false`. By voice at 08:33, "Hey Lamp,
can you remember my face? I'm Sam." (played, nobody in view) was answered
"I couldn't quite see you. Would you mind looking right at me and asking
again?", the eyes having looked for 4.2 s. Since 08:39 the eyes say no face
after 1.5 s: the same request was answered 3.5 s after the end of speech.

### Who is known, asked (#10152)

Who is known at the lamp is an ask of the eyes, never a file: on the bus
(#10152,
[below](#who-is-asked-on-the-bus-10152)). The
PM's ruling on the topic rule (#10152, Queue c7688637392): "`known` does
not become a topic. A name does not go in front of every reader. It
becomes an ask on the who service". Until then the eyes wrote the files
`known`, `known-face`, `known-held`, `known-unsure`, `known-unsure-face`,
`known-required-face-v2` and `tellable` in `/run/pai-eyes`
(`--known-file`). Now they keep the same state in their own memory
(`crates/eyes/src/known_now.rs`, `KnownNow`), each part with the time it
was written or renewed, as each file kept its modified time. The changes
are the files' own (`keep`, `keep_held`, `keep_found`, `hold_unsure`,
`renew`, `mark_held`, `keep_tellable`), made at once, so
no reader sees half of one. A restart of the eyes empties it, as it
emptied `/run/pai-eyes`. A forget the eyes answer (`{"forget":NAME}`,
`forgot` true or false) lets go who is known before its answer, known
fresh or held unsure, as the camera closing does: the next ask is answered
nobody, and the waits on `eyes/known` are answered at that turn, with no
camera frame needed. `--known-file`, which units from before still
pass, is taken once and ignored, with a journal line; the product units
no longer pass it.

- **`{"known":true}`** is answered in one line
  (`pai_msgs::known::KnownAnswer`):

  | Field | What it is |
  |---|---|
  | `name` | the one known at the lamp; `null` when nobody is, and while they are held unsure (their name is then in `unsure`) |
  | `id` | their memory id, with `PAI_MEMORY_STABLE_ID=on` |
  | `face` | their face's passing id (`f3`) while speaking is judged |
  | `held` | the name is kept by a hold, not matched, marked within 4 s (`PAI_FACE_STICKY`, [below](#held-through-a-miss)) |
  | `unsure` | the one held unsure, `{name, id, face, age_ms}` (**Unsure until a print**, below) |
  | `v2` | the required-face v2 record, `{observation, age_ms}`, for the voice's required-face walk; the eyes give none since their trial was removed |
  | `age_ms` | how long ago the name was written or renewed, with the name only |
  | `names_rev` | a count of changes of who said yes to being named; never the names |

  Each age is as of the answer, and each reader keeps its own bound on it
  (`pai_msgs::known::FRESH`, 4 s; the voice's 8 s `known_lately`; the
  skills' 2 s for the owner). `names_rev` is in every answer, so an error
  line is never read as nobody known.
- **`{"known_wait":REV}`** on `eyes/known` (the socket's
  `{"known_subscribe":true}` went with it, #10152; it is `not_understood`
  on the bus): the eyes answer at once when `REV` is not their count of
  changes and renewals, again at the turn of their loop after any part
  changes or is renewed (a recognition's decision, a request, the camera
  closing), and at least every second
  (`pai_msgs::known::SUBSCRIBE_HEARTBEAT`), so a reader tells eyes that
  stopped from eyes with nothing new. Each answer also carries `changed_us`,
  when who is known last changed on the host's monotonic clock (a renewal
  is no change), for the voice's count of how late it heard a change. The
  eyes keep at most 8 waits, each caller
  within its own share (`known_now::Of::most`): 5 for the voice, 2 for
  pai-skills and 1 for root by hand. A caller past its own share is
  answered `{"error":"busy"}`, so a pai-skills that waits again and again
  never takes the voice's room ([below](#who-is-asked-on-the-bus-10152)).
- **`{"tellable_check":[IDS]}`**, 1 to 20 memory ids (`person_id` of a
  name: `p-` and 16 hex), is answered `{"tellable":true}` only when each is
  someone who said yes to being named, else `false`; never a name. Any
  other shape is `not_understood`.
- **Who may ask** ([the table above](#who-is-there)): `known` and the
  waits (`{"known_wait":REV}` on `eyes/known`) from the voice, in full, and
  from pai-skills, given
  the name, its id, its age and `names_rev` alone
  (`KnownAnswer::for_skills`): never the face, the hold, the one held
  unsure, the v2 record or `changed_us`. `tellable_check` from pai-cloud
  alone. Root by hand may ask all three, in full. None is journaled.
  `known_subscribe`, the old who socket's, is answered `not_understood` on
  the bus.
- **The voice** keeps a wait on `eyes/known` on one thread a process
  (`crates/voice/src/eyes_known.rs`, #10152) and keeps the last answer.
  Every reader reads that copy: none asks, waits or opens a file.
  `coordinator::run_serve` starts it at the service's start, and
  `known_faces::known_of` keys the reads by the bus root. The first
  subscription of a process waits up to 300 ms (`FIRST_WITHIN`) for its
  first answer. A change is heard at the turn of the eyes' loop that made
  it, as the file was written then, so the line's end wait adds nothing
  for hearing it (`speaking_faces::FOLLOW_DECIDED_WITHIN`, 1 s). A wait
  unanswered for 3 s (`SUBSCRIBE_SILENT`, three heartbeats, as the socket
  subscription's silence was, so a pass of the eyes' loop slowed by a
  look is no gap), eyes not on the bus, a refusal, or old eyes that answer
  `not_understood` read as nobody at once, never a stale name, and the thread subscribes
  again after 100 ms, doubling to at most 2 s (`RESUBSCRIBE_FIRST`,
  `RESUBSCRIBE_MOST`); an answer sets the wait back. The journal says each
  change of that, with no name, and once a minute, while any change was
  heard, how many and how late after the eyes made them (`changes of who
  is known heard in the last minute: N, after p50 X ms, most Y ms`).
- **pai-skills** keeps a wait on `eyes/known`, on its own bus root, on one
  thread for its life (`pai_skills::known::Eyes`), so a watch, a hello and
  a watch's tool call read the last answer and never wait on the eyes; a
  service's read, on a thread of its own, asks `{"known":true}` once on
  `eyes/who`.
- **pai-skills** asks the eyes on the bus in place of reading
  `PAI_SKILLS_KNOWN_FILE` (`PAI_EYES_WHO_SOCKET` is no longer read), and
  **pai-cloud** asks `tellable_check` on `eyes/who` in place of reading
  `tellable` beside `PAI_CLOUD_KNOWN_FILE`
  ([skills.md](skills.md), [guard-mode.md](guard-mode.md),
  [cloud.md](cloud.md)). The simulator's eyes answer `{"known":true}` on
  `eyes/who` and the waits on `eyes/known`, on the run's bus
  ([simulator-lamp.md](simulator-lamp.md)).
- **One build apart**, see
  [updates.md](updates.md#what-parts-say-to-each-other-one-build-apart).

### Who is asked on the bus (#10152)

The product owner's rule is strict: every private socket between programs
moves onto the bus. The eyes answer every ask that was a who socket line
on the bus's private service `eyes/who` (`pai_msgs/EyesWho`,
`pai_msgs::known::WHO_SERVICE`; [bus.md](bus.md), "Private calls"), with
`PAI_BUS=on` (the product's): the line, as JSON, is the call's body, and
the answer is the reply's. **The who socket is gone**: every caller asks
on the bus, and the eyes bind no socket. `--who-socket` is taken once and
ignored, with one journal line; the product's unit still passes it for one
build, since an older pai-eyes will not start with the recogniser and
without it ([updates.md](updates.md)). Its row in `paths.tsv` becomes
`moved` when the units' words for it go, a build later.

- **Who may call.** The bus takes a call only from the parts that ask
  anything here, as the kernel names each call's sender
  (`who_callers::ASKERS`: `pai-voice.service` as root, `pai-cloud`,
  `pai-skills` and `pai-bridge` as `pai`, and root by hand,
  `pai_bus::Writer::by_hand`, on a login session's cgroup read as the call
  comes). Anyone else is answered `not allowed` before a byte of the call
  is read. Each call taken is then held to what its caller may ask, by the
  table above (`services::who_call`, the same `who_callers::takes` as a
  socket line), and refused `{"error":"authority"}` otherwise, counted and
  said as on the socket. A v2 frame is the voice's alone, and `disabled`.
- **The camera loop answers.** Up to 16 calls a turn (`MOST_WHO_CALLS`;
  the socket's four connections a turn went with it), through the same
  handling: a
  remembering is answered once its prints are taken, the call kept till
  then. `{"who":true}` on the bus is answered only while the camera is
  permitted, as the bus's answer always was.
- **No answer is given again.** The bus keeps no answer for a retry past
  the turn that gave it (`Server::forget_kept`): who is known may have
  changed since. A caller gives each call its own id
  (`pai_ipc::eyes_who::ask`). The bus names a private caller's reply socket
  by its process, so a process keeps one client for each service, shared
  by its threads one call at a time, first come first served: a thread
  waits its turn within its own bound. The waits have a service of their
  own (below), so an ask never queues behind its own part's wait.
- **The wait for who is known**, the subscription's form on the bus, on
  its own private service `eyes/known` (`pai_msgs/EyesKnown`,
  `pai_msgs::known::KNOWN_SERVICE`; `pai_ipc::eyes_who::wait`), which takes
  a call only from `pai-voice.service` as root, `pai-skills` as `pai`
  and root by hand (`who_callers::KNOWN_ASKERS`), then holds it to what its
  caller may ask as `eyes/who` does: `{"known_wait":REV}`
  (`pai_msgs::known::KNOWN_WAIT`) is answered the
  known answer with `rev`, the eyes' count of changes and renewals
  (`KnownNow::revision`), at once when `REV` is not that count (a first
  wait sends `null`), else at the turn of the loop after any change or
  renewal, and at the latest a second on (`SUBSCRIBE_HEARTBEAT`; after an
  eyes restart, a wait whose `REV` happens to equal the new count waits
  for that second too). A reader
  asks again with the `rev` it was given, so it hears each change at the
  turn of the loop that made it, as a subscriber does. The waits keep the
  subscribers' shares (`known_now::Waiters`: 5 for the voice, 2 for
  pai-skills, 1 by hand; past it, `busy`), the skills' cut and the
  heartbeat; the journal counts waits refused, numbers only.
  `known_subscribe`, the old socket's, is `not_understood` on the bus,
  and `known_wait` is `eyes/known`'s alone (`not_understood` on `eyes/who`;
  anything else on `eyes/known` is `not_understood`), each
  after the caller check: a caller asking what it may not ask is answered
  `{"error":"authority"}` first. A call's body must name its key: `{}` is
  no wait.
- **One limit: a stop is heard at the wait's bound.** A socket
  subscription closed the moment the eyes stopped, and its reader read
  nobody at once. A wait has no connection to close: its reader learns the
  eyes stopped when the wait is not answered within its bound, 1.5 s for
  pai-skills (`pai_msgs::known::WAIT_WITHIN`, past the 1 s heartbeat) and
  3 s for the voice (`SUBSCRIBE_SILENT`, the socket subscription's
  silence, so a loop pass slowed by a look reads no gap), and reads
  nobody then. While the eyes run, every change is heard at the turn of
  their loop that made it, as before.
- **A recording session's eyes serve it apart.** With
  `PAI_EYES_WHO_SERVICE=eyes/eval_who` (the session's drop-in,
  `tools/vision-session.sh`; `pai_msgs::known::EVAL_WHO_SERVICE`) the eyes
  serve `eyes/eval_who` in place of `eyes/who`, and no `eyes/known` or
  `eyes/photo`, so no part asking the lamp's
  eyes who is known is told a participant's name; any other value is
  refused at start (`services::who_service`).
- **Receipts.** Each answered call leaves the bus's content-free receipt
  on the service's `done` topic (unit, status, reply size, time to
  answer), public under the PM's receipt contract (#10152, 15 Dec). On
  `eyes/known` a reply's size and time follow who is known (a name's
  length; an arrival or a leaving), so a reader of the receipts can tell
  when who is known changed, never who: the contract's design, kept as a
  decision.
- **Its cost**: a call is a datagram each way and one read of the
  caller's cgroup (`/proc/<pid>/cgroup`), against a connection, a line
  and the same read on the socket. Measured on a Mac
  (`pai_ipc::eyes_who::tests::round_trip_before_and_after`, `--ignored`,
  300 each, against a server that answers at once, so only the transport
  is timed; load average about 17; the run's output is
  `who-bus-round-trip-20261216.txt` in the pre-release asset
  `lampos-rows-11252`):

  | 300 each, a Mac | p50 | p95 | max |
  |---|---|---|---|
  | an ask on the socket (a connection, a line, its answer) | 10 µs | 21 µs | 38 µs |
  | an ask on `eyes/who` (the process's client kept) | 236 µs | 374 µs | 1.50 ms |
  | a change heard on the socket (a line pushed on a kept subscription) | 16 µs | 36 µs | 363 µs |
  | a change heard on `eyes/known` (a `known_wait` answered) | 68 µs | 118 µs | 1.71 ms |

  On a lamp both wait for a turn of the eyes' loop, up to 250 ms while a
  face is in view, which dominates; the lamp's figure is the kit's.
- **Who asks there now:** pai-skills (who is known: its waits on
  `eyes/known` and its read's one ask, on its own bus root; skills.md),
  pai-cloud (a named
  text's yes, `tellable_check`; the app's photo faces, the faces it knows
  and their removal; cloud.md), and by hand `pai-cloud face-remove` and
  `pai-vision-eval` (a session's `eyes/eval_who`, vision-eval.md), and the
  kit's bridge for its `eyes/who` service (`sdk/bridge/src/services.rs`),
  and the voice (`pai_voice::eyes_bus`, on its own bus root: every ask of
  its face tools, its photo watch, its owner check and required-face
  frames on `eyes/who`, who is known by waits on `eyes/known`). The kit's
  `robot/socket` no longer reaches it.
  - **What the voice gave up with the socket.** A forget sent on someone's
    authority is checked before its call and after the eyes' answer, which
    is dropped if the authority fell meanwhile; the socket also checked
    between its connect and its write. A remembering on the speaker's own
    evidence stops waiting within 20 ms of its lease or proof falling
    (`pai_bus::service::Client::call_while`), and the process's one client
    for `eyes/who` is free for its next ask at once, so a forget right after
    is never kept out; but the eyes are not told (a call has no connection
    to close), and their late answer is passed over. The socket's
    peer check before a required-face frame (`pai-eyes.service` as
    `pai`) is gone: the bus checks only that a private service is one
    uid's, so any program running as `pai` could serve `eyes/who` while
    the eyes are stopped. The eyes answer those frames `disabled` today.
  - **The laptop simulator** (`pai-sim --faces=who`) serves `eyes/who`
    and `eyes/known` on the run's bus, taking the developer's own
    processes (`pai_bus::Writer::same_user`). Only Linux names a caller
    (`SCM_CREDENTIALS`); on a Mac the bus takes such a service's caller by
    its reply socket, owned by the same user, compiled only off Linux
    (bus.md "On a developer's machine"), so `--faces=who` remembers faces
    for the voice on both. The kit's stand-in (`--kit` without `who`)
    answers `eyes/who` on the bus too, knowing nobody.

### Held through a miss

`PAI_FACE_KNOWN_HOLD=on` enables the hold and full-frame crop.
The product sets it (#5522). On lamp-4ace on 23 Oct a face just remembered was not kept
known: with `--full-look 1280x960` the picture is the frame shrunk four
times by taking every fourth pixel, so a face at the desk is 29 to 65
pixels stretched to 112, the same person scored either side of 0.363 look
to look, and each miss took their name and the known file (now the eyes' answer) away (Sixth's
analysis on #3126). With the switch on:

- **The face from the full frame.** The near face's five marks, found in
  the shrunk picture, are carried back to the frame at its own size, and
  only the 112 by 112 face is read from it. That face's region alone is
  decoded at the frame's size, for that look only, with nothing written
  (`who::align_full_region`; "The look's decode", above). Until then the
  look kept its whole decoded frame (`who::align_full`). Both
  remembering and recognising cut it this way, so prints and the faces
  matched against them come the same way: faces remembered before the
  switch are best remembered again. The sitter's prints
  (`PAI_ACTIVITY=on`), the expression read and photos are cut as before.
- **Held through a miss.** The standard hold keeps a recent match in
  memory for up to 4 s (`who::KNOWN_HOLD`, `who::Held`). If the check
  cannot read a print, the name stays answered only for the same
  continuously tracked face. Otherwise the eyes move it aside until
  a print decides or the hold expires (see **Unsure until a print**).
  The match is stamped with its look's own time,
  not after the print's 152 ms, so the second check after it, at 4 s or
  more on the same clock, always lets go (the Reviewer-lead's P2 on
  #5546; stamped after the print it held a third check, past 6 s). A held check
  does not count a visit. A sure hold on the same passing id leaves
  the name and its face as they were and only renews their time to now
  (`KnownNow::renew`, #4493; the face too since #7146; until #10152 the
  known file's and `known-face`'s modified times): the voice takes both as
  fresh for 4 s after they were written (`pai_msgs::known::FRESH`, twice the eyes' 2 s check,
  `pai_msgs::known::RECOGNISE_EVERY`), so without the renewal it stopped
  naming a held face before the next check. With only the name renewed,
  a held person's face went stale under it and their line was taken as
  another face's (#7146). Someone
  else matched, or a face from a photo, replaces them at once. An unknown
  face ends the hold too: a near face that printed and matched nobody keeps
  the held name only if it is still at least 0.30 alike to that person's
  own prints (`who::HOLD_LIKENESS`, under `SAME_PERSON`'s 0.363: their
  flicker sat at 0.34 to 0.36, strangers lower; to be tuned from the score
  line) and, while speaking is judged, has the passing id their face had
  at the match, and that id has been in every look since (`Held::looked`,
  `Held::keeps_print`), but for up to two looks in a row with no face at
  all (`who::UNBROKEN_MISSES`, a detector's flicker: on lamp-52e6 one look
  in about 14 missed the face). Only a near face counts as a face here
  (`who::any_near`, `NEAR_ENOUGH`): a far face or a small flicker in a
  look that misses theirs is a look with no face, not someone else
  (#5546). After a look without that id, a near face but
  not theirs or a longer run of none, the face alone decides, never its
  box or id (`Held::printed`): the next print is theirs only if it is at
  least `SAME_PERSON` (0.363) alike to the eyes' own print of the held
  face: the print of the check that matched them, or of a later one read
  as theirs this way, never one held on the 0.30 bar alone, so someone
  held once on that bar never becomes the reference (the Reviewer-lead's
  P2 on #5546). It is kept in memory only and dropped with the hold or a
  forget. Each gap's return is journaled with numbers only:
  `pai-eyes: known hold: after a gap the near face is 0.412 to the last
  held print (same face at 0.363): same face` (or `: let go`). Then the hold goes on, on their id or on a new one their
  box took (no overlap with its last box, or another box taking it), which
  that held print carries to the eyes' answer (`Held::carry`). Under it, as
  a close family face 0.30 alike or more to their kept prints sitting
  into their place after a gap and inheriting the id, it lets go at that
  check, as with the hold off (the Reviewer-lead's HOLD at 180cc84ebb).
  Anything else lets them go at once,
  the eyes' answer naming nobody, so a stranger sitting down is never named.
  With no print, even an apparently familiar id after a gap cannot
  restore the public name. A new person may have inherited that id from
  overlapping boxes within 1.5 s (#5546). With `PAI_EYES_SPEAKING` off
  there is no passing id, so a missing print leaves the hold unsure.
- **The camera closed lets them go at once**: the name and the one known
  in the eyes' answer go as it closes, held or not.

The hold also reduces churn in the voice cache (#4493).
On lamp-52e6 on 27 Oct each missed check removed the known file
and the next match wrote it back, and the voice journaled its face cache
cold each time (8 to 23 times a run). On lamp-29e7 (#5522) it was 122
times in a day and a half, and a line said while the eyes named nobody,
with their face still in view, is the room's.

**Held on their own id** (#7424), only with `PAI_FACE_KNOWN_ON_ID=on`
and the hold on (off unless set; `who::known_on_id_on`). The shrunk
picture's print of a seated person is poor: on lamp-74ff on 16 Nov the
owner's face scored 0.71 then 0.12 within seconds at a steady height
(#7331), and each print under the 0.30 bar let him go, the name and its
face gone, though his face never left the view; a check
that could not print his face at all would have held him. With the
switch on, a print under 0.30 keeps the held name as no print does: only
while it is on the passing id their face had at the match and that id
has been in every look since (`Held::keeps_print`, the same rule as
`Held::keeps_unprinted`), and only to the 4 s bound from their last
match, which a held print never renews. Another id, a followed id (which
still needs 0.30), a gap whose print is not read as theirs
(`Held::printed`), a forgotten person or the bound let go as before.
Off, nothing changes. The lamp check: on lamp-52e6, a seated known
person for 3 min, quiet and talking, before and after a fresh save, the
eyes' answer naming them in at least 9 of 10 looks; the #5546 swap row
still sends the one who sat down to the room.

**Sticky** (the sticky identity plan, face-recognition-sticky-identity-plan.md),
only with `PAI_FACE_STICKY=on` and the hold on (on in the product unit;
`who::sticky_on`). A known person was too often treated as nobody: one
poor print, a hand or a turned head let the name go. The rules are the
plan's own §3 and T3, T4 and T7, as its owner set them on #7933 (20 Nov,
01:55). That call overrules the first builder's 19 Nov rulings: 20:00 (a
print under the match bar dropping the name), 21:14 (no lower bar after a
recent match) and 22:14 (the first look of another enrolled person
dropping the name), and with them the 15:45 privacy HOLD's 2 min total and
near-face-only read. With it on, once someone is matched:

- **Hard to lose (T3).** Missed prints, no face, a turned head and any
  print, whatever its likeness, on the held face's own passing id or the
  id that follows it keep the internal match (`Held::keeps_print`,
  `Held::keeps_unprinted`, `Held::on_held_face`). After a gap, a print not
  read as theirs keeps it too while it is on that id (`Held::printed`).
  Only a new id, or nobody near for `who::STICKY_HOLD` (30 s, the voice's
  `GONE_AFTER`), clears it. A sure check on that id renews the 30 s
  (`Held::seen_theirs`). An unsure check
  hides the name and does not extend that window. An owner eating
  with his hands over his face (lamp-74ff, 19 Nov at lunch, matched in 0 of
  about 230 looks) keeps his name. `PAI_FACE_KNOWN_ON_ID` (on) is
  subsumed. Off, 4 s as before.
  A new unknown face away from the held place counts as nobody near
  there (`Held::keeps_away`): a print matching nobody at the real bar, on
  a new id whose box centre is more than `who::JUMP_SHARE` of the held
  face's last box width from that box (`Held::saw_near`), keeps the name
  but renews nothing: no `Held::seen_theirs`, no follow, no carry, so the
  name still goes 30 s from the last sighting of the held face, the
  existing bound (the owner's call on #7933, 20 Nov). The journal says "a
  new unknown face away from the one held (across … px, the one held last
  at … px): not at their place, the one held stays (sticky T3) until 30 s
  from their last sighting", with no name. A new id within `JUMP_SHARE`
  still follows (`Held::follow_near`) or lets go, a far face matching
  someone goes through T4 as before, and with no held box nothing changes.
  On lamp-06c1 (#7933 at 443fea27, 20 Nov 15:28) a covered held face left
  the detector and a second small face far across the frame (about 0.13
  to 0.17 across, the held box at 0.40 to 0.50) was the only near face, on
  a new id, so the name let go.
- **Another enrolled person takes two looks (T4).** A print matching
  someone else enrolled, on the held face, keeps the one held; a second
  within `who::TAKEOVER_WITHIN` (4 s), each over `SAME_PERSON` and over the
  held person's likeness, takes the name (`who::sticky_look`,
  `who::Takeover`). Another enrolled person on a new id is named as found:
  the new id has cleared the held name already.
- **A lower bar after a recent match (T7).** Someone matched over
  `SAME_PERSON` in the last `who::REMATCH_WITHIN` (10 min) is matched again
  at `who::REMATCH_LIKENESS` (0.30) when nobody else enrolled scores higher
  (`who::Recent`); a match at the lower bar never renews the 10 min. A
  rematch is held, not a full match: it is written with the held mark
  (`KnownNow::keep_found`, `keep_held`), so the voice reads and keeps it
  as theirs but runs no forget, correction or rule on it, never counts it
  the owner present or alone, and anchors no `adopt`; only a print at
  `SAME_PERSON` is a real match and clears the mark (Friday's P1 on #7933,
  20 Nov 03:16).
  A rematch of another enrolled person on the held face never counts
  toward T4's two looks: it keeps the one held (`who::takeover_uncounted`;
  row 5 on lamp-06c1, 20 Nov, where a covered face rematched another
  enrolled person).
  While someone is held, the lower bar may only match the one held again
  (`who::held_rematch`): a rematch whose person is another is not taken,
  not a match, not a takeover look and no let-go by itself; the hold
  decides as for a print that matches nobody, and the journal says "matched
  again at … to another than the one held: not taken (sticky T7)", then
  whether the one held stays or the hold lets go (`who::rematch_refused_told`).
  Another person still needs T4's two looks at `SAME_PERSON` (and, with
  `PAI_FACE_TAKEOVER_SCORE`, the score bar). With nobody held, T7 as above
  (the owner's call on #7933, 20 Nov, after leg 1b on lamp-06c1 switched
  the held name on a rematch at 0.356).
- **The gap line says what the check did.** After a gap, the known hold's
  journal line ends "same face", "kept on its id (sticky)", "followed",
  "a new unknown face away from the one held", "matched" or "let go",
  decided after the check (`who::gap_told`). Row 5 logged "kept on its id"
  on checks that let the name go, and a check whose print matched someone
  (0.726 to the held set, 1795163856.5 on lamp-06c1) logged "let go".
- **Two switches, on as a pair by the owner's call (row 5).** The detector lost a
  covered face for 0.2 to 3 s at a time and found it again as a new id,
  so T3 let the name go: to another enrolled person on one print (leg E),
  or to nobody for 6 s (leg H).
  - **`PAI_FACE_FOLLOW_NEAR_NEW_ID=on`** follows such an id
    (`Held::follow_near`). The id must be within `who::JUMP_SHARE` of the
    held face's last box (`Held::saw_near`) and the only near face, with
    the sitter check (PAI_ACTIVITY) saying the sitter is not standing up
    (`activity::Judge::not_standing_up`).
  - **`PAI_FACE_TAKEOVER_SCORE=on`** counts a takeover look only on a face
    the detector scored at least `who::TAKEOVER_SCORE`, which reuses
    `still::PERSON_SCORE` (0.8). A look under it keeps and renews the one
    held. Covered prints scored 0.60 to 0.81, and the real swap 0.85 to
    0.89.

  Both are on in the product unit, by the owner's call on #7933 (20 Nov;
  switches.md). E needs both on: with the
  follow alone, the covered face still switched on two looks.
- **A newly seen face is printed at once.** While a name is held, a newly
  seen near face (a near face after none, a new passing id, or a box whose
  centre moved more than a third of its width since the last look) is
  printed on the next look, outside the 2 s cadence, at most once per such
  change and at most every 0.5 s (`who::NewFace`); a steady box asks for no
  extra print. It only speeds recognition, and agrees with T3: that print
  on a new id lets the name go, on the same id keeps it. The cost: one
  print (152 ms on a lamp) per new face or jump.
- **The held mark.** While a name is kept by a hold and not a match, the
  eyes renew a held mark with the name (`KnownNow::mark_held`,
  `KnownNow::keep_held`), answered `held` to `{"known":true}` while it is
  under 4 s old (until #10152 an empty file, `known-held`); a match or a
  let-go clears it. The voice reads and keeps such a name as theirs, with
  a face in view or none (memory.md, "A name the eyes hold"), but a held
  name runs no forget, correction or rule and is never the owner present
  or alone.

The accepted risk is the plan's (§2): until another known face is matched
or the conversation goes quiet, someone else at the lamp is answered from
the current person's memory. Off, nothing changes. The lamp check, owed on
lamp-06c1: the plan's §7 session, judged against §3.

**The followed id** (#4885), only with both `PAI_FACE_KNOWN_HOLD=on` and
`PAI_FACE_REFOUND=on` (off unless set, both on in the product unit,
`PAI_FACE_REFOUND` since C65, the memory owner's call;
`bus_out::follows_from_environment`).
A face turned away and back usually comes back on a new passing id, and the
hold, which needs the match's id, let them go. With both on:

- **Followed.** A new id follows an old one when, as it came, exactly one id
  kept from the last 1.5 s but not seen in that look, and not followed
  already, has its box's centre within the new box's width of the new box's
  centre (`bus_out::Ids::followed`). Two such ids, or two new faces near one
  lost one, follow nothing; the old id seen again ends the link; it lasts
  while the new id is kept.
- **The hold carried, only by a print.** Within the hold, with one near
  face whose new id follows the id at the match (`who::Held::follow`), a
  print of that face at least 0.30 alike to the held person makes the new
  id the match's (`who::Held::carry`), and the known face in the eyes'
  answer is rewritten to it with the name as it was. A new id always comes
  after a look with a near face but not the match's id, so that print must
  first read at least 0.363 (`SAME_PERSON`) to the eyes' own print of them
  (`who::Held::printed`, #5546): someone else beside their lost id, alike
  enough to their kept prints, is still let go
  (`a_followed_id_after_its_gap_carries_only_a_print_read_as_theirs`). Until such a print, the
  new id is another id: seen but not printed (turned, too small), it lets
  them go at once and the eyes name nobody, as before the followed id,
  so their name never goes on an id no print has shown is theirs (the
  Reviewer-lead's P2 on #4917). Under 0.30 alike lets them go, someone else
  matched replaces them, and two near faces never follow.
- **Said on the bus.** `humans/faces/tracked` gives the new face
  `"follows":"f3"`, the id it follows; the second voice then reads a line
  across the change as one face's ([second-voice.md](second-voice.md)).
  The link alone never makes a line the known person's: before the eyes'
  print decides, it is not theirs. A line ending while a follow of the
  known face is pending waits, at most 1 s
  (`speaking_faces::FOLLOW_DECIDED_WITHIN`; the eyes push the change to the
  voice at once, #10152), for the eyes' answer, and is
  theirs only once the hold is carried to the new id (#4966).

With either switch off nothing is followed and no `follows` is said.


Off, nothing changes: each miss lets go, as before. The lamp check: on
lamp-52e6, the lead's face from a seat with the switch on and off, the
score in the journal, the eyes' answer held and `who` naming them.

**Unsure until a print** (#5738) is part of the known-face hold in both
the live camera loop and replay. It has no separate switch. Without the
hold, a missing print still releases the match immediately. With the hold,
a missing print keeps the match sure only while the near face meets
`Held::keeps_unprinted` and no previous check has marked it unsure. Nobody
near or a gap in tracking makes the hold unsure. The usual 4 s bound and
the sticky hold's own expiry rules still apply.

- **The name moved aside.** An unsure check moves the name and its face
  to `unsure` in the eyes' answer (`KnownNow::hold_unsure`; until #10152
  the files `known-unsure` and `known-unsure-face`), renewed there while it
  lasts, and `name` is `null`. Every reader of the name (the first voice's
  name note, memory's person, the skills, the second voice's face cache)
  sees nobody known, as when the hold let go; only the second voice reads
  the hold.
- **A print decides.** A match keeps the name as ever; a held print
  writes it back with the name and the face held (or the carried id); a
  let-go names nobody. That one change also ends the hold
  (`KnownNow::keep`), so no answer shows both, and the voice, seeing the
  hold go, reads the decision.
  The existing match and hold rules decide which prints qualify
  (`who::Held::keeps_print`). Moving the name aside changes no thresholds.
- **Checked every half second.** While unsure with a near face, a check is
  due every 0.5 s (`who::recognise_due_unsure`). This gives the second
  voice a chance to resolve the name within its existing wait.
- **The second voice waits for it.** A line ending while the answer's
  `unsure` is fresh (4 s, as the name) is tied to no one until it goes, at
  most 1 s past the line's end (`speaking_faces::known_once_printed`,
  `FOLLOW_DECIDED_WITHIN`): then the eyes' answer as it stands, theirs
  only if a print wrote it back; still
  unsure at the bound, the room's ([second-voice.md](second-voice.md)). A
  line begun while unsure was admitted as nobody's and stays the room's
  unless the late keeper finds their face.

The original check on lamp-52e6 used row-5738a (from
row-5546i): A's lines after a gap to A with miss-cold 0, the swap and C's
lines to the room.

### Atomic face repair store (inactive)

`who::People::repair_target` and `replace_prints` are public Rust store APIs
with no runtime caller, RPC, or activated switch. The inert controller core
below prepares a work item; no service invokes either component yet.
Ordinary `remember` and `remember_one` behavior stays unchanged. The opaque,
non-cloneable target holds the whole existing record; taking it neither
removes that record nor frees its name. One replacement attempt consumes the
target. It must still belong to the same live `People` instance, with the same record and no
intervening committed save. This requires an exclusive process-local writer;
it is not a lock or transaction shared by separately opened stores.

Repair writes use the one exact sibling `<people>.repair.new`, opened with
`create_new` and mode 0600; an occupied path refuses the attempt without
overwriting it. The file's mode must still be exactly 0600 just before
rename. At `People::open`, the exclusive writer unlinks only `<people>.new`
and `<people>.repair.new` before reading the committed file. These are
uncommitted ordinary-save and repair leftovers, even if they contain a full
JSON record. Cleanup does not follow a temporary symlink and does not remove
a directory in its place; any error except an absent file refuses startup.
The current product, example and lamp-06c1 reset plans list both exact
siblings alongside `people.json`. No glob or wider directory wipe is added.

Before runtime repair activation, the forget path also shares this exact
cleanup: `People::forget_at` removes both unfinished siblings before changing
the canonical records or RAM. It does not wait for a later `People::open`.
An unlink failure returns an error instead of reporting a completed forget
while a temporary could still hold every person. Temporary symlink entries
are unlinked without following them; unexpected directories and neighboring
files are not swept. Existing set-aside and pending-forget handling follows
only after cleanup succeeds. This is file removal, not secure-erasure or
power-loss proof, and adds no RPC or runtime repair activation.

A successful replacement changes only the face prints and clears
`tell_visits`: a new capture cannot inherit the old face's consent to named
visits. The canonical name, existing stable ID (or missing legacy ID),
familiarity and added time remain. Other people, scoring state, memory and
rules are untouched. The store accepts one to five finite, unit-length
128-value prints and refuses any that recognize another known record,
including when the target itself matches more strongly.

The future caller must separately bind final account approval, a fresh
capture and the person's proved yes at the lamp to this target, with expiry
and cancellation. The snapshot and embedding checks provide neither that
authority nor biometric identity or liveness proof. No approval ticket,
capture, expiry controller or consent flow is implemented by these APIs.

Replacement is blocking disk work for a future controller off the capture
path. Success follows a private temporary file's sync, atomic rename and
parent-directory sync. A write failure before rename returns `NotWritten`,
leaving the old canonical file and RAM intact. After rename, RAM immediately
follows the visible replacement; a directory-sync failure returns
`Indeterminate`, never a rollback claim. The caller must consume its approval,
reload and reconcile that outcome before reporting a result, rather than
blindly retrying. Host fault fixtures cover these boundaries; they do not
establish power-loss durability or lamp timing.

### Face repair controller core (inactive)

`face_repair::Controller` adds bounded RAM staging, not an available lamp
capability. There is no RPC, environment read, model, camera/microphone
adapter or runtime activation. `PAI_FACE_REPAIR` is only a declared name;
the constructor receives an explicit enabled value and exact Eyes boot.
One random ticket binds a store target and authenticated account generation
for at most 120 seconds before commit handoff; polls never renew it. The
first single candidate pins the exact `boot/fN`, with no retargeting. Trusted
runtime privacy or account changes and forget entry must call
`invalidate(now)` immediately, without waiting for another frame or supplying
the previous account/ticket. For forget, this comes before potentially slow
`People::forget` store I/O, even if storage later reports an error. The store's
revision check prevents a stale repair write but cannot itself drop the
controller's separate snapshot of the old person and staged prints.
Before handoff this drops the pending target, consent and prints and records
`Cancelled`; `observe` also rejects changed account or denied privacy on a
frame delivery. A fresh observation of another candidate, disappearance or
multiple faces cancels. Future ingress must also call `tick` on capture ticks
so missing fresh observations or expired deadlines need no app poll.
`invalidate` returns `Off` when disabled and `Unknown` without active work;
existing expiry and terminal receipts remain unchanged. It is a trusted
runtime API only, with no RPC or app/model route registered.

`FrameObservation::acquired_at` must be the frame's original monotonic
acquisition time, bound by the adapter to that frame's candidate, never its
delivery time. Old, future and repeated frames cannot refresh presence or
supply new prints. Capture requires five distinct latest observed frames
acquired after consent, each yielding a finite unit-length 128-value print.
Only those 128 values are copied into staging; excess caller allocation capacity
is not retained in capture state or the handed-off work.
Current source bounds are `FRESH_PROOF = 3 s`, candidate freshness 3 s,
`CONSENT_FOR = 30 s` and `CAPTURE_FOR = 4 s`. These are proposed bounds in
the code, not a timing decision from the first builder or measured lamp
limits.

`ConsentProof::from_trusted_ingress` is a constructor seam, not a verifier
or current runtime authority. Its future caller must prove an explicit
spoken yes to this ticket's already-asked question, the admitted microphone
request/session/worker and exactly the pinned face speaking during that
request's actual audio interval. Account initiation, model text or a visible
face does not establish that consent. The core checks supplied ticket,
candidate and time bindings; the authenticated account must then explicitly
attest the exact staged candidate before `begin_commit` consumes the target,
proof and prints once.

The phases are `Waiting`, `Capturing`, `Staged` and `Committing`.
`CommitWork` hands the consumed data to one exclusive store writer off the
capture path; the core performs no write. Once handed off, cancellation,
runtime invalidation or expiry cannot promise rollback: `invalidate` returns
`Committing`, and status remains `Committing` until the opaque
completion returns `Committed`, `Refused`, `NotWritten` or `Indeterminate`.
For a forget after handoff, the exclusive writer must order the store operations
and reconcile their actual outcomes; invalidation cannot retract consumed work
or claim the pending write was cancelled. The inactive writer below provides
this store ordering; no runtime caller is added here.
At most four terminal receipts remain in RAM. Eviction or restart makes a
ticket unknown; after a write handoff, the file may hold the complete old
or new record. Unknown never means unchanged: reload and reconcile the
store, retaining the store's explicit post-rename uncertainty.

The host target for bounded in-memory state/capture calls is under 1 ms,
currently unmeasured. `start` additionally requests OS entropy. Nineteen
controller fixtures pass on the development Mac. The forget-entry fixture
invalidates staged RAM
before actual `People::forget`, checks the cancelled ticket cannot hand off or
revive, and preserves the other person's complete record and stable ID. No model,
hardware, power-loss or end-to-end approval flow is qualified here.

### Face repair writer prerequisite (inactive)

`repair_writer::Writer` accepts the exact owned `People` instance and runs one
fixed thread. Prepare the controller's target and approved `CommitWork` before
transferring that instance; do not borrow another writer or reopen the file to
reserve a target. This is an inactive Rust library handoff, not a live repair
service. A future integration must route reservation, recognition, scoring,
ordinary remembering, photo confirmation and named-visit consent through the
same owner. Those commands, camera/account/Voice ingress, RPCs, environment
reads, capabilities and product activation are not added here.

The adapter holds at most one repair and one priority forget. A short mutex
protects only these in-memory records; no filesystem operation holds it.
Admission and status use `try_lock` and return `Contended` instead of waiting.
No callback or network receiver owns accepted work. The same worker selects
forget next after an in-flight repair returns, including if forget arrives
after storage returned but before its completion was polled. It also drains
accepted work after `close` or caller loss. Close rejects new admission and
does not join a blocked worker. Do not reopen the store until `stopped` confirms
the old owner exited, or the old process is known to have exited.

Trusted runtime must first call the controller's `invalidate(now)` at forget
entry and suppress stale known/tellable publication. Writer admission is not
that invalidation and proves no account authority. Internal monotonic forget
numbers make a retry of the same name refer to the first admitted operation
only while it is live or its result is untaken; its original timestamp and
deadline stay fixed. Conflicting live reuse is refused and a second distinct
pending forget returns `Busy`. After `take_forget` acknowledges the result,
the same number returns `StaleId` for mutation regardless of the new label;
use `forget_status` to read its retained result. An evicted old number also
never executes again. These numbers are not an app token or model argument.
The four acknowledged terminal receipts retain only operation IDs and fixed
status/counts, with no plaintext name or private stable ID. The live retry
name is dropped at acknowledgement and the worker's execution copy before
result publication. This is ownership removal, not zeroization or physical
RAM erasure. Only acknowledged receipts can be evicted. Live operations,
untaken repair completions and untaken forget results stay pinned separately.

Deadline status is separate from actual storage status. At the supplied
deadline, an unfinished operation reports `deadline_exceeded` with storage
still `Pending`: it failed to finish in time, not necessarily to write. The
repair checks before starting and before pre-rename I/O can refuse as actual
`NotWritten`. A forget request also latches that refusal for an older queued
repair, even if forget runs first and fails. A check racing with rename cannot
interrupt the system call. After rename, RAM follows the visible file and the
real directory sync decides `Committed` or `Indeterminate`; a late success
stays a success. The original opaque completion is taken once for
`Controller::complete`; no fabricated timeout result settles it.

Forget always uses actual `People::forget_at` under that same owner, even
after its response deadline. Its result keeps `forgot` and `unsearched`, the
stable ID captured before deletion, and `name_id_free` checked afterward.
Nothing reports forgotten at queue admission. An error can follow partial
canonical/set-aside work and does not mean unchanged; `unsearched > 0` retains
the existing pending-forget semantics. No memory/rules removal, unconfirmed
photo cleanup, success reply or identity publication is performed by this
prerequisite. Those callers must wait for and reconcile the actual result.

Blocking write/fsync/rename has no cancellation guarantee. A permanent stall
leaves one worker occupied and one forget pending, not a second writer or an
unbounded retry queue. Worker failure makes unfinished outcomes `Unknown` and
refuses new work. RAM queue/receipt loss on restart is unknown until actual
store reconciliation; neither replay nor a reboot rollback guarantee is added.
Ordinary forget's existing durability is unchanged.

The host target is under 1 ms for status/admission, including while a storage
barrier is held. All 16 real-store controls passed on the development Mac.
At the actual directory-sync checkpoint, first status took 3,713 ns, the
maximum of 100 repeated status calls 443 ns, and priority forget admission
15,688 ns. The measurement includes the bounded retry helper for an explicit
`Contended` result; it is not a cold filesystem or device measurement. The
separate held-state-lock control returns `Contended` without waiting.
Fixtures use real temporary stores, a test clock and bounded synchronization
at pre-rename/post-rename boundaries, checking success, indeterminate, refusal,
duplicate/saturated admission, completion once, caller loss, actual set-aside
results, cleanup failure and preservation of the other complete record/ID.
They do not demonstrate a bounded kernel-I/O time, device behavior or a live
account-to-lamp repair flow. Native ARM64 and full runtime acceptance remain
separate gates.

### One name for one face, and only a name they said (`PAI_NAMES=checked`)

Off unless `PAI_NAMES=checked` in the voice's environment, beside
`PAI_EYES_WHO_SOCKET` (the worker's `--names-checked`, right after
`--who-bus`, or after an older coordinator's `--who-socket`, taken and
ignored since #10152); built by the fourth builder on 16 October.

**Why** (the first builder, #705, 13:24): on lamp-4ace at 12:11, "How do
you spell my name?" was answered "It's just the single letter …". Then
"No, my name is …" was heard as Spanish words, and the lamp answered
that it would know them by a second name, made up from those words.
Without the switch:
- Any 1 to 40 letters are kept as a name, a lone letter among them; nothing
  checks that the person said it.
- Remembering replaces only a record with the *same* name. A second name
  for a face kept as "A" is a second person with the same face, and from then
  on recognition takes whichever is the closer match each time: the lamp
  may call them either, and their memory, kept by name
  ([memory.md](memory.md#each-persons-own-764)), is split in two.

With the switch:
- **Only a name they said.** `remember_my_face` is refused, before the
  eyes are asked, unless the name is in the person's own words, as the
  service wrote them (`Thread::names_window`, `known_faces::name_heard`):
  - in the turn in hand: what is being heard, or, once the lamp has begun
    to answer, the newest exchange;
  - or in one of the two exchanges before it, if the lamp said it back
    in its last answer and the turn in hand agrees ("Shall I call you
    Jim?" "Yes."), not a yes to something asked since. Agreeing is an
    ordinary yes ("yes", "sure", "of course", "go ahead", "uh-huh",
    "that's it", "vâng", "dạ", "có", "đúng rồi", …) with nothing anywhere
    in the turn that takes it back ("no", "not", "không", "sai", …), but in
    a yes that holds one ("no problem", "no worries", "why not", "don't
    mind"). "Sure, no problem!" agrees; "Yeah, no, it's …", "Of course
    not." and "Dạ không." don't (Ten and the reviewer on #1208: a
    correction mostly comes right after the yes word).

  Each of the name's words must be among theirs, or its letters spelled
  one by one ("J-I-M"), the run being the name's word itself. One letter
  said again and again ("It's Q. Q. Q.") spells only that letter. A word
  with an apostrophe is kept whole, so "It's cold" spells no "S". Accents
  count for nothing ("Jose" is "José", Vietnamese's marks too, and the
  comma below of "ș" and "ț"), whether written as one letter or as a
  letter and its mark, and "double N" is two N, but "double U" is W. A name whose letters they counted otherwise, in
  the turn it came from or the turn in hand ("three letters", seven
  taken), is refused. The model is told to say the name back and ask them
  to spell it (`known_faces::said_by_them`). A "yes" alone never passes,
  so a name the model made up is asked for again.

  A name the model gives as its letters only ("J-A-N-E", "J A N E"), of
  three letters or more, is checked and kept as the word they make, the
  first letter capital ("Jane"; `known_faces::letters_as_word`), so the
  eyes keep, and the lamp says back and greets them by, a name, never its
  letters (lamp-3e83, #5564: "Jane or J-A-N-E?"). Two letters ("A J",
  "T.J.") may be initials and stay as given, except on a rename right
  after the lamp asked for a spelling with `PAI_NAME_LEARN_FIX=on` (#7331),
  where "A l" is "Al". The model's words say a
  spelled name back as a name only, never as letters nor as a choice
  between the name and its spelling (`SAY_IT_BACK`, `NOT_HEARD`,
  `NOT_HEARD_SPELLED`, `NEAR_TO`); `NOT_HEARD_SAY_AGAIN` says no name back.
  At setup, with the onboarding nudge off, a person's line that spells
  their name is told the read-back to say beside it, the name as a word
  ([onboarding.md](onboarding.md), #5580 row 2).

  Why the turn in hand, from lamp-4ace on 16 October at 16:46 (the first
  builder on #1057, the records described without the words): a
  three-letter name was kept after "Sure." and a lone digit, the turn
  before those a one-letter name corrected with that letter three times.
  Another was kept from "Hey, I'm …" heard wrong while the person was
  still correcting it. And seven letters were put together from four
  spelled letters, an ordinary first name said twice between them, and
  "three letters".
- **The first name at setup is said back for a yes** (#5140, lamp-0c4e on
  3 Nov: the face was kept under the first name heard, misheard, and a
  misheard name could never pass the check above). While the walk has not
  yet ended "who you are" (`onboarding::who_you_are_open`, read only for a
  `remember_my_face` with names checked; `FaceSwitches::at_setup`), two
  more rules hold before anything is sent to the eyes
  (`known_faces::run_switched`):
  - **Said back:** a name is kept only once they said it, the lamp said
    it back in one of the exchanges the check holds, and their next line
    was a plain yes to it (`known_faces::plain_yes`;
    `known_faces::said_back_and_agreed`), or once they spelled it in the
    turn in hand. So the usual walk, "Marie, right?" "Yes.", then "May I
    remember your face?" "Yes.", keeps the name in that one call. The yes
    may carry the save's own ask, as people say it: "Yes. That's right.
    Please remember my face." (`known_faces::BESIDE_THE_SAVE`: remember,
    face, save, keep, and, now, go ahead, can you; stable 10226 on
    lamp-52e6, 5 Nov, kept no face on it and ended the walk with the name
    only). Only here: a rename's yes keeps the plain words. A
    correction after the read-back ("No, it's Loren.") is no yes to it,
    and a yes to the face question with no read-back before it is no yes
    to the name. A read-back folded into the face question ("Nice to meet
    you, Marie! May I remember your face?" "Yes.") is no read-back, since
    its yes may answer only the face (`known_faces::said_back`). Otherwise
    nothing is sent and the model is told to say the name back and ask if
    it is right (`SAY_IT_BACK`). The voice keeps that refused save
    (`second_provider::HeldSave`, as a held forget is kept) and runs it
    itself once the person agrees to their face being kept
    (`known_faces::face_agreed`): a plain yes to the face question after
    the name's yes, or a yes to the read-back whose own words ask for the
    face ("Yes. That's right. Please remember my face."). A plain yes to
    the read-back alone keeps it held and the model is told to ask "May I
    remember your face, so I know you next time?" first; anything but a
    plain yes to that drops it (the first builder's HOLD on #5700: the
    walk keeps a face only after a clear yes to that question). The name
    is judged as `known_faces::held_save_verdict` judges it (a name held
    as letters, "J-A-N-E", as the word they make, "Jane", as the run
    does: Fifth's P2 on #5580). It runs through the same runner
    and check as a model call, so it counts as the walk's face save; the
    model is told the face is kept, or, when the eyes keep nothing, that it
    was not kept and why, and a model call after it gets
    `ALREADY_KEPT`, never a second save. A correction, a spelling, another
    name, a no, a new save call, a second face seen speaking the yes, a
    line held by a face's gap, another session or 45 s (`HELD_SAVE_FOR`)
    drops it (lamp-52e6, 5 Nov, #5391's check: "Walter. Have I got that
    right?" "Yes, that's my name." made no call and kept no face). A yes
    no face was seen saying, even with no face in view, still runs it
    (the lead, 9 Nov: the owner may not face the lamp; when the eyes then
    find no face, the model is told it was not kept, and why). With
    `PAI_KEEP_QUIETLY_ONE_FACE=on`, a line held by a face's gap or carried
    does not drop it when it is theirs by the face-in-view rule and the
    scope's known person is the one the save keeps
    (`second_provider::theirs_by_face`, memory.md). A plain
    yes dropped for the second face is told to the model as a face not
    kept, and why, so it makes up no reason of its own (lamp-52e6, 5 Nov,
    Fifth's run B on #5415: "I need to know who you are first"). With nothing held, while "who you are"
    is still open and no face was kept in the last 45 s, a plain yes to
    the name the lamp's last answer said back, the name the person's line
    before gave (`known_faces::read_back_name`), has the model told to ask
    the face question, and a plain yes to that question (or a yes to the
    read-back that asks for the face itself) runs the same save with no
    model call at all, through the same gates (`second_provider::yes_save`,
    `known_faces::face_agreed_name`); a model save of that name within
    45 s after it gets `ALREADY_KEPT` (#5684: "Name is Walter.", "Walter,
    did I get that right?", "Yes. That's my name." with no call ended the
    step with the name only). The face question is known in English and
    Vietnamese; in another language its yes still waits on the model's
    call. It is a line that asks leave to remember their face ("May I",
    "Can I", "Shall I", "Do you want me to" … then "remember your face"
    or "remember the face"), with nothing in it that turns it round or
    makes it a choice ("not", a "n't" word, "never", "forget", "rather",
    "unless", "instead", "or", "without", "skip", "no"; in Vietnamese
    "nhớ khuôn mặt" with "đừng", "quên", "chẳng", "hay" or "hoặc"
    anywhere, or "không"/"chưa" before that "nhớ"), so a yes to "Would
    you rather I didn't remember your face?" or "May I remember just
    your name, without your face?" keeps nothing (Fourteen's HOLDs on
    #5720). A read-back and the face question in one line
    ("Walter, did I get that right? May I remember your face?" "Yes.")
    is neither, so its face waits on the model's call. While
    it is held, the onboarding walk keeps "who you are" open for it, up to
    45 s (`onboarding::face_save_held`, `FACE_SAVE_HELD_US`), instead of
    ending it done with the name only 15 s after the lamp's read-back
    (the Reviewer-lead's P1 on #5415). The walk's own script
    (`skills/onboarding/skill.toml`, `who_you_are`) says the name back as
    a question on its own and waits for its yes before it asks the face
    question, so the usual walk reaches the eyes in one call; it asked the
    face question with the name folded in before, which was refused every
    time (Fifth on #5415). The name's window leaves out a wordless cut-in
    (no words of theirs, and the lamp silent or answering with its fixed
    line), so it never pushes the read-back out; a lamp line of other
    words in a turn with no words of theirs stays in it.
    The speaker check holds only where the eyes read speaking
    (`PAI_EYES_SPEAKING=on`). There, the yes must be seen spoken: a
    still face, such as a photo or a paused clip on a screen, never is,
    so a test kit needs a talking face (the Reviewer-lead's P2 on #5415).
    With it off, a yes said off camera by someone else while the person
    who asked is alone in view keeps the asker's face, as a model's own
    second save call would (#5391's path has the same gap).
    `replace` still needs the read-back in the
    lamp's last answer (`known_faces::agreed_to`).
  - **Spelled:** a name not heard is asked for spelled out (`NOT_HEARD`),
    once: when the lamp already asked them to spell in an exchange the
    check holds, a name still not heard never asks again
    (`known_faces::not_heard`; lamp-3e83, #5564: the lamp asked for
    spellings too often). If they spelled after that ask, it is told
    `NOT_HEARD_SPELLED`, which has the model say back the name the letters
    make, as a name only, and wait for a yes. If they gave no letters, it
    is told `NOT_HEARD_SAY_AGAIN`, which has the model ask for the name
    once more and say no name back: a name they never said or spelled
    can't pass a read-back's yes, so "Lauren?" and "Yes." would only loop
    (Jarvis's P2 on #5580).
    When the lamp's last answer asked them to spell
    (`known_faces::spelling_asked`) and the turn in hand spells a name
    letter by letter, the letters are the person's own words: the face is
    kept under the name as spelled (each run of letters capitalised, the
    runs joined by a space), not the model's guess, and it needs no yes.
    There must be as many spelled runs as the model's name has words.
    Letters said without that ask ("I work at I B M", "I'm from the U S")
    are no name, and the name goes through the read-back above (El's HOLD
    on #5159). With `PAI_NAME_LEARN_FIX=on` (on in the product unit, #7331) a
    rename (`replace`) takes the letters the same way: spelled in the turn
    in hand right after the lamp asked for a spelling, they are the name
    and its yes, two letters joined as a word ("A d a", "A, d, a" and
    "A l" send `{"remember":"Ada","replace":true}` and "Al"); on lamp-74ff
    such a rename was refused as not heard or not agreed
    (`known_faces::tests::a_spelled_short_name_is_heard_on_a_rename`).
    With the same switch, a name that sounds like a letter is one name
    however it was heard (`known_faces::as_said`, V2 on lamp-74ff): speech
    to text writes such a name as the letter, so for the name checks and a
    rename's yes (here and in the held rename) a lone letter not in a
    spelled run is read as the word it is said as when that is the name's
    ("J" is "Jay", "B" "Bee", "L" "El"), and a name that is a lone letter
    is judged as that word. Heard "J", said "Jay" and spelled "J a y" agree;
    the eyes still get the model's name, and an alias the eyes keep is left
    as it is (`a_name_heard_as_its_letter_is_the_same_name`).
    With the same switch, a name kept from letters spelled to it, at the
    first save at setup and on a rename alike (spelled in the turn in hand
    after a spell ask, or a correction below), is said back as a
    statement, not a question: the eyes' answer gets `say_back`, the word
    and its letters ("Ama: A, M, A. Got it.", `known_faces::spelled_back`),
    and the model is told to say exactly that and ask nothing more
    (`SPELLED_KEPT`). A misheard letter (B/D, M/N) is then the person's to
    hear. The line right after that read-back may correct it, though the
    lamp's last words were no spell ask: the read-back is found in the
    lamp's last answer as a word right before its own letters
    (`spelled_back_in`), and the turn in hand either spells the new name
    (`spelled_by_them`) or names letters by a word ("No, N as in nose.",
    "N for nose", `letters_named`) and the new name is the read-back's
    with only those letters changed, at most as many as it names
    (`corrects_spelled_back`). Such a line is the rename's yes and passes
    the name checks and setup's read-back gate; any other name, another
    letter changed, or no such line is refused as before, and
    `rename_agreed`'s guards still judge every other yes
    (`a_spelled_name_kept_is_said_back_and_one_line_corrects_it`). The
    walk's own read-back of a spelled name before the face question
    (`onboarding::spelled_name_note`, "…, did I get that right?") is
    unchanged. Letters that disagree with a count
    they gave ("four letters", five spelled) are refused, as above.

  Past setup, the
  check is as before. Nobody is known yet at setup, so the line is the
  room's: another voice's "Yes." or spelling counts the same as theirs
  ([onboarding.md](onboarding.md), step 2).
- **A new face only on a yes to keeping it** (`PAI_NAME_LEARN_FIX=on`,
  on in the product unit, #7331). Past setup, a `remember_my_face` with no
  `replace` is sent to the eyes only when the turn in hand asks for their
  own face ("remember my face") or agrees to the lamp's face question in
  its last answer ("Shall I remember your face as Ada?"; both
  `known_faces::speaker_gave_face_leave`). Anything else, a name alone, a
  no or another answer, sends nothing, before the name's own checks, and
  the model is told to ask that question (`ASK_FACE_FIRST`). A name is no
  yes to keeping a face (the first builder on #7331). Setup asks its own
  face question, and a rename takes its own yes. While the eyes' answer
  names a face at the lamp (`known_faces::known_now`, the answer the
  second voice's rename force reads), the save goes to the eyes as before:
  a known face's "Call me Jay." is answered "known as" and the rename is
  held for their yes, and two faces are the eyes' own refusal (#7653,
  row-7422c on lamp-52e6;
  `a_known_face_giving_another_name_reaches_the_eyes_and_is_asked_to_rename`).
  A line keeping the face out
  (face words with "out", "off" or "forget" and no refusal word: "Keep my
  face out of this, I'm Kesh.") keeps nothing and asks nothing, never the
  face question it just refused (`FACE_KEPT_OUT`, at setup
  `SETUP_NOT_KEPT_NO_ASK`; Heron's HOLD on #7622); "Don't forget my face"
  is asked first as before. Off, a new face is kept
  on the call as before
  (`known_faces::tests::a_new_face_is_kept_only_on_a_yes_to_keeping_it`).
- **A known face only, when the eyes' name let the save past the face
  question** (always, #7704). The eyes' name stays fresh up to its 4 s
  (`FRESH`) after a
  known face leaves, so a stranger who steps in and gives a name in that
  gap was saved as a new person with no face question. Now
  that save alone (the face question skipped only because the eyes
  named a face) is sent with
  `"known_only":true`. The eyes refuse a capture recognised as nobody,
  under a name nobody is kept under, with `{"error":"not_known"}` before
  the new-person save (`who::People::remember_one_known_only`,
  `Refused::NotKnown`; the journal says "asked for a known face only, it is
  known as nobody"), and the voice tells it as the face question
  (`ASK_FACE_FIRST`), nothing kept. A known face is still answered "known
  as" and the rename held (#7653), and their own name on their own face is
  still kept in place
  (`a_save_for_a_known_face_only_refuses_a_face_known_as_nobody`,
  `with_known_only_a_face_the_eyes_do_not_know_is_asked_the_face_question`).
  `known_only` is sent only when true: eyes from before it refuse a field
  they don't know, so voice and eyes ship in one build.
- **A question is no ask, and a known face is told so**
  (`PAI_FACE_QUESTION_NOT_ASK=on`, on in the product unit; lamp-74ff,
  19 Nov: "Did you remember my face then?" and "Do you remember my face?",
  right after the face was kept, called `remember_my_face`, and the name
  checks answered that the lamp couldn't take the look). The function's
  description, names checked or not, says that a question of whether the
  lamp knows or remembers them ("Do you remember me?", "Did you remember my
  face?", "Do you know my face?") is no ask: answer it from who you see now,
  never with this call. With names checked (`PAI_NAMES=checked`, as in the
  product), before that line it says every clear ask to
  remember them is a call in any turn, also when their face was kept
  earlier in the conversation (the handler answers that it already knows
  them, below) and before they said their name (with an empty name, told
  `There was no name in that for me to keep.` before any look) (#8053,
  row-8053q on lamp-52e6, 21 Nov: such asks called it 17 of 30 after a
  save, and an ask with no name rarely after a greeting or after the lamp
  asked a name; `known_faces::ASK_IS_A_CALL`). The line's words are never judged in the handler:
  whether a line asks or only wonders is the model's call. In the handler
  (`known_faces::run_switched`), before any name check, a call with no
  `replace` past setup's first save, whatever the line says:
  - for the face the eyes name now (`{"known":true}`), under that same name
    (case, accents and spaces folded, `known_faces::already_known`), only
    as a fresh real match (the owner, 20 Nov 02:18): the eyes' name within
    4 s (`FRESH`), the eyes marking held names (`PAI_FACE_STICKY=on` in the voice,
    #7933's held mark, the answer's `held`) and no fresh held mark. A held name, or eyes whose
    held names can't be told (`PAI_FACE_KNOWN_HOLD` renews the name
    with no mark), goes to the eyes, whose fresh look answers `already` or
    `not_like_them`. Otherwise it
    answers `{"already_known": <name>}` with a note to say the lamp already
    knows them (`ALREADY_KNOWN_NOTE`). Nothing is sent to the eyes and
    nothing saved.
  - any other call, a question or not, goes on as before.

  A face known by another name, a rename and the setup walk's first save
  go as before; "Remember my face." from an unknown face still saves. The
  voice's journal names this the check here, not the eyes'
  (`known_faces::answered_here`). Off, as before
  (`with_face_question_a_known_face_sends_nothing_and_any_other_call_goes_as_before`).

  The description is scored on the real model by `pai-voice probe-tools
  PROVIDER_CONFIG SECOND_CONFIG [RUNS] --face`
  (`second_provider/probe/face_question.rs`): 32 made-up lines, 16
  questions whether the lamp knows them and 16 asks to remember them, half
  English and half Vietnamese, each asked as the next turn after a face was
  kept, with the description as the switch off (`before`) and on (`now`),
  names checked. It prints only how many requests called
  `remember_my_face`, per arm, line, kind and language. Run it on a lamp as
  `probe-tools` is run (docs/second-voice.md), through the relay:

  ```sh
  systemd-run --pty --wait \
    -E PAI_SECOND_DEEPSEEK_BASE_URL=https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek \
    /opt/pai/voice/current/pai-voice probe-tools \
    /etc/pai/voice/provider.json /etc/pai/voice/second.json 1 --face
  ```

  With the same switch, two more (lamp-74ff, 19 Nov):
  - **A name confirmed this session is reused** for a later save of the
    same face, not heard again (requests 27 and 28 were refused as "name
    not heard" right after the name was confirmed). A save whose name was
    said back and agreed, or spelled, keeps it in memory with the one near
    face in view then (`known_faces::note_confirmed`, before any refusal;
    a forget clears it). A later save of that name stands as heard only
    when all hold (`known_faces::reused_name`): the same name, folded;
    exactly one face at least 0.10 of the frame tall in the eyes' newest
    look within 1.2 s (`speaking_faces::SpeakingFaces::one_near_face`,
    `NEAR_FACE_HEIGHT`, the eyes' own `NEAR_ENOUGH`); and that face is the
    same track as at the confirmation, the same passing id or one the eyes
    said follows it (`SpeakingFaces::same_track`). A held or carried name
    is never one. The save then goes to the eyes' own checks as any other:
    a name kept for another face is refused there, told as `NOT_LIKE_THEM`,
    which never says the name is kept. The faces are the second worker's
    own reader (`second_provider::worker`, `known_faces::sees_tracks_with`).
  - **A face kept again is said to be known already.** The eyes answer a
    remembering of a name already kept, the face matched as theirs as a
    whole (`SAME_PERSON`) and no `replace`, with `"already":true` beside
    `remembered` (`who::Remembered::already`, always; a voice that does not
    read it ignores it). The voice then tells the model to say it already
    knows their face ("I already know your face, Ana."), never "I'll know
    you now", and drops the visits line said at the first save
    (`ALREADY_KNOWN_NOTE`). Off, as a first save.
  - **A rename is not told the visits line again.** A `replace` the eyes
    made (their `replaced` not empty, Ana renamed Ben) is never told known
    already, but the visits line (`VISITS_LINE`) is taken out of its
    `also_say`, since the person heard it when the face was first kept;
    the other lines, `ok` and `remembered` stay
    (`known_faces::told_already`). A replace that replaced nothing is a
    first save and keeps the line. Off, as before.
- **The word that called the lamp is not their name**
  (`known_faces::only_the_call`, 25 Oct).
  - **What's refused:** a name heard only as the line's opening word, past any greeting and set off by a comma or a
    stop with more said after it, when that word is the lamp's name or one the service writes for it
    (`attention::written_for_the_name`: "Man", "Helen", "Lynn", "Louvre" and the rest). The model is told to ask them
    their name.
  - **Why:** on lamp-4ace on 24 October the owner's "Lamp, remember my face, and I'm …" was heard as "Man. Remember my
    face and do", and their face was kept as "Man" and greeted by it.
  - **Still a name:** a line that is only the name ("Helen."), or the name said again as theirs ("Helen, remember my
    face. I'm Helen.").
- **One name for one face.** The voice asks the eyes
  `{"remember":"Jim","one_face":true}`. Prints already someone's under
  another name are refused with `{"error":"known_as","known_as":"A"}`
  (every name they are known by: "A and C", since `replace` forgets
  them all), and
  the model is told to say the new name back and ask whether they want to
  be known by it instead. Only once they say yes does it call again with
  `replace` true (`"replace":true`), and the eyes then forget "A" and keep
  "Jim" in its place (`People::remember_one`), answering
  `{"remembered":"Jim","replaced":["A"]}` (`People::remember_one_replacing`,
  `who::Remembered`): the voice moves the setup owner on a rename only on this,
  when it is exactly the owner (Reviewer-three's P1 on #5149, [second-voice.md](second-voice.md)). `replace` is refused before
  the eyes are asked unless the lamp said the new name in its last answer
  and the turn in hand is a plain yes to it: yeses, the name itself and
  words that stand beside a yes ("please", "that's fine", "call me …",
  "go for it", "I'd like that", "gọi tôi là …"), and nothing else, not
  said as a question ("Yes?", "Dạ?", which is "sorry, what?")
  (`known_faces::plain_yes`). "Yes, but it's Kess.",
  "Sure, why not Kess?" and a spelled correction are asked about again
  (the reviewer on #1208). A misheard name is never put in place of one
  they have while they are still correcting it. A name kept from an
  earlier exchange needs the same plain yes. The journal says "did not
  remember a face: it is known by another name", without the name.
  - **Never to the typed name by voice:** a rename to the owner's typed
    name is refused by #5483 (#5519).
  - **The old name is kept as an alias** (#5485). A rename keeps the names
    it replaced, and their own aliases, in the person's `aliases`
    (`who::Person`), each once in any case and never the name now kept; a
    remembering under the same name keeps them. Only with
    `PAI_MEMORY_STABLE_ID=on`, as the memory id is carried: off, the file
    is as before. An optional field that
    only adds, so the file keeps its version: a file from before it loads
    with none, and an older build reads past it and drops it on its next
    save. Nothing reads the aliases yet.
  - **A forget reaches an alias** (#5570). Forgetting a name kept only as
    an alias drops it from the alias list, in the people file and in a
    set-aside record, and answers that it forgot; the person under their
    live name stays. A forget that waits for a set-aside file drops it
    there too once it can. A new record under a name another record holds
    as an alias takes it from that record, so no two records hold one name.
    Still to do in the reader's PR: a live name wins over an alias, and a
    rename away from the owner's typed name is guarded with #5519's.
  - **A rename's yes by its guards** (`PAI_NAMES_RENAME_YES=on`, off
    unless set, on in the product unit since #6859 after 9 of 9 on
    lamp-52e6 on 9 Nov and the re-run on 15 Nov, #5485; only with `PAI_NAMES=checked`; the second route; #5485).
    On lamp-29e7 on 6 Nov a known face B asked to be called A, and every
    yes was refused: "Yes. Please forget the name B, and this is my face,
    the face of A." held words outside the list, and "Okay. Can you repeat
    my name again?" is a question, which the model also answered with no
    call. The lamp then said it would use A, while the face was still B.
    With the switch, `replace` takes `known_faces::rename_agreed` in place
    of the plain yes: the lamp said A in its last answer; a sentence of
    the turn that is no question agrees (`agrees`); nothing takes it back
    (the no words, plus "but", "actually", "though", a maybe:
    "maybe", "perhaps", "có lẽ", a hesitant yes: "wait", "hold on",
    "hang on", "let me think", and the Vietnamese "nhưng" (but) and
    "khoan" (wait), each as whole words, so "Okay, wait.", "Yes, hold
    on.", "Ừ, nhưng thôi." and "Khoan đã." are asked once more, as #5572
    asks an unclear yes); and the turn names no
    one else: no name given once A's own words are taken out
    (`gives_a_name`), no spelled run but A's, and no word one letter from
    a word of A's of four letters or more ("Dạ, Kess ạ." to "Kesh"). No
    word is judged by its capital letter, which is the transcript's. A
    said in an exchange before and agreed to so is heard for the rename
    (`heard_for_rename`). Every #1208 correction is still asked about
    again. The voice also holds the rename (`second_provider::held_rename`,
    as the held setup save): when a `remember_my_face` answer asks about
    it (the eyes' `known_as`, or a `replace` refused before the yes), it
    keeps `{"name":A,"replace":true}` with the asker (the line's own known
    person, or theirs by the one-face rule; never a gap-held line, nor a
    carried line unless it is read as its carried person's, below). The
    same session's next spoken turn, within 60 s, runs it with
    no model round when that turn is a yes by the guards above and either
    their face is the one seen saying it, or no face was seen saying it
    and theirs is alone in view with no other voice heard
    (`ScopeLease::by_one_face`). That last way is a risk accepted, and
    the one place the one-face rule counts for a yes: with no face seen
    saying it, a yes is taken from the known face alone in view when no
    other voice is heard, so a voice off camera could rename that face.
    It is kept because on lamp-a63e on 6 Nov the mouth read came back
    unread in 96% of looks at a known face, so "seen saying it" alone
    would almost never pass. The first builder accepted the risk for the
    switch-on (#6594, #6859). It runs through the same runner as a
    model call, so every name and owner check still applies, and the
    model is told the result. Any other turn drops it: a no, another name,
    another face seen saying the yes (told), a carried line not read as
    the asker's, another session, a new save call. With
    `PAI_NAME_LEARN_FIX=on` (on in the product unit, #7331), one turn that is no
    yes only because the question was cut before its name was heard (the
    thread holds the question's answer as the one cut last, and what played
    of it does not say A, `crate::said_as_heard`; `Thread::cut_played`) keeps
    the hold instead, once, and the model is told the question was not
    heard and to ask it again (`held_rename::ask_again_note`); the 60 s and
    every other guard stand, and nothing is renamed without the yes to the
    question asked again. On lamp-74ff a line began over the question,
    none of it played, and the rename was dropped in silence
    (`a_rename_question_cut_before_its_name_keeps_the_hold`). With
    `PAI_RENAME_SHORT_YES` too (off in the product until its ROW with a
    person), a yes no face was read saying is read again by the
    short-line rule of `PAI_VOICE_SHORT_LINE_SPEAKER` (whether or not that
    switch is on; `held_rename::yes_speakers`,
    `SpeakingFaces::short_line_speakers_with_boot`): a one- or two-word
    yes spans under the three looks a line needs, so on lamp-52e6 (13658,
    17 Nov) the asker's yes was nobody's, the one-face count (also three
    looks) took no one either, and the rename ran only on the third try
    (#7419). Their face read still before it and speaking in it now says
    it; another face's short yes is still "another face was seen saying
    the yes", and nobody in view is still nobody's
    (`a_short_yes_from_the_askers_face_runs_the_rename_with_the_fix`).
    Only the held rename's sight and its asked note read it. A line carried into the
    asker's conversation going on and read as theirs
    (`PAI_CONVERSATION_CARRIED_MEMORY`, `ScopeLease::read_carried`: their
    own face the one face in view, none seen saying it, no other voice
    shown) may ask the rename and give the yes, the carried person being
    the asker (`ScopeLease::kept_by_one_face`,
    `held_rename::carried_one_face`); its journal line says the yes ran
    on a carried line read as theirs, with request ids only. This extends
    the one-face risk above to a rename on a carried line, accepted by the
    memory owner on 13 Nov (#6859, lamp-52e6: the yes and the second ask
    were carried lines and were dropped). Still refused: a carry for a keep
    only or whose keep waits for a yes (`saves_carried`), a gap-held line,
    a carried line with `PAI_CONVERSATION_CARRIED_MEMORY` off or narrowed
    after (another voice), and another person's line. No forget runs on a
    carried line (`forgets_need_mouth`), as before. While a rename asked
    has not run, each turn
    of its session by the asker, for as long as the thread remembers the
    conversation, is told the face is still B (the asker by the same test
    as the yes: their face seen saying it, or none seen and theirs alone
    in view), nothing was renamed, and never to say it changed. A turn
    not proven the asker's (no face seen saying it and not theirs alone
    in view, as with two faces or another voice; their face seen saying
    it beside another; or faces seen saying it while the eyes know no
    one in view) is told only that no rename has run and never to say
    it changed, without the old name, which can't be shown to whoever
    is speaking. A turn proven someone else's (faces seen saying it while
    the eyes know who is in view and none is the asker's, or another
    known face alone in view) is told nothing. A forget (`forget`,
    `forget_everything` or `forget_my_face`) ends the held rename and this
    note once it is let run, before it is awaited, on that turn and every
    later one, even if the turn is then revoked or dropped
    (`held_rename::forgot`). The eyes read who said
    each line while the note waits. The only wait left on a yes is the eyes' own (`DEADLINE`, 6
    s; about 2 s on 29e7), under the wait sound. Off, everything is byte
    for byte as before. Tests: `known_faces::tests::the_29e7_yeses_to_a_rename_are_agreed_by_their_guards`,
    `every_1208_correction_is_still_refused_by_the_rename_guards`,
    `a_hesitant_yes_to_a_rename_is_asked_again`,
    `the_rename_gate_takes_the_guards_only_with_the_switch`,
    `second_provider::held_rename::tests` and
    `second_provider::tests::held_rename`.
- **A near face with a near name is asked to spell it** (#2176 row 4). On
  lamp-4ace on 20 Oct a person known since 16 Oct was saved again under
  their name misheard by one letter: the new prints came to at most 0.359
  against their own, 0.004 under `SAME_PERSON` (0.363), so the check
  above let it through. Now, with no print at `SAME_PERSON` to anyone, a
  print at or over `NEAR_PERSON` (0.30) to someone known by a near name is
  refused with `{"error":"near_to","near_to":NAME}`, naming the likeliest
  such person, and nothing is kept. Near names (`who::near_name`) are two
  names of three letters or more that aren't the same name but are one
  letter apart (one put in, left out or changed), or no letters apart,
  once lower-cased with accents and tone marks taken off. A near name with
  a far face changes nothing, so a Linh is never asked about unless their
  face is near Minh's too.
  - **No known name is said back.** The model is told only that it may
    have misheard, and to ask them to spell their name. A name the person
    hasn't said or spelled never passes (`known_faces::name_heard`), so a
    "yes" to a name the lamp said can't stand in for it. Without that, a
    sibling who said yes to "are you Minh?" would have taken Minh's face,
    and with it Minh's memory (the reviewer's P1 on #2202). It also keeps
    a known person's name from someone who isn't them (P2).
  - **Once spelled,** the model calls again with the spelled name and
    `"apart":true`, whatever the first call held, so the person is asked
    once (Reviewer-lead's P3 on #2252). The known name spelled: judged
    against theirs, as below. Another name: kept beside the near one. The
    voice takes `apart` only when the turn in hand spells the name letter
    by letter (`known_faces::spelled_by_them`), a name of two words spelled
    as one run ("M A R Y A N N") included. A name said again can be
    misheard again as exactly the near name, so it goes without `apart`,
    as does a yes, and is asked about again (both reviewers' P2 on #2269).
    `apart` is sent only when true, since eyes from before it refuse a
    field they don't know.
- **A new name for a face near someone kept is asked about** (#3739). On a
  tester's lamp on 27 Oct one person was remembered under their name and,
  21 s later, under a name misheard far from it; the second capture wasn't
  recognised as them, and the lamp kept two people for one face. Now, with
  no print recognised as anyone, a capture whose **median** print is at or
  over `NEAR_PERSON` to someone kept under another name is refused with
  `{"error":"near_to","near_to":NAME}` whatever the name, and nothing is
  kept. The voice answers it as above: no known name is said, and they
  are asked to spell their name.
  - **Their own name spelled** (`apart`) is judged against theirs, as
    below: the near prints go beside theirs, still one person.
  - **Another name** goes in only with `apart`, as a new person: spelled
    in the turn in hand, as below. "I'm someone else" alone sends nothing
    (Third's 18:02 HOLD on #3792). Siblings who look alike spell it once.
  - **A yes renames nobody.** `replace` on a face not recognised is
    refused the same way, so a relative's yes never takes the kept
    person's name or memory id (the HOLDs on #3792). A plain no sends
    nothing.
  - A rename stays for a face **recognised** under another name
    (`known_as` above), and keeps only the new prints at `SAME_PERSON` to
    them, under their memory id.
  - A capture under `NEAR_PERSON` to everyone kept is someone new, as
    before.
- **A known name never takes a face that isn't theirs**, whatever is asked
  or said yes to (the reviewer's P1s on #2202 and #2211, Jarvis's on
  #2235). A capture is judged as a whole by its **median** print's
  likeness to theirs, so one near print among unrelated ones doesn't carry
  them. **A face the lamp knows under another name never takes a known
  name**, near theirs or not: always `not_like_them`. Under a name the
  lamp already keeps:
  - **At `SAME_PERSON` to theirs** (by the median): the new prints are
    kept in place of theirs, but only those themselves at `SAME_PERSON` to
    theirs, so up to two of five that are someone else's don't go in with
    them, a sibling's near print included (the reviewer's P1 after #2252,
    Reviewer-lead's P3 on #2269).
  - **Near (`NEAR_PERSON` or more):** refused as `near_to` too, since it may
    be another person's name misheard into exactly theirs, so the model asks
    for a spelling. Spelled as their name (`apart`), only the new prints that
    are near theirs are added beside theirs, keeping the newest five with at least one of their own,
    and familiarity and the who-was-here yes as they were.
  - **Under that:** always `{"error":"not_like_them"}`, `replace` and
    `apart` too. The model is told it can't keep this face under that name,
    to say neither why nor whether it knows anyone by it, and to ask for
    another name. The lamp's owner can remove an old face in the app
    (#2199).
  - Before this, any capture misheard as a known name replaced that person.
  - `apart` skips only the near-name check, never this one.
- A face confirmed from a photo keeps its path as before (`apart`). The
  journal says "did not remember a face: it is near someone known by a
  near name", or "its name is someone's whose face it isn't", naming
  nobody. It's part of `PAI_NAMES=checked`, which the product's unit
  sets, with no switch of its own.
- **A name told is a name kept** (the first builder, #705, 13:43). The
  lamp-4ace records showed no face asked to be kept on 15 October at all:
  the model had only said it would remember. With the switch,
  `remember_my_face` is to be called when someone tells their name, not
  only when they ask. And once what they said in a request gives their
  name ("my name is Jim", "my name's Jim", "call me Jim", "I am called
  Jim", "I'm Jim", "I am Jim", "this is Jim speaking", "this is Jim
  here", "Jim's my name", "Jim is my name", or "this is Jim" and "it's
  Jim" where the request speaks of "my name", "Will you remember my name?
  It's Jim."; not "Lamp, this is Jim.", "This is Jim, my colleague." nor
  "What's his name? It's Bob.", which at a desk mostly name someone else,
  whose name the eyes would file on the one face they see, nor "He said
  Jim is my name." (Ten and the reviewer on #1224); the name capitalised
  and not a word that
  is no one's, such as "OK", a day or "American"; not after "what", and
  not in a question, except one that asks the lamp to call them so or to
  remember it, "Could you call me Jim?" or "Do you remember my name is
  Jim?"; `known_faces::gives_a_name`), the worker puts one note beside
  that request (`known_faces::NAME_TOLD_NOTE`): if they have just told
  their own name, call `remember_my_face` now, as they said it or as the
  name their letters make; if not sure of it, say it back as a name and
  ask if it is right, asking for its spelling only if they say it is
  wrong, and only once (#5564); and never only say it will be remembered. It is a
  condition, so that a match that is no name ("I'm Irish.") costs
  nothing. The journal says "they gave their
  name, and the model is told to keep it".
  A save by the model checks the name and that one
  face is in view, but not that the face is the speaker's.
- **On the second route, a known face giving another name asks first**
  (`PAI_NAMES_RENAME_ASKED=on`, off unless set, #5485; on in the product
  unit since #6859, after 9 of 9 on lamp-52e6 on 9 Nov and the re-run on
  15 Nov). Without it, "Call
  me Tove." from a face known as Kess called nothing, since the ask above
  needs "remember" said too. With the switch, names checked and the eyes
  asked on the bus, a line that gives a name (`gives_a_name`) not
  the one the eyes name (`said_by_them`), while the eyes'
  newest fresh look holds exactly one face, has its first round sent with
  `tool_choice` naming `remember_my_face`
  (`known_faces::gives_another_name`, `worker::rename_asks`; both read
  when the round is asked). The eyes answer `known_as`, so the model says
  the new name back and asks; only their yes (`PAI_NAMES_RENAME_YES`, or
  the model's call with `replace`) renames. Their own name, an unknown
  face, two faces or none, no fresh look and a round after a call are
  asked as before. The ask to remember is forced first; the journal says
  once at start that it is on. A line that is no name but reads as one
  ("I'm Irish.") is asked about, and nothing changes on a no.
- The eyes take the plain `{"remember":"A"}` as before, so an older
  voice is unchanged. The other way round, a voice with the switch talking
  to older eyes gets `not_understood` for every remember (they take no
  field they don't know), so the switch needs both parts of this change.

What it doesn't do (the reviewer on #1057):
- **The note is the Live worker's only.** The second route gets the check
  and one name for one face, but no note.
- **The note goes only if the name's words reach the worker before the
  request ends,** and the service's text often trails the speech. On
  lamp-4ace, the "they gave their name" lines are to be counted against
  the names given.
- **A first name heard wrong, for a face with no name yet, is kept as
  heard:** the first time, "Hey, I'm …" heard wrong is a name they said.
  A wrong one is corrected by "No, it's …", which goes through the read-back.
- **The check needs the turn's own words in the thread when the call
  runs.** A call that comes before its transcript is refused and asked
  again, and the service's text often trails the speech. Not measured: the
  refusals of a name the person had just said, in lamp-4ace's journal.
- **After `replace`, the person's memory stays under the old name's id**
  (`remember.rs`, a hash of the name). It isn't recalled for the new name,
  and their forget doesn't reach it.

Tests: `who::tests::one_face_keeps_one_name_and_another_is_taken_only_in_its_place`,
`a_face_known_by_two_names_is_refused_with_both_and_replaced_for_both`
and the ask's two new lines (the eyes);
`known_faces::tests::a_name_counts_only_when_the_person_said_it_or_spelled_it`,
`a_name_given_is_told_from_talk_that_only_mentions_a_name`,
`the_three_names_of_16_46_are_refused_or_read_back`,
`a_name_said_before_is_kept_once_said_back_and_agreed_to`,
`a_yes_is_any_ordinary_one_and_any_no_takes_it_back`,
`a_yes_to_the_read_back_holds_nothing_but_the_yes_and_the_name` and
`with_names_checked_only_a_name_they_said_reaches_the_eyes_and_one_face_keeps_one`
(the voice, against a stand-in for the eyes on a bus root);
`provider_worker::tests::names::with_names_checked_a_name_given_is_told_to_be_kept_and_plain_talk_is_not`
(through the worker's own loop). Not
exercised: a played name in a busy room on a lamp, and how often the
service writes a name said once right.

### Face enrollment

A request to remember a face uses the ordinary live capture. The eyes
reject speaker-bound enrollment messages. A photo still needs a separate
confirmation from the person present at the lamp.

## On the bus

With `PAI_BUS=on` in its unit the eyes also publish every face the
detector finds, not only the one the body is told to look at, on
`humans/faces/tracked` ([bus.md](bus.md), "On the lamp";
`crates/eyes/src/bus_out.rs`). At start the journal says what this process
says on the bus, and which of `room/presence` and `room/activity` it
doesn't with the switch that would, as `said on the bus: humans/faces/tracked,
diagnostics; not said: room/presence (PAI_PRESENCE), room/activity
(PAI_ACTIVITY)`: a build without a part, or a switch that didn't reach the
process, shows there before any trial waits for it. For each face:

- **a passing id** (`f1`, `f2`, ...): the same from one look to the next
  for as long as its box overlaps where it was within the last 1.5 s,
  a new one after that, never given twice, and never a person's name;
  with `PAI_FACE_KNOWN_HOLD=on` and `PAI_FACE_REFOUND=on`, a new one may
  say which lost id it follows (`follows`, [above](#held-through-a-miss), #4885);
- **its box**, each edge as a fraction of the picture;
- **how sure the detector was**;
- **how far it is turned**, in radians, and **whether that counts as
  turned to the lamp** ([`facing`](../crates/eyes/src/facing.rs): within
  60 degrees in the middle of the picture, more toward its edges, where
  the lens shows a straight face turned). A face narrower than 7.5% of
  the picture, or with an eye or the nose outside it, has neither: it
  counts for nothing either way;
- **whether its eyes look at the lamp** (`looking`), for the largest face
  only, with the NPU's mesh on: `true`, `false` or absent (unknown)
  ([below](#whether-a-face-looks-at-the-lamp-gaze-10529));
- no pitch estimate.

### The camera stream: `camera/image` (always on with the bus, #9416)

Any program on the lamp can subscribe to `camera/image` without opening
the camera the eyes own. Subscribers can include a vision program, a
recorder or the developer kit's planned bridge, which streams the file
to a laptop as `camera/jpeg`. The topic is on
whenever the eyes' bus is (`PAI_BUS=on`, which every eyes unit sets): it
had a switch of its own, `PAI_EYES_CAMERA_IMAGE`, off by default, and the
owner had it taken out on 11 Dec ("It should always be on"). With the bus
off nothing is declared, written or said. Code:
`crates/eyes/src/camera_image.rs`.

- **The file.** While the camera is open, its newest frame, as the camera
  made it (MJPEG, never decoded or encoded for this), replaces
  `/run/pai-eyes-image/camera.jpg` with every frame the camera makes: written beside it
  (`camera.jpg.new`) and renamed over it, so a reader gets one whole frame
  or the one before, never part of one. Mode 0640, set whatever the umask,
  in a folder of its own (`/run/pai-eyes-image`, 0700, made by
  `pai.conf`) that only the units reading the camera see: every other
  product unit has it in `InaccessiblePaths`, and a unit that moves onto
  `camera/image` is given it by its own change (#10152): pai-seen's, the
  voice's for take a look since #10242, and pai-control's for a
  computer's camera (#10547). The NPU also has read-only access for
  [inference services](eyes-npu-services.md). It is the
  camera's own size: 1280 by 960 in the product (`--full-look`; 320 by 240
  while it falls back after a failed open at that size), 320 by 240
  without a full look. No reader opens the camera at another size: a
  computer's fast stream takes this file too, as it is, whichever size
  the computer asks for (control.md, "The camera"; #10152). Only a whole JPEG with its own Huffman tables
  (`kept::whole_jpeg`) is kept; one that isn't is
  passed over and the journal says so once, until a frame goes again. The
  file always holds the newest frame: read it when the message comes.
- **The topic.** After each new frame, `camera/image` says
  `pai_msgs::ImageRef`, declared as pai-msgs declares it (latest, every
  500 ms): `path` (the file's absolute path), `width` and `height` (from
  the frame's own header), `encoding` `jpeg`, and `stamp` (when the camera
  captured it: the driver's monotonic timestamp taken onto the wall clock,
  in seconds since 1970). Each message is good for 2 s, as the faces' are.
  Every frame the camera makes, at its one rate of 25 a second (#10152:
  for the app's live view and Mirror, and so a reader gets every frame the
  eyes read). The camera opens at 25 whoever reads it
  (`pai_eyes::CAMERA_FPS`): the eyes, Light-ASD and this topic alike, and
  every other program takes its frames from this topic, pai-control's fast
  stream among them since the eyes' frames socket went (#10152). Until
  12 Dec it ran at 10 unless Light-ASD or a reader of that socket asked
  for 25, and the topic was gated at
  66 ms, which gave it 12.5 a second at 25. Only a frame captured no later
  than the last one said is refused, so a capture stamp's jitter never
  costs a frame. Each is the camera's
  own frame at its own size (1280 by 960 in the product), not a smaller
  copy. One comes well within the declared 500 ms unless a look between
  two reads runs long (the frames are read on the look's thread). The
  publisher is kept alive while the camera is shut, so a subscriber sees
  the topic late, not its source gone.
- **The camera closed** (not permitted, failed, reopened at another size):
  the file, and anything left beside it, is removed at once, and nothing
  is said until the next frame, which goes as soon as it
  comes. A removal that fails is tried again at every turn of the eyes
  until it works. The folder is not the eyes' runtime folder, so
  `pai-eyes.service` empties it itself after every stop, a crash or a
  kill included (`ExecStopPost=`), and again before a start: no frame
  outlives the eyes. So
  the stream follows the camera's own rule ("When the camera is open"): it
  runs while the microphone may listen, and a mute ends it.
- **Only under the permission it was read under** (#9426). Each frame
  carries the permission's hold from its read (the same on both sides of
  its dequeue; a frame read across a change carries
  none and is passed over). The hold is asked again before the write,
  before the rename and before the message: a hold that has ended, or been
  given again as another, at any of them leaves nothing of that frame, nor
  of the one before it, beside the file or in place, and nothing is said.
  At every turn the eyes also remove a frame kept under a hold that has
  since ended or changed. What this can't undo: a reader that opened the
  file before its removal keeps what it read, and a hold that ends between
  the last ask and the message itself lets that one message out, naming a
  file the next turn removes.
- **A failed write.** A frame written in part, or not put in place (a full
  memory folder, a rename that fails), is removed from beside the file at
  once; the frame before it stays in place while the camera is open. If
  that removal fails too, it is tried again at every turn, and whatever
  was written under a hold, in place or beside, said or not, even before
  the stream's first frame was said, goes at the first turn after that
  hold ends or changes.
- **Its cost.** No decode and no encode: a header read, the frame's
  SHA-256 for the message (#10823), one write of the frame into memory
  (tmpfs), a mode set, a rename, and one small message, 25 times a second,
  every frame the camera makes. The looks are unchanged. The digest runs on
  the CPU's own SHA-256 instructions (ARMv8's SHA2 on the lamp's A55 and
  A76), found at run time: the workspace's `sha2` has its `asm` feature on,
  which on aarch64 turns on sha2's own code for them.
  Without it the crate's portable code hashed each frame. On the test lamp
  (lamp-9e5f, 16 Dec, `shabench`, 106,496 bytes, p50 of 500, three rounds)
  a frame's digest took 1,044 µs on an A55 against 194 µs with the
  instructions, 2.13 points of a core saved at 25 frames a second, and
  530 µs against 97 µs on an A76, 1.08 points. The digest is the same
  either way (`camera_image`'s tests hold it to SHA-256 written out). The
  eyes' start line says whether the CPU has them, the CPU's ability and not
  the build's: `camera/image said on the bus: ...; this CPU has SHA-256
  instructions: yes` (`no` on a CPU without them, such as a Raspberry Pi 4).
- **Who reads it.** pai-seen (#10393), and the voice (#10242): subscribed
  as `voice_look` only while a look waits for its frame (the eyes then keep
  their camera as it is), it takes a look's picture from the topic, never
  from the eyes ("A full look", above; [second-voice.md](second-voice.md)).
  It reads only `/run/pai-eyes-image/camera.jpg` from a message whose
  source is `eyes`; it runs as root, so the folder's 0700 and the file's
  0640 are no bar to it. pai-control (#10547, #10152) subscribes only
  while a computer's camera stream runs, and a `camera.snapshot` reads the
  one newest frame the bus keeps, with no subscription (control.md, "The
  camera"). pai-bridge's `camera/jpeg` reads `camera/image` too and sends
  each frame as the camera made it (#10152). Every product unit that runs as
  a part hides that folder (`InaccessiblePaths=-/run/pai-eyes-image`,
  #10303; as `pai` or `pai-memory`) but the eyes', which write it, and
  the NPU's, pai-seen's, the voice's, pai-control's and pai-bridge's, which read it
  (lamp-update's install test holds it); root
  helpers such as lamp-update and pai-setup don't hide it. Under the hide
  the file is never there and a look has no picture, so the voice's unit
  does not hide it (a host test holds it). The privacy cost: the whole voice
  unit, its workers included, can read every frame while the camera is
  open, as root; it subscribes only while a look waits, and only the
  look's thread reads the file.
- **The sight file, gone (#10152).** Until #10152 the eyes also wrote
  `--sight-file` (`/run/pai-eyes/sight.jpg`) at each look (every 250 ms
  with a face in view, 600 ms with nobody there), 320 across, mode 0600,
  at most 64 KiB. It came further apart than the topic's 500 ms and was
  the voice's private file, so the stream kept a file of its own rather
  than share it. Every reader takes this topic now, and the eyes write no
  sight file ("What the model sees").
- **Not shown on a lamp yet:** host tests only
  (`camera_image::tests`: a frame said on a temporary bus root with its file
  renamed into place at 0640 and decodable, the next held for 250 ms, a cut
  frame not said, the file gone at a close; with the bus off, nothing
  declared, written or said; a failed rename leaving nothing
  beside the file, at once and after the close; a failed removal tried
  again each turn; a first write whose rename and removal both fail, its
  frame gone at the first turn after the permission is taken back and
  given again (a real permission socket), and a leftover beside a frame in
  place gone at the next turn under one hold; the hold ended or changed before the write, before the
  rename or before the message, and at a turn, leaving nothing and saying
  nothing; and `kept::tests` for the same at the file's level). On a lamp, `pai-bus tap
  camera/image` should show a message at least every 500 ms, the file at its
  path should decode as a JPEG of that moment, and the eyes' ten-second line
  should show no change in their time a look.

### Gestures: `humans/gestures` and `humans/hands/tracked` (the hands on the NPU)

A person near the lamp who raises a hand to it is said on `humans/gestures`
(`pai_msgs::HumanGesture`: the kind, where the hand is and how large, how
sure, never the picture or who), for the parts that answer it (the body,
skills, attention). The eyes only say what they saw. Code:
`crates/eyes/src/hands.rs` (the models' inputs and outputs, the fingers'
rules), `gestures.rs` (the judging) and `hands_look.rs` (when, the asks, the
bus). No switch: it runs wherever the NPU runs the faces (`PAI_EYES_NPU`, on
in the product). The thumbs-up, the point and the wave come later: on the
desk video below, the thumbs-up's rules said 1.1 an hour and the point's 6.8
(the bar is 1), and the wave needs the body's points
(`humans/bodies/tracked`) faster than the looks.

- **Only while someone is near.** A look searches for hands only when it
  found a near face (`who::NEAR_ENOUGH`, a face a tenth of the picture tall
  or more), or while a computer wants a hand followed
  (`humans/hands/wanted`). With nobody near, a look does nothing of this:
  no input cut, no ask.
- **On the NPU, never the CPU.** pai-npu's `palm` (MediaPipe's palm
  detector, 192 square) and `hand` (its 21 hand landmarks, 224 square) on
  the faces socket (npu.md, "`palm` and `hand`"). The palm detector looks at
  a square 5.5 face widths across around the near face (from above the head
  to the chest), cut from the look's own decoded frame at its full size: a
  hand at the desk is three to five times larger in it than in the whole
  frame. While a computer wants a hand, the whole frame too. Landmarks are
  asked for the two surest palms at most. A failed or refused ask leaves the
  look without hands, each op behind its own breaker (three failures in a
  row, then one ask each 30 s); there is no CPU path.
- **The fingers' rules** (`hands::pose`): an open palm is the four fingers
  out (each bent under 40 degrees, its tip past 1.15 times its middle
  joint's reach from the wrist) with the hand within 45 degrees of upright.
  `hands::pose` also knows a thumbs-up and a point, which are not said yet.
- **The judging** (`gestures::Gestures`): the same hand is followed from
  look to look (within 2.5 palms). A raised hand is an open palm above the
  neck (the face's bottom plus a quarter of its height) and beside the head,
  its centre at least 0.8 face widths across from the face's middle
  (`RAISED_BESIDE`): a hand over the face, at the mouth or in the hair is
  not one. It is said when held six looks in a row (`HOLD_LOOKS`; five
  before 19 Dec), the hand moving no more than a quarter of its palm from
  look to look (`RAISED_STILL_PALMS`; half, `STILL_PALMS`, before): a
  raised hand is held still; one passing on its way, waving, or resting
  beside the face at a table and drifting, is not.
  Once, again only after the hand is seen without it three looks in a row
  (`RE_ARM_LOOKS`: a finger misread for a look says nothing twice) or is
  gone for 0.7 s; a hand missed for a look keeps what it said. A hand outside the square
  around the near face is not theirs. At four looks a second it is said
  1.25 to 1.5 s after the hand is first seen raised (1 to 1.25 s before 19
  Dec): still soon enough to read as noticing a raised hand.
- **`humans/hands/tracked`** (`pai_msgs::HandTrack`, the hand a computer's
  `look` at `hand` follows, control.md): one a look while a hand is wanted
  and one is seen, the hand with the widest palm: its palm's centre (the
  wrist and the four fingers' roots), the palm's width, whether it is open,
  how sure. Nothing while none is wanted. While one is wanted the eyes look
  four times a second, face or none (pai-control lets a hand go after a
  second unheard).
- **After the body is told.** The hands run at the end of the look, after
  the face's place is sent to the body, so a face to follow is never late
  for them; the look's next frame waits for them instead (a few
  milliseconds of CPU and up to four asks of the NPU, two palm squares and
  two hands, all within one 150 ms deadline: an ask with no time left is
  not sent and counted `out of time`, so a hung pai-npu holds a look at
  most 150 ms however many asks it has, before the breakers open and after,
  on each 30 s probe). At pai-npu's `hot` the palm and the hand get two
  runs each 2 s (npu.md), fewer than a raised hand's six looks in a
  row, each with a palm and a hand: while it is hot, no gesture can be
  said.
- **The journal**, once a minute after a look that searched: `pai-eyes:
  hands: N of M looks searched, P palms, H hands; gestures said: ...; NPU
  failures: ... (an op's refusals, failures, open breaker and `out of
  time`); CPU a searching look p50 ... ms, p95 ... ms; NPU asks p50 ...
  ms`. At the start, one line says where the hands are asked for, whether
  gestures are said on the bus, and the raised hand's hold: `... a raised
  hand after 6 looks held within 0.25 of its palm`.
- **Measured offline** (the same models in float on the Mac and
  `tools/gestures/lamp_rules.py`, this judging in Python, its numbers set on
  HaGRID's dev split and half the AMI and HMDB video; the score files are in
  the pre-release `lampos-rows-10791`, #10791's body names which file each
  number comes from): on HaGRID's test stills with a near face, a raised
  hand (an open palm or a stop) was said on 306 of 330 (92.7%; 306 of 400,
  76.5%, of all, the rest without a near face); of 346 stills of other
  gestures with a near face, none. On 5.3 hours of people at a desk or a
  table who don't gesture at it, it was never said (the bar is 1 an hour):
  133 minutes of AMI's close-ups (ES2004a, IS1009a), 56 of HMDB51's talk,
  eat, drink, chew, smile, laugh and smoke, and 130 of this lamp's own
  recordings of people at its desk (seated, working, head down, in dim
  light, covering their face, arriving, an empty seat). That was the path
  #10791 was first measured on (a face guessed from MoveNet's points, every
  palm found). **On the product's own path** (YuNet's near face, the two
  surest palms in its square: `tools/gestures/product_video.py`,
  `raised_score.py`; 19 Dec, `lamp-vision-evals/data/gestures-raised-20261219`,
  the pre-release `lampos-rows-11607`), five looks within half a palm
  said 10 false raised hands on held-out material: 1 in the desk video's
  held-out half (2.3 h, an HMDB51 clip), 6 in AMI's held-out close-ups
  (ES2002b, IS1009b, IS1008a, 5.6 h) and 3 in Charades' held-out part (2.7
  h). Six looks within a quarter palm, chosen on tuning sets only (the
  desk video's training half 1 to 0, Charades' training and dev parts 7 to
  1 in 7.8 h, AMI's training meetings 2 and 2 in 9.4 h), say 6: 0, 5 and
  1 (each a point estimate: AMI's 5, all in IS1009b, are 0.9 an hour, with
  a 95% bound of 2.1). Six looks alone say 8 (0, 5, 3), a quarter palm
  alone 9 (1, 6, 2). The held-out events were known before the choice (the
  run is not blind). **What it costs is on video of held palms, not on
  stills:** a still replays with no motion, so HaGRID's raised hands are
  the same either way (350 of 372 fresh people at 384 pixels, 349 at 960,
  455 of 485 old dev and test stills) and that check could not fail. On
  Jester's "Stop Sign" clips (a palm held up to a webcam for about 3 s,
  evaluation only) a raised hand is said on 25 of 150 test clips against
  33 (32 of all 190 against 40; six looks alone 35), and on hi/bye's 1 s
  "open" gestures of all 17 people on 54 of 95 against 68: about a fifth
  fewer short raises, for 4 fewer false raised hands in 10.6 hours. On
  those Jester clips it is said 1.25 s after the first raised look at the
  median (1.0 before) and 1.97 s at p95 (1.25)
  (`tools/gestures/raised_video_recall.py`). The CPU around the
  asks (`examples/hands_cost.rs`: the inputs cut, the outputs decoded, the
  rules) took 1.0 ms a searching look at the median (1.4 ms at p99) on the
  office Mac, about 0.4% of a core at four looks a second; nothing with
  nobody near. While the hands are on,
  each look decodes its frame at its full size (`Picture::from_jpeg_full`),
  as the gaze already does: the product's eyes have the gaze on
  (`PAI_EYES_NPU=on,mesh,print,asd,gaze`), so the hands add nothing there,
  but a lamp with the NPU on and the gaze off gives up the scaled decode's
  saving (`look_decode.rs`: the whole-frame decode was 4.6 points of a core
  with nobody in view on lamp-6baf).

### Who counts as someone at the lamp (`PAI_FACES_AT_DESK_ONLY=on`)

The eyes report every face the detector finds, however small or unsure.
With `PAI_FACES_AT_DESK_ONLY=on` in the voice's unit (on in the product),
the voice counts a face as **someone at the lamp** only when the detector
is at least 0.70 sure of it and its box is at least 0.6 of the reference
face's height in the same look (`known_faces::at_desk`,
`AT_DESK_CONFIDENCE`, `AT_DESK_HEIGHT`). The reference is the tallest face
at least 0.70 sure and at most 0.6 of the frame tall (`AT_DESK_TALLEST`), so
a giant false box (seen on lamp-06c1 while the arm moved: 0.85 to 0.97 of
the frame tall at 0.61 to 0.81) never drops the owner. A look with a face
in it never counts nobody: when no face passes, its tallest one counts. The
size is relative, so the rule holds with the person close to the lamp or
further back. A second person
beside the owner is about their size and counts; someone 1 to 2 m behind
them, a poster, a face on a screen across the room, or a false detection
does not. One helper (`known_faces::people_at_lamp`) gives the count to
everything that asks how many people are at the lamp: the owner's name by
default, the typed name's one face, the face cache's held gap, the busy
room's two faces and the join's (`bus_out::faces_in_view`), and the scope
by sight's one face, no other face and alone in view (`SpeakingFaces`). A
face not counted is still tracked and still read speaking, so a far face
seen speaking a line still makes that line not the owner's, and one that
read speaking in the last 10 s holds the owner's name by default back ("a
face not at the desk seen speaking", `known_faces::spoke_not_at_desk_lately`):
a guest far behind the owner who is the only voice is not told the owner's
name. A face under 0.70 sure is dropped whatever its size, so a guest at the
desk turned sideways (about 0.65) counts 0: one who speaks still holds the
name back, a silent one doesn't. The eyes' own list on the bus is never
changed. Off, every face counts, as before.

Why: on lamp-a0ae on 2 Nov, right after setup, the owner's name was held
back on 51 of 79 turns as "more than one face in view". Beside the owner's
face (0.09 to 0.19 of the picture wide, 0.80 to 0.92 sure) the eyes kept
reporting faces 0.02 to 0.06 wide at 0.61 to 0.78, with a new id nearly
every look, in about half of all looks. The name-by-default decision line
now tells the deciding look's faces as `[faces counted w0.15 h0.20 c0.88;
dropped w0.06 h0.08 c0.67]` with the switch on or a face dropped
(`known_faces::faces_worth_telling`; off, the line reads as before), and the scope line's looks summary adds `N
faces not at the desk`: sizes and confidence only, no id and no place in
the picture. The values come from a recording on lamp-06c1 (3 Nov, test
faces on a screen): a same-size face beside the owner read 0.93 to 0.95 of
their height and counts, one at 0.55 of the size read 0.55 to 0.56 at 0.83
to 0.85 sure and does not; a0ae's far faces were at most 0.46 of the
owner's width. A real person 1 m behind the owner is still untested: the
detector misses screen faces that small.

A list lasts two seconds, and an empty one says the camera looked and saw
nobody. With the camera closed nothing is published and the last list
runs out. This is the sign a person gives, without meaning to, that they
are speaking to the lamp. Nothing uses it yet: the part that decides
whom the lamp answers ([policy.md](policy.md)) is to. The numbers for
"turned to the lamp" are V1's, tuned on V1's lamps at twice this
picture's width, and the sign of the angle assumes the picture is not
mirrored: neither has been checked with a person in front of this lamp.

About once a second the eyes also say how they are, on `diagnostics`
under the name `eyes`, for the lamp's health ([health.md](health.md)):

| Level | Message | When |
|---|---|---|
| `ok` | | The camera is open, or closed because seeing is not permitted now. Closed is the eyes working as they should |
| `warn` | `the camera does not open` | Permitted, and the camera cannot be opened; it is tried again |
| `warn` | `the camera does not open; its USB device was reset N times` | The same, once the stuck camera's USB device has been reset (#2126) |
| `warn` | `the camera stopped giving pictures` | It was open and failed, until it is open again |
| `warn` | `the eyes set aside N people's records they couldn't read` | While anything is in `set-aside/` beside the people file (#1505), counted once a minute; a camera warning is said first |

The facts beside it are `camera` (`open`, `closed`, `not opening` or
`failed`), `set_aside`, the count of people's records set aside (0 when
none), and `camera_resets`, the camera's USB device reset since it last
opened. It is said on every turn of the loop that is due, whatever the
camera is doing, and the sign that the eyes are there is now given the
same way: before 2026-10-14 it was not given while the camera was not
permitted, so the eyes read as gone from the bus whenever they were not
looking.

### A face from a photo (`eyes/photo`, faces from a photo)

On whenever the eyes remember faces (`--recogniser`, `--people`) with the
bus (`PAI_BUS=on`). pai-cloud sends the app's
photo (`faces.add_photo`, cloud.md "A face from the app's photo") in parts
on the bus's private `eyes/photo` (`pai_msgs/EyesPhoto`,
`pai_msgs::known::PHOTO_SERVICE`; #10152), taken from `pai-cloud.service`
as `pai` alone, then asks it remembered:

- **The parts** (`pai_eyes::photo_parts`, on a thread of their own,
  `services::serve_photos`): `{"part":{"at":N,"of":TOTAL,"data":BASE64}}`,
  each at most 36 KiB of the photo (`PHOTO_PART_BYTES`, one bus datagram)
  and only where the last ended, answered `{"have":BYTES}`; at most 8 MiB
  (`PHOTO_MOST_BYTES`). One photo at a time: a part at 0 starts a new one
  and drops any other. A part out of order, too large or not base64
  (`out_of_order`, `too_large`, `bad_part`), a `{"cancel":true}`, or 10 s
  without a part (`PHOTO_HALF_SENT_FOR`) drops what was held.
- **The remember:** `{"remember":"NAME"}` hands the whole photo, in memory,
  to the camera loop, which answers it as below within 5 s
  (`PHOTO_ANSWER_WITHIN`; past it, `busy`) and frees the bytes with the
  answer. Half a photo is `incomplete`. No picture is ever written.
- **Why parts, not a file:** until #10152 pai-cloud wrote the photo into a
  folder it shared with the eyes (`--photo-dir`), and asked
  `{"remember":"NAME","photo":"FILE"}` on the who socket. The owner's
  strict rule moves every private path between programs onto the bus; a
  photo is rare and has one reader, so it travels in the calls, where
  `camera/image`'s frames, many a second for many readers, are a file in
  the eyes' own folder named on a topic. That old ask is now answered
  `photos_off`, and an older unit's `--photo-dir` is taken once and
  ignored.

**Only the prints of people who asked are kept, and a photo isn't their
asking** (the first builder on #1968, 22:12). So a face from a photo is
kept **unconfirmed**, until its person says yes at the lamp:

- **Held in memory only, then gone:** the bytes are freed with the
  remember's answer whatever it is: a refusal, a bad name, a picture with no
  face. No picture is kept, only the print.
- **Its one face:** decoded at the detector's size as a camera frame is,
  its faces found, and the largest taken. It must be at least `NEAR_ENOUGH`
  (0.10) of the picture's height, with no other face half its size or more
  (`photo::one_face`). Then it's cut out upright and printed as recognition
  does (`photo::print_of`).
- **Kept apart, unconfirmed:** in its own file beside the people's,
  `<people>.from-photos` (mode 0600, `photo::Unconfirmeds`), never in
  `people.json`. An older build never reads it, so never takes it for
  someone who asked. At most 20. It's **never named, counted, greeted or
  used for "who is this?"**: recognition, `{"known":true}`, `humans/familiar`
  and the hello read the people's file only. With such a face at the lamp the
  second voice is told only that it is not anyone the lamp knows
  (`worker::nobody_known_told`, #5750). The answer is
  `{"added":NAME,"unconfirmed":true}`. A face already someone's who asked is
  theirs: `{"remembered":NAME}` for the same name, `known_as` for another.
- **When it's at the lamp:** recognition finds nobody who asked, but an
  unconfirmed face matches. The eyes then note that face as here, and say
  only that when asked: `{"photo_here":true}` gives `{"photo_here":NAME,
  "asked":BOOL}` or `null`, so the voice can ask the person once
  (`{"photo_asked":NAME}`). `asked` is that face's own: a face let go and
  added again under the same name is a new face, not asked yet, and the voice
  asks it once more (Mobile on #1968, lamp-0c89).
- **As the lamp sees them** (#2854): each print of that face at the lamp, of
  nobody who asked, is kept beside its photo's, the newest four, **in memory
  only** (`photo::Unconfirmeds::saw`, `SEEN_PRINTS`), never in the file. A
  selfie is one view, the phone's: kept with it alone, the face was named
  only where it looked most like it, near the middle of the view (lamp-0c89,
  21 Oct, #1968). They go with the face on a no, no answer, a forget, a new
  photo under the name or its 30 days, and at a restart.
- **Their answer, taken only for the face at the lamp now** (seen within
  `KNOWN_FOR`, `photo::is_here`), so nothing elsewhere can say yes for
  someone (the reviewer on #1968, 22:28): `photo_asked` for a face not here
  is `not_here`, and `photo_yes` is `not_here` or, if it wasn't asked,
  `not_asked`.
  - Confirmation uses the name alone. A supplied face ID is refused.
    not understood either way.
  - `{"photo_yes":NAME}` makes it an ordinary person (`People::remember_one`),
    with the photo's print and those the lamp took of them (`Taken::prints`),
    five at most, as one remembered at the lamp keeps, and the remembering's
    own answers. A yes the store refuses (`full`)
    leaves it unconfirmed as it was.
  - `{"photo_no":NAME}` deletes it (`{"let_go":true}`); `{"let_go":false}`
    when there was no such face, and `storage` when the deletion couldn't be
    saved. The voice says "let go" only on `{"let_go":true}`.
  - **No answer:** once asked, a face not seen for 20 s, the meeting over,
    is let go (`photo::unanswered`, `MEETING_GAP_US`).
  - **"Forget my face"** deletes it too.
- **Never confirmed:** deleted 30 days after it was added
  (`UNCONFIRMED_FOR_S`), looked at once a second. A `.from-photos` file that
  can't be read is removed, so no print sits out of that reach.
- **A deletion not saved** (a no, a meeting's end, the 30 days, "forget my
  face") deletes nothing: the face stays in memory as on disk, and the next
  no, look or forget tries again (`photo::Unconfirmeds::let_go`, `expire`).
- **Its staging copy** `<people>.from-photos.new`: a save writes it, then
  renames it over the file. A write or rename that fails removes it, and one
  a crash left is removed at the next start (`Unconfirmeds::open`). One that
  can't be removed then is tried again on every look, about once a second,
  whether or not any face from a photo is kept (`expire`).
- **The product reset** wipes `<people>.from-photos` and
  `<people>.from-photos.new` with `people.json` (`reset-plan-product.json`).
- **The answers** are the voice's: `photos_off`, `not_a_name`, `unreadable`
  (too large, not a JPEG), `no_face`, `too_far`,
  `two_faces`, `known_as`, `full`, `not_here`, `not_asked`, `not_that_face`,
  `not_unconfirmed`, `busy`, `eyes_shut` or `storage`; `peer_closed` is
  logged only, as no one is left to answer. The
  journal says only which, never the name or the file.

**The voice's asking** (`PAI_PHOTO_FACES=on` in the voice, with the eyes on
the bus, `PAI_EYES_WHO_SOCKET` set; `crates/voice/src/photo_faces.rs`):
- A thread asks the eyes `photo_here` every 2 s, off the voice's loop, so
  the loop never waits on them (`photo_faces::Watch`).
- When an unconfirmed face is here and wasn't asked about yet, and the lamp
  is quiet (no turn under way, nothing queued, nothing said for 3 s, input
  ready, a session open), the thread tells the eyes `photo_asked`, once:
  a name the loop wants again while the eyes are still answering is not
  told twice (on lamp-0c89 it was asked twice, 16 s apart, #1968). The
  voice follows the eyes' own mark, which they save: a name the eyes say was
  not asked is a new face under it and is asked again, and a face they say
  was asked isn't asked again, even after the voice restarts. The
  voice then says, once, as its own written turn (`photo_face_ask`): "Someone
  added your face from a photo, as NAME. Shall I remember you?" It doesn't
  use the name as theirs unless they agree. In English these are the lamp's
  own words, said as they are with no chat (`photo_faces::turn`,
  `onboarding::said_as_is`), so nothing in the thread changes them: on
  lamp-52e6 (10 Nov, #5907) the model, writing the ask, once said "I didn't
  catch that. Try once more when I stop talking." and, for a photo added
  again after a no, "I already asked, and you said no", and the yes after
  that was never taken. In another language, or for a name with a `"`, the
  model still says the question in its own words.
- **Their spoken answer** calls `photo_face_yes` or `photo_face_no`. These
  run in the provider's worker, a process apart from the coordinator that
  asked, so they take the face from the eyes, the unconfirmed one
  `photo_here` names now, and tell the eyes `photo_yes` or `photo_no` for it.
  The eyes take a yes only for that face once it was asked (`not_asked`
  otherwise), so no name has to cross processes (the reviewer on #1977,
  22:50). Like the other
  face functions, these are taken only from words heard at the lamp, never
  a written or typed request. A yes for a face that has gone is
  `not_here`, and the model is told nothing changed.
- No answer is the eyes' to let go, at the meeting's end.

**From the app:** pai-cloud's `faces.add_photo` sends the app's photo in
parts on `eyes/photo` and asks it remembered, only over the lamp's own
account channel, writing nothing ([cloud.md](cloud.md), "A face from the
app's photo").

Tests (`photo.rs`, `photo_parts.rs`, `services.rs`):
- parts in order make the photo and its remember takes it all, nothing held
  after; a part out of place, too large or not base64, a remember of half a
  photo and a cancel each drop it; one photo at a time, and a half-sent one
  goes after 10 s; on the bus, a photo in parts goes whole to the camera
  loop and its answer is replied;
- the one face, or `no_face`, `two_faces` or `too_far`, on made-up faces;
- the unconfirmed store: its own file, 0600, the people's untouched; found
  only by likeness; read back; yes takes it out; no deletes it; asked and
  unseen for 20 s, let go; 30 days, deleted;
- with the pinned models (`PAI_EYES_MODELS`): a grey picture is `no_face`,
  bytes that are no JPEG `unreadable`, and with `PAI_FACE_PHOTO` a print of
  length one. That was run here with the two pinned models and NASA's
  public-domain astronaut portrait (scikit-image's sample, never committed).

The asks' parsing is in `who.rs`, the remember from a photo in `main.rs`
(`remember_photo`), and the reset's
wipe in `crates/setup/tests/it/reset.rs`. Not run on a lamp.

### How familiar a remembered person is (`--visits on`, #1670)

Off unless `pai-eyes --visits on`, which needs the recogniser (`--recogniser`, `--people`). Only
for someone who asked to be remembered. The first builder's ruling on #1670
(12:19): keep less than a day-by-day record, and the owner decides whether
it is on in the product.

- **Kept:** one number per remembered person in `people.json`
  (`familiar`), beside one time of scoring for the whole file
  (`scored_at_unix_s`). A person is counted when recognised, at most once
  in 16 hours, **in memory only**: nothing is written at a visit. The
  counts reach the file once **03:00 at the lamp** has passed (the lamp's
  zone, `/etc/localtime` through `pai-local-time`, followed as it changes;
  UTC if it can't be read, said once), at the eyes' next once-a-minute look
  whoever is at the lamp: every number is faded to that 03:00, each count
  since is added (one a counted day), and the file is written with that
  03:00 as its time of scoring. So neither the file's fields nor the time
  it was written say when anyone came, only that a night passed (the
  reviewer on #1763; the first builder's 13:38 for the hour). The first
  scoring waits for the next 03:00 too. Numbers halve every fourteen days
  (`who.rs`, `People::seen`, `People::score`). A restart before the day
  ends loses that day's counts, and one in the same day may count someone
  twice. Both fields are optional and only add, so the file keeps version
  1. "Forget my face" removes the number and any count not yet written,
  and the product reset empties the file.
- **Levels:** `new` under 2, `regular` from 2 (about once a week, kept
  up), `close` from 8 (about three days a week). These are authored, and
  get tuned from real scores after a week on the office lamps.
- **Said:** with `PAI_BUS=on`, at each recognition (every 2 s while a face
  is near) the level of the remembered person at the lamp, or `null` for
  nobody near, someone not remembered or not recognised, on
  `humans/familiar` (`pai_msgs::HumanFamiliar`, good for 5 s). No name is
  in it.
- **Told:** when someone asks to be remembered, the eyes' answer carries
  `"visits": true`, and the voice tells the model to say in one short
  sentence that the lamp will notice how often they come by, so it can
  greet them more warmly (`known_faces.rs`, `VISITS_LINE`); with
  `PAI_FACE_QUESTION_NOT_ASK`, not again on a save already kept or a
  rename (above).

Tests (a lamp at UTC+7): counted once in 16 hours with nothing written;
written only once 03:00 local has passed, once, scored as of that 03:00; `regular` on the
third day, before it is written, and `close` after two weeks of days;
halved in fourteen days and back to `new`; read back from the file; only
the number and the time of scoring are written, nothing for someone never
seen; and forgetting takes the number and an unwritten count
(`who.rs`). The level is said only with the switch, from the eyes, with no
name (`bus_out.rs`). The voice's line comes only with `visits: true`. Not
run on a lamp.

### How the person at the lamp seems (`--seems`, #1671, step 1)

Off unless `pai-eyes --seems /opt/pai/eyes/models/emotion-ferplus-8.onnx`
is given. It doesn't need the recogniser, and it never asks who anyone is. It's a
read for **measuring how often it is wrong**. Only Mood takes it, with
consent, and only as the breath's pace and the idle head's
liveliness (#1671, mood.md), and
the lamp never says how anyone looks (#1671; the first builder's 14:04).

- **The model:** FER+ (`emotion-ferplus-8.onnx`, the ONNX model zoo's,
  MIT), 35,040,571 bytes, pinned by SHA-256 in `seems.rs`, run under
  tract. No build or release carries it yet. It is placed by hand on a test lamp.
- **The read:** at most every 2 s, the nearest face at or over
  `NEAR_ENOUGH` of the picture's height, with its eyes at least 10 px
  apart (`seems::READ_EYES_PX`, `seems::near_face`, for both readers), is
  cut out upright as for
  recognition (`who::align`, 112 by 112), made grey and 64 by 64
  (`seems::grey`), and scored on eight expressions. These are reduced, as V1
  did: `positive` when happiness holds 0.6 or more of the eight, `negative`
  when sadness, anger, disgust, fear and contempt together do, else
  `unsure` (`seems::judge`, `NAMED_FROM`, authored, to be set from the
  measure).
- **Said:** with `PAI_BUS=on`, each read on `humans/seems`
  (`pai_msgs::HumanSeems`, good for 5 s): a kind and a confidence only.
  No name, print or picture is kept or said. The topic stays on the lamp
  (`pai_msgs::STAYS_ON_THE_LAMP`, #1671): the developer kit's bridge never
  lists or forwards it, and no skill reads it (pai-skills'
  `NEVER_READ`). With no face near, nothing is said, and a reader treats
  no fresh value as not known.
- **Only with the lamp's yes, for everyone it sees** (the reviewer-lead's
  P2 on #2872), kept
  as the ears keep the yes to room sounds: `seems::due` reads
  `/var/lib/pai/consent/face-expressions.json` when a read is due, and
  only a JSON object whose `face_expressions` is exactly `"yes"` counts
  (`seems::face_expressions_yes`). Missing, unreadable, over 4096 bytes or
  anything else is no: no face is read, by either reader, nothing goes on
  `humans/seems`, and the ask comes again 2 s later. Detection and
  tracking continue. Who writes the file:
  privacy-switch.md, "Face reads stay off without a yes".
- **The journal** says only how many reads there were in the last minute,
  how long one took on average and the longest, for the cost on a lamp.
  A read runs in the look loop, so it delays the look it comes with (one in
  about eight), and that is the look the body follows a face by. If a read
  on the lamp takes over about 100 ms, it moves to its own thread before
  anything turns `--seems` on (the reviewer on #1859).

Live per-face score logging has been removed. Archived logs from the
labelled sessions can still be analysed offline with `pai-seems-measure`.

**FER+ is only for that measure, on our own lamps**, never on a customer's
lamp: it was learnt from web-scraped pictures whose rights aren't cleared
(the lead, 20 Oct 08:16, on the licence table in #1671). The product's
reader is the next one.

### The product's reader: Blendshape V2 (`--seems-blendshapes`, #1671)

Off unless `pai-eyes --seems-blendshapes
/opt/pai/eyes/models/face_blendshapes.onnx` is given, with
`--mouth-model` (the mesh it reads from). Everything said, journaled and
kept is as for `--seems` above: a kind and a confidence, at most every 2 s,
for the nearest face at or over `NEAR_ENOUGH` with its eyes at least 10 px
apart; no name, picture, point or
score. Each read names its reader (`from`: `fer_plus` or `blendshapes`;
a message without it is FER+'s), so with both flags the two run side by
side on the same face for the measure (the first builder, 20 Oct 09:51),
and the journal's once-a-minute line names its reader. The measure's
logger takes the stream and splits it by `from`: `latest` holds only the
newest, whichever reader that was.

- **Off the look, on its own thread** (the reviewer-lead's P2 on #2872).
  With `--seems-blendshapes` the read runs on the `eyes-seems` thread:
  when a read is due the look offers the near face through one slot that
  holds the newest (`latest::worker`). A face not taken yet is dropped for
  a newer one, never queued, and the look never waits. The next look takes
  the read and says it, stamped with when its face was seen, so it lasts
  its 5 s from then. The journal's minute line says the longest is off the
  look.
- **One mesh a look, on the look** (#720; the regression #3158 brought,
  measured on lamp-52e6 by Fifth's #720 row on 23 Oct). The mouth's
  per-look pass runs on the look with or without `--seems-blendshapes`,
  as with `--mouth-model` alone (below), and a read due on the face it
  meshed takes the same points (`blendshapes::input`): the thread then
  runs only the blendshapes. Only a read due on another face, or on a
  look with no mouth pass, sends
  the face's crop (`mesh::crop`), and the thread runs its own mesh on it
  (85 ms under tract on lamp-52e6's big core, 290 ms on a small one), at most once in 2 s. #3158 had the thread
  mesh every look's crop for the mouth instead and the next look take it:
  on lamp-52e6, in 60 s of talking, the looks fell to 97 from 234 (the
  thread kept a second core meshing back to back while the look ran
  YuNet; nothing in the look waits on it, so the cost is the CPU's), and
  39 of them read the lips (speaking `yes` 39/97, against 234/234 with
  the mesh on the look).
- **One reader a look.** With `--seems` beside it, a look where one reader
  has read leaves the other for the next look.
- **FER+ as before:** a face it can't cut out upright is not read, and its
  clock doesn't start, so the next look tries again.

- **The model:** Google's Blendshape V2 (`face_blendshapes.onnx`, Apache
  2.0), 1,882,583 bytes, pinned by SHA-256 in `blendshapes.rs`, run under
  tract. It comes from the same MediaPipe download as the mouth's mesh
  (`models/blendshapes/SOURCE.md`, made by `models/training/mouth/make.sh`).
  Install places it at `/opt/pai/eyes/models/face_blendshapes.onnx`,
  with the mesh at `face_mesh_v2.onnx` beside it, from the models release
  (`deploy/product/models.json`, 22 Oct). The product's unit passes
  both, `--mouth-model` and `--seems-blendshapes` (#2799), and never
  `--seems`. FER+ isn't installed on any lamp.
- **A far face gets no read** (Ten on #2602, 22 Oct 02:4x). One smile frame
  of a screen face, shrunk, reads smile 0.97 with the eyes 14.2 px apart,
  0.87 at 9.9 px and 0.18 at 7.0 px (`unsure`). On lamp-75c9 a screen
  face at 0.07–0.10 of the picture, 7–9 px between the eyes, read
  `unsure` 105 times in 106. An `unsure` from a face too small to read
  would break Mood's run of reads, so under 10 px there is no read at all.
- **The read:** the mesh's 478 landmarks for that face, from the thread's
  own mesh pass on the crop (`Mesh::landmarks_of`). The 146 points MediaPipe's own graph takes
  (`blendshapes::POINTS`) are turned back by the eye line's angle to the
  frame's (`mesh::eye_line`), since the crop is turned so the eyes are
  level and the model minds a turn but not where the face sits or how
  large it is. The model scores 52 movements of the face.
- **Movements, not feelings:** the reduction is ours (`blendshapes::judge`,
  `NAMED_FROM` 0.5, authored, to be set from the measure). `positive` when
  the two smiles' mean is at or over the line and over the other;
  `negative` when the frowns' or the wrinkled nose's is; else `unsure`.
  The brows drawn down aren't counted: on MediaPipe's own smiling test
  portrait they score 0.84, beside the smiles' 0.95.
- **Checked against MediaPipe** (on a laptop, not the lamp): the converted
  model gives TFLite's 52 scores to 1.4e-6 (`blendshapes_parity.py`).
  MediaPipe's own points through this pick give its own scores. On its two
  test portraits, this mesh's crop and the turn back give MediaPipe's scores
  to within 0.07 on the upright one (the smiles 0.95 and 0.93 against its
  0.96 and 0.93) and 0.35 on the one turned a quarter, where MediaPipe's
  own scores differ from its upright ones by as much. Without the turn
  back, the turned one is 0.57 off.
- **The cost:** the model takes about a sixth of a mesh pass (0.8 ms
  against 5.1 on an x86 laptop's one thread). On lamp-52e6 a mesh pass was
  85 ms under tract and 33 ms under ONNX Runtime (#720). So a read is about
  one mesh pass every 2 s, on its own thread. **Not measured on a lamp
  yet.**

Tests: a smile `positive`, a frown or a sneer `negative`, one side only or
under the line `unsure`, exactly on the line named, a smile beside a
stronger frown `negative`, MediaPipe's portrait's smile with the brows
drawn down `positive`; scores that aren't 52 numbers give nothing; the 146
points picked in order and turned by the eye line; a file that isn't the
pinned model refused; with the model present, 52 scores from 0 to 1 that
match ONNX Runtime's (`PAI_BLENDSHAPES_GRID`, `blendshapes.rs`). The flag
is off unless given, needs `--mouth-model`,
and is a short absolute path, given once (`main.rs`); `--seems` beside
it runs both. A read says its reader, a message without `from` reads as
FER+'s, and a read is a kind, a confidence and its reader only
(`msgs/seems.rs`, `bus_out.rs`). No yes, no read; a yes, a read; before
its time the file isn't asked; the yes file is read as the ears' room sounds
yes is (`a_face_is_read_only_with_the_persons_kept_yes`, `seems.rs`). A
reader that takes 300 ms doesn't slow the offers, which stay under 50 ms,
and of the crops offered while it reads only the newest is read
(`a_busy_worker_never_holds_up_the_offer_and_reads_only_the_newest`,
`latest.rs`).

### The mood: the expression model beside Blendshape V2 (`,expression`, #1671, on in the product)

With `,expression` in `PAI_EYES_NPU` beside `--seems-blendshapes`, each
seems read (at most every 2 s, the near face, only with the face-expressions
yes, as above) also asks pai-npu's `expression` op (npu.md) on the
`eyes-seems` thread, behind its own breaker (`npu::Breaker`, "expression")
and within `npu::EXPRESSION_WAIT` (900 ms, off the look: one Light-ASD
encoder run, 354 ms at p50 and 397 ms at most, and once the activity read is
on (#10814) one of its runs, B16's 435 ms at p50 and 447 ms at p95 on
lamp-9e5f, may be ahead of it)
(`crate::expression`):

- **The face:** the detector's box around the near face, square on its
  longer side (as the model was trained on faces), from the full look when
  the print uses it and the square is at most 448 px there
  (`expression::cut_full`, else `cut` from the 320x240 picture), enlarged to
  224 (bilinear, `Cut::bytes`) and sent as red, green and blue bytes, black
  outside the picture. Picked on the tuning people (`tune/pick.py`, below):
  the box's lowest of happy, sad and stressed 0.554 there against the print's
  alignment's 0.500 (`pick-on-tune.txt`). Held out, under the friend's
  judgement below (`after-friend-aligned-heldout.txt` against
  `after-friend-heldout.txt`), it read sad 5 to 10 points better (RAF-DB
  240/394, 61%, to 262/394, 66%; AffectNet 73/203, 36%, to 84/203, 41%;
  CREMA-D 18/124 to 30/124), and two rows worse: RAF-DB's surprise read calm
  167/300 to 149/300 (56% to 50%), and the desk with two people read calm
  295/336 to 279/336 (88% to 83%: it names more happy there). Every other
  row moved 3 points or less (the drowsy drivers' row of the aligned file was
  judged without the model's answers, so its tired, 609 to 592 of 1,721, is
  not like for like).
- **One read's kind (`expression::read`):** a yawn in the movements first,
  `tired` (Blendshape V2's `jawOpen` at 0.5 or more with `eyeBlinkLeft` and
  `eyeBlinkRight`'s mean at 0.3 or more; talking opens the jaw with the
  eyes open). Else the model's eight shares are grouped as happy
  (happiness), sad (sadness), stressed (anger, disgust and fear) and calm
  (neutral, surprise and contempt: a smirk is not stress;
  `friend::groups`), and the largest is named at 0.6 or more
  (`expression::NAMED_FROM`); calm, or under it, is `none`. The read says
  `from: expression`.
- **The mood said:** `humans/seems`' `mood` is the sitting's, judged over
  its last seconds of reads (`crate::friend`, "Over seconds: the friend at
  the desk" below), `none` until three reads.
- **`kind` stays one read's:** happy is `positive`, sad and stressed
  `negative`, tired, focused and none `unsure`, so pai-mood reads on
  unchanged: two positives in a row
  are a smile, three negatives someone low (mood.md). Those runs are the
  hold before the lamp acts on a mood; nothing else reads `humans/seems`
  (it stays on the lamp, `pai_msgs::STAYS_ON_THE_LAMP`, and no skill reads
  it).
- **Without `,expression`:** the read is Blendshape V2's exactly as before:
  no `mood`, no yawn, no face cut for the model.
- **No answer** (the model not yet in the Store, the op refused, busy or its
  breaker open): the read's `kind` is Blendshape V2's (`positive` for a
  smile), and its `mood` the friend's (below): `none` while there are no
  answers, `tired` by a yawn or heavy eyes. A smile is not said `happy`
  without the model. Nothing of the mood falls back to the CPU.
- **Its breaker** opens after 3 failures in a row and says "Blendshape V2's
  read alone": for `npu::EXPRESSION_COOL_OFF` (5 minutes) when pai-npu has
  no model (`unavailable`; the model comes once, when the Store has it), for
  the usual 30 s for any other failure (a late answer); a try after it that
  fails with the same word (`unavailable` while the Store has no model) is
  not said again, so a lamp waiting for the model says so once
  (`Breaker::standing_in`). A new word is said, and so is the close.
- **The look's part:** when a read is due (at most every 2 s), the look
  copies the near face's square in its source's own pixels (`expression::cut`
  or `cut_full`: at most 448 by 448, a copy, no resize) and hands it over
  with the read's mesh points or crop, the face (its box and marks) and its
  passing id; the enlarge to 224, the ask, its wait and the friend's
  judgement are the `eyes-seems` thread's, never the look's. Timed on the
  office Mac under load (`examples/friend_cost.rs`, 2,000 runs each, made-up
  numbers; this Mac's figures, not a lamp's): the look's copy of a 250 to
  448-pixel face from the full frame 55 to 88 µs at the median (0.2 to
  0.9 ms at p99); the seems thread's enlarge to 224 1.0 to 1.3 ms at the
  median; the friend's judgement of a read against a full sitting of 300
  reads 11 µs at the median (14 µs at p99). Not yet timed on a lamp.
- **What is kept:** no face, picture or score outlives the read; the
  friend keeps a few numbers of each read for its sitting, in memory only,
  dropped by the next read once the sitting has ended, and at once when the
  eyes find no yes to face reads or the camera closes (below). The journal says only how many reads there were, how many the
  model said ("Blendshape V2 and the expression model (N the model's)"),
  and how long they took.

**Offline, #10790's read** (the print's aligned face, contempt counted as
stressed; this read now cuts the detector's box and counts contempt as calm,
above, and the friend's table below gives its counts), on the face exactly
as the eyes cut it then at desk size (its eyes
about 24 px apart in the 320x240 picture; the score files are in the
pre-release `lampos-rows-10790`, whose pull request's body names which file
each number comes from), against Blendshape V2's judge alone. The counts are
of the faces the eyes found at that size: 1,091 of RAF-DB's 1,185 happy
faces, 395 of 478 sad and 327 of 396 stressed (the NPU check below counts
all 3,068):

| read | happy | sad | stressed | none | named reads wrong |
|---|---|---|---|---|---|
| today's, RAF-DB test | 746/1091 68% | 0/395 0% | 0/327 0% | 841/882 95% | 23% |
| today's, AffectNet val | 252/357 71% | 0/203 0% | 0/809 0% | 595/616 97% | 35% |
| expression at 0.6, RAF-DB test | 737/1091 68% | 210/395 53% | 260/327 80% | 672/882 76% | 24% |
| expression at 0.6, AffectNet val | 258/357 72% | 60/203 30% | 543/809 67% | 519/616 84% | 15% |

The yawn: 131 of 277 yawning faces tired; 0 of 582 RAF-DB and 0 of 351
AffectNet neutral faces; 2 of 1,057 reads over 92 minutes of recorded desk
sessions. The int16 model on ACUITY's simulator gave the float model's top
class on 3,060 of 3,068 faces. Its time on a lamp is not given here: the
timing run on lamp-6baf of 15 Dec kept no output, and the kit's lamp check
measures it. Not yet run live on a lamp.

Tests (`expression.rs`): the largest group named at its line and calm none,
contempt with it; the three unhappy ones together stressed; a yawn tired
whatever the model says, talking or narrowed eyes alone no yawn; without
the NPU's answer the read is Blendshape V2's kind with its smile; the box
cut square, black outside the picture, carried back to the full frame (a
square over 448 px there not cut from it) and enlarged to 224 interleaved
bytes; the shares. `npu/tests.rs`:
`,expression` in the switch, its answer's eight scores, its breaker's words
and its kept refusal said once.

### Over seconds: the friend at the desk (`friend`, #1671, with `,expression`)

With `,expression`, `humans/seems`' `mood` is no longer one read's. It is the mood the sitting's last seconds of
reads name together, judged against the face this person has had calm in this sitting (`crate::friend`, on the
`eyes-seems` thread). Each read still says its own `kind` and `confidence`, so pai-mood's quick reactions (two smiling
reads in a row) are as before.

- **What a read leaves (`friend::Glance`):**
  - the model's four groups (happy; sad; stressed: anger, disgust and fear; calm: neutral, surprise and contempt);
  - Blendshape V2's eyes closing, jaw and the eyes' own look (`eyeLook*`);
  - the head's turn, the face's middle and height in the picture's pixels, and its passing id.
- **The sitting (`friend::Shared`):**
  - it keeps those numbers for its last 300 reads (10 minutes at one every 2 s), in memory only;
  - it ends when no read came for 15 s (`GAP_US`), the read's passing id is not the last one's, or the face moved
    more than its own height from the last one (`SAME_PLACE`: the pixels moved over the face's height, so leaning in,
    the face taller where it was, is the same sitting). The next read drops everything seen: reads come only with
    the face-expressions yes and a near face, so an ended sitting's numbers stay in memory until then;
  - the look drops everything seen at once when it finds no yes to face reads (`seems::Due::NoYes`), or the camera
    closes (each of its closes);
  - nothing is written, and nothing leaves the eyes but the mood said.
- **The judgement (`Friend::see`), in this order:**
  - **Tired, by a yawn:** `jawOpen` at 0.5 or more with the eyes 0.3 closed on 2 reads within 6 s, tired for 10 s.
    One such read is a word said with narrowed eyes, not a yawn.
  - **Nothing** until the last 10 s hold 3 reads (the lamp says `none`).
  - **Happy, sad or stressed:**
    - the mean of the last 10 s of reads;
    - against the sitting's calm face: each group's 25th percentile over its reads before the window, once there are
      10 (until then `CALM`, a calm face of nobody in particular);
    - the group that rose most is named when its mean is 0.5 (`STRONG`), or 0.2 (`LOW`) once it rose 0.15 (happy),
      0.4 (sad) or 0.3 (stressed) over the calm face (`RISE`);
    - happy is the model's share alone: half the share and half Blendshape V2's smile read no better on the tuning
      people.
  - **Tired, by heavy eyes:** the eyes 0.5 or more closed on 30% of the last 60 s of reads (at least 10), smiling
    reads left out. Reads looking down are kept: Blendshape V2's `eyeLookDown` rises with drooping lids (the
    drowsy drivers' heavy-eyed reads look down 0.79 at the median, the desk's 0.47 to 0.65), and leaving out those
    over 0.3 took tired from 609 of the held-out drivers' 1,721 reads to none (that run judges their reads without
    the model's answers; the whole read with them says 592, the table below). The sitting's ends alone took the
    desk sessions' tired from 14 of 383 reads to none (`tired-lookdown.txt`).
  - **Focused:** over the last 30 s (at least 12 reads):
    - the head's turn steady (sd 8° or less);
    - the face's place steady (the sd of its middle in pixels, 0.3 of its mean height or less);
    - the eyes' look steady (0.2);
    - the jaw never over 0.2;
    - the eyes no more than 0.4 closed;
    - the face calm (0.3).
  - **Otherwise** `none`.
- **Without the model's answer:** a read keeps its eyes and jaw. A window with fewer than 3 answered reads names no
  face mood; yawns and heavy eyes are judged as usual; focus needs the model's answers (its calm), so there is
  none without them.

**How the settings were chosen** (lamp-vision-evals `data/mood-five-20261216`, its score files in the pre-release
`lampos-rows-11183`, whose pull request's body names which file each number comes from; `tools/mood/five_moods.py`'s
`Judge` is the reference, and `tests/fixtures/friend/` holds a sitting it judged):
- the face's cut, happy's smile and the rises: on RAF-DB train and CREMA-D actors 1001-1024 only (`tune/pick.py`,
  its objective fixed first: the largest lowest of happy, sad and stressed with named reads at most 15% wrong and
  calm at least 85% right);
- focused: on DAiSEE train; tired: on drivers a-m;
- **UTA-RLDD has no real time here:** its frames carry only their numbers, which were spread over ten minutes a
  video, so tired's minute, the yawn's seconds and the 15 s gap were not checked in real seconds on it.

**Offline, held out by person.** Every read is counted: one the friend names nothing for yet is `none`, as the lamp
says it. #10790's read of each look against the friend (`before-10790-heldout.txt`, `after-friend-heldout.txt`, and
`settled-heldout.txt` for the rows 10 s or more in):

| mood | set | each look | the friend |
|---|---|---|---|
| happy | CREMA-D 1025-1048 (the clips the crowd read from the face alone) | 118/279 (42%) | 203/279 (73%) |
| happy | the same, 10 s or more into the mood | 76/162 (47%) | 142/162 (88%) |
| happy | RAF-DB test stills | 736/1091 (67%) | 926/1091 (85%) |
| stressed | CREMA-D 1025-1048 | 423/616 (69%) | 518/616 (84%) |
| stressed | the same, 10 s or more in | 352/498 (71%) | 459/498 (92%) |
| sad | CREMA-D 1025-1048 | 28/124 (23%) | 30/124 (24%) |
| sad | RAF-DB test stills | 209/394 (53%) | 262/394 (66%) |
| tired | drowsy drivers n-z (UTA-RLDD, no real time) | 3/1721 (0%) | 592/1721 (34%) |
| focused | DAiSEE test, very high engagement | 0/1500 | 651/1500 (43%) |
| calm right | CREMA-D 1025-1048 | 219/257 (85%) | 226/257 (88%) |
| not tired right | alert drivers n-z | 1476/1476 | 1451/1476 (98%) |
| not focused right | DAiSEE test, low engagement | 437/437 | 374/437 (86%) |
| none or focused right | the desk sessions | | 810/960 (84%) |

Tests (`friend.rs`):
- nothing named before 3 reads, a calm steady sitting focused and talking not;
- a smile held for seconds happy, one happy read not, and contempt never stressed;
- a mood risen from the sitting's own calm face named where nobody's calm face would not;
- a yawn two reads and tired for 10 s;
- heavy eyes tired but a laugh happy;
- a gap, a face elsewhere or another passing id a new sitting, leaning in and a few pixels of jitter not, the
  shared sitting cleared, and 300 reads at most;
- no glance for odd movements;
- every read of the reference's made-up sitting named alike, through a 20 s gap and a face 140 px away.

### The activity read: what the person at the desk is doing (`,activity`, #10529, on in the product)

With `,activity` in `PAI_EYES_NPU` and `PAI_BUS=on`, the eyes say on
`humans/doing_now` (`pai_msgs::HumanDoingNow`) what the person at the desk
is doing: `doing`, one of `working`, `reading`, `eating`, `drinking`,
`on_a_call`, `resting` or `none`, and a `confidence` from 0 to 1, with no
name, face or picture (`crate::doing_now`). Apart from `room/activity`
(below), read from the face's box alone, and from pai-seen's
`humans/doing`, labelled off the lamp. The topic stays on the lamp
(`pai_msgs::STAYS_ON_THE_LAMP`), no skill reads it (`NEVER_READ`), and
nothing on the lamp reads it yet.

- **Which pictures:** while at least one face is in the look and the
  owner's seen-activity yes holds (`/var/lib/pai/consent/seen-activity.json`,
  read by `pai_msgs::consent::allowed` with `noticing_by_default()`, as the
  seems read reads its yes; `doing_now::due`), the look offers its picture
  at most every 5.25 s (`doing_now::READ_EVERY`: pai-npu's 5 s budget at
  `ok` and a quarter second more, so the looks' jitter never makes it
  `rate`) to the `eyes-activity` thread (`latest::worker`, newest only).
  No look waits for it: the look's part is a copy of its picture's planes
  and its tallest face's box (`doing_now::tallest`, four numbers).
- **The picture (`doing_now::picture_bytes`, on the activity thread):** cut
  from the look's own, 320 by 240 in the product (the 320 by 256 planes'
  top 320 by 240, shrunk by nearest pixel from the camera's 1280 by 960,
  `picture.rs`): the square 7 face heights wide (`doing_now::AROUND`)
  around the look's tallest face, the face's centre 30% down it, whole
  pixels, kept inside the picture (`doing_now::around`), scaled to 256 as
  Pillow's bilinear resize does it (`doing_now::resize`, byte for byte),
  sent as red, green and blue bytes. With no face, or a face near enough
  (34.3 px tall or more) that the square would be the picture's whole
  height, the picture's short side scaled to 256 and the middle square
  kept, exactly as before: a person near the lamp is read as before, one
  farther off is framed as a near one. On #10814's lamp check the middle
  square of the whole room held the played clips small, and the read said
  `resting` for most of them (below). The head was trained on the middle
  square (lamp-vision-evals `tools/activity/encoder_embed.py`, `square`)
  and reads the cut square as well (`tools/activity/face_crop.py` cuts as
  the eyes do; heads trained on the cut square read no better, below).
- **The ask:** pai-npu's `activity` op (npu.md), Meta's Perception
  Encoder Core B16 image tower at 256 (Apache-2.0 weights), within `npu::ACTIVITY_WAIT` (900 ms: off the look, and time to
  wait behind a Light-ASD visual run, about 0.35 to 0.4 s, and the
  expression read), behind its own
  breaker (`npu::Breaker`, "activity"). The answer is the picture's 768
  numbers.
- **The read (`doing_now::Window`):** each embedding made of length one; the
  last 4 kept (`KEPT`: 20 s at one each 5 s), their mean made of length one
  again; the linear head (`doing_now/head.rs`, made by lamp-vision-evals
  `tools/activity/head_rs.py` from `train_head2.py`'s JSON, its SHA-256 in
  the file's header and `head::SOURCE` in the journal's start line), then
  a softmax over the seven; the largest share
  named at 0.35 or more (`NAMED_FROM`, set from the measure below), else
  `none` with the largest share. An embedding older than `SPAN` (26.25 s:
  4 reads and one more) leaves the mean, so while asks fail the mean never
  reaches back minutes; the first read after a forgetting is one frame's.
- **The call cue (`doing_now::CallCue`):** "speaking, and not to the lamp,
  is on a call". Over the last 20 s of looks: one face in view in at least
  half of them, that face read speaking (`humans/faces/tracked`'s `yes`,
  whoever's guess) in at least 10 of its seconds (a second reads speaking
  when half its looks do), and the voice saying nothing in them
  (`voice/state` `speaking`, read fresh each look as for the answer's turn;
  the rule scored offline, below, read the voice's answers from
  `voice/turn` and `voice/decision` instead, which the eyes don't read:
  the voice speaks when it answers, so this stands in for it).
  While it holds, the read is `on_a_call` whatever the head says, its
  confidence the share of the 20 s read speaking. It uses only the eyes'
  own speaking read and the `voice/state` they already read
  (`PAI_EYES_SPEAKING=on`); without them it never holds.
- **No answer, no read:** there is no CPU model. With the model not yet in
  the Store, the op refused, late or its breaker open, nothing is said; the
  breaker opens after 3 failures and says "no activity read", for
  `npu::ACTIVITY_COOL_OFF` (5 minutes) while pai-npu has no model
  (`unavailable`), 30 s for any other failure, a kept refusal said once;
  `rate` and `busy` never count.
- **Said:** each read on `humans/doing_now`, as of when its face was seen,
  every 5 s while a face is in view, good for 15 s.
- **Nothing is kept:** no picture outlives its read and no embedding is
  written anywhere. The 4 embeddings are in memory only, dropped after no
  face for 30 s (`FORGET_AFTER`), when the camera closes (as Light-ASD's
  crops; the call cue's 20 s of looks go then too), or at the next due look
  once the yes is gone (within 5.25 s), a read asked before that dropped
  when it comes back. The yes is read again before each read is said
  (`doing_now::said_with_yes`), so a read in flight when the yes went (up
  to `ACTIVITY_WAIT`, 900 ms) is never said. While the op's breaker
  is open the look copies no picture for it. The journal says once a
  minute how many reads there were, how many pai-npu answered and how long
  one took, never what one named, and once each time the yes comes or goes.

**Offline:** each item read as the lamp reads it, the mean of 4 frames'
embeddings (a still's one frame), each frame cut as the eyes cut it
(lamp-vision-evals `tools/activity/face_crop.py`, `embed_face.py`), named
at 0.35. Three measures:

- **Items no head trained on:** the test fold of lamp-vision-evals
  `data/activity-npu-20261216/wide` (`tools/activity/train_face.py`): 199
  Charades segments from videos new to the measure, 308 Stanford 40 stills
  (people reading, at a computer, writing, on the phone, drinking), 55
  HMDB51 eating clips and 150 HAR stills (eating, sleeping), in float:

  | class | this head (B16), cut | B16, the middle square, int16 | S16's head (until B16), int16 | the first head |
  |---|---|---|---|---|
  | working | 163/186 | 164/186 | 142/186 | 142/186 |
  | reading | 105/114 | 106/114 | 82/114 | 69/114 |
  | eating | 148/169 | 147/169 | 138/169 | 121/169 |
  | on_a_call | 104/114 | 102/114 | 82/114 | 76/114 |
  | resting | 124/129 | 123/129 | 120/129 | 98/129 |
  | the five | **644/712 (90.4%)** | 642/712 (90.2%) | 564/712 (79.2%) | 506/712 (71.1%) |
  | named reads wrong | 66/792 (8%) | 67/791 (8%) | 146/784 (19%) | 253/773 (33%) |

  The cut column is float; B16's int16 reads equal float's on 785 of 795
  items (the middle square, float 641). By source, cut: Charades' home
  videos (a small person in a dim room, often turned away) 159/199,
  Stanford 40 287/308, HMDB51 53/55, HAR 145/150. At 0.5, 640 and 58 named
  wrong; with no line, 644 and 67. Near the desk (the 401 items whose face
  is 40 px tall or more): 371/401 both ways, every frame the middle square
  as before.
- **The lamp kit's 30 clips as lamp-9e5f sees them** (lamp-vision-evals
  `tools/activity/kit_replay.py`: each clip's 32 frames on a 16:9 display
  0.8 of the camera's width, as the kit's page shows them, the look made
  as the eyes make it, read only with a face in it; 0.8 is the scale at
  which faces show in 26 of the 30 clips, as in the lamp's 27 in #10814's
  run): 21/30 clips right, 303/400 reads (the middle square: 18/30,
  275/400; S16's head 19/30 cut and 13/30 the middle square, and on
  lamp-9e5f it read the middle square 11/30). At 0.65 of the width, 16/30
  against 14/30; the clips' own frames, not on a display, 23/30 against
  22/30.
- **Leave one subject out on MSR DailyActivity3D's near framing** (the
  upper body framed as near as the lamp sees it, faces too near for the cut
  in all but 52 of 2,560 frames; 10 subjects, each read by a head that
  never saw them; one room and camera, so optimistic for a new home):
  working 80%, reading 95%, eating 100%, drinking 98%, on_a_call 98%,
  resting 79%, none 86%; the six 88% with 17% of named reads wrong. S16's
  head read the six 80% with 21% wrong; the first head 81% with 13%: it was
  trained on MSR and 270 Charades segments only, and read the new items
  above 8 points worse than S16's.

**The encoder:** Perception Encoder Core B16 at 256 since #10529's 90% step
(npu.md): on the same items, with heads made the same way, S16 at 256 read
562/712, B16 at 224 629, B16 at 256 640 and L14 at 336 662 (float, no
prompts; lamp-vision-evals `tools/activity/embed_gpu.py`, `probe_npy.py`);
L14's 316 M parameters are too large for the NPU. Fine-tuning S16's last 4
blocks on the same data gained about 2 points on the dev fold, so the
larger tower, not training, was the step.

**The head** (`doing_now/head.rs`, from lamp-vision-evals
`tools/activity/probe_npy.py`'s JSON, as `train_head2.py` made S16's): a logistic regression (C=32,
balanced) on 3,764 clips and stills (MSR's near framing, each clip weighing
8, its eight other activities `none`; 1,106 Charades segments; 845 Stanford
40 and 1,440 HAR stills, 540 of nine other activities `none`; 53 HMDB51
clips), none of the test items above nor the lamp kit's 30 videos, each
frame's middle square. The class
prompts (B16's own text tower, `prompts-v2.json` there) are folded in at
half weight (S16's at a quarter): their zero-shot logits are linear in the
embedding once the image side's projection length is taken as its mean, so
the lamp still runs one `W x + b`, 7 x 768. Chosen on the wide set's dev
fold (696 items, then trained on too): for B16 the prompts took the five
from 87.6% to 89.5% there (89.2% at a quarter); for S16 other prompt
wordings moved it by under 2 points, and MSR's weight of 8 kept its
leave-one-out six at 80%. The cut square's width was chosen with S16 heads
trained on each width (lamp-vision-evals `tools/activity/train_face.py`): at
3.5, 5 and 7 face heights the dev fold read 75.6%, 78.3% and 77.7% (the
middle square 77.0%), and 7 kept MSR's resting where 5 lost it (142
against 120 of 200). A B16 head trained on every frame cut read 632/712:
this one stays. A vote over the last 2 or 3
reads was measured and left out: 776 against 770 of 1,180 reads right
(Charades and HMDB51 clips of 8 frames), for one read's delay (5.25 s) at
every change.

The size was chosen with the first head as the smallest that reads 80% or
more of MSR's six with 15% or less named wrong: at 224, 74% and 18%; at
256, 81% and 13%; at 384, 82% and 11% (at 384 the model's run costs over
twice 256's). Other models were measured the same way and read less:
smaller ones with permissive weights (TinyCLIP ViT-8M, MIT; Perception
Encoder Core T16, MobileNetV4 and other ImageNet backbones, Apache-2.0) read
51 to 64% of the six.
The call cue, scored on 11 runs of AMI close-ups played to lamp-6baf (the
lamp's own speaking reads and voice): talk caught in 95 of 121 stretches
(79%; 109, 90%, with the voice's answers to the played talk ignored, as
nobody spoke to the lamp); a call wrongly said in 2 of 99 quiet stretches
and 3 of 77 with others talking (lamp-vision-evals
`data/mood-activity-20261215/activity/call-cue-results.txt`; that rule
read the voice's answers, where the lamp's reads `voice/state`, above).
On lamp-9e5f (16 Dec; lamp-vision-evals `data/activity-npu-20261216/kit`,
`timing`) the model's run takes 435 ms at p50 and 447 ms at p95 (npu.md,
"`activity`"): 8.3% of the NPU at one run each 5.25 s, 4.4% at one each
10 s. A run that long spans nearly two of the 250 ms between looks. In
the lamp checks of 18 Dec (`data/activity-b16-20261216/kit`), looks that
came while it ran were answered `busy` and made on the CPU: 7 of the
1,310 looks with the played clips (99.47% on the NPU; none of 1,249
without the read), and 56 of 823 with a person at the desk, where the
eyes follow the face at four looks a second (93.2%, about one look a
read).

So a due look is now held for the read's run (`npu::look_hold`; the
read's thread marks its ask in flight, `npu::ask_activity_marked`):
- only while the looks go to the NPU (`on`, not `shadow`, whose looks are
  the CPU's, and the faces breaker closed);
- only while Light-ASD's read is not asking, since the run is then queued
  behind its read or ahead of it and the NPU stays busy past any hold;
- only while the run is expected to end within the wait left: the ask in
  flight under `npu::ACTIVITY_RUN_EXPECTED` (470 ms: B16's p95 run and the
  transfer), and what is left of that no more than what is left of
  `npu::ACTIVITY_LOOK_WAIT` (400 ms) past due. So a look is not held for an
  ask queued behind other work or the first ask's load, nor for one begun
  under about 70 ms before the look's due, which would outlast the wait;
  either way it is held only for a run expected to end within it (a run
  slower than its p95 can still outlast it).
- `Npu::looks_on_npu` says whether the looks go to the NPU; a look held
  when the camera closes is forgotten with it.

Modelled at lamp-9e5f's pace (lamp-vision-evals `tools/activity/npu_share.py`,
its table `data/activity-b16-20261216/npu-share/npu-share.txt`; the ask's
start set to give the desk run's 1.08 busy looks a read), one look a read
begins about 230 ms late and none falls to the CPU for the run: about 230
looks a minute instead of 240 while a face is followed. The read keeps its
pace, so no read is older. Reading every 10 s instead would leave 97.3% on
the NPU, and the four pictures a read is the mean of would span 30.0 s
instead of 15.8 s at the read (three reads apart), and be 20.0 s old on
average instead of 10.5 s over the time to the next read.
The look that offers the picture still has its gaze and its print asked
just after it, while the run begins, and those can still be answered `busy`
(the gaze falls back to the mesh alone, the print to the CPU's).
The activity minute line says how many looks were held for the run and
the longest the hold kept one past due (to the loop's turn). The lamp check measures both, the looks on the NPU,
and the gaps between the looks a person at the desk is followed by, a hitch
every 5.25 s being what someone in the room would see; none of that is yet
measured on a lamp.

On the same lamp S16 named 11 of the 30 played clips right with the middle
square, and 15 (17 Dec) and 13 (18 Dec) with the cut square: CHECK against
S16's bar of 17. B16 with the cut square named **15 of 30 (18 Dec, 13:31):
FAIL** against its bar (PASS 19 or more, its replay's 21 less the 2 S16's
middle square lost on the lamp against its replay; 16 or fewer, no better
than B16's middle square, fails). The cut is unproven with a person at the
desk: in the live runs of 18 Dec the faces were 38 to 48 px high, above
the 34.2 px under which a square is cut, so those reads were the middle
square's; the one live run with faces in the cut's range (13.6 to 15.4 px,
the head aimed past the person) read 22 of 144 right.

Tests (`npu::tests`): the look's gate (`look_hold`) holds a due look for
the activity run only while its ask is in flight within its expected run,
the looks go to the NPU and Light-ASD is not asking, up to
`ACTIVITY_LOOK_WAIT` and only for a run expected to end within the wait,
and Light-ASD's own hold is as before; the looks on the NPU only with `on`
and the faces breaker closed; the looks held counted once each with the
hold's own delay, and forgotten when the camera closes; through a slow
stand-in for pai-npu, the read's ask in flight (and a look held) while
pai-npu runs it, and not once it is answered or has failed; through a
silent one, in flight until its wait and not after. Tests (`doing_now.rs`): the square around the face cut (whole pixels,
halves up, kept inside the picture) and scaled byte for byte as Pillow 13
does it, the tallest face chosen, and the middle square with none or a
near one; the
picture scaled to 341 by 256 and its middle kept
byte for byte as Pillow 13 does it, a constant colour constant and the
planes read red first; the embeddings made of length one and the last 4
averaged, one older than the span left out; the head's seven shares as
`W x + b` and a softmax, and the 0.35 line; the head naming the JSON it
was made from; a read come back after the yes went dropped with the window;
the call cue forgetting its looks; the window forgotten after 30 s
with no face, a late read dropped;
the seen-activity yes as every reader reads it, and no picture offered
without it (`due_by`: a kept no, another key's yes, or no file with the
default off); the square's edge at 34.3 px (240 wide: the middle square); the call cue's 10 of 20 s,
the voice speaking and two faces. `npu/tests.rs`: `,activity` in the switch,
its answer's 768 numbers, its breaker's words. `bus_out.rs`: said only when
switched on, a kind and a confidence, good for 15 s.

### Whether anyone is at the lamp (`PAI_PRESENCE=on`, #1677)

With `PAI_PRESENCE=on` beside `PAI_BUS=on`, the eyes also say on
`room/presence` (`pai_msgs::RoomPresence`) whether anyone is at the lamp:
`someone` while a face was seen or a voice heard within 20 s, else
`nobody_s`, how long nobody has been there; and `someone_now`, the same
within 5 s only, the exact reading the presence goal is measured on
(`someone` holds it so that what readers do on a leaving stays calm,
presence.md, "Two readings"). Once a second while they look and at once
when `someone` or `someone_now` changes, each good for 3 s
(`crates/eyes/src/away.rs`, said from `bus_out.rs`'s turn of the loop, so
`main.rs` is unchanged). A face is a face of a look as published on
`humans/faces/tracked` that the detector is at least 0.70 sure of or that
is at least 0.10 of the picture tall by its own height, before the
picture's edge cuts it (`away::face_counts`): a far face it is
unsure of, as the empty desk's evenings found them, is nobody; a voice is
any line on `voice/heard`, which the eyes
subscribe to as `eyes_presence`, timed by when the voice heard it. A sure
body in view (both shoulders, `bodies::sure`) on `humans/bodies/tracked`,
the eyes' own runs read back off the bus as `eyes_presence`, holds someone
a face or a voice showed, as a face would: head down writing, or turned
away. It never begins anyone: it counts only while `someone` holds, and for
at most 10 minutes after the last face or voice (`away::Away::body_run`,
`away::BODY_HOLDS_AT_MOST_US`); `by` stays that face or voice ("The body
in view", below). A run that finds no sure body is the body looked for and
nobody found: after 3 such runs at least 1 s apart since the newest
evidence (`away::LOOKED_RUNS`), the room is seen empty and `someone` ends
sooner than 20 s, by what showed someone last (`away::Away::seen_empty_ends`,
18 Dec): 3.5 s after a face with no sure body seen after it
(`away::FACE_LEFT_US`), 5 s after a body seen after the face
(`away::BODY_AFTER_US`) or a voice, and not before 20 s after a body that
held them alone for 3 s (`away::BODY_ALONE_US`: head down, turned away,
where MoveNet loses the body for seconds at a time); `someone_now` ends with
it. A run on a dark picture (the look's mean luma under `dark::DARK_UNDER`,
told to presence each look, `away::Away::lit`) is no look at the room: the
body runs on the plain picture, where MoveNet sees nothing in a dim room. `nobody_s` still counts from the evidence, and every reader that acts on
a leaving still waits its 20 s (`pai_msgs::HeldPresence`;
[presence.md](presence.md), "A room seen empty ends the pause").
With no
look for 5 s nothing is said, so a closed camera never reads as nobody, and
the count begins again when looks come back. While someone is there it also
says `by`, what last showed it (`face` or `voice`), and writes one journal
line at each change to someone, with a face's height as a share of the
picture, and one at each change to nobody with why (`away::Away::left`:
`pai-eyes: nobody at the lamp (the room seen empty, 3.5 s after a face with
no body seen after it)`, `(nothing for 20 s)` or `(nothing for 20 s, the
picture dark)`). It is the one signal the light
going out reads (Messages, #1673, was to read it too and was built without
it; [presence.md](presence.md)). A presence switch
whose subscription fails is said once in the journal, and the faces are
published as before. Not run on a lamp: its cost there is part of
presence.md's lamp check.

### What the person at the desk is doing (`PAI_ACTIVITY=on`, #1678)

With `PAI_ACTIVITY=on` beside `PAI_BUS=on`, the eyes also say on
`room/activity` (`pai_msgs::RoomActivity`) what the face at the desk shows,
and on `room/stood_up` (`pai_msgs::StoodUp`, an event) when someone rose
out of the chair and left (`crates/eyes/src/activity.rs`, from
`bus_out.rs`). It says the side of the picture they left by (`side`, `left`
or `right`) when their face was last seen less than 0.35 of the picture's
width from that edge as they rose, and no side nearer the middle: for
watching them go (#1669), a turn toward it is the one the gaze would make
to a face seen there (body.md, `toward`). 0.35 is provisional, until the
arm hour sets it. The eyes see a face, not a body, so each state is read from
the sitter's face against this person's own sitting: the median of its
first two minutes of looks at the desk (a face at least 0.14 of the picture
tall, Stretch break's `near`). The sitter is the largest near face when a
sitting starts, and from then on the near face nearest their last place,
within a face's height of it or of where they sat, whoever is larger: in an
office a colleague near the desk is often the largest face. Head down is
the nose lower between the eyes and mouth by 0.12 than it sat, held 20 s
(reading, writing or a phone held low, not told apart), whatever the face's
size, since a head bowed over the desk comes closer too; leaning in is the
face 1.25 times as tall, held 10 s. No sitter for 20 s is away; a sitting
goes on through a gap under two minutes. Rising out of the chair is the sitter's face, over
its looks in the 2 s before it was lost, risen by half its height or more,
or shrunk to 0.6 of it or less, then not seen again for 2 s. Which one shows
depends on the lamp's head. On lamp-52e6, resting with its head low, the
lead stood straight up and the face rose 1.90 of its height at 1.02 as tall,
out of the picture's top (row 14 try 4, 20 Oct). With its head up, the face
fell 0.28 and shrank to 0.47 (try 5). On lamp-75c9 it rose 0.84 and grew to
1.30 (Nine, #1678). A head turned while sitting shrank to 0.84 at most, and
leaning back sits at 0.68 or more. Before, both a rise and a shrink to 0.85
were needed, and no standing up was ever said on either lamp. A face must
stay near (0.14 tall) to be followed, so on a lamp whose sitter's face is
under 0.23 tall, the shrink alone can't be seen and only the rise counts. Once a loss,
the journal says how those looks moved against that, numbers only ("sitter's
face lost: over its last N looks it rose R of its height … and was S as
tall …, last A across, H tall: rising" or "not standing up"), so a run that
saw someone leave with no `room/stood_up` shows which part was missing
(row 14 on lamp-52e6, 20 Oct).

At lamp-75c9 (19 Oct, one person, an open office, the lamp beside the
laptop at about face height) leaning in was seen (1.52 times as tall). Head
down, as first written (the centre a quarter of the face lower), was not:
the face came closer (1.21 times) and only 0.06 of its height lower, so it
is the pitch alone now, and 0.12 is the design's line until a run sets it.
Leaning back (0.99 times) and sitting low (0.15 of the face lower against
half) could not be seen from that place and were dropped; they come back
only if a lamp in front of a person shows them. While a sitting with its
baseline is followed the journal says every 2 s `pai-eyes: sitter 1.04 as
tall as sat, 0.03 of its height lower, pitch 0.52 (sat 0.50), AtDesk`, numbers
only, for the next run. Once no look has had the sitter for 2 s, until Away
20 s on, it says `pai-eyes: sitter not seen for 14 s, AtDesk` instead of
repeating the last look, which read as a face held still (lamp-75c9, 20 Oct,
#1678). By place alone, someone else in the sitter's own
place, at their distance, is taken for them (the run's leave step: faces
side-on at 0.40 to 0.53 across, where the sitter had sat at 0.44).

**Told by face, with the recogniser** (#1678's (d); the owner's yes, 19 Oct
15:57, recorded on #1827; switched on on a lamp only after Third's privacy
read, lamp-4ace first). Only with `PAI_ACTIVITY=on`: `PAI_ACTIVITY=place`,
the product's since #2834, says the same topics with the sitter followed by
place alone, and never takes a print, though the eyes have `--recogniser`
for other reasons.
When the eyes also have `--recogniser` (the pinned SFace), the sitter is
told from others by face. In the sitting's first minutes one print of the
sitter is taken every 20 s, up to six (about a second of SFace), and their
mean is the sitter's. After that a print is taken only of a face back at
the sitter's place after 2 s or more without them, at most one every 2 s:
alike enough (`who::SAME_PERSON`, 0.363) it is the sitter, the same
sitting; less, or a face that can't be printed (side-on), it is not, and
`away` and `room/stood_up` go on as if nobody were there. Followed without
such a gap the sitter is never printed again, so turning their head does
not lose them. The sitter's prints are held in the eyes' memory for that
sitting only and dropped when it ends (no sitter for two minutes, whether
or not the eyes are looking) or when the camera closes (not permitted, a
failure, or a reopen at the full size): never
written, never published, never compared with `people.json` and never
named. The journal says only what was decided, with a number: `pai-eyes: a
face at the sitter's place, likeness 0.21: not the sitter`. Without the
recogniser it is by place alone, as above. Standing up is
the face rising by half its height or shrinking to 0.6 of it within 2 s,
then not seen for 2 s, said once. Nothing is said with no look for 5 s.
States and counts only on the bus: no box, no picture, nobody's identity.
Arithmetic on the looks the eyes already make, and with the recogniser the
few prints above, on frames the eyes already have: no model or frame is
added. Its cost on a lamp is #1678's CPU run; how well the states are told
apart is its scripted sitting.

#### A sitting kept across a restart

`sitting_s` is counted in the eyes' memory from the sitting's first face,
so before this every restart of pai-eyes (an update restarts it, several
times a day) began it at 0, and every nudge that waits on it (a sip of
water after 30 minutes, rest your eyes after 45, stand up after 100, a
comfort break after 90) waited its whole time again. Now, while activity is
said, the eyes keep the sitting in `/run/pai-eyes-kept/sitting.json`
(`crates/eyes/src/sitting.rs`): written at once when a sitting begins, ends
(removed) or changes its baseline or state, and every 30 s while it goes on;
0600, written whole beside it and moved over it, never through a link. The
folder is `pai`'s, 0700, made at boot by the product's tmpfiles
(install.md), on tmpfs, so a reboot empties it. It is not the eyes'
runtime folder `/run/pai-eyes`, which each start and stop still
empty, the folder itself kept ("The runtime folder"), so no socket
outlives the run that wrote it, and the one known is kept in the eyes'
memory alone (#10152). The
file holds the boot id, when it was written, when the sitting began, when
and where the sitter's face was last seen (its box and pitch), the
sitting's baseline and the state said, on the bus's monotonic clock. Never
a print or a picture: after a restart
with the recogniser the sitter's prints are taken again.

At the start it is read only if it is this boot's
(`/proc/sys/kernel/random/boot_id`) and was written within the sitting's
two-minute gap (`RoomActivity::SITTING_GAP_S`), and taken back only at the
run's first look, only if the sitter was last seen within that gap of the
look and a near face of that look is at the sitter's place, or where they
sat. The restart's seconds then count as a gap in the sitting, exactly as a
look away of as long does, so `sitting_s` is never longer than a sitting
the eyes could have seen. A file of another boot, an older one, nobody at
the first look, or a face elsewhere: nothing is taken, and the sitting
begins at that look as before. With `PAI_ACTIVITY=on` and the recogniser
(the sitter told by face) it is never taken back: their prints are never
written, so after a restart no print could tell them from someone else
sitting down in their place (`PAI_ACTIVITY=place`, the product's, takes it
back by place). Until the first look has tried it, the file is left as it
is, so a second restart before the camera opens does not lose it. With no
look within the gap (the camera closed), it is let go and the file removed.
A reset that starts setup in place empties the folder (`reset::VOLATILE`,
setup.md). The journal says what was kept and whether it was taken back.
Pure tests in `sitting.rs`: kept across a 10 s restart on one boot; not past
the gap, across a boot, or without the sitter at their place; told by face,
someone else at the place begins a new sitting.

### The body in view (`humans/bodies/tracked`)

The eyes also say the body in view: one person's 17 points (COCO's order:
nose, eyes, ears, shoulders, elbows, wrists, hips, knees, ankles) as
shares of the whole frame, each with its score, the person's score, the
frame's capture stamp and the model's id, on `humans/bodies/tracked`
(`pai_msgs::Bodies`, [msgs.md](msgs.md)). For presence (a person whose
face is out of view: standing at the desk, a back turned) and the gestures
(a raised hand) (`crates/eyes/src/bodies.rs`).

- **Only while someone is at the lamp:** the eyes' own `room/presence`
  says `someone`, the camera open. A sure body holds `someone` as a face
  would, for at most 10 minutes after the last face or voice, so a person
  who turned their back or bent over a page and is silent is still
  followed, and runs that find nobody end `someone`'s pause sooner (3.5 s
  after a face that left with no body seen after it, 5 s after a body seen
  after the face or a voice, none after a body that held them alone for 3 s
  or in a dark picture, `Away::seen_empty_ends`); that is decided once, in `away.rs` (`Away::body_run`), from
  the body said on this topic, and the runs read it (`bodies::Worker::offer`).
  Until 16 Dec the body's own gate held the runs the same way (a sure body
  within 20 s and a face or voice within 10 minutes) and nothing read the
  body into `room/presence`. A body is sure with both shoulders at least
  0.3 sure and 0.15 of the frame apart (`bodies::sure`): on the presence kit's recorded looks with no face
  (`offline/body-rules.txt`, also in #11135's pre-release asset
  `lampos-rows-11135`), none of 2,022 with nobody there (lamp-6baf's
  desk 832, AMI's seats 1,190) and 36 of 64 with someone at lamp-6baf.
  Replayed on those looks (`offline/tools/body_gate.py`, #10739), the
  body's own gate before 16 Dec ran the body on no more looks with nobody
  there than before it (lamp-6baf 240 of 832 with no face, AMI 796 of 2,378:
  the 20 s after each leaving) and, with someone there and no face in view,
  on 2,704 of AMI's 6,263 looks against 2,672 (lamp-6baf's 70 such looks
  were all within 20 s of a face); that gate is gone, and the runs now go
  while `someone` holds. A silent person turned away whose shoulders are
  not both seen is followed only until `someone` ends. With nobody there nothing is fitted, asked or
  said. The bar has little to spare and is not proven beyond those looks:
  on lamp-6baf's empty desk both shoulders reached 0.3 on 395 of the 832
  looks, at most 0.132 of the frame apart against the 0.15 asked, and the
  bar was chosen on those same looks; many of AMI's looks have no MoveNet
  points at all; lamp-6baf's 70 looks with someone and no face never test
  the hold, all being within 20 s of a face; a poster or a screen showing a
  person is untested; the presence kit's monitor is one, and its runs on
  an empty chair or a black screen found no sure body (below).
- **Into `room/presence`** (16 Dec, the presence goal): on the presence
  kit's lamp run of #10739's first build (`bodies-1215-1837`, 2,579 runs
  over the monitor material), a sure body was found on 482 of 503 runs
  with someone head down writing and on 1 of the 361 with nobody at the
  desk and no counted face for a second (the 10 s after a leaving, an empty
  chair, a black screen), that one in the material's black lead-in; it is
  run only while `someone` holds (#11135's pre-release asset
  `lampos-rows-11135`, `analysis/body-runs-by-scene.txt`). Replayed through `away.rs` on that run's own looks and
  bodies (`examples/presence_replay.rs`), `someone_now` is right in 1,089
  of 1,122 seconds against 1,073 by faces alone, head down 174 of 182
  against 158, with the same 19 false present ([presence.md](presence.md),
  "How it is measured"; `lampos-rows-11135`,
  `analysis/rust-replay-bodies-block-after.txt`). On lamp-9e5f, held out
  (presence.md), head down's false absent went 24 → 8 on `someone_now` and
  9 → 8 on `someone`. Nothing is added to a look: the body was already
  run and said; the eyes read it back off the bus once each turn of the
  loop.
- **On each look's own picture, no second decode:** the 320 by 240 the
  look already decoded for its faces (the detector's planes,
  `bodies::from_picture`), at most one each 100 ms (`Bodies::EVERY`), so at
  the looks' own rate, 2 to 4 a second. It is copied (the picture's planes,
  about a megabyte of floats, 0.03 ms of the look's own thread on the Mac)
  to a thread of its own that holds one; one it has no room for is
  dropped, never waited for. A look's picture is copied only when that
  place is free (`busy`, cleared as the thread takes the one there), so a
  look that would be dropped copies nothing. pai-npu runs it on a thread
  of its own too, so a look's own faces ask is never read or run behind a
  body ([npu.md](npu.md), "`pose` on the faces socket").
- **MoveNet's input made there:** the picture fitted, bilinear, into 192 by
  192 centred on black (`bodies::fit`).
- **Run on the NPU:** pai-npu's `pose` op on the eyes' own faces socket
  (`npu::ask_pose`): the service's MoveNet, the Store's `pose` model, its
  privacy check and heat budget as an app's, as the client `eyes`
  ([npu.md](npu.md), "`pose` on the faces socket"). Its keypoints come back
  in the input's pixels and are taken back to shares of the frame here
  (`Input::back`). A run's ask has 300 ms; a refusal or a failure says
  nothing for that picture, and nothing more is offered for as long as
  pai-npu asked (its `retry_ms`: 2 s while the model is fetched, the rest
  of its rate or the NPU's share), or with no wait said, 1 s doubled with
  each such failure in a row up to 512 s (`bodies::back_off`): with no
  model source, no NPU or no pai-npu, an ask about each 8.5 minutes, never
  2 to 4 a second. A refusal that says its wait starts that count again
  (`bodies::failed_in_a_row`), so a slow first load after twelve
  `preparing` waits 1 s, not 512 s. A look already waiting for the thread
  when a run fails was offered before that wait was set: it is dropped
  unrun, as is any taken before the wait ends, unless its frame is from a
  new camera (a clock gone back) (`bodies::waits`). pai-npu drops unrun a
  body ask that waited 300 ms for its thread (`faces::POSE_STALE`): the
  eyes have given up on it by then.
- **On** wherever the eyes ask the NPU for their faces (`PAI_EYES_NPU=on`,
  the product's) and say `room/presence` (`PAI_PRESENCE=on`) on the bus:
  no switch of its own. A minute line in the journal counts runs, said,
  with a body and sure, the failures by kind (pai-npu's code, or
  `failed`), the looks let go in a back-off (`bodies::waits`), and the
  time a run's fit took.
- **Cost, measured on the Mac** (`examples/body_cost.rs`, 300 of
  lamp-6baf's camera frames, the thread's own CPU time): the fit of a look's
  picture, 0.40 ms a run (p95 0.43). The lamp's processor took about 1.66
  times the Mac's for a frame's decode (4.39 against 2.65 ms, above), so
  about 0.7 ms a run there: 0.3% of a core at 4 a second, 0.15% at 2. The
  look's copy of its picture adds 0.03 ms a run on the Mac (p95 0.05).
  pai-npu's side, apart from MoveNet's run on the NPU (about 6 ms): 0.54
  ms a run on the Mac, so about 0.9 ms on the lamp, 0.2 to 0.4% of a core
  at 2 to 4 a second (`crates/npu/examples/pose_rgb_cost.rs`: the input
  taken, cut and its maps decoded; the median of 2,000 runs). A frame
  decoded for the body alone, to run faster than the looks, would
  cost the frame's whole entropy decode at a quarter of its size
  (`asd::decode_rgb_scaled`): 1.6 ms of the Mac's CPU at 74 KB a frame and
  more for larger ones, so ten a second would be 3 to 5% of a core on the
  lamp. The gestures' wave, which needs 8 to 10 a second, is its own case.
  On the lamp, the presence kit's `bodies.sh` measures both parts' CPU and
  a look's time at each arrival, the first being MoveNet's first load. Its
  run on lamp-6baf (15 Dec, 18:37, the build before the review's fixes,
  whose fit is this one): 2,654 runs at 2.0 a second, the fit 4.1 ms a run
  by the body thread's own clock (far over the Mac's estimate above), and
  pai-eyes' CPU over the block 25.1% of a core against the base's 24.7%;
  pai-npu's 3.8% against 1.7% (npu.md). A look's p95 was 10.6 ms (median
  of the ten-second windows) against the base's 11.5 ms.

### Whether a face looks at the lamp (`,gaze`, #10529)

The largest face's `looking` on `humans/faces/tracked` says whether its
eyes look at the lamp, as a pet notices your eyes
(`crates/eyes/src/gaze.rs`). It needs `PAI_EYES_NPU` `on` with `,mesh`
and `,gaze` (the product's) and the bus; without them nothing of it runs
and it is never said.

- **Beside the look, never in it** (`crates/eyes/src/gaze_worker.rs`).
  After a look has said its faces on the bus and sent the body its
  datagram, it offers its largest face and the frame at its own size (the
  look's own decode, libjpeg-turbo's whole frame, "The look's decode";
  shared, never copied) to the gaze's thread, and goes
  on. Only the newest offer is kept; one taken more than 180 ms after its
  look began is dropped (counted), and every ask of it ends by 200 ms after
  its look began (each waits only the time left, the model's taken again
  once its patch is cut, and the model is not asked, nor its patch cut,
  with under 10 ms left or its breaker open: the mesh's gaze then,
  counted), so the gaze's asks are off pai-npu's socket
  before the next look's, which begins 250 ms after this one did, however
  long this look's own work took. Until the model has answered (since the
  eyes began, or since pai-npu last said it `unavailable`: a product
  lamp's pai-npu has no `gaze/` from the Store and says `busy` or
  `unavailable`), the patch is cut and asked at most every 5 s
  (`gaze_worker::PROBE_EVERY`), not each look and not through the `gaze`
  breaker, and the mesh's gaze is read alone between: a product lamp's
  journal says nothing of it but the minute line. Once it answers, every
  look's patch is, through the breaker; a `busy` behind Light-ASD's
  encoder skips only its own look, and a `rate` (pai-npu's heat budget)
  stops the patch for 1 s (`gaze_worker::RATE_PAUSE`). Its counts are
  added under their lock only once a read is done, so the look's minute
  report never waits for an ask. The gaze read comes back by the next look,
  which votes it at its own look's time: a face's first `looking` comes a
  look later than if the look waited for it, and no look waits for it.
- **The mesh crops, a pixel's colours side by side** (18 Dec, the vision
  program's CPU goal; always). The mouth's crop from the look's picture
  (`mesh::crop`) and the gaze's from the frame at its own size
  (`mesh::crop_full`, below), 256 x 256 bilinear, turned level: about 1.4 and
  1.5 points of a core on lamp-9e5f with a face (eyesprof2, 17 Dec: about 6 ms
  a mouth's crop and 7 to 10 ms a gaze's on its small cores;
  `eyesprof2-1217-1750-face-main-leaf.txt`, `-summary.txt` and
  `-face-main-lines.txt` in the pre-release `lampos-rows-11481`, with how each
  time is worked out in its `README.txt`). The columns' turned offsets are
  made once a crop, a pixel's weights once for its three colours, and the
  three colours summed side by side, which the compiler runs two to a vector
  and the third alone (checked in the build). Every value is the same float
  operations in the same order, so the crop is the same to the bit:
  `mesh::crop_tests` holds both cuts equal through every reader (the picture,
  the frame at the eyes' scale (0.25 at 1280 x 960, 0.5 at 640 x 480) and at 1
  and a sixth, a region's own pixels and the picture's through it), on seven
  frame sizes and 15 to 17 faces each, at the edges, half and wholly out, one
  sampled exactly on the last pixel, a tenth of a pixel to twice the frame,
  turned every way, and a box at no place (NaN). An empty frame now cuts
  black, where the old cut would have read past it. On the Mac
  (`examples/crop_cost.rs`, five rounds of main, branch, branch, main;
  `lampos-rows-11481`'s `crop_cost-abba/`) the gaze's crop took 28 to 38% less
  (175 to 455 us against 281 to 635) and the mouth's 26 to 30% less (132 to
  363 against 189 to 489); an earlier review's runs, not interleaved on a Mac
  whose speed drifted, gave 1 to 41%. On the lamp (lamp-9e5f, 18 Dec
  16:32, main's eyes against these, four face blocks ABBA with the face
  clip, n = 2 a side; `lamp-ab/eyes-crops-11481.log` in
  `lampos-rows-11481`): the gaze's thread 2.15 to 1.56 points of a core
  pooled, the crops' own functions 4.93 to 3.09 points (leafprof, the
  three crops), lamp-eyes 33.08 to 31.02, the looks, frames and faces
  alike: PASS, 5 of 5 bars.
- **The gaze.** On that thread the face is cut again, from the frame at
  its own size (`mesh::crop_full`, about 80 px between the eyes at the desk
  where the picture has 20), and meshed by pai-npu's `gaze_mesh` alone:
  the mesh's model on its own op and heat budget, one crop each 200 ms at
  `ok` (under the looks' 250 ms, so a look's jitter never meets it), so it
  never spends the mouth's `mesh` (npu.md). Never on the CPU; a face
  under `MESH_LEAST_EYES_PX` (12 px in the picture) or a crop the NPU
  doesn't answer gives no gaze that look. From the mesh: the head's pose
  (its steady points fitted to MediaPipe's canonical face) and where each
  iris sits between its eye's corners and lids. Then the face's patch (224
  square, normalised as ETH-XGaze takes a face: a camera turned to look
  straight at the face's centre, brought to 0.6 m) goes to pai-npu's
  `gaze` (npu.md), an ETH-XGaze ResNet-18, and its two angles join the
  mesh's. The thread has its own
  breakers, `gaze_mesh` and `gaze` (three failures in a row, 30 s), apart
  from the look's: a failing gaze never sends the faces or the mouth's
  mesh to the CPU; pai-npu's `busy` while a model loads, and its `rate`,
  never count toward them, and `gaze`'s counts only once the model has
  answered (before, the probe is the pace, and `gaze_mesh`'s breaker
  guards a hung pai-npu). Each minute the journal says `gaze, last
  minute: N crops meshed by the NPU, M not answered (R over its budget); P
  patches read by the gaze model, Q not answered, W not cut while it doesn't
  answer; L offers too late, D patches past the deadline, S faces too small;
  a gaze p50 A p95 B ms; NPU failed: …`. A linear map, fitted on MPIIFaceGaze, gives the fused gaze's
  angle from the ray to the camera, and another the mesh's alone; the eyes'
  reader (`gaze::Blend`) says 0.4 of the fused angle and 0.6 of the mesh's
  (the mesh's alone when the model doesn't answer or isn't fetched yet). The camera's focal length
  is its datasheet's 78 degrees across (`gaze::FOCAL_SHARE`; no measured
  intrinsic is in the repository, and hardware.md's 128 degrees, as the
  gaze was measured on lamp-4ace, disagrees): on MPIIFaceGaze a focal
  length 30% off either way moved the fused reader's score by 0.3 points at
  most (86.0 to 88.6%).
- **The vote.** Each passing id keeps its gaze angles, each at its own
  look's time (`gaze::Votes`, in memory, forgotten with the id), and each
  look says the median's call over the second before it: `true` at 16
  degrees or less, `false` above: one line, no band; nothing with fewer
  than two angles in the second.
- **The blend and the line, and how right on lamp-9e5f** (16 Dec,
  lamp-vision-evals `data/looking-20261216/`). The test lamp watched 180
  MPIIFaceGaze photos on a display, 15 people, 90 looking into their
  camera and 90 at 22 degrees or more away, about 1,920 frames a run, taken
  from `camera/image`. Each frame became numbers, the readers' float
  models on the Mac, and was deleted on the lamp and the Mac. Per look,
  with the first 0.75 s of a photo left out, each gaze voted from the next
  look as the thread gives it, looking photos and away photos balanced,
  the third run (16:21). **Held out by person** means both maps (`MAP`,
  `FUSED_MAP`) refit, and the share and the line chosen, on the other 14
  people, then scored on the 15th, each in turn (the vision evals'
  `data/looking-20261216/analysis/choose_blend.py`):

  | Reader | How it was scored | Balanced, per look |
  |---|---|---|
  | **`gaze::Blend`, 0.4 fused + 0.6 mesh, line 16** | held out by person | **89.8%** (looking 548 of 613, away 557 of 617) |
  | **`gaze::HeadIris` alone, what a product lamp runs** | held out by person (the map refit and the line chosen) | **88.4%** (89.7% at the shipped 16-degree line, only the map held out) |
  | `gaze::Fused` alone | held out by person | 87.0% |
  | blends with Intel's gaze-estimation-adas-0002 | held out by person | 88.5% |
  | the blend at 0.4 and 16, maps fitted on all 15 | in-sample | 93.9% (looking 582 of 613, away 573 of 617), per person 82 to 100% |
  | `facing` (the stable product) | — | 51.4% |

  `MAP` and `FUSED_MAP` as shipped were fitted on all 15 people (50 and 18
  of the 180 photos shown are among their rows), so only the held-out rows
  say how a new person reads. The pair most chosen held out was 0.4 and 16.
  A band (true at 15, false at 18, the last say between) read about 1.5
  points lower. Runs on the same material differ by about 1.5 points. The
  material is photos on a display, not people at the lamp.
- **What a product lamp runs.** Backend won't publish the ETH-XGaze model
  to the Store (#8964, c7768224324), so pai-npu never has `gaze` there
  and `gaze::Blend` reads `gaze::HeadIris` alone at the 16-degree line:
  about 88% held out, against `facing`'s 51%. The blend runs only on a
  lamp where `gaze/` is staged by path (a test lamp).
- **Datasets and licences.** The maps were fitted on MPIIFaceGaze, the
  gaze model was trained on ETH-XGaze, and the blend and the line were
  chosen on lamp frames of MPIIFaceGaze photos. All three are CC BY-NC-SA 4.0. They are
  used under the product owner's direction of 16 Dec to set the licences
  aside for now; this records what a clean-up would replace.
- **Before the blend** (lamp-vision-evals `data/look-at-lamp-20261215/`,
  MPIIFaceGaze, 15 people each held out in turn; truth looking under 10
  degrees from the camera, away from 20): `facing` alone calls every face
  looking (50% balanced); the mesh alone 84.8% at the desk's distance
  (eyes 25 px apart in the picture), the fused reader 87.6% (88.5% near,
  86.3% far). Per look at the desk the three-way call says `false` of a
  face looking at the lamp on 2.2% of looks (mesh alone, 39 of 1,794) and
  catches 54% of those looking away. **On lamp-6baf's own frames** (15 Dec,
  the look-at-lamp monitor run: 180 of those photos on the display it
  faces, the eyes recording each look; `examples/gaze_replay.rs`), with the
  vote's median against one line (13.5 degrees for the mesh alone, 14.25
  fused): `facing` read 53.7% per look, the mesh alone 83.6%, the fused
  reader 90.3% (looking 410 of 483 looks, away 471 of 492; 90.6% per
  second), each look voting its own gaze. Voted from the next look on, as
  the gaze's thread gives it (`score_replay.py` with `LATE=1`): the mesh
  alone 83.4% per look and 83.3% per second, the fused reader 89.9% and
  89.4%, and the three-way call `false` of a face looking at the lamp on 16
  of its 483 looks (12 voted at once). Only the gaze's numbers and the vote are kept; no point,
  picture or angle is said or written.
- **Who reads it.** Not the voice yet: its said-to-me rule reads no
  `looking` (`speaking_faces`), so no line is held on it and every verdict
  is as before (second-voice.md). A line held on it is its own later
  change, measured per line on a lamp against both voice goals: laid over
  lamp-6baf's photo stretches, real lines up to 6.7 s long would be held
  as looking away on 3.5% of those said looking at the lamp and 82% of
  those said looking away, with the hold on two or more looks read `false`
  and more than read `true` (lamp-vision-evals
  `data/look-at-lamp-20261215/scripts/line_holds.py`). Skills see
  `looking` only with the face-expressions yes (`Faces::for_skills`).

### Whether a face is speaking (`PAI_EYES_SPEAKING=on`, #720)

Off unless `PAI_EYES_SPEAKING=on` is in the eyes' unit beside `PAI_BUS=on`.
Off, nothing is computed and `humans/faces/tracked` is byte for byte as
before. On, each face also has `speaking`:
`{"state":"yes"|"no"|"unknown","score":0.03,"from":"corners"|"mesh"|"heard"}`
([`speaking.rs`](../crates/eyes/src/speaking.rs)). It is read from the five
landmarks YuNet already gives: a few additions a face a look, no new model,
and no picture is kept or leaves the lamp. `from` says what judged it, and
the score is on that one's scale: the corners' in eye distances a look
(`yes` from 0.02), the mesh's in inner-lip gap over face height (`yes` from
0.015, below). The second route reads it with
`PAI_SECOND_SPEAKING_FACE=on` ([memory.md](memory.md#how-the-voice-uses-it)),
with the known face's id the eyes give with the name
([Who is known, asked](#who-is-known-asked-10152)).

- **The shape:** the mouth's width over the distance between the eyes.
  Moving, coming closer, turning and tilting scale both alike. A nod
  shortens only what runs up and down, and both of these run across, so it
  leaves the width alone too.
- **Not used: the mouth's drop below the eye line.** A nod shortens it by
  cos(pitch) just as an opening jaw lengthens it. The nose tip, which stands
  out from the face, barely moves under a nod at the tilt of someone looking
  down at a lamp (about 25 degrees), so it can't tell the two apart.
  Measured before this was dropped: a silent face tilted 20 degrees, nodding
  12 degrees, read `yes` in 36 to 78% of looks (#1385 review).
- **The score:** the root mean square of the width's change from one look
  to the next over the last 2 s (at least 5 looks), less what the marks'
  own jitter explains. The jitter is read from how much the eye line bends
  from look to look (turning, nodding and coming closer leave its angle as
  it is, and speaking does not move the eyes), averaged over about the
  face's last ten looks. `yes` from 0.02 eye distances a look.
- **`unknown`, never `no`,** while the face has fewer than 5 looks in the
  window, its eyes are under 24 detector pixels apart on average, it is
  turned more than 30 degrees (40 for a meshed window with
  `PAI_EYES_SPEAKING_STEADY=on`) or
  its turn was not measured (see above), or
  the eye line bends more than 0.1 radians a look.
- **One misread look (#3296).** A look whose eye distance differs by
  30% (`OUTLIER_SHARE`) or more from its
  window's median is left out, and the rest is judged as above, with the same
  gates: still at least 5 looks, every one with the mesh for the mesh to
  judge. The look it leaves out is a gap: the change from look to look and
  the eye line's bend are measured only between looks that were next to each
  other, so the two looks around it are never joined as if 500 ms were one
  250 ms step. A window with more than one such look (`MOST_OUTLIERS`) is
  `unknown` (reason `outliers`, after the size check). In host tests a
  talking face with one 14 px look among 30 to 32 px reads `yes`, a still
  face reads `no`, and two such looks or one in five give `unknown`.
- **The head's own moves, and a meshed face's eye floor
  (`PAI_EYES_SPEAKING_STEADY=on`, off unless set, #4558; on in the
  product's `pai-eyes.service`, the memory owner's yes on #4710).** Off, a look
  taken while the lamp's head turns moves the mesh's crop, and the change
  reads as lips: on #2859's still run on lamp-52e6 two paused faces read
  `yes` together while both boxes moved, and faces under 24 detector pixels
  between the eyes (about 0.85 m) read `unknown` (`small`) on every look.
  On, the eyes keep the last second of `body/joint_states` readings
  (`speaking::JointHistory`, `JOINT_HISTORY_MS`, the newest read at most
  every 40 ms, `JOINT_READ_EVERY_US`, half the body's 80 ms period: read on
  each ~5 ms loop pass, the staged eyes took 47 to 70% of a core on
  lamp-52e6 with a face in view) and each look judges its frame by the reading nearest the frame's
  capture, before or after it (`speaking::head_moved`: the
  camera's aim, `full_look::aim_speeds`, turning faster than
  `HEAD_MOVED_RADIANS_A_SECOND`, the full look's own still bar, 25 counts a
  second; judged as the look begins, before its slow work, and with no
  unexpired reading within 160 ms of the frame's capture either way the
  head's motion is unknown, taken as moving, so a
  stalled joint stream or a move that ends during a slow mesh leaves those
  looks out, and without the body's joint stream every window is
  `unknown`). Judged by the newest reading alone, a frame 160 to 240 ms old
  at its look often had none that fresh: on lamp-52e6 a fit of the taps put
  30 to 50% of looks there, and talking faces read `unknown`
  (`few_steady_pairs`) on most windows (#4558). The mesh's score
  leaves out every look-to-look pair with a moving look at either end, and
  every pair whose eye distance (in the mesh's pixels) changes by more than
  5% of the smaller (`MOST_EYES_STEP`): on lamp-52e6 the detector's box on a
  still screen face about 17 px between the eyes flipped between two fits
  (about 8% of its width), the crop moved with it and three looks read
  `yes` (scores 0.0151 to 0.0164, #4585); a still large face varies about
  1.2% look to look and a face walking closer under 2%. The pairs kept are
  still, so they are judged as a still window's are, `yes` or
  `no`; such a pair is not a gap (counting it as one read a talking face on
  lamp-52e6 `unknown`, `reason` `mesh`, for about 2 s after every head move,
  #4585). A window with pairs left out says `no` on the held pairs' score,
  but `yes` only on their squared steps divided by at least four pairs
  (`LEAST_HELD_PAIRS_YES`): over the held pairs alone, two held pairs with
  one lip step of 0.022 scored 0.0156 and read `yes`, while the same window
  off scored about 0.008 (#4585 review); over four it is 0.011. Between the
  two it is `unknown` (`reason` `few_steady_pairs`). In an offline replay of
  the lamp-52e6 logs (it matches the lamp's calls on 133 of 133 fully logged
  looks), dividing by the whole window's pairs cost talking windows (36 to
  34 of 37, 38 to 35 of 74, 42 to 37 of 77); four kept the held-pair counts
  and left still faces at no `yes` on every set; three gave the same counts
  with a margin of only 0.0127 on the 0.022 step. A window left with fewer than two still
  pairs (`LEAST_HELD_PAIRS`) is `unknown` (`reason` `few_steady_pairs`): a talking face's own
  landmarks step its eye distance past 5% on about 53% of steps at 20 px
  between the eyes, a still face's on 5%, and in an offline replay of a
  lamp-52e6 run at about 20 px two pairs instead of four raised the talking
  windows read `yes` (3 to 10 of 24, 28 to 31 of 36, 7 to 56, 39 to 66) and
  left none on four still sets; one pair let three single still pairs score
  above 0.015.
  And a window
  the mesh read on every look is held to 16 px between the eyes
  (`LEAST_MESHED_EYES_PX`, in the pixels the mesh saw) instead of 24; a window
  judged by the corners keeps 24. The 16 is to be confirmed by the 52e6 size
  ladder on #4558. And a face in a window the mesh read on every look may be
  turned up to 40 degrees instead of 30 (`STEADY_MOST_TURN_DEG`; a
  corners-only window keeps 30): the 30 is about one mouth corner hiding the
  other, and at 30 to 40 degrees the mesh still sees both well enough. In the
  same replay, talking looks turned 32.5 to 38.7 degrees were lost to the 30,
  and five still looks turned 32 to 39 degrees stayed `no` or `unknown`
  under 40; with two pairs and 40 degrees, the talking windows read `yes` 14
  of 24 and 56 of 77 at 20 px, 31 of 36 and 66 of 81 at 24 px, and the still
  sets none (0 of 44, 99, 100 and 167). Host tests only: a still face whose mouth jumps only on
  moving looks reads `no` on, `yes` off; the same jumps on a still head
  `yes` either way; a meshed face at 18 px `unknown` off and judged on; a
  corners-only one at 18 px `unknown` either way; a talking window with one
  moving look `yes` either way, and one left with a single still pair
  `unknown` on; a still 17 px face whose box flips `unknown`, then `no` once
  two steady pairs remain, on (it read `yes` before `MOST_EYES_STEP`) and
  `unknown` off; a talking face whose eyes vary 1% `yes` on, a talking 20 px
  face whose eyes step past 5% on most steps `yes` on with two or three
  steady pairs, and one left with one steady pair `unknown`; a talking face
  turned 35 degrees `yes` on and `unknown` off, and a still one turned 35
  degrees never `yes` on, and a corners-only one turned 35 degrees `unknown` on;
  two held pairs with one lip step of 0.022, the rest left out by head moves
  or by the eye step, never `yes` (it read `yes` before the four-pair
  score); three held pairs of 0.02 lip steps after head moves `yes`; a still face while the head moves in bursts never `yes`; a look
  with no fresh reading left out as a moving one is; a reading missing,
  expired or more than 160 ms from the capture unknown; a still reading
  100 ms after the capture still though the newest is 180 ms after it (it
  was unknown before the history); a moving reading nearest the capture
  moving; no reading within 160 ms either side unknown and taken as moving;
  the history held to about a second; and a window with
  one held pair `few_steady_pairs`. Off, nothing is read and nothing changes.
- **One look's eye jump at the desk (#5522).** In steady mode
  (`PAI_EYES_SPEAKING_STEADY=on`), the eyes skip a stationary look whose
  eye distance jumps by more than 5% (`MOST_EYES_STEP`) from both neighbours
  if those neighbours agree within 5%. The eyes pair those neighbours across
  the jump. They never bridge a gap left by the 30% outlier filter. Other
  steps over 5% still lose their pair. A window with a skipped look needs
  four held pairs (`LEAST_HELD_PAIRS_YES`) for `yes`. This keeps a single
  box flip on a still face from looking like speech. In an offline replay
  of the lamp-52e6 `--mouth-diagnostics` lines
  (PR #4984, matching the lamp on every fully logged look) talking at about
  19 px read `yes` in 102 of 145 looks instead of 70, at about 27 px 45 of
  71 instead of 31, and still faces stayed at zero `yes`. In host tests
  the eight-look desk talking window reads `yes`. The still faces from
  #4585 and the still desk face with the same jumps never read `yes`.
- **The lips opening and shutting (read by `PAI_EYES_SPEAKING_HEARD` while
  a line is heard; its own switch, `PAI_EYES_SPEAKING_LIPS`, which let it
  decide alone, was deleted on 13 Dec 2026, #9157).** Over a window the mesh
  read on every look (`speaking::lips`), the lips opened and shut when at
  least two (`LIPS_LEAST_OPEN`) fit looks read `mouth_open` at 0.015 or more
  (`LIPS_OPEN_AT`, its own bar, the same value as `MESH_SPEAKING_AT` today)
  and the readings cross at least once between that and 0.008
  (`LIPS_SHUT_AT`; a reading between the two leaves the side as it was);
  fewer than five fit looks (`LEAST_LOOKS`) give no read. A look is fit when
  the face is turned no further than 30 degrees (`MOST_TURN_DEG`), its eyes
  are at least 80% of the window's widest (`LIPS_EYES_SHARE`; a face turning
  or leaning away shrinks them and the mesh misreads the lips), and, with
  `PAI_EYES_SPEAKING_STEADY=on`, the head was still at it. The eye
  distance's steps are not read: in the identity recordings of 2 to 4 Dec
  they stepped past 5% on 30% of a talking face's steps and 41% of a silent
  one's, and leaving those pairs out lost the lips' moves
  ([the verification](verification/speaking-lips-20261206/README.md)). Its
  `score` is the window's widest fit `mouth_open` less its narrowest. A still
  face shut or resting open, and #4585's box flipping between two open
  readings, never cross; one opening that stays open (a smile, a yawn) is
  read open and shut only while shut looks are in the window.
- **Only while a line is heard (`PAI_EYES_SPEAKING_HEARD=on`; off unless
  set, on in the product since #9157's switch-on).** With `PAI_BUS=on` the eyes subscribe to
  the voice's lines (`voice/heard`) and keep `mesh::Heard`: for the speaking
  read a line is heard from its first words until 2 s after it is finished,
  and one still coming only 3 s past its last piece (`SPEECH_AFTER_PIECE_US`:
  a line whose end was lost stops counting at once, not after the mesh
  gate's 15 s); a late piece of a line already finished is heard as any
  piece, those 3 s at most (the voice gives a line's pieces and finish
  written after the next line's input began that next line's number, so no
  number tells a late piece from the next line's own, and dropping it could
  swallow that line; the product voice says only finished lines, so it
  sends no piece to come late), and the voice restarting or its topic going
  silent clears it. It needs
  `PAI_EYES_SPEAKING=on` and `PAI_BUS=on` (without either it is said once
  at start and nothing changes), and a `voice/heard` the eyes cannot read is
  said once and the switch dropped, never a failed start. With no line heard, a window that would read `yes`
  reads `no` (`not_heard`), whichever read gave it. While one is heard, a
  meshed window is `yes` when the look-to-look score says so or the lips
  opened and shut, as above. A face at the desk that
  moves its mouth in a quiet room (chewing, a smile, reading under its
  breath) is not speaking, and either read alone misses words the other
  catches. Development numbers only, offline, with the gate simulated 0.7 s
  late as the first words come (lamp-vision-evals
  `data/attention-climb-20261208/`, recounted with n/N in
  [verification/attention-20261208-10/heard-oneface](verification/attention-20261208-10/heard-oneface/README.md)):
  on the 2 to 4 Dec desk recordings, talk caught 28 of 31 two-second
  stretches (16 today), silent stretches read speaking 0 of 377 (3 today);
  on AMI's held-out meetings (IS1009a and b) talk caught 1022 of 1179
  two-second stretches (86.7%; 969, 82.2%, today) and silent stretches read
  speaking 595 of 3687 (16.1%; 334, 9.1%, today), because a listener
  nodding and smiling while someone else talks is not told apart at the
  eyes' 4 looks a second. The mouth against the room's loudness at that
  pace scored AUC 0.52 over 51,728 looks (10,211 talking), on the four
  meetings with the room's mixed sound, ES2002a, ES2004a, IS1008a and
  IS1009a, chosen-from and held-out together. Host tests
  (`speaking::heard_tests`). On a lamp only within #10098's switched-on
  set, where with the one face near `PAI_EYES_SPEAKING_SPAN`'s reading
  stands in for this one's (its live rows under "HEARD_SPAN with the
  Light-ASD veto" below). This reading itself is not measured alone on a
  lamp; it was given in 11 Dec 00:02's Store probe, on 73 looks of one
  minute, once no Light-ASD read had landed for 30 s
  ([row-10098-lines.txt](verification/attention-live-20261210/product-path-20261211/row-10098-lines.txt)).
  - **The voice's own detector too (`PAI_EYES_HEARD_ACTIVITY=on`;
    on in the product since #9157's switch-on).** The product voice
    says a line on `voice/heard` only once it is finished (lamp-6baf, 9 Dec:
    430 of 430 messages in two look runs, no piece), so the gate above would
    open after the words. With this on as well, each `speaking` mark of a
    request on `voice/activity` opens its line (`Heard::activity`), for the
    speaking read and the mesh gate alike: heard from its first speech until
    3 s past its last, or 2 s past its finish; a pause mark, or a mark made at
    or before its request's finish, changes nothing (a mark after it counts:
    the voice can give a late transcript the next turn's number), and the
    voice restarting clears the finished requests with the line. A
    `voice/activity` the eyes cannot read is said once, and the lines come
    from `voice/heard` alone.
  - **HEARD_SPAN with the Light-ASD veto (`PAI_EYES_SPEAKING_SPAN=on`;
    on in the product since #9157's switch-on).** The climb's best rule so far, live. The
    voice's line by its speech marks (`Heard::span`) runs from a request's
    first `speaking` mark until 0.5 s past its last (`SPAN_HOLD_US`); a new
    request is a new line. While it is open the one face near enough to be at
    the lamp reads `yes` (`from: heard`, reason `span`); with two or more,
    `PAI_EYES_SPEAKING_HEARD`'s reading; with none open, `no`. That `yes` is
    a guess from the voice, never counted as a face seen talking by the eyes
    (`bus_out.rs`), so it never anchors
    the gaze during an answer, unlike Light-ASD's own `yes` (below). The
    voice's readers of `speaking` take any `yes` whatever its `from`
    (`speaking_faces` checks `from` only for a still face): there it is a
    face seen speaking, so a TV's line heard while the owner sits alone at
    the desk reads as the owner's, unless the veto below says no. A `yes` is
    `no` (reason `asd_veto`) when the face's Light-ASD reads since the line
    began average under -1.75 over all their frames
    (`asd::Verdicts::running_mean`; for the one near face, every passing id's
    reads, so a track found again mid-line keeps the line's mean); a face
    with no read yet is not vetoed. Light-ASD's own verdict is not used while
    it is on. With it on, every frame of a near face goes to Light-ASD's crop
    thread (a read without the voice's sound asks pai-npu nothing), so a
    line's first second can be read at once: the thread decodes frames and
    reads seconds only for a line ("Only for a line", under Light-ASD
    below). Without a readable `voice/activity`
    and without `PAI_EYES_SPEECH_OWN` in force it is dropped, said once,
    and `PAI_EYES_SPEAKING_HEARD`'s reading stands.
    **With `PAI_EYES_SPEAKING_ASD=on` and no read to veto by, it reads as
    without it:** nothing else would stop a TV or a call reading as the one
    face. That is no Light-ASD read started (no head, a part missing; said
    once at start, until the eyes start again), or its reads lost: failing,
    none landing, from the first failed second to the last 30 s apart
    (`asd::READS_LOST_AFTER_US`, counted across lines), a failure being
    pai-npu refusing or failing a read (`asd_visual` or `asd_audio` not
    loaded, its breaker open) or a due second with no sound for it: the
    eyes make the sound whatever the line, so one with none counts. Each
    change is said once, each look read so counted on Light-ASD's minute
    line (`looks without SPAN for no read`), and SPAN reads again from the
    next read that lands. Host tests:
    `with_light_asd_asked_and_no_head_span_reads_as_without_it`,
    `with_the_npu_lacking_light_asd_span_reads_as_without_it_and_counts_it`,
    `a_read_landing_again_brings_span_back`,
    `the_npu_refusing_light_asd_for_half_a_minute_loses_the_reads_until_one_lands`,
    `due_seconds_with_no_sound_for_half_a_minute_lose_the_reads`,
    `a_face_through_a_minute_with_no_sound_reads_the_next_line_without_span`.
    With `PAI_EYES_SPEECH_OWN` too, the line is the union of the voice's
    line and the eyes' own span at each look (`Heard::own_span`), neither
    overwriting the other, and it began at the earlier of the two starts
    that hold the look: the own-VAD re-score's union (`joint_veto.py`'s
    `union_looks`), 87.3 / 8.0 / 6.6 on 9 Dec's quiet run with the
    long-span veto (193 of 221, 26 of 324, 12 of 183) and 90.0 / 8.0 / 6.6
    without (199 of 221). With the voice's parts held to their last mark as
    the lamp holds them, as lamp-vision-evals
    `attention-live-20261209/scripts/mirror_union.py` now scores it, silent
    false is 7.4% (24 of 324) both ways
    ([verification/attention-20261208-10/span](verification/attention-20261208-10/span/README.md)). Host tests:
    `a_look_only_the_voices_line_holds_is_in_the_span`,
    `the_spans_start_is_the_earlier_of_the_two_sources`,
    `both_sources_on_do_not_clobber_each_other`.
    With the eyes' own detector on, the look's own thread reads neither
    `voice/heard` nor `voice/activity`, so `Heard`'s voice line is never fed
    there: with `PAI_EYES_HEARD_ACTIVITY` on, as SPAN's voice line needs, the
    detector's thread, which reads every `voice/activity` mark, keeps the
    voice's lines too (`Spans::voice_line_mark`: each request's from its first
    speech mark to 0.5 s past its last, a pause mark changing nothing, the
    last four kept so a look framed just before a new request's first mark
    is still held by the one before) and joins the newest that holds a look
    with the eyes' own span in `Spans::span_at`, the start `feed_heard` gives
    `Heard::own_span`; with it off, SPAN's line is the eyes' own spans. Before that, the lamp's SPAN line
    was the eyes' own spans alone: on 9 and 10 Dec's quiet monitor runs the
    lamp caught 77-87% of the talk seconds on its own looks (171 of 221 and
    198 of 228), as the mirror with no voice line does (78.3% and 87.3%, 173
    and 199), against 90.0% and 91.7% with it (199 and 209)
    (lamp-vision-evals `attention-next-20261210/scripts/livegap.py`,
    recounted in [verification/attention-20261208-10/span](verification/attention-20261208-10/span/README.md)).
    Host tests: `the_span_line_joins_the_voices_line_from_its_requests_first_mark`,
    `a_look_only_the_voices_line_holds_reaches_spans_line`,
    `with_heard_activity_off_the_voices_line_is_not_joined`,
    `a_look_framed_before_the_next_requests_first_mark_keeps_the_line_before`.
    **Live on lamp-6baf** with #10098's switched-on set, the played set on
    a display in a quiet room, sound from the Mac's speakers, nobody at the
    desk (756 scored seconds): on 10 Dec 22:30, build `9a9aed3f`, talk
    caught 201 of 228 (88.2%), silent read speaking 23 of 332 (6.9%),
    others' talk read speaking 10 of 196 (5.1%); on 11 Dec 05:48, #10147's
    build `62397eb8`, 208 of 228 (91.2%), 23 of 332 (6.9%) and 4 of 196
    (2.0%); today's rule replayed on 22:30's recording 108, 39 and 17
    (47.4%, 11.7%, 8.7%)
    ([verification/attention-live-20261210](verification/attention-live-20261210/README.md),
    [verification/attention-confirm-20261211](verification/attention-confirm-20261211/README.md)).
  - **A new line keeps the face's last veto (`PAI_EYES_ASD_CARRY=on`, with
    `PAI_EYES_SPEAKING_SPAN`; on in the product since #9157's switch-on).** Others' speech
    (a TV, a call on speaker, someone else in the room) pauses and comes
    back as a new line, and a line with no Light-ASD read of its own reads
    the one near face speaking until its first read lands, 1 to 2 s later.
    With it on, while the line has no read of its own, a `yes` is `no`
    (reason `asd_carried_veto`) when the lone face's own reads at its last
    look judged on reads (`asd::Verdicts::evidence`) average under -1.75
    (`SPAN_ASD_VETO`), the newest of them ended at most 8 s before
    (`CARRY_US`: reads that stop let it lapse, however many looks are made)
    and they read at least 2 s of its sound (`CARRY_SOUND_US`, the union of
    their seconds; a short line of the person's own is often vetoed on its
    one second). The evidence goes when the lone face
    changes, a second near face comes or none is near, and when the camera
    closes (`Verdicts::cleared`). The line's own first read then decides as
    before. Re-scored offline on the monitor runs with the lamp's own
    microphone, reads landing 1.0 s after their second (lamp-vision-evals
    `attention-next-20261210/cv/carry-p3.txt`, kept with its runs in
    [verification/attention-20261208-10/carry](verification/attention-20261208-10/carry/README.md)):
    in 9 Dec's quiet room the silent face read
    speaking while others talk 4 of 183 seconds against 12, talk caught 199
    of 221 and the person's silent seconds 24 of 324, both as without it; in
    the two office runs others' talk 16 of 187 and 15 of 178 against 22 and
    17, talk caught 169 and 189 of 222 against 169 and 190; on 10 Dec's quiet run,
    held out, others' talk 5 of 196 against 11, talk caught 208 of 228
    against 209. Without SPAN in force it is said once at start and nothing
    changes. With Light-ASD's reads lost, SPAN reads as without it, so the
    carry cannot act (host test `with_light_asds_reads_lost_the_carry_cannot_act`).
  - **A look waits for Light-ASD's NPU read (`PAI_EYES_ASD_LOOK_WAITS=on`;
    on in the product since #9157's switch-on).** A look due while the NPU thread asks
    pai-npu waits, at most 400 ms past due, the camera's frames read
    meanwhile, instead of running on the CPU. A CPU look ran past the
    camera's four buffers at 25 a second, and frames were lost about once a
    second while a line was heard. The wait stands aside only for legacy
    NPU replies with `looks_first`, reported once
    in the journal: the eyes would hold a look while pai-npu holds
    Light-ASD for it, each waiting on the other (host test
    `look_waits_stands_aside_only_while_lamp_npu_says_looks_first`). The
    wait itself has no host test: it is the camera loop's own; on lamp-6baf on 9 Dec it left 0
    looks on the CPU and the frames at 23.9 a second, against 459 of 3,210
    looks on the CPU and 22.5 a second without it.
  - **Camera reads held off their CPU (`PAI_EYES_CAMERA_READ_RT`; `21`
    in the product since #9157's switch-on, with `LimitRTPRIO=21`).** A camera read
    has 10 ms; one past it fails the camera, closed and opened again about
    5 s later. On lamp-6baf on 9 Dec the failing reads ran 19 to 156 ms in
    dequeue, copy or queue alike (a failed read says its stage and time):
    the main thread, at Nice=10, held off its CPU or waiting in the kernel,
    while pai-voice runs at real-time priority 20. READ_RT (a priority, 1
    to 49) runs each read at `SCHED_FIFO` (`read_rt::ReadRt::around`) and
    the thread's own policy and priority again as it returns or unwinds; the unit's
    `LimitRTPRIO` must allow it; a thread that cannot go back aborts. A
    failed read is some milliseconds raised: the camera crate clears its
    16 MiB buffer twice before returning the error. 8 minutes of the monitor
    clip each, the lamp speaking a test line a minute: 2 stalls off, 0 at
    READ_RT=21, the voice's playback no worse (gaps 1.5 an answer against
    2.0, no underrun or xrun); 19 with the main thread kept on CPUs 6 and 7
    instead, the fast cores pai-name is kept on at Nice=5
    (`deploy/units/pai-name.service`), so that way is not kept. Host tests:
    `read_rt::tests`.
  - **Each frame cut to its faces' rows (always; no switch, #10241).** The
    region decode below, given the whole frame, still entropy-decodes every
    row above the faces' region: Huffman-coded blocks can't be passed over
    unread. The lamp's camera starts a restart interval at every MCU row
    (`DRI` 80 at 1280 x 960 and 40 at 640 x 480, 4:2:2: every one of 48,941
    recorded frames from 2 to 10 Dec with a frame header,
    [verification/eyes-decode-cost-20261211](verification/eyes-decode-cost-20261211/README.md);
    10 Dec's 1,613 at 1280 x 960 and 9 Dec's 20,692 at 640 x 480 were taken
    at 25 a second, the camera's one rate since #10152), and an interval
    decodes with none before it. So the crop thread cuts each frame at its
    RST markers to the rows from the interval at or above the top of the
    rows it decodes to the one holding their bottom (`asd::rows::cut`): at
    its crop, the rows its crops read (`asd::decode_region_cut`, "The
    frame", below); as it comes, for a frame whose header libjpeg can't
    read, the faces' region (`asd::decode_rows_for_faces`). The cut is the
    frame's own header with its height changed, those
    intervals' bytes, their markers numbered from RST0 again as they are
    copied, in a buffer that keeps its room from frame to frame and
    allocates nothing more. It takes room for the whole frame before it
    writes, so it never moves half-way, and is zeroed after every frame's
    decode and again at a clear (`asd::forget_cut`): none of a frame's rows
    stays in it. libjpeg-turbo decodes the cut as below, and its rows are the
    whole frame's, byte for byte, so every crop is the same bytes: its grey is
    one component decoded without the rows around it (a grey frame's, or a
    YCbCr frame's Y when Y is sampled the finest across and down).
    `asd::rows::layout` reads the colours as libjpeg does (a JFIF APP0 is
    YCbCr; else an Adobe APP14's transform, 1 YCbCr and 0 RGB; else the
    component IDs, RGB only for 'R', 'G', 'B'); the camera's frames have
    neither marker, IDs 1, 2, 3 and Y at 2 x 1 (every recorded one). An RGB
    frame's grey is made from G and B too, each upsampled from the rows around
    it, so its cut would differ at the cut's edge (the review's probe of an
    RGB-coded 4:2:0 frame: 55 to 88 pixels), and a colour sampled finer than Y
    would leave Y upsampled the same way: neither is cut. A region that begins
    in the frame's first interval row is decoded from the frame as it is. A
    frame it can't cut (no restart interval, intervals that don't begin at a
    row, progressive or arithmetic coding, colours not YCbCr or grey, Y not
    sampled the finest, markers out of order, a scan cut short, a cut libjpeg
    refuses) is decoded whole-width as before (`asd::decode_for_faces`), said
    in the journal once for each reason (`asd::NotCut`: `a frame not cut to
    its faces' rows (why): decoded whole-width`, or for a frame neither decode
    gives, such as a broken one, `(why): not decoded whole-width either,
    counted undecoded`): a frame the whole-width decode gives is never lost,
    and a broken frame's line never hides another reason. The minute line
    counts the frames cut to their rows (`N by their faces' rows`) and the
    frames decoded whole-width (`N whole-width`), each said only when there
    were some; a frame whose rows begin in the first interval row is in
    neither (`asd::ByRows`). The cut's room is the crop thread's
    (`asd::Cropper`), zeroed after every decode and at a line's end.
    `pai-eyes-replay --asd` decodes as it comes, cut the same way.
    **On lamp-6baf** (14 Dec, base against this build, 5-minute blocks in
    turn, a face at the desk): 87.9% of frames cut to their rows and 0.03%
    decoded whole-width. A decode and crop took the same time, 4.39 ms on base
    and 4.41 ms here (by pair 5.00 to 5.10 and 3.75 to 3.72 ms), and pai-eyes
    used 0.9 points of a core less (40.6% to 39.8%). Light-ASD read alike
    (58.0 and 59.9 seconds a minute). With a face near the desk, the rows above
    it are a small part of the frame, so the Mac's 17-41% does not carry to
    the lamp.
    - **On the Mac** (M1 Max, busy; `asd_rows_bench looks`, each way's best
      of five, the ways in turn; 13 Dec, at this code), the look frames at
      1280 x 960 with a near face of five `--record on` sessions (19,346):
      0.98 to 1.33 ms a whole-width decode, 17% to 41% less time cut to the
      rows (the most where the face is lowest in the picture, 10 Dec's
      monitor run), every decoded region the same bytes and every crop at
      its look's box the same.
    - **9 Dec's capture at 25 a second** (640 x 480, 19,455 frames with a
      face): `asd_rows_bench crops` on 13 Dec, every one of 19,275 crops of
      771 seconds read the same; on 11 Dec, with the cut behind its first
      switch, `pai-eyes-replay --asd` gave 0.46 ms a frame with a face
      whole-width and 0.28 ms cut, every score the same (`scores.jsonl` byte
      for byte, 183 yes).
    - Host tests: `asd::rows::tests` (odd sizes, a grey frame, a 4:2:0
      YCbCr frame cut; progressive, broken, RGB by its IDs or an Adobe
      transform 0, CMYK and Y-not-the-finest frames refused, the RGB, Adobe
      and Y ones decoded as the whole-width decode gives them, and an RGB
      frame's cut shown to differ),
      `asd::tests::a_frame_cut_to_its_faces_rows_gives_the_same_crops`,
      `the_cut_is_the_whole_width_decode_wherever_the_faces_are`,
      `every_frame_the_cut_refuses_comes_out_as_the_whole_width_decode`,
      `a_frames_cut_is_zeroed_after_its_decode`,
      `a_cut_libjpeg_refuses_is_decoded_whole_width`,
      `a_frame_without_row_markers_is_decoded_whole_width_with_why`,
      `each_reason_a_frame_was_not_cut_is_said_once`.
- **The eyes' own speech detector as the line (`PAI_EYES_SPEECH_OWN=on`;
  off unless set, only with `PAI_EYES_SPEAKING_HEARD` in force; on in the
  product since #9157's switch-on, its model named at the path
  `models.json` places it).**
  The line gate above opens on the
  eyes' own spans of speech sound instead of `voice/heard`
  (`own_speech`). Silero VAD v6 (`models/speech/SOURCE.md`, pinned by size
  and SHA-256, at `/opt/pai/eyes/models/silero_vad_16k_op15.onnx` or
  `PAI_EYES_SPEECH_OWN_MODEL`), computed here from the file's own numbers
  (`own_speech::silero`; tract only parses the file), runs on a thread of
  its own on `mic2/audio`, the voice's echo-cancelled 16 kHz in 20 ms blocks, one
  probability per 32 ms window with its state carried. A span opens after 2
  windows in a row at 0.98 or over (64 ms of speech Silero is sure of),
  from 96 ms before the first; a
  pause with no window at 0.05 or over is inside it while it is under
  0.64 s; it ends with its last such window. **The line is these spans or
  the voice's own speech parts** (`voice/activity`'s runs of `speaking`,
  each held 0.5 s past its end), so the eyes' spans fill in talk the
  voice's detector misses. A part going on covers no look past its last
  `speaking` mark and 0.5 s; with no mark for 1 s it ends at its last one,
  and a voice that restarted ends it at once. If `voice/activity` cannot be
  subscribed, that is said once at start and the line is the eyes' spans
  alone. No span starts before reading began again after a break (the
  lamp's own speech, a mute, a hole, a restart): its 96 ms pre-roll never
  reaches into what was not read. Each block is timed by the voice's
  sequence from the smallest publish delay of the last 5 s; a block lost, a
  voice restart or 0.2 s with no sound (a mute, sleep) ends a span at once
  and starts the model afresh, as does a hole the voice's count does not
  show (every block of the last 0.5 s 60 ms or more later than the timing
  has them). No sound is read while no look has been made for 5 s (the
  camera closed) or while the lamp itself speaks (`voice/state`, read at
  most every 100 ms, so up to about the first 0.1 s of the lamp's own
  speech is still read) and 0.3 s after: what is left of its voice after
  the echo canceller opens
  nothing. **Its limit: someone who cuts in while the lamp speaks is not
  read speaking until 0.3 s after the lamp stops.** On the take-a-look
  runs a new line cut the lamp's audible answer 7 times in 141 answers
  (4 Dec) and 17 times in the 48 the rotated journal kept (7 Dec, a
  played slideshow in a busier room). Whether a strong span could be let
  through over the lamp's voice is unmeasured: no microphone recording
  of the lamp speaking exists yet. At each look the spans at its frame's time are the line
  (`own_speech::feed_heard` into `mesh::Heard`): an open span covers its
  start to its end so far and, while its newest window is speech, up to
  0.2 s past that window's end (`GAP_US`, after which the detector's thread
  ends it anyway), so a look asked while the talk goes on is in the line and
  one in a pause is not until the talk comes back. A model or bus that
  cannot be had is said once and the gate reads `voice/heard`, as without
  the switch. The sound is in memory only, at most 160 ms of it at a time
  (the windows waiting for their burst of 4 and the samples not yet in a
  window, in a buffer of 2,560 samples; one 32 ms window before #10240),
  never written, logged or said on
  the bus; the journal says counts once a minute. Why: the voice's line
  detector is made for conversation turns; on 9 Dec's first two monitor
  runs its lines covered 73% and 86% of the played talk (172 and 201 of
  235 s), opened late and missed short or quiet bursts, while the rule with
  the talk itself as its lines caught 95.0% of the speaking seconds (433 of
  456; HEARD_SPAN with the running-mean veto at -1.75). Development numbers
  only, offline; every count is in
  [verification/attention-20261208-10/own-speech](verification/attention-20261208-10/own-speech/README.md).
  **Which sound:** those two figures, the first rounds and the babble figure
  below are from the PLAYED wav standing in for the microphone (9 Dec's
  first two runs kept no microphone; lamp-vision-evals
  `data/attention-own-vad-20261209/`); every held-out figure is from the
  lamp's own microphone. The settings now in force were chosen on the
  lamp's own microphone, mic2 as lamp-6baf recorded it over the three live
  monitor runs that kept it (9 Dec: quiet room 20:45, noisy office 13:34,
  loud office 15:14), Light-ASD reading the same sound, tuned on two and
  tested on the third each way (`lampmic-cv/`), scored as the live
  attention read is, per look (reads landing 1 s late); the settings in
  force are those tuned on the two offices. Held out (each run by the
  settings tuned on the other two, re-scored with Silero restarted after
  each hold and no span before reading began again, `joint-r7/`), alone
  talk seconds caught, alone silent seconds read speaking and TV seconds
  read speaking, with today's veto: quiet room 87.3% (193 of 221), 8.0% (26
  of 324), 6.6% (12 of 183) (the spans alone before: 77.8%, 7.7%, 13.1%,
  172, 25 and 24; the voice's lines alone 78.7%, 6.5%, 12.6%, 174, 21 and
  23); noisy office 69.4% (154 of 222), 3.3% (11 of 329), 11.8% (22 of
  187); loud office 79.7% (177 of 222), 20.1% (65 of 323), 12.4% (22 of
  178). The hold while the lamp speaks is in those numbers: without it the
  quiet room reads 6 more silent seconds speaking (32 of 324). Tuned with
  the spans, Light-ASD's veto (#9827's bars) gains catch with a lower bar
  and no veto on long lines (held out, quiet 90.5%, 8.3%, 9.3%: 200, 27
  and 17) but reads more of the TV as speaking; that setting's remaining
  false seconds in the quiet room are talk edges (17 of 27) and short room
  sounds over before a read lands (6). With office babble mixed in 10 dB
  under the talk (the played wav through a simulated room, the eyes' spans
  alone) the gate stays open and the running-mean veto lets 329 and 328 of
  332 alone silent seconds through on the two runs, about 99% (about 90%
  with the second round's spans). Host tests
  (`own_speech::tests`, `own_speech::silero::tests`; with the model, which
  is not in git, the network against ONNX Runtime and against tract to
  1e-5). On lamp-6baf it was the line of #10098's
  switched-on set in both live runs, through the lamp's microphone with
  nobody at the desk (the rows under "HEARD_SPAN with the Light-ASD
  veto": 201 and 208 of 228 talk seconds caught, 23 of 332 silent ones
  read speaking both times). Its minute lines, 14 a run
  ([22:30's](verification/attention-live-20261210/journal-counters.txt),
  [05:48's](verification/attention-confirm-20261211/journal-counters.txt)):
  38,633 and 38,843 blocks read, none failed, 0 and 1 holes; the model's
  time by the clock on its thread (a wait for a CPU counts too) 71.2 s for
  24,144 windows (772.6 s of sound, 9.2%) and 69.8 s for 24,274 (776.8 s,
  9.0%), 2.59 to 3.46 ms a 32 ms window by minute. A person talking at
  the desk is in no lamp run yet.
  - **Cheaper on the CPU (#10240; always, whenever the detector runs).**
    Read one at a time, a window cost the detector 3.44 ms on lamp-6baf
    (its minute lines, 73,906 windows over four runs of 9-11 Dec, 2.93 to
    3.90 ms by run), about a tenth of a core's time at 31 windows a second,
    mostly a cold call on a waking core: the model itself is about 0.68 M
    multiply-adds. So the detector does two things, from the vision
    builder's study (lamp-vision-evals `data/npu-silero-20261211/`; every
    count in
    [verification/eyes-speech-cost-20261211](verification/eyes-speech-cost-20261211/README.md)):
    - **The gate:** a window under -50 dBFS (10 log10 of its mean square,
      `own_speech::GATE_DBFS`) is not given to the model unless a window it
      read reached 0.05 within the 20 before it (640 ms, `GATE_HOLD_BAR`,
      `GATE_HOLD_WINDOWS`); it counts as probability 0, the model's state
      stays as it was and the next window's context is its last 64 samples;
      a break (the lamp speaking, a lost block, a mute, a hole, a restart)
      ends the hold with the model's state. This is the study's variant
      `g50k20` exactly: on lamp-6baf's microphone it leaves unread 21.7% of
      the windows in the quiet room 20:45 (4571 of 21087), 32.6% and 37.5%
      in 10 and 11 Dec's quiet runs (7877 of 24141, 9080 of 24186) and
      15.5% in the loud office 15:14 (3863 of 24907). Scored as the
      attention read is (alone talk caught, alone silent read speaking, TV
      read speaking, with the voice's parts and today's veto): the quiet
      room unchanged, 193 of 221, 26 of 324, 12 of 183; the loud office 180
      of 222, 60 of 323, 17 of 178, against 177, 56 and 17 with every window
      read.
    - **Quieter talk** (#10240's review; offline, the
      `own_speech_sweep` example and the study's scoring): talk whose
      windows all stay under -50 dBFS never wakes the model, so the four
      recordings were turned down 10, 20 and 30 dB and read gated and with
      every window read at the same level. As recorded, the talk's windows
      are at -18 dBFS RMS, about a person at the lamp's microphone
      (-18 dBFS on lamp 4ace, -33 on a0ae, [duplex-listening](duplex-listening.md)),
      so 10 dB down is a soft-spoken person there and 20 and 30 dB down
      softer or farther still. Against every window read, the gate misses
      7 of 238 spans at full level (1.9% of their seconds), 5 of 243 at
      10 dB down (1.7%), 12 of 231 at 20 dB (4.7%) and 11 of 188 at 30 dB
      (6.6%); of those only one at 20 dB (1.4 s) and five at 30 dB (24.2 s)
      had no window at or over -50 dBFS. The others were read: the model's
      state, kept across the unread windows before them, left them just
      under 0.98. Against the truth, alone talk caught by the eyes' spans
      alone: the quiet room within a second either way (gated 172, 171,
      172 and 170 of 221 at 0, 10, 20 and 30 dB down, against 170, 172,
      171 and 169 with every window read); the loud office within a second
      or better at 0 and 10 dB (176, 176 against 177, 173), and 14 and 17
      seconds fewer at 20 and 30 dB (155 and 144 of 222 against 169 and
      161). A bar of -60 dBFS reads
      every one of those quiet spans but does not win the seconds back
      (152 and 125 in the loud office; 172 and 167 in the quiet room)
      and leaves fewer windows unread (25.5% of all four recordings'
      windows at full level against 26.9%), so the bar stays -50 dBFS.
      The voice's own parts, joined in the line, were not turned down in
      this check.
    - **Bursts of 4** (`BURST_WINDOWS`): the windows wait until 4 have come
      and are read back to back, each into the spans at its own time, and
      each timed as one at a time would time it (from the block its first
      sample came in, though the timing's base moves). The probabilities
      and the spans' times are the same; they are known later: a window's
      probability comes 0 to 96 ms of sound later, at most 100 ms in the
      voice's 20 ms blocks (48 ms on average over a steady stream). On the
      four recordings the 231 spans opened 0 to 100 ms later, 41 to 51 ms
      on average by recording. A break reads the whole windows waiting
      before it (a mute: when it is seen, 0.2 s after the last block). The
      model runs with the spans' lock free, taken for each window's push
      alone, so a look never waits for a burst. Light-ASD's sound
      (`PAI_EYES_ASD_MFCC=own`) is made from each block as it comes, not
      from the windows, and SPAN's veto begins at the span's own start, so
      neither moves. **What moves is the line, both ways:** it opens up to
      100 ms later, and it also lasts up to that much longer into a pause,
      until the pause's first window is read (never past 0.2 s after the
      last speech window, `GAP_US`). In steady talk the newest window read
      is at most 124 ms behind the newest block, inside those 0.2 s, so a
      look mid-talk still reads the line. The 76 ms margin assumes no audio
      jitter and a look at its block's own time, as the host test asks; on
      the lamp a look, made a frame's latency after its frame, asks about
      the frame's capture time, and the newest block may then be up to
      20 ms old, so there the margin is the frame's latency and 56 ms, less
      the audio's jitter. A check at build time keeps a whole burst
      (4 x 32 ms), a 20 ms block and 50 ms for that jitter within `GAP_US`:
      bursts of 5 do not build (230 ms), and bursts of 6 could fall 188 ms
      behind, 208 with the block, and drop such looks. Another keeps the
      gate from leaving a window unread inside an open span: the hold's bar
      is at or under the span's (0.05) and the hold at least as long as the
      pause that ends a span (640 ms), so a span's quiet tail is always
      read and the gate never cuts a span short. Scored with each window's probability coming with its
      burst's last: the quiet room 192 of 221, 24 of 324, 12 of 183 (one
      talk second fewer), the loud office 176 of 222, 55 of 323, 17 of 178;
      with the gate too, as the detector runs, 192, 25 and 12, and 178, 59
      and 17. Under tract one window each 32 ms took 0.56 to 0.65 ms against
      0.43 to 0.46 in fours, 27% less (three runs in an arm64 Linux
      container on the Mac, not a lamp; the Mac's own cores show no saving,
      as they do not sleep).
    - **The network computed here, not under tract** (17 Dec, the vision
      program's CPU goal; always). Under tract a window the model read took
      lamp-9e5f's small cores 1.84 ms (eyesprof2, 17 Dec: 5.75% of a core at
      1,875 windows a minute, the eyes' largest cost after the frames, with
      a face or without; `eyesprof2-1217-1642-summary.txt` in the pre-release
      `lampos-rows-11447`, which holds every file this section's figures come
      from) for about 0.68 M multiply-adds. The 15 Dec port of
      the same graph, a frame at a time, read about 2.7 MB of weights a
      window and saved only 11% on those cores (Cortex-A55), so the weights'
      trips from memory look to be the cost there. `own_speech::silero`
      computes the pinned file's 84-node graph itself, from its own
      initializers (the pin by size and SHA-256 as before; a file whose
      nodes' operations are not the pinned graph's, `silero::GRAPH`, is
      refused at load, so a new Silero with the same weights' names and a
      changed graph is never computed as this one):
      - the STFT as a 256-point FFT in f64 under the file's own window (the
        basis's first row): the file's 258 basis rows are the periodic
        Hann window's DFT to the float's rounding (7.7e-8 at most), and a
        basis further than 1e-6 from it, or with a NaN, is refused at load;
      - each convolution output's taps read once for all the layer's
        frames: about 0.45 MB a window;
      - the LSTM cell's two rows a gate as one row of 256, one gate at a
        time, so its 0.5 MB are one stream from memory: four rows at a time
        read four streams, which the small cores do not fetch ahead: the
        LSTM alone took 1.83 ms a window there four rows at a time in NEON
        and 1.93 four rows at a time in the compiler's eight lanes (as this
        ran before), against 0.36 one row at a time in the compiler's lanes
        (lamp-9e5f's stage bench, 18 Dec 07:00, lamp-vision-evals
        `data/silero-fast-20261217/stages-kit/`; `stages-1218.log`);
      - sums in aarch64's own vector instructions on the lamp (four lanes,
        fused multiply-adds; their loads are `unsafe`, `silero::dots_neon`:
        the compiler's own vectorising gave the small cores two-lane,
        de-interleaving loads), eight lanes elsewhere; a window allocates
        nothing.
      Same weights; a probability differs from tract's by float rounding
      only. On the four monitor runs lamp-6baf's microphone recorded,
      through `own_speech_wav` (lamp-vision-evals
      `data/silero-fast-20261217/compare-out-a55.txt`; `compare-out-a55.txt`
      and `compare-out.txt`): 106,005 windows with
      the gate off (94,321 read by the model, 11,684 held as the lamp
      spoke), and again as the eyes read them; the largest difference
      3.9e-5, no window on the other side of 0.98 or 0.05, the gate reading
      the same windows and every span the same.
      - **Its cost on the lamp** (lamp-9e5f, 18 Dec 08:27, the micro-bench
        `bench-kit/run.sh` with the bench binary it checks, 9da6eadaf3f3;
        lamp-vision-evals `data/silero-fast-20261217/bench-kit/bench3-1218.log`,
        `bench3-1218.log`; CPU p50 a window, each way alone, the eyes running beside it; 4,000
        windows within 3.58e-7 of tract): on a small core (cpu0, Cortex-A55)
        0.823 ms against tract's 1.609 in the eyes' bursts of 4 (49% less)
        and 0.799 against 1.556 back to back; on a big one (cpu6, Cortex-A76)
        0.235 against 0.594 (60% less) and 0.203 against 0.536. Before the
        LSTM went one row at a time it was 2.34 ms on the small core, slower
        than tract (03:31, `silerobench-1218-0331.txt`). With a face at the
        desk, where tract's windows took 2.42 ms a window in the eyes (1,876
        a minute, 7.6 points; `eyesprof2-1217-1750-face-main-lines.txt` and
        `eyesprof2-1217-1750-summary.txt`), the
        bursts' ratio (0.51) leaves about 3.9 points on the small cores. The
        eyes' own A/B with the face clip and a voice
        (`data/silero-fast-20261217/run.sh`) is still owed and comes here
        before the merge.
      Host tests (`own_speech::silero::tests`, in CI: the network against
      the graph written out node by node in f64 with made-up weights and
      the real window's basis, window after window with the state carried,
      to 1e-5; the FFT's magnitudes against the basis's; a basis not the
      windowed DFT, or with a NaN, refused; a graph not the pinned one's
      refused, by `check_graph` and on the load path itself from a made
      ONNX file; a missing or misshapen weight refused); with the model,
      which is not in git, against ONNX Runtime and against tract on the
      same file, both to 1e-5 (`own_speech::tests`, ignored in CI). The
      start line ends "Silero's network is computed here, not under
      tract".
    - **What the journal says:** the start line names the gate and the
      bursts. The minute line adds the windows the gate left unread, those
      the model read and their mean time, the bursts of 4, the time of all
      windows, and windows read whose spans could not be had (a poisoned
      lock: a look panicked). Its own "N windows at X ms each" counts the
      unread windows too, so it falls with the gate: to compare the model's
      own time between builds, use "read by the model at X ms each".
    - This detector reproduces the study: on the four recordings its gate
      reads exactly the windows the study's did, every score above is the
      same, and bursts give the same probabilities bit for bit
      (`npu-silero-20261211/branch-check/`, through the `own_speech_wav`
      example). Host tests (`own_speech::cost_tests`: the study's loop
      window for window; bursts of 4 against the same detector flushed
      after every block, one window at a time; with the model, which is not
      in git, the same bit for bit, ignored in CI). Its lamp check comes
      before the merge: lamp-6baf runs pai-eyes built from #10240's base
      and from its branch in turn, 5 minutes each (lamp-vision-evals
      `data/next-npu-topic-20261212/scripts/10240/`), for pai-eyes' CPU,
      the detector's minute lines and the attention read's own.
- **Light-ASD while a line is heard (`PAI_EYES_SPEAKING_ASD=on`; off unless
  set, only with `PAI_EYES_SPEAKING_HEARD` and `PAI_EYES_SPEECH_OWN` in
  force, whose thread makes its sound; on in the product since #9157's
  switch-on, its head named at the path `models.json` places it).** An audio-visual speaker
  model: whether a face's lips move in time with the sound heard. The camera
  runs at 25 frames a second with 4 buffers whoever reads it
  (`pai_eyes::CAMERA_FPS`, `CAMERA_BUFFERS`, #10152; about 21 a second
  reached pai-control through the eyes' frames socket before #10152,
  sdk/README.md). With it on, a frame that comes
  while no line is heard is only taken from the camera, never decoded for
  this. While the voice hears a line and one or two faces are near, every
  frame gives each a 112 x 112 grey crop, cut as Light-ASD's own
  Columbia_test cuts it (`asd::crop`: padded with 110, a square of 2.8 half
  sizes, OpenCV's bilinear to 224, the middle 112), kept in memory and never
  written (`asd::Ring`).
  - **The frame:** kept as the camera made it until it is cropped (the
    box below, 0.2 s later), then decoded by libjpeg-turbo (`mozjpeg-sys`),
    grey, only where its crops read it (`asd::decode_rows_read`). Across,
    the faces' region: each face's crop region widened by a quarter on each
    side (`asd::faces_region`, `REGION_MARGIN`), cut to whole blocks
    (`jpeg_crop_scanline`). Down, only the rows the crops read: the middle
    half of each crop's square, since the resize to 224 keeps its middle
    112 (`asd::rows_read`). The frame is first cut at its restart markers to
    those rows ("Each frame cut to its faces' rows", above;
    `asd::decode_region_cut`), so the rows above them are never
    entropy-decoded, and none is read below. The looks' boxes come as
    shares of their picture and are scaled to the frame's size by its
    header (`asd::header_size`, `asd::to_pixels`). A crop's pixel outside
    the frame is 110; one inside the frame but outside the faces' region
    takes the region's nearest edge (`asd::crop_rows` holds each row read
    to the region's rows, as the whole region's decode would). So every
    crop is the same bytes as one cut from the faces' whole region decoded
    as the frame came (`asd::decode_for_faces`): on recorded frames, 46,447
    of 46,447 crops of 43,403 frames with a face the same
    (`examples/asd_rows_read_check.rs`;
    [verification/eyes-cpu-cut-20261214](verification/eyes-cpu-cut-20261214/README.md)).
    Decoding the region as it
    came had to cover where the box settles 0.2 s later, so it decoded a
    quarter of a square more on each side and the square's outer half,
    about three times the rows the crop reads. A frame whose header libjpeg
    can't read is decoded as it comes, as before
    (`asd::decode_rows_for_faces`). One whose crops' rows libjpeg won't give
    is decoded at its crop as it would have been as it came, in its faces'
    whole region, counted in the minute line (`N in their faces' whole
    region`) and its reason said once; zune-jpeg's whole decode is the
    fallback if libjpeg fails there too; libjpeg's errors are caught as
    panics, never its exit. The minute line's `ms a decode and crop` is the
    decode's time per decode, the frames dropped while they waited (a clear,
    a line's end, no line) not among them.
  - **Only for a line (`asd::Cropper::lazy`, always; #10784).** With SPAN,
    every frame of a near face comes to the crop thread, but only the
    seconds SPAN's veto and CARRY read are ever read: those that end after
    the line began (`asd::Verdicts::running_mean` and `evidence` take reads
    from the line's start). So each frame carries the line it is in as the
    eyes know it when it comes (`asd::Job::line`: the start of the span
    covering it, `own_speech::Shared::span_at`, the same span the looks'
    SPAN reads). Its box is settled as before, 5 frames later; then, while
    no line wants it, the frame waits as the camera made it and is let go
    undecoded once it is 1.5 s older than the newest frame come to the crop
    thread (`asd::LAZY_HOLD_US`); with no frame coming (a camera stall), the
    crops' own 2 s age (`RING_US`, checked every 200 ms) lets it go. A face's second is read
    when a line began before its end and the newest frame that came with
    that line is at most a second before its end (`asd::LINE_TAIL_US`, so a
    line's last looks still get their reads). Its frames are decoded then,
    in order, as each would have been decoded as it was cropped. A second
    that came due before its line was known (the eyes' own spans are found
    224 ms after they begin, p50, at most 272 ms, on three monitor runs'
    `mic2.wav`; the crop thread is 0.2 s behind the camera) is read late,
    as soon as the line is known (`asd::Cropper::line`). A second whose
    frames were already let go is not read rather than read short of frames,
    counted, however long before its line was found it came due (each face's
    unread seconds are remembered 10 s, `asd::SKIPPED_KEPT_US`). Without
    SPAN, a frame comes only while a line is heard and every
    second is read, as before (`Job::line` `Some(0)`). The replay and the
    tests' one-thread reader (`asd::Reader`) read every second, as before.
    **Every second read is the same bytes as without this**, and none a line
    wants is missed: on recorded frames (the 25-a-second capture and seven
    sessions' look frames, a seeded schedule of lines each found up to 272 ms
    late), every one of the 678 seconds the looks' spans can use read (and
    912 of the 912 the read's own rule wants), each the same 25 crops and 100
    MFCC frames, none extra, and pai-voice's own read hashed the same; 35%
    fewer decodes with 41% of the time on a line; with short lines close
    together, 744 of 744
    ([verification/eyes-asd-lazy-20261215](verification/eyes-asd-lazy-20261215/README.md)).
    The seconds no line reads, and their frames, are never decoded. A line's
    first read is about as soon as before (p50 1 ms, at most 116 ms later at
    lamp-9e5f's 1.27 ms a decode and crop: the frames waiting are decoded when
    the line begins), and no reply waits for it. That figure is modelled, the
    recorded frames' lines and decodes at the lamp's decode time. Measured on
    lamp-9e5f (16 Dec, the second run below), the longest catch-up took 20
    frames in 60.3 ms, 3.0 ms a frame, about twice the modelled decode: the
    recorded frames' worst line (2 frames later, 28 decoded) would be about
    165 ms at that. That is past the crop thread's queue of 4 frames (160 ms,
    `asd::QUEUE`), so in such a line a camera frame can be dropped while the
    catch-up runs, counted in the minute line's `dropped`, never waited for;
    both lamp runs below counted 0 dropped. The catch-up runs on the crop
    thread, never on the eyes' look loop or the voice. The minute line ends
    with `N frames not decoded for no line, N seconds read late as their line
    began, N let go, the longest catch-up N frames in N ms` (the minute's
    longest: the frames it decoded and how long it took). **On lamp-9e5f**
    (16 Dec, main's pai-eyes at 7feece2914 against this one, two pairs of
    5-minute blocks with the muted face clip; the run files are the PR's
    pre-release asset `lampos-rows-10784`, each figure's file named in
    [the verification README](verification/eyes-asd-lazy-20261215/README.md)):
    8 of 8 bars; pai-eyes 3.6 points of a core lower (36.5 to 32.9, the
    median of each build's 60 samples, both blocks together; by pair 36.1
    to 31.4 and 37.5 to 34.2, whose mean is 4.0 lower); 6,099 of 11,838
    frames (52%) not decoded for no line; 0 seconds let go, 0 undecoded, 0
    dropped; 1.27 ms a decode and crop on both. Again on this build with the
    review's fixes: 8 of 8 bars; pai-eyes 5.4 points lower (30.1 to 24.7;
    by pair 30.9 to 24.9, 29.4 to 24.6); 10,843 of 11,854 frames (91%) not
    decoded for no line; 0 let go, 0 dropped; the longest catch-up 20
    frames in 60.3 ms. No second was read late in either run.
    Light-ASD's `seconds read` a minute now counts only a
    line's seconds, so it falls with the time no one talks; the reads lost
    rule (`asd::READS_LOST_AFTER_US`) counts the failures of those reads,
    across lines as before. Since the seconds between lines are no longer
    read, no read lands between two lines to reset it: two failed seconds 30
    s or more apart, one in each line, mark the reads lost, and SPAN reads as
    without it until the next read lands, about a second into a line.
  - **The crop's resize, a source row at a time** (18 Dec, the vision
    program's CPU goal; always). OpenCV's bilinear in integers, its two passes
    kept apart (`asd::crop_reading`): each source row's pass across is made
    once for all 112 kept columns, and kept while the next output row reads it
    too; each kept column's two source columns are found once a crop. The
    pixel at a time it replaced ran both passes for every output pixel through
    closures and clamps: 2.1 points of a core on lamp-9e5f with a face
    (eyesprof2, 17 Dec, about 1 ms a crop on its small cores;
    `lampos-rows-11481`'s eyesprof2 files). The integers are the same, so the
    crop is the same bytes: `asd::crop_tests` holds both cuts equal from a
    whole grey frame, a region of it, an empty one and a partial decode's
    rows, on seven frame sizes (1280 x 960 to 1 x 1), 68 crops a size for the
    grey frames and 48 for each of three decoded regions, at the frame's
    edges, half and wholly out of it, tiny and larger than the frame. On the
    Mac (`examples/crop_cost.rs`, this thread's CPU time, a made-up frame;
    five rounds of main, branch, branch, main; `lampos-rows-11481`'s
    `crop_cost-abba/`) a crop took 48 to 67% less (25 to 50 us against 49 to
    103). On the lamp (lamp-9e5f, 18 Dec 16:32, the A/B above;
    `lamp-ab/eyes-crops-11481.log` in `lampos-rows-11481`) the asd thread
    took 4.48 to 3.23 points of a core pooled, lower in each pair (4.52 to
    3.15, 4.43 to 3.31).
  - **The box:** a frame is cropped 5 frames (0.2 s) after it came
    (`LOOKAHEAD_FRAMES`), so its box is the median over the 5 frames before
    and after it, and a box held between two looks moves on the straight line
    from the look's own frame time to the next look's (`asd::between`).
    Columbia_test smooths over the whole track; the lamp has 0.2 s of it.
  - **The second read:** 25 slots of 40 ms for the second that ends at the
    newest crop. Slot k holds the frame captured within half a frame (20 ms)
    of the second's start + k × 40 ms, and pairs with the sound of start +
    k × 40 ms to start + (k + 1) × 40 ms: the frame at T with the sound from T
    to T + 40 ms, as Columbia_test pairs them. The slots are centred on the
    frames' times, so a timestamp off by a millisecond or so never moves a
    frame to the next slot. A slot with no frame of its own takes the mean of
    its neighbours (`Ring::second_filled`), at most `MOST_MISSING_FRAMES` (10)
    of 25. The lamp's offset between the camera's capture time and the
    MFCCs' time (`mic2/audio`'s stamps) is not measured.
  - **The read:** each near face once a second (`HOP_US`), on a fixed grid
    from its first crop: a read brought by a late frame (dropped ones before
    it, or its timestamp's jitter) never pushes the later ones later. A face's
    last second of crops goes to pai-npu's `asd_visual`, the same second's
    100 MFCC frames, made here (below), to `asd_audio` (asked once for two
    faces' same second: two faces cropped together fall due on the same
    frame), and the two 25 x 128 embeddings to
    Light-ASD's two GRUs and classifier here on the CPU (`asd::Head`, its
    weights `asd_head_f32.bin`, pinned by SHA-256 to the fine-tune whose
    encoders pai-npu pins, #9821: `asd::HEAD_SHA256`; any other head is
    refused at the start with a journal line, and the hearing's reading
    stands). Each GRU's input projections are made for the second's 25
    frames at once, each weight row read once for all of them, before the
    steps that need the state; every sum runs in eight lanes the compiler
    keeps in vector registers, and a read allocates 11 buffers, not 256. The
    scores are within 1e-6 of the step-by-step code it replaced on the tests
    (3.7e-8 at most on 12 made-up heads of 128) and within 2e-6 on the real
    head's replay of 9 Dec's capture (no verdict changed), and the pinned
    head is still within 1e-5 of PyTorch's (`asd::tests`); on the Mac a read
    took 1.4 ms against 3.3 to 3.4 ms, the two in turn (median; the Mac
    busy; verification/eyes-asd-head-mfcc-20261215). A frame read twice (two
    reads a little less than a second apart) scores the mean of its two
    reads (`asd::merged`). A
    lone face every half second was measured (the table) and not kept: no
    better at the frames that arrive, twice the NPU's time, and pai-npu takes
    one `asd_audio` a second.
  - **The sound made here (always; its switch, `PAI_EYES_ASD_MFCC=own`,
    on in the product since #9157's switch-on, was removed on 14 Dec with
    the voice's MFCC socket it chose against, which no product part served,
    for the topic rule, #10152).** The MFCCs are made inside pai-eyes
    (`asd::mfcc`), and the read has no other source of sound: so Light-ASD
    needs `PAI_EYES_SPEECH_OWN` in force, and without it is said once at
    start and not started. The speech detector's thread (above) already
    takes every `mic2/audio` block. While the camera is
    open with seeing permitted (from `Asd::seeing`, at each open, to
    `Asd::clear`, at every close, failure or end of permission) and a look
    has been made within 5 s, each block it takes, the lamp speaking too,
    also goes through `asd::mfcc::Filler`, before the detector asks whether
    it is held, and a voice restart starts its timing over before the block
    is even split: preemphasis, 25 ms windows every 10 ms, a 512-point
    FFT (made as a 256-point complex FFT of the window's sample pairs, then
    split: half the work, and the same f32 coefficients on every one of
    82,738 frames of a recording; in f32 it missed python_speech_features'
    own by 1.5e-5, over the test's 1e-5, so it stays f64), 26 mel filters,
    the log, a DCT to 13 and the lifter, the first
    replaced by the log energy, as python_speech_features' `mfcc` with its
    defaults, and as `lamp-eyes-mfcc-standin` made them for every measured
    run with `PAI_MFCC_STANDIN_ALWAYS=on`: its arithmetic in its order (but
    the FFT's, above), a filter summed over its nonzero bins only, so the
    frames are its own on every frame measured (a test holds each
    coefficient within one f32 step of the f64 spectrum's). Each block is
    timed as the stand-in timed it: its count times 20 ms
    after the first block's, plus the smallest publish delay of the last
    5 s; a block lost starts the framing again (no window spans the gap), a
    voice restart the timing too; each frame takes its first sample's time.
    Beyond the stand-in, a hole the voice's count does not show (every
    block of the last 0.5 s 60 ms or more later than the timing has them:
    sound dropped by an overrun) starts the timing and the framing over from
    that block, as the detector's own timing does, instead of timing 5 s of
    frames early by the hole; on the two recordings' own bus stamps it never
    fires. The frames go into the read's own ring (`asd::Sound`, the last
    2 s: the read's second and as much again) as the socket's records went,
    each a record of its own, so nothing after the ring changes; the ASD
    minute line's MFCC records then count single frames, about 6,000 a
    minute while looks are made, where the stand-in's records carried up to
    10 frames each (about a tenth as many). **Closed:** a close, a failure
    or seeing not permitted shuts the ring before `Asd::clear` empties it,
    and the filler checks it under the ring's lock, so the ring stays empty
    until the camera opens again; with the ring shut or no look for 5 s no
    block is framed, and the samples not yet framed and the timing are let
    go. The crop thread copies the sound a frame needs out of the ring and
    lets go of its lock before it crops (the copy emptied after), so the
    detector's thread never waits on a crop. Bounded: under a window and a
    block of samples, the blocks they came in, 5 s of publish delays and
    the ring, all grown in the first seconds, after which a block allocates
    nothing (`tests/asd_mfcc_alloc.rs` counts every allocation over 10 s of
    blocks: none). In memory only, never written, logged or said on the
    bus; the detector's minute line (`the eyes' own MFCCs, last minute:`,
    `PAI_EYES_ASD_MFCC=own, last minute:` before 14 Dec) says the blocks,
    the frames, the mean and longest time a block took, and the holes.
    **Equivalence:** python_speech_features' own MFCCs of a made-up 0.5 s
    (a triangle chirp, two tones in noise, silence, a triangle clipped at
    full scale, loud noise; `tests/fixtures/asd_mfcc/`, numbers only, with
    the script that makes them) within 1e-5: 1.9e-6 at most. Off the tree,
    1ad1a45e6b's stand-in against this, with looks on, over the two
    microphone recordings kept from 10 Dec's monitor runs (quiet
    `run-20261210-062055` and noisy `run-20261210-102755`, 848 s each, kept
    off git) with their blocks on their own bus stamps (`mic2-clock.json`):
    84,792 and 84,782 frames, every time, ring and coefficient identical
    (largest difference 0), no hole. **Cost** on the Mac (M1 Max, busy with
    other builds, load about 37, best of three over both recordings on
    their bus stamps): about 500 µs of work a second of sound, the gate and
    the hole check in, against about 895 µs for 1ad1a45e6b's stand-in's
    framing and MFCCs alone, before its bus read, socket and the eyes'
    parsing; the longest block 94 µs on the quietest run. By the
    Mac-to-lamp scale (×7) about 0.35% of a lamp core. **On lamp-6baf**,
    live with #10098's switched-on set and the stand-in gone
    (`mfcc stand-in: none` at the start of
    [22:30's run](verification/attention-live-20261210/session-start.txt)
    and [05:48's](verification/attention-confirm-20261211/session-start.txt)):
    14 minute lines a run, 83,858 MFCC frames made with no hole (10 Dec
    22:30, build `9a9aed3f`) and 83,866 with 1 (11 Dec 05:48, #10147's
    build `62397eb8`); the ASD minute lines' MFCC records 83,916 and
    83,920, 5,918 to 6,006 a minute, one a frame, with no fallback for no
    sound; about 235 µs a block on average in each (216 to 258 µs by
    minute; the longest 16.3 and 11.2 ms), about 1.2% of the time by the
    clock on the detector's thread, above the ×7 estimate
    ([22:30's journal counters](verification/attention-live-20261210/journal-counters.txt),
    [05:48's](verification/attention-confirm-20261211/journal-counters.txt)).
  - **The verdict:** a frame over `ASD_BAR` (0.4, picked on validation only
    for the pinned fine-tune: 75.4% (494 of 655) and 75.1% (538 of 716) of
    the held-out meetings' speaking seconds at 2.6% (67 of 2,535) and 2.4%
    (79 of 3,334) false while a line is heard; bar 0 gave 80.5% (527 of
    655) and 81.7% (585 of 716) at 4.1% (105 of 2,535) and 4.4% (148 of
    3,334); the replay of #9827 at ad7d19da24, before its slots were
    centred, counted in
    [verification/attention-20261208-10/asd](verification/attention-20261208-10/asd/README.md))
    reads speaking; a read with
    half its frames over it is `yes` (reason `asd`), else `no`, and stands
    1.5 s. Its `yes` is a read of the lips against the sound (`from` none),
    so it counts as a face seen talking: it can anchor
    the gaze during an answer, as a mesh `yes`
    can. It comes 0.2 s after the frames it judges. Without a verdict
    (outside lines, no sound for it, too few frames, pai-npu failing,
    each counted every minute), `PAI_EYES_SPEAKING_HEARD`'s reading decides.
  - **Two threads, neither waited for:** the look loop hands each frame to
    the crop thread (`asd`), a frame it has no room for dropped and counted;
    the crop thread decodes and crops and hands each due second to the NPU's
    thread (`asd-npu`) through a queue of one per face (`ASK_QUEUE`, 2), a
    second due while that is full skipped and counted. A slow NPU never stops
    the crops. A second waiting in that queue goes by its oldest crop's age
    like any crop: the crop thread drops it on every frame and every 200 ms
    once that crop is past 2 s, the NPU's thread on taking it, and a clear
    empties the queue at once, not after the ask at pai-npu ends
    (`asd::AskQueue`). Before each of its two asks the NPU's thread checks
    again that no clear came since the second was read and that its oldest
    crop is not past 2 s (`asd::may_ask`), and checks once more after
    connecting to pai-npu, its bytes already built, just before the first
    byte is written (`npu::Failure::Withdrawn`, which leaves the breaker as
    it was): a close while `asd_audio` is asked sends none of that second's
    crops to `asd_visual` after it. What is left: a clear that lands between
    that last check and the write (a few microseconds) still sends that one
    ask, and a second already at pai-npu keeps its crops until pai-npu
    answers, at most its 1.2 s wait (`npu::asd::WAIT`) past the last check,
    so a crop at pai-npu is held at most about 3.2 s, none waiting more than
    about 2.2 s.
  - **What it keeps:** crops and MFCCs, in memory only, and the frames
    waiting for their crop: each a whole camera frame as the camera made it
    (its JPEG, colour; not the faces' grey region): the lookahead's 5, and
    while no line wants them, those of the last 1.5 s (`asd::LAZY_HOLD_US`,
    about 37 more, let go undecoded after it), the same 2 s age and clears
    as a crop, so none is held more than about 2.2 s. About 42 frames are
    about 5.7 MB at the camera's median 136 KB a frame (the eyes'
    recordings, above; an estimate, not measured on the lamp). Each crop and MFCC goes by its own
    age once 2 s have passed since it was captured (`RING_US`), whatever came
    after it: the crop thread checks on every frame and every 200 ms when
    none comes (`IDLE_CHECK_US`), so none is held more than about 2.2 s
    (the second being asked of pai-npu, above, the one exception), and
    a line's last crops and MFCCs go 2 s after they were taken. The camera
    closing, seeing not permitted or the camera failing clears them at once
    (`Asd::clear`): every frame queued or waiting, every second waiting for
    the NPU's thread, every crop, sound and verdict, and nothing from before
    is decoded, cropped or asked of pai-npu after it returns, save the one
    frame being decoded as it returns and the one ask whose last check came
    just before it. A line's catch-up ("Only for a line") checks for a clear
    before each frame it decodes (`asd::Cropper::with_generation`), and the
    frame cropped after the catch-up checks again, so a clear never lets the
    frames waiting for a line, or the one cropped after them, be decoded
    after it.

  **Development numbers,** offline, the lamp's own code
  (`pai-eyes-replay --asd`, its encoders by tract), on AMI's held-out meeting
  (IS1009a, four close-ups: 287 talk and 1,041 silent two-second
  stretches), by `asd_eval.py` at W 1 s, caught / false in %, with the AVA
  weights (before the fine-tune and its bar of 0.4). Every cell's counts are
  in [verification/attention-20261208-10/asd](verification/attention-20261208-10/asd/README.md)
  (`ava-table-counts.txt`):

  | The read | Bar 0 | Bar −0.1 | Bar −0.2 |
  |---|---|---|---|
  | #9796's rule | 75.6 / 16.7 | | |
  | Looks' boxes held, the past's 13, a read a second (#9827's first) | 85.0 / 1.5 | 88.5 / 2.9 | 92.7 / 4.3 |
  | + the lookahead and the boxes moved between looks | 88.9 / 2.0 | 92.7 / 3.2 | 93.7 / 4.6 |
  | + a lone face read every half second | 88.5 / 0.9 | 90.9 / 1.6 | 94.4 / 3.1 |
  | Boxes from YuNet on every frame, the lookahead, a read a second | 88.2 / 0.9 | 91.6 / 1.8 | 94.1 / 2.6 |
  | One frame in two (12.5 a second) | 80.8 / 1.1 | 83.3 / 2.1 | 86.4 / 3.0 |
  | Columbia_test's slots, a read a second, all 25 frames arriving | 89.2 / 2.2 | 91.6 / 2.8 | 93.4 / 4.9 |
  | **The same, 21 of 25 arriving, the rest filled (#9827 at ad7d19da24)** | **86.8 / 1.2** | **88.9 / 2.7** | **91.3 / 4.2** |
  | 21 arriving, a lone face every half second | 83.6 / 1.0 | 87.1 / 1.4 | 90.2 / 3.1 |
  | The offline study (ASD.md: 1, 2 and 4 s chunks averaged) | 90.6 / 1.0 | | 95.8 / 2.0 |

  The rows above Columbia_test's slots paired each frame with the 40 ms of
  sound before it and had every frame. Detection on every frame isn't
  needed: moving the looks' boxes does as well, without its NPU time. 12.5
  frames a second loses 8 points (255 to 232 of 287 stretches at bar 0).
  The 4 missing of 25 move the scores down more than they lose: at equal
  false the two read alike (all 25 at bar 0.1: 86.1 / 1.1, 247 and 11). A
  listener's false reads at bar 0: 1.6% (13 of 801). The row marked with
  #9827's ad7d19da24 is the replay before #9827 centred its slots on the
  frames (9c24357052); the merged read was not scored on its own.

  **Cost while a line is heard,** a 1280 x 960 MJPEG frame on the Mac:
  zune-jpeg's whole grey decode 2.9 ms; libjpeg-turbo's whole frame 2.65 ms;
  a face's region with its margin (640 x 640) 1.74 ms; two faces' span
  (1120 x 640) 1.87 ms. Entropy decoding reads every block above the region's
  bottom whichever region is asked for, so the region saves about 40%, not
  more when given the whole frame (each frame is cut to the faces' rows
  first, above, so the rows above the region are left out); DCT scaling
  saves little on top. The NPU: about 0.30 s a second for one face, 0.58 s
  for two.
  Without `PAI_EYES_SPEAKING_SPAN`, nothing is decoded for it while no line
  is heard; the camera's 25 frames a second are only taken. With SPAN on,
  every frame of a near face was decoded and cropped, line or not, until
  "Only for a line" (#10784): now only the frames a line's seconds read.

  **Only the rows the crops read** (`asd::decode_rows_read`, 14 Dec, #10543).
  Cutting the rows above the faces' region at the restart markers alone saved
  no decode time on lamp-6baf (4.39 against 4.41 ms, "Each frame cut to its
  faces' rows", above): a face near the lamp sits high and fills much of the
  picture, so its region began near the top, and its rows below the face
  (the margin, and the outer half of the crop's square) were most of the
  work. Decoding at the crop, in the rows the crops read, the frame cut at
  the markers to those rows, leaves out both. On the Mac
  ([verification/eyes-cpu-cut-20261214](verification/eyes-cpu-cut-20261214/README.md):
  `asd_rows_read_check` at `dde7cf56d6`, pai-voice's decode as the frame
  comes against this one on the same frames, the Mac busy, so the ratio is
  the figure): 9 Dec's 25-a-second capture (640 x 480), 0.451 to 0.107 ms a
  frame (76% less); the look frames of seven recordings, 63% to 77% less;
  46,447 of 46,447 crops the same over 43,403 frames with a face; of 43,362
  decodes at a crop, 43,359 cut at the markers, 3 whole-width, none in the
  faces' whole region. Reading a frame's header as it comes: 1 to 6 us. On
  lamp-6baf, the stacked head with the markers' cut (`dde7cf56d6`, #10241
  and #10543; the lamp ROW on #10543, c7691036441), pair 1 (pair 2 void:
  nobody near in its base block): a decode 3.25 to 1.30 ms, pai-eyes 38.5%
  to 32.4% of a core.

  **Measured on lamp-6baf** (10 Dec, 22:30, the quiet monitor run behind
  #10098's first ROW, with that switch-on's set: this switch with
  `PAI_EYES_SPEAKING_SPAN`, `PAI_EYES_SPEECH_OWN`, `PAI_EYES_ASD_MFCC=own`
  (its switch since removed, its sound always made here),
  `PAI_EYES_ASD_CARRY` and `PAI_EYES_ASD_LOOK_WAITS`; pai-eyes' CPU time
  sampled every 2 s): 41.1% of a core while a person's close-up played in
  front of the lamp, talking or silent (278 samples; p90 47.3%), 43.2% while
  the TV steps played (98 samples) and 16.5% with no face (14 samples)
  ([verification/attention-20261208-10/cost](verification/attention-20261208-10/cost/README.md)).
  11 Dec 05:48's confirming run, #10147's build `62397eb8` with the same
  set, measured 41.4% (278 samples), 42.6% (97) and 15.4% (14)
  ([verification/attention-confirm-20261211](verification/attention-confirm-20261211/README.md)).
  These replace the Mac-to-lamp estimate (×7: about 26% of a core for the
  decode at 21 frames a second, 32% with the looks that fall to the CPU
  while pai-npu reads, about 49% in all while someone talks). Both runs
  faced the played set on a display; a dim room's exposure at 25 a second
  is not measured on a lamp.

  **The switch's cost against the NPU goal.** The NPU goal (#8964, #9674)
  is pai-eyes at 20% of a core or less at the desk, measured with nobody
  talking: about 17% with #9750's skip, and 16.5% and 15.4% with no face
  in the runs above. With a face near, they measured 41-43% of a core,
  about twice that goal's 20%. Both had `PAI_EYES_SPEAKING_SPAN` on, which
  then decoded every frame of a near face, line or not (now only for a line,
  "Only for a line", #10784): with it, the goal was met
  only with no face near; with this switch off it is met. Without SPAN the
  read decodes only while a line is heard, which no lamp run has measured.
  Bringing the read under it needs the decode off the CPU (the A733's video
  engine, not used yet).

  Host tests (`asd::tests`, `npu::asd::tests`; among them a 300 ms NPU that
  drops no frame, two faces both read every second, a camera close while a
  read is at the NPU, a timestamp's jitter that keeps each frame in its slot,
  and crops and MFCCs gone 2 s after they were taken). **On lamp-6baf**,
  live with #10098's switched-on set (10 Dec 22:30, build `9a9aed3f`;
  11 Dec 05:48, #10147's build `62397eb8`;
  [22:30's journal counters](verification/attention-live-20261210/journal-counters.txt),
  [05:48's](verification/attention-confirm-20261211/journal-counters.txt)):
  Light-ASD read 767 seconds in 14 minute lines in each run, 54 to 60 a
  minute after the first minute's 30; none skipped while the NPU was busy,
  none cleared or aged, no fallback for no sound or the NPU, and 0 and 4
  for too few frames; 19,335 and 19,305 frames cropped, none dropped, 4
  and 2 undecoded; 2,544 of 2,548 and 2,547 of 2,550 looks on the NPU (4
  and 3 fell to the CPU, told busy, once at the rate limit). On 11 Dec
  00:02's product paths it read 287 seconds in 5 minute lines (49, 59, 60,
  59, 60;
  [journal-counters-main.txt](verification/attention-live-20261210/product-path-20261211/journal-counters-main.txt)).
  With SPAN on its own verdict is not used: live, it decides through
  SPAN's veto (the rows under "HEARD_SPAN with the Light-ASD veto"), and
  the verdict figures above are offline.
- **The pace:** the eyes look every 250 ms while they follow a face, up to
  350 ms on the 10 fps camera, so 2 s holds 5 to 8 looks.
- **How fast it answers** (looks every 250 to 350 ms): `yes` on the first
  look after talking starts (0.06 to 0.18 s), and held 1.3 to 1.8 s after
  it stops, the 2 s window emptying.

**What it rests on, and what it can't do.** YuNet has no lip points, so
only the corners carry the mouth: they move in as the jaw opens and in or
out as the lips round. #730 showed why pixel differences in the mouth box
fail (head motion and camera noise were as large as the lips at 1 m, five
runs on lamp-52e6). Tested offline only. The synthetic faces are five
points of a head in millimetres, seen every 250 to 350 ms at random. The
mouth is no pure tone: syllables at 3 to 6.5 Hz, louder and softer, lips
rounding near 3 Hz. At 60 px between the eyes and 0.3 px of jitter, each of
these is right in at least 90% of looks: still; nodding 12 degrees; the
same nod at a 20 degree tilt; turning 20 degrees side to side; coming
closer while drifting; talking; talking while turning 10 degrees, nodding
5 and drifting. A face too small, turned 55 degrees or jittering 5 px is
`unknown`. Talking while turning 20 and nodding 10 at once reads `yes` in
only about half its looks, since a turned head's nod tips the eye line.

The eye-distance division is what keeps a face coming closer from reading
as speaking. With a fixed divisor in the same units, that test fails (`no`
in 0% of looks), and so does turning (47%). The still and nodding faces
pass either way.

The margin is the marks' jitter against the face's size (`cargo test -p
pai-eyes speaking::tests::margins -- --nocapture` asserts it; share of
looks right, still / talking):

| Looks every | Jitter | Eyes 24 px | 30 px | 40 px | 60 px |
|---|---|---|---|---|---|
| 250–350 ms | 0.3 px | 0.46 / 0.55 | 0.86 / 0.94 | 0.90 / 0.96 | 0.97 / 0.98 |
| 250–350 ms | 0.5 px | 0.27 / 0.45 | 0.66 / 0.80 | 0.79 / 0.92 | 0.90 / 0.95 |
| 250–350 ms | 1 px | 0.01 / 0.24 | 0.15 / 0.41 | 0.33 / 0.57 | 0.66 / 0.80 |
| 500–600 ms | 0.3 to 1 px | `unknown` | `unknown` | `unknown` | `unknown` |

A face at 1 m fills about 25 pixels of mouth in the detector's 320-wide
picture, so its eyes are about 27 pixels apart. On this model, that is too
small at any jitter. The signal holds only for a near face (60 px, about
0.45 m) with steady marks. **What a lamp
still has to show,** numbers only: YuNet's corner jitter on a still face at
0.5 and 1 m, and the score for a person silent, talking, nodding and
turning. If 1 m matters, the next step is a landmark model with inner-lip
points run on the tracked face box, as #720's comments propose. Its model
is chosen and converted (Face Mesh V2, `models/mouth/SOURCE.md`).

**Measuring the mouth with Face Mesh V2 (`--mouth-model PATH`, none unless
given, #720).** Install places the pinned model at
`/opt/pai/eyes/models/face_mesh_v2.onnx` (`deploy/product/models.json`),
and the product's unit passes it, for Blendshape V2 (#2799), whose mesh
runs on the look as with it alone, one mesh a look whose points a
Blendshape V2 read due on that face takes (above). The largest face in each look is cut out of the
same 320 by 240 look: its box, widened by a quarter on every side and
turned so the eyes are level, made 256 pixels square (`src/mesh.rs`).
With `PAI_EYES_MOUTH_FULL_LOOK=on` and `--full-look` (the product's 1280
by 960) it is cut from the frame at its own size instead
(`mesh::crop_full`). The switch stays off in the product (#3764, closed):
on lamp-52e6 (27 Oct) a real person sitting silent at the desk read 31
`yes` of 372 looks, and one off-camera line was filed as theirs (a false
`yes` gives a silent known person another's line, #3679). Lips against the
room's level (`ears/level`) did not tell a face's own voice from another's
either: a look with a moving mouth to mesh takes about 0.4 to 0.5 s there,
so the eyes reach about 2 looks a second with a talking face (asked for 10,
with the full frame or the 320 crop alike), too few for the lips' rhythm.
Who a line belongs to rests on the voice's own evidence instead. The detector's box and marks are
scaled back to the frame's pixels, as the known hold does for a
print (`who::align_full`), and the frame is the one the look's picture was
shrunk from, kept for the look, never a second decode. On lamp-52e6 a face
seated at the desk, about 1 m away, has a box 0.20 to 0.25 of the height,
48 to 60 of the picture's rows, its eyes 18 to 24 pixels apart: from the
picture every look was `unknown` (`small`) and the voice never saw who
spoke; from the frame the mesh sees four times as many pixels. A Blendshape
V2 read takes the same look's points, or the same full-frame crop for
another face: its points are in the 256-square crop's pixels and turned back
by the eye line's angle, whatever the crop was cut from.
The mesh reads it under tract, and with `--mouth-diagnostics on` (never in
the product: it is a line a look, up to four a second) the journal says
`pai-eyes: mouth open 0.0123 eyes 31 px (124 px meshed) mesh 84 ms`. That
is the inner lips' gap (points 13 and 14) over the face's height (10 to
152), the eye distance in detector pixels and in the pixels the mesh's crop
was cut from (the same without the switch), and the time. No picture is kept.

With `PAI_EYES_SPEAKING=on` as well, that face's `speaking` reads the
mesh instead of the corners whenever every look in its 2 s window had the
mesh read: the score is how much `mouth_open` changes from look to look
(root mean square), and `yes` from 0.015 (`MESH_SPEAKING_AT`; 0.012 until
#3699, where on lamp-52e6 a still screen face cut from the 1280 by 960 look
scored at most 0.0123 and a talking one over 0.015 in 237 of 257 looks).
Every other face, and a window with one look the mesh missed, is judged by
the corners as above, with the same `unknown` gates, except that a window
the mesh read on some looks never says `yes` by the corners: their score at
or over 0.02 there is `unknown` (on 52e6 a still face's corners scored 0.08
across such a gap). On a recorded talking face cut as
the lamp sees it (NASA's public-domain interview SVS14704, 320 by 240, 4
looks a second, run through the real `Detector`, `Mesh` and `Mouths`), the
mesh said `yes` in 98% of the talking looks at 26 px between the eyes and
94% at 51 px; the corners said `yes` in 16% at either, where the synthetic
faces gave them 98% at 60 px. The clip has no silent face, so `no` is not
shown there: how far the gap moves on a still, silent face on the lamp's
camera, at 0.5 and 1 m, is the next run.

**Which mouth is meshed.** The speaking read meshes only the largest face
(`mesh::largest_face`). Ties go to the first face in detector order. Other
faces keep their mouth-corner observations.

**Explaining an unknown mouth (`--mouth-diagnostics on`, off by default,
#720).** This is an observation-only CLI option. It requires an already usable
`PAI_BUS=on` and `PAI_EYES_SPEAKING=on`; missing prerequisites fail before
model loading or camera setup. It does not enable a model, change a threshold,
read another frame, or change any `humans/faces/tracked` payload. No installed
unit enables it. Existing look-timing lines remain unchanged.

One `pai-eyes: mouth diagnostic {JSON}` line explains the largest detection
per existing look (normally at most four per second). It uses the same
`Mouths::judge` state transition and gates as publication, not a second scorer.
The fixed record has monotonic `at_us`, `filled` width/height, `face_box_px`
(x, y, width, height), `face_count`, unrounded `eyes_px`,
`window_mean_eyes_px`, `window_looks`, `window_span_us`, `turn_deg`,
`jitter_rad`, `reason`, `mesh_current`, `mesh_window_looks`, `mouth_open`,
`window_reset`, and `speaking` (state, score, optional source). It contains no
track/person ID, name, landmarks, image, audio or transcript. No record is
emitted without a valid largest box or without the already enabled judge. If
that tallest box is clipped to zero area, it does not substitute a smaller face.

Coordinates and the 24 px gate are in **working-detector pixels**, not the
mesh crop's 256-square coordinates, with one exception: with the mouths cut
from the full look (`PAI_EYES_MOUTH_FULL_LOOK=on`),
a window the mesh read on every look holds its mean eye distance to 24 px in
the frame's own pixels (`Mouths::set_mesh_scale`, four a detector pixel at
1280 by 960), since those are the pixels the mesh saw, and
`window_mean_eyes_px` says that value; `eyes_px` stays the detector's. A
window with a look the mesh missed is judged by the corners, on the
detector's marks, so it is gated in the detector's pixels as before. Without
the switch or `--full-look` nothing changes. With
`PAI_EYES_SPEAKING_STEADY=on` a window the mesh read on every look is held
to 16 px instead of 24, in the same pixels; the corners keep 24. `filled` excludes padding; the existing
camera-open line gives capture dimensions. The frame is shrunk uniformly to
fit 320 by 256, never enlarged; a 320 by 240 capture adds sixteen black rows,
without stretching. Mesh crop upsampling does not change `eyes_px`. The box
helps interpret framing but does not prove identity or physical distance.

`reason` names the first returning branch: `invalid_eyes`, `turn_unavailable`,
`turned`, `small`, `outliers`, `too_few_looks`, `jitter`, `few_steady_pairs` (with
`PAI_EYES_SPEAKING_STEADY=on` only), `mesh`, `corners`, or `not_heard` (with
`PAI_EYES_SPEAKING_HEARD=on` only: the window read `yes` but no line was
heard, so it is `no`). With that switch,
`window_looks` and `window_span_us` count the whole window, while
`window_mean_eyes_px` and `mesh_window_looks` count the looks kept, and two
more fields say the look's frame: `frame_age_ms`, how old it was at the look,
and `head`, `moving`, `still` or `unknown` (no joint reading within 160 ms of
its capture, taken as moving); without the switch neither is written. `mesh` and
`corners` identify the scoring path, not necessarily speech. Later unevaluated
metrics are null, including window count/span/mesh count after `invalid_eyes`;
zero is a measured value. `window_reset=true` means this valid look starts a
new window (first sight, a new passing track, or all earlier looks expired).
It does not mean every internal field was reset. An invalid look reports false
and does not fabricate an empty history. `mesh_current` describes this input;
`mesh_window_looks` counts available mesh values in the actual rolling window.

Logging uses the existing nonblocking log relay; records may be dropped under
backpressure. `at_us` is judgement time, not capture time, and missing records
must not be treated as silent faces. Target host overhead is below 1 ms per
look for the decision and formatting, with no added inference/frame read.
The repeatable host-only report is
`cargo test -p pai-eyes --lib mouth_diagnostic_cost_report -- --ignored --nocapture`.
It compares one bounded synthetic stream with diagnostics off/on, including
bus-payload and diagnostic JSON formatting, without a fragile timing assertion.
It excludes inference and journal delivery. One macOS ARM64 host run with
Rust 1.96, unoptimized profile, debug info and incremental compilation off,
measured 14.35 microseconds/look off and 36.33 on over 10,000 looks (about
22 microseconds extra). This meets the host target only; real-device overhead
and capture-to-decision latency remain unmeasured.

**A closing camera waits for the mesh.** With `--mouth-model`, a
`{"camera":false}` that arrives mid-look closes the camera once that look's
mesh is done: up to 85 ms on a big core and 290 ms on a small one under
tract, 33 and 154 under ONNX Runtime.

### Turning to the one it answers (#1810)

With the bus and speaking judge available, [the eyes](../crates/eyes/src/answered.rs)
select a gaze target from the speaking faces when `voice/state` announces
an answer. Without these inputs the body gets the usual largest near face.

- **Who:** each look, the passing ids whose `speaking` read `yes` are kept
  for 10 s, in memory only, and none while an answer is under way; each
  pick starts the count again, so neither the last asker nor someone who
  talked over the last answer counts for the next. As the voice begins an answer (`voice/state`
  turns `speaking` on the bus, read at each look, and no older than 3 s),
  the one face that read `yes` in at least 3 of those looks is the one
  answered, and the journal says `pai-eyes: the answer turns to f3, the
  face seen asking`. Two faces that did, or none, and nothing changes: the
  lamp turns to nobody rather than to the wrong one.
- **Once:** it is picked as the answer begins and kept until the answer
  ends. Someone else talking over the answer does not take it. While that
  face is in view and near (`sight::LEAST_SIZE`), it is the face sent on
  `--body-socket`. While its passing id is not in view (it is out of view,
  or came back under a new id after 1.5 s unseen), nothing is sent, so the
  body keeps its last aim: the largest near face is not taken. An asker
  back under a new id is not turned to again in this answer. A pause inside the turn (`thinking`, as between a filler and the
  answer) keeps it, and the second `speaking` picks nothing again. When the
  voice listens or rests, or says nothing for 3 s, the choice is let go.
- **How it moves:** nothing new in the body. Its gaze ([body.md](body.md))
  takes the face in small corrections with stillness between them, and while
  the lamp speaks it leaves a face within 0.35 across and 0.40 down alone,
  so a head already near the person barely moves. It never searches.
- **Never over a hand:** the body never moves a joint that met resistance
  for a gaze; it is left where it is for the whole ease
  (`a_base_turning_to_a_face_that_meets_a_hand_is_left_where_it_is`).

**What a lamp still has to show:** two people at the lamp, one asking. The
`speaking` it rests on holds only for a near face (above), so the asker sits
within about half a metre. Tested on the host only.

## The camera's frame link for pai-seen (removed)

`pai-seen` reads the camera from `camera/image` since #10393
([seen.md](seen.md), "Where the frames come from"; #10152, "everything over
topics"), in stable builds from 20485. So the eyes' private frame link for it
is gone with its code (`frame_link.rs`, its tests and its bench): the eyes'
`--frame-link` and `--frame-link-boots` (#6543, #6693), the socket they
served at `/run/pai-eyes-frames/camera.frames`, and that folder, which
`pai.conf` made. Both options are now refused like any unknown one, so a
unit from before #10393 no longer starts the eyes. An update writes the
build's own units with its binaries, and a rollback puts both back together. The voice's
camera worker still serves its own frame link (`pai_camera::frames`,
[camera-runtime.md](camera-runtime.md)), which this does not touch.

## Recording looks for measuring (`--record`, scholes-P1)

`--record on` keeps each look's frame and what the eyes made of it, so
vision can be measured against labels and replayed through changed code
([vision-eval.md](vision-eval.md)). A test flag: no file lampOS deploys
passes it, and a test (`nothing_deployed_passes_record`) checks every file
under `deploy/` for the word.

- **Where:** `/var/lib/pai-eyes/record/<start in Unix ms>/`, that place
  only, which a reset wipes: the product's reset plan names the folder,
  and the session's own people file with its siblings (#9325, the
  Reviewer-lead's P2). The `record`
  folder is made owner-only if missing and refused if it is a link or open
  to anyone else. Each start writes a new folder; folders are 0700 and
  files 0600.
- **What:** `frames/NNNNNN.jpg`, each look's frame as the camera made it,
  never decoded for this, and `looks.jsonl`, one line per look: its number,
  the capture time (host monotonic µs and Unix ms), the frame's file, the
  working picture's size, the faces' boxes as fractions of it with the
  detector's score, the near face, a recognition check's likeness to each
  known person by name, the path the check took (`taking`, `found`,
  `rematched`, `held`, `carried`, `away`, `let_go`, `unprinted_sure`,
  `unprinted_unsure`, `cleared`), the name held after the look, whether
  someone was being remembered, `"lifted": true` for a look made from the
  dark picture lifted and `"passed_over": true` for a plain try passed over
  in the dark ("A dark picture"; each left out otherwise), and the count
  dropped so far.
- **Never waits:** a writer thread does the disk work behind a queue of 16;
  a frame or line it cannot take is dropped and counted, and the look goes
  on.
- **Stops by itself** after 90 minutes or 8 GB, or at the first failed
  write, and says why in the journal.
- **People:** a recording's participants are remembered in the people file
  given with `--people`; run it with a file of its own, never the lamp's.

Shown on lamp-6baf in the identity dry run, 2 December 2026: 4,183 looks,
none dropped
([verification/vision-eval-dryrun-lamp-6baf-20261202](verification/vision-eval-dryrun-lamp-6baf-20261202/)).

## The identity decision (`identity.rs`, scholes-P1)

Who is held after a recognition check is one library function,
`pai_eyes::identity::check`, so that a replay of recorded looks runs the
code the lamp runs. It takes the decision's state (the people, the recent
matches, the hold, the takeover and the one known), the check's print and
near face (passing id, detector score, centre across) and the check's time,
and decides as the look loop did: matched, matched again at the lower bar
(T7), a takeover's first look (T4), held through a miss, away (T3), let go,
kept with no print (sure or unsure), or cleared. It reads no clock; it says
its own journal lines in the same order. The loop makes the side effects
from what it returns: the one known (`KnownNow`), the familiar level on the bus, the
faces from photos and the recording's path. What the loop does to the hold
on every look and before a check (`Held::looked`, `Held::saw_near_at`,
`Held::follow`, `Held::follow_near`) is unchanged, in place.

**`PAI_FACE_MISMATCH_LETS_GO=on`** (off unless set, on in the product since 8 Dec; scholes-P1, switches.md):
while a name is held, on any hold (sticky, their own unbroken id, carried,
away), a *clear* print whose likeness to the held person is under
`who::HOLD_LIKENESS` (0.30), with nobody else enrolled matching it, is a
clear mismatch; 3 in a row, with no clear print at or over 0.30 between
them, let the held person go at once (path `mismatched`, written and told
as a let-go). Another enrolled person matching keeps T4's two-look rule. A
print is clear when the detector scored the near face at least 0.80, its
eyes' marks are at least 8 of the picture's pixels apart, it is turned at
most 30 degrees and tilted at most 10, and its box is not cut off by the
picture's edge (`identity::Gate::PRODUCT`, `identity::near`,
`Near::at_edge`); a print not clear neither adds to the run nor ends it,
and is decided as before. The limits come from the replay of the solo
session and the dry run; the live session on lamp-6baf (4 Dec) lowered the
score from 0.87 to 0.80, a printed face scored 0.73 to 0.86 having kept the
name ([vision-eval.md](vision-eval.md), "The mismatch
switch"): tuning data, not yet an exam. Said once at start when on.
The slow rule beside it does not depend on the clear limits: 6 prints in a
row under 0.30 of any score (`Gate::after_any`), with no print at or over
0.30 between them, let go too (path `mismatched_slow`), about 12 s at the
checks' 2 s. It counts only whole faces the detector scored 0.70 or more
(`Gate::least_any_score`): a check with no print, a face cut off by the
picture's edge (on the exam a face cut off at the top gave 16 prints in a
row 0.01 to 0.17 alike) or a fainter one counts neither way. PA's longest
such run was 4 on five recordings; the live session's third fake, missed
by the clear rule at 0.87, ran 13.
Since 7 Dec it counts only a face seen from the front enough: 8 or more
pixels between the eyes and turned at most 45 degrees
(`Gate::least_any_eyes_px`, `Gate::most_any_turned_deg`). A new face away
from the one held (sticky T3, `Held::keeps_away`) counts neither way while
the held face was seen at its place within the last 3 s
(`Gate::away_while_seen_ms`, `Held::seen_within`): two faces in view, the
one held still there. Without these, on lamp-6baf (7 Dec) the owner, working
side-on to the lamp at a monitor with fake faces on it, was let go 12 times
in 20 minutes ([vision-eval.md](vision-eval.md), "The live row, 7
December").

**`PAI_FACE_STRICT_MATCH=on`** (off unless set, on in the product since 8 Dec; switches.md): a check
names someone only at a likeness of 0.45 or more (`identity::STRICT_SAME`,
`identity::Bars::STRICT`), not 0.363, and a miss still like the one held
needs 0.36 (`identity::STRICT_HOLD`): the hold's bar without the sticky
hold (`Held::holds_at`) and PAI_FACE_MISMATCH_LETS_GO's bar
(`identity::Gate::of`). T7's rematch, the sticky hold, the gap's
same-face check, remembering and the faces from photos keep today's
values. Read once at start (`identity::strict_on`) and said in the
journal when on. Checked on the replay of a held-out exam recording
([vision-eval.md](vision-eval.md), "The strict match switch"); not yet on
a lamp.

`pai-eyes-replay` (`src/bin/replay.rs`) runs a recording through the same
steps on a laptop, in the loop's order: decode, detect, the passing ids
(`bus_out::Ids`) and the sitter's judge as `BusOut::saw` keeps them, the
hold's per-look updates, and at each recorded check the print and
`identity::check`; [vision-eval.md](vision-eval.md), "Tools", says how it
is run and how far it agrees with the lamp. For tuning only, the decision's
bars are fields with the product's values by default: `identity::Bars`
(the match, `who::SAME_PERSON`, through `People::who_at`; T7's rematch,
`who::REMATCH_LIKENESS`, through `Recent::rematch_at`) on each check, and
`Held::holds_at` and `Held::sticky_for` (`who::HOLD_LIKENESS`,
`who::STICKY_HOLD`); the look loop passes `Bars::PRODUCT` and builds the
hold as before, so the eyes decide exactly as they did.

## Running it

```text
pai-eyes --lock-directory /home/WORKER/private-camera-locks --usb 01da:5875@3-1.1.4 --model /opt/pai/eyes/face_detection_yunet_2023mar.onnx --body-socket /run/pai-body/gaze.sock
```

Optional inputs here include `--full-look 1280x960` (up to `3264x2448`) and `--mouth-model ABSOLUTE_PATH` (`--sight-file` and `--sight-from-look`, from units before #10152, are taken once and ignored, "What the model sees" above). `--mouth-diagnostics on` observes the enabled speaking judge.
`--usb` is `VENDOR:PRODUCT@TOPOLOGY`, the two numbers as four hex digits; or
`VENDOR:PRODUCT` alone (#2190). `--device` is given only with a port, and
may be left out. Without it, at each open the eyes take the one camera with
those ids, at the port named (#3504) or else on whatever port it is on, its
capture node found by following each `/sys/class/video4linux` node up to its
USB device (`pai_camera::linux::find_camera`), and open it as before, port
checked. None, or two or more (their ports named, so one can be given), is
refused and said once in the journal ("camera 01da:5875 not opened: no
camera with those ids at port 3-1.1.4", say), and tried again every five
seconds; with a port named, a camera at another port is never taken instead.
"camera found at /dev/videoN on port P" is said when it is found, or found
on another port. **The product unit** gives `--usb 01da:5875` with no port
and no `--device` (#4074), and its helper the same ids, no port either
(below; the install test holds both): the camera's port differs by unit, `3-1.1.4` on
lamp-4ace and lamp-52e6 but `3-1.3.4` on lamp-a63e and lamp-dbda, and the
hardware can't change that. Every pai-eyes since 20 Oct (#2190) takes
`--usb` with the ids alone, so an older binary beside this unit opens the
camera too; a second camera with the same ids is refused, never guessed. The per-lamp units (`deploy/units/`, lamp-4ace,
lamp-52e6) still give `--device` with the port, checked at open as before. The
lock directory must be private to the user it runs as. A camera that does not open, or fails, is tried again every five
seconds while permission lasts. A start is given a 2 s budget (`OPEN_BUDGET_US`)
and a close 250 ms, so a camera slow to answer after a close is opened rather
than given up as late (#911). These are budgets the caller checks after each
camera call returns, not time limits: a call blocked in the driver is not
interrupted, and one that returns past the budget is reported as expired. A
close always closes the file, but releases the buffers first only when the
stream stopped cleanly; after a failed or late stop it skips the release and
relies on the close. The eyes do not look at the stop's result. An open can
outlast the 1.5 s permission, or the permission can be taken back while it
blocks: so the permission is checked again as soon as the open returns, and a
camera opened without it is closed at once, before any frame is read, kept or
published. A blocked open is not interrupted; it is closed when it returns.
The voice's grant (`voice/camera_permit`) is heard all the while by a thread
of its own (`crates/eyes/src/permit.rs`), whose subscriber passes over every
datagram not from `pai-voice.service` run as root ("When the camera is
open"). Each yes counts from when the voice gave it, by its header's stamp
on this boot's monotonic clock (`permit::given_at`; from its arrival for a
header that names no such clock), not from when it arrived or the eyes read
it: a yes that waited in a queue has aged all that while, and a renewal that
came early in a long open and was the last one has run out by the time the
open returns, and does not keep the camera open. Each open and each failed one is logged
with how long it took: about 50 ms on lamp-52e6.

To look at one JPEG file without a camera:

```sh
cargo run --release -p pai-eyes --example look -- MODEL.onnx PHOTO.jpg
```

## Verification without a lamp

Host tests, `cargo test -p pai-eyes` (14 passed, 0 failed, on macOS; the 12
before the kept frame also passed under emulated ARM64). They cover: that the
kept file is the newest frame, private, never a second file, left alone by a
frame that is cut, has no tables or is too large, and gone when forgotten or
dropped; a 320 by 240 frame keeps every pixel in
blue, green, red order with the spare rows black, and a larger one is shrunk
to fit; what is not a frame or not a JPEG is refused; a detection becomes a
box where its cell is, and weak, duplicate and senseless detections are
dropped; outputs of another shape are refused; a file that is not the pinned
model is refused; the largest near face is chosen and a small one alone is
not; the datagram's exact text; the command line and the permission message.

By hand, with the real model on a Mac (`look`): a 1920 by 1080 photo of a
person a metre from the camera gave one face, `x` 0.05, `y` -0.43, `size`
0.41, `turned` 0.04; two photos of the lamp in an empty office gave none. A
look took 29 to 38 ms there, a third of it decoding the large JPEG.

Not shown by any of this: how long a look takes on the lamp's processor; what
the lamp's camera sees from its head, how wide, and how well in office light;
whether a face at conversation distance is 15% of that picture, the line
V1 measured between colleagues' faces (8.3 to 13.6%) and its user's (19.2
to 46%) and V2 took on 2026-10-14 without anyone in front of this lamp; how the
detector fares with a face lit from behind, in profile or with glasses, where
the old runtime's notes say it struggles; anything about the camera's lock and
identity check on the lamp itself.
