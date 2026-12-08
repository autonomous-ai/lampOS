# lampos (JavaScript): program a lampOS lamp from your computer

The Node client for the lamp's v1 control protocol
([docs/control.md](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/docs/control.md),
messages in
[control.schema.json](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/docs/control.schema.json)).
Same names as the Python SDK, in camelCase, with promises. It runs on your
computer, never on a lamp. Node 20.11 or later.

**New here?** [docs/develop.md](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/docs/develop.md) is the 10-minute quick-start: the fake lamp, a first program, pairing, lamp-mcp and skills.

**On a customer lamp today (the stable build as lampos-stable serves it; the newest the GUIDE names is 12587, 13 Nov 2026):** lamp-control is on every lamp,
and answers once the owner turns on developer access in the app. Five gaps,
and what to do ([more](../README.md#on-a-customer-lamp-today)):
- **Play and a look at a face:** `play` of a pushed skill's recorded move works from build 12171 (on 11913 and before it is refused, "not routed yet: waits for client packages"). `look` at `'face'` ends `dropped`, "this lamp's gaze is not measured, so it cannot look at a face" on a customer lamp (stable 12587: no `--gaze` in `lamp-body.service`); it turns toward a face only on a lamp with a measured `--gaze`, where it can still end "no face in view"; `look` at `'name'` is refused, "not in this release: look at who said the lamp's name (the lamp has no sound direction)". Look at `'ahead'` or an angle, or send your own frames as `move`.
- **A motion's end:** `{ wait: true }` on `gesture`, `move` and `express` resolves at the body's `done` from stable 11716; on 11450 and older it resolves when the lamp takes the motion, not when it ends.
- **Limp and pose:** the body's limp and hold-a-pose can't be reached from a computer.
- **No mDNS:** `lamp find` finds nothing. Pair with `--host lamp-xxxx.local` (the lamp's host name) or its IP address; the address is kept for later connects.
- **Event times are UTC:** `at` ends in `Z`. Convert to local time yourself: `new Date(event.at).toLocaleString()`.
  Key a "today" by your own clock (`new Date().toLocaleDateString('en-CA')`, `2026-11-10`), not by
  `toISOString().slice(0, 10)` or `at`'s date: UTC's day turns over at 08:00 in Shenzhen.

From 11450 on: skill push (from 11091; the Python SDK's `lamp skill check` works anywhere), `joints` for `roll`, `shoulder` and `elbow` (the lamp must be standing), a head tap and pet as `touch` events, `body.state`, and a new motion that replaces the one playing instead of being refused `busy`. A `look` on a resting lamp ends `finished` or `clamped` with where the head stopped.

## Changes

- **0.2.0:** `await lamp.get(...)` returns the states asked, by name
  (`{"presence": {...}, "light": {...}}`), as lamp-control's reply carries them
  under `state`; 0.1.0 returned the whole reply. A `light` or `mood` the lamp
  hasn't heard yet is `null`, on the fake lamp too.

## Install

It isn't on npm yet. Clone this repository's `lamp-voice` branch (the
default branch; `main`, the older V1, has no SDK), then install it in your project:

```sh
git clone --branch lamp-voice https://github.com/autonomous-ai/lampOS.git /path/to/lampOS
npm i --install-links /path/to/lampOS/lampOS/sdk/js   # a copy, not a link, so Node finds its ws; the clone, then its lampOS/ folder
```

`npm install lampos` from the registry fails: install from the checkout, as
above. Finding by mDNS finds no lamp yet: no build announces itself yet.

## Try it with the fake lamp (no lamp needed)

`lampos fake` (also `lamp fake`) starts a fake lamp on this computer with every grant, pairs this
computer with it at once, and every 10 seconds says a person arrived, the
phrase "good night lamp", and the person left, printing what it is asked.
Keep the trial apart from real pairings with its own `LAMPOS_HOME`
(the fake makes its certificate with `openssl`):

```sh
# terminal 1 (from lampOS/sdk/js, after npm install)
LAMPOS_HOME=/tmp/lampos-try npx --no-install lampos fake
# terminal 2 (the same folder)
LAMPOS_HOME=/tmp/lampos-try node examples/greet.js
```

Terminal 1 then shows `asked {"op":"gesture","name":"greeting"}`. Every
example runs this way: `tour.js` (every kind of call, one step at a time; with `lamp fake --everything` nothing is refused), `greet.js`, `follow.js`, `follow-hand.js` (with `lamp fake --hands`), `heat-watch.js` (a pulsing orange light once when a joint runs hot: `body.state`'s `temp_c`), `desk-health.js` (keeps the minutes of stuffy air in a note per day, says one line and glows orange after two minutes of it, puts its own light out when the air clears: `air`, `light`, `speak`, `notes`), `visitors.js` (counts the day's arrivals in a note, says nothing when someone comes, and says the count when asked "how many visitors": `look`, `hear`, `speak`, `notes`), `posture.js` (one small slow head tilt when someone has sat at the desk for a long stretch, counted in a note; says nothing: `look`, `body`, `notes`), `notes.js` (a run counter kept in a note on the lamp), `phrase.js`, `pomodoro.js`,
`ci-light.js`, `ask-the-person.js`, `camera.js` (needs a pairing with the `camera` grant, which the owner adds with a new pairing code that names it or by changing the grants of the paired computer, so without it the call is refused `no_grant`; saves `snapshot.jpg` and a stream's `last-frame.jpg`), `curious.js` (a move of your own from poses), `touch.js` (a tap lights the ring, a pet is answered with a feeling; a tap reaches a program from the next build), and `push-skill.js ../examples/hello-skill` (a pairing with `skills` and `speak`).

It answers as a lamp does today: `gesture` and `move` with `{"to": "body"}`,
`express` as the feelings skill's move and light, `say` and `sound`
(`hum`, the lamp's own short hum) with `{"to": "voice"}` and their `done`,
`startTurn` with `{"to": "voice"}` and its `done`, `endTurn` and
`setListening` as lamp-control does (`fake.handOnHead()` lifts a mute),
`look` at `'ahead'`, `'hand'` or a yaw and pitch, and `joints` naming only
`yaw` and `pitch`, as stable 10824 took them; and `play`,
and `joints` naming `roll`, `shoulder` or `elbow`, refused (`refused`, "not
routed yet: waits for …"), in lamp-control's own words. The fake takes what stable 10824
refused: a skill push, and a motion asked while another plays (stable 10824
answered `busy`). `--everything` answers every op instead.

## See the lamp as it stands: the twin

`examples/twin/` draws the lamp in 3D from its rigged CAD and `model`, moving
with `body.state`, the ring as 32 lights round the head: each one pixel of
`light.shows.pixels` when the lamp says them (32 of `#rrggbb`: a lamp says them while a paired computer holds its
own pixels, `lamp.ring(...)`, and the ring draws that light; the virtual lamp does, a lamp from before does not),
else the light's colour on all 32. Dragging a joint's slider
sends `joints` under a body lease, and the lamp follows.

```sh
node examples/twin/server.js --fake   # no lamp: a simulated body
node examples/twin/server.js          # the paired lamp (needs the body grant)
# then open the URL it prints: http://localhost:8737/?t=TOKEN
```

The page and its live link answer only with that token, made fresh at each
start, and the live link only from the page's own origin. Any website open in
the browser can reach localhost, so without them one could drive the lamp.

The virtual lamp's page (`virtual-lamp.js`, `try.js`, the container) runs the twin with `--no-key`: the URL is plain, `http://localhost:PORT/`, with
no `?t=`. It is still on 127.0.0.1 only, still refuses any Host but its own (a page reached under another name), and still takes the live links
(`/live`, `/world.ws`, `/screen.ws`) and any request that names an Origin only from its own origin, so another website open in the same browser cannot
drive the lamp or its microphone. `--lan` / `--lan-address` put it on the network again, and then it keeps its token; a page for a real lamp (`--real`)
always does, and `--no-key` does not start with either.

It needs the CAD from the repository (`git lfs pull`, or `--glb PATH`). Two
limits for now: the lamp sends `body.state` 12.5 times a second and the page
eases between frames, and of `joints` the lamp takes `yaw` and `pitch` only,
refusing `roll`, `shoulder` and `elbow` until the body's own goal stream. A
slider is a joint's degrees from its home, the same `body.state`,
`get('body')` and `joints` use. Its "Calibrate"
panel sets each joint's zero and direction against the real lamp, for
lamp.model.json.

The room: with the MuJoCo virtual lamp (`lamp-sim run DIR --mujoco ...`, its body `tools/mujoco/world/mujoco_body.py`), the twin started with `--stim-dir DIR`
reads the room's frames from `DIR/world-stream.sock` (one JSON line per frame: a person stand-in and a few objects, in metres from the lamp's base) and
sends them to the page on `/world.ws` (the page's token and origin, as `/live`; nothing the page says on it is read). The page draws a table, walls, the
objects round the lamp (and the person stand-in only with `--stand-in`; without it the page leaves a person out whatever the body sends); with no such socket it shows the lamp alone and stays quiet. `--screen-camera` (a flag, no value) makes the room's
front wall a screen showing the lamp's own camera (`/camera.jpg`), cover-fit over the whole wall (its aspect kept, the overflow cropped at the edges, no bands); with the lamp-sim stand-in's `--camera` that is the lamp's camera, a few pictures a second,
so the camera's window stays open for as long as the page is. It is off unless asked for.

On a real lamp (`examples/twin/try.js --real`) the shoulder's and the elbow's slider range is what the body takes, not the servos' span.
Without the app's reach that is from its fold to its stand (`get('body')`: `stands`, `folded_counts`, `stand_counts`): a holder's pose
above the stand is cut to the stand, so the page draws it "not yet" and says the cut on every step. With it (`get('body')`'s `app_reach`
true: `LAMP_BODY_APP_REACH` under the lamp's reach map, #9088) a holder's pose takes the arm past the stand, `min_deg`/`max_deg` are that
reach, and the page draws no stand cap.

## Check a lamp against the fake: conformance

`conformance/conformance.js` runs the same thirteen steps (state, light, gestures,
looks, a lease, `say`, `stop`, and the refusals for a bad colour, level, gesture
name and a look without a lease) through the public SDK only, and prints for each
whether it was taken, the refusal's code, the reply's field names and the time it
took. It never touches a lamp's internals, so it runs against any lamp: a real
one, the virtual desktop lamp, or the SDK's own fake.

```sh
node conformance/conformance.js            # the paired lamp (LAMPOS_HOME)
node conformance/conformance.js --fake     # the SDK's fake
node conformance/conformance.js --compare  # the paired lamp against the fake; exit 1 if a step differs
# the first and third need a paired lamp (LAMPOS_HOME); without one they say so and exit 2
```

Against a real lamp the script acts: `say hello` speaks aloud, `gesture nod` and the
looks move the body (a resting lamp stands up first), and `light green` changes the ring for a
second and a half. Run it where that is welcome, or with `--fake`.

A step differs when it was taken by one and refused by the other, refused with
another code, or answered with other fields; times are shown, never compared. A
step needing a grant the lamp did not give is skipped. A look on a resting lamp
ends `cut_short` on a real body, which the fake does not do, so that step is listed
as an expected difference.

## The virtual desktop lamp, in one command

```sh
tools/virtual-lamp.sh            # from lampOS/: builds the lamp's parts once (about 25 minutes), then starts everything
tools/virtual-lamp.sh --camera --microphone    # the host's camera and microphone too (off unless given)
```

`tools/virtual-lamp.sh` builds `lamp-sim`, `lamp-body` and `lamp-control` once into `~/.cache/lampos-virtual` (in a checkout of its own, so
changing your branch meanwhile cannot break the build; unchanged code is never built twice), then runs `examples/twin/try.js` on them: one
URL, printed once. `LAMPOS_VIRTUAL_BIN=DIR` uses a folder of prebuilt parts and skips the build. The lamp takes a computer's own sound
(`speaker.stream`, played on this computer) unless you give `--no-speaker`. **Linux only for now**, prebuilt parts included (`lamp-body` runs only there): there is no one-command start on a Mac yet. `--glb PATH` gives the 3D model when the checkout has none (a Git LFS pointer). The two steps below are what it runs.


`examples/twin/virtual-lamp.js` starts `lamp-sim` (`crates/sim`) (the real `lamp-control` and
`lamp-body` on a simulated body, [simulator-lamp.md](../docs/simulator-lamp.md)), pairs this computer
with it in a keyring of its own, and opens the twin on it: a lamp on your desktop, drawn in 3D, that
the SDK, lamp-mcp and your programs drive like a real one.

```sh
cargo build -p lamp-sim -p lamp-body -p lamp-control -p lamp-skills   # from lampOS/ (lamp-skills: without it skill push is refused)
node examples/twin/virtual-lamp.js --lamp-sim ../../target/debug/lamp-sim
# prints the twin's URL and opens it; Ctrl-C stops the twin and the lamp
```

Options: `--bin-dir DIR` (where `lamp-body` and `lamp-control` are, default beside `lamp-sim`),
`--dir DIR` (the lamp's folder, short and private, default `~/.lampsim/virtual`), `--port N` (the
lamp's door on 127.0.0.1, default 7731), `--twin-port N` (default 8737), `--camera=always` and
`--microphone` (the host's, off unless given), `--no-open`, `--browser` (a tab of the default browser instead of the
window of its own the twin opens in where Chrome, Chromium or Edge is installed). It pairs afresh under `DIR/sdk` at each
start (the lamp makes a new certificate then); to drive the lamp from your own program too, run it
with `LAMPOS_HOME=DIR/sdk`. Linux for now (the real `lamp-body` runs only there).

### Try it from a browser: `try.js`

`examples/twin/try.js` is the same virtual lamp with a page to play with, on one URL for any device on your
network: the 3D twin, a control panel whose every button is one SDK call (gesture, express, light, light off, say,
look, move, sound, stop), buttons for the room (someone arrives or leaves, a phrase, a tap or pet, a hand, a sound,
stuffy or clear air: `lamp-sim people|hear|touch|hand|sound|air`; a click on the lamp's head in the picture is a tap, a hold of 0.6 s a pet), and a log of the lamp's events and the answer
to each call, a refusal in the lamp's own words.

```sh
node examples/twin/try.js --lamp-sim ../../target/debug/lamp-sim     # prints the URL; Ctrl-C stops and cleans up
```

With `--page-audio` the page is the lamp's microphone and speaker (a laptop or a container with no host microphone): a button on the page asks the browser's own permission, sends the microphone to the lamp as 16 kHz sound and plays the lamp's voice; muting stops the microphone's tracks, so the browser's recording light goes out. It is off unless given, and anyone on your network who has the page's link can then speak to the lamp from their browser. See `crates/sim/README.md` (`--page-audio`). The page's "Sound" button starts on: a browser lets a page make sound only after a click, a tap or a key, so until the first one anywhere in the page it says "Sound: on, click anywhere to hear the lamp", and that first gesture unlocks it. It also makes the page the lamp's speaker alone (no microphone, no prompt) when a real voice runs behind it (`--real-voice` with the keys its route needs: `main.gemini` for the Live route, the relay key or the own set for `--real-voice=second`): the lamp's own voice plays there and the browser's stays quiet; without one the lamp has no voice to play, and the browser reads its lines. Turning it off lets go of the speaker.

The lamp runs in a private folder (`~/.lampsim-try-PID`, 0700) and listens on 127.0.0.1 only; the page is the one
thing on the network (with `--lan`; without it the page is this computer's only, and needs no key) and then answers only with the token in its URL. The camera and the microphone are off: the lamp
has neither grant, so no picture of the room is ever on the page. `--camera` and `--microphone` turn them on for
one run (the host's, opened only while the lamp's own mark shows): then the page can show the room, over plain
HTTP, to anyone on your network who has the link. It has `speech`, so the event log shows every line the lamp says out loud (`lamp.said`): never a person's. The virtual lamp tells a computer's own `say` (a word-for-word line) as `lamp.said`; its replies and cached phrases it has none of (it has no model). The page is plain HTTP: the token in its URL can be read by anyone who can sniff your network (use a network you trust). `LAMPOS_HOME=<folder>/sdk` points a program of
your own at the same lamp.

Every button is one entry of the table in `examples/twin/controls.js` (a label, its fields, and the SDK call it makes, or the `lamp-sim` stimulus), and the page is drawn from that table: a new SDK feature is a new entry there, and `test/try.test.js` runs every entry with its defaults.

### The examples against a running lamp

`conformance/examples.js` runs the SDK's examples as programs against the paired lamp and checks
what the lamp shows: `ci-light.js pass` leaves the light green, `pomodoro.js` warm, and `greet.js`
moves the body when someone arrives, `phrase.js` warms the light when its phrase is heard, `air.js` turns it orange on stuffy air. Each must print no error. The fake lamp's own test
(`test/examples.test.js`) checks what an example asked; a real lamp cannot be asked that.

```sh
node conformance/examples.js --sim ~/.lampsim/b --lamp-sim target/debug/lamp-sim   # the virtual desktop lamp
```

`--sim DIR` is the virtual lamp's folder: the examples that wait for the room get it from `lamp-sim people|hear|hand|air`
(someone arriving, a heard phrase, a hand, the air), and are skipped without it. What is left (a camera, a skill
folder, a look at a face) is in `NOT_YET` with what each waits for. A row that fails is run once more and said (`first run FAILED ...`, then `ok (on its rerun)`), so a loaded machine's missed debounce does not fail a run and a flaky row stays visible; `--no-rerun` turns it off.

## Pair with a real lamp

Run the command as `npx --no-install lampos …` (or from `node_modules/.bin`),
in a project with `lampos` installed: npm has an unrelated package called
`lamp`, and a plain `npx lamp` outside such a project would offer to install
it.

```sh
npx --no-install lampos pair 12345678 --pin 3f9a… --host lamp-xxxx.local   # the code and the lamp's pin (64 hex), both shown in the app
```

No lamp announces itself by mDNS yet (any build), so give `--host`: the
lamp's host name, `lamp-xxxx.local`, or its IP address. Without it, `lamp
pair` finds no lamp. The address is kept with the pairing, so
`Lamp.connect()` needs nothing more; if it changes, pass `{ host }`.

The lamp's certificate is checked against the pin before any frame is sent
(only the TLS handshake and the WebSocket's upgrade request, which carry no
secret, go first), so the code's proof never reaches another host, and the pin is inside the
proof too. There is no pairing without it. The pairing is kept in
`~/.config/lampos/` (or `$LAMPOS_HOME`, which is made private too, so point it at a folder of its own), the same folder as the Python
SDK's, so a computer paired by one is paired for both: the folder is yours
alone (0700), the key and `lamps.json` 0600, and the pin is checked again on
every connection.

## Program it

```js
import { Lamp } from 'lampos';

const lamp = await Lamp.connect();
await lamp.on('person.arrived', () => lamp.gesture('greeting'));
await lamp.closed();
```

**Move the head** (a body lease first; degrees, right and up positive; the body clamps to its reach):

```js
await lamp.withLease(['body'], async () => {
  await lamp.look({ yaw: 20, pitch: 5 }, { wait: true });                   // turn it
  await lamp.movePoses([{ pitch: 3 }, { yaw: -3 }], { wait: true });        // a move of your own, from poses
});
```

- **Events:** `await lamp.on(name, handler)` resolves once subscribed, and
  rejects with the lamp's refusal, `NoGrantError` without the event's grant:
  `person.*` needs `look`, `phrase.heard` needs `hear`. `lamp.off(name,
  handler)`. A `phrase.heard` handler given `{ phrases }` hears only those; one
  given none hears every phrase the program listens for:

  ```js
  await lamp.on('phrase.heard', start, { phrases: ['start studying'] }); // start() hears only this
  await lamp.on('phrase.heard', stop, { phrases: ['all done here'] });   // stop() hears only this
  await lamp.on('phrase.heard', log);                                    // log() hears both
  ```

  Each needs its grant:

  | event | fields | grant |
  |---|---|---|
  | `person.arrived`, `person.left` | `count`, `near` (0–1, share of the picture's height) | `look` |
  | `person.stood_up` | `side` | `look` |
  | `person.facing` | `facing` | `look` |
  | `hand` | `seen`; when seen, `x`, `y` (the palm's centre, 0–1 from the left and top), `size` (the palm's width, 0–1 of the picture's), `open`, `confidence`. By edge, at most 4 a second; `seen: false` once, 1 s after the last hand | `look` |
  | `phrase.heard` | `phrase`: one you registered (`on(..., { phrases })`), never what else was said | `hear` |
  | `name.heard` | `score`: how sure the listener was, 0–1 to a hundredth (real calls 0.90 to 1.00; a sound like the name has reached 0.94–0.98, so a program acting on its own may want 0.99) | `hear` |
  | `sound.heard` | `class`, `score` | `sound` |
  | `touch` | `kind` (`tap`, `pet`, `hold`), `where` | none |
  | `button` | `press` (`press`, `long_press`) | none |
  | `time` | your schedule | none |
  | `lamp.changed` | `lamp_state`: `talking`, `paused`, `private`, `asleep`, `muted_after_fault` (each true or false; the last is the lamp muted by its restart guard after a fault, not by the person; a lease change is a `lease` event) | none |
  | `volume.changed` | `level` (0–100), `muted`: the speaker's volume changed, whoever changed it (the person by voice or in the app, or a computer) | `speak` |
  | `lamp.said` | `text`, `by`, `source`, `cut`: a line the lamp said out loud (its fixed phrases, a computer's own say back to it, a reply said to the owner); never what a person says | `speech` |
  | `task.progress` | `task`, `n`, `kind` (`call`, `reply`, `error`), `tool`, `args`, `result`, `ok`: one step of a task this computer started with `agentTask`, sent to it alone; `args` and `result` are the agent's own words, cut short (untrusted text) | `agent` |
  | `task.done` | `task`, `state` (`finished`, `needs_input`, `stopped`, `failed`), `result` (the agent's last reply, when one was seen; untrusted text): a task this computer started has settled, once | `agent` |
  | `body.state` | `joints` (`pitch`, `roll`, `yaw`, `shoulder`, `elbow`: each `deg`, `counts`, `goal_deg`, `load`, `moving`, `temp_c`) and `lamp` (`light`, `talking`, `private`), at most 25 a second (12.5 today) | `body` |

- **State:** `await lamp.get('presence', 'lamp')` resolves with the states
  asked, by those names, as lamp-control answers them: `{ presence: {...},
  lamp: {...} }`. Behaviour change: it used to resolve with the whole reply.
  `light` is the person's own (`on`, `colour`, `level`) with `shows`, what the
  ring draws now; the fake's `shows` is the newest light asked while it lasts. `shows.pixels` (32 of `#rrggbb`,
  optional) is there only while a computer holds its own pixels (`ring`, `lightRgb`) and the ring draws that light:
  each as asked of the ring (at the `brightness`; the ring's own ceiling may draw it dimmer), and the nearest named
  light beside them. The fake says them as lamp-control does.
- **Actions:** `express`, `gesture`, `look`, `move`, `play`, `joints`,
  `light`, `say`, `sound`, `stop`, and the turn and mute calls `startTurn`,
  `endTurn`, `setListening`, and `agentTask` for the lamp's own agent. Each resolves when the lamp has taken it;
  `{ wait: true }` on a gesture, move or play resolves to its `done` when it
  has ended: `finished`, or `dropped` / `cut_short` with the body's `why`
  (the person using the lamp, replaced by a newer motion). A lamp whose
  hello `limits` don't say `motion_done` (lamp-control from before #4209)
  says nothing back for `gesture` and `move`, so there their wait resolves
  at the answer, `{"to": "body"}`.
- **A new motion cuts the one playing short:** a gesture, move or feeling's
  move asked while another plays (whoever asked it) replaces it, eased out
  from where the body is under its own caps. While the person is using the
  lamp (a conversation, a hand on it), the new one is dropped by the body
  ("the person is using the lamp"); the door has already answered
  `{"to":"body"}`. **Stable 10824 and older** refuse it instead: `busy`,
  "busy: a motion plays for N ms more", with `retryMs`. Wait `retryMs`
  and ask again.
- **Closing gives your light back at once.** When a computer's last
  connection closes, the lamp gives back the light it asked for and stops
  each `say` of yours, waiting or playing, as `stop` does: its `done` comes
  `dropped`, "dropped: stopped by its asker". A script that lights the ring and exits shows it for a
  moment only: stay connected while it should show (`examples/ci-light.js`).
- **Leases:** `await lamp.withLease(['body'], async (lease) => ...)` holds
  the body for looks, moves and joints, renewed for you, until the callback
  ends or the lamp takes it back: `lease.state`, `lease.lostWhy`. When the
  connection closes the lamp ends the lease and says nothing: `lease.state` is
  `lost`, `lostWhy` "the connection closed", at once; take a new lease on the
  new connection.
- **Following a hand:** `const following = await lamp.followHand().start()`
  (or `lamp.withHand(async (following) => ...)`) has the body follow the
  hand it sees, under a body lease of its own, waiting while the hand is
  gone, until `following.stop()`, `lamp.stop()`, another `lamp.look(...)`,
  or the lamp takes the body back. lamp-control answers it `{"to":"body",
  "follow":"hand"}` with no `done`, so `following.wait()` is told here:
  `how` and `why`. Needs `body` and `look`; each start is a look. See
  `examples/follow-hand.js`. Not on a customer lamp yet: the lamp doesn't track
  hands yet (the GUIDE's Follow a hand row, in development): nothing on the
  lamp publishes `humans/hands/tracked` and lamp-body refuses a hold that says
  `follow`; it works against `lamp fake --hands` and lamp-sim.
  A lamp that takes the look without answering `follow: "hand"` (a
  lamp-control from before #4183) is refused, "this lamp doesn't follow a
  hand yet", and the lease let go.
- **Refusals** reject with typed errors: `byCode.rate` (with `retryMs`),
  `byCode.no_grant`, `byCode.private`, ...
- **Synthetic hands:** `handTrack(path, { seconds, hz, seed })` from
  `lampos/testing` makes a track in `humans/hands/tracked`'s shape (`t` in
  µs), `handEvents(track)` the `hand` events lamp-control's watch.rs tells
  for it (by change, at most four a second, rounded to 2 places,
  `seen: false` 1 s after the last), and `fake.emitHandTrack(track, {
  realtime })` says them. `lamp fake --hands` waves a hand for 3 s after
  each arrival and answers a look at it.
- **In your tests:** `await fake.connect()` gives a `Lamp` already paired with
  the fake (its own temporary keyring, closed and removed by `fake.stop()`), so
  a test of your program needs no code, pin or `LAMPOS_HOME`:

  ```js
  const fake = await FakeLamp.start();
  const lamp = await fake.connect();
  await lamp.say('hello');
  assert.deepEqual(fake.asked('say'), [{ text: 'hello' }]);
  await fake.stop();
  ```

  The fake pairs with `body`, `light` and `speak` only, as a real pairing the
  owner chose might; an app that listens (`hear`) or reads the air needs more:
  `FakeLamp.start({ grants: 'all' })` is every grant the protocol names, or
  name your own.

  `FakeLamp` from `lampos/testing` is the same fake lamp:
  `emit`, `refuseNext`, `done`, `leaseEvent`, `requests`, `received`. Its
  `light` keeps lamp-control's pattern levels (a `breathe` at level 1 is refused)
  and answers `{"to":"ring"}`. `pulsesDropped` lists a second pulse within a
  minute, which the ring shows steady, without its pulse (and says nothing).
  A `microphoneStream` on it sends a quiet 440 Hz tone, one block every 20 ms
  (`toneBlock`); `loseAudio(n)` skips `n` blocks, said in the next one's
  `lost`, and `setPrivate()` or `setInView(2)` ends each stream with
  `microphone.ended`.
  A `speakerStream` on it takes binary frames as lamp-control's speaker does:
  `played()` is the sound it was given, `playedFrames` each frame, `speakerStray`
  the binary messages that were no stream's own, `endSpeaker(why)` ends it,
  `speakerBusy = 'the lamp is speaking'` makes the next one refused `busy`, and
  `setPrivate()` or a mute ends it with `speaker.ended`.
  A `move` it takes is one lamp-control takes: steps of 40 to 1,000 ms, 1.5 to
  10 s in all, from home and back, each joint within the body's reach and speed
  (`moveRefusal`, its words).

**When the lamp restarts** (every update), the connection closes and
`lamp.closed()` resolves. A long-running program runs under
`Lamp.keepConnected(setup)` instead: it connects, runs `await setup(lamp)`
(subscribe, take leases), waits for the connection to end, then connects
again and runs `setup` again, pausing 1, 2, 5, then 10 s while the lamp
can't be reached. It rejects at once on what connecting again can't mend (no
pairing, another lamp at the address, a revoked computer, a refused
subscription such as `no_grant`) and on anything `setup` throws; pass an
`AbortSignal` as `signal` to stop it.

```js
await Lamp.keepConnected(async (lamp) => {
  await lamp.on('person.arrived', greet);
});
```

`fake.restart()` closes every connection as a lamp's restart does, to test
it.

**On the lamp itself**, a skill's script connects as its run with `await Lamp.local(token, { path })` (the token from `LAMP_CONTROL_TOKEN`, the socket `LAMP_CONTROL_SOCKET`, default `/run/lampos-control/control.sock`): the same `Lamp`, with exactly the grants the owner said yes to for that skill; `lamp.run` is the run's id and `lamp.skill` the skill it runs for. No pairing: the one-run token is the way in, and a wrong or ended one is refused `no_grant`. It is not the local agent's socket (docs/control.md, "The control socket"). The fake lamp serves it with `FakeLamp.start({ local: true })`, `fake.mintToken(grants, run)` and `fake.endRun(run)`.

**An app installed from the Store** (#7415) connects with `await Lamp.connectApp()`: the socket is the one `LAMP_APP_SOCKET` names in the app's own environment (default `/run/lampos-apps/apps.sock`), there is no pairing, key or token (the lamp knows the app by its cgroup), and the grants are the installed manifest's, never the app's word; `lamp.app` and `lamp.appVersion` are its name and version. `await lamp.listenFor([...], handler)` replaces its phrases whole (each told only as `phrase.heard`, never what was said); the manifest's own triggers arrive unasked as `app.trigger` (`lamp.on('app.trigger', ...)`, with a `turn` to `await lamp.took(turn)`); `await lamp.settings()` and the event `app.settings` carry the owner's values; `await lamp.panel(title, lines)` sets the panel, one a minute. When the owner stops, removes or updates the app, its connection closes with the reason (`lamp.closeReason`), no event first. With app tools on (`LAMP_APP_TOOLS`, #8406; `lamp.tools` is true, from hello), the model's call of one of the app's tools (its manifest's tools file) arrives as `app.call` (`lamp.on('app.call', ...)`, with `call`, `name` and `args`), and `await lamp.answer(event.call, { result: {...} })` (or `{ error: 'one line' }`) answers it within 4.5 s; past that the lamp sends `app.call.stopped` (`{call, why: 'timeout'}`) and `answer` resolves false. With the manifest's `remember` grant, `await lamp.remember(text)` keeps a fact for the lamp's known person with the app as its source (at most 280 characters once the lamp tidied it; three a minute), and `await lamp.context(line, { forMs })` tells the voice a live line it never keeps (at most 120 characters, 1 ms to 10 minutes, renewed by the app); `await lamp.clearContext()` (or `context('')`) takes it back. `context` needs a lamp build with `apps.context` (built after `apps.remember`; an older lamp refuses it):

```js
await lamp.remember('squats 3x10, the 6th too shallow');
for (let set = 1; set <= 3; set++) {
  // Once a set, not each rep: Lamp takes one line a second (`rate` with `retryMs` past it).
  await lamp.context(`set ${set} of 3, 10 squats`, { forMs: 120_000 });
  // ...
}
await lamp.clearContext(); // the workout is over
```

The fake lamp serves all of it with `FakeLamp.start({ app: true, appName, appGrants, appSettings })` and `fake.appPath`, and `fake.hearPhrase(phrase)`, `fake.trigger(name, phrase, turn)`, `fake.setAppSetting(changed)` and `fake.stopApp(why)`; `fake.appFacts` and `fake.appContext` are what the app told the lamp, and `fake.refuseNext('apps.remember', code)` refuses the next one with any code.

**Seeing every frame:** with `LAMPOS_LOG=debug`, every frame to and from the
lamp is printed to stderr, one line each (`lampos -> {...}` sent, `lampos <-
{...}` received). It's off by default. Nothing that would pair or say hello as
this computer, or give away the lamp's pin, is printed: `proof`, `sig`, `key`,
`nonce`, `pin`, `fp` and a control-socket `token` show as `<redacted>`, and so does a pair request's
`code`. A said `text` shows only as its
length and a tag keyed for this run (an HMAC: the same text tags the same within
a run, and nobody can test a guess against it), and a pushed skill part's
`data` only as its length. The fields the protocol has are printed as they
are: a registered phrase, events' fields and a refusal's `why`. A field the SDK
doesn't know, such as one from a newer lamp, is printed as `<not shown>`.

**Dependencies:** `ws` and the optional `bonjour-service` are caret ranges
with no lock file, as a library's are: the application that uses it locks
them.

Tests: `npm test`.

## Speaker

With the `speaker` grant (new: never ticked for you, the owner ticks it at pairing, and the lamp serves it only with
`--speaker on`), a program plays sound of its own through the lamp's speaker, not only the lamp's voice. It is the one
grant that lets a program sound like a person. Never while the lamp is private or muted, only on the lamp's own network,
and the ring shows a mark while it plays.

```js
const stream = await lamp.speakerStream();        // 16000 Hz; speakerStream(24000) for 24 kHz
lamp.on('speaker.stats', (e) => console.log(e.buffered_ms, e.lost, e.underruns, e.limited, e.stray));
await stream.speakerWrite(pcm);                   // mono signed 16-bit little-endian samples, a Buffer
await stream.playWav('hello.wav');                // PCM16 mono WAV at 16000 or 24000 Hz, sent in real time
await stream.stop();
```

`lamp speaker FILE.wav` (or `-` for raw PCM on stdin, `--rate 16000|24000`) does the same from a terminal. The lamp
buffers 300 ms before it plays, ends the stream after 2 s with no frame (`idle`) and after 10 minutes (`limit`), and a
second stream, from anywhere, replaces the first. `speaker.ended` carries `why` and the stream's `turn`: one of another
turn is not this stream's end (the handle checks it). Frames of 10 to 100 ms, at most 9,600 bytes of samples, are sent
20 ms at a time; a binary message the lamp can't take is dropped and counted as `stray` in the next `speaker.stats`.

## Push a skill to your own lamp

**On customer lamps from stable 11091 on**, with a yes at the lamp. On 11048 and older every skill op is
refused, "skill push is not on this lamp"; try it on `lamp fake`.

With the `skills` grant, which the owner ticks at pairing, a computer can put
a skill of its own on its own lamp, with no Store
([control.md](../../docs/control.md), "Skills pushed from a computer"):
`await lamp.pushSkill(folder)` packs the folder and sends it in parts, and
resolves with the lamp's answer (on, or held for the owner's yes);
`await lamp.skills()` and `await lamp.removeSkill(name)`; on the command line,
`lamp skill push FOLDER`, `lamp skill list` and `lamp skill remove NAME`. It refuses a
folder without a `version`, or a `core` or add-on skill. The fuller check is
the Python SDK's `lamp skill check`, and the lamp checks everything again.

`../examples/hello-skill` is a small skill to try it with: one short hello,
asking only `speak`. What a push needs:
- **The grants:** `skills`, and every grant the skill's `[permissions]` asks
  (`hello-skill` asks `speak`).
- **The size:** a pushed skill is 1 MiB at most, packed, sent in parts of
  36 KiB. A skill with a recording or other large files is too big; so is a
  source template whose files must be rendered first.
- **The lamp:** lamp-control started with `--manage-socket`, its link to the
  root helper that installs skills ([control.md](../../docs/control.md),
  piece 7). Without it the lamp answers `refused`, "skill push is not on this
  lamp". The product unit passes it from stable 11091 on; 11048 and older don't.

## Publish your app

**Not as an outside developer yet:** sending an app to the Store needs an
Autonomous account, and there is no developer sign-up
([Can I ship today?](../../dev/ship.md)).

**If you already have an account:** the upload has worked in production since
20 Nov ([#7415](https://github.com/autonomous-ai/lampOS/issues/7415#issuecomment-7035102128)),
and production is this SDK's default: nothing to set. It signs in at
`https://apiv2.autonomous.ai/api/v1/customers` and uploads to
`https://campaign-api.autonomous.ai/api/v1/skills-store/developer`
(`PRODUCTION` in `src/store.js`). An app (format 2,
[docs/apps.md](../../docs/apps.md)) goes to the Skills Store; a skill goes on
through the lamp. Check and pack the app with the Python SDK
(`lamp app check DIR`, `lamp app pack DIR`); sign in with `lamp login` there
or here, then:

```js
import { readFileSync } from 'node:fs';
import { sendLoginCode, signIn, submitApp, submissions, requestPublic } from 'lampos';

await sendLoginCode('you@example.com');           // the account emails a code
await signIn('you@example.com', '123456');         // the code; never a password. Kept, 0600
const app = await submitApp(readFileSync('gym-coach-1.0.0.tar'), {
  title: 'Gym coach',                              // optional, as are description and category
  icon: readFileSync('icon.png'), cover: readFileSync('cover.png'),
});
console.log(app.id, app.review_status);            // pending: waiting for review, unlisted
const { data, total } = await submissions();       // your apps; submissions(id) for one
await requestPublic(app.id);                       // only once approved; staff decide
```

- The token is kept in `~/.config/lampos/store.json` (`$LAMPOS_HOME`), the
  file `lamp login` writes, one per account host; `LAMP_STORE_TOKEN` or
  `{ token }` gives one instead. Production by default; `{ staging: true }`,
  or `{ store, account }` URLs (`LAMP_STORE_URL`, `LAMP_ACCOUNT_URL`), for
  another: each must be `https://` (`http://` only for localhost, 127.0.0.1
  or [::1]), or a `StoreError` with code `bad_url` comes before anything is
  sent. A redirect is never followed, so the token goes nowhere else: a 3xx
  is a `StoreError` with code `store`. Every host, path and error code is in
  `src/store.js`.
- `submitApp` refuses here, before anything is sent: no sign-in, bytes that
  are not a format-2 package (a gzip, a skill), art that is not a PNG of
  exactly 1024x1024 (icon) or 1600x900 (cover) or is over 2 MB, a title over
  100 or a description over 1000 characters. The Store checks the rest.
- A refusal is a `StoreError` with the Store's `error_code` as `code` and
  what to do in `why`: `lampos_package_invalid` with the Store's own reason,
  `skill_name_exists`, `developer_app_only`, `authentication_error` and
  `device_key_refused` (sign in again), `app_not_found`, `app_not_approved`,
  `app_already_public`, and the day's limits `developer_daily_limit` (10
  accepted uploads), `developer_attempt_limit` (30 attempts) and
  `developer_public_limit` (3 public asks): try again tomorrow. Also
  `skill_version_exists`, `skill_name_reserved`, `listing_invalid`,
  `skill_media_invalid` and `developer_upload_in_progress`. `store`,
  `unreachable`, `developer_upload_disabled` or
  `developer_upload_unavailable`: the Store is busy, uploads are off, or it
  is out of reach, so try again later. What to do about each is in the Python SDK's
  [The Store's refusals](../python/README.md#the-stores-refusals).
- **Signed at approval:** the tar you send is unsigned; a reviewer approves
  it and the Store signs it then, never the developer. Until then a first
  version is `pending` and `unlisted`; a new version of an app that is
  already public stays public in its listing and still waits for review.
  A new icon or cover waits for review too. An app's `id` is a 24-character
  hex string. An
  app's `review_status` is `pending`, `approved` or `rejected` (with
  `review_note`), its `visibility` `unlisted` or `public`, and
  `public_requested` says whether going public was asked for.
- **Going public:** `requestPublic` works only for an approved app, tells
  staff and changes nothing by itself. Staff decide, after a test on a lamp
  and the first builder's yes.
- **A new version:** raise `version` in `app.json`: the Store refuses a
  version it already has with different bytes (`skill_version_exists`), and
  a lamp installs only a newer version than it has. `min_build` is the
  lowest lamp build the app installs on. The walkthrough from `lamp app pack` to listed is the Python SDK's
  [Your first app, from pack to listed](../python/README.md#your-first-app-from-pack-to-listed).

### Push it to your own lamp

The packed tar can also go on your own paired lamp, with no Store and no yes
at the lamp: the pairing, with its `skills` grant, is the owner's yes. This
SDK takes the tar only; make it from the app's folder with the Python SDK's
`lamp app pack DIR` (which also pushes a folder: `lamp app push DIR`). A
pushed app is **unsigned**: the tar must not carry `lamp-skill.sig`.
`await lamp.pushApp(path)` checks it and sends it in parts, and resolves
with the lamp's `app` (`name`, `title`, `version`, `sha256`, `grants`, `net`,
`logs`, `updated`, `started`, `from`); `await lamp.apps()` and
`await lamp.removeApp(name)`; on the command line,
`lamp app push gym-coach-1.0.0.tar` ("gym-coach 1.0.0 pushed, running"),
`lamp app list` and `lamp app remove NAME`.

`pushApp` refuses on this computer, before a byte is sent: a tar over
4 MiB, one that is not a plain tar (no gzip) whose `lamp-skill.json` is
format 2 with `kind` `"app"` and an app's name, a signed one, a pairing
without `skills`, and a manifest grant this pairing doesn't hold (`remember`
never is; `net` and `logs` are booleans, not grants). The fuller check is
`lamp app check` (Python). A re-push of the name replaces your app of it,
any version. The lamp checks it all again; without `LAMP_STORE_APPS` it
answers `refused`, "apps are off on this lamp", and without its apps helper,
"app push is not on this lamp". Try it on `lamp fake`.

## Everything you can read

What the lamp tells a paired computer, read from lamp-control's `watch.rs`,
[control.md](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/docs/control.md) and the schema. Every event comes **by
edge**: when something changes, never once per sensor reading. Each event
carries `at`, a UTC time ending `Z`, besides the fields below. Subscribe with
`on(event, …)`. An event your pairing lacks the grant for is refused at
subscribe.

### Events

| event | fields | example | fires when | grant |
|---|---|---|---|---|
| `person.arrived` | `count`: faces in view now. `near`: the nearest face's height, as a share of the picture (0–1, 2 places) | `{"ev":"person.arrived","count":1,"near":0.31}` | a face is seen while the lamp had nobody: at its start, or after `person.left` (nobody for 5 s). A face gone for less than that fires nothing. Subscribing while someone is already in view sends one `person.arrived` with the count and near as they stand, right after the subscribe reply (again after a reconnect that subscribes again; none while the camera's last look is stale) | `look` |
| `person.left` | `count`: 0 | `{"ev":"person.left","count":0}` | nobody has been in view for 5 s, after someone was | `look` |
| `person.facing` | `facing`: true or false | `{"ev":"person.facing","facing":true}` | someone turns to the lamp, or the last one turns away | `look` |
| `person.stood_up` | `side`: `left`, `right` or `ahead`, when the room's watcher says | `{"ev":"person.stood_up","side":"left"}` | someone in view stands up | `look` |
| `phrase.heard` | `phrase`: one of the phrases you registered | `{"ev":"phrase.heard","phrase":"good night lamp"}` | a finished line the lamp heard holds your phrase as whole words, ignoring case and punctuation. Only the phrase leaves the lamp | `hear` |
| `name.heard` | `score` | `{"ev":"name.heard","score":0.97}` | someone says the lamp's name, or a sound like it | `hear` |
| `sound.heard` | `class`: `music`, `laughter`, `door` or `footsteps`. `score`: 0.5–1, 2 places | `{"ev":"sound.heard","class":"door","score":0.72}` | a class's score rises past 0.5 (again only after it falls under). Never speech | `sound` |
| `touch` | `kind`: `tap` (two or more taps are one tap) or `pet`. The schema also has `hold` and `where`, not sent yet | `{"ev":"touch","kind":"pet"}` | a tap or a pet on the lamp | none |
| `button` | `press`: `long_press`. The schema also has `press`, not sent yet | `{"ev":"button","press":"long_press"}` | the button is held | none |
| `lamp.changed` | `lamp_state`: `talking`, `paused`, `private`, `asleep`, `muted_after_fault` (each true or false) | `{"ev":"lamp.changed","lamp_state":{"talking":true,"paused":false,"private":false,"asleep":false,"muted_after_fault":false}}` | any of the five changes | none |
| `volume.changed` | `level`: 0–100 of what the lamp allows. `muted`: true at 0 | `{"ev":"volume.changed","level":30,"muted":false}` | the volume changes, whoever changed it: the person by voice or in the app, or a computer | `speak` |
| `lamp.said` | `text`: what the lamp said, as written. `by`: `lamp` or `computer`. `source`: `reply`, `exact` or `cached`. `cut`: true when it was cut short | `{"ev":"lamp.said","text":"Going to sleep now.","by":"lamp","source":"cached"}` | the lamp says a line out loud (its fixed phrases, a computer's own say back to it alone, a reply only when said to the owner); never what a person says | `speech` |
| `task.progress` | `task`: the number `agentTask` resolved. `n`: the step's number. `kind`: `call`, `reply` or `error`. `tool`, `args`, `result`: the agent's own words, cut short (untrusted text). `ok`, when the agent said | `{"ev":"task.progress","task":1,"n":1,"kind":"reply","result":"done in the fake"}` | a task this computer started takes a step; sent to it alone | `agent` |
| `task.done` | `task`. `state`: `finished`, `needs_input`, `stopped` or `failed`. `result`: the last reply step's result, the agent's last words cut short (untrusted text), left out when no reply step was seen | `{"ev":"task.done","task":1,"state":"finished","result":"done in the fake"}` | a task this computer started has settled, once per task; sent to it alone | `agent` |
| `time` | your schedule | | accepted in a subscription, not produced yet | none |
| `hand` | `seen`. When seen: `x`, `y` (the palm's centre, 0–1 from the picture's left and top), `size` (the palm's width, 0–1 of the picture's), `open`, `confidence`. All to 2 places, never the tracker's clock | `{"ev":"hand","seen":true,"x":0.42,"y":0.55,"size":0.12,"open":true,"confidence":0.91}` and `{"ev":"hand","seen":false}` | a hand is first seen, moves or grows by 0.05, opens or closes, at most 4 a second (the newest kept). `seen: false` once, 1 s after the last. Under 0.5 confidence is no hand | `look` |
| `body.state` | `joints`: each of `pitch`, `roll`, `yaw`, `shoulder`, `elbow` the body read, with `deg` (degrees from its home, as `get('body')` counts them, to a tenth; `null` until the body has said its limits), `counts` (0–4095), `goal_deg`, `load` (0–1), `moving` (5°/s or more) and `temp_c` (from the body's once-a-second report). `lamp`: `light`, `talking`, `private` | `{"ev":"body.state","joints":{"yaw":{"deg":-25.8,"counts":1722,"goal_deg":-22.9,"load":0.1,"moving":true,"temp_c":41}},"lamp":{"light":{"on":true,"colour":"warm","level":3},"talking":false,"private":false}}` | each `body/joint_states` the body sends, at most 25 a second: 12.5 today | `body` |
| `air.changed` | the air sensor's reading: `pm1_0`, `pm2_5`, `pm4_0`, `pm10` (µg/m³), `co2_ppm`, `humidity` (%), `temperature` (°C, at the sensor inside the base, so warmer than the room), each to a tenth (carbon dioxide whole) and left out while the sensor doesn't know it; `feel`: `fresh`, `fine`, `stuffy`, `very_stuffy` or `unknown`, from the carbon dioxide | `{"ev":"air.changed","pm2_5":7.4,"co2_ppm":912,"humidity":44.2,"temperature":28.3,"feel":"fine"}` | the first reading, then a value moves by its step (particles 5, carbon dioxide 50 ppm, humidity 3, temperature 0.5 °C), comes or goes, or `feel` changes; at most once every 5 s, the newest kept | `air` |

And two that come by themselves, with no subscription:

| event | fields | example | fires when |
|---|---|---|---|
| `lease` | `lease`, `state` (`held`, `suspended`, `lost`), `why` (`conversation`, `hand`, `stop_heard`, `private`, `paused`, `asleep`, `expired`, `taken_by_owner_app`, `revoked`, `released`, `slumped`) | `{"ev":"lease","lease":"l_3","state":"suspended","why":"conversation"}` | one of your leases changes: the voice thinking or speaking suspends it (a bare listening does not) and listening or resting holds it again; a hand on the body, a stop, a pause, privacy or sleep loses it. Hear a lease end with `lamp.on('lease', handler)` and `state` `lost` (and its `why`); there is no event named `lease.ended`, and `lease` comes without subscribing |
| `done` | `re` (your request's id), `how` (`finished`, `cut_short`, `dropped`), `why` | `{"ev":"done","re":14,"how":"finished"}` | an action that ends later has ended. Today that's `say`, `sound`, `startTurn`, a `look`, and a mute `setListening(false)` the lamp lifted (`cut_short`, "a hand on the head") |

### States, with `get`

| state | fields | example | grant |
|---|---|---|---|
| `presence` | `count`, `near` (0–1), `facing`. Counts and how near, never who | `{"count":1,"near":0.31,"facing":true}` | `look` |
| `light` | the person's own light: `on`, `colour`, `level`. Also `shows`: what the ring draws now, `{on, colour, level}`. `null` until the lamp has said either | `{"on":true,"colour":"warm","level":3,"shows":{"on":true,"colour":"green","level":2}}` | none |
| `mood` | `energy`, `warmth`, `awake`, `asleep`, the lamp's inner state. `null` until known | `{"energy":0.6,"warmth":0.7,"awake":true,"asleep":false}` | none |
| `air` | the newest reading, as `air.changed` gives it, and `known: true`; `{"known": false}` with no sensor, its part not running, or no reading in 15 s | `{"pm2_5":7.4,"co2_ppm":912,"feel":"fine","known":true}` | `air` |
| `device` | the lamp's own computer: `cpu_load` (the last minute's, 1 is every processor busy), `memory_used` and `disk_free` (0–1), `uptime_s`, `temperature_c` (by sensor, °C), and `known: true`; `{"known": false}` with no reading in 15 s | `{"cpu_load":0.42,"memory_used":0.55,"disk_free":0.71,"uptime_s":3600,"temperature_c":{"cpu_thermal":61.5},"known":true}` | `device` |
| `lamp` | `talking`, `paused`, `private`, `asleep`, `muted_after_fault` | `{"talking":false,"paused":false,"private":false,"asleep":false,"muted_after_fault":false}` | none |
| `volume` | `level` (0–100 of what the lamp allows), `muted`. `null` until lamp-actions has said it | `{"level":50,"muted":false}` | `speak` |
| `body` | `known`; `joints` (`yaw`, `pitch`, `roll`, `shoulder`, `elbow`), each with `counts`, `deg` from its home, `min_deg`, `max_deg`, `min_counts`, `max_counts`, `home_counts`, `folded_counts`, `stand_counts`; `stands`, `speed_deg_s`, `acceleration_deg_s2`, `load_limit`, `heat_stop_c`, `counts_per_turn` | `{"known":true,"joints":{"yaw":{"counts":2015.0,"deg":0.0,"min_deg":-3.5,"max_deg":3.5,...},...},"stands":true,"speed_deg_s":4.4,...}` | body |

### The lamp's model

`model` (`import { model } from 'lampos'`) is the lamp's kinematic model, the package's copy of
[lamp.model.json](../../docs/lamp.model.json), written from the rigged CAD
(`robots/lamp/hardware/cad/glb/lamp.glb`) by `tools/lamp-model.js`.
It needs no lamp. It gives:

- `chain`: the joints from the base out, under the `joints` op's names.
- Each joint's `bone` in lamp.glb, `parent`, `origin_m`, `rest_quat`, `axis`,
  `reach_deg` around the lamp's home, and its servo's number and bus name.
- `measured`: what is still the CAD's. The origins are, and each joint's
  `zero_deg` and `sign`, the joint's `deg` in `body.state` (from its home) at the CAD's rest
  pose, are too, until measured on a lamp. Shoulder and elbow have one measure so far: sign -1
  and lamp-75c9's stand angle as zero (from its numbers and the render; a photo of lamp-75c9 standing at rest agrees with the zero, the sign is still from the render);
  a lamp's own stand angle differs by a few degrees. The twin uses a calibration saved in the browser
  (`twin-cal` in the page's local storage) over the model's: clear the page's site data to see the measured zero.

`hardware` (`import { hardware } from 'lampos'`) is the lamp's parts as data ([lamp.hardware.json](../../docs/lamp.hardware.json), [hardware.md](../../docs/hardware.md)): the board, servos, camera, microphones, speaker, light, touch, buttons, air sensor and power, each with where its facts come from.

With `body.state` it draws the lamp as it stands: turn each bone of lamp.glb
about its `axis` by `sign * (deg - zero_deg)` after its `rest_quat`.

### Never readable

Through this door, by any grant: transcripts or the words around a phrase,
face prints, and anyone's name. The camera's pictures come only with the
`camera` grant, on the lamp's own network and never while it is private
(`examples/camera.js`); the room's sound comes only
with the `microphone` grant, on the same terms (`microphoneStream`). With `look` alone, a hand's or a face's place in the picture is a
share of it, never the picture.

## The ROS-style bus: `lampos/ros`

The lamp's topics and services, as the kit's `lamp` library gives them, with this SDK's pairing: no address to type, no open port. It needs the `bus` grant (the owner ticks it for this computer in the app; see [docs/ros-door.md](../../docs/ros-door.md)). `connect()` pairs as `Lamp.connect()` does, then switches the connection with the op `ros`: from then on it speaks Foxglove's WebSocket protocol (`foxglove.websocket.v1`) and no door op, so a connection is either one or the other.

```js
import { connect } from 'lampos/ros';

const ros = await connect();                     // the only pairing; or connect('lamp-ab12'), connect('192.168.1.20'), or LAMP=...
console.log(ros.topics(), ros.services());       // [{ topic, type }], ['voice/say', ...]
for await (const presence of await ros.listen('room/presence', { seconds: 30 })) console.log(presence);
console.log(await ros.latest('light/state'));    // the kept value of a topic that keeps one, else null
await ros.call('voice/say', { text: 'Hello' });  // { outcome: 'spoken' }
const glow = await ros.light('warm', 3);         // the ring, given back by glow.release()
ros.publish('demo/count', { n: 1 }, { latest: true });      // your own topics are app/<your pairing id>/... or demo/...
await ros.flush();
await ros.close();
```

This needs the `bus` grant on the pairing (the owner ticks it in the app) and the layer on at the lamp (`LAMP_CONTROL_ROS=on` for `lamp-control`; it is off by default, and off on the virtual lamp until you set it); without either `connect()` is refused `no_grant` or `off`.

The calls, each as the Python SDK's `lampos.ros` (the same names in camelCase, timeouts in milliseconds, a Promise where Python blocks):

- `ros.topics()`, `ros.services()`: what the lamp has now. `connect()` is ready once the lamp has said what it is, its topics and its services (an empty list with no service granted); a lamp that sends no services at all is ready 250 ms after its topics, and a call to a service not heard of yet waits up to 2 s for them before `UnknownService`.
- `ros.listen(topic, { seconds, timeout, queueSize })`: an async iterator of the topic's messages, oldest first. A topic that keeps its value (kind `latest`) gives it first; an event topic only what comes after. A topic not advertised yet is waited for (with `timeout`, up to it, then `UnknownTopic`). Close it, or `break` out of the loop.
- `ros.subscribe(topic, fn, { queueSize, timeout })`: `fn(message)` for each message, one at a time; returns a `Subscription` (`close()`; `dropped` counts what a slow `fn` made the queue drop, as a listener's does).
- `ros.latest(topic, { timeout })`: the kept value, or `null`.
- `ros.publish(topic, message, { latest })`: queued and in order; `ros.flush({ timeout })` waits until it has gone out. The bridge never confirms a message: one it refuses comes back as a status, in `ros.statuses()`.
- Your own topics: `demo/...` is listed to and readable by every bus connection on the lamp; `app/<your pairing id>/...` only by your own pairing. Names are tokens `[a-z][a-z0-9_]{0,31}` joined by `/`, 96 bytes at most; a message is at most 16384 bytes as JSON: `publish()` throws a `RangeError` for a larger one before sending it, as `lamp pub` fails (the lamp's own refusal of one sent anyway is a status naming no topic; the connection stays). A topic is listed from its advertise, while a connection advertises it or while a `latest` one keeps a value (an event topic goes with its last advertiser); private mode does not hide it. **A `demo/` topic is readable by every paired computer and app on this lamp: put nothing private there.**
- `ros.call(service, request, { timeout })`: the answer; `ServiceError` when the bridge says the call failed, `UnknownService`, `Timeout`, `NotConnected`.
- `ros.say(text, { retries, timeout })`, `ros.thinkFast(prompt, { persona, system, timeout })`, `ros.thinkSlow(task, { wait, onStep, timeout })` (with `wait: false`, a `SlowTask`: `status()`, `done()`, `answer({ timeout })`; its answer is a `SlowAnswer`, a string with `taskId` and `store`).
- `ros.light(colour, level, options)`: the ring, held as a `Glow` (`held`, `release()`, and `await using`); `COLOURS` lists the colours.
- `ros.move(frames, { stepMs, name, wait, timeout, priority, source })` plays frames of degrees from standing, with the kit's checks of each joint's reach (`MOVE_JOINTS`; `moveCounts(frames)`, `moveRequest(...)` show what is sent); `ros.gesture(name, options)` plays one of the body's own (`GESTURES`); `ros.stance()` says the lamp's standing pose.
- `ros.serverInfo`, `ros.protocol`, `ros.closed`: what the bridge said of itself.
- `choose(keyring, lamp, host)` is how `connect` names the lamp: the argument is a pairing's id, else its kept host, else, with one pairing, that pairing; `LAMP` in the environment otherwise.
- `topicProblem(name)` says why a name cannot be a topic you publish (`null` when it can).
- Errors, all `LampError`s with a `code`: `RosError`, `NotConnected`, `Timeout`, `UnknownTopic`, `UnknownService`, `ServiceError`.
- `wire`: the Foxglove v1 frame codec the layer uses.

`examples/ros-latency.js` measures the layer on a lamp: connect, a subscribe's first message, the steady rate and largest gap of `body/joint_states` and `room/presence`, a service call's round trip, and a publish on `demo/ping` read back on a second connection; each min / median / max over `--runs` (20), with its boundaries printed under the table. It is silent (`body/gaze` and `light/request`) unless you add `--speak`. `ros.trace = (event) => ...` is the hook it reads frames through.

In tests, `FakeLamp` from `lampos/testing` answers the op `ros` as a kit-style bridge, with the Python fake's own topics and values, so every call above works on `await fake.connectRos()` as it stands: `room/presence` (`{ someone, nobody_s, by }`), `body/joint_states`, `body/limits`, `body/gesture`, `expression/state` (the lamp's clock) and `expression/sleep_claim`, `air/state`, `light/state` and `light/drawn` (kept: orange, level 2), `light/reached`, `light/outranked`, `voice/heard`, `voice/said`, `voice/state` and `tasks/status`; and the services `voice/say` (answers `{ outcome: 'spoken' }`), `body/mood` (a gesture or move is answered `{ sent: true }` and the body says it began and was over on `body/gesture`), `body/gaze`, `light/request`, `think/fast`, `think/slow` and `dev/echo`. That is fewer topics than a lamp has (`ros.topics()` says which exist; docs/ros-door.md lists them all). `fake.ros.publish(topic, message)`, `fake.ros.service(name, handler)`, `fake.ros.addTopic(topic, type, kind, kept)`, `fake.ros.removeTopic(topic)`, `fake.ros.expire(topic)` (a kept value that expired), `fake.ros.calls(name)` and `fake.ros.heard(topic)` drive and read it; `FakeLamp.start({ ros: { services: [] } })` offers no service (an empty frame), `{ ros: { offerServices: false } }` sends no services frame until `fake.ros.offerServices()`. Programs' topics follow the lamp's rule above (each `fake.connectRos()` is a pairing of its own, `c_0001`, `c_0002`...: channel ids from 1000, type `ros/Json`). `light/request` is a command topic: not listed, and a publish on it is the fake's `light` op (refused as the op is, with an error status). Its default grants include `bus`; without it the op is refused `no_grant`, as on a lamp.

## Reference

Every public call and `lamp` command, with what the lamp takes. The ranges are
what lamp-control and the ring refuse past, read from
[control.md](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/docs/control.md) and their code. The SDK checks names
against the schema before sending, and the lamp checks the rest. A test keeps
every public method named here.

**Today a customer lamp refuses** `look` at `'name'` (the lamp has no sound direction, "not
in this release"); on 11091 and older also `look` at `'face'`, "not in this release"; on stable 12587 a face look ends `dropped`, "this lamp's gaze is not measured" (it turns once toward the face in view only on a lamp with a measured `--gaze`); on 11913 and older `play`, with `refused`, "not routed yet: waits for …"; on
11048 and older also every skill op with `refused`,
"skill push is not on this lamp", `joints` but for `yaw` and `pitch`, and a gesture, move or feeling's move asked
while another plays with `busy` and `retryMs`; and `say` and `sound` in its quiet
hours when it sets them (off by default; a lamp sets its own window, said in
`lamp.limits.quiet_hours`), or while its time isn't known, with `quiet_hours`.
`LAMP_CONTROL_REFUSES` in `lampos/testing` is what `lamp fake` refuses, as a
stable lamp does: `play` (`FakeLamp.start({ refuses: LAMP_CONTROL_REFUSES })`).
Every fake refuses `joints` naming `roll`, `shoulder` or `elbow` with
`JOINTS_WAIT`, lamp-control's words.

### Connecting

| call | parameters | resolves with |
|---|---|---|
| `Lamp.pair(code, host, { pin, port = 7731, name, keyring })` | `code`: the owner's 8-digit pairing code. `host`: the lamp's address. `pin`: the certificate's SHA-256 the app shows, 64 hex. `port`: 7731. `name`: this computer's name in the app, 1–64 characters, default the host name. `keyring`: default `new Keyring()` (`LAMPOS_HOME`, else `~/.config/lampos`) | the pairing (`lamp`, `client`, `grants`, …) |
| `Lamp.keepConnected(setup, { lamp, host, keyring, pauses, signal })` | `setup(lamp)`: called (and awaited) on each new connection. `pauses`: seconds before connecting again (`[1, 2, 5, 10]`), longer while the lamp can't be reached. `signal`: an `AbortSignal` that stops it | resolves only once `signal` aborts; rejects with `NotPaired`, `WrongLamp`, a hello's or subscription's refusal, or what `setup` threw. "When the lamp restarts" |
| `Lamp.connect(lamp, { host, keyring })` | `lamp`: a paired lamp's id, or `undefined` for the only one paired. `host`: an address to use instead of the kept one | a `Lamp`, after hello |
| `Lamp.connectApp({ path })` | `path`: the app's socket, default `LAMP_APP_SOCKET`, then `/run/lampos-apps/apps.sock` (#7415) | a `Lamp` as the installed app, with the manifest's grants; `lamp.app` and `lamp.appVersion`; `no_app_socket` with no socket |
| `lamp.listenFor(phrases, handler)` | an app's phrases, replaced whole (`[]` clears): at most 16, each 8 letters at least, the `hear` grant (app socket only). `handler(event)`: each `phrase.heard` | `{ phrases: N }`; `bad_request` for a short or too many; `no_grant` (`hear`). The phrase only, never what was said |
| `lamp.took(turn)` | the `turn` of an `app.trigger`: the voice keeps quiet. A `say`, gesture or light within 3 s counts as well | `{}`. With neither, the voice answers itself |
| `lamp.on('app.call', handler)`, `lamp.answer(call, { result, error })`, `lamp.tools` | the model's call of one of the app's tools (#8406; `LAMP_APP_TOOLS` on): the event `app.call` `{call, name, args}`, answered with `call` and exactly one of `result` (a JSON object, at most 2,048 bytes) or `error` (one line of the app's own words, at most 200 characters, never one of the lamp's: `timeout`, `too_long`, `busy`, `private`, `stopped`, `unknown tool`, `not running`), within 4.5 s; `app.call.stopped` `{call, why}` when the lamp stopped waiting. `lamp.tools` is hello's `tools`: true only when the lamp sends calls | `true` when the lamp took the answer, `false` when the call was not in flight (late, stopped, answered already); `off` with app tools off; `bad_request` for another shape or a lamp's word; `rate` past ten answers a second |
| `lamp.settings()` | nothing | the owner's value for every key of the manifest's settings, by key. A change is the event `app.settings` (`changed`, `settings`); a bad value never reaches the app |
| `lamp.panel(title, lines)` | `title`: 1 to 40 characters; `lines`: at most 6 of 80, text, no control characters | the panel's revision (a number that counts up); `rate` with `retry_ms` over one a minute |
| `lamp.remember(text)` | one fact for the lamp's known person, the `remember` grant (app socket only). The lamp tidies it (links, markup and double quotes left out) and refuses, never cuts, over 280 characters | `true` once memory kept it; `off`, `no_grant`, `bad_request`, `private`, `unavailable`, `rate` with `retryMs` (three a minute), `refused` (memory did not keep it) |
| `lamp.context(line, { forMs = 60000 })`, `lamp.clearContext()` | a live line told to the voice, never kept: at most 120 characters, `forMs` 1 to 600000, renewed by the app; `''` or `clearContext()` clears it. The `remember` grant; needs a lamp build with `apps.context` | `undefined`; the same refusals as `remember`, `rate` one set line a second; a clear is never rated nor refused while private |
| `lamp.info`, `lamp.grants`, `lamp.limits` | | the lamp's id and name, this computer's grants, the lamp's limits: each rate as `{most, within_ms}` windows (`joints`, `motion`, `light`, `say`, `express`, …), `hold_max_ms` (a light's longest `for_ms`, 30000), `lease_max_ms` (the longest one lease take or renewal asks for, 600000), `say_max_bytes` (the longest say's text in UTF-8 bytes, 900) and `quiet_hours` (`{from, to}`, or `off`, the default). There is no ceiling on renewing a lease, and a say is counted in bytes (older lamps also sent `take_max_ms` and `say_max_chars`). By default the rates are off: `rates: "off"`, and only the `refused` and `phrases` windows (a lamp run with `--rates default` gives every class). The fake lamp sends the same as a lamp with its rates off |
| `lamp.close()` | | lets go of every lease, then closes |
| `lamp.closed()` | | resolves when the connection ends |
| `lamp.endedWhy` | | why the connection ended, once it has (undefined while it is open): what the lamp said when it closed it, else `no answer to the keepalive ping for 20 s` when this client ended it, else `the connection dropped, with no reason given` |
| `find(ms = 3000)` | `ms`: how long to listen for mDNS | the lamps on this network (`id`, `name`, `host`, `port`, `fp`). Finds none today: no lamp announces itself (any build) |

### Events and state

| call | parameters | grant |
|---|---|---|
| `lamp.on(event, handler, { phrases })` | `event`: one of the schema's events (`person.arrived`, `person.left`, `person.stood_up`, `person.facing`, `hand`, `phrase.heard`, `name.heard`, `sound.heard`, `touch`, `button`, `time`, `lamp.changed`, `volume.changed`, `body.state`; their fields and grants are [control.md](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/docs/control.md)'s Events), or `lease` or `done`. `handler(event)`: a function, or async; one that throws is said on stderr with its stack ("your handler for X threw: Error: ..."), or given to `lamp.ws.on('handlerError', ...)` if you listen there. `phrases`: with `phrase.heard` only, up to 16 for the computer, each of 64 characters at most and 8 letters at least. Changing the phrases is 6 a minute | the event's. Rejects with the lamp's refusal |
| `lamp.off(event, handler)` | as `on` | unsubscribes once the event's last handler is gone |
| `lamp.subscribe(events, phrases)`, `lamp.unsubscribe(events)` | an array of events | each event's |
| `lamp.get(...states)` | `presence` (needs `look`), `light`, `mood`, `lamp`, `air` (needs `air`), `device` (needs `device`), `body` (needs `body`) | the states asked, by those names |
| `lamp.air()` | | the `air` grant: the air sensor's newest reading (`pm1_0`, `pm2_5`, `pm4_0`, `pm10`, `co2_ppm`, `humidity`, `temperature`, `feel`) and `known`; only `{ known: false }` with no reading. Changes come as `air.changed` |
| `lamp.device()` | | the `device` grant: the lamp's own computer (`cpu_load`, `memory_used`, `disk_free`, `uptime_s`, `temperature_c`) and `known` |
| `lamp.bodyInfo()` | none; what the body may do and where it is: each joint (`yaw`, `pitch`, `roll`, `shoulder`, `elbow`) with `deg` from its home, `min_deg`, `max_deg`, its counts and poses; the speed, load and heat limits | `body` | no | `known: false` until the body has said its limits |

### Leases

| call | parameters | |
|---|---|---|
| `lamp.withLease(parts, body, { forMs = 30_000, why })` | `parts`: `body` (grant `body`), `light` (`light`), `voice` (`speak`). `forMs`: 1–600,000; renewed in time, a lease has no ceiling. `why`: up to 200 characters, shown to the owner. `body(lease)`: async | takes the lease, renews it at half its time, and lets go when `body` ends |
| `lamp.lease(...parts)`, then `await lease.take()` and `await lease.release()` | as above, for 30 s | `lease.id`, `lease.state` (`held`, `suspended`, `lost`, `released`), `lease.held`, `lease.lostWhy` |

### Actions

Each resolves with the lamp's answer when the action is taken. `{ wait: true }`
resolves with its `done` instead, or with the answer where no `done` follows
(`gesture`, `move`, `play`).

| call | parameters | grant | lease |
|---|---|---|---|
| `lamp.express(feeling, strength, { wait })` | `feeling`: `glad`, `lively` or `low`. `strength`: 0–1, default 0.5. `wait`: resolves to its move's `done` where the lamp says `motion_done` (at once when too slight to move) | `body` and `light` | no |
| `lamp.gesture(name, { wait })` | `name`: `nod`, `headshake`, `greeting`, `laugh`, `shy`, `stretching`, `acknowledge`, `curious`, `happy`, `caring`, `surprised`, `confused`, `sleepy`, `excited`, `dance_chill`, `dance_groove`, `dance_hype`, `dance_waltz`, `dance_jazz`, the clips offered to programs; the lamp takes `idle` and `scanning` too, and any other lowercase name the body answers (rule 8: keep `scanning` for when a person asks) | `body` | no |
| `lamp.look(at, { wait })` | `at`: `'face'` (needs `look` too), `'hand'` (needs `look` too; the lamp doesn't track hands yet, so a customer lamp does not take it; against `lamp fake --hands` the body follows the hand in view until another look, a `stop` or the lease ends; answered `{"to":"body","follow":"hand"}`, no `done`; needs the body's lease socket on the lamp), `'name'`, `'ahead'`, or `{ yaw, pitch }` in degrees, right and up positive, any finite number: the body clamps them to its reach. `'name'` is refused, "not in this release" (the lamp has no sound direction), and so is `'face'` on 11091 and older; `'face'` is one turn toward the face in view only on a lamp with a measured `--gaze`: its `done` is `finished` with where the head got to, or `dropped`, "no face in view"; on a customer lamp (stable 12587, no `--gaze`) it is `dropped`, "this lamp's gaze is not measured, so it cannot look at a face"). On 10824 a look on a resting lamp could end `cut_short`, "not there in time: something holds the head", with no hand on it; from 11048 it ends `finished` or `clamped` with where the head stopped. With `{ wait: true }`, the body's `done` instead of the door's answer: `finished` with `yaw`, `pitch` and `clamped`, or `dropped` with why (`the body is not held` when a conversation took the body first). A wait on `look('hand')` is a `bad_request`: a hand-follow has no `done`. | `body` | `body` |
| `lamp.followHand({ forMs, why })`, `lamp.withHand(body, options)` | `await lamp.followHand().start()` then `await following.stop()`, or `lamp.withHand(async (following) => ...)`: a `look` at `'hand'` under a body lease of its own (`forMs`, default 10,000, renewed), until `stop()`, another look, or the lamp takes the body back. `following.ended` says how: `finished`/`stopped`, or `cut_short` with the why. `lamp.stop()` lets go of its lease too. After another look the lease stays held (that look runs under it), and the lamp's own life stands back until `stop()`; a new `followHand()` lets go of it first. A lamp that takes the look without following (before #4183) is `refused`, and the lease let go. Where the hand is comes as `hand` events | `body`, `look` | its own |
| `lamp.move(frames, stepMs, { wait, queue })` | `frames`: 2 frames at least (at most what 10 s allows: 251 at 40 ms) of 5 joints in counts from home, the first and last all 0. `stepMs`: 40–1,000, and 1.5 to 10 s in all. Each joint within the body's reach and speed, else `bad_request` in the body's words; `queue: true` waits for your own move playing and starts on the step it ends, no stop between (the lamp's `LAMP_BODY_MOVE_QUEUE`, off as shipped; otherwise a move as before): send it while the first still plays, without `wait` on the first, and each gets its own `done` | `body` | `body` |
| `lamp.movePoses(poses, { holdMs, wait })` | A `move` through `poses`, each an object of the joints it turns in degrees from the standing pose (`pitch` and `shoulder`/`elbow` up, `yaw` right, `roll`; one left out stays put), eased there and back at 80% of the body's speeds, each pose held `holdMs` (400); at least 1.5 s, at most 10 s. A `LampError` (`bad_request`) before sending for an unknown joint, one farther than a move takes it (pitch and roll 114.3°, yaw 114.3°, shoulder and elbow 87.9° at most before sending (what any lamp may take; the lamp's own reach is the body's and the door refuses past it with the reach in its words: pitch and roll 17.6°, yaw 22.0° (13.2° on 11091), shoulder and elbow 30.8° on a lamp as shipped, 90% of the hardware's range on a dev lamp, and the anti-tip rule still holds)) or poses longer than 10 s. `posesToFrames(poses, { stepMs, holdMs })` gives the frames alone | `body` | `body` |
| `lamp.play(name, { skill, wait })` | `name`: a move recorded in one of your pushed skills (`moves/NAME.json`; `pushSkill`'s answer has `moves`: `kept` and `left_out`); `skill` when two have it. Sent as a `move` of the same frames. From the next build; on the customer build refused, "not routed yet: waits for client packages" | `body` | `body` |
| `lamp.joints(lease, withinMs, targets, { wait })` | `lease`: your held `body` lease. `withinMs`: 0 or more (the body's caps pace each step). `targets`: `{ pitch, roll, yaw, shoulder, elbow }` in degrees, −180 to 180, at least one. The head's `yaw` and `pitch` go as a look; `roll`, `shoulder` and `elbow` as the body's pose, taken only while the lamp stands (else `done` `dropped`, with why). Naming both: one `done`, `finished` only when both are. On a customer lamp all five go; stable 11048 and older take only `yaw` and `pitch` and refuse the others, "not routed yet: …". With the body silent for 15 s, name both yaw and pitch. With `{ wait: true }`, the body's `done`, as `look`'s. | `body` | `body` (named) |
| `lamp.light(colour, level = 3, forMs = 5000, pattern)` | `colour`: `yellow`, `red`, `green`, `blue`, `cyan`, `purple`, `orange`, `pink`, `white`, `warm`. `level`: 1–5. `forMs`: 1–30,000. `pattern`: none (steady), `'breathe'` (level 2 or up), `'candle'` (3 or up) or `'pulse'` (2 or up). Under its level a pattern is `refused`. The ring plays one pulse a minute for a computer: a second within the minute shows its colour and level steady, without its pulse. A light never blinks. To hold one longer than 30 s use `lamp.holdLight` (next row); with a loop of your own, send it again before `for_ms` runs out (about every 25 s, `examples/pomodoro.js`) and wake that loop at once on a stop or a skip, or the program answers late; `stop` ends it | `light` | no |
| `lamp.holdLight(colour, level, pattern, { onError })` | The same light, kept on past one ask's 30 s: asked now and again at half the lamp's hold limit until the handle's `stop()`. A refused renewal ends it and goes to `onError` (else stderr) | `light` | no |
| `lamp.ring(pixels, { forMs = 5000, brightness, fadeMs })` | `pixels`: one colour alone fills the ring: `'#rrggbb'` or `[r, g, b]` as `lightRgb` does, or a `light` name such as `'red'` (level 3); or one colour per pixel, from pixel 0 around the ring, each `'#rrggbb'` or `[r, g, b]` 0–255, exactly `lamp.ringPixels` of them (hello's `limits.ring.pixels`, 32 on today's ring). `brightness`: 0–100, 100 by default, under the ring's own ceiling (lower at night). `forMs`: up to 30,000. `fadeMs`: 1,000–60,000 | `light` | no | as `light` |
| `lamp.lightRgb(rgb, { forMs, brightness, fadeMs })` | one colour of your own for the whole ring, `'#rrggbb'` or `[r, g, b]` | `light` | no | as `light` |
| `lamp.lightOff({ forMs = 30000 })` | put the light out for `forMs`: a ring of black pixels (there is no level 0 for `light`), so the lamp's own light is back when it lapses or at `stop()`; to keep it out longer (a bedtime wants minutes) ask again before it lapses, about every 25 s as the `light` row says (`examples/pomodoro` does the same for a colour), and wake that loop at once on a stop or a wake-up word, or the lamp answers late. A turn's face, the privacy and mute marks, the camera mark and the person's own light stay on top. A lamp with no pixel ring: `bad_request` | `light` | no | as `ring` |
| `lamp.ringPixels` | how many pixels the ring has, from hello; `undefined` from a lamp before pixel lights | | | |
| `lamp.language` | the owner's language from hello, one of `'en'`, `'vi'`, `'ja'`, `'zh'`, `'ko'`, `'fr'`, `'da'`, so a program's own lines can follow it; `'en'` from a lamp that says none (one from before this) | | | |
| `lamp.build` | the lamp's build from hello, the text the owner's app shows (`'143+ab12cd34ef56'`: its update sequence, a plus sign and the first twelve of its commit), to quote in a bug report; `null` from a lamp that says none (one from before this, or one without its update state); `lamp hello` prints it | | | |
| `lamp.say(text, { rephrase, wait })` | `wait`: resolves to its `done` once said (`finished`), or `dropped`/`cut_short` with why. `text`: words, at most 900 UTF-8 bytes (about 900 Latin letters, 300 in a three-byte script), the voice's own cap, checked here before sending as the lamp checks it, never stricter; spoken **exactly as written** through the lamp's speech service (no model, no tools) once the person isn't talking. `{ rephrase: true }`: the lamp's model says it in its own words instead, as before. Since #4958 `say` is exact by default; before it, every say was the model's version, which `{ rephrase: true }` keeps `lamp.speak(...)` is the same call under the grant's name. | `speak` | no | 6 a minute, 60 an hour with the rates on; refused in quiet hours where the lamp sets them |
| `lamp.cameraSnapshot()` | none; resolves to the camera's newest picture, a JPEG `Buffer` about 320 across. Refused while the lamp is private, or with the camera closed. On the fake, `fake.picture = buffer` sets the picture it carries; the default is the smallest whole JPEG, which no image library opens. | `camera` | no |
| `lamp.cameraStream(on = true, fps, size)` | `fps`: 1 to 30 a second at most (2); `size`: `640x480` (the default) or `1280x720`. Where the eyes serve every frame (the answer's `fast: true`; on in the product's `lamp-eyes.service`, shown on stable 12587), each `camera.frame` comes as the camera made it, with the JPEG as `data` (a Buffer); otherwise the eyes' newest frame, about 1 to 2 a second, with `jpeg` in base64. `fps_now` is the rate lately; each new frame once, until `cameraStream(false)`, `stop` or a `camera.ended` event. Ends with `camera.ended` when the lamp turns private, or after 10 s with the camera closed | `camera` | no |
| `lamp.pose(jpeg)` | `jpeg`: the JPEG as a `Buffer` or `Uint8Array`. Resolves to one person's pose in a JPEG of this computer's own (a frame it has), from the lamp's NPU: `{pose, width, height, model, ms}`, `pose` being `{score, keypoints}` (the 17 COCO keypoints in COCO order, each `{x, y, score}` in the picture's own pixels) or `null` with no person, `ms` `{decode, npu, post, total}`. At most 150 KiB of JPEG (204,800 characters of base64 on the wire), checked before sending: a 640x480 frame at high quality fits. Off unless the lamp's `LAMP_NPU` is on (`off`); `preparing` with `retry_ms` while the lamp fetches its model on first use; `unavailable` with no model or no NPU; `rate` (15 a second, 5 warm, 1 hot) and `busy` with `retry_ms`; refused while private and beyond the lamp's own network. In development: unit tests only, not yet on a lamp (2026-11-19). On the fake, `fake.pose`, `fake.poseSize` and `fake.poseModel` set the answer (`null` for nobody); `refuse_next('pose', 'preparing', why, 2000)` stands for the lamp's NPU states. | `camera` | no |
| `lamp.microphoneStream(on = true)` | none but `on`. The room's sound as `microphone.audio` events, one each 20 ms block as the lamp's ears hear it: mono, 16 kHz, signed 16-bit little-endian samples as `data` (a Buffer, 640 bytes a block), with `sequence`, `lost` (blocks lost since the last one sent: on the way, or because this computer read too slowly), `sample_rate`, `channels`, `format` (`s16le`) and `bytes`. The answer says the same shape and `source` (`mic1`). On again replaces it; until `microphoneStream(false)`, `stop` or a `microphone.ended` event: at once when the lamp turns private, at once when more than one person is in view ("someone else is here": the lamp can't tell its owner from anyone else), within 2 s when the lamp's eyes stop saying who is in view ("the room isn't seen"), within 1 s when the ring doesn't say it drew its mark ("the ring is not showing the microphone's mark"), or within 2 s when no sound comes (a lamp that doesn't share its microphone, `LAMP_BUS_AUDIO` off). A re-pairing without `microphone` ends it. Refused while private, with more than one person in view or the room unseen, from beyond the lamp's own network, where the ring can't show its mark, and unless the owner switched it on (`LAMP_CONTROL_MICROPHONE=on`, off by default) | `microphone` | no |
| `lamp.speakerStream(sampleRate = 16000)` | `sampleRate`: 16000 or 24000. Opens a speaker stream and gives its handle: `speakerWrite(pcm)` (mono S16LE samples, sent as 20 ms binary frames of at most 9,600 bytes, each a 4-byte big-endian header length, the header `{"ev":"speaker.audio","sequence":N}` and the samples), `playWav(path)` (PCM16 mono WAV at the stream's rate, in real time; resolves `{ ms, ended }`), `stop()`, and `turn`, `sampleRate`, `frameMs`, `bufferMs`, `ended`, `stats`. The answer has `sample_rate`, `format` (`s16le`), `frame_ms`, `buffer_ms`, `source` (`speaker`) and `turn`. Events `speaker.stats` every 2 s (`buffered_ms`, `lost`, `underruns`, `limited`, `stray`) and `speaker.ended` (`why`, `turn`) at once when the lamp turns private or is muted, when the ring doesn't show its mark, when the lamp or the person speaks, after 2 s with no frame (`idle`), after 10 minutes (`limit`), or when another stream replaces it (`replaced`). Refused while private or muted, `busy` when the voice can't take it, from beyond the lamp's own network, and unless the owner switched it on | `speaker` | no |
| `lamp.sound(name)` | `name`: `hum`, the lamp's own short hum, or one of your clips (`uploadSound`), a clip plays once the person isn't talking, as an exact `say` does; the hum is rarer: its `done` says `dropped` within 15 s of the lamp's last turn ("the lamp spoke a moment ago"), or with another sound in the last 30 s | `speak` | no |
| `lamp.uploadSound(name, wav)` | `name`: a lowercase letter, then lowercase letters, digits, `_` or `-`, up to 64, never `hum`. `wav`: a Buffer, a Uint8Array or a path, a WAV of 16-bit mono PCM at 24 kHz, up to 30 s, no sample past −12 dBFS and no 10 ms past −30 dBFS RMS (the lamp's speaker cap: a steady tone peaks near −27 dBFS at most, so a clip at −14 dBFS is refused). Sent in 36 KiB parts and checked whole on the lamp, over a clip of the same name. Resolves to `{name, bytes, ms}`. Each computer keeps up to 64 clips and 20 MB (`limits.sounds`); revoking it deletes them | `speak` | no |
| `lamp.sounds()` | your clips on the lamp, each `{name, bytes, ms}` | `speak` | no |
| `lamp.removeSound(name)` | deletes one of your clips | `speak` | no |
| `lamp.notes`, `lamp.notes.set(key, value)` | `lamp.notes` is the namespace of the four calls below, each also `lamp.notesSet(key, value)`, `lamp.notesGet(key)`, `lamp.notesDelete(key)`, `lamp.notesList()`. `set` keeps `value` (any JSON, at most 16384 bytes serialized) under `key` (1 to 64 of letters, digits and `. _ : -`), over one of the same key: `{key, bytes}`. A computer keeps 256 keys and 256 KiB of keys and values at most (`lamp.limits.notes`); one past either is refused (`refused`, "full"). Your notes outlive your program and the lamp's restart, are only yours, and go when the owner lets you go | `notes` | no |
| `lamp.notes.get(key, fallback)` | the value under `key`, or `fallback` (undefined) when none is kept (a stored `null` comes back as `null`). | `notes` | no |
| `lamp.notes.delete(key)` | drops `key`; whether it was kept. | `notes` | no |
| `lamp.serviceRead(service, args)` | a skill's run on the control socket only (#6432): one read of a linked service (`service` a lamp-services code such as `gmail`, `args` as its `service_read` takes them); lamp-services' `result`. Off unless `LAMP_SKILL_TASKS=on` | `<service>-read` | no |
| `lamp.serviceWrite(service, args)` | a skill's run only: a write, only prepared: `result` holds its `read_back` and `held: true`, and the person's spoken yes sends it, never the run (`send_id` and `said` are refused) | `<service>-write` | no |
| `lamp.notes.list(prefix)` | your keys that start with `prefix`, sorted: `keys` (each `{key, bytes}`), `count`, `total`, `bytes`, `keys_max`, `bytes_max`. | `notes` | no |
| `lamp.volume({ to, step, mute })` | exactly one of `to`: 0–100 of what the lamp allows (0 is muted), `step`: `'up'` or `'down'` (the voice's own step, within the lamp's floor and ceiling), or `mute`: `true` or `false` (an unmute brings it back to where it was). Resolves to `{ level, muted }`, the level it left. The person's own volume, the same the voice and the app set | `speak` | no |
| `lamp.stop()` | | none | no |
| `lamp.startTurn(prompt, { wait })` | `prompt`: words said first, as `say`'s `text` (`undefined`: none). Opens a conversation turn as a tap on the head does: the person's next line is answered as spoken to the lamp. Resolves `{"to": "voice"}`; with `wait`, its `done`: `finished` once the answer has sounded, else `dropped` with the voice's why (`dropped: nobody spoke`). Refused in quiet hours where the lamp sets them, as `say` | `speak` and `hear` | no |
| `lamp.endTurn()` | Ends the turn this computer started, never another's: `{"turn": "ended", "started": <the turn.start's id>}`, and the start's `done` follows. With none, `busy` ("not this computer's turn") | `speak` | no |
| `lamp.setListening(on)` | `false` holds this computer's mute: `{"mute": "held"}` (again: the same, nothing new). `true` lifts it: `{"mute": "lifted"}`, or `{"mute": "nothing_held"}`. The person wins: a hand on the head lifts it, said as a `done` `cut_short`, "a hand on the head", naming the `listen.set` that held it; and it ends when this computer's last connection closes or it is revoked. A `stop` doesn't lift it. Nothing the lamp hears reaches a computer either way **Caution (11 Nov 2026):** on the earlier stable 11716 a mute held while the lamp was answering crashed the voice's second worker once, and the lamp stayed muted by its restart guard until a tap on the head; not reproduced on stable 11756 (idle and during an answer, 11 Nov 12:18 and 12:21; GUIDE.md, `set_listening`). On a lamp still on 11716 or older, do not hold a mute from a program someone depends on. | `hear` | no |
| `lamp.agentTask(text)` | `text`: what the lamp's own agent (OpenClaw or Hermes, its default) is to do, 1 to 2000 characters, not only white space. Resolves `{"task": <number>, "engine": "openclaw" or "hermes"}` once the task has started; its steps come as `task.progress` and its end as `task.done`, to this computer alone. Refused `off` unless the lamp's `LAMP_TASKS_COMPUTER_TASKS` is on, `unavailable` when its agent can't be reached, `refused` when its agent isn't OpenClaw or Hermes or isn't ready, `rate` past one a minute and 20 a day. `agent` is given only by the owner in the app, never by default. The real agent runs only on a lamp with `LAMP_TASKS_COMPUTER_TASKS=on` in lamp-tasks and OpenClaw or Hermes as its agent (on Hermes: `task.done` with its last words, no `task.progress` steps yet); the virtual lamp (`lamp-sim --tasks`) runs a stand-in brain that only shows the event shape, and its answers say "stand-in brain on the virtual lamp: no real agent ran". | `agent` | no |
| `lamp.thinkFast(text, system)` | `text`: what to ask, 1 to 8192 bytes, not only white space; `system`: how to answer, at most 4096 bytes. Resolved with the model's text. Refused `off` when the lamp has no think socket (`LAMP_TASKS_THINK` in lamp-tasks), `busy`, `refused`, `unavailable`, `rate` past 6 a minute and 200 a day. `agent` is given only by the owner in the app, never by default; the model, key and endpoint are the lamp's. The virtual lamp's fake answers `fake model: <text>`. | `agent` | no |
| `lamp.ros()` | none. Asks the lamp to switch THIS connection to its ROS-style session (docs/ros-door.md); resolves `{"protocol": "foxglove.websocket.v1", "grants": [...], "caps": {...}}` (`caps` as `hello`'s `limits.ros`). After it the connection carries Foxglove's frames and no door op, so this `Lamp` is not used for door ops again: open a second connection for them. Refused `no_grant` without `bus`, `off` unless the lamp has `LAMP_CONTROL_ROS=on`, `rate` (with `retry_ms`) past the door's per-computer connections (`PER_PEER_MAX`) of one pairing. `bus` is given only by the owner in the app, or an app's manifest, never by default. The virtual lamp's fake answers and goes on taking door ops. | `bus` | no |
| `lamp.request(op, fields)` | any op of the schema, checked against it first | the op's | |

**A look's or a `joints`' `done` on a resting lamp:** a resting head or base
can stop a little short of where it was sent, against its own friction or
weight. Stopped within 24 counts (about 2 degrees), the `done` is `finished`
with `yaw` and `pitch` where the joints stopped, and `clamped: true` when that
is more than half a degree from what was asked; stopped farther short, it is
`cut_short` after 5 s, saying how many counts short. Read the angles from the
`done`, not from what you asked.

A lamp has no rate limits, except two guards: refused actions, 20 a second (past it the connection closes), and changes of the phrases a connection listens for, 6 a minute. Hello's `limits` says `"rates": "off"` with those two as `refused` and `phrases`. `say`, `sound` and `turn.start` are still refused in quiet hours where this lamp sets them (off by default). A loop that sends a refused call again at once (a light while the lamp is private, a note while it is paused) hits the first guard: 20 refusals a second close the connection. On a refusal, wait for the event that mends it (`lamp.changed`) or for your next turn of the loop, not for the next tick of the clock.

**Refusals** reject with `byCode[code]`, a `LampError` with `code`, `why`
(the lamp's own words), for `rate` `retryMs`, and `whatToDo`, the line below
for its code (`WHAT_TO_DO`):

| code | what to do |
|---|---|
| `unpaired` | Pair again with a new code from the owner's app (`lamp pair CODE --pin PIN`): this computer isn't paired, was revoked, or its key no longer matches. |
| `no_hello` | Say hello first: `Lamp.connect()` does; with `request()` alone, send `hello` before anything else. |
| `no_grant` | Ask the owner to tick this grant for this computer in the app, then connect again: grants are read at hello. |
| `no_lease` | Hold a `body` lease first (Python `lamp.lease("body")`, JS `lamp.withLease(['body'], ...)`); `joints` names it. |
| `lease_lost` | The lamp took the body back; `why` says why (a conversation, a hand, private, a stop). Let it be, and take a new lease later. |
| `busy` | Someone else holds the part (the owner's app, another computer) or your own earlier lease does: try later, or let go of yours first. |
| `refused` | The part's own check said no, in its words in `why` (out of reach, under a pattern's least level, not routed on this lamp yet). Change the request: the same one is refused again. |
| `quiet_hours` | It's the lamp's quiet hours (`limits.quiet_hours`, off unless this lamp sets them): `say`, `sound` and `turn.start` wait until they end. A light is still fine. |
| `private` | The person set the lamp private: it neither sees nor hears for computers. Wait for `lamp.changed` with `private` false. |
| `paused` | The person paused the lamp. Wait for `lamp.changed` with `paused` false. |
| `asleep` | The lamp is asleep. Wait for `lamp.changed` with `asleep` false. |
| `rate` | Too many of one kind too fast: wait `retry_ms` and send it again. With the rates off (the default), only refused actions and phrase changes are bounded. |
| `bad_request` | The request doesn't fit the protocol; `why` names the field. Check it against the schema (control.schema.json). |
| `off` | Developer access is off on this lamp: the owner turns it on in the app. For `pose`, the lamp's NPU service is off (its LAMP_NPU switch). |
| `preparing` | The lamp is fetching its pose model from the Store on first use: wait `retry_ms` (about 2 s) and ask again. |
| `unavailable` | No pose model could be fetched or checked, or this lamp has no NPU: with `retry_ms` the lamp tries again then; without it, pose won't work on this lamp. |

On stable 10824 and older, `busy` with `retryMs` also means a motion still
plays (the last gesture, move or feeling's move lamp-control sent, from any computer; the lamp's own motions don't count): wait `retryMs`
and send it again. Without `retryMs`, it is a held part, as above.

### Skills

| call | parameters | grant |
|---|---|---|
| `lamp.pushSkill(folder)` | on customer lamps from stable 11091 on (11048 and older refuse it). A skill folder (`SKILL.md`, `skill.toml` with a `version`): packed and sent in parts. The fuller check is the Python SDK's `lamp skill check` | `skills` |
| `lamp.skills()` | | `skills` |
| `lamp.removeSkill(name)` | one of this computer's own pushed skills | `skills` |
| `lamp.pushApp(path)` | an app of your own as its packed tar (format 2, unsigned, 4 MiB at most; `lamp app pack DIR` in the Python SDK makes it), checked here and sent in parts; resolves with the lamp's `app`. Every manifest grant must be this pairing's (never `remember`) | `skills` |
| `lamp.apps()` | this computer's own pushed apps, each with `stopped` | `skills` |
| `lamp.removeApp(name)` | one of this computer's own pushed apps | `skills` |

### The Store

| call | parameters |
|---|---|
| `sendLoginCode(email, opts)` | the account emails a sign-in code |
| `signIn(email, code, opts)` | the account's token; kept for `lamp` unless `{ keep: false }` |
| `submitApp(tarBytes, { icon, cover, title, description, category, filename, ...opts })` | an unsigned format-2 tar; the app, `review_status` `pending`, `unlisted` until approved and made public |
| `submissions(id, { page, limit, ...opts })` | one app of yours, or `{ data, total }` |
| `requestPublic(id, opts)` | an approved app's ask to go public; staff decide |
| `saveToken`, `keptToken`, `forgetToken`, `endpoints` | the kept sign-in, and where the Store is |

`opts` is `{ token, where }` or `{ token, staging, store, account }`.

### The `lamp` command

| command | options |
|---|---|
| `lamp find` | none: lamps on this network by mDNS. Finds none today: no lamp announces itself (any build) |
| `lamp pair CODE --pin PIN [--host HOST] [--port 7731] [--name NAME]` | `CODE`: the 8-digit code. `--pin`: the 64-hex pin the app shows (required). `--host`: the address, `lamp-xxxx.local` or an IP; give it, as no lamp announces itself by mDNS yet (any build). Without it, found by mDNS by the pin's first 16 hex. `--port`: 7731. `--name`: this computer's name in the app. An older pairing at the same host and port is asked (hello) and removed only when that lamp says this computer is no longer paired with it, or, at a loopback address (`127.0.0.1`, `::1`, `localhost`), when another lamp answers there now; on a LAN address another lamp answering keeps it (it may have moved), as does one that still answers or does not answer, and `lamp pair` says which |
| `lamp hello [LAMP_ID]` | a paired lamp's id, or the only one: connects and shows its grants |
| `lamp unpair [LAMP_ID]` | a paired lamp's id, or the only one: forgets this computer's pairing with it; the lamp still lists this computer until its owner removes it in the app |
| `lamp speaker FILE.wav [LAMP_ID]` | plays a PCM16 mono WAV (16000 or 24000 Hz) through the paired lamp's speaker in real time (`speaker` grant); `lamp speaker - [LAMP_ID] --rate N` reads raw PCM16 mono samples on stdin at `--rate` (16000, or 24000) |
| `lamp skill push FOLDER [LAMP_ID]` | a skill folder, put on the paired lamp (`skills` grant). Push, list and remove work on customer lamps from stable 11091 on |
| `lamp skill list [LAMP_ID]` | this computer's own pushed skills |
| `lamp skill remove NAME [LAMP_ID]` | takes one of them off the lamp |
| `lamp ls [--topics\|--services]` | the ROS-style bus ([docs/ros-door.md](../../docs/ros-door.md), the `bus` grant): every topic with its type and every service this pairing may use. All of these take `--lamp ID_OR_ADDRESS` and `--json` (JSON Lines) |
| `lamp echo TOPIC [--once] [--timeout S]` | each message on a topic as it comes; `--once` ends after one (5 s unless `--timeout`) |
| `lamp hz TOPIC [--window N] [--seconds S] [--timeout S]` | messages a second a topic says |
| `lamp pub TOPIC JSON [--latest]` | one message on your own topic (`app/<id>/...` or `demo/...` only); `--latest` keeps it for who listens later |
| `lamp call SERVICE [JSON] [--timeout S] [--no-wait]` | a service by name (`voice/say`, `body/mood`, ...): its answer; for a gesture or move on `body/mood`, waits for the body's word unless `--no-wait` |
| `lamp fast PROMPT [--system TEXT] [--no-persona] [--timeout S]` | think fast: a line from the lamp's chat model |
| `lamp slow TASK [--timeout S]` | think slow: a task for the lamp's agent, its steps, then its answer |
| `lamp move FRAMES [--step-ms N] [--name NAME] [--timeout S] [--no-wait] [--priority P] [--source S]` | a move of your own: frames of degrees from standing |
| `lamp app push APP.tar [LAMP_ID]` | an app's packed tar of your own (format 2, unsigned; the Python SDK's `lamp app pack` makes it): checked first, then put on the paired lamp (`skills` grant) |
| `lamp app list [LAMP_ID]` | this computer's own pushed apps |
| `lamp app remove NAME [LAMP_ID]` | takes one of them off the lamp |
| `lamp help` (also `lamp --help`, `lamp -h`) | none: prints the commands and exits 0. A misspelt option is one line and the same list, exit 2 |
| `lamp fake [--every 10] [--cycles N] [--everything] [--hands]` | `--every`: seconds between arrivals (10). `--cycles`: stop after N (default: until Ctrl-C). `--everything`: answer every op, without refusing what lamp-control doesn't route yet. `--hands`: a hand waves for 3 s after each arrival, and looks are answered, as on a lamp with the body's lease socket |

`lamp skill check` is the Python SDK's. `LAMPOS_HOME` sets where the key and
pairings are kept, for every command.
`LAMPOS_LOG=debug` prints every frame to and from the lamp on stderr, secrets
redacted ("Seeing every frame" above).
