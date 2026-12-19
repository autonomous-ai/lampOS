# Versions: which kit, which lamp, which has what

**The kit on your computer.** `pai --version` says yours. The one command on the
[start page](README.md#1-set-up) installs the release its script names, and the step-by-step `pip`
line names the same one. The pages on a branch can describe a newer kit than that: the table says
which version first has a thing.

**Your lamp.** On current builds the bridge starts after setup on the robot’s own network.
`pai doctor` compares your kit with the library on your lamp, and `pai deploy` takes yours along when
the lamp's is older.

**An app's `min_build`** (in `app.json`) is the oldest lamp build your app runs on, not something the
kit needs: see [Publish your app](../os/crates/tasks/script-helper/README.md#publish-your-app).

| You want | First published kit |
|---|---|
| world/state's `quiet_hours` as the owner's quiet hours from the app | 0.1.89 |
| `pai sim --background` and `pai sim stop`; `pai sim` writes what the lamp does | 0.1.87 |
| `pai echo --count`; `pai login` with no one to type | 0.1.87 |
| `pai ros2` | removed in 0.1.94 |
| `pai mcp` (the lamp as tools for an agent) | 0.1.58 |
| `pai app`, `pai login`, `pai logout` | 0.1.56 |
| `pai info`, `pai.api`, every topic and service in `pai sim` | 0.1.54 |
| `pai hello`, `start.sh` | 0.1.53 |
| `pai echo --seconds`, `pai mirror` on `pai sim` | 0.1.50 |
| `say` for think fast and think slow | 0.1.48 |
| `pai deploy` takes the library along to an older lamp | 0.1.46 |

## 0.1.113rc9.dev0 · not released

The Store sign-in and the simulator's background mode are set by `PAI_STORE_TOKEN`, `PAI_STORE_URL`, `PAI_ACCOUNT_URL` and `PAI_SIM_BACKGROUND`. The Store settings by their older names still work, and the new names win; the background setting is the simulator's own, set for its child. The SDK's folder is set by `PAI_HOME`, the wheel `start.sh` installs by `PAI_SDK`, both still read by their older names.

- `pai sim --programs-by SOCKET` runs its programs through a host, `pai sim programs SOCKET`, as the host's user instead of the simulator's: a program can then read none of the simulator's environment, files or memory, nor signal it. The host takes only the simulator's user (`--from-user`), gives each program the host's own `HOME`, `USER`, `LOGNAME` and `TMPDIR`, and ends a program's whole group once it ends or the simulator goes. The programs' folders are readable by the host's user and written by the simulator alone. Without `--programs-by`, the simulator runs its programs itself, as before. macOS and Linux.

- `pai sim` can tell its own runner from a program. Started with a token (`PAI_SIM_TRUST`, or `PAI_SIM_TRUST_FILE`: a file it reads once and removes), it trusts only the clients that open with it (`pai` sends it from `PAI_SIM_TRUST`, or `pai.client.connect(..., trust=)`; no deployed program is given it). Any other client can't publish what the simulated robot says (`light/state`, `light/drawn`, `light/mark_drawn`, `voice/said`, `sim/...`). While a moment that a trusted client started plays, it also can't publish what the room says (people, their words, the camera, the senses, the moment's own events), nor change the scene or the moment. Its publish is dropped with one error status, before the room, the moment's goals or a recorder hear it. A program's own commands (`light/command`, `photo/take`, `home/scene`...) go as before. Without a token, every client may do everything, as before.

- `pai hello` on a robot with no body (an Intern) says it connected and cannot nod, `"moved": false`, instead of failing with "body/mood failed: no such socket". On a lamp, or a robot that doesn't say its kind, that answer means its body program isn't answering, and `pai hello` still fails and says so.

## 0.1.113rc8 · release candidate 8

`pai sim` says each line once, in Mirror when a page can play it or on your computer otherwise, and muting the speaker in Mirror mutes both. Mirror's first run asks the lamp's name and skin, and `pai sim` keeps them.

The front page installs the release candidate from PyPI on Windows and says to pick up `PATH` after the installer. The Python setup page shows the Windows PowerShell and Command Prompt lines for the virtual environment, and lesson 7 says what `pai sim` shows for the camera and microphone.

## 0.1.113rc7 · release candidate 7

Mirror clips say when they have no sound before you share them, carry their title card on the first picture (the thumbnail apps show), drop an earlier run's clip offer when a new run or room begins, and show progress only while you wait on Save or Share.

## 0.1.113rc6 · release candidate 6

- A program deployed to a lamp which has not migrated yet connects with a plain `pai.connect()`, in Python and JavaScript: such a lamp gives the program its address as `LAMP`, which is read when `ROBOT` is unset.

Mirror adds Record and Stop, a clip after a Moment, shell colours and finishes,
and a studio view for a physical robot. Room changes show progress. Use Alt
with the arrow keys to move a pane and T to hide or restore the controls.

## 0.1.113rc5 · not released

Change presence, touch, sound and air on a running `pai sim` and watch the readings in Mirror.
See [the simulator commands](guide/cli.md#sim--a-simulated-lamp-with-no-lamp).

The topic reference and `pai info` give units and meanings for the robot's senses.
The catalogs also include `brain/events` and `tasks/engines`.

- `humans/seems`, how the near face seems, stays on the lamp: the bridge no longer lists it, and the catalogs and
  reference leave it out. A mood is read on the lamp and never sent out.
- `mood/state` reaches a program without `felt`, what the lamp felt, which a face read can start.
- The apps guide has a Run your app section: the second install (`lampos`), `app.json`, `pai app check` and a run against `FakeLamp`. When a program entry is missing and the folder contains `app.json` and `src/`, `pai deploy` explains how to try the app with `FakeLamp`.
- Errors say what is wrong: a timeout of 0, a negative or NaN is a `ValueError` (`RangeError` in JavaScript), `pai sim --port` takes 0 to 65535, a bad address in JavaScript names the address, and a refused connection says to run `pai doctor`.
- `pai logs`, `start`, `stop` and `rm` take `build_light` or `build-light`. `pai echo` of a topic nothing says yet says it is waiting.
- `pai call` exits 1 when the service answers `ok: false`. `pai deploy` says when it replaced a program of the same name, and `--name my_beat` is `my-beat`, as a file name is. With `ROBOT` set, a missing `pai.connect()` is named as that.
- `pai hello` with robots on the network says `pai sim` first: they may be someone else's.
- A deploy from `pai` or from JavaScript (`apps/deploy`) takes `pai` along to a lamp whose library is older or still under its former name (build 21233's `lampos-kit`), so a program's `import pai` works there.

- With `PAI_RELAY_KEY` set (exported, or in a `.env`), `pai sim` answers think fast and think slow through the relay and speaks what the simulated robot says (`PAI_SIM_SPEAKER=silent` turns speech off), and takes a question in its terminal, typed or spoken (`sounddevice` for the microphone). Without it, or with `--fast`, they give the stand-in answers.
- `pai mirror` on `pai sim` has Camera, Mic and Speaker buttons: your webcam on `camera/jpeg`, and, with the relay key, talking and hearing in the browser.

- A line is heard once: Mirror's page plays it when it can play sound, otherwise your computer does, and it is the same sound. Muting the speaker in Mirror mutes both, and `PAI_SIM_SPEAKER=silent` is silent with Mirror open too.

- `pai sim --background` says so in your terminal when the relay refuses your key or does not answer.

- Mirror asks you once to name your lamp and pick a skin, and the lamp says its name. The camera and microphone stay behind Live. `pai sim` keeps both in `~/.config/pai/sim-lamp.json`, and a program reads them from `sim/lamp`.

## 0.1.113rc4 · release candidate 4

The bridge starts after setup by default. Discovery, setup and connection diagnostics
now point to the robot's address and network. The owner can disable access in the app.

With no address, `ROBOT` or saved selection, the CLI, Python and Node use a single local
`pai sim` on macOS and Linux. Mirror shows the simulator’s words with optional browser speech.

The bridge, simulator and SDKs use `robot/` topics and `pai_msgs/` message types.
For one release, existing names and the new names reach the same stream or service.
MCP lists `robot_*` tools and accepts existing `lamp_*` calls with the same permissions.

The simulator and bridge set both `PAI_APP` and `LAMP_APP` so `pai.deployed()` works with either name.

## 0.1.113rc3 · release candidate 3

- `pai skill push` explains how to check readiness. The kit simulator says when a pushed skill is stored but cannot run.
- The CLI explains how to deploy programs when using the older full virtual lamp. Topic warnings use `pai`, and `pai doctor` suggests the pinned PyPI install.
- The Python package includes its project description and the updated robot catalog.

## 0.1.113rc2 · release candidate 2

- Install `physical-ai-sdk`. The command and Python import both stay `pai`.

## 0.1.113rc1 · release candidate

- Install `physical-ai`, import `pai` and use `pai robots` to find a robot. Select it with `pai use NAME`, `ROBOT` or `--robot NAME`.

## 0.1.112 · not released

- Move the developer kit to `sdk/` at the repository root.

## 0.1.111 · not released

- Run the kit with `pai`.

## 0.1.110 · not released

- Both SDK catalogs list `voice/camera_permit`, the voice's grant to the eyes (#10152): readable, and only the
  lamp's voice service may write it; `pai mcp` treats publishing there as a permission, as for `privacy/`.
- The `eyes/camera_closed` description names the close's token on `voice/camera_permit`, not the eyes' old socket.

## 0.1.109 · not released

- `camera/jpeg` sends the camera's own frame (1280 x 960 on the product), not a 320 x 240 one: `pai.thumbnail`'s notes say so, and that a larger frame takes longer.

## 0.1.108 · not released

- The `world/state` description no longer names `LAMP_WORLD`: lamp-world runs on every lamp.

## 0.1.107 · not released

- Both SDK catalogs now explain that `name/near` is a diagnostic event and cannot open a turn on its own.
- Nine body settings now apply automatically. The reference and catalogs describe the new defaults.

## 0.1.106 · 15 December 2026

0.1.105 shipped inside 0.1.106 (it was never tagged).

- The kit's topic reference no longer says seen activity needs a switch: it is on every lamp, after the owner's yes.
- On a Mac, the virtual lamp's own voice runs, with your browser as its microphone and speaker.
- The virtual lamp's voice keeps its speech cache and day tally in the lamp's own folder.

## 0.1.104 · 14 December 2026

0.1.103 shipped inside 0.1.104 (it was never tagged).

- `pai sim`'s Mirror says when the camera picture is the simulated test card, and how to use a webcam.
- A move sent to the simulated lamp's `body/mood` no longer takes `queue`: the real lamp's move queue is gone.
- The `room/activity` `yawns` field is documented as always 0 now: the eyes no longer count yawns.

## 0.1.102 · 14 December 2026

0.1.100 and 0.1.101 shipped inside 0.1.102 (they were never tagged).

- Marked the legacy sleep audio topic inactive in both SDK catalogs.
- Updated the sleep descriptions and the legacy `voice/tone` topic documentation.
- Updated the account and sleep topic descriptions in the Python and JavaScript catalogs.

## 0.1.99 · 13 December 2026

- The virtual lamp's bundle checks the relay key it is given and says what to do next for the bundle you installed (#10441). The library is unchanged.

## 0.1.98 · 13 December 2026

- `pai sim`'s lamp now stands as a recorded lamp stands: its joint angles in `body/joint_states` are
  within 1.4 degrees of that lamp's (they were 4 to 10 degrees off). Yours may stand a little
  differently.
- `pai sim`'s light starts warm white at level 1, as a lamp does before anyone sets one (it was
  orange, level 2).

## 0.1.97 · 13 December 2026 (shipped inside 0.1.98)

- `eyes/near` is a public topic: the near face's height as a share of the picture's, said by the eyes (#10152).

## 0.1.96 · 13 December 2026 (shipped inside 0.1.98)

- `peek/monitor` is a public topic: whether lamp-peek runs in monitor mode, on or off (#10152).

## 0.1.95 · 11 December 2026

- Mirror asks for the lamp's 3D model up to 5 times, so one request dropped while a lamp or `pai sim` starts no longer leaves the page with no lamp.

## 0.1.94 · 11 December 2026

- `pai ros2` is removed, with its adapter package and page: the lamp's interface is its topics and services.

## 0.1.93 · 11 December 2026

- The store's locale header is always `en-US`: `LAMP_STORE_LOCATION` is no longer read.

## 0.1.92 · 11 December 2026

- `pai hello` with no name moves nothing: it names the lamp it finds (`pai hello lamp-1a2b` nods it).
- `pai deploy` on an app's folder says it is an app and names `lamp app push`.

## 0.1.89 · 10 December 2026

- The released kit with 0.1.88's changes too (below; 0.1.88 itself was not released).
- world/state's `quiet_hours` now follows the owner's quiet hours from the app, off by default (no fixed
  22:00–07:00).

## 0.1.88 · not released yet

- The reference and the Python and JavaScript catalogs list four topics of the unplug skill that a lamp has: `body/unplug_request` (from the first unplug run), `body/unplug_cancel` (from the first "never mind"), `expression/unplug_state` and `ring/unplug_state` (from the first fold the body confirmed ready), each until the lamp restarts. **Do not publish on any of the four from a program.** The bridge accepts it, but any message there (a request, a cancel, or a first declaration) can stop the unplug skill, re-fold or hold the body, and stop Expression's body motion until the lamp restarts. The bridge's acceptance is a product gap, with the first builder (#9075).
- The reference's `TouchIntent` lists `open_setup` (the reset pinhole's short press, only with `SETUP_PRESS_SWITCH` on): the lamp had it already, the catalogs did not.

## 0.1.87 · 9 December 2026

- Nothing new here: it is the kit of 0.1.59 to 0.1.85 (those entries below) without `pai app check`'s code warnings and its `bus` grant,
  which need the lamp's external middleware bridge, not being built now.

## 0.1.85 · not released yet

- `pai sim status`: your simulated lamps that run, and where. The dance in the start page sets
  `ROBOT` from `pai sim --background` itself, not from a fixed port.

## 0.1.84 · not released yet

- `pai` with no command lists the commands.

## 0.1.83 · not released yet

- `pai ros2`: a service request that is not JSON is refused saying what arrived.

## 0.1.82 · not released yet

- `pai mirror` over SSH prints its `ssh -L` line before the address.

## 0.1.80 · not released yet

- `pai mcp --try TOOL JSON`: call one MCP tool yourself and read its answer, with no agent.

## 0.1.78 · not released yet

- `pai light`, `pai mood` and `pai gesture`, which are not commands, say the one that does it.

## 0.1.77 · not released yet

- `start.sh` ends with the Python line too (`. …/physical-ai/bin/activate`), and with no lamp shows
  what `pai sim`'s line looks like.

## 0.1.76 · not released yet

- `pai mirror` over SSH: where the address SSH came to is only this computer's own, its `ssh -L`
  line says `<this-host>`.

## 0.1.75 · not released yet

- `pai app pack -o` to a path that cannot be written says so, with no traceback.
- `pai sim`, given a movement as a `mood`, points to `gesture`.

## 0.1.74 · not released yet

- **`pai ros2` changes a type:** `/lamp/body/joint_states` is now a `sensor_msgs/JointState`, no longer a
  `std_msgs/String` of JSON. A node that subscribed to it as a String receives nothing until it
  subscribes as a `JointState`.
- New: `/lamp/body/commanded` (`sensor_msgs/JointState`), where each joint was last asked to be.

## 0.1.73 · not released yet

- `pai sim` says `ears/level` (a quiet room, until you publish your own) and `light/state` at a
  lamp's rates. Over SSH, `pai mirror` gives the `ssh -L` line for your own computer.

## 0.1.72 · not released yet

- JavaScript: a call cut off by `close()` or a lost connection says which service it was, with your line in the
  stack.

## 0.1.71 · not released yet

- A gesture the body hasn't: the error names the ones it has.

## 0.1.70 · not released yet

- `pai sim` takes a browser page only from this computer or its own, as a lamp does.

## 0.1.69 · not released yet

- `pai sim`: its joints follow a mood and, while listening or speaking, a face; `camera/jpeg` is a
  test picture; `pai sim stop` also ends a simulated lamp running in a terminal.

## 0.1.68 · not released yet

- When port 8765 is in use, `pai sim` says what it did: which port it took, and which line to use.

## 0.1.67 · not released yet

- `pai ros2`: a gesture or move the body drops answers `ok: false`, not `sent`.

## 0.1.66 · not released yet

- `pai sim` says how far a move takes each joint and how long a gesture takes, and points to
  `pai mirror`. A new example: clap, and the lamp dances.

## 0.1.65 · not released yet

- `pai ros2` says `ready:` once its topics and services are made.

## 0.1.64 · not released yet

- `pai say 'words'`.
- `pai mcp`: a gesture or move the body drops is the tool's error, not `sent`.
- `pai app check` warns of a source file Python cannot read.

## 0.1.63 · not released yet

- `pai sim`'s think slow answers a plan about as long as a lamp's, said to be a stand-in.
- JavaScript: `close()` ends a `for await` over `listen` instead of throwing `NotConnected`, as in Python.

## 0.1.62 · not released yet

- `pai sim` writes what the lamp does, and refuses a `body/mood` or `body/gaze` the body would drop.

## 0.1.61 · not released yet

- `pai sim --background` and `pai sim stop`, on a fixed port.
- The simulated lamp takes `light/command` and is at rest for `pai doctor`.

## 0.1.60 · not released yet

- `pai echo --count N` ends after N messages.
- `pai login` with no one to type the email or the code says what to give, with no traceback.
- A move or call that cannot be read says what it takes, and the body's refusals of a move are in degrees by joint.
- JavaScript: `close()` ends a `for await` over `listen` instead of throwing `NotConnected`, as in Python.
- `pai sim --background` and `pai sim stop`, on a fixed port.
- `pai sim` writes what the lamp does, takes `light/command`, is at rest for `pai doctor`, and refuses a
  `body/mood` or `body/gaze` the body would drop.
- `pai app check` of a folder names `app.json`, not `lamp-skill.json`.
- `pai say 'words'`.
- `pai mcp`: a gesture or move the body drops is the tool's error, not `sent`.
- `pai sim`'s think slow answers a plan about as long as a lamp's, said to be a stand-in.

## 0.1.59 · not released yet

- `pai ros2`: the lamp's topics and services through the local adapter, on this computer only unless `--lan`.

## 0.1.58 · 8 December 2026

- `pai mcp`: the lamp as MCP tools, looking only unless allowed.

## 0.1.57 · 8 December 2026

- `pai info` and the coverage tool name the fields a message has.

## 0.1.56 · 8 December 2026

- `pai app`, `pai login` and `pai logout`: your app to the Store (made as 0.1.55, which was not published).
- The catalog keeps its backticks.

## 0.1.54 · 7 December 2026

- A generated catalog of every topic and service: `pai info NAME`, `pai.api`.
- `pai sim` has every topic and answers every service.

## 0.1.53 · 7 December 2026

- `pai hello` finds your lamp on the network and nods it; `start.sh` gets there from nothing.

## 0.1.50 and 0.1.51 · 3 December 2026

- Mirror comes with the kit, so `pai mirror` shows `pai sim` in 3D; `pai echo --seconds`.

## 0.1.46 to 0.1.49 · 3 December 2026

- `pai deploy` takes the library along to a lamp whose library is older (0.1.46).
- Think fast and think slow say the answer only with `say`; the lamp as a plain argument (0.1.48).
- `pai sim` holds moves to the lamp's reach and runs a deployed program with the library alone (0.1.49).

Earlier: see the repository's history.
