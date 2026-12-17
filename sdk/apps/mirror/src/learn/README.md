# Learn

**Learn** opens by default at the top of the left column. Click the robot,
an amber ring marker or a part name. A part under the pointer gets a soft
amber tint and the pointer becomes a hand; a chosen part glows and carries an
amber outline while its card is open. The markers follow the model and
approximate where internal parts sit. Fold Learn, or turn it off in ☰, to
return clicks to Customize. Panes have no close button: ☰ is the only place
to turn one off or back on. **?** in Learn's header replays the five
steps; with lessons, the last one opens them. The first visit is remembered when browser storage is available.

**Try** sends the indicated command to the connected robot or waits for one
message. For the examples, point the installed PhysicalAI SDK at that same
robot with `ROBOT`. Use an ES module for JavaScript.

A sensor card shows live readings for the declared topics listed in its
`readings` array. The profile's `fields` entries label each value. Closing
the card or turning off its device stops those subscriptions.

**How it works** is a live map in three rows, Senses, Thinks and Does. Each
program glows when its news changes (a steady state said again each second
does not glow, and one program glows at most every 2 s unless it was quiet),
and each row shows its newest news in plain words, kept for 4 s before another
topic replaces it. A robot's profile names the rows in `map`; without one, parts
with readings sense, other parts do, and described programs in between think.
Pictures and sound stay off the map. **Every program** below it lists all of
them, with a search.

**Lessons** are short programs from the robot's profile (`lessons`): a goal,
an optional **Watch it** that asks the robot directly, the program in Python
and JavaScript with a link to setting up the kit, an optional room change to press (in the simulator) or do (on
a robot), and a check on a topic. The check ticks the lesson off when the
robot does it, but not from Mirror's own Watch it, a kept message replayed
as the lesson opens, or a state that only repeats (`changes`: the light must
change from how it was when the lesson opened). Programs are coloured by `code.ts` (keywords, text, numbers, calls, comments);
copying gives back exactly the program. Done lessons are kept in this browser. In a room with moments, the list and
the last lesson end on a button that opens the Moments player.

Learn teaches three words, with the technical name in small print: **Listen**
(a topic), **Ask** (a service) and **Do** (an action).
It groups the bridge declarations by name prefix. The bridge
doesn't report its subscriber graph. Connections to other programs are
examples from the profile, with Mirror as the default destination. A pulse
means Mirror received a message. The map shares existing subscriptions and
adds only the readings in `watch` while visible. Open a Topics row to read it.

For another model, add its profile ID to `descriptions.json`. List the
specific material matches before the enclosing node. Each part names its
programs, a scene node and an example to Listen to, Ask or Do. The Do list
comes from the robot's `actions/tools` service. Only declared examples can run. Offsets in
screen pixels place internal markers around the projected node.

On the kit simulator, the Parts view starts with **Try in the simulator**:
a clap, someone arriving or leaving, and stuffy or fresh air, one click each.
The same buttons sit on the Microphones, Camera and Air sensors cards, beside
the live reading they change. These use
the same `sim/sense` service as `pai sim`. The shared device switches also
control whether Learn can run camera, microphone and speaker examples.

A program card shows its plain name from the map, the parts that use it, and
each topic and service with its plain meaning from the profile's `topics` and
`services`. Names without one are listed after **Also**.

The lesson list marks the first lesson not yet done as **Next** (or **Start
here**), fills one bar segment per lesson done, and, once all are done in a
room without Moments, links the tutorials.

A Try that reads a picture (a message whose `data` is a base64 JPEG, such as
`camera/jpeg`) shows the picture and its size rather than its text.
