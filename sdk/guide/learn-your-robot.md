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
first time and ends on the lessons. The **?** in Learn's header plays it again.

## Click a part

Move the pointer over the robot. A part lights up softly and the pointer
turns into a hand. Click it: the part gets an amber outline and its card
opens in Learn. Parts inside the robot, such as the microphones, the speaker
and the air sensors, have small amber ring markers instead.

A card says:

- what the part does, in one line;
- the live reading, for sensors (for example "Room -46 dBFS");
- what you can **Listen** to, **Ask** and **Do** (topics, services and actions);
- a **Try** button, and the same command for the terminal, Python and
  JavaScript, ready to copy.

**Try** really does it. On a real robot, "Try · Nod" makes the robot nod.
Reading the camera shows the picture it sent.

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

**How it works** is a live map of the robot's programs in three rows: what
it **senses**, what it **thinks** about and what it **does**. A program glows
when its news changes, and each row says its newest news in plain words. Clap
or bring someone in, then watch the map.

Programs talk three ways:

| Word | Technical name | What it is | Example |
|---|---|---|---|
| **Listen** | topic | news anyone can hear | `room/presence`: someone arrived |
| **Ask** | service | a quick question with one answer | `body/mood`: nod once |
| **Do** | action | a job that takes time | `light_colour`: turn the light blue |

Click a program to see its plain name, the parts that use it, and what it
Listens to, Asks and Does, each with a line saying what it means. **Every program**
below the map lists them all, with a search such as `body/mood`.

## Lessons

**Lessons** holds four small programs, a few lines each: make it nod, react
to a clap, follow a face and light a mood. Each lesson gives:

1. **Watch it** (when there is something to show): Mirror makes the robot do
   it once, so you know what to look for.
2. **Your program**, in Python or JavaScript, with **Copy**. Save it, run it
   where you set up the kit, and your program finds the simulator by itself.
   New to the kit? The link under the program shows how to set it up.
3. **Try it**: in the simulator, a button such as **Clap** or **Someone
   arrives** makes the room change your program waits for. On a real robot,
   the lesson says what to do instead, such as clap near it.

The lesson ticks itself off when your own program makes the robot do it, not
when Mirror does. The list marks the lesson to do **Next** and fills a bar as
you go. After the last one, **Try a moment** opens the room's Moments, where
your program helps a person in a whole scene. A room without Moments points you
to the tutorials instead.

## Panes

Panes fold with their title and move by dragging it. To turn a pane off or
back on, open ☰. **Reset layout** there puts everything back.

## Next

Finish the lessons, then try a Moment. To go further, follow
[Connect](tutorials/01-connect.md), [Topics](tutorials/02-topics.md) and
[Services](tutorials/03-services.md), or [make your own moment](tutorials/make-a-moment.md).
