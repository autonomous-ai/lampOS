<!-- checked: fake -->
# 5. Your first reflex: presence → nod

**Goal:** Make the lamp greet you with a nod when you come back to the desk, in a few lines that
react to a topic.

**Time:** 10 minutes

## Background

A reflex is your program reacting to a topic within milliseconds: the lamp sees someone, and your
code acts. `lamp.subscribe` calls a function of yours with each message, on its own thread, so the
function may call the lamp itself.

A living thing greets you once when you come back, not each time you look up. `room/presence`
says `someone` while a face was seen or a voice heard in the last 20 seconds, so `someone` turning
from `False` to `True` is an arrival.

## Prerequisites

[4. Publish your own topic](04-publish.md). Someone to step away from the desk and come back.

## Tasks

### 1 Write the reflex

```pycon
>>> import lamp
>>> lamp.connect("lamp-xxxx.local")
<lamp.Lamp ws://lamp-xxxx.local:8765 open>
>>> away = False
>>> def on_presence(presence):
...     global away
...     if presence["someone"] and away:
...         print("welcome back:", lamp.call("body/mood", {"gesture": "nod"}))
...     away = not presence["someone"]
...
```

### 2 Turn it on, and come back to the desk

Turn it on, step away for half a minute, then come back. As the lamp sees you, it nods once, and
Python prints:

<!-- fake: emit room/presence {"someone": false, "nobody_s": 30} -->
<!-- fake: emit room/presence {"someone": true, "nobody_s": 0, "by": "face"} -->
```pycon
>>> reflex = lamp.subscribe("room/presence", on_presence)
welcome back: {'sent': True}
```

### 3 Turn it off

```pycon
>>> reflex.close()
```

## Summary

A reflex is a function on a topic, `lamp.subscribe(topic, fn)`. Keep it small and kind: one nod
for an arrival.

## Next steps

[6. Move the lamp](06-move.md). For a whole program, see
[sitting_nudge.py](../python/examples/sitting_nudge.py): after two hours at the desk, the lamp
stretches and suggests a break.
