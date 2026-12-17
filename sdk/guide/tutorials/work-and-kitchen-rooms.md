# Rooms at work and at home

Your robot can do real jobs beside you: check on the team's coding agent, notice stale air in a
long meeting, read a recipe aloud, look at the onion in the pan, tell a bedtime story, say who's at the
door. This page shows you five rooms in Mirror, each with moments you can play, and how to make your own program pass them.

You need the kit installed and `pai sim` running, as in [Your first moment](your-first-moment.md).

## 1. Open a room

```sh
pai sim --background
pai mirror
```

In Mirror, click the room name at the top, then pick a room:

| Room | Moments | What your robot does |
| --- | --- | --- |
| **Office · Team desk** | Agent check-in | Says what the coding agent is doing, then speaks up when it finishes. |
| | Ask the handbook | Answers company questions from the team handbook, and says when it doesn't know. |
| | Review nudge | Holds a review request while you code, and tells you when you look up. |
| **Meeting room** | Fresh air break | Stays quiet, then suggests a break when CO2 passes 1,200 ppm. |
| | Pitch practice | Plays a customer: listens to your pitch, then asks one hard question. |
| | Keep the meeting on time | Warns at five minutes left and calls time at the end. |
| **Kitchen counter** | Recipe steps | Reads one step at a time and calls out when the timer ends. |
| | Is the onion done? | Looks at the pan and answers honestly. |
| | Calorie coach | Estimates a plate's calories and says what's left of today's goal. |
| **Bedside table · Night** | Candle-light story | Glows like a candle, tells a short story and says goodnight. |
| | Sunrise wake-up | Brightens like a sunrise before the alarm and says good morning. |
| | Night light | Glows softly, without a word, when someone gets up at night. |
| **Living room · Evening** | Movie night | Dims the room for a film, stays quiet, brings the lights back. |
| | Who's at the door? | Says who rang the doorbell, by name when it knows them. |
| | Where's the remote? | Looks around and says where the remote is. |

From a terminal, `pai sim scene meeting-room` does the same.

## 2. Watch the example first

Open **▶ Moments**, choose a moment and press **Watch the example**. The robot plays the moment
with the kit's own small skill, so you see what success looks like. The card lists at most three
goals in plain words, and they tick as the robot meets them.

## 3. Copy the starter and fill in the TODO

Press **Starter code**. You get a short Python program that already listens to the right topic.
Save it as `moment.py`, find the `TODO` line, and write what your robot should say or do.

These moments use sample world data that the simulator keeps up to date, so `pai.latest()` reads it:

| Topic | In | What it holds |
| --- | --- | --- |
| `work/agent` | Agent check-in | The coding agent's `state`, `task` and `summary`. |
| `work/docs` | Ask the handbook | The handbook's `pages`, each with a `title` and `text`. |
| `air/state` | Fresh air break | `co2_ppm` and `feel`: `fresh`, `fine`, `stuffy` or `very_stuffy`. |
| `kitchen/recipe` | Recipe steps | The `steps`; a step with `timer_s` needs a timer. |
| `camera/caption` | Onion, calorie coach | What the simulated camera shows, in words. |
| `health/today` | Calorie coach | `goal_kcal`, `eaten_kcal`, `weight_kg` and `target_kg`. |
| `home/alarm` | Sunrise wake-up | The alarm's `state` (`set`, `soon`, `due`), `time` and `in_s`. |
| `home/motion` | Night light | A motion sensor's `state`: `moving` or `still`. |
| `work/calendar` | Keep the meeting on time | `ends_in_s` counts down on room time. |
| `room/activity` | Review nudge | `state` is `head_down` while you type. |
| `media/tv` | Movie night | The TV's `state` (`menu`, `playing`, `ended`) and `title`. |
| `home/doorbell` | Who's at the door? | `state`, what the doorbell camera shows in `seen`, and `known` for a friend. |

Movie night is also judged on what your program publishes: `home/scene` with `{"scene": "movie"}`
dims the room, and `{"scene": "normal"}` brings the lights back.

`camera/caption` exists only in the simulator. It stands in for a vision model: on a real robot,
send `pai.latest("camera/jpeg")` to the model you use and ask it the same question.

## 4. Try your program

```sh
python moment.py
```

Wait for its `Ready` line, leave it running, and press **Try my program**. The moment plays against your program. At the end,
the card shows a score such as "2 of 3 ✓", with a hint for each miss naming the topic to use.
Fix it and press **Try again**. After three tries the card offers the complete answer.

To check from the terminal instead:

```sh
pai sim play recipe-steps --check
```

`--check` exits with an error when a goal is missed, so you can run it in a test.

## 5. Make it yours

Every moment is a small JSON file in [the scene folder](../../scenes/): `team-desk.json`,
`meeting-work.json`, `kitchen-counter.json`, `bedside-table.json` and `living-room.json`. Copy one, change the lines people say or the
recipe, and load it with `pai sim scene ./my-file.json`.
[Play a moment on your virtual lamp](../simulator-scenes.md) explains the file.

Spoken goals pass when the robot's line contains one of the goal's `words`, so any
wording that says the right thing counts.
