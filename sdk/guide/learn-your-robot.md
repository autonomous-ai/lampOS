# Learn your robot in Mirror

Mirror shows your robot live in a browser. Its **Learn** pane, at the top
of the left column, explains what each part does and lets you try it. No
code needed to start.

## Open it

```sh
pai sim --background
pai mirror
```

On a real robot, open `http://<robot>:8765/` instead. A short tour runs the
first time. **Tour** in Learn plays it again.

## Click a part

Move the pointer over the robot. A part lights up softly and the pointer
turns into a hand. Click it: the part gets an amber outline and its card
opens in Learn. Parts inside the robot, such as the microphones, the speaker
and the air sensors, have small amber ring markers instead.

A card says:

- what the part does, in one line;
- the live reading, for sensors (for example "Room -46 dBFS");
- the **topics** it sends and the **services** you can call;
- a **Try** button, and the same command for the terminal, Python and
  JavaScript, ready to copy.

**Try** really does it. On a real robot, "Try · Nod" makes the robot nod.

## Make things happen in the simulator

In the simulator, the first Learn screen has **Try in the simulator**:

| Button | What happens in the room | Where to see it |
|---|---|---|
| Clap | A sharp sound | Microphones: "Last sudden sound" |
| Someone arrives / leaves | A person comes or goes | Camera: "Someone is here" |
| Stuffy air / Fresh air | CO₂ rises or falls | Air sensors: CO₂ ppm |

Your program sees these as real events, so you can test a program that
reacts to a clap or to someone arriving without making any noise yourself.
From a terminal: `pai sim hear clap`, `pai sim people 1`, `pai sim air stuffy`.

## See how it works

**How it works** lists the robot's programs: eyes, ears, voice, body,
light. A line flashes when a message passes. Click a program to see its
topics and services, or search for one, such as `body/mood`.

## Panes

Panes fold with their title and move by dragging it. To turn a pane off or
back on, open ☰. **Reset layout** there puts everything back.

## Next

Copy a Try line into your own program, then follow
[Connect](tutorials/01-connect.md) and [Topics](tutorials/02-topics.md).
