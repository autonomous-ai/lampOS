<!-- checked: fake -->
# 8. Think fast

**Goal:** Have the voice's own chat model write a line in about a second, then have the lamp say it.

**Time:** 5 minutes

## Background

Thinking fast is the chat model the lamp's voice talks with: a prompt in, a short text out, in
about a second. It runs through the lamp's own account, so your laptop needs no key of its own.

## Prerequisites

[3. Services: say and nod](03-services.md).

## Tasks

### 1 Ask

```pycon
>>> import lamp
>>> lamp.connect("lamp-xxxx.local")
<lamp.Lamp ws://lamp-xxxx.local:8765 open>
>>> lamp.think_fast("Greet someone who just sat down at their desk, in one short sentence.")
'Welcome back! Your desk missed you.'
```

The words are the model's own, so yours will differ.

### 2 Give it a part to play

```pycon
>>> line = lamp.think_fast("Greet someone who just sat down at their desk.", system="You are a warm desk lamp. Answer in one short sentence.")
>>> line
'Welcome back! Your desk missed you.'
```

### 3 Think, then say

```pycon
>>> lamp.call("voice/say", {"text": line})
{'outcome': 'spoken'}
```

## Summary

`lamp.think_fast(prompt, system=None)` returns the model's text: the `think/fast` service's
`{"text": ...}`.

## Next steps

[9. Think slow](09-think-slow.md).
