# The `pai` command

[Install physical-ai-sdk](../README.md#1-set-up), then run `pai robots`. Each row gives the network
name, robot kind and address. A bridge without profile metadata shows `unknown`.
If discovery is unavailable, use the address directly.

```sh
pai robots
pai use lamp-1a2b
pai find
pai ls --services
```

Replace the example name with your robot’s. `pai use` checks the bridge before saving a
CLI default. It refuses ambiguous names. Use an IP address to disambiguate. Run
`pai use --clear` to clear the default. One command can override the choice with
`pai --robot NAME doctor`. A shell can override it with `export ROBOT=lamp-1a2b.local`.
Python reads `ROBOT` when `pai.connect()` has no address. A CLI option takes precedence
over the environment. Without an explicit address or `ROBOT`, both the CLI and Python
try the saved name, then a single local simulator on macOS or Linux.
For Windows support, use the rc5 checkout.

The remaining examples use the lamp profile in `pai sim`. Keep one simulator running.
To override a saved robot on macOS or Linux, run `eval "$(pai sim --background)"`.

## `--version` · Check your installed PhysicalAI SDK

Prints the PhysicalAI SDK's version here, without a robot. `pai doctor` compares it with the robot's.
[Versions](../CHANGELOG.md): which version has what.

```sh
pai --version
```

It prints:

```text
pai 0.1.113rc8 (physical-ai-sdk)
```

## `hello` · The first thing to run (0.1.53)

Name your robot to request a nod. A robot without `body/mood` reports that it connected without moving. The bridge starts automatically after setup on the robot’s own network.

```sh
pai hello lamp-1a2b
```

With no name, `ROBOT` or saved choice, `pai hello` tries the only local simulator.
Otherwise, without an explicit target, it looks along the network this computer is on (its own
subnet, a /22 at most) for robot bridges on port 8765. It reports what it finds and moves nothing, even with a saved selection.
The [installer](../start.sh) runs only `pai robots --json` after installation. It lists names and suggests commands. You choose whether to connect or start a simulator.

A successful nod in the rc5 checkout looks like this.

```text
Saying hello to lamp-1a2b... done

Watch it in your browser:
  pai mirror lamp-1a2b
```

## `find` · Find your robot

Looks up the name on the robot's label and checks that its bridge answers. With no name, it uses
`ROBOT`, then your saved selection, then cached names if available. `--seconds` is the time it gives each robot (default 3). It doesn't scan the network.

```sh
export ROBOT=lamp-1a2b.local
pai find
```

It prints:

```text
lamp-1a2b.local  192.168.1.42
```

## `doctor` · Check the connection path

Checks Python, the robot's address, its port and its bridge, and says how to fix what fails;
`pai doctor lamp-1a2b` checks that robot.
A successful check means the robot is reachable. Check sensors and motors separately.
`--features` also lists what the bridge can do.

```sh
pai doctor
```

In the rc5 checkout the checks look like this.

```text
Checking your robot... done

Connection details:
  python 3.12.9, websockets 16.1.1, physical-ai-sdk 0.1.113rc5
  the robot: 127.0.0.1:64522
  the address is 127.0.0.1
  127.0.0.1:64522 takes connections
  the bridge answers: simulated lamp-bridge, foxglove.websocket.v1, 158 topics, 25 services
  think fast is on: pai fast, pai.think_fast

Explore topics and services:
  pai ls
```

## `ls` · See what is available

Lists every topic with its type, then every service. `--topics` or `--services` shows one list.

```sh
pai ls
```

The `physical-ai-sdk` 0.1.113rc4 simulator printed these two entries.
That release prints `lamp_msgs/`. The renamed bridge uses `pai_msgs/` for
the same types.

```text
topics:
  air/state                 lamp_msgs/AirState
  body/gesture              lamp_msgs/BodyGesture
```

## `info` · What a topic or service is

Says its type, its fields and an example, from the reference that comes with the PhysicalAI SDK: no lamp
needed. `--json` prints the whole entry.

```sh
pai info light/state
```

An unknown name exits 1 and names the closest ones.

## `echo` · Read a topic

Prints each message as it comes, until Ctrl-C. `--once` prints one and ends; it waits 5 seconds,
or `--timeout`. `--count N` ends after N messages. `--seconds` ends it after that long. A latest topic gives its kept value at once;
an event topic only what comes next.

```sh
pai echo light/state --once
```

It prints:

```text
on: true
colour: blue
level: 2
---
```

## `hz` · Measure the arrival rate

Counts the messages that reach this computer, a line a second, until Ctrl-C or `--seconds`.
`--window` sets how many messages the rate is taken over.

```sh
pai hz body/joint_states --seconds 3
```

It prints:

```text
average rate: 11.38 a second (window: 13)
average rate: 11.54 a second (window: 24)
average rate: 11.48 a second (window: 36)
```

## `pub` · Publish one JSON message

Sends one message on your own topic. It is an event: only who already listens gets it.
`--latest` keeps it for whoever listens later.

Both `pub` and `call` check JSON before connecting. Quote the whole value, use double
quotes inside it, and use finite numbers or `null`; `NaN` and `Infinity` are not JSON.

```sh
pai pub demo/hello '{"n":1}' --latest
```

It prints:

```text
sent on demo/hello
```

## `call` · Request one service result

Sends one JSON request and prints the answer. For a gesture or move on `body/mood` it prints
`sent: true`, then waits for the body: `played`, or why it was dropped. `--no-wait` skips that
wait. `--timeout` (default 30 s) ends your wait, not the request.
An answer with `ok: false` is printed and `pai call` exits 1.

```sh
pai call body/mood '{"gesture":"nod"}'
```

It prints:

```text
sent: true
played nod
```

Stand the lamp fully first: a folded lamp answers `sent: true` to `body/gaze` and doesn't move.
A group's name, such as `pai call skills`, lists the services in it and how to call one.

## `say` · Have the robot say a sentence

From a clone for now: the released PhysicalAI SDK has no `pai say` yet.

```sh
pai say 'Time for a short walk.'
```

The words are said as written (`voice/say`). It prints the robot's answer, and fails when the lamp
didn't say them (muted, dropped or refused), saying why.

## `fast` · Ask the voice model

Think fast: one line from the robot's chat model, as the lamp, in about a second. `--system` adds
your own instructions; `--no-persona` makes it a plain model call. It only prints the answer;
`--say` has the lamp say it too, once it is printed.

```sh
pai fast 'Give me one short desk-break tip.'
```

It prints:

```text
This is a stand-in answer: no model runs on the simulated lamp.
```

## `slow` · Follow an agent task

Think slow: hands a task to the robot's agent and prints its states, its steps where the lamp sends
them (`pai sim` does, a lamp as shipped doesn't), then its answer.
A state that lasts repeats every 10 seconds with the time so far. Ctrl-C or `--timeout`
(default 600 s) ends your wait, not the task: don't send it again.

```sh
pai slow "Check tomorrow's weather."
```

It prints:

```text
queued
starting
working
step 0: Reading the request
step 1: Looking it up
step 2: Writing the answer
Here is a stand-in plan, as no agent runs here. Tomorrow looks sunny, 24 C. This evening, first take a short walk while it is still light. Then cook something simple and eat it away from your desk. Last, read for twenty minutes with the lamp dimmed warm, and go to bed early.
```

`--say` has the lamp say the finished answer, as its task news says things: at a quiet moment,
with someone there. Without it the lamp says nothing, except a lamp from before the 3 Dec
evening build, which says every answer: then the first line is a `note:` saying so, before the
task starts (with `--json`, a `{"note": ...}` line).

## `move` · Play your own poses

Plays frames of degrees from standing: head pitch (up), head roll, base yaw (the robot's right),
shoulder, elbow. A move starts and ends at zero and lasts 1.5 to 10 seconds; `--step-ms` is the
time between frames. It waits for the body, then prints `played` and the name, or fails with why
the body dropped it. `--no-wait` only sends it.

`body/joint_states` lists the joints in another order, `base_yaw`, `shoulder`, `elbow`,
`head_roll`, `head_pitch` (radians): read them by name, not by a frame's place.

```sh
pai move '[[0,0,0,0,0],[0,0,15,0,0],[0,0,0,0,0]]' --step-ms 1000 --name team-turn
```

It prints:

```text
played team-turn
```

- **The name** works like a filename: new frames under it replace the move. The body keeps 64
  names until it restarts.
- **Reach:** the base turns about ±22°; head pitch goes about 13° up and 1° down; roll is fixed.
  Other lamps may differ. A move past it is refused, saying the joint and both angles.
- **A folded lamp** takes 5 to 7 seconds to stand and may drop its first move. Stand it fully
  first, and don't send a dropped move again by itself.

## `mirror` · Open the robot's page

Prints the address of Mirror, the robot's live page, and opens it in your browser. `--no-open`
only prints it. On a Mac, the browser needs Local Network access too.

```sh
pai mirror
```

It prints:

```text
http://192.168.1.42:8765/
```

## `forward` · Reach the robot through this computer

For a Mac terminal that Local Network keeps from the lamp (under tmux, SSH or an agent). In a
terminal that does reach it, run:

```sh
pai forward lamp-1a2b.local
```

Keep it running, and paste the `export ROBOT=127.0.0.1:…` line it prints into the other
terminal. Use that address for Mirror too. `--port` fixes the port; Ctrl-C ends it.

## Under tmux or SSH on a Mac: an SSH tunnel

macOS's Local Network can't be allowed for a tmux server, nor for what SSH starts, so there
`pai doctor` says `No route to host`. With no terminal that reaches the lamp for `pai forward`,
carry the robot's port through SSH instead. In another terminal, with the robot's address:

```sh
ssh -N -L 8765:127.0.0.1:8765 <user>@<lamp address>
```

Keep it running, and in the first:

```sh
export ROBOT=127.0.0.1:8765
```

A lamp on another port keeps it at both ends: for `192.0.2.10:9876`, `pai doctor` gives
`ssh -N -L 9876:127.0.0.1:9876` and `export ROBOT=127.0.0.1:9876`.

## `sim` · A simulated lamp, with no lamp

Runs a virtual lamp on this computer until Ctrl-C. A test stand-in: the [simulated lamp](../README.md#1-set-up) is closer. Run:

```sh
pai sim --port 51234
```

In a second terminal, select that port and try it. The last line is a clap, for a program
listening for one:

```sh
export ROBOT=127.0.0.1:51234
pai doctor
pai pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'
```

**[Play a moment](simulator-scenes.md)** in the simulator checkout. List places with
`pai sim scene` and moments with `pai sim play`. Try `pai sim play desk-greeter --speed 4`
to watch a visitor arrive and leave in ten seconds.

**Change the room (rc5 checkout, macOS and Linux).** Open `pai mirror` and run these
in another terminal. Only the local simulator changes. If several are running, use
`pai sim status` and add the port, for example `pai sim air stuffy --port 51234`.

```sh
pai sim people 0
pai sim people 1
pai sim touch pet
pai sim hear clap
pai sim air stuffy
pai sim air fresh
```

Read `room/presence`, `air/state` and `ears/level` at any time. Start listening to
`controls/touch`, `controls/pet` or `ears/sudden` before the pet or clap. These events
happen once. Mirror keeps the last touch and sudden sound on screen.

It has the robot's topics and services with made-up answers, and `pai deploy` works on it; nothing
moves or speaks. Its body holds a move to the robot's reach, as a lamp does: one past it is
dropped, in the body's words (`pai move` says why). So is a gesture the body doesn't have.
`--drop` makes the body drop every gesture and move, as a hand on the lamp does: use it to test
your program's `except pai.ServiceError`. The light's seven functions on `actions/call`
answer as a lamp's do. `pai deploy` runs a program as the lamp runs it, isolated
(`python -I -S`), with only the lamp library on its path: a package from this computer, such as
`pip` or `numpy`, fails to import there as on a lamp, whose Python 3.11 has none. It still runs
on this computer's Python. It is on port 8765, or a free one if that is taken; `--port` names
another. `pai mirror` shows it in 3D; `--mirror DIR`
serves another Mirror build. More in [Concepts](concepts.md#real-lamp-and-simulated-lamp-pai-sim).

From PhysicalAI SDK 0.1.62 it writes what the lamp would do, as it does it (with `--background`, into its
log):

```text
sim: says: Welcome back
sim: nods (3.1 s)
sim: plays the move "kit-sway" (2.0 s): looks up 8°, turns right 18° and turns left 18°
sim: light red, level 1
sim: does not play "moonwalk": not a gesture this body has
```

`body/joint_states` follows a gesture or a move while it plays, and (PhysicalAI SDK 0.1.69) a mood for
1.5 s after it is said: `listening` lifts and tilts the head, `thinking` looks away and up,
`reading` looks down. As on a lamp, it follows a face (`body/gaze`) only while `listening` or
`speaking`, so say the mood first and keep saying it. `camera/jpeg` is a still test picture twice
a second: the simulated lamp has no camera. `ears/level` is a quiet room ten times a
second (PhysicalAI SDK 0.1.73), until you publish your own, which then stays; `light/state` is said once a
second (none of these three with `--fast`). A lamp answers `body/mood` and
`body/gaze` with `{"sent": true}` whatever they hold, and its body then drops what it cannot
read; the simulated lamp refuses such a request and says why (PhysicalAI SDK 0.1.62).

Think fast and slow give stand-in answers. For real ones (PhysicalAI SDK 0.1.113rc5), put
`PAI_RELAY_KEY=...` in a `.env` in the folder you start `pai sim` from, or in `~/.lampos/.env`,
or export it. What the simulated robot says is then spoken on your computer, through the relay
(`PAI_SIM_SPEAKER=silent` turns that off), and you can talk to it in its terminal: type a question,
or press Enter, speak and press Enter again (the microphone needs `pip install sounddevice`). `pai sim` says whether the relay accepts the key and never prints it. `--fast`
never uses it, and a program you `pai deploy` to the simulated robot is not given it.

In `pai mirror`, simulated rooms leave your computer's camera and microphone alone.
Open the room gallery on your local simulator and choose **LIVE** to use them.
The top-right icons control the camera, microphone and speaker. Your programs
can read the webcam on `camera/jpeg` without a key. With a relay key, choose
**Send recent speech** in the menu to submit up to a minute of microphone audio.
Switching rooms releases the devices and clears the replay.

What the robot says is heard once: in Mirror when a page is open and can play sound, otherwise on
your computer. Muting the speaker in Mirror mutes both, until you unmute it or close the page.

To keep it running in the background on macOS or Linux (also Windows in the rc5 checkout):

```sh
pai sim --background
pai sim stop
```

The first command leaves the lamp running after the terminal or SSH session ends.
In the rc5 checkout it shows the next two commands.

```text
Starting your virtual lamp... done

Watch it in your browser:
  pai mirror

Stop it:
  pai sim stop
```

A second `--background` uses the same lamp. `pai sim stop` ends it and the programs deployed on it. With none in the background it ends one
running in a terminal (PhysicalAI SDK 0.1.69); with several, `pai sim stop --port N` says which.
`pai sim status` names yours that run, and where (PhysicalAI SDK 0.1.85). In a script,
`eval "$(pai sim --background)"` sets `ROBOT` to it, whatever its port.

## `mcp` · Your robot as tools for an agent (0.1.58)

An MCP server on stdio: an agent on your computer, such as Claude Code, starts it and uses your
lamp. It needs PhysicalAI SDK 0.1.58 or later (`pai --version`). In Claude Code:

```sh
claude mcp add lamp -- pai mcp --robot lamp-1a2b.local
```

Claude Desktop (`claude_desktop_config.json`), Cursor (`.cursor/mcp.json`) and other clients take the
same as JSON. Give `pai`'s whole path (`command -v pai` says it): an app does not see your terminal's
PATH. Add `"--allow-actions"` to `args` for what the table below says it adds.

```json
{
  "mcpServers": {
    "lamp": { "command": "/home/you/.local/bin/pai", "args": ["mcp", "--robot", "lamp-1a2b.local"] }
  }
}
```

No agent to try it with? Call a tool yourself, on a lamp or `pai sim`, with `ROBOT` set (PhysicalAI SDK
0.1.80). With no tool named it lists them:

```sh
pai mcp --try --allow-actions
pai mcp --try voice_say '{"text": "Hello"}' --allow-actions    # "outcome": "spoken"
```

With no flag the agent can only look: `lamp_topics`, `lamp_describe`, `lamp_read`,
`actions_tools`, `apps_list`, `skills_list`, `skills_tools` and `skills_check`. Two flags give it
more:

| Flag | Adds |
|---|---|
| `--allow-actions` | What moves, speaks, lights, deploys, removes, spends a model call or writes: `voice_say`, `body_mood`, `actions_call`, `apps_deploy`, `lamp_publish` and the rest. Each says what it does at the head of its description. A `body_mood` gesture or move the body drops is the tool's error, with the body's reason. |
| `--allow-private` | What holds people's words, pictures or faces, which your agent would send to its model: topics such as `voice/heard`, `camera/jpeg` and `humans/faces/tracked`, app logs, and reminders. A topic this PhysicalAI SDK doesn't know, a program's own included, counts as private. Publishing on `privacy/…` or `voice/permission` needs it too. |

`eyes_who`, `schedule_call`, `tasks_call` and `lamp_socket` need both. There is one tool for each
[service](../reference/services.md), with its fields; `lamp_read` gives up to 20 messages of one
[topic](../reference/topics.md) within 30 s. A picture or sound inside a message is given as its
size, with `--allow-private` too: the agent gets `camera/jpeg`'s picture itself only when its call
says `"picture": true` (4 at most). Without `--allow-private`, `actions_call` runs the light,
volume, `set_timer` and `set_reminder` functions only. The flags keep an agent from acting or reading by accident. They are not a
lock: the robot's door asks no password, and a program you let the agent deploy can read all of it.

`pai mcp --help` lists the flags. Ctrl-C or the agent closing its input ends it.

## `deploy` · Put a program on the lamp

Deploy a single Python file or a folder with `main.py` (up to 5 MiB) to your robot or
to `pai sim`. To deploy to a virtual lamp on macOS or Linux, run
`eval "$(pai sim --background)"` in the terminal you use below. The full virtual lamp bundle does not host programs.

On the robot, your program can use Python’s standard library and `pai`.
Packages installed on your laptop are not copied.
To call a web API, use `urllib.request`.
An app's folder (`app.json` and `src/`) is not a program: it goes with [`lamp app push`](ship.md).
`--name` and `--entry` change its name and the file to run. Save this as `heartbeat.py`:

```python
import time

import pai


def main():
    while True:
        print("Heartbeat", flush=True)
        time.sleep(1)


pai.run(main)  # Ctrl-C ends it quietly; pai stop ends it on the lamp
```

If it crashes, `pai logs NAME` shows the error and `pai stop NAME` stops the restarts; fix the file
and deploy it again. If you interrupt a deploy, start, stop or removal, check `pai apps` before
retrying: Ctrl-C stops your wait, and the lamp may still finish the request.

```sh
pai deploy heartbeat.py
```

It prints:

```text
deployed heartbeat: 1 file, 187 bytes, runs heartbeat.py
started heartbeat; pai logs heartbeat -f shows what it says
```

A program that fails starts again, after 1 second, then 2, 4, up to 30. One that ends with
exit 0 is finished, until `pai start` or the next deploy; `--always` starts it again after any
exit. In a deployed program, `pai.deployed()` gives its name. A lamp whose library is older than
yours gets yours with the program, about 1 MB, and `pai deploy` says so in one line: `shipped
physical-ai-sdk 0.1.46 with the program; the robot has 0.1.23`.

## `apps` · List deployed programs

Each program's name, state, pid, restarts and last exit. A state is `starting`, `running`,
`restarting`, `stopping`, `finished` or `stopped`.

```sh
pai apps
```

It prints:

```text
name       state        pid    restarts  last exit
heartbeat  running 0 s  84333  0
```

## `logs` · Read app output

Prints a program's last lines, up to 200, and ends. `-f` goes on with each new line until
Ctrl-C; `--seconds` goes on for that long.
Long lines come in chunks of at most 16 KiB; only the latest 200 lines or chunks are kept.

```sh
pai logs heartbeat
```

It prints:

```text
[bridge] deployed
[bridge] started, pid 84333
Heartbeat
```

## `stop` · Stop an app

Stops the program; it stays on the lamp.
If the reply still says `stopping` or `running`, it exits 1: check `pai apps` and `pai logs NAME`.

```sh
pai stop heartbeat
```

It prints:

```text
stopped heartbeat
```

## `start` · Start a saved app

Starts a stopped or finished program again.

```sh
pai start heartbeat
```

It prints:

```text
started heartbeat
```

## `rm` · Remove an app

Stops the program and removes it from the lamp.

```sh
pai rm heartbeat
```

It prints:

```text
removed heartbeat
```

## `skill` · Put a Physical Skill on the lamp

For a Physical Skill: a folder with `SKILL.md` and `skill.toml`, at most 512 files and 1 MiB.
It needs a real or simulated lamp; `pai sim` runs no Physical Skills. [Part 2](tutorials/skills/01-on-your-lamp.md)
walks six.

- `check` asks the lamp whether the skill is ready; nothing goes on the lamp.
- `push` puts it on the lamp. It stays when SDK access is turned off.
- `ls` and `rm` list and remove the skills you pushed, never the robot's own.

Not ready or refused, `check` and `push` say why and exit 1.

```sh
pai skill check pep-talk
```

It prints:

```text
pep-talk 1.0.0: ready to push. It may use: speak, light, body. The voice's model may call it in a conversation, as its function pep_talk.
```

With `pai sim`, the second line of the push output explains that the simulator stores the skill but cannot run it.
You can list or remove the skill, but trying to run it returns `ok: false`.
An exit code of zero means the service replied. Check `ok` to see whether it accepted
the request. Use a real robot or the [full virtual lamp](../../os/crates/sim/README.md#without-a-build-or-docker)
to run the skill. After pushing, wait for `pep_talk` to appear in `pai call skills/tools`.

```sh
pai skill push pep-talk
```

It prints:

```text
pushed pep-talk 1.0.0 (on)
  it moves the robot's body; changes the light; speaks and plays sounds
```

```sh
pai skill ls
```

It prints:

```text
name      version  on   function  pushed
pep-talk  1.0.0    yes  pep_talk  9 s ago
these are the skills pushed from a laptop: the robot's own aren't listed here
```

```sh
pai skill rm pep-talk
```

It prints:

```text
removed pep-talk
```

## `app` · Send an app to the Store

For an app (format 2, [docs/apps.md](../../os/docs/apps.md)): a folder with `app.json`, `src/`, and
`assets/` and `skills/` if it has them. These are the SDK's `lamp app check|pack|submit` and
`lamp login|logout`, with the same rules and the same messages. `check` and `pack` run on this
computer; `login` and `submit` talk to the Store. None of them needs a robot.

- `check` checks each folder, or packed `.tar`, as the Store's reader does. If it finds an error,
  it exits 1.
- `pack` writes the Store's unsigned tar, `NAME-VERSION.tar`, or the path `-o` names. The Store
  signs the package when it approves the app.
- `submit` runs the check, then uploads the app for review, where it stays unlisted. It sends
  nothing if the check refuses the app. `--icon`, `--cover`, `--title`, `--description` and
  `--category` set the Store's listing.
- `login` signs in with your Autonomous account through an emailed code, never a password.
  `logout` forgets the sign-in.

`pai login` keeps its sign-in where the SDK keeps it: `~/.config/lampos/store.json`, or under
`PAI_HOME` (or the older `LAMPOS_HOME`), with mode 0600. A sign-in from either tool works for both. `PAI_STORE_TOKEN`
(or the older `LAMP_STORE_TOKEN`) overrides the kept sign-in. `--staging`, or `--store URL` and `--account URL`, choose another Store
than production's. The SDK's `lamp app status` follows the review. Checking a `skill.toml` needs
`jsonschema`: `pip install 'physical-ai-sdk[check]==0.1.113rc8'`.

These examples assume an existing app folder named `gym-coach`. Substitute your app’s path. See [the app format](../../os/docs/apps.md) for the required files.

```sh
pai app check gym-coach
```

It prints:

```text
gym-coach: warning: README.md: not packed: an app's files are src/, assets/ and skills/
gym-coach: ok, an app (format 2)
```

```sh
pai app pack gym-coach
```

It prints:

```text
gym-coach-1.0.0.tar: gym-coach 1.0.0, 11776 bytes, sha256 7fdeda59…abfb8f (unsigned: the Store signs it at approval)
```

```sh
pai login
pai app submit gym-coach --title "Gym coach" --icon icon.png --cover cover.png
```

The check's lines come first, then the Store's answer:

```text
1	gym-coach 1.0.0	pending	unlisted
submitted: a reviewer reads it next; `lamp app status` (the SDK's) follows the review
```

## Output and exit status

`--json` prints JSON Lines: one document a line, a failure too. A waited `pai call body/mood`
prints two: the answer, then the body's word on whether it played.

| Exit | Meaning |
|---|---|
| 0 | done; also Ctrl-C on a stream (`echo`, `hz`, `logs -f`) |
| 1 | the command failed |
| 2 | wrong usage |
| 3 | the robot can't be reached |
| 130 | Ctrl-C before a one-shot command ended (`call`, `move`, `slow`, `echo --once`) |

Ctrl-C ends your wait only: a move, a line or a task the lamp already has goes on.

More: [the Python library](../python/README.md), [Concepts](concepts.md), and whole programs in
[Part 4](../README.md#part-4-build-full-programs).
