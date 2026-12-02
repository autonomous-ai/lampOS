<!-- checked: fake -->
# 4. Publish your own topic

**Goal:** Put your own messages on the lamp's bus and read them back, as its own programs do.

**Time:** 10 minutes

## Background

Publishing is how a program tells the others: the eyes publish `room/presence`, the body
`body/joint_states`. Your messages go on the lamp's bus the same way, under any name, and
everything that listens can read them: your Python, another laptop, Mirror.

Names of your own, such as `my/...`, are safe to try. The lamp's own topics are not: a message on
one of them changes what the lamp does.

## Prerequisites

[3. Services: say and nod](03-services.md).

## Tasks

### 1 Publish

```pycon
>>> import lamp, time
>>> lamp.connect("lamp-xxxx.local")
<lamp.Lamp ws://lamp-xxxx.local:8765 open>
>>> lamp.publish("my/hello", {"text": "hi", "n": 0})
>>> time.sleep(2)
>>> {"topic": "my/hello", "type": "json"} in lamp.topics()
True
```

The bridge finds a new topic on the bus within two seconds and lists it with the others. Mirror
shows it in its topic list, with its value.

### 2 Listen to it

```pycon
>>> hello = lamp.listen("my/hello", timeout=5)
>>> lamp.publish("my/hello", {"text": "hi again", "n": 1})
>>> next(hello)
{'text': 'hi again', 'n': 1}
>>> hello.close()
```

Your message went to the lamp and came back, as it reaches every program listening there: a
second laptop's Python hears it the same way, and Mirror shows it as it comes.

## Summary

`lamp.publish(topic, message)` puts a dict on the lamp's bus, where every listener reads it.

## Next steps

[5. Your first reflex: presence → nod](05-reflex.md).
