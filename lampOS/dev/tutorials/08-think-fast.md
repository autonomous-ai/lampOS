# Ask the fast model

## Goal

Get a short text answer without speaking it.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

Think fast asks the lamp’s configured chat model. It is one request/answer, not a tool-running agent. Network and model latency vary; a topic loop should not wait on it for every sample.

The first-release helper uses the lamp’s character by default and adds your `system` instructions. For a plain model request such as a label or JSON response, pass `persona=False`. Neither mode speaks the returned text automatically.

## Before you start

Finish [Services](03-services.md). The lamp must have its fast model configured and available. An advertised service can still be unavailable. Automated verification uses a fake model.

The tested RC2 reported `no-fast-socket`; a later [RC3 run](VERIFICATION.md) with client 0.1.34 returned a nonempty answer in 1.18 seconds. That is one observation, not a latency guarantee. Ask the organizer to confirm readiness on the lamp you are using. Installing the laptop library alone does not create the lamp-side endpoint.

## Tasks

### 1. Prepare

Keep this first model answer as text in your terminal. There is no call to `voice/say` and no action tool in this example.

### 2. Run the program

Save this as `08-think-fast.py` in your working folder, then run `.venv/bin/python 08-think-fast.py` with the same Python environment. Copy the whole block, without the Markdown fence lines.

```python
import lamp

with lamp.connect(timeout=5):
    answer = lamp.think_fast(
        "Reply with the single word Hello.",
        system="Answer in plain text. Do not request tools or actions.",
        timeout=10,
    )
    if not isinstance(answer, str) or not answer.strip():
        raise RuntimeError("The model returned no text")
    print("Answer:", answer.strip())
```

### 3. Check the result

Expected output (device-dependent fields are shown in angle brackets):

```text
Answer: Hello
```

`Hello` is the requested answer, not a guaranteed model output. The fake bridge supplies exactly that fixture. A real model may answer differently; `ServiceError` can mean the lamp-side socket/provider is not ready, and `Timeout` means the host deadline expired. No speech is sent. The approximately one-second design goal is not a measured promise from this tutorial.

## Summary

You separated thinking from speaking and checked for an empty answer.

## Next steps

Continue with [think slow](09-think-slow.md).
