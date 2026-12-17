# Listen

## Background

**Listen** <sub>(topic)</sub> for news that anyone can hear, like someone arriving.
A **latest** topic keeps its newest value. An **event** topic keeps nothing, so listen first.

Read one presence report:

```sh
pai echo room/presence --once --timeout 2 --json
```

It prints:

```text
{"someone": false, "nobody_s": 4410}
```

With `pai sim`, `"someone": true, "by": "face"` is sample data. It tells you nothing about your camera.

To watch every report, run `pai echo room/presence`. Ctrl-C stops it.

Measure how often the joints report, each second for 3 seconds:

```sh
pai hz body/joint_states --seconds 3
```

It prints:

```text
average rate: 12.50 a second (window: 13)
average rate: 12.50 a second (window: 25)
average rate: 12.50 a second (window: 38)
```

<details>
<summary>The topics you will use most</summary>

<!-- topics: made by sdk/reference/lesson_topics.py from topics.md; do not edit -->

| Topic | Kind | What it is |
| --- | --- | --- |
| [`room/presence`](../../../reference/topics.md#topic-room-presence) | latest | Whether anyone is at the lamp. |
| [`room/state`](../../../reference/topics.md#topic-room-state) | latest | Unknown, quiet or busy. |
| [`humans/faces/tracked`](../../../reference/topics.md#topic-humans-faces-tracked) | latest | A list of faces. |
| [`humans/posture`](../../../reference/topics.md#topic-humans-posture) | latest | How the person at the desk has sat over the current window. |
| [`voice/state`](../../../reference/topics.md#topic-voice-state) | latest | Resting, listening, thinking or speaking. |
| [`voice/heard`](../../../reference/topics.md#topic-voice-heard) | event | Text, whether it is finished, and the locale and the request's number if known. |
| [`voice/said`](../../../reference/topics.md#topic-voice-said) | event | Text, whether it is finished, and the locale and the request's number if known. |
| [`name/heard`](../../../reference/topics.md#topic-name-heard) | event | The lamp's name was heard in what its microphone hears. |
| [`controls/touch`](../../../reference/topics.md#topic-controls-touch) | event | A touch gesture on the head or the strip, from `pai-controls --touch`. |
| [`controls/pet`](../../../reference/topics.md#topic-controls-pet) | event | A pet on the head. |
| [`ears/level`](../../../reference/topics.md#topic-ears-level) | latest | The room microphone's last 100 ms in dBFS, the room's quiet (none for the first two seconds), whether the lamp's own voice is in it. |
| [`ears/sudden`](../../../reference/topics.md#topic-ears-sudden) | event | A sound that rose suddenly out of the quiet. |
| [`air/state`](../../../reference/topics.md#topic-air-state) | latest | The air at the lamp's sensor, from pai-air. |
| [`eyes/light`](../../../reference/topics.md#topic-eyes-light) | latest | How light the camera's picture is. |
| [`camera/jpeg`](../../../reference/topics.md#topic-camera-jpeg) | event | The eyes' newest frame as a JPEG, made by the bridge from the eyes' frame file (never put on the bus). |
| [`body/joint_states`](../../../reference/topics.md#topic-body-joint_states) | latest | Each joint's `name`, `position` (rad), `velocity` (rad/s), and `effort`, which here is the share of its full strength each servo reports (0 to 1), not newton metres. |
| [`body/gesture`](../../../reference/topics.md#topic-body-gesture) | event | What became of one of the body's gestures. |
| [`light/state`](../../../reference/topics.md#topic-light-state) | latest | The ring's base setting, the light as it was set (by voice, the app, `actions/call`). |
| [`mood/state`](../../../reference/topics.md#topic-mood-state) | latest | The lamp's mood, from pai-mood, with the optional `familiar`, `breath` and `felt`. |
| [`think/slow/events`](../../../reference/topics.md#topic-think-slow-events) | event | Events of a job handed to the lamp's agent with `think/slow`, made by the bridge. |

<!-- /topics -->

Every topic, with its fields and an example: [topics.md](../../../reference/topics.md).

</details>

## Reading a few topics

The microphone, processed: one reading of the room's sound level.

```sh
pai echo ears/level --once
```

It prints:

```text
level_db: -58
floor_db: -60
own_voice: false
---
```

The camera: how many frames come each second.

```sh
pai hz camera/jpeg --seconds 3
```

It prints:

```text
average rate: 2.00 a second (window: 2)
average rate: 2.00 a second (window: 4)
average rate: 2.00 a second (window: 6)
```

The microphone raw, then the words it heard (say "Good morning" to it). Both stay quiet on
`pai sim` for now: use a robot or the [full virtual lamp](../../../../os/crates/sim/README.md#without-a-build-or-docker).

```sh
pai hz mic1/audio --seconds 3
pai echo voice/heard --once --timeout 30
```

It prints:

```text
text: Good morning
finished: true
---
```

Watch the picture and the sound live in [Mirror](08-mirror.md). To save a frame or record
sound, use a program: [Camera and microphone](../07-camera-and-mic.md).

Next → [Ask and Do](03-services.md)
