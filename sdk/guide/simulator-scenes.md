# Play a moment on your virtual lamp

Choose a place, then play a short scene there. For a first run, try the desk greeter.
Sam stops by during a design review and leaves a message for you.

```sh
pai sim --background
pai mirror
pai sim scene open-office
pai sim play desk-greeter --speed 2 --example --check
```

At double speed the visit takes 18 seconds. The terminal prints room actions and
the goals the lamp met or missed. With `--check`, a missed goal gives a nonzero
exit code. Leave off `--example` to test your own connected program.

Run `pai sim scene` to see all places and `pai sim play` to see the moments
in the current place. From a second terminal, `pai sim play stop` returns the
room to rest. Changing the scene also ends playback. If you have several
simulators open, add `--port` with the port from `pai sim status`.

| Place | Moment | What happens |
| --- | --- | --- |
| `home-office-morning` | `focus-timer` | Ask for a focus round, work, take a break and return. |
| `open-office` | `do-not-disturb` | A colleague passes by, then Mai stops to talk. |
| `open-office` | `desk-greeter` | Sam leaves a message at your empty desk. |
| `meeting-room` | `meeting-sidekick` | A call starts. Kim checks the ring before opening the door. |
| `home-office-night` | `build-light` | A build fails, runs again and passes. |
| `home-office-night` | `rubber-duck` | You explain a bug out loud and pause for a question. |
| `open-office` | `agent-check-in` | Ask what the coding agent is doing, then hear when it finishes. |
| `open-office` | `ask-the-handbook` | Ask company questions the team handbook answers, and one it doesn't. |
| `open-office` | `review-nudge` | A review request arrives while you code; hear it when you look up. |
| `meeting-room` | `fresh-air-break` | CO2 climbs in a long meeting until a break lets fresh air in. |
| `meeting-room` | `pitch-practice` | Rehearse a pitch while the robot plays a customer. |
| `meeting-room` | `keep-on-time` | Twenty minutes on the calendar: a five-minute warning, then time. |
| `kitchen-counter` | `recipe-steps` | Cook a recipe one step at a time, with a timer. |
| `kitchen-counter` | `onion-check` | Ask whether the onion is done, twice. |
| `kitchen-counter` | `calorie-coach` | Sit down with dinner, then dessert, and hear what's left of today's goal. |
| `bedside-table` | `candle-story` | Ask for a bedtime story by candle light, then say goodnight. |
| `bedside-table` | `sunrise-wake` | A slow sunrise before a seven o'clock alarm, then good morning. |
| `bedside-table` | `night-light` | You get up at three in the morning; a soft glow, not a word. |
| `living-room` | `movie-night` | Dim the room for a film, stay quiet, bring the lights back at the credits. |
| `living-room` | `doorbell` | The doorbell rings twice during a film: a courier, then Sam. |
| `living-room` | `find-the-remote` | Ask where the remote is, search, say thanks. |

[Rooms at work and at home](tutorials/work-and-kitchen-rooms.md) walks through these in Mirror.

## Try one input

```sh
pai sim people 1
pai sim hear "Hey Lamp, are you there?"
pai sim hear knock
pai sim touch push
pai sim air stuffy
```

Publishing a sense yourself takes over that topic until the next scene or Play.
Use the regular simulator for scenes. The `--fast` test bridge skips the room clock
and player. For faster playback, choose a speed from 0.1 to 100 with `--speed`.

## Follow room time

After `pai.connect()`, `pai.now()` returns seconds on the simulator's clock and
`pai.sleep(seconds)` follows its pauses and speed changes. With a real lamp or
without a connection they use the computer's clock. Use differences between
readings to measure time.

```python
import pai

with pai.connect():
    start = pai.now()
    pai.sleep(25 * 60)
    print(round(pai.now() - start), "seconds passed")
```

In the morning focus round, the room advances 24 minutes in eight seconds
and skips another 55 seconds just before the break. The lamp's own gestures
still take their usual time.

## Add your own moment

Save this as `my-desk.json`. It adds a moment to an existing place.

```json
{
  "scene": 1,
  "in": "open-office",
  "moments": [{
    "name": "knock-at-the-desk",
    "title": "A visitor knocks",
    "lasts": 12,
    "steps": [
      {"at": 1, "who": "mai", "do": "walk", "to": "across", "takes": 3, "shot": "visit"},
      {"at": 5, "who": "mai", "do": "knock"},
      {"at": 7, "who": "mai", "do": "say", "to": "lamp", "text": "Hello!", "takes": 1},
      {"at": 9, "who": "mai", "do": "walk", "to": "away", "takes": 3}
    ],
    "goals": [
      {"say": "Greet Mai", "from": 5, "to": 12, "topic": "voice/said"}
    ]
  }]
}
```

```sh
pai sim scene ./my-desk.json
pai sim play knock-at-the-desk --check
```

A goal can also require `words`: any one of them in what the robot said or
sent (case ignored), such as `"words": ["1204"]` for a room number. A word or
number in the Latin alphabet must stand on its own (`"79"` does not match `179`);
in a script without spaces, such as Japanese, any part of the text matches.
`"after": "photo/take"` counts only what comes once that topic has been sent,
such as a message with the photo after the photo. Give a
`say` step a `locale`, such as `"ja-JP"`, and `voice/heard` carries it, so a
program can answer in the speaker's language.

The greeting goal needs a response from your program. A custom file only
supplies data. Only bundled moments can run the kit's examples.

To make a new place, copy [the morning office](../scenes/home-office-morning.json)
and change its name and title. Spots specify x and z in metres and a facing
angle in degrees. Steps use seconds from the start of playback, in time order.
Keep each file within 64 KB, with up to 200 props and 12 people.
A place's `"time": "23:35"` starts the room clock there on each run, and a moment's own `"time"` starts that moment at its own hour (a wake-up call at "05:40"); without either the day starts at 9:00.

The kit reads [the scene folder](../scenes/) and packages the files with the wheel.
See [the meeting](../scenes/meeting-sidekick.json) for a branch based on
`light/drawn` and [the build](../scenes/build-light.json) for work events.
The simulator keeps the latest calendar, build, review, agent and handbook
(`work/docs`) updates, the recipe (`kitchen/recipe`), the day's food goal
(`health/today`), the alarm (`home/alarm`), a motion sensor (`home/motion`), the TV (`media/tv`), the doorbell (`home/doorbell`) and `camera/caption`, which says in words what the simulated
camera shows in place of a vision model. Each `work/mail` message is a one-time event.

## Connect a client

Call `sim/scene` or `sim/play` with `{}` for the corresponding list. Send
`{"scene":"open-office"}` or a whole scene file to `sim/scene`. Send
`{"moment":"desk-greeter","speed":2,"example":true}` to `sim/play`.
Use `{"pause":true}`, `{"pause":false}` or `{"stop":true}` on the same service.

The kept `sim/scene` topic contains the resolved file. Watch `sim/stage` for
people, moves, doors, screens, elapsed time, captions, shots and goal results.
The kept `sim/clock` topic gives elapsed room seconds in `s`, the current
`rate` and a display `time`. These controls are local to the simulator.
