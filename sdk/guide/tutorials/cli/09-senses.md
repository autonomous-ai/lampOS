# What your robot senses

## Background

Air and sound levels have a latest reading. A touch or clap is an event.
Start listening before it happens.

## Before you start

Simulator controls need kit 0.1.113rc5 or later.
[Start the simulator](../../../../README.md#set-up-your-robot). Run `pai doctor` in both terminals
and check that they show the same `127.0.0.1` address and port. With several
simulators, find yours with `pai sim status --json`, set `ROBOT` to its
`robot` value in both terminals and add `--port` to each simulator control,
for example `pai sim touch pet --port 51234`. Use your own port.
On hardware, skip missing parts (`pai ls --topics`).

## Read the room

In terminal A:

```sh
pai echo air/state --once --timeout 10
pai echo ears/level --once
```

Look for particles (`pm2_5` in µg/m³), `co2_ppm`, `humidity` (%) and
`temperature` (°C inside the warm base). `feel` sums up CO₂ in one word.
Compare `level_db` with the room's quiet level, `floor_db`, when available.

## Catch a change

Run each listener in A, then the matching command in B. On a lamp, do the action instead.

| A | B | Watch for |
| --- | --- | --- |
| `pai echo controls/touch --once --timeout 60` | `pai sim touch pet` | Stroke the head. Look for `head` in `source`. |
| `pai echo ears/sudden --once --timeout 60` | `pai sim hear clap` | Clap. Read `peak_db`. |
| `pai echo room/presence` | `pai sim people 0`, then `pai sim people 1` | Step away and return. Watch `someone` turn false, then true. Stop with Ctrl-C. |

## A nod for a pat

On a real lamp, [check the height](03-services.md) and clear space first. In A:

```sh
pai echo controls/pet --once --timeout 60 && pai call body/mood '{"gesture":"nod"}' --timeout 20
```

Stroke back and forth across the head pads, or run this in B:

```sh
pai sim touch pet
```

## Check

Watch for one nod in [Mirror](08-mirror.md). A touch alone won't trigger it.

Next → [Part 2: Physical Skills](../skills/01-on-your-lamp.md)
