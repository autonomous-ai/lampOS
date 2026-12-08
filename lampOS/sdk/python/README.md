# lampos: program a lampOS lamp from your computer

The Python client for the lamp's v1 control protocol
([docs/control.md](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/docs/control.md),
messages in
[control.schema.json](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/docs/control.schema.json)).
It runs on your computer, never on a lamp. Its command is `lamp`; the guide's kit has its own, `lm`
([which tool when](../../dev/README.md#which-tool-when)).

**New here?** [docs/develop.md](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/docs/develop.md) is the 10-minute quick-start: the fake lamp, a first program, pairing, lamp-mcp and skills.

**As of stable 11450 (10 Nov; later builds do more):** lamp-control is on every lamp,
and answers once the owner turns on developer access in the app. Five gaps,
and what to do ([more](../README.md#on-a-customer-lamp-today)):
- **Play and a look at a face:** `play` is refused, "not routed yet: waits for client packages", and so is `look` at `face` or `name`, "not in this release". Send a recorded move as `move`; look at `ahead` or an angle.
- **A motion's end:** `wait=True` on `gesture`, `move` and `express` returns when the lamp takes the motion, not when it ends (the next build ends it at the body's `done`).
- **Limp and pose:** the body's limp and hold-a-pose can't be reached from a computer.
- **No mDNS:** `lamp find` finds nothing. Pair with `--host lamp-xxxx.local` (the lamp's host name) or its IP address; the address is kept for later connects.
- **Event times are UTC:** `at` ends in `Z`. Convert to local time yourself:
  `datetime.fromisoformat(event["at"].replace("Z", "+00:00")).astimezone()`. Key a "today" by your own
  clock (`datetime.date.today()`), not by `at`'s date: UTC's day turns over at 08:00 in Shenzhen.

In 11450: skill push (from 11091), `joints` for `roll`, `shoulder` and `elbow` (the lamp must be standing), a head tap and pet as `touch` events, `body.state`, and a new motion that replaces the one playing instead of being refused `busy`. A `look` on a resting lamp ends `finished` or `clamped` with where the head stopped.

## Changes

- **0.2.2:** `lamp app run` starts with nobody at the desk and no presence
  coming and going on its own; long strings are logged as their length.
- **0.2.1:** `lamp app run DIR|TAR` runs an app on this computer against the
  fake lamp.
- **0.2.0:** `await lamp.get(...)` returns the states asked, by name
  (`{"presence": {...}, "light": {...}}`), as lamp-control's reply carries them
  under `state`; 0.1.0 returned the whole reply. A `light` or `mood` the lamp
  hasn't heard yet is `None`, on the fake lamp too.

## Install

It isn't on PyPI yet. From a checkout of this repository's `lamp-voice`
branch (the default branch; `main`, the older V1, has no SDK):

**Python 3.10 or newer** (`requires-python = ">=3.10"`). A Mac's own
`python3` is often 3.9.6, and pip refuses the SDK there ("requires a
different Python"). Check `python3 --version`; on 3.9, install a newer one
(python.org, or `brew install python@3.12`) and make the venv with it.

```sh
git clone --branch lamp-voice https://github.com/autonomous-ai/lampOS.git && cd lampOS
python3.12 -m venv ~/lampos-venv && . ~/lampos-venv/bin/activate   # any Python 3.10+
pip install './lampOS/sdk/python[check]'    # [check] for `lamp skill check`; or -e; '[check,find]' to find lamps by mDNS
```

No `venv` module (Ubuntu without `python3-venv`)? With `uv` (the kit's `start.sh` installs it): `uv venv ~/lampos-venv && . ~/lampos-venv/bin/activate && uv pip install './lampOS/sdk/python[check]'`.

Without a clone: `pip install "git+https://github.com/autonomous-ai/lampOS@lamp-voice#subdirectory=lampOS/sdk/python"`.
`pip install lampos` from PyPI fails: install from the checkout or that line.
`[find]` finds no lamp yet: none announces itself on stable 11450.

## Try it with the fake lamp (no lamp needed)

`lamp fake` starts a fake lamp on this computer with every grant, pairs this
computer with it at once, and every 10 seconds says a person arrived, the
phrase "good night lamp", and the person left, printing what it is asked.
Keep the trial apart from real pairings with its own `LAMPOS_HOME`:

```sh
# terminal 1
LAMPOS_HOME=/tmp/lampos-try lamp fake
# terminal 2 (from lampOS/sdk/python)
LAMPOS_HOME=/tmp/lampos-try python examples/greet.py
```

Terminal 1 then shows `asked {"op": "gesture", "name": "greeting"}`. A
`lamp app push` here is kept, never run: it says `kept, not run (fake lamp)`. Every
example runs this way: `tour.py` (every kind of call, one step at a time; with `lamp fake --everything` nothing is refused), `greet.py`, `follow.py`, `follow_hand.py` (with `lamp fake --hands`),
`heat_watch.py` (a pulsing orange light once when a joint runs hot: `body.state`'s `temp_c`), `desk_health.py` (keeps the minutes of stuffy air in a note per day, says one line and glows orange after two minutes of it, puts its own light out when the air clears: `air`, `light`, `speak`, `notes`), `visitors.py` (counts the day's arrivals in a note, says nothing when someone comes, and says the count when asked "how many visitors": `look`, `hear`, `speak`, `notes`), `posture.py` (one small slow head tilt when someone has sat at the desk for a long stretch, counted in a note; says nothing: `look`, `body`, `notes`), `notes.py` (a run counter kept in a note on the lamp), `phrase.py`, `pomodoro.py`, `ci_light.py`, `ask_the_person.py`, `camera.py` (needs a pairing with the `camera` grant, which the owner adds with a new pairing code that names it or by changing the grants of the paired computer, so without it the call is refused `no_grant`; saves `snapshot.jpg` and a stream's `last-frame.jpg`), `curious.py` (a move of your own from poses), `touch.py` (a tap lights the ring, a pet is answered with a feeling; a tap reaches a program from the next build), and `push_skill.py ../examples/hello-skill` (a pairing with `skills` and `speak`).

It answers as a lamp does today: `gesture` and `move` with `{"to": "body"}`,
`express` as the feelings skill's move and light, `say` and `sound`
(`hum`, the lamp's own short hum) with `{"to": "voice"}` and their `done`,
`start_turn` with `{"to": "voice"}` and its `done`, `end_turn` and
`set_listening` as lamp-control does (`FakeLamp.hand_on_head()` lifts a
mute), `look` at `ahead`, `hand` or a yaw and pitch, and `joints` naming
only `yaw` and `pitch`, as stable 10824 took them; and
`play`, and `joints` naming `roll`, `shoulder` or `elbow`, refused
(`refused`, "not routed yet: waits for …"), in lamp-control's own words.
The fake takes what stable 10824 refused: a skill push, and a motion asked while another plays
(stable 10824 answered `busy`). `--everything` answers every op instead.

## Pair with a real lamp

```sh
lamp pair 12345678 --pin 3f9a… --host lamp-xxxx.local   # the code and the lamp's pin (64 hex), both shown in the app
```

No lamp announces itself by mDNS yet (stable 11450), so give `--host`: the
lamp's host name, `lamp-xxxx.local`, or its IP address. Without it, `lamp
pair` finds no lamp. The address is kept with the pairing, so
`Lamp.connect()` needs nothing more; if it changes, pass `host=`.

The lamp's certificate is checked against the pin before any frame is sent
(only the TLS handshake and the WebSocket's upgrade request, which carry no
secret, go first), so the code's proof never reaches another host, and the pin is inside the
proof too. There is no pairing without it. The pairing is kept in
`~/.config/lampos/` (or `$LAMPOS_HOME`, which is made private too, so point it at a folder of its own): the folder is yours alone (0700),
the key and `lamps.json` 0600, and the pin is checked again on every
connection.

## Program it

```python
import asyncio
from lampos import Lamp

async def main():
    async with await Lamp.connect() as lamp:
        await lamp.on("person.arrived", lambda event: lamp.gesture("greeting"))
        await lamp.wait_closed()

asyncio.run(main())
```

**Move the head** (a body lease first; degrees, right and up positive; the body clamps to its reach):

```python
async with lamp.lease("body"):
    await lamp.look(yaw=20, pitch=5, wait=True)                      # turn it
    await lamp.move_poses([{"pitch": 3}, {"yaw": -3}], wait=True)    # a move of your own, from poses
```

- **Events:** `await lamp.on(name, handler)` (a handler may be a
  coroutine) subscribes, and raises the lamp's refusal, `NoGrantError`
  without the event's grant: `person.*` needs `look`, `phrase.heard` needs
  `hear`. Not awaited, the refusal comes out of `wait_closed()` instead.
  `on()` returns an awaitable `Subscription`, not a future: to wait on
  several, `await asyncio.gather(lamp.on(...), lamp.on(...))`.
  `lamp.off(name, handler)`. A `phrase.heard` handler given `phrases=[...]`
  hears only those; one given none hears every phrase the program listens for:

  ```python
  await lamp.on("phrase.heard", start, phrases=["start studying"])  # start() hears only this
  await lamp.on("phrase.heard", stop, phrases=["all done here"])    # stop() hears only this
  await lamp.on("phrase.heard", log)                                # log() hears both
  ```

  Each needs its grant:

  | event | fields | grant |
  |---|---|---|
  | `person.arrived`, `person.left` | `count`, `near` (0–1, share of the picture's height) | `look` |
  | `person.stood_up` | `side` | `look` |
  | `person.facing` | `facing` | `look` |
  | `hand` | `seen`; when seen, `x`, `y` (the palm's centre, 0–1 from the left and top), `size` (the palm's width, 0–1 of the picture's), `open`, `confidence`. By edge, at most 4 a second; `seen: false` once, 1 s after the last hand | `look` |
  | `phrase.heard` | `phrase`: one you registered (`on(..., phrases=[...])`), never what else was said | `hear` |
  | `name.heard` | `score`: how sure the listener was, 0–1 to a hundredth (real calls 0.90 to 1.00; a sound like the name has reached 0.94–0.98, so a program acting on its own may want 0.99) | `hear` |
  | `sound.heard` | `class`, `score` | `sound` |
  | `touch` | `kind` (`tap`, `pet`, `hold`), `where` | none |
  | `button` | `press` (`press`, `long_press`) | none |
  | `time` | your schedule | none |
  | `lamp.changed` | `lamp_state`: `talking`, `paused`, `private`, `asleep`, `muted_after_fault` (each true or false; the last is the lamp muted by its restart guard after a fault, not by the person; a lease change is a `lease` event) | none |
  | `volume.changed` | `level` (0–100), `muted`: the speaker's volume changed, whoever changed it (the person by voice or in the app, or a computer) | `volume` (or `speak`) |
  | `lamp.said` | `text`, `by`, `source`, `cut`: a line the lamp said out loud (its fixed phrases, a computer's own say back to it, a reply said to the owner); never what a person says | `speech` |
  | `task.progress` | `task`, `n`, `kind` (`call`, `reply`, `error`), `tool`, `args`, `result`, `ok`: one step of a task this computer started with `agent_task`, sent to it alone; `args` and `result` are the agent's own words, cut short (untrusted text) | `agent` |
  | `task.done` | `task`, `state` (`finished`, `needs_input`, `stopped`, `failed`), `result` (the agent's last reply, when one was seen; untrusted text): a task this computer started has settled, once | `agent` |
  | `body.state` | `joints` (`pitch`, `roll`, `yaw`, `shoulder`, `elbow`: each `deg`, `counts`, `goal_deg`, `load`, `moving`, `temp_c`) and `lamp` (`light`, `talking`, `private`), at most 25 a second (12.5 today) | `body` |

- **State:** `await lamp.get("presence", "lamp")` returns the states asked,
  by those names, as lamp-control answers them: `{"presence": {...},
  "lamp": {...}}`. Behaviour change: it used to return the whole reply.
  `light` is the person's own (`on`, `colour`, `level`) with `shows`, what the
  ring draws now; the fake's `shows` is the newest light asked while it lasts. `shows.pixels` (32 of `#rrggbb`,
  optional) is there only while a computer holds its own pixels (`ring`, `light_rgb`) and the ring draws that light:
  each as asked of the ring (at the `brightness`; the ring's own ceiling may draw it dimmer), and the nearest named
  light beside them. The fake says them as lamp-control does.
- **Actions:** `express`, `gesture`, `look`, `move`, `play`, `joints`,
  `light`, `say`, `sound`, `stop`, and the turn and mute calls
  `start_turn`, `end_turn`, `set_listening`, and `agent_task` for the lamp's own agent. Each returns when the lamp has taken it;
  `wait=True` on a gesture, move or play returns its `done` when it has
  ended: `finished`, or `dropped` / `cut_short` with the body's `why` (the
  person using the lamp, replaced by a newer motion). A lamp whose hello
  `limits` don't say `motion_done` (lamp-control from before #4209) says
  nothing back for `gesture` and `move`, so there their wait returns at the
  answer, `{"to": "body"}`.
- **A new motion cuts the one playing short:** a gesture, move or feeling's
  move asked while another plays (whoever asked it) replaces it, eased out
  from where the body is under its own caps. While the person is using the
  lamp (a conversation, a hand on it), the new one is dropped by the body
  ("the person is using the lamp"); the door has already answered
  `{"to":"body"}`. **Stable 10824 and older** refuse it instead: `busy`,
  "busy: a motion plays for N ms more", with `retry_ms`. Wait `retry_ms`
  and ask again.
- **Closing gives your light back at once.** When a computer's last
  connection closes, the lamp gives back the light it asked for and stops
  each `say` of yours, waiting or playing, as `stop` does: its `done` comes
  `dropped`, "dropped: stopped by its asker". A script that lights the ring and exits shows it for a
  moment only: stay connected while it should show (`examples/ci_light.py`).
- **Leases:** `async with lamp.lease("body"):` holds the body for looks,
  moves and joints, renewed for you, until the block ends or the lamp takes
  it back (a hand on its head, a conversation): `lease.state`,
  `lease.lost_why`. When the connection closes the lamp ends the lease and
  says nothing: `lease.state` is `lost`, `lost_why` "the connection closed",
  at once; take a new lease on the new connection.
- **Following a hand:** `async with lamp.follow_hand() as following:` has
  the body follow the hand it sees, under a body lease of its own, waiting
  while the hand is gone, until the block ends, `lamp.stop()`, another
  `lamp.look(...)`, or the lamp takes the body back. lamp-control answers it
  `{"to": "body", "follow": "hand"}` with no `done`, so
  `await following.wait()` is told here: `how` and `why` (`stopped`,
  `stop`, `another look`, or the lease's why). Needs `body` and `look`;
  each start is a look. See
  `examples/follow_hand.py`.
  A lamp that takes the look without answering `follow: "hand"` (a
  lamp-control from before #4183) is refused, "this lamp doesn't follow a
  hand yet", and the lease let go.
- **Refusals** are typed: `lampos.errors.BY_CODE["rate"]` (with
  `retry_ms`), `["no_grant"]`, `["private"]`, ...
- **Synthetic hands:** `lampos.testing.hand_track(path, seconds=, hz=,
  seed=)` makes a track in `humans/hands/tracked`'s shape (`x`, `y`,
  `size`, `open`, `confidence`, `t` in µs; `wave`, `circle`, `across`,
  `still`), `hand_events(track)` the `hand` events lamp-control's watch.rs
  tells for it (by change, at most four a second, rounded to 2 places,
  `seen: false` 1 s after the last), and `FakeLamp.emit_hand_track(track,
  realtime=)` says them. `lamp fake --hands` waves a hand for 3 s after
  each arrival and answers a look at it.
- **In your tests:** `await fake.connect()` gives a `Lamp` already paired with
  the fake (its own temporary keyring, closed and removed with the fake), so a
  test of your program needs no code, pin or `LAMPOS_HOME`:

  ```python
  async with FakeLamp() as fake:
      lamp = await fake.connect()
      await lamp.say("hello")
      assert fake.asked("say") == [{"text": "hello"}]
  ```

  The fake pairs with `body`, `light` and `speak` only, as a real pairing the
  owner chose might; an app that listens (`hear`) or reads the air needs more:
  `FakeLamp(grants="all")` is every grant the protocol names, or name your own.

  `lampos.testing.FakeLamp(grants=...)` is the same fake
  lamp: `emit(event, **fields)`, `refuse_next(op, code, why)`,
  `done(re)`, `lease_event(lease, state, why)`, and `requests` /
  `received` for what it took. Its `light` keeps lamp-control's pattern levels
  (a `breathe` at level 1 is refused) and answers `{"to": "ring"}`.
  `pulses_dropped` lists a second pulse within a minute, which the ring shows
  steady, without its pulse (and says nothing). A `microphone_stream` on it
  sends a quiet 440 Hz tone, one block every 20 ms (`tone_block`);
  `lose_audio(n)` skips `n` blocks, said in the next one's `lost`, and
  `await set_private()` or `await set_in_view(2)` ends each stream with
  `microphone.ended`.
  A `move` it takes is one lamp-control takes: steps of 40 to 1,000 ms, 1.5 to
  10 s in all, from home and back, each joint within the body's reach and speed
  (`lampos.moves.move_refusal`, its words).

**When the lamp restarts** (every update), the connection closes and
`wait_closed()` returns. A long-running program runs under
`Lamp.keep_connected(setup)` instead: it connects, runs `await setup(lamp)`
(subscribe, take leases), waits for the connection to end, then connects
again and runs `setup` again, pausing 1, 2, 5, then 10 s while the lamp
can't be reached. It stops at once on what connecting again can't mend (no
pairing, another lamp at the address, a revoked computer, a refused
subscription such as `no_grant`) and on anything `setup` raises; cancel it
to stop.

```python
async def setup(lamp):
    await lamp.on("person.arrived", greet)

await Lamp.keep_connected(setup)
```

`FakeLamp.restart()` closes every connection as a lamp's restart does, to
test it.

**On the lamp itself**, a skill's script connects as its run with `await Lamp.connect()` (with no pairing and no `host`, a `LAMP_CONTROL_TOKEN` that is set and not empty makes it `Lamp.local(token)`; a pairing wins) or `await Lamp.local(token)` (the token from `LAMP_CONTROL_TOKEN`, the socket `LAMP_CONTROL_SOCKET`, default `/run/lampos-control/control.sock`): the same `Lamp`, with exactly the grants the owner said yes to for that skill; `lamp.run` is the run's id and `lamp.skill` the skill it runs for. No pairing: the one-run token is the way in, and a wrong or ended one is refused `no_grant`. It is not the local agent's socket (docs/control.md, "The control socket"). The fake lamp serves it with `FakeLamp(local=True)`, `fake.mint_token(grants, run)` and `fake.end_run(run)`.

**One difference between a paired computer and an installed app: phrases.**
On a paired computer a program registers its phrases with
`await lamp.on("phrase.heard", handler, phrases=[...])`. An installed app's
socket refuses `phrases=` and takes `await lamp.listen_for([...], handler)`
instead. Every other call in this README is the same on both. Code meant to
run both ways picks by `lamp.app`, which is set only on an app's connection:

```python
async def heard(event):
    print("heard", event["phrase"])

if lamp.app:   # an installed app (Lamp.connect_app)
    await lamp.listen_for(["start studying"], heard)
else:          # a paired computer (Lamp.connect / Lamp.local)
    await lamp.on("phrase.heard", heard, phrases=["start studying"])
```

**An app installed from the Store** (#7415) connects with `await Lamp.connect_app()`: the socket is the one `LAMP_APP_SOCKET` names in the app's own environment (default `/run/lampos-apps/apps.sock`), there is no pairing, key or token (the lamp knows the app by its cgroup), and the grants are the installed manifest's, never the app's word; `lamp.app` and `lamp.app_version` are its name and version. `await lamp.listen_for([...], handler)` replaces its phrases whole (each told only as `phrase.heard`, never what was said); the manifest's own triggers arrive unasked as `app.trigger` (`lamp.on("app.trigger", ...)`, with a `turn` to `await lamp.took(turn)`); `await lamp.settings()` and the event `app.settings` carry the owner's values; `await lamp.panel(title, lines)` sets the panel, one a minute. When the owner stops, removes or updates the app, its connection closes with the reason (`lamp.close_reason`), no event first. With app tools on (`LAMP_APP_TOOLS`, #8406; `lamp.tools` is True, from hello), the model's call of one of the app's tools (its manifest's tools file) arrives as `app.call` (`lamp.on("app.call", ...)`, with `call`, `name` and `args`), and `await lamp.answer(event["call"], {...})` (or `error="one line"`) answers it within 4.5 s; past that the lamp sends `app.call.stopped` (`{call, why: "timeout"}`) and `answer` returns False. With the manifest's `remember` grant, `await lamp.remember(text)` keeps a fact for the lamp's known person with the app as its source (at most 280 characters once the lamp tidied it; three a minute), and `await lamp.context(line, for_ms=...)` tells the voice a live line it never keeps (at most 120 characters, 1 ms to 10 minutes, renewed by the app); `await lamp.clear_context()` (or `context("")`) takes it back. `context` needs a lamp build with `apps.context` (built after `apps.remember`; an older lamp refuses it):

```python
await lamp.remember("squats 3x10, the 6th too shallow")
for set_no in range(1, 4):
    # Once a set, not each rep: Lamp takes one line a second (`rate` with `retry_ms` past it).
    await lamp.context(f"set {set_no} of 3, 10 squats", for_ms=120_000)
    ...
await lamp.clear_context()  # the workout is over
```

The fake lamp serves all of it with `FakeLamp(app=True, app_name=..., app_grants=..., app_settings=...)` and `fake.app_path`, and `fake.hear_phrase(phrase)`, `fake.trigger(name, phrase, turn)`, `fake.set_app_setting(**changed)` and `fake.stop_app(why)`; `fake.app_facts` and `fake.app_context` are what the app told the lamp, and `fake.refuse_next("apps.remember", code)` refuses the next one with any code.

**Dependencies** (`websockets`, `cryptography`; `zeroconf` to find lamps)
have lower bounds only, as a library's should: the application that uses
it pins them. `cryptography` is loaded only where a key is made or used (a
pairing), so `import lampos` and `Lamp.local(token)` need only `websockets`:
`import lampos` no longer needs `cryptography`; only pairing and keys use it.

Tests: `PYTHONPATH=src python3 -m pytest tests` (needs `pytest`; with
`jsonschema`, the fake lamp checks every request against the schema).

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

## Speaker

With the `speaker` grant (never pre-ticked: the owner ticks it at pairing, and it lets a program
sound like a person) a program plays sound of its own through the lamp's speaker. The lamp must
serve it (`lamp-control --speaker on`), is never private or muted, and shows its ring's mark while
it plays:

```python
async with lamp.speaker_stream() as out:        # 16 kHz mono S16LE; sample_rate=24000 for 24 kHz
    await out.play_wav("hello.wav")             # in real time (each frame 200 ms ahead); returns when played
    await out.speaker_write(pcm_bytes)          # your own PCM, framed in 100 ms binary messages
    await out.drain()                           # wait until what was written has played
    print(out.ended, out.stats)                 # the lamp's why if it ended the stream; newest speaker.stats
```

`lamp speaker hello.wav` does the same from a shell (`-` reads raw mono S16LE from stdin, at `--rate`).
One stream plays on the lamp: opening one replaces another, which is told `speaker.ended` `replaced`
(`out.ended` of the old one, matched by `turn`). It also ends after 2 s with no frame, 10 minutes, or
when the lamp or the person speaks. On the fake, `fake.played_samples()` is what was played,
`await fake.end_speaker("limit")` ends the stream, and `set_private()` ends it as it does a microphone's.

## Check a skill folder

A skill is a folder the lamp runs without code: its rules in `skill.toml`
([the skill format, version 1](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/docs/skill-format.md)). Check one
before it goes to a lamp or the Store:

```sh
pip install './lampOS/sdk/python[check]'   # the format's schema check needs jsonschema
lamp skill check path/to/my-skill
```

It checks SKILL.md's front matter as the lamp reads it (`---` exactly on
the first line, `name:` and `description:` at a line's start, a value taken
as written, quotes and all), with the folder's own `name`; `skill.toml`'s
shape against the format's schema (a misspelt key is an error, as on the
lamp); that the folder holds no script (by suffix, executable bit or `#!`)
and no link where the lamp reads (it never follows one); its moves, held to
lamp-body's own bounds (name, `step_ms` 40 to 1000, 1.5 to 10 s, from rest
to rest, each joint's reach and speed); and its sounds (16-bit mono 24 kHz,
3 s at most). A file it can't read is that folder's error, and the next
folder is still checked. It warns
on `[permissions] look = true` without `camera = true`, which format 1
still reads as the full picture: ask `camera` for the picture; in format 1,
presence is the presence topics (`humans/faces/tracked`, `room/stood_up`). A
skill that says `format = 2` reads `look` as presence alone and `camera` as
the only picture, so a `look = true` step there needs `camera = true`; a
format other than 1 or 2 is refused. The rules between keys, such as permissions
covering every read, are the lamp's own load check: a folder that passes
here can still be refused there, with its reason.

## Push a skill to your own lamp

**On customer lamps from stable 11091 on** (11450 today), with a yes at the lamp. On 11048 and older every skill op is
refused, "skill push is not on this lamp"; try it on `lamp fake`.

With the `skills` grant, which the owner ticks at pairing, a computer can put
a skill of its own on its own lamp, with no Store
([control.md](../../docs/control.md), "Skills pushed from a computer"):

```sh
# from lampOS/sdk/python
lamp skill push ../examples/hello-skill   # checks it, packs it, sends it in parts
lamp skill list
lamp skill remove hello-skill
```

`../examples/hello-skill` is a small skill to try it with: one short hello,
asking only `speak`.

What a push needs:
- **The grants:** `skills`, and every grant the skill's `[permissions]` asks
  (`hello-skill` asks `speak`).
- **The size:** a pushed skill is 1 MiB at most, packed, sent in parts of
  36 KiB. A skill with a recording or other large files is too big; so is a
  source template whose files must be rendered first.
- **The lamp:** lamp-control started with `--manage-socket`, its link to the
  root helper that installs skills ([control.md](../../docs/control.md),
  piece 7). Without it the lamp answers `refused`, "skill push is not on this
  lamp". The product unit passes it from stable 11091 on; 11048 and older don't.
- **jsonschema** for `push`'s first check of `skill.toml`'s shape, with
  `pip install './lampOS/sdk/python[check]'`. Without it the push goes on, says the shape
  wasn't checked here, and leaves it to the lamp.

`push` first runs `lamp skill check`, and refuses on this computer what the
lamp would refuse:
- a check error;
- a grant this pairing doesn't hold;
- a `core` or add-on skill;
- `hear` or `sound` topics, which wait for format 2's phrase and class lists;
- a raw topic, or a key outside the protocol's grants.

The lamp checks it all again. A skill that sees the picture is held off until
the owner says yes in the app, and the answer says so. In code:
`await lamp.push_skill(folder)`, `await lamp.skills()`,
`await lamp.remove_skill(name)`. A pushed skill keeps running after this
computer goes; revoking the computer, or taking back `skills`, turns its
skills off.

## Publish your app

**Not as an outside developer yet:** sending an app to the Store needs an
Autonomous account, and there is no developer sign-up
([Can I ship today?](../../dev/ship.md)). `lamp app check`, `pack` and `run`
need no account.

**With an account:** `lamp login`, `lamp app check`, `lamp app pack`,
`lamp app submit`, `lamp app status`, `lamp app request-public`. The Store's
developer upload has been on in production since 20 Nov
([#7415](https://github.com/autonomous-ai/lampOS/issues/7415#issuecomment-7035102128)). An app
(format 2, [docs/apps.md](../../docs/apps.md)) goes to the Skills Store; a
skill (format 1) goes on through the lamp (`lamp skill push`). The kit's
`lm app check|pack|submit` and `lm login|logout` do the same, with the same
rules and messages and the same kept sign-in ([dev/cli.md](../../dev/cli.md#app--send-an-app-to-the-store)).

**Where it goes:** production, with nothing to set. The CLI signs in at
`https://apiv2.autonomous.ai/api/v1/customers` and uploads to
`https://campaign-api.autonomous.ai/api/v1/skills-store/developer`
(`PRODUCTION` in `lampos/store.py`).

An app's folder holds `app.json` (the manifest without `format`, `kind` and
`files`), `src/` (its Python), `assets/` (WAV clips) and `skills/` (its
companion skills). `name` defaults to the folder's; `skills` and `assets` to
what is there.
`help` (how the app is used, one to three plain sentences by language) is checked
with the Store's own rules: English required, 1 to 300 bytes a language, at most
3 lines, no quotes, markup or links.

### The commands

```sh
lamp login                          # your Autonomous account: an emailed code, never a password
lamp app check gym-coach            # as the Store's reader checks it, less the signature: "gym-coach: ok, an app (format 2)"
lamp app pack gym-coach             # writes gym-coach-1.0.0.tar, unsigned: the Store signs it at approval
lamp app submit gym-coach --icon icon.png --cover cover.png --title "Gym coach"
lamp app status                     # each app: id, name and version, review, listing, the reviewer's note
lamp app request-public 6b09147be088d3093a133674   # only for an approved app: asks staff to make it public
lamp app studio                     # the same, as a page on this computer
```

- **`lamp login`** asks your account's email, has the account email you a
  code, and asks the code (`--email you@example.com` and `--code` skip the
  questions). The token is kept in `~/.config/lampos/store.json` (under
  `$LAMPOS_HOME` when it is set), a 0600 file in a 0700 folder, one entry
  per account host, so a staging token never goes to production. Codes are
  rate-limited, so the token is kept rather than asked each time.
  `LAMP_STORE_TOKEN` (or `lamp login --token`) gives one instead.
  `lamp logout` forgets it. Sign in as yourself: a lamp's key is refused.
- **`lamp app check FOLDER|TAR`** checks a folder or a packed tar as the
  Store's reader does, less the signature, with no network. It prints each
  error and warning; exit 1 if any is refused.
- **`lamp app pack FOLDER [-o TAR]`** writes the unsigned tar,
  `NAME-VERSION.tar` by default, and prints its size and sha256.
- **`lamp app submit FOLDER|TAR`** runs the check first, packs a folder for
  you (a `.tar` goes as it is), and uploads it. Optional: `--icon` (PNG,
  exactly 1024x1024, 2 MB at most), `--cover` (PNG, exactly 1600x900, 2 MB at
  most), `--title` (plain text, up to 100 characters; the package's title
  if left out), `--description` (plain text, up to 1000 characters; the
  README if left out), and `--category` (optional: the Store sets the final
  category at review, so leave it out unless the Store asks for one). A
  package over 18 MiB, a refused check, wrong art or too long a listing is
  refused here, before anything is sent, so it costs none of the day's
  attempts. Sending the same bytes again answers the same app, not a
  duplicate. Only apps are taken here.
- **`lamp app status [ID]`** lists your apps, or one, a line each:
  `6b09147be088d3093a133674  gym-coach 1.0.0  pending  unlisted`, then the reviewer's note.
  An app's id is a 24-character hex string.
- **`lamp app request-public ID`** asks for an approved app to go public.

### Review, signing and going public

- **The package is unsigned until approval.** `pack` and `submit` never
  sign; a developer never signs. A reviewer approves the app and **the
  Store signs it at approval**. Until then a first version is `pending`
  and `unlisted`. A new version of an app that is already public comes in
  public (it keeps the app's listing) but still waits for review like any
  version. A new icon or cover waits for review too.
- **What `status` shows:** the review, `pending` (waiting for a reviewer),
  `approved` or `rejected` (the reviewer's note says why: fix it and submit
  again); the listing, `unlisted` or `public`; and `public asked` once going
  public was asked for.
- **Going public:** only an approved app can ask, with
  `lamp app request-public ID`. The ask tells staff and changes nothing by
  itself; asking again changes nothing. Staff decide, after a test on a lamp
  and the first builder's yes. The developer can only ask.
- **A new version:** raise `version` (`MAJOR.MINOR.PATCH`) in `app.json`:
  the Store refuses a version it already has with different bytes, and a
  lamp installs only a newer version than it has. Pack and submit again; it
  is reviewed and signed like the first.
- **`min_build`:** the lowest lamp build (the sequence before the `+` in
  `lamp.build`) the app runs on; a lamp below it refuses to install the app.
  An app that uses a newer manifest field (`help`, `npu`, `tools`) sets
  `min_build` to a build that reads it, or older lamps refuse the manifest
  ([docs/apps.md](../../docs/apps.md)). Coming: the Store will offer a lamp
  below the newest version's `min_build` the newest older version it can
  run, so the app does not disappear for older lamps.

### The Store's refusals

Each is a `StoreError` (a `LampError`), printed as `lamp: ...` with what to
do; its `code` is the Store's `error_code`:

| code | what to do |
|---|---|
| `authentication_error` | not signed in, or the sign-in ran out: `lamp login` again |
| `device_key_refused` | a lamp's key was used: `lamp login` with your own Autonomous account |
| `lampos_package_invalid` | the Store's check refused the package; its reason leads the message (`lamp app check` prints the same): fix what it names and submit again |
| `skill_version_exists` | that version is in the Store with other bytes: raise `version` in `app.json` |
| `skill_name_exists` | another account owns that name: choose another `name` in `app.json` |
| `skill_name_reserved` | the name is a lampOS built-in's: choose another `name` |
| `developer_app_only` | the upload takes apps (format 2) only: a skill is sent from a lamp (`lamp skill push`) |
| `listing_invalid` | the title or description is too long, or holds markup or a control character: fix it |
| `skill_media_invalid` | the icon or cover is not a PNG of the right size (1024x1024, 1600x900): fix it |
| `developer_upload_in_progress` | this account is already sending one: wait and try again |
| `app_not_found` | no app of yours has that id: `lamp app status` lists yours |
| `app_not_approved` | asked to go public before approval: wait for the review |
| `app_already_public` | public already: nothing to do |
| `developer_daily_limit`, `developer_attempt_limit`, `developer_public_limit` | the day's limits per account (10 accepted uploads, 30 attempts, 3 asks to go public) are used: try again tomorrow |
| `store`, `unreachable`, `developer_upload_disabled`, `developer_upload_unavailable` | the Store is busy, uploads are off or unavailable, or it is out of reach: try again later |
| `bad_request` | refused here before sending (art, title, description, size): fix what it names |

### Your first app, from pack to listed

```sh
lamp app check gym-coach            # fix every error it prints
lamp app pack gym-coach             # gym-coach-1.0.0.tar
lamp login                          # you@example.com, then the emailed code
lamp app submit gym-coach-1.0.0.tar --icon icon.png --cover cover.png
lamp app status                     # pending, unlisted: a reviewer reads it next
# once approved (status says approved), and the Store has signed it:
lamp app request-public 6b09147be088d3093a133674   # staff test it on a lamp; once they say yes, status says public
```

A rejection's note says what to change: fix it, raise `version` if the
package changes, and submit again.

### Other Stores, the studio, and code

- **The studio** serves one page on 127.0.0.1, under a random path: drop the
  tar and art in, fill in the listing, read the check, sign in, submit and
  follow the review. It calls the Store through `lamp`, so the token never
  reaches the browser, and it answers no other site's page.
- **Another Store:** `--staging` for the staging Store and account, or
  `--store URL` and `--account URL` (`LAMP_STORE_URL`, `LAMP_ACCOUNT_URL`).
  Each must be `https://` (`http://` only for localhost, 127.0.0.1 or
  [::1]), or `lamp` stops with a `bad_url` error before anything is sent. A
  redirect is never followed, so the token goes nowhere else: a 3xx is a
  `StoreError` with code `store`. Every host, path and error code is in
  `lampos/store.py`'s constants.

In code: `lampos.app.check(path)`, `lampos.app.pack(folder)`, and
`lampos.store.Store`: `send_code(email)`, `sign_in(email, code)`,
`submit(tar_bytes, icon=, cover=, title=, description=, category=)`,
`apps()`, `app(id)`, `request_public(id)`; `Store.signed_in()` uses the kept
token. A refusal is a `StoreError` (a `LampError`) with the Store's
`error_code` as `code`.

### Push it to your own lamp

The same folder, or its packed tar, can go on your own paired lamp with no
Store and no yes at the lamp: the pairing, with its `skills` grant, is the
owner's yes. A pushed app is **unsigned**: a tar must not carry
`lamp-skill.sig`.

```sh
lamp app run gym-coach              # no lamp: runs it here against the fake lamp (below)
lamp app push gym-coach             # checks it, packs it, sends it in parts: "gym-coach 1.0.0 pushed, running"
lamp app push gym-coach-1.0.0.tar   # or the packed tar, as it is
lamp app list
lamp app remove gym-coach
```

`push` runs `lamp app check` first, and refuses on this computer, before a
byte is sent: a check error, a signed tar, a package over 4 MiB (a pushed
app's bound, below the Store's 18 MiB), a pairing without `skills`, and a
manifest grant this pairing doesn't hold (`remember` never is; `net` and
`logs` are booleans, not grants). A re-push of the name replaces your app of
it, any version. The lamp checks it all again; without `LAMP_STORE_APPS` it
answers `refused`, "apps are off on this lamp", and without its apps helper,
"app push is not on this lamp". In code: `await lamp.push_app(path)`,
`await lamp.apps()`, `await lamp.remove_app(name)`. Try it on `lamp fake`.

## The ROS-style bus: `lampos.ros`

The lamp's topics and services, as the kit's `lamp` library gives them, with this SDK's pairing: no address to type. It needs the `bus` grant (the owner ticks it for this computer in the app) and a lamp with the layer on (`LAMP_CONTROL_ROS=on`, off by default on a real lamp, on in the virtual lamp, whose `pair` gives `bus`; else `ros` is refused `off`); what you may read or call is what your pairing's other grants allow (see [docs/ros-door.md](../../docs/ros-door.md)). A kit program ports by changing `import lamp` to `import lampos.ros as lamp`.

```python
import lampos.ros as lamp

lamp.connect()                                   # the only pairing; or connect("lamp-ab12"), connect(host="192.168.1.20"), or LAMP=...
print(lamp.topics(), lamp.services())            # [{"topic", "type"}...], ["voice/say", ...]
for presence in lamp.listen("room/presence", seconds=30):
    print(presence)                              # {"someone": True, "nobody_s": 0, "by": "face"}
print(lamp.latest("light/state"))                # the kept value of a topic that keeps one, else None
lamp.call("voice/say", {"text": "Hello"})        # {"outcome": "spoken"}
glow = lamp.light("warm", 3, seconds=5)          # the ring, given back by glow.release()
lamp.publish("app/mine/count", {"n": 1}, latest=True)   # your own topics are app/<id>/... or demo/...
lamp.flush()
lamp.close()
```

The calls (each module function acts on the first connection `connect()` made; `connect()` also returns a `Lamp` with the same methods):

- `connect(lamp=None, port=None, *, host=None, keyring=None, timeout=5.0)`: as a paired computer; `connect_app()`: as an installed app (the manifest's grants, no pairing). `run(main)` runs a program's `main()` and exits quietly on Ctrl-C; `close()` ends the connection.
- `topics()`, `services()`: what this pairing may use now.
- `listen(topic, *, seconds=None, timeout=None, queue_size=100)`: an iterator of the topic's messages, oldest first, a `with` block closes it. A topic that keeps its value gives it first; an event topic only what comes after. `subscribe(topic, fn, *, queue_size=100, timeout=None)`: `fn(message)` on a thread of its own; `latest(topic, *, timeout=1.0)`: the kept value, or `None`.
- `publish(topic, msg, *, latest=False)`: queued, in order, only under `app/<id>/` or `demo/`; `flush(*, timeout=10.0)` waits until it has gone out. A message is at most 16384 bytes as JSON: a larger one is a `ValueError` before it is sent. The protocol never confirms a message: one the lamp refuses comes back as a status on the `lamp` logger (`lamp pub` fails on any, with the lamp's words).
- `call(service, request=None, *, timeout=30.0)`: the answer. `say(text, *, retries=1, timeout)`, `think_fast(prompt, system=None, *, persona=True, timeout=30.0)`, `think_slow(task, on_step=None, timeout=600.0, on_state=None, *, wait=True)` (`SlowTask` with `wait=False`).
- `light(colour, level, seconds=None, *, source=None, priority="skill", wait=True)`: the ring, held as a `Glow` (`release()`); `COLOURS` lists the colours. `move(frames, step_ms=600, name=None, *, wait=True, timeout=30.0, priority=None, source=None)` plays frames of five joints; `gesture(name, *, wait=True, timeout=30.0, priority=None, source=None)`; `GESTURES`, `MOVE_JOINTS`, `move_counts(frames)`.
- Errors, all `LampError`: `NotConnected`, `Timeout`, `UnknownTopic`, `UnknownService`, `ServiceError`.
- `deploy`, `apps`, `logs`, `start_app`, `stop_app`, `remove_app` are the kit's; our door has no `apps/*` services, so they fail (`no such service`): install an app with `lamp app push` instead.

On the command line: `lamp ls [--topics|--services]`, `lamp echo TOPIC`, `lamp hz TOPIC [--seconds N]`, `lamp pub TOPIC JSON` (your own `app/` or `demo/` topic), `lamp call SERVICE [JSON]`, `lamp fast PROMPT`, `lamp slow TASK`, `lamp move`. With no lamp: `lamp fake --ros` (a fake lamp with the layer on, paired at once), or in tests `FakeLamp(ros=True, grants=[...])` from `lampos.testing` and the kit's own fakes in `lampos.ros.testing`. An example of an app: `examples/ros-hello`; of timing: `examples/ros_latency.py`.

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
| `volume.changed` | `level`: 0–100 of what the lamp allows. `muted`: true at 0 | `{"ev":"volume.changed","level":30,"muted":false}` | the volume changes, whoever changed it: the person by voice or in the app, or a computer | `volume` (or `speak`) |
| `lamp.said` | `text`: what the lamp said, as written. `by`: `lamp` or `computer`. `source`: `reply`, `exact` or `cached`. `cut`: true when it was cut short | `{"ev":"lamp.said","text":"Going to sleep now.","by":"lamp","source":"cached"}` | the lamp says a line out loud (its fixed phrases, a computer's own say back to it alone, a reply only when said to the owner); never what a person says | `speech` |
| `task.progress` | `task`: the number `agent_task` answered. `n`: the step's number. `kind`: `call`, `reply` or `error`. `tool`, `args`, `result`: the agent's own words, cut short (untrusted text). `ok`, when the agent said | `{"ev":"task.progress","task":1,"n":1,"kind":"reply","result":"done in the fake"}` | a task this computer started takes a step; sent to it alone | `agent` |
| `task.done` | `task`. `state`: `finished`, `needs_input`, `stopped` or `failed`. `result`: the last reply step's result, the agent's last words cut short (untrusted text), left out when no reply step was seen | `{"ev":"task.done","task":1,"state":"finished","result":"done in the fake"}` | a task this computer started has settled, once per task; sent to it alone | `agent` |
| `time` | your schedule | | accepted in a subscription, not produced yet | none |
| `hand` | `seen`. When seen: `x`, `y` (the palm's centre, 0–1 from the picture's left and top), `size` (the palm's width, 0–1 of the picture's), `open`, `confidence`. All to 2 places, never the tracker's clock | `{"ev":"hand","seen":true,"x":0.42,"y":0.55,"size":0.12,"open":true,"confidence":0.91}` and `{"ev":"hand","seen":false}` | a hand is first seen, moves or grows by 0.05, opens or closes, at most 4 a second (the newest kept). `seen: false` once, 1 s after the last. Under 0.5 confidence is no hand | `look` |
| `body.state` | `joints`: each of `pitch`, `roll`, `yaw`, `shoulder`, `elbow` the body read, with `deg` (degrees from its home, as `get('body')` counts them, to a tenth; `null` until the body has said its limits), `counts` (0–4095), `goal_deg`, `load` (0–1), `moving` (5°/s or more) and `temp_c` (from the body's once-a-second report). `lamp`: `light`, `talking`, `private` | `{"ev":"body.state","joints":{"yaw":{"deg":-25.8,"counts":1722,"goal_deg":-22.9,"load":0.1,"moving":true,"temp_c":41}},"lamp":{"light":{"on":true,"colour":"warm","level":3},"talking":false,"private":false}}` | each `body/joint_states` the body sends, at most 25 a second: 12.5 today | `body` |
| `air.changed` | the air sensor's reading: `pm1_0`, `pm2_5`, `pm4_0`, `pm10` (µg/m³), `co2_ppm`, `humidity` (%), `temperature` (°C, at the sensor inside the base, so warmer than the room), each to a tenth (carbon dioxide whole) and left out while the sensor doesn't know it; `feel`: `fresh`, `fine`, `stuffy`, `very_stuffy` or `unknown`, from the carbon dioxide | `{"ev":"air.changed","pm2_5":7.4,"co2_ppm":912,"humidity":44.2,"temperature":28.3,"feel":"fine"}` | the first reading, then a value moves by its step (particles 5, carbon dioxide 50 ppm, humidity 3, temperature 0.5 °C), comes or goes, or `feel` changes; at most once every 5 s, the newest kept | `air` |

And two that come by themselves, with no subscription:

| event | fields | example | fires when |
|---|---|---|---|
| `lease` | `lease`, `state` (`held`, `suspended`, `lost`), `why` (`conversation`, `hand`, `stop_heard`, `private`, `paused`, `asleep`, `expired`, `taken_by_owner_app`, `revoked`, `released`, `slumped`) | `{"ev":"lease","lease":"l_3","state":"suspended","why":"conversation"}` | one of your leases changes: talking suspends it and resting holds it again; a hand on the body, a stop, a pause, privacy or sleep loses it. Hear a lease end with `lamp.on('lease', handler)` and `state` `lost` (and its `why`); there is no event named `lease.ended`, and `lease` comes without subscribing |
| `done` | `re` (your request's id), `how` (`finished`, `cut_short`, `dropped`), `why` | `{"ev":"done","re":14,"how":"finished"}` | an action that ends later has ended. Today that's `say`, `sound`, `start_turn`, a `look`, and a mute `set_listening(False)` the lamp lifted (`cut_short`, "a hand on the head") |

### States, with `get`

| state | fields | example | grant |
|---|---|---|---|
| `presence` | `count`, `near` (0–1), `facing`. Counts and how near, never who | `{"count":1,"near":0.31,"facing":true}` | `look` |
| `light` | the person's own light: `on`, `colour`, `level`. Also `shows`: what the ring draws now, `{on, colour, level}`. `null` until the lamp has said either | `{"on":true,"colour":"warm","level":3,"shows":{"on":true,"colour":"green","level":2}}` | none |
| `mood` | `energy`, `warmth`, `awake`, `asleep`, the lamp's inner state. `null` until known | `{"energy":0.6,"warmth":0.7,"awake":true,"asleep":false}` | none |
| `air` | the newest reading, as `air.changed` gives it, and `known: true`; `{"known": false}` with no sensor, its part not running, or no reading in 15 s | `{"pm2_5":7.4,"co2_ppm":912,"feel":"fine","known":true}` | `air` |
| `device` | the lamp's own computer: `cpu_load` (the last minute's, 1 is every processor busy), `memory_used` and `disk_free` (0–1), `uptime_s`, `temperature_c` (by sensor, °C), and `known: true`; `{"known": false}` with no reading in 15 s | `{"cpu_load":0.42,"memory_used":0.55,"disk_free":0.71,"uptime_s":3600,"temperature_c":{"cpu_thermal":61.5},"known":true}` | `device` |
| `lamp` | `talking`, `paused`, `private`, `asleep`, `muted_after_fault` | `{"talking":false,"paused":false,"private":false,"asleep":false,"muted_after_fault":false}` | none |
| `volume` | `level` (0–100 of what the lamp allows), `muted`. `null` until lamp-actions has said it | `{"level":50,"muted":false}` | `volume` (or `speak`) |
| `body` | `known`; `joints` (`yaw`, `pitch`, `roll`, `shoulder`, `elbow`), each with `counts`, `deg` from its home, `min_deg`, `max_deg`, `min_counts`, `max_counts`, `home_counts`, `folded_counts`, `stand_counts`; `stands`, `speed_deg_s`, `acceleration_deg_s2`, `load_limit`, `heat_stop_c`, `counts_per_turn` | `{"known":true,"joints":{"yaw":{"counts":2015.0,"deg":0.0,"min_deg":-3.5,"max_deg":3.5,...},...},"stands":true,"speed_deg_s":4.4,...}` | body |

### The lamp's model

`lampos.model()` is the lamp's kinematic model, the package's copy of
[lamp.model.json](../../docs/lamp.model.json), written from the rigged CAD
(`robots/lamp/hardware/cad/glb/lamp.glb`) by the JS SDK's `tools/lamp-model.js`.
It needs no lamp. It gives:

- `chain`: the joints from the base out, under the `joints` op's names.
- Each joint's `bone` in lamp.glb, `parent`, `origin_m`, `rest_quat`, `axis`,
  `reach_deg` around the lamp's home, and its servo's number and bus name.
- `measured`: what is still the CAD's. The origins are, and each joint's
  `zero_deg` and `sign`, the joint's `deg` in `body.state` (from its home) at the CAD's rest
  pose, are too, until measured on a lamp. Shoulder and elbow have one measure so far: sign -1
  and lamp-75c9's stand angle as zero (from its numbers and the render; a photo of lamp-75c9 standing at rest agrees with the zero, the sign is still from the render);
  a lamp's own stand angle differs by a few degrees.

`lampos.hardware()` is the lamp's parts as data ([lamp.hardware.json](../../docs/lamp.hardware.json), [hardware.md](../../docs/hardware.md)): the board, servos, camera, microphones, speaker, light, touch, buttons, air sensor and power, each with where its facts come from.

With `body.state` it draws the lamp as it stands: turn each bone of lamp.glb
about its `axis` by `sign * (deg - zero_deg)` after its `rest_quat`.

### Never readable

Through this door, by any grant: transcripts or the words around a phrase,
face prints, and anyone's name. The camera's pictures come only with the
`camera` grant, on the lamp's own network and never while it is private
(`examples/camera.py`); the room's sound comes only
with the `microphone` grant, on the same terms (`microphone_stream`). With `look` alone, a hand's or a face's place in the picture is a
share of it, never the picture.

## Reference

Every public call and `lamp` command, with what the lamp takes. The ranges are
what lamp-control and the ring refuse past, read from
[control.md](https://github.com/autonomous-ai/lampOS/blob/lamp-voice/lampOS/docs/control.md) and their code. The SDK checks names
against the schema before sending, and the lamp checks the rest. A test keeps
every public method named here.

**Today a lamp (stable 11450) refuses** `look` at `face` (the next build turns once toward the face in view) or `name` (the lamp has no sound direction) ("not in
this release") and `play`, with `refused`, "not routed yet: waits for …"; on
11048 and older also every skill op with `refused`,
"skill push is not on this lamp", `joints` but for `yaw` and `pitch`, and a gesture, move or feeling's move asked
while another plays with `busy` and `retry_ms`; and `say` and `sound` in its quiet
hours when it sets them (off by default; a lamp sets its own window, said in
`lamp.limits["quiet_hours"]`), or while its time isn't known, with `quiet_hours`.
`lampos.testing.LAMP_CONTROL_REFUSES` is what `lamp fake` refuses, as a
stable lamp does: `play` (`FakeLamp(refuses=LAMP_CONTROL_REFUSES)`). Every
fake refuses `joints` naming `roll`, `shoulder` or `elbow` with
`lampos.testing.JOINTS_WAIT`, lamp-control's words.

### Connecting

| call | parameters | returns |
|---|---|---|
| `await Lamp.pair(code, host, *, pin, port=7731, name=None, keyring=None)` | `code`: the owner's 8-digit pairing code. `host`: the lamp's address. `pin`: the certificate's SHA-256 the app shows, 64 hex. `port`: 7731. `name`: this computer's name in the app, 1–64 characters, default the host name. `keyring`: where the key and pairings are kept, default `Keyring()` (`LAMPOS_HOME`, else `~/.config/lampos`) | a `Pairing` (`lamp`, `client`, `grants`, …) |
| `await Lamp.keep_connected(setup, lamp=None, *, host=None, keyring=None, pauses=(1, 2, 5, 10))` | `setup(lamp)`: called (and awaited) on each new connection. `pauses`: seconds before connecting again, longer while the lamp can't be reached | never returns; raises `NotPaired`, `WrongLamp`, a hello's or subscription's refusal, or what `setup` raised. "When the lamp restarts" |
| `await Lamp.connect(lamp=None, *, host=None, keyring=None)` | `lamp`: a paired lamp's id, or the only one paired. `host`: an address to use instead of the kept one | a `Lamp`, after hello. Also `async with await Lamp.connect() as lamp:` |
| `await Lamp.connect_app(*, path=None)` | `path`: the app's socket, default `LAMP_APP_SOCKET` (DRAFT, #7415) | a `Lamp` as the installed app, with the manifest's grants; `no_app_socket` with no path and no variable. See "An app installed from the Store". |
| `await lamp.listen_for(phrases, handler=None)` | an app's phrases, replaced whole (`[]` clears): at most 16, each 8 letters at least, the `hear` grant (DRAFT, #7415: app socket only). `handler(event)`: each `phrase.heard` | `{"phrases": N}`; `bad_request` for a short or too many; `no_grant` (`hear`). The phrase only, never what was said |
| `await lamp.took(turn)` | the `turn` of an `app.trigger`: the voice keeps quiet. A `say`, gesture or light within 3 s counts as well | `{}`. With neither, the voice answers itself |
| `lamp.on("app.call", handler)`, `await lamp.answer(call, result=None, *, error=None)`, `lamp.tools` | the model's call of one of the app's tools (#8406; `LAMP_APP_TOOLS` on): the event `app.call` `{call, name, args}`, answered with `call` and exactly one of `result` (a JSON object, at most 2,048 bytes) or `error` (one line of the app's own words, at most 200 characters, never one of the lamp's: `timeout`, `too_long`, `busy`, `private`, `stopped`, `unknown tool`, `not running`), within 4.5 s; `app.call.stopped` `{call, why}` when the lamp stopped waiting. `lamp.tools` is hello's `tools`: True only when the lamp sends calls | `True` when the lamp took the answer, `False` when the call was not in flight (late, stopped, answered already); `off` with app tools off; `bad_request` for another shape or a lamp's word; `rate` past ten answers a second |
| `await lamp.settings()` | nothing | the owner's value for every key of the manifest's settings, by key. A change is the event `app.settings` (`changed`, `settings`); a bad value never reaches the app |
| `await lamp.panel(title, lines=None)` | `title`: 1 to 40 characters; `lines`: at most 6 of 80, text, no control characters | the panel's revision (a number that counts up); `rate` with `retry_ms` over one a minute |
| `await lamp.remember(text)` | one fact for the lamp's known person, the `remember` grant (app socket only). The lamp tidies it (links, markup and double quotes left out) and refuses, never cuts, over 280 characters | `True` once memory kept it; `off`, `no_grant`, `bad_request`, `private`, `unavailable`, `rate` with `retry_ms` (three a minute), `refused` (memory did not keep it) |
| `await lamp.context(line, *, for_ms=60000)`, `await lamp.clear_context()` | a live line told to the voice, never kept: at most 120 characters, `for_ms` 1 to 600000, renewed by the app; `""` or `clear_context()` clears it. The `remember` grant; needs a lamp build with `apps.context` | `None`; the same refusals as `remember`, `rate` one set line a second; a clear is never rated nor refused while private |
| `lamp.info`, `lamp.grants`, `lamp.limits` | | the lamp's id and name, this computer's grants, the lamp's limits: each rate as `{most, within_ms}` windows (`joints`, `motion`, `light`, `say`, `express`, …), `hold_max_ms` (a light's longest `for_ms`, 30000), `lease_max_ms` (the longest one lease take or renewal asks for, 600000), `say_max_bytes` (the longest say's text in UTF-8 bytes, 900) and `quiet_hours` (`{from, to}`, or `off`, the default). There is no ceiling on renewing a lease, and a say is counted in bytes (older lamps also sent `take_max_ms` and `say_max_chars`). By default the rates are off: `rates: "off"`, and only the `refused` and `phrases` windows (a lamp run with `--rates default` gives every class). The fake lamp sends the same as a lamp with its rates off |
| `await lamp.close()` | | lets go of every lease, then closes |
| `await lamp.wait_closed()` | | returns when the connection ends, and raises a subscription's refusal nobody awaited |
| `await find(seconds=3.0)` (`lampos.discovery`) | `seconds`: how long to listen for mDNS | the lamps on this network (`id`, `name`, `host`, `port`, `fp`). Needs `pip install './lampOS/sdk/python[find]'`. Finds none today: no lamp announces itself (stable 11450) |

### Events and state

| call | parameters | grant |
|---|---|---|
| `lamp.on(event, handler, *, phrases=None)` | `event`: one of the schema's events (below), or `lease` or `done`. `handler(event)`: a function or coroutine; one that raises is logged with its traceback on the `lampos` logger (stderr by default; a program that configures `logging` can route or silence it) and the connection goes on. `phrases`: with `phrase.heard` only, up to 16 for the computer, each of 64 characters at most and 8 letters at least. Changing the phrases is 6 a minute | the event's. Returns a `Subscription`: `await` it to get the lamp's refusal |
| `lamp.off(event, handler)` | as `on` | unsubscribes once the event's last handler is gone |
| `await lamp.subscribe(events, phrases=None)`, `await lamp.unsubscribe(events)` | a list of events | each event's |
| `await lamp.get(*states)` | `presence` (needs `look`), `light`, `mood`, `lamp`, `air` (needs `air`), `device` (needs `device`), `body` (needs `body`) | the states asked, by those names |
| `await lamp.air()` | | the `air` grant: the air sensor's newest reading (`pm1_0`, `pm2_5`, `pm4_0`, `pm10`, `co2_ppm`, `humidity`, `temperature`, `feel`) and `known`; only `{"known": False}` with no reading. Changes come as `air.changed` |
| `await lamp.device()` | | the `device` grant: the lamp's own computer (`cpu_load`, `memory_used`, `disk_free`, `uptime_s`, `temperature_c`) and `known` |
| `await lamp.body_info()` | none; what the body may do and where it is: each joint (`yaw`, `pitch`, `roll`, `shoulder`, `elbow`) with `deg` from its home, `min_deg`, `max_deg`, its counts and poses; the speed, load and heat limits | `body` | no | `known: false` until the body has said its limits |

Every event and state, with its fields, an example and when it fires, is
"Everything you can read" above.

### Leases

| call | parameters | |
|---|---|---|
| `lamp.lease(*parts, for_ms=30_000, why=None)` | `parts`: `body` (grant `body`), `light` (`light`), `voice` (`speak`). `for_ms`: 1–600,000; renewed in time, a lease has no ceiling. `why`: up to 200 characters, shown to the owner | a `Lease`. `async with lamp.lease("body") as lease:` takes it, renews it at half its time, and lets go at the end |
| `await lease.take()`, `await lease.release()` | | `lease.id`, `lease.state` (`held`, `suspended`, `lost`, `released`), `lease.held`, `lease.lost_why` |

### Actions

Each returns the lamp's answer when the action is taken. `wait=True` returns
its `done` instead (`gesture`, `move` and `play` too, where hello's `limits` say
`motion_done`; on an older lamp they return the answer).

| call | parameters | grant | lease |
|---|---|---|---|
| `await lamp.express(feeling, strength=None, *, wait=False)` | `feeling`: `glad`, `lively` or `low`. `strength`: 0–1, default 0.5. `wait`: returns its move's `done` where the lamp says `motion_done` (the answer at once when there is no move). Under 0.5 a smaller move; under 0.0625 no move, only the light | `body` and `light` | no |
| `await lamp.gesture(name, *, wait=False)` | `name`: `nod`, `headshake`, `greeting`, `laugh`, `shy`, `stretching`, `acknowledge`, `curious`, `happy`, `caring`, `surprised`, `confused`, `sleepy`, `excited`, `dance_chill`, `dance_groove`, `dance_hype`, `dance_waltz`, `dance_jazz`, the clips offered to programs; the lamp takes `idle` and `scanning` too, and any other lowercase name the body answers (rule 8: keep `scanning` for when a person asks) | `body` | no |
| `await lamp.look(at=None, *, yaw=None, pitch=None, wait=False)` | `at`: `face` (needs `look` too), `hand` (needs `look` too: the body follows the hand in view until another look, a `stop` or the lease ends; answered `{"to":"body","follow":"hand"}`, no `done`; needs the body's lease socket on the lamp), `name` or `ahead`. Or `yaw` and `pitch` in degrees, right and up positive, any finite number: the body clamps them to its reach. On stable 11450, `face` and `name` are refused, "not in this release" (`name` stays so: the lamp has no sound direction; `face` on the next build is one turn toward the face in view, its `done` `finished` with where the head got to, or `dropped`, "no face in view"). On 10824 a look on a resting lamp could end `cut_short`, "not there in time: something holds the head", with no hand on it; from 11048 it ends `finished` or `clamped` with where the head stopped. With `wait=True`, the body's `done` instead of the door's answer: `finished` with `yaw`, `pitch` and `clamped`, or `dropped` with why (`the body is not held` when a conversation took the body first). A wait on `look("hand")` is a `bad_request`: a hand-follow has no `done`. | `body` | `body` |
| `lamp.follow_hand(*, for_ms=10_000, why=None)` | `async with lamp.follow_hand() as following:`, or `await lamp.follow_hand().start()` then `await following.stop()`: a `look` at `hand` under a body lease of its own (`for_ms`, renewed), until the block ends, `stop()`, another look, or the lamp takes the body back. `await following.wait()` says how: `finished`/`stopped`, or `cut_short` with the why. `lamp.stop()` lets go of its lease too. After another look the lease stays held (that look runs under it), and the lamp's own life stands back until `stop()` or the block ends; a new `follow_hand()` lets go of it first. A lamp that takes the look without following (before #4183) is `refused`, and the lease let go. Where the hand is comes as `hand` events | `body`, `look` | its own |
| `await lamp.move(frames, step_ms, *, wait=False, queue=False)` | `frames`: 2 frames at least (at most what 10 s allows: 251 at 40 ms) of 5 joints (pitch, roll, yaw, shoulder, elbow) in counts from home, the first and last all 0. `step_ms`: 40–1,000, and 1.5 to 10 s in all. Each joint within the body's reach and speed, else `bad_request` in the body's words; `queue=True` waits for your own move playing and starts on the step it ends, no stop between (the lamp's `LAMP_BODY_MOVE_QUEUE`, off as shipped; otherwise a move as before): send it while the first still plays, without `wait` on the first, and each gets its own `done` | `body` | `body` |
| `await lamp.move_poses(poses, *, hold_ms=400, wait=False)` | A `move` through `poses`, each a dict of the joints it turns in degrees from the standing pose (`pitch` and `shoulder`/`elbow` up, `yaw` right, `roll`; one left out stays put), eased there and back at 80% of the body's speeds, each pose held `hold_ms`; at least 1.5 s, at most 10 s. `LampError` (`bad_request`) before sending for an unknown joint, one farther than a move takes it (pitch and roll 114.3°, yaw 114.3°, shoulder and elbow 87.9° at most before sending (what any lamp may take; the lamp's own reach is the body's and the door refuses past it with the reach in its words: pitch and roll 17.6°, yaw 22.0° (13.2° on 11091), shoulder and elbow 30.8° on a lamp as shipped, 90% of the hardware's range on a dev lamp, and the anti-tip rule still holds)) or poses longer than 10 s. `lampos.poses_to_frames(poses, step_ms=50, hold_ms=400)` gives the frames alone | `body` | `body` |
| `await lamp.play(name, *, skill=None, wait=False)` | `name`: a move recorded in one of your pushed skills (`moves/NAME.json`; `push_skill`'s answer has `moves`: `kept` and `left_out`); `skill` when two have it. Sent as a `move` of the same frames. From the next build; on the customer build refused, "not routed yet: waits for client packages" | `body` | `body` |
| `await lamp.joints(lease, within_ms, *, wait=False, **targets)` | `lease`: your held `body` lease. `within_ms`: 0 or more (the body's caps pace each step). `targets`: `pitch`, `roll`, `yaw`, `shoulder`, `elbow` in degrees, −180 to 180, at least one. The head's `yaw` and `pitch` go as a look; `roll`, `shoulder` and `elbow` as the body's pose, taken only while the lamp stands (else `done` `dropped`, with why). Naming both: one `done`, `finished` only when both are. On stable 11450 all five go; stable 11048 and older take only `yaw` and `pitch` and refuse the others, "not routed yet: …". With the body silent for 15 s, name both yaw and pitch. With `wait=True`, the body's `done`, as `look`'s. | `body` | `body` (named) |
| `await lamp.light(colour, level=3, for_ms=5000, pattern=None)` | `colour`: `yellow`, `red`, `green`, `blue`, `cyan`, `purple`, `orange`, `pink`, `white`, `warm`. `level`: 1–5. `for_ms`: 1–30,000. `pattern`: none (steady), `breathe` (level 2 or up), `candle` (3 or up) or `pulse` (2 or up). Under its level a pattern is `refused`. The ring plays one `pulse` a minute for a computer: a second within the minute shows its colour and level steady, without its pulse. A light never blinks. To hold one longer than 30 s use `lamp.hold_light` (next row); with a loop of your own, send it again before `for_ms` runs out (about every 25 s, `examples/pomodoro.py`) and wake that loop at once on a stop or a skip, or the program answers late; `stop` ends it | `light` | no |
| `await lamp.hold_light(colour, level, pattern=None, on_error=None)` | The same light, kept on past one ask's 30 s: asked now and again at half the lamp's hold limit until the handle's `stop()`. A refused renewal ends it and goes to `on_error` (else a warning) | `light` | no |
| `await lamp.ring(pixels, *, for_ms=5000, brightness=None, fade_ms=None)` | `pixels`: one colour alone fills the ring: `"#rrggbb"` or `(r, g, b)` as `light_rgb` does, or a `light` name such as `"red"` (level 3); or one colour per pixel, from pixel 0 around the ring, each `"#rrggbb"` or `(r, g, b)` 0–255, exactly `lamp.ring_pixels` of them (hello's `limits.ring.pixels`, 32 on today's ring). `brightness`: 0–100, 100 by default, under the ring's own ceiling (lower at night). `for_ms`: up to 30,000. `fade_ms`: 1,000–60,000 | `light` | no | as `light` |
| `await lamp.light_rgb(rgb, *, for_ms, brightness=None, fade_ms=None)` | one colour of your own for the whole ring, `"#rrggbb"` or `(r, g, b)` | `light` | no | as `light` |
| `await lamp.light_off(*, for_ms=30_000)` | put the light out for `for_ms`: a ring of black pixels (there is no level 0 for `light`), so the lamp's own light is back when it lapses or at `stop()`; to keep it out longer (a bedtime wants minutes) ask again before it lapses, about every 25 s as the `light` row says (`examples/pomodoro` does the same for a colour), and wake that loop at once on a stop or a wake-up word, or the lamp answers late. A turn's face, the privacy and mute marks, the camera mark and the person's own light stay on top. A lamp with no pixel ring: `bad_request` | `light` | no | as `ring` |
| `lamp.ring_pixels` | how many pixels the ring has, from hello; `None` from a lamp before pixel lights | | | |
| `lamp.language` | the owner's language from hello, one of `"en"`, `"vi"`, `"ja"`, `"zh"`, `"ko"`, `"fr"`, `"da"`, so a program's own lines can follow it; `"en"` from a lamp that says none (one from before this) | | | |
| `lamp.build` | the lamp's build from hello, the text the owner's app shows (`"143+ab12cd34ef56"`: its update sequence, a plus sign and the first twelve of its commit), to quote in a bug report; `None` from a lamp that says none (one from before this, or one without its update state); `lamp hello` prints it | | | |
| `await lamp.say(text, *, rephrase=False, wait=False)` | `wait`: returns its `done` once said (`finished`), or `dropped`/`cut_short` with why. `text`: words, at most 900 UTF-8 bytes (about 900 Latin letters, 300 in a three-byte script), the voice's own cap, checked here before sending as the lamp checks it, never stricter; spoken **exactly as written** through the lamp's speech service (no model, no tools) once the person isn't talking. `rephrase=True`: the lamp's model says it in its own words instead, as before. Since #4958 `say` is exact by default; before it, every say was the model's version, which `rephrase=True` keeps `lamp.speak(...)` is the same call under the grant's name. | `speak` | no | 6 a minute, 60 an hour with the rates on; refused in quiet hours where the lamp sets them |
| `await lamp.camera_snapshot()` | none; returns the camera's newest picture, JPEG bytes about 320 across. Refused while the lamp is private, or with the camera closed. On the fake, `fake.picture = jpeg_bytes` sets the picture it carries; the default is the smallest whole JPEG, which no image library opens. | `camera` | no |
| `await lamp.camera_stream(on=True, fps=None, size=None)` | `fps`: 1 to 30 a second at most (2); `size`: `640x480` (the default) or `1280x720`. Where the eyes serve every frame (the answer's `fast: true`; not on customer lamps, stable 11450: merged, off by default), each `camera.frame` comes as the camera made it, with the JPEG as `data` (bytes); otherwise the eyes' newest frame, about 1 to 2 a second, with `jpeg` in base64. `fps_now` is the rate lately; each new frame once, until `camera_stream(False)`, `stop` or a `camera.ended` event. Ends with `camera.ended` when the lamp turns private, or after 10 s with the camera closed | `camera` | no |
| `await lamp.pose(jpeg)` | `jpeg`: the JPEG's bytes. Returns one person's pose in a JPEG of this computer's own (a frame it has), from the lamp's NPU: `{pose, width, height, model, ms}`, `pose` being `{score, keypoints}` (the 17 COCO keypoints in COCO order, each `{x, y, score}` in the picture's own pixels) or `None` with no person, `ms` `{decode, npu, post, total}`. At most 150 KiB of JPEG (204,800 characters of base64 on the wire), checked before sending: a 640x480 frame at high quality fits. Off unless the lamp's `LAMP_NPU` is on (`off`); `preparing` with `retry_ms` while the lamp fetches its model on first use; `unavailable` with no model or no NPU; `rate` (15 a second, 5 warm, 1 hot) and `busy` with `retry_ms`; refused while private and beyond the lamp's own network. In development: unit tests only, not yet on a lamp (2026-11-19). On the fake, `fake.pose`, `fake.pose_size` and `fake.pose_model` set the answer (`None` for nobody); `refuse_next("pose", "preparing", why, 2000)` stands for the lamp's NPU states. | `camera` | no |
| `await lamp.microphone_stream(on=True)` | none but `on`. The room's sound as `microphone.audio` events, one each 20 ms block as the lamp's ears hear it: mono, 16 kHz, signed 16-bit little-endian samples as `data` (bytes, 640 a block), with `sequence`, `lost` (blocks lost since the last one sent: on the way, or because this computer read too slowly), `sample_rate`, `channels`, `format` (`s16le`) and `bytes`. The answer says the same shape and `source` (`mic1`). On again replaces it; until `microphone_stream(False)`, `stop` or a `microphone.ended` event: at once when the lamp turns private, at once when more than one person is in view ("someone else is here": the lamp can't tell its owner from anyone else), within 2 s when the lamp's eyes stop saying who is in view ("the room isn't seen"), within 1 s when the ring doesn't say it drew its mark ("the ring is not showing the microphone's mark"), or within 2 s when no sound comes (a lamp that doesn't share its microphone, `LAMP_BUS_AUDIO` off). A re-pairing without `microphone` ends it. Refused while private, with more than one person in view or the room unseen, from beyond the lamp's own network, where the ring can't show its mark, and unless the owner switched it on (`LAMP_CONTROL_MICROPHONE=on`, off by default) | `microphone` | no |
| `await lamp.speaker_stream_request(on=True, sample_rate=None)` | the plain `speaker.stream` request, as `microphone_stream` is. `sample_rate`: 16000 (the default) or 24000. Answers `sample_rate`, `format` (`s16le`), `frame_ms`, `buffer_ms`, `source` (`speaker`) and `turn`. On again, from any computer, replaces the stream that runs. Refused while private or muted, from beyond the lamp's own network, and unless the owner switched it on (`--speaker on`) | `speaker` | no |
| `async with lamp.speaker_stream(sample_rate=16_000) as out` | opens the stream and ends it on leaving: `await out.speaker_write(pcm)` (mono S16LE, framed in binary messages of 100 ms, each with its `sequence`; no pacing of its own), `await out.drain()`, `await out.play_wav(path)` (16 or 24 kHz mono 16-bit, in real time), `out.ended` (the lamp's why from a `speaker.ended` of this stream's `turn`), `out.stats` (newest `speaker.stats`: `buffered_ms`, `lost`, `underruns`, `limited`, `stray`, every 2 s). Frames of the wrong size or without a stream are dropped by the lamp and counted `stray` | `speaker` | no |
| `await lamp.sound(name)` | `name`: `hum`, the lamp's own short hum, or one of your clips (`upload_sound`), a clip plays once the person isn't talking, as an exact `say` does; the hum is rarer: its `done` says `dropped` within 15 s of the lamp's last turn ("the lamp spoke a moment ago"), or with another sound in the last 30 s | `speak` | no |
| `await lamp.upload_sound(name, wav)` | `name`: a lowercase letter, then lowercase letters, digits, `_` or `-`, up to 64, never `hum`. `wav`: bytes or a path, a WAV of 16-bit mono PCM at 24 kHz, up to 30 s, no sample past −12 dBFS and no 10 ms past −30 dBFS RMS (the lamp's speaker cap: a steady tone peaks near −27 dBFS at most, so a clip at −14 dBFS is refused). Sent in 36 KiB parts and checked whole on the lamp, over a clip of the same name. Returns `{name, bytes, ms}`. Each computer keeps up to 64 clips and 20 MB (`limits["sounds"]`); revoking it deletes them | `speak` | no |
| `await lamp.sounds()` | your clips on the lamp, each `{name, bytes, ms}` | `speak` | no |
| `await lamp.remove_sound(name)` | deletes one of your clips | `speak` | no |
| `lamp.notes`, `await lamp.notes.set(key, value)` | `lamp.notes` is the namespace of the four calls below, each also `await lamp.notes_set(key, value)`, `await lamp.notes_get(key)`, `await lamp.notes_delete(key)`, `await lamp.notes_list()`. `set` keeps `value` (any JSON, at most 16384 bytes serialized) under `key` (1 to 64 of letters, digits and `. _ : -`), over one of the same key: `{key, bytes}`. A computer keeps 256 keys and 256 KiB of keys and values at most (`lamp.limits["notes"]`); one past either is refused (`refused`, "full"). Your notes outlive your program and the lamp's restart, are only yours, and go when the owner lets you go | `notes` | no |
| `await lamp.notes.get(key, default=None)` | the value under `key`, or `default` when none is kept (a stored `None` comes back as `None`). | `notes` | no |
| `await lamp.notes.delete(key)` | drops `key`; whether it was kept. | `notes` | no |
| `await lamp.service_read(service, args)` | a skill's run on the control socket only (#6432): one read of a linked service (`service` a lamp-services code such as `gmail`, `args` as its `service_read` takes them); lamp-services' `result`. Off unless `LAMP_SKILL_TASKS=on` | `<service>-read` | no |
| `await lamp.service_write(service, args)` | a skill's run only: a write, only prepared: `result` holds its `read_back` and `held: True`, and the person's spoken yes sends it, never the run (`send_id` and `said` are refused) | `<service>-write` | no |
| `await lamp.notes.list(prefix="")` | your keys that start with `prefix`, sorted: `keys` (each `{key, bytes}`), `count`, `total`, `bytes`, `keys_max`, `bytes_max`. | `notes` | no |
| `await lamp.volume(*, to=None, step=None, mute=None)` | exactly one of `to`: 0–100 of what the lamp allows (0 is muted), `step`: `"up"` or `"down"` (the voice's own step, within the lamp's floor and ceiling), or `mute`: `True` or `False` (an unmute brings it back to where it was). Returns `{"level": ..., "muted": ...}`, the level it left. The person's own volume, the same the voice and the app set | `volume` (or `speak`) | no |
| `await lamp.stop()` | | none | no |
| `await lamp.start_turn(prompt=None, *, wait=False)` | `prompt`: words said first, as `say`'s `text`. Opens a conversation turn as a tap on the head does: the person's next line is answered as spoken to the lamp. Answered `{"to": "voice"}`; its `done` is `finished` once the answer has sounded, else `dropped` with the voice's why (`dropped: nobody spoke`). Refused in quiet hours where the lamp sets them, as `say` | `speak` and `hear` | no |
| `await lamp.end_turn()` | Ends the turn this computer started, never another's: `{"turn": "ended", "started": <the turn.start's id>}`, and the start's `done` follows. With none, `busy` ("not this computer's turn") | `speak` | no |
| `await lamp.set_listening(on)` | `False` holds this computer's mute: `{"mute": "held"}` (again: the same, nothing new). `True` lifts it: `{"mute": "lifted"}`, or `{"mute": "nothing_held"}`. The person wins: a hand on the head lifts it, said as a `done` `cut_short`, "a hand on the head", naming the `listen.set` that held it; and it ends when this computer's last connection closes or it is revoked. A `stop` doesn't lift it. Nothing the lamp hears reaches a computer either way **Caution (11 Nov 2026):** on the earlier stable 11716 a mute held while the lamp was answering crashed the voice's second worker once, and the lamp stayed muted by its restart guard until a tap on the head; not reproduced on stable 11756 (idle and during an answer, 11 Nov 12:18 and 12:21; GUIDE.md, `set_listening`). On a lamp still on 11716 or older, do not hold a mute from a program someone depends on. | `hear` | no |
| `await lamp.agent_task(text)` | `text`: what the lamp's own agent (OpenClaw or Hermes, its default) is to do, 1 to 2000 characters, not only white space. Answered `{"task": <number>, "engine": "openclaw" or "hermes"}` once the task has started; its steps come as `task.progress` and its end as `task.done`, to this computer alone. Refused `off` unless the lamp's `LAMP_TASKS_COMPUTER_TASKS` is on, `unavailable` when its agent can't be reached, `refused` when its agent isn't OpenClaw or Hermes or isn't ready, `rate` past one a minute and 20 a day. `agent` is given only by the owner in the app, never by default. The real agent runs only on a lamp with `LAMP_TASKS_COMPUTER_TASKS=on` in lamp-tasks and OpenClaw or Hermes as its agent (on Hermes: `task.done` with its last words, no `task.progress` steps yet); the virtual lamp (`lamp-sim --tasks`) runs a stand-in brain that only shows the event shape, and its answers say "stand-in brain on the virtual lamp: no real agent ran". | `agent` | no |
| `await lamp.think_fast(text, system=None)` | `text`: what to ask, 1 to 8192 bytes, not only white space; `system`: how to answer, at most 4096 bytes. Answered with the model's text. Refused `off` when the lamp has no think socket (`LAMP_TASKS_THINK` in lamp-tasks), `busy`, `refused`, `unavailable`, `rate` past 6 a minute and 200 a day. `agent` is given only by the owner in the app, never by default; the model, key and endpoint are the lamp's. The virtual lamp's fake answers `fake model: <text>`. | `agent` | no |
| `await lamp.ros()` | none. Asks the lamp to switch THIS connection to its ROS-style session (docs/ros-door.md); answered `{"protocol": "foxglove.websocket.v1", "grants": [...], "caps": {...}}` (`caps` as `hello`'s `limits.ros`). After it the connection carries Foxglove's frames and no door op, so this `Lamp` is not used for door ops again: open a second connection for them. Refused `no_grant` without `bus`, `off` unless the lamp has `LAMP_CONTROL_ROS=on`, `rate` (with `retry_ms`) past the door's per-computer connections (`PER_PEER_MAX`) of one pairing. `bus` is given only by the owner in the app, or an app's manifest, never by default. The virtual lamp's fake answers and goes on taking door ops. | `bus` | no |
| `await lamp.request(op, *, on_id=None, **fields)` | any op of the schema, checked against it first. `on_id(id)`: told the request's id before it is sent, to match a `done` that may come before the reply is read | the op's | |

**A look's or a `joints`' `done` on a resting lamp:** a resting head or base
can stop a little short of where it was sent, against its own friction or
weight. Stopped within 24 counts (about 2 degrees), the `done` is `finished`
with `yaw` and `pitch` where the joints stopped, and `clamped: True` when that
is more than half a degree from what was asked; stopped farther short, it is
`cut_short` after 5 s, saying how many counts short. Read the angles from the
`done`, not from what you asked.

A lamp has no rate limits, except two guards: refused actions, 20 a second (past it the connection closes), and changes of the phrases a connection listens for, 6 a minute. Hello's `limits` says `"rates": "off"` with those two as `refused` and `phrases`. `say`, `sound` and `turn.start` are still refused in quiet hours where this lamp sets them (off by default). A loop that sends a refused call again at once (a light while the lamp is private, a note while it is paused) hits the first guard: 20 refusals a second close the connection. On a refusal, wait for the event that mends it (`lamp.changed`) or for your next turn of the loop, not for the next tick of the clock.

**Refusals** raise `lampos.errors.BY_CODE[code]`, a `LampError` with `code`,
`why` (the lamp's own words), for `rate` `retry_ms`, and `what_to_do`, the
line below for its code (`lampos.errors.WHAT_TO_DO`):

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

On stable 10824 and older, `busy` with `retry_ms` also means a motion still
plays (the last gesture, move or feeling's move lamp-control sent, from any computer; the lamp's own motions don't count): wait `retry_ms`
and send it again. Without `retry_ms`, it is a held part, as above.

### Skills

| call | parameters | grant |
|---|---|---|
| `await lamp.push_skill(folder)` | on customer lamps from stable 11091 on (11048 and older refuse it). A skill folder (`SKILL.md`, `skill.toml` with a `version`): checked as `lamp skill check` does, packed and sent in parts. A `moves/NAME.json` the skill's own rules don't play (a recorded move for `play`) that the body would refuse is a warning, not an error, since the lamp installs the skill and leaves it out; the answer's `moves` says `kept` and `left_out` with why (a lamp that doesn't say gets the check's own list, `kept` None) | `skills` |
| `await lamp.skills()` | | `skills` |
| `await lamp.remove_skill(name)` | one of this computer's own pushed skills | `skills` |
| `await lamp.push_app(path)` | an app of your own: its folder (`app.json`, `src/`, ...), packed here, or its packed tar (unsigned, 4 MiB at most), checked as `lamp app check` does and sent in parts; the answer is the lamp's `app`: `name`, `title`, `version`, `sha256`, `grants`, `net`, `logs`, `updated`, `started` and `from`. Every manifest grant must be this pairing's (never `remember`) | `skills` |
| `await lamp.apps()` | this computer's own pushed apps, each with `stopped` | `skills` |
| `await lamp.remove_app(name)` | one of this computer's own pushed apps | `skills` |

### The `lamp` command

| command | options |
|---|---|
| `lamp --version` | the SDK's version (the kit's command is `lm --version`) |
| `lamp find` | none: lamps on this network by mDNS (needs `[find]`). Finds none today: no lamp announces itself (stable 11450) |
| `lamp pair CODE --pin PIN [--host HOST] [--port 7731] [--name NAME]` | `CODE`: the 8-digit code. `--pin`: the 64-hex pin the app shows (required). `--host`: the address, `lamp-xxxx.local` or an IP; give it, as no lamp announces itself by mDNS yet (stable 11450). `--port`: 7731. `--name`: this computer's name in the app. An older pairing at the same host and port is asked (hello) and removed only when that lamp says this computer is no longer paired with it, or, at a loopback address (`127.0.0.1`, `::1`, `localhost`), when another lamp answers there now; on a LAN address another lamp answering keeps it (it may have moved), as does one that still answers or does not answer, and `lamp pair` says which |
| `lamp hello [LAMP_ID]` | a paired lamp's id, or the only one: connects and shows its grants |
| `lamp unpair [LAMP_ID]` | forgets this computer's pairing with that lamp (or the only one); the lamp still lists this computer until its owner removes it in the app |
| `lamp fake [--every 10] [--cycles N] [--everything] [--hands] [--ros]` | `--every`: seconds between arrivals (10). `--cycles`: stop after N (default: until Ctrl-C). `--everything`: answer every op, without refusing what lamp-control doesn't route yet. `--hands`: a hand waves for 3 s after each arrival, and looks are answered, as on a lamp with the body's lease socket. `--ros`: the ROS-style layer too (docs/ros-door.md), with the `bus` grant (on by itself with `--everything`) |
| `lamp speaker FILE [LAMP_ID] [--rate 16000]` | `FILE`: a WAV of 16-bit mono PCM at 16000 or 24000 Hz, or `-` for raw mono S16LE on stdin at `--rate` (16000 or 24000, default 16000); played in real time through the lamp's speaker (`speaker` grant) |
| `lamp skill push FOLDER [LAMP_ID]` | a skill folder: checked first, then put on the paired lamp (`skills` grant). Push, list and remove work on customer lamps from stable 11091 on |
| `lamp skill list [LAMP_ID]` | this computer's own pushed skills |
| `lamp skill remove NAME [LAMP_ID]` | takes one of them off the lamp |
| `lamp skill check FOLDER...` | each a skill folder (`SKILL.md` and `skill.toml`), checked against the skill format |
| `lamp login [--email EMAIL] [--code CODE] [--token TOKEN]` | signs in to the Store with your Autonomous account's emailed code ("Publish your app"): `--email` and `--code` are asked if left out; `--token` keeps a token instead. Never a password |
| `lamp logout` | forgets the sign-in kept for that Store |
| `lamp app check FOLDER\|TAR...` | each an app's folder (with `app.json`) or a packed `.tar`, checked as the Store's reader checks it, less the signature |
| `lamp app pack FOLDER [-o TAR]` | the Store's unsigned tar; `-o`/`--output` names it (`NAME-VERSION.tar`) |
| `lamp app submit FOLDER\|TAR [--icon PNG] [--cover PNG] [--title T] [--description D] [--category SLUG]` | checks it, then uploads it for review; it stays `unlisted`. `--icon`: PNG, 1024x1024; `--cover`: PNG, 1600x900; each 2 MB at most. `--title` up to 100, `--description` up to 1000 characters; `--category` optional, the Store sets the final one at review |
| `lamp app status [ID]` | your apps, or one: `review_status` (`pending`, `approved`, `rejected`), the reviewer's note, visibility (`unlisted`, `public`), whether going public was asked |
| `lamp app request-public ID` | asks for an approved app to go public; staff decide |
| `lamp app studio [--port N] [--no-open]` | the publishing page, on 127.0.0.1 only; `--port` (any free one), `--no-open` prints its address without opening a browser |
| `lamp app run FOLDER\|TAR` | the app run on this computer against a fake lamp with the manifest's grants: what it asks is printed, a typed line holding one of its triggers or phrases is told to it, and a line `TOPIC {json}` or `EVENT {json}` (`room/presence {"someone": true}`) is sent to it as a sense (from a script: `(sleep 2; echo 'LINE') | lamp app run DIR`). Nobody is at the desk until a line says so. Only the standard library, `lampos` and `websockets` can be imported, as nothing is `pip install`ed on the lamp. No sandbox; Linux and macOS |
| `lamp app push FOLDER\|TAR [LAMP_ID]` | an app of your own, its folder (packed here) or its tar, unsigned: checked as `lamp app check` does, then put on the paired lamp (`skills` grant) |
| `lamp app list [LAMP_ID]` | this computer's own pushed apps |
| `lamp app remove NAME [LAMP_ID]` | takes one of them off the lamp |
| `lamp ls [--topics\|--services]` | the ROS-style door ([docs/ros-door.md](../../docs/ros-door.md), the `bus` grant): every topic with its type and every service this pairing may use. All of these take `--lamp ID_OR_ADDRESS` and `--json` (JSON Lines) |
| `lamp echo TOPIC [--once] [--timeout S]` | each message on a topic as it comes; `--once` ends after one (5 s unless `--timeout`) |
| `lamp hz TOPIC [--window N] [--seconds S] [--timeout S]` | messages a second a topic says |
| `lamp pub TOPIC JSON [--latest]` | one message on your own topic (`app/<id>/...` or `demo/...` only); `--latest` keeps it for who listens later |
| `lamp call SERVICE [JSON] [--timeout S] [--no-wait]` | a service by name (`voice/say`, `body/mood`, ...): its answer; for a gesture or move on `body/mood`, waits for the body's word unless `--no-wait` |
| `lamp fast PROMPT [--system TEXT] [--no-persona] [--timeout S]` | think fast: a line from the lamp's chat model |
| `lamp slow TASK [--timeout S]` | think slow: a task for the lamp's agent, its steps, then its answer |
| `lamp move FRAMES [--step-ms N] [--name NAME] [--timeout S] [--no-wait] [--priority P] [--source S]` | a move of your own: frames of degrees from standing |

The Store commands (`login`, `logout`, `app submit`, `app status`,
`app request-public`, `app studio`) take `--staging`, or `--store URL` and
`--account URL`, for another Store than production's.

`LAMPOS_HOME` sets where the key and pairings are kept, for every command.
`LAMPOS_LOG=debug` prints every frame to and from the lamp on stderr, secrets
redacted ("Seeing every frame" above).
