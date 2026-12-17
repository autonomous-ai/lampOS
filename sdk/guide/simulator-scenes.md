# Play a moment on your virtual lamp

A **scene** is a place. A **moment** is a short sequence of things that happen there.
This feature is in the simulator checkout. Start one local simulator and open Mirror.

```sh
pai sim --background
pai mirror
```

## Choose a place

```sh
pai sim scene
pai sim scene home-night
```

The first command lists the places. The second changes the light, background sound
and people. Switch places at any time to stop a running moment. The simulator keeps
running, so connected programs stay connected.

## Meet a visitor

```sh
pai sim play
pai sim play desk-greeter --speed 4
```

The visitor walks up, knocks, speaks, sits down, pats the lamp and leaves.
At four times normal speed this takes ten seconds. Omit `--speed` for real time.
Starting another moment replaces the current one and loads its place.

| Moment | What your program can observe |
| --- | --- |
| `desk-greeter` | A face approaches, speaks and leaves |
| `meeting-sidekick` | Two voices take turns, someone claps and the air gets stuffy |
| `focus-timer` | Someone asks for quiet, works and stands up |
| `do-not-disturb` | A call overlaps an email and a review request |
| `build-light` | A build fails, runs again and passes |
| `rubber-duck` | A developer thinks aloud while an agent waits and finishes |

Scenes supply inputs. Your program decides how the lamp reacts. No calendar, microphone,
camera or build account is needed. For example, run this in a second terminal **before**
playing `build-light` to see each build update as it happens.

```sh
pai echo sim/world --count 4
```

Use `pai echo sim/scene --once` for the current place, people and playback position.
For sensor readings try `pai echo humans/faces/tracked`, `pai echo room/presence` or
`pai echo voice/heard`. Press Ctrl-C to stop watching.

Scene controls always use a registered local simulator. If several run, use
`pai sim status` and add `--port N` to the scene or play command. Other commands
such as `pai echo` and `pai mirror` use your normal robot selection. On macOS or Linux
you can select the background simulator in each terminal with `eval "$(pai sim --background)"`.

## Add a moment

In a checkout, add `sdk/python/src/pai/scenes/knock-at-the-door.json`. The filename
without `.json` is the command name. Use lowercase words separated by hyphens.

```json
{
  "title": "Knock at the door",
  "scene": "open-office",
  "duration_s": 30,
  "events": [
    {"at": 2, "action": "arrive", "person": "jo", "x": 0.15},
    {"at": 3, "action": "walk", "person": "jo", "x": 0.5, "seconds": 4},
    {"at": 8, "action": "knock", "person": "jo"},
    {"at": 12, "action": "talk", "person": "jo", "text": "Is this a good time?"},
    {"at": 15, "action": "pause", "person": "jo"},
    {"at": 27, "action": "leave", "person": "jo"}
  ]
}
```

Restart the simulator from the checkout and run `pai sim play knock-at-the-door`.
Files are loaded at startup and included when you build the wheel.

- Set `duration_s` from 30 to 120 seconds. Put events in time order. Times refer to
  the start of the moment regardless of playback speed (0.1 to 100).
- Pick a person already in the place or add one with `arrive`. Positions run from
  0 on the left to 1 on the right. `walk` takes a destination `x` and a duration in `seconds`.
- People can `sit`, `stand`, `talk`, `pause`, `clap`, `knock`, `pat`, `push`, `release` and `leave`.
  A line of speech emits a finished utterance. The face keeps speaking until `pause` or departure.
- Set `action` to `air` with `value` of `fresh` or `stuffy`. For work events use `action` of
  `world`, a `kind` of `calendar`, `build`, `email`, `review` or `agent`, and a `text` field.
- To add a place, copy [home-morning.json](../python/src/pai/scenes/home-morning.json).
  Set `light` from 0 to 1, `level_db` from −100 to 0 and a list of `people` with unique
  IDs, positions and an optional `pose` of `sitting` or `standing`.

## Connect a client

Only the simulator offers these services. Call `sim/scenes` with `{}` for the menu,
`sim/scene` with `{"name":"meeting-room"}` to switch, or `sim/play` with
`{"name":"desk-greeter","speed":4}` to start playback. The latter two return the
same state a new subscriber gets from `sim/scene`. Events on `sim/world` are live only.
