# The virtual desktop lamp

The `pai-sim` package builds `pai-sim`, a virtual lamp for the desktop.
The real `pai-control` (the protocol door) and
the real `pai-body` (the body's limits, gestures and lease) run as they are;
`pai-sim` stands in for what they touch: the servos, the ring, the voice, the
speaker's volume, the camera, the microphone and the eyes' count of who is in
view. A developer pairs it and drives it with the same paired control protocol as a
real lamp, with no special mode. Design: [simulator-lamp.md](../../docs/simulator-lamp.md).

Linux and macOS (the bus is Unix sockets). Not a replacement for a lamp check: it moves no real servo and
draws no real ring.

## Quick start

For a published kit without a source checkout, use [the native installer](#without-a-build-or-docker).
For a source build, start in the repository root. The Cargo package
`lamp-bridge` produces the executable `pai-bridge`.

```sh
cd os
cargo build --locked -p pai-sim -p pai-body -p pai-control -p pai-skills \
  -p pai-actions -p pai-expression -p lamp-bridge
mkdir -p -m 700 ~/.lampsim
target/debug/pai-sim run ~/.lampsim/b --kit
```

Leave that terminal running. In another terminal with the SDK installed, run

```sh
export ROBOT=127.0.0.1:8765
pai doctor
pai hello
```

Use the port printed at startup if you chose a different kit port.
The SDK uses the loopback bridge without pairing. For the separate paired
control protocol on port 7731, install the [control helper](../tasks/script-helper/README.md)
and run these commands from `os/` in a second terminal.

```sh
BIN=target/debug            # or a folder with pai-sim, pai-body and pai-control
$BIN/pai-sim code ~/.lampsim/b                       # a code and a pin (every grant; --grants a,b for fewer)
python -m lampos.cli pair CODE --pin PIN --host 127.0.0.1     # the virtual page uses this pairing protocol
# then drive it as any lamp: lamp.gesture("nod"), lamp.light(...), lamp.say(...), look/joints under lamp.lease("body")
$BIN/pai-sim people 1 ~/.lampsim/b                   # someone in view; `hear`, `hand`, `touch`, `air` below
```

`pai-sim --help` lists every command.

## Without a build or Docker

The installer runs a published bundle. Older bundles contain `lamp-sim`
and read `LAMP_` settings. The source commands below use `pai-sim` and
`PAI_` settings. Keep the archive names and flags printed by the installer.

Use Apple silicon or x86-64 Linux for Physical Skills. On Intel Macs, use a supported
computer or a real lamp. The smaller `pai sim` can check a skill folder but cannot run it.

On a minimal Debian 12 system, install `curl`, `ca-certificates` and `libasound2` first.
Ubuntu 24.04 calls the sound library `libasound2t64`. Stop any other simulator using
port 8765. Use your normal private home directory. The body refuses to start if
your home is under a shared writable folder such as `/tmp`.

Run this in one terminal and leave it running. Both the release candidate and the
0.1.113 Python kit use the [published 0.1.113rc4 simulator bundle](https://github.com/autonomous-ai/physical-ai/releases/tag/physical-ai-sdk-0.1.113rc4).
The tag below selects the simulator independently of the installed Python version.
It skips the GitHub tag search and verifies the platform archive against its SHA-256.

```sh
curl -fsSL https://raw.githubusercontent.com/autonomous-ai/physical-ai/main/os/tools/native-sim.sh | bash -s -- --from=physical-ai-sdk-0.1.113rc4
```

Wait for the simulator to print the address. In a second terminal with the
[Python kit installed](../../../sdk/README.md#1-set-up), run the `export ROBOT=` line it prints.

```sh
export ROBOT=127.0.0.1:8765
pai hello
```

A nod confirms the connection. You can now [run a skill](../../../sdk/guide/tutorials/skills/01-on-your-lamp.md).
Browser camera and microphone access are optional for these commands. Open the page
the simulator prints only if you want those inputs. For `pai deploy`, use the Python
kit’s `pai sim` instead. This bundle does not host deployed programs.

`bash -s -- --mujoco` runs the lamp's body in MuJoCo (`tools/mujoco`). The first use downloads the world and its model (about 11 MB), `uv`
if there is none, and a Python with pinned, hashed packages (about 40 MB), all under `~/.cache/lampos-sim`; if any of it cannot be had the
lamp starts with its plain body and says so. `camera/jpeg` is then the simulated head camera. Your own camera, turned on in the page, is
shown on the room's front wall while a program is looking (`pai mirror`'s camera pane is one), so the head camera sees you. Where nothing can be drawn, your camera is the lamp's view directly. Drawing needs EGL or
OSMesa on Linux (`libegl1` or `libosmesa6`); without, the physics still runs. On macOS the drawing is not yet tried on
a real Mac (a CI runner, with no GPU, cannot).

CI builds `pai-sim` and its parts for macOS arm64 and Linux x64, packs
the lamp's built-in skills and runs the unpacked kit. Before publication,
[stage the bundles](../../../sdk/RELEASE.md#stage-the-full-virtual-lamp-before-publishing)
on a `physical-ai-sdk-<version>` draft pinned to the same commit on main.
The [bundle workflow](../../../.github/workflows/lampos-sim-bundle.yml) stages
`lamp-sim-linux-x64.tar.gz` and `lamp-sim-macos-arm64.tar.gz` with their
`.sha256` files. A PyPI upload alone does not publish these bundles.

Without `--from`, the script checks up to 20 recent SDK tags, highest version first.
If none has a checksum for this platform, it tries `lampos-kit-0.1.106`. A failed
download or mismatched checksum stops startup. Use the pinned command above if
the GitHub tags API is rate limited.

Linux x86_64 measured on 10 Dec: 76 MB unpacked, 29 MB to download, up with the kit in about 1.1 s
(sdk/tests/native-sim-phonon-2026-12-10.txt). A
bundle you already have: `os/tools/native-sim.sh lamp-sim-linux-x64.tar.gz`.

With a relay key (put `PAI_RELAY_KEY=...` in a `.env` where you start it, or `LAMP_RELAY_KEY=...` for an older bundle) it hears your words and an agent answers; `--full` adds the
MuJoCo body, memory, the policy and real faces on the camera. The terminal stays quiet: all else is in `~/.lampsim/native/sim.log`
(`--verbose` prints it).

It talks with the lamp's own voice, no key needed. The first start fetches the voice (about 65 MB)
into `~/.lampsim/phonon`; until it serves, or if that fails, the stand-in speaks. It plays on this
computer through `paplay`, `aplay` or `ffplay` (macOS: `brew install ffmpeg`), or on the browser
page with `--page-audio`. `PAI_SIM_SPEAKER=silent` (an unattended run) leaves it out;
`PAI_PHONON_VOICE=Name` picks another voice.

## Run it

```sh
cargo build --locked -p pai-sim -p pai-body -p pai-control -p pai-skills -p pai-expression
target/debug/pai-sim run ~/.lampsim/b            # the whole lamp, on 127.0.0.1:7731
target/debug/pai-sim code ~/.lampsim/b           # a pairing code and pin, then pair as for any lamp
```

`DIR` must be private and outside any folder that group or others can write to
(`pai-body` refuses a lock folder under `/tmp`, or under a home made with umask
0002), and short: Unix socket paths hold 103 bytes. Make the parent yourself with
`mkdir -m 700 ~/.lampsim`; `pai-sim run` says which folder is the trouble before it
starts, and, if the body still ends at start, prints its reason (the last line of
`DIR/body.log`), not `null`.

| Flag | What |
|---|---|
| `--bin-dir BIN` | where `pai-body` and `pai-control` are (default: beside `pai-sim`) |
| `--listen ADDR` | the door's address (default `127.0.0.1:7731`) |
| `--kit`, `--kit=PORT` | starts the real `pai-bridge` (it must be in `--bin-dir`), the developer kit's door for `pai` and `import pai`, on 127.0.0.1:8765 or PORT with no pairing: `export ROBOT=127.0.0.1:8765`. Its sockets are links in `DIR/kit-run`, so nothing under `/run` is needed; its `camera/jpeg` takes the stand-in eyes' `camera/image` frames, their folder linked at `DIR/kit-run/pai-eyes-image`. It is given the kit's switch pai-control reads (`--kit-flag DIR/kit-switch/on/developer.conf`, on) and the sim's boot id (`--boot-id`): as on a lamp, `camera/jpeg` reads the camera only while that switch is on and the lamp is not private (`voice/privacy`), and sends a frame only within a second of the ring saying it drew the camera's mark the bridge asks (`light/mark`, `bridge:camera`), which the ring stand-in says for every asker's mark. With `--camera` that mark, like a computer's, opens the host's camera while a kit program reads `camera/jpeg`. It deploys no programs here (any local process could then run code as you). With it, `pai-actions` (if it is in `--bin-dir`) answers `actions/call`, `pai-schedule` (timers and reminders), `pai-expression` (`expression/state`) and `pai-controls` (`controls/state`) run where they are there too, think fast and think slow are stand-ins that answer a fixed line each (no model or agent is asked; think slow's not with `--tasks`), with no camera asked for `camera/jpeg` is `pai sim`'s still test picture (said by the stand-in eyes on `camera/image` twice a second while a kit program reads the camera, and with `--page` while no page holds a camera, and removed the moment it stops: while the kit watches it is the simulated lamp's camera picture for every reader, pai-control's snapshot and stream and the voice's look too), and with no microphone asked for `mic1/audio` is silence (neither opens the host's). `eyes/who` answers as eyes that know nobody, except while `--faces=who` recognises (the kit is then not led to the faces kept). The container starts its own (with the same `--kit-flag`) and does not pass `--kit`; its `eyes/who` is `pai-sim kit-who BUS`, the same stand-in on the bus alone. The lamp says "up" once the door takes a connection, and ends if the bridge ends |
| `pai-sim code DIR [--grants a,b]` | a pairing code; the grants default to every one (body, light, speak, speech, look, hear, sound, skills, air, device, camera, microphone, speaker, notes), so say `--grants` for fewer |
| `--camera=always` | the host camera (ffmpeg) is open for the lamp's whole life, as the eyes' is; the host camera light stays on. `--camera` opens it only while a computer's camera mark is on the ring (a mark seen in the last 1.5 s counts) and keeps it open 10 s after that, so it closes about 10 to 11.5 s after the mark is let go (pai-sim passes pai-control's `--camera-opens-on-demand`, docs/control.md "The camera"): the host camera light means someone is looking; snapshots and streams wait up to 3 s for the first frame |
| (with `--real-voice=second`; `--models DIR`) | the voice's same-voice check, as the product's unit sets it (`PAI_SAME_VOICE_MODEL`, `PAI_SAME_VOICE_FOR=services`, `PAI_JOIN_SAME_VOICE=on`): a line plainly in another voice than the conversation's is no part of it, and one person's cut words join. Its prints stay in the voice's memory and are never written. With one speaker nothing differs from a run without it |
| `--faces[=mouth,seems,who]` | real faces on the lamp's picture, the browser's camera (`--page`; kept on while the page is open; with no picture the stand-in's face stands) or `--camera=always` (the host webcam). On with `--full` (detector and mouths only): the eyes' own YuNet detector (and, by default, Face Mesh V2 for each face's `speaking`; `seems` adds Blendshape V2 on `humans/seems`) say `humans/faces/tracked`, `room/presence` and the presence file in place of the stand-in's one fixed face. Off unless given; the weights are fetched once on first use into `DIR/models` (`--models DIR` or `--faces-models DIR`), from the product's pinned release (`deploy/product/models.json`: size and SHA-256 checked). With no network, or one that stalls (no connection in 15 s, under 1 KB/s for 30 s), the lamp says `--faces is OFF` and why, and runs on with its stand-in face (with `who`, recognition is off too and the real voice is not given eyes). The MuJoCo person has no face on it: a detector finds a face in the head camera's picture only on its wall, which shows the browser's camera. `who` (its own word, never implied) adds the eyes' SFace recogniser and print store and the eyes on the run's bus (`eyes/who`, `eyes/known`), so the real voice's `remember_my_face`, `forget_my_face` and "who is there" work; it needs `--real-voice`, and the prints (128 numbers each, 0600, no picture) are in `DIR/faces/people.json` on your computer only; `pai-sim forget-faces DIR` removes them. Without `who` no picture, print or name is kept; the head does not follow a face yet. The real voice asks the eyes on the bus since #10152 (private calls on `eyes/who`, waits on `eyes/known`), and `who`'s stand-in answers there, taking the developer's own processes (`pai_bus::Writer::same_user`; on a Mac, where no kernel names a caller, by the caller's reply socket: dev-only, `docs/bus.md` "On a developer's machine") |
| `--microphone` | the host microphone (ffmpeg) feeds `mic1/audio` through the microphone feed (`mic_feed.rs`): like a real lamp's microphone, the stream runs from the moment pai-sim starts, one 20 ms block every 20 ms, with a block of silence wherever the device has none yet (it opens late, stutters, or `--page-audio` has no page), so the real voice's capture, which must deliver a block within about 80 ms of its speaker's clock starting, is never left with a hole; a device ahead of the clock loses its oldest blocks (at most 200 ms wait), a block that waited over 200 ms is thrown away, not played as fresh sound, a page that goes (or is replaced) takes its waiting blocks with it, and a clock held up by the host starts again from now instead of bursting; it stays open for the lamp's life, so a macOS microphone indicator stays on; a computer still hears it only through `microphone.stream` and the ring's mark |
| `--controls` | starts the real `pai-controls` beside the lamp (it must be in `--bin-dir` with the others: `cargo build --release -p pai-controls`): it publishes `controls/state` on the lamp's bus, as a real voice's privacy route waits for, on this boot's clock. It runs as on a lamp with no slide (`PAI_PRIVACY_CONTROLS=no-slide`, no pins file): it reads no pin, reports its input as missing and says `no_privacy_slide` on every state (about 50 a second); no button, touch or slide is simulated. Off unless given; it stops with the lamp, and the lamp ends if it ends |
| `--page`, `--page=PORT` | `--page-audio` with the page served by pai-sim (`page.rs`), no Node or ffmpeg: on 127.0.0.1 (8764, or a free port). `tools/native-sim.sh` gives it unless `--no-page`. The link carries the run's token; it is printed once on a terminal (a log gets only the path of `DIR/page.link`, 0600). The websocket wants the token first, every request this server's `Host` and `Origin`. Microphone and camera are on after the browser's own question, speaker after the first click; what is turned off stays off. The camera opens only while a computer or kit program is looking; its pictures (`DIR/sight.jpg`, 0600, said on `camera/image` by the stand-in eyes) go with it. Buttons make people, sounds, touch, air and speech happen. With `--kit`, Mirror is on the same page. With `PAI_SIM_SPEAKER=silent` no sound is sent. With pai-sim's own MuJoCo world (`--mujoco-world`) the camera's pictures go instead to the room's front wall (`DIR/screen-feed.sock`, in memory only), and `camera/jpeg` is the simulated head's; a world that cannot draw says so (`DIR/world.nodraw`), and the page's camera is then the lamp's view, as with no world. |
| `--page-audio` | the BROWSER is the lamp's microphone and speaker, for a laptop or a container with no host microphone (use it instead of `--microphone`; both is refused): pai-sim keeps ONE private socket, `DIR/page-audio.sock` (0600), that the virtual lamp's page (`try.js --page-audio`) uses through its own token-guarded websocket. The page's microphone, as 16 kHz mono S16LE, becomes 20 ms blocks on `mic1/audio` (a page that sends faster than real time is dropped past 200 ms ahead and counted, so a stuck page cannot flood the bus), and the real voice's sound (`--real-voice` then uses `bus:speaker1`, whatever `PAI_SIM_VOICE_SPEAKER` says) goes to the page as 24 kHz blocks, zeros not sent. One page at a time; with none connected the microphone is silent. It gives the lamp's microphone the same rules as any: the SDK's microphone stream and the real voice still hear only through the lamp's own gates. Framing and limits: `crates/sim/src/page_audio.rs`. The real voice itself needs a release build of `pai-voice`, and on Linux systemd (see `--real-voice`) |
| `--real-voice` | starts the real `pai-voice` on its LIVE route with your own Gemini key (see "Your own voice keys"); `--real-voice=second` starts it on its SECOND route (the one a customer lamp runs) with your own DeepSeek, Deepgram and ElevenLabs-or-OpenAI keys; needs `--microphone` (the voice hears the host's microphone on the lamp's bus) or the browser's (`--page`, `--page-audio`), `pai-voice` in `--bin-dir` (`cargo build --release -p pai-voice --features sim-paths`: with `sim-paths` take a look's picture is in the lamp's own `/run`, below; a voice built without it takes every look with the eye shut), and on Linux, systemd (a Mac needs none and runs it only with the browser as microphone and speaker: nothing opens a host microphone on a Mac until the Mac privacy rule is written and read twice, #6811); its speech cache and day tally are in `DIR/voice-state`, kept between runs (on Linux `/usr/bin/systemctl` must exist: pai-voice's start asks it whether the legacy services are idle and refuses without it, so not a container or NixOS) and ALSA. pai-voice starts its workers with an empty environment, so its speaker worker has no `XDG_RUNTIME_DIR`: on a desktop with PipeWire or PulseAudio the `default` ALSA device may not find the sound server and the voice is silent or its speaker faults. `PAI_SIM_VOICE_SPEAKER=hw:CARD,DEV` (or `plughw:CARD,DEV`) names a device that needs no sound server; the default is unchanged. `PAI_SIM_VOICE_SPEAKER=bus:speaker1` puts the voice's sound on the bus instead (`speaker1/play`, pai-voice's `--speaker-device bus:speaker1`, Linux only) and pai-sim plays it on the host through the stand-in's player (`PAI_SIM_SPEAKER=silent` counts it only), with each spoken run said in one line once 1 s passes with no sound (the zero blocks the voice's clock sends between answers are played, never counted) (`the voice's speaker played N ms in N blocks`, and any blocks dropped, missing on the bus or not played); it hands the player at most 100 ms of sound ahead of the clock (blocks past that are dropped and counted), so a cut-in or a privacy stop is played at most 100 ms late (the voice's own queue is 40 ms). The player is started once with pai-sim and kept open for the lamp's life (an idle stream on the host's sound server); after a stall, the blocks past the cap are heard as a hole. While pai-sim runs with the voice, the voice's clock sends zero blocks between answers, so the host's sound output stays busy (a speaker's amplifier stays awake) as long as pai-sim runs; a player that ends in that silence is started again before the next answer. One that ends within 5 s of its start (a sound server that drops the stream) is started again less and less often: 1 s after its start, then 2, 4, 8 s and so on, 60 s at most, with one line (`the voice's speaker's player ended at once; starting it again less and less often (every 60 s at most)`) and none after; a player that played 5 s or more starts that over. A player is never started again during an answer. **`--real-voice` is the voice's Live route, not the route a customer lamp runs (every product lamp answers through its second route); `--real-voice=second` is that route.** It turns `--controls` on. With no key: one line (`no voice key: set main.gemini in ... (or LAMPOS_VOICE_GEMINI_KEY); using the stand-in voice`) and the stand-in as always. pai-voice takes its credential only from a file, so pai-sim keeps ONE private copy of the key for the run, in `$XDG_RUNTIME_DIR/lamp-sim-voice-<lamp>-<hash>/gemini.key` (memory-backed storage; folder 0700, file 0600) beside the `provider.json` that names it, and removes it when the voice or pai-sim ends (a stale one from a killed run goes at the next start); without a private `XDG_RUNTIME_DIR` the copy is on disk in `DIR/voice/keep` until pai-sim ends, and pai-sim says so in one line. The key is never in an argument, the environment pai-voice is given or any output; pai-voice gets only a short list of pai-sim's variables (the login's basics, the locale, the sound-session names, and the proxy and CA names `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`, `NO_PROXY` in both cases and `SSL_CERT_FILE`, `SSL_CERT_DIR`; a proxy URL may carry a password, so it goes to pai-voice only and is never printed) and none of the others. A killed pai-sim: its watcher removes the key's copy within about a second; the copy stays only if the watcher is killed too (then until the next start of the same lamp, or, in memory-backed storage, until you log out). The model defaults to the product's name (`gemini-3.8-live`), which may differ on Google's own API: `LAMPOS_VOICE_GEMINI_MODEL` names another, and the first real run settles it. With the real voice, a person's talk is answered by it, but the SDK's `lamp.say` and the volume ops still go to pai-sim's stand-ins (the volume ops need a socket); the say socket is the REAL voice's own (`PAI_SAY=on` and `PAI_SAY_SOCKET=DIR/say.sock`, as the product unit sets them), so a computer's `lamp.say` is spoken by the real voice (the relay speech, played where the speaker is), and pai-sim's stand-in does not listen on it. The session folder `DIR/voice/session-N` holds the voice's own events (transcripts of what was said) until the next `--real-voice` start removes it, or the lamp's folder does. If the voice ends, pai-sim says so and the lamp stays up. Not yet run with a real key; wear headphones for a first run (the speakers feed the microphone) |
| `--region CN` | with `--real-voice=second`: writes `DIR/voice/region` after every voice start, so the voice behaves as in mainland China; only `CN` is taken, and the Live route is refused |
| `--tasks-outside` | the REAL pai-tasks serves `DIR/tasks` (the container starts it): no stand-in brain answers `agent.task`, and the real voice is told where pai-tasks is (`PAI_TASKS_DIR` and the product unit's `PAI_TASKS_*` lines), so a spoken "ask the agent to ..." is handed over |

Environment: `PAI_SIM_MEMORY_SOCKET` / `PAI_SIM_MEMORY_DIR` (the container sets them) give the real voice the product unit's `PAI_MEMORY_*` lines and a conversation thread file beside the memory. With the camera grant and `--camera` (the container's `--body mujoco` gives it), the real voice is given the stand-in eyes (`PAI_EYES_PERMIT_SOCKET=voice/camera_permit`, `eyes.rs`: the voice's camera grant on the lamp's bus, which they subscribe to, #10152), so it offers take a look, and takes the look's picture as on a lamp: the first `camera/image` frame after the head settles (#10152). The stand-in eyes run on every lamp, and every reader of the lamp's camera takes its pictures from their frames, never from `DIR/sight.jpg` (pai-sim's own picture file): pai-control (given their folder, `--camera-image-folder DIR/run/pai-eyes-image`), the voice's look and the kit's `camera/jpeg`. They say those frames with the eyes' own code (`pai_eyes::camera_image`): while the camera is permitted (the voice's yes on `voice/camera_permit`, a client's mark, `--camera=always`, or a kit program reading `camera/jpeg`), each new picture of the lamp's camera (`DIR/sight.jpg`: the MuJoCo head camera's, the host's or the page's; or the kit's test card, under `--kit` above), whole and at most a second old, is written to `DIR/run/pai-eyes-image/camera.jpg` (beside it, then renamed over it; 0640) and said on `camera/image` by `eyes` with that path, its size and the picture's time. `DIR/run` is the lamp's own `/run` (made ready when the stand-in eyes start, at every lamp's start, before pai-control: its folders made, or taken only when each is a folder of this user's own and not a link, and set to 0700, else the lamp does not start; of what is in them only an earlier run's frame and still, each with its `.new`, are removed, by name, and anything else stays): the voice, built with `sim-paths`, is told it (`PAI_SIM_RUN_DIR=DIR/run`) and keeps its still in `DIR/run/pai-voice/look.jpg`; a product build has no such feature and reads only `/run`. Either says once at start a `PAI_SIM_RUN_DIR` it does not take: a `sim-paths` voice one it refuses (not absolute, with `..`, or making a path longer than 200 bytes) and the `/run` paths it uses instead, a product build that the variable is ignored. Without the permission nothing is written or said: the frame file goes the moment it ends, and it and the voice's still go when the lamp ends. The voice's yes to the camera (`voice/camera_permit`) opens only the SIMULATED head (the MuJoCo world's), never the host's webcam: the host webcam opens only for a client's mark or `--camera=always`.

`PAI_SIM_SERVO_RANGES` sets the angle limits the simulated servos store (what `pai-body` reads when the reach map guards motion): unset, a real lamp's: lamp-75c9's spans below, each moved by how far this body's home is from 75c9's, so the base, the roll and the pitch go exactly as far each side of home as on that lamp (`servo::real_ranges`; the shoulder and elbow 0..4095, as on 75c9); `full`, 0..4095 on all five (the body then keeps its own caps); `75c9`, lamp-75c9's read on 10 Nov (yaw 820-3268, roll 897-3153, pitch 1457-3029; shoulder and elbow stay 0..4095, their reach comes from the arm's window, and no other number is invented); or a list such as `yaw=820-3268,pitch=1457-3029` (joints `yaw`, `shoulder`, `elbow`, `roll`, `pitch`). A bad value stops pai-sim at start.

The body takes a real V1 lamp's reach, as lamp-75c9's product unit has it: pai-sim starts it with a holding reach map and the app's reach, and writes the lamp's own reach map into the folder at each start of the body (`DIR/reach-map.json`, `reach::write_map`): the try-it page's V1 map (`crates/body/fixtures/reach-map-4ace-v2.json`, lamp-4ace's CAD and masses, the map 75c9's own file carries) with `unit` `pai-sim` and this body's `frame` (its folded arm and home pitch against lamp-4ace's), given as `PAI_BODY_REACH_MAP_FILE`. The body reads only a map no one else may write; on a lamp it must be root's, here it is the developer's, taken by `--reach-map-owner-self on` (pai-body's opt-in for the virtual lamp; no product unit passes it). So a computer's hold takes the arm past the stand and the head's pitch to the map's edge, as on 75c9, and no farther; `get body` says `app_reach`. pai-control gets the same switches and file, and `PAI_BODY_REACH_MAP_VIRTUAL=pai-sim` (the door looks for the map naming the body's unit, owned by this user, in place of root's file under the host's name; set by pai-sim only), so the door's pre-check of a pushed `move` takes the app's reach exactly where the body does.

The speaker stream is on (pai-control's `--speaker on`; a program granted `speaker` plays its sound on the host; `PAI_SIM_SPEAKER=silent` makes the whole lamp silent: no spoken line, clip, stream or page sound is played), and `pai-sim run` says in one line what it opened: `speaker stream on; camera off (start with --camera to turn it on); microphone off (start with --microphone to turn it on)`. Camera and microphone are off unless asked for. `PAI_SIM_CAMERA` and
`PAI_SIM_MIC` name a device other than the default (`/dev/video0` or camera
`0`; `default` PulseAudio source or `:0` on macOS). `PAI_SIM_MIC=lavfi:SOURCE` gives a sound ffmpeg makes itself (e.g. `lavfi:sine=frequency=440:sample_rate=16000`), read at its own pace (`-re`), in place of the microphone; measured on macOS 26 at 50.6 blocks a second, none missed (`pai-bus hz mic1/audio`). `PAI_SIM_CAMERA=lavfi:SOURCE` gives a picture ffmpeg makes itself (a test pattern, e.g. `lavfi:testsrc2=size=320x180:rate=15`) in place of the camera: a machine with no webcam, or a test that must see the same picture every time (a lavfi source can read local files, so `PAI_SIM_CAMERA` is the developer's own setting, never taken from a request). A paired program sees the
pictures and sound only as on a real lamp: never while the lamp is private,
never with more than one person in view, only while the ring shows the mark.

`tools/lamp-sim-check.sh BIN_DIR` starts it, pairs the Python SDK's CLI and the
JS SDK, runs the JS SDK's tour unchanged and a Python round trip, ends the lamp
and checks that nothing is left running: the SDKs against the virtual lamp with
no special mode. `tools/lamp-sim-conformance.sh BIN_DIR` does the same with
every SDK example (`tools/sim-control/conformance/examples.js --sim`, paired with every
grant): each runs as a program of its own and the lamp must show what it is for.
Both run in CI on every pull request that can change what a program sees
(`.github/workflows/lampos-sim.yml`, Linux, release binaries, no camera or
microphone).

## What is real and what stands in

| | |
|---|---|
| Real | `pai-control` (pairing, grants, leases, rates, refusals, events), `pai-body` (limits, caps, speeds, gestures, the body lease, `body/joint_states`), the bus |
| `servo` | five simulated STS3215 servos on a pty (`servo.rs`): the packets, registers, a goal followed at the servo's speed; found folded at the body counts' home: lamp-fc4b's measured home, or lamp-75c9's with `PAI_SIM_ARM=75c9` (the default with `--mujoco`) |
| Ring (`ring.rs`) | light claims by priority, `light/state` and `light/drawn`, the camera and microphone marks drawn and said (`light/mark_drawn`) as the real ring does; the 32 pixels are written to `DIR/ring.json` (whole files, about 25 times a second) for a viewer. A light asked with a pattern moves as pai-voice's ring draws it (`breathe`, `candle`, `pulse`: shapes, periods and bounds from `ring_face.rs` `moving`; the sim plays every pulse, not one a minute) and `ring.json` then also carries `"pattern": "<name>"` and the pixels as drawn at that moment; the pattern ends with its light. The real ring draws a pattern only while its face rests, and after a pulse it shows its slow breath, where the sim shows a steady light and draws the pattern whatever the lamp is doing. A light with none has no `pattern` key and steady pixels, as before. No quiet hours or current cap |
| Skills manage socket (`manage.rs`) | `DIR/manage.sock`, as systemd's `pai-skills-manage.socket`: one REAL `pai-skills asked` per connection (on the lamp folder's own `skills`, `skills-state`, `skills-dev`, `state/push`), so `skill.push`, `skill.list` and `skill.remove` are checked by the lamp's own code. As on no lamp: it runs as the developer, any peer may ask (`PAI_SKILLS_ANY_ASKER=on`), the Store is off, and a pushed skill is not run by pai-sim. On only when `pai-skills` is beside `pai-sim` |
| Voice (`voice.rs`) | the say socket: `begun`, the host's `say`/`espeak-ng`/`espeak`/`spd-say` (speech-dispatcher, the usual one on a Linux desktop) if there is one (the text on its stdin; a cut-off `spd-say` is also told `--cancel`, as speech-dispatcher goes on speaking a queued line; known limit: that cancel is global, so a stop also cuts any other speech-dispatcher speech of this user, e.g. a screen reader), else a silent wait about as long as a lamp takes to say the line (1 s plus 70 ms a character, 30 s at most), then `spoken`; a computer's sound clip is played by the host's `paplay`/`aplay`/`afplay`/`ffplay` (an absolute path only; an engine that exits with an error is passed over for the next, and none working is the silent wait); one line at a time (a second `say` waits), and a `stop` cuts the speech off and drops the waiting ones. A computer's own sound for the speaker (`speaker.stream`, off unless the owner switches pai-control's `--speaker`/`PAI_CONTROL_SPEAKER` on, and the pairing has the `speaker` grant): pai-control asks on this socket, the stand-in answers `{"event":"stream","state":"open"}`, reads the blocks pai-control publishes on `speaker/audio` (24 kHz mono S16LE) while the connection is open, plays them on the host (`paplay`, `aplay` or `ffplay`, the first that starts; `PAI_SIM_SPEAKER=silent` plays nothing) and says `stats` each second with the `blocks` and `ms` heard; a player that does not keep up is not waited for (blocks its queue has no room for are not given to it, counted and said when the stream ends), and it is ended 2 s after the stream does; the door closing its end ends it, and pai-sim says on stderr how many blocks it heard. It has no talking state, so the stream is never ended by the lamp speaking or a hand on the head. A word-for-word `say` is also told on `voice/line` as it begins, as the real voice does (`source` `exact`; a computer's: `by` `computer`, `app` its id; a skill's or `pai say`: `by` `skill`, `app` the skill's name), so `lamp.said` reaches a computer holding `speech` (the default pairing gives it, as it gives every grant); the lamp's own replies and cached phrases are not told, as the sim has no model. It also says `voice/state` (`speaking` while a line, clip or hum plays, else `resting`; once a second and on change) and every 10 ms the `voice/privacy` lease saying the lamp is not private (no slide), so what is refused on a private or unknown lamp (`skills/call`) works; with the real voice the stand-in does not run and says none of these. The volume socket (pai-actions' four app calls: `volume_level`, `volume_to`, `volume_step` of 20 with a floor of 10, `volume_muted` that remembers the level it muted from) keeps the level and does not apply it, and says `speaker/volume` once at the start and after each change, as pai-actions does, so `get volume`, the `volume` op and `volume.changed` work through pai-control; it starts at 50 |
| Eyes (`eyes.rs`) | `camera/image` as pai-eyes says it, on every lamp: each new picture of the lamp's camera (`DIR/sight.jpg`), or the kit's test card, in `DIR/run/pai-eyes-image/camera.jpg`, only while the voice permits, a mark or `--camera=always` asks, or a kit program reads the camera; pai-control's camera, the voice's look and the kit's `camera/jpeg` are these frames |
| People (`people.rs`) | `humans/faces/tracked` from the number in `DIR/people` (one if absent), no face model; and `eyes/near` (a near face's size, said while someone is in view, nothing while nobody is; a file until #10152), which the real voice reads as on a lamp, so news held for a person is told once one is in view |

## Keeping it up

`pai-body` is the real one and stops, as it should, when the servo bus misses
a reply. The simulated servo answers the moment the body writes (it waits on
the port, not a timer), and if the body ends all the same, `pai-sim` says why
on its stderr (the exit report's `stop`, also in `DIR/body.log`) and starts it
again, on a fresh port under the same link (a body's exclusive open stays on a
pty). A sixth end within ten minutes, or `pai-control` ending, end the lamp. A body restart is not invisible: a computer's body lease is lost (`lease_lost`) and a gesture in flight is dropped, so a program that sees that on a busy laptop knows why. Every exit report is kept in `DIR/body.log`, one after another.

## A person in front of the lamp, by hand

The examples that react (`air`, `phrase`, `follow-hand`, a person arriving) need
someone to do something. No model runs, so each is a command that writes a file
in the lamp's folder, which the running lamp takes within 200 ms:

```sh
pai-sim people 0 DIR          # nobody in view; then `people 1` for person.arrived (`people 1` gives person.arrived only after person.left, which needs 5 s of nobody; arrival wants 3 s since the last face, never less: watch.rs `ABSENT_FOR_US`, `LEFT_AFTER_US`)
pai-sim hear "good night lamp" DIR   # voice/heard, finished: a registered phrase fires
pai-sim sound door DIR        # a door is heard for 1.5 s (sound.heard; music, laughter, door or footsteps), and ears/level rises for as long
pai-sim touch tap DIR         # a tap on the head (touch kind tap); `touch pet` is a pet
pai-sim button press DIR       # the base's button pressed (the lamp's stop: a `touch` tap to a program); `button long_press` is held 2 s (a `button` event `long_press` to a program; the real voice's software mute is NOT simulated: that comes from pai-controls' own `controls/state`, made from sensors pai-sim does not run). The gesture is the typed `ControlGesture` (stamp, source, intent)
pai-sim hand DIR              # a hand waves across the picture for 1.5 s (humans/hands/tracked)
pai-sim air pm2_5=41 co2_ppm=1350 DIR   # an air reading, said every 5 s; feel follows the carbon dioxide
pai-sim push DIR              # a hand turns the base 13 degrees and lets go: body/hand says pushed (not in a MuJoCo world)
pai-sim clap DIR              # a clap: ears/sudden, and one loud tenth on ears/level (not with --real-voice); twice within 1.2 s is a pair
pai-sim sat 50 DIR            # someone in view has now sat 50 minutes (room/activity); then `people 0`: room/stood_up
```

Each lamp folder has its own lamp name, `virtual-` and six hex digits of the folder's path, so two virtual lamps are two lamps to a computer's key store. A second `pai-sim run` on the same address says so and names `--listen`.

## Your own voice keys

**The relay key goes in a `.env`:** put `PAI_RELAY_KEY=...` (and `PAI_RELAY_URL=...` if the relay is not the product's) in a `.env` in the folder you start `native-sim.sh` or `pai-sim` from, or in `~/.lampos/.env`, and start. An exported variable wins over the `.env` of the folder, that over `~/.lampos/.env`, that over the file below; `LAMPOS_VOICE_RELAY_KEY` and `LAMPOS_VOICE_RELAY_URL` still work as the older names. A `.env` that names one of these keys and others can read is closed to mode 600 with one line; a `.env` that is a link, not yours or over 16 KiB is skipped with one line and never stops the start. An address (`PAI_RELAY_URL`) counts only from the same place as its key, so the `.env` of a cloned folder cannot send your exported key to its host. At each start that uses the key, one line says `relay key: accepted` (the relay takes it; its allowance is not checked), `refused`, or `set` (the relay could not check), never the key. It goes to the log; a `refused`, or a relay that did not answer, is also on the quiet start's terminal, so a bad key is not found only in the log.

**`pai-sim keys set NAME`** (the older way) puts one key in that file for you, so nobody writes TOML by hand: `NAME` is `gemini`, `deepseek`, `deepseek_url`, `deepgram`, `elevenlabs`, `openai`, `relay` (the team's one key for the company's relay) or `relay_url` (the relay's address, https only, when it is not the product's). It asks at a prompt that shows nothing as you type (or reads one line with `--stdin`; never from an argument or the environment, which other processes can read), checks the key once with the service (a single request to its own https address by `curl`, the key on `curl`'s standard input and in no argument; 401 or 403 refuses it and nothing is stored; a service it cannot reach stores nothing unless `--no-check`), and keeps it in the file below, mode 0600, written whole beside it and renamed into place, merged with the keys already there. A new folder is made 0700. A path inside a git work tree (looked at where it really is: a folder that is a link into a repository counts), a symbolic link, or a file that is not yours is refused; an update that would make the file larger than the 16 KiB the reader takes is refused and the old file stays; the check runs `curl --disable` first, so no `.curlrc` of yours can add an address or a trace; an interrupt at the prompt (Ctrl-C, SIGTERM, SIGHUP) puts the terminal's echo back and stores nothing; a file others can read is refused with the `chmod 600` line, or made 0600 with `--fix-mode`. It prints the name, the file and the length, never the key. A relay key is checked with one request to the relay (a `GET` of its ElevenLabs models, the one the voice makes to warm its speech connection: no text is sent, nothing is billed; the key is a bearer, at `relay.url` of the file when you set one, never from a `.env`; `relay.url` in the file counts only with `relay.key` in the file): accepted is stored; 401 or 403 is refused and nothing is stored; no answer, 402 or 429 (the models call never looks at an allowance, so they say nothing of the key) stores nothing unless `--no-check`. At every start that uses the relay key (the agent, or `--real-voice=second` on it) pai-sim asks again once, off to the side, and says one line: accepted (its allowance is not checked), refused, or could not check now (never the key). `pai-sim keys remove NAME` takes one out; `pai-sim keys` alone is `voice-keys`. It stores a key and moves it nowhere else, so what the lamp does with it (the relay, a team key) is the owner's to allow.

`pai-sim voice-keys` says which of a developer's voice keys are set and from where, and never says a key. `pai-sim run DIR --real-voice` reads the Gemini key from the same place, and `--real-voice=second` reads `own.deepseek` (and `own.deepseek_url`), `own.deepgram` and `own.elevenlabs` or `own.openai` (the one that speaks; ElevenLabs when both are set). The second route talks to DeepSeek, Deepgram and ElevenLabs/OpenAI at their own addresses, never the company's relay, and ALL THREE are billed to you (every spoken turn: text, listening and speech); when both speech keys are set, ElevenLabs speaks; `own.deepseek_url` must be https://. Wear headphones for a first run (the speakers feed the microphone); pai-sim never names the product's `second.json`. The keys come from `~/.config/lampos/voice-keys.toml` (`$XDG_CONFIG_HOME` honoured; `LAMPOS_VOICE_KEYS_FILE` names another file), or from environment variables, which win over the file. An empty value is no key: an empty environment variable is as if it were not set, so the file's value is used; an empty value in the file is no key either. A missing file is no keys, not an error. A key given by a variable stays in pai-sim's own environment and reaches no process pai-sim starts (every one is made with `keys::command`, which drops every `LAMPOS_VOICE_*` name, and a test refuses a bare `Command::new`); the voice is given only a short list of names (`PATH`, `HOME`, `USER`, `LOGNAME`, `LANG`, `LC_*`, `TZ`, `XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS`, `PULSE_*`, `PIPEWIRE_*`, `ALSA_*`) and what pai-sim sets for it, none of your other variables; if a real pai-voice needs another name, the first real run will say so.

**`--real-voice=second` on a team's relay key.** With a `relay.key` and not all three own provider keys, the second route runs as a product lamp's does: the voice's text, listening and speech (and the agent's model, through the same address) all go through the company's relay (`https://campaign-api.autonomous.ai/api/v1/ai`, or `relay.url`) on that ONE key, and no provider key of yours is needed. pai-sim writes `second.json` as the product's (`deploy/product/settings/second.json`: the relay, `gpt-4.1-mini`, ElevenLabs; the relay's DeepSeek path spelled out so a relay at another address works too), ONE private copy of the key named by `llm_credential_file` alone (listening and speech default to it and to the relay's address, so it goes nowhere else), and the product's `PAI_SECOND_CHAT=deepseek` and `PAI_SECOND_SPEECH_MODEL=eleven_v4_turbo`; `PAI_OWN_KEYS` is not set. All three own provider keys beat the relay key, as an own key does on a lamp. Own keys that are incomplete leave the relay key to serve; own keys with an invalid address (`own.deepseek_url` not https) are reported and the stand-in voice is used, never the relay: speech must not go somewhere other than the endpoint you named. Billing and limits are the relay's, per key. Tested against a stand-in address only: no relay was called.

```toml
[main]
gemini = "..."          # a Google (Gemini) API key: LAMPOS_VOICE_GEMINI_KEY
[relay]                 # a team's one key for the company's relay (the product lamp's route)
key = "..."            # LAMPOS_VOICE_RELAY_KEY
url = "https://..."    # optional, LAMPOS_VOICE_RELAY_URL
[own]                   # a person's own keys on the voice's second route
deepseek = "..."        # LAMPOS_VOICE_DEEPSEEK_KEY
deepseek_url = "https://..."   # optional, LAMPOS_VOICE_DEEPSEEK_URL
deepgram = "..."        # LAMPOS_VOICE_DEEPGRAM_KEY
```

The file must be a regular file you own, mode 0600 (or 0400), and not a symbolic link, as pai-voice demands of its own credential files; otherwise `voice-keys` stops with the refusal and the `chmod 600` line that fixes it (exit 2). A name pai-sim does not know is refused by its line only (a key pasted where a name belongs would otherwise be echoed), and a known key that is not quoted text by its name and line; a value is never shown. A key is never written, logged or put in a lamp's folder, and its type prints only its name, where it came from and its length.

## A local speech service (`pai-sim speech`)

```sh
pai-sim speech ~/.lampsim/b [--listen 127.0.0.1:7732] [--engine resident|say] [--language en-US]   # the token is written to ~/.lampsim/b/speech.token (0600)
```

A text-to-speech service in the host's own voice for the real voice's SECOND
route (sim-3-P4 step 1, `speech.rs`): it answers the OpenAI-compatible
`POST /audio/speech` (or `/v1/audio/speech`) the route already calls, with
`response_format` `pcm` only (24 kHz mono S16LE, chunked); `model` and `voice`
are read past. It listens on loopback only (another address is refused at
start) and speaks only for a request whose `Authorization: Bearer` is the run's
token, at most 4 lines at once (more are answered 503), a line at most 4,096
characters. Each line says on stderr its characters, when its first bytes went
and how much sound it made.

On macOS the engine is the **resident synthesizer** (`apple_speech.rs`, step
1b): Apple's `AVSpeechSynthesizer`, kept for the service's life and holding
the main thread (its callbacks come only with the main run loop running; the
HTTP side runs on another thread), writing each line to buffers made into
24 kHz S16LE as they come (from its 22,050 Hz, linear). Measured on macOS 26
(arm64) through this service, 5 requests each a second apart, medians, first
bytes after 19 ms for "Hi there.", 13 ms for 8 words and 18 ms for 20 (the
whole line after 29, 32 and 61 ms); the first line after start about 290 ms;
whisper.cpp (`base.en`) wrote back a 15-word line's output word for word. A
line ends at the synthesizer's empty end buffer, or 300 ms after its last
buffer if that never comes (it did not on macOS 14, Heron's read on #6961);
at rest the main thread waits on the channel and runs no run loop. It is
the only `unsafe` in pai-sim: one module, `#[allow(unsafe_code)]` on it alone,
a SAFETY note on each of its 11 blocks (the first builder's conditions, #6811 21:28); its
`objc2` packages are macOS-only dependencies (MIT, or Zlib/Apache/MIT).

`--engine say` (and any system other than macOS) uses macOS's `say` instead,
one process a line, rendered whole before the first byte; each `say` is started before its line comes (it waits on its
stdin), so a line pays only its rendering, not the ~0.4 s start. Measured on
macOS 26 (arm64) through this service, 5 requests each a second apart,
medians, first bytes after 371 ms for "Hi there.", 517 ms for 8 words and
828 ms for 20 (715, 887 and 1,298 ms with a `say` started with the line); a
second line at the same moment starts its own and takes about 0.9 s. A killed
run's leftover files are cleared at the next start. Off macOS there is no engine yet: a request is answered 503 with the reason (`say` is not found).

The real pai-voice cannot use it yet: its service URLs must be https and it
trusts only its built-in roots. A loopback switch for it is ten's step 3, and
`pai-sim run --real-voice=local` (step 4) will start this service with it.

## A local speech-to-text socket (`pai-sim listen`)

```sh
whisper-server -m ggml-base.en.bin --host 127.0.0.1 --port 7734    # whisper.cpp, your own install and model
pai-sim listen ~/.lampsim/b [--listen 127.0.0.1:7733] [--whisper http://127.0.0.1:7734]   # token in ~/.lampsim/b/listen.token (0600)
```

The listening half of the real voice's SECOND route on a desktop (sim-3-P4
step 2, `listen.rs`): a WebSocket in the part of Deepgram's streaming protocol
the route uses. It serves `/ws/audio/transcriptions` (the route's path when
`stt_base_url` is set) and `/v1/listen`, takes only linear16, 16 kHz, mono
(a socket asking for another is refused 400), and opens only for this run's
token as `Authorization: Token` (or `Bearer`). In: binary audio, `Finalize`,
`CloseStream`, `KeepAlive`. Out: `SpeechStarted` when a 20 ms frame rises over
the speech level after 0.3 s under it, and at each `Finalize` (and at
`CloseStream`, for what is held) one final `Results` (`is_final`,
`speech_final` and `from_finalize` all true, with its `start` and `duration`)
holding the words of the line. The route ends the line itself and waits 1 s
for that answer. No interim results. A line holds at most 60 s of audio (older
is let go); at most 4 sockets at once.

At `Finalize` the line goes, as a 16 kHz WAV, to the developer's own
whisper.cpp `whisper-server` (`/inference`), at a loopback address only; a
failed ask answers the final with no words and says why on stderr. Measured on
macOS 26 (arm64), whisper.cpp 1.9.2 with `ggml-base.en` kept warm, a client
speaking the route's protocol, 6 runs each: `Finalize` to the final `Results`
45 ms for a 1.2 s line and 72 ms for a 5 s one, both words exact (the clips
were made with `say`, not a person through a microphone).

As with `pai-sim speech`, the real pai-voice reaches it only with ten's
loopback switch (step 3), and `pai-sim run --real-voice=local` (step 4)
starts both.

## Known gaps

- No ears or eyes models run: hands, sound classes and phrases are made by hand (above); no name, touch or real face events.
- The body's home, folded-arm and stand counts are lamp-fc4b's unless `PAI_SIM_ARM=75c9` (a bad value stops pai-sim); with `--mujoco` and none asked they are lamp-75c9's (`PAI_SIM_ARM=fc4b` for the other), and the world starts its joints where the servos are found: 75c9's are shoulder 2076 / elbow 2045 folded and 2639 / 2570 at the stand (`get body` read on 10 Nov, as in `docs/lamp.model.json` "measured"), head pitch/roll/yaw home 1791 / 2057 / 2000 and at the stand 1780 / 2057 / 2026 (the real pai-body's own journal reads of lamp-75c9 on 11 Nov: standing 17:35 [1780, 2057, 2026], folded 17:42 [1756-1760, 2057, 2000], folded 18:05 [1785, 2057, 1999]; the folded pitch is the 10 Nov `get body` 1791, 6 counts over the 18:05 read, and 17:42's pitch reads as mid-move). `PAI_SIM_ARM=75c9` (the body's counts) and `PAI_SIM_SERVO_RANGES=75c9` (the stored angle limits) are two settings that combine: both together are all of 75c9's known numbers. The camera's warp (`pose.rs`) still takes fc4b's home and stand as its zero: a stood 75c9's head is 11 counts under its home pitch (about 1 degree) and 26 over its home yaw (about 2.3 degrees).
- macOS (arm64): pai-sim, pai-body, pai-control and pai-skills build and their tests pass, and the whole lamp runs: the real pai-body on pai-sim's pty (ten's portable body), CI's `sim-macos` starting it and seeing it stand (after a merge to pai-voice, or by hand; since 18 Nov never on a pull request or a train, so the macOS runners never hold a train). Run here on 13 Nov: `gesture("nod", wait=True)` finished after 9.7 s (the arm stood up first). The pty's modes are not set on its master on macOS (the system refuses it); the body's own open makes the port raw. A pty slave takes `TIOCEXCL` but does not enforce it there, so the body's lock file is the only guard against a second writer. The camera's and the microphone's `lavfi:` test sources work there (three camera snapshots through the Python SDK in 84 to 281 ms, 13 Nov; 50.6 sound blocks a second, none missed); not tried there: the AVFoundation camera and microphone themselves (they would take in the room), the SDK tour. `pai-body` names who holds its lease door by the kernel's word: on macOS a stream's peer is read with `getpeereid` and `LOCAL_PEERPID` (`pai_ipc::caller::of_stream`, uid and pid, no unit), so a look through pai-control takes the lease there (before it, every look was refused `no_lease`); a datagram's sender is still unnamed on macOS. Type-checked and clippy-clean for `aarch64-apple-darwin` from Linux; the macOS-only test is not run by anyone yet.
- Windows: not built or tried (the bus is Unix sockets).
