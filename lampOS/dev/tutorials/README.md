# Learn to build with your lamp

For Part 1, follow the [start page’s setup](../README.md#1-set-up).
For Part 2, begin with [Python lesson 1](01-connect.md), which includes setup.
Both tracks need a compatible lamp with Connect SDK enabled and its bridge ready in Mirror.

## Part 1 — The lm command

1. [At a glance](cli/01-at-a-glance.md) — Find your lamp and check the connection.
2. [Read topics](cli/02-topics.md) — Inspect the lamp’s streams and current values.
3. [Call services](cli/03-services.md) — Send a request and read its reply.
4. [Publish your own topic](cli/04-your-topic.md) — Send JSON on your own topic.
5. [Move and light](cli/05-move-and-light.md) — Try a small motion and change the saved light colour.
6. [Think fast](cli/06-think-fast.md) — Ask the chat model for one quick line.
7. [Think slow](cli/07-think-slow.md) — Follow an agent task; see which agents a lamp can use.
8. [Explore in Mirror](cli/08-mirror.md) — See the lamp, its topics and services in the browser.

## Part 2 — Python

Use one folder and `.venv` for all nine lessons; [lesson 1](01-connect.md) sets them up.
Save each complete Python block under its given filename and run it with `.venv/bin/python`.

1. [Connect and open Mirror](01-connect.md) — Open a connection and inspect its inventory.
2. [See and listen to topics](02-topics.md) — Read three joint samples and a latest value.
3. [Say one word and request one nod](03-services.md) — Distinguish playback outcome from delivery.
4. [Publish your own topic](04-publish.md) — Read back your JSON with a fresh nonce.
5. [Your first reflex](05-reflex.md) — Request one nod after an empty-to-occupied transition.
6. [Make a small custom move](06-move.md) — Send three poses and wait for the body’s completion report.
7. [Read camera and microphone data](07-camera-and-mic.md) — Inspect JPEG/PCM metadata without recording.
8. [Ask the fast model](08-think-fast.md) — Get text without speaking it.
9. [Follow a slow task](09-think-slow.md) — Follow optional progress to a final answer.

Use a lamp you may operate, with clear space. Keep privacy settings unchanged.
If a request fails, stop and check it; do not automatically repeat speech, motion or tasks.

[Verification](VERIFICATION.md) records fixture and device results with their limits;
it does not qualify every step on your current build. For more programs, see the
[cookbook](../examples/README.md). Deployment and generated reference ship in the first
release; the skills framework and simulator come later.
