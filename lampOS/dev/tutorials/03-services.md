<!-- checked: fake -->
# 3. Services: say and nod

**Goal:** Call the lamp's services to make it say a line and nod, and see what its body did.

**Time:** 10 minutes

## Background

A service is a call and its answer, like a function on the lamp: you send a request, the lamp's
program does it, and its answer comes back. `voice/say` says a line; `body/mood` asks the body for
a gesture. Topics tell you what happens; services make something happen.

## Prerequisites

[2. Topics: see and listen](02-topics.md). The lamp will speak and move: do this at the lamp.

## Tasks

### 1 Say a line

```pycon
>>> import lamp
>>> lamp.connect("lamp-xxxx.local")
<lamp.Lamp ws://lamp-xxxx.local:8765 open>
>>> lamp.call("voice/say", {"text": "Hello! I'm your lamp."})
{'outcome': 'spoken'}
```

The call returns once the line is said, and its answer is the say's outcome: `spoken`, or else
`dropped`, `refused` or `muted`, with `why` (the lamp is talking with someone, say).

### 2 Nod

```pycon
>>> lamp.call("body/mood", {"gesture": "nod"})
{'sent': True}
```

`{'sent': True}` says the body has the ask. Other gestures: `headshake`, `greeting`, `laugh`,
`shy`, `stretching`, `happy`, `curious`, `surprised`, `sleepy`, and dances such as `dance_chill`.

### 3 See what the body did

The body says on `body/gesture` when a gesture begins and ends, or why it dropped one. Listen
first, then ask:

```pycon
>>> gestures = lamp.listen("body/gesture")
>>> lamp.call("body/mood", {"gesture": "nod"})
{'sent': True}
>>> next(gestures)
{'name': 'nod', 'state': 'began'}
>>> next(gestures)
{'name': 'nod', 'state': 'over'}
>>> gestures.close()
```

A gesture the body can't play now, while it is folded or busy with a person, comes as `dropped`,
with `why`. The body's own small moves at rest show here too.

### 4 A wrong name

```pycon
>>> lamp.call("voice/sya", {"text": "Hi"})
Traceback (most recent call last):
  ...
lamp.UnknownService: no service 'voice/sya' on this lamp; did you mean 'voice/say'?
```

When the bridge itself can't carry a call out, because the program behind it isn't running, the
call raises `lamp.ServiceError` with why. Mirror's call box does the same as `lamp.call`: pick a
service, write its request, call.

## Summary

`lamp.call(service, request)` makes the lamp do something and returns its answer; topics such as
`body/gesture` tell you how it went.

## Next steps

[4. Publish your own topic](04-publish.md).
