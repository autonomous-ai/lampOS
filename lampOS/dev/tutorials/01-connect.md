<!-- checked: read-only -->
# 1. Connect, and open Mirror

**Goal:** See your lamp in Mirror, then connect to it from Python and see what it offers.

**Time:** 5 minutes

## Background

Everything your lamp does goes over its bus as **topics**: whether someone is at the desk, where
each joint is, how loud the room is. Its programs also offer **services**, such as saying a line.
The lamp's bridge, on port 8765, opens all of it to your laptop, the way ROS opens a robot to you.

**Mirror** is the bridge's own page: the lamp in 3D moving as the real one moves, its camera, its
microphone and every topic's live value. It is where you see what your code does.

## Prerequisites

- The lamp and your laptop on the same network, and the lamp's bridge on: it is on in developer
  mode (coming in the kit's unit; until then the first builder starts it).
- Python 3.10 or newer, and the library, in about a minute:
  `pip install "https://github.com/autonomous-ai/lampOS/archive/refs/heads/first/kit-python.zip#subdirectory=lampOS/dev/python"`
- On macOS, allow your terminal (or IDE) under System Settings → Privacy & Security → Local
  Network, or Python can't reach the lamp. The browser asks on its own.

These tutorials call the lamp `lamp-xxxx.local`: use your lamp's name, or its address.

## Tasks

### 1 Open Mirror

Open `http://lamp-xxxx.local:8765` in a browser. The lamp is drawn in 3D as it stands now: tilt its
head by hand, and the drawing follows. Keep Mirror open beside your Python as you go.

### 2 Connect from Python

Start Python (`python3`), and connect:

```pycon
>>> import lamp
>>> lamp.connect("lamp-xxxx.local")
<lamp.Lamp ws://lamp-xxxx.local:8765 open>
```

This first connection is the default one: `lamp.topics()`, `lamp.listen()`, `lamp.call()` and the
rest use it.

### 3 See what the lamp offers

```pycon
>>> len(lamp.topics())
118
>>> lamp.services()
['actions/call', 'actions/tools', 'body/gaze', 'body/mood', 'eyes/who', 'lamp/socket', 'memory/call', 'schedule/call', 'skills/call', 'skills/tools', 'tasks/call', 'think/fast', 'think/slow', 'voice/say']
```

Your lamp's numbers follow its version. The next tutorials go through the topics, then the
services.

### 4 Close

```pycon
>>> lamp.close()
```

In a script, `with lamp.connect("lamp-xxxx.local"):` closes it for you.

When it can't connect, `lamp.connect` raises `lamp.NotConnected` and says why. Check that the
laptop and the lamp share a network, that the bridge is on, and, on macOS, the Local Network
permission.

## Summary

The lamp's bridge opens its topics and services to your laptop. Mirror shows them, and
`lamp.connect` gives your Python the same view.

## Next steps

[2. Topics: see and listen](02-topics.md).
