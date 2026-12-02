<!-- checked: read-only -->
# 2. Topics: see and listen

**Goal:** List the lamp's topics, read a topic's kept value, and listen to a topic as it changes.

**Time:** 10 minutes

## Background

A topic is a name, such as `room/presence`, that one of the lamp's programs publishes on and any
other may listen to. Each message is a dict. Each topic has a type, which says what its messages
hold: `room/presence` is `lamp_msgs/RoomPresence`, `{"someone": bool, "nobody_s": int}`.

Some topics keep their newest value, such as the air or the room's presence: you get it the moment
you listen. Others are events, such as a gesture the body played: you get the ones that come after.

## Prerequisites

[1. Connect, and open Mirror](01-connect.md).

## Tasks

### 1 List topics with their types

```pycon
>>> import lamp
>>> lamp.connect("lamp-xxxx.local")
<lamp.Lamp ws://lamp-xxxx.local:8765 open>
>>> for t in lamp.topics():
...     if t["topic"].startswith("room/"):
...         print(t["topic"], t["type"])
...
room/activity lamp_msgs/RoomActivity
room/presence lamp_msgs/RoomPresence
room/state lamp_msgs/RoomState
room/stood_up lamp_msgs/StoodUp
```

Mirror's topic list shows the same, with each one's live value.

### 2 Read a kept value

```pycon
>>> lamp.latest("air/state")
{'pm1_0': 81.6, 'pm2_5': 84.9, 'pm4_0': 84.9, 'pm10': 84.9, 'humidity': 28.01, 'temperature': 33.145, 'co2_ppm': 1365, 'feel': 'stuffy'}
>>> lamp.latest("room/presence")
{'someone': False, 'nobody_s': 4090}
```

Nobody has been at this desk for 4,090 seconds. `latest` gives `None` for a topic that keeps no
value and says nothing within a second.

### 3 Listen

```pycon
>>> from itertools import islice
>>> for presence in islice(lamp.listen("room/presence"), 3):
...     print(presence)
...
{'someone': False, 'nobody_s': 4090}
{'someone': False, 'nobody_s': 4091}
{'someone': False, 'nobody_s': 4092}
```

The kept value comes first, then one message a second. `lamp.listen` goes on until you stop it
(`Ctrl+C`, or `break`); `islice` stops it after three.

### 4 A fast topic

```pycon
>>> joints = next(lamp.listen("body/joint_states"))
>>> joints["name"]
['base_yaw', 'shoulder', 'elbow', 'head_roll', 'head_pitch']
>>> [round(radians, 2) for radians in joints["position"]]
[-0.02, 0.0, -0.0, -0.01, -0.2]
```

Where each joint is, in radians, about twelve times a second. In Mirror, the 3D lamp is drawn
from this topic.

## Summary

`lamp.topics()` lists the topics, `lamp.latest()` reads a kept value, and `lamp.listen()` gives
each message as it comes.

## Next steps

[3. Services: say and nod](03-services.md).
