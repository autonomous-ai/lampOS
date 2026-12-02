# Learn to build with your lamp

Open Mirror, read a topic, then make one small thing happen. These nine lessons
use one Python environment and one file per lesson. You do not need ROS, a new
command-line tool, a workspace or a build.

| Order | Lesson | What you get | Budget |
|---|---|---|---|
| 1 | [Connect and open Mirror](01-connect.md) | A visible lamp, then a Python connection | 8 min |
| 2 | [See and listen to topics](02-topics.md) | Three joint messages and a latest value | 5 min |
| 3 | [Say one word and request one nod](03-services.md) | A service request and its actual reply | 5 min |
| 4 | [Publish your own topic](04-publish.md) | Your own JSON, read back with a fresh nonce | 5 min |
| 5 | [Your first reflex](05-reflex.md) | One empty-to-occupied transition, one nod | 5 min |
| 6 | [Make a small custom move](06-move.md) | Three poses, in degrees from standing | 5 min |
| 7 | [Read camera and microphone data](07-camera-and-mic.md) | JPEG and PCM metadata, without recording | 5 min |
| 8 | [Ask the fast model](08-think-fast.md) | Text without automatically speaking it | 5 min |
| 9 | [Follow a slow task](09-think-slow.md) | Progress followed by a final answer | 5 min |

These are learning-time budgets, not measured novice completion times. Start at
1, keep the same folder and use `.venv/bin/python` throughout. A page’s complete
Python block becomes one file; the displayed output tells you what to check.
Values marked `<...>` vary. An error is a stopped step, not a cue to rerun a
speech, move or remote task automatically.

The developer bridge must already be running. Its automatic developer-mode
startup and the simulated lamp are integration prerequisites (#9419/#9435), not
steps that a Python install silently performs. Page 9 remains fake-only until
the slow service and client event contract are qualified. Page 8 requires the
lamp’s model socket/provider. Missing prerequisites are called out on their
pages rather than hidden behind a successful import.

Pages 1, 2 and 7 only read. The other pages can speak, move, create a topic, call
a model or create a remote task; use them on a holder-cleared developer lamp.
The tests for these effects run against the kit’s existing fake bridge. Mirror
lets you inspect replies and messages; a drawing or `sent: true` is not proof
of physical motion. Keep the lamp’s camera/microphone privacy controls as found.

Recording and replay come later. The [starter examples](https://github.com/autonomous-ai/lampOS/tree/third/kit-examples-9418/lampOS/dev/examples)
provide a bounded recorder once #9429 is integrated. Recording needs its own
permission and storage plan; replay goes onto demonstration topics, not live
sensor or actuator topics.

## Verify the pages

The tests extract and execute the exact Python block from each page. They reuse
`dev/python/tests/fake_bridge.py` and its fake agent, rather than introducing a
second wire implementation. From a checkout containing the kit, after installing
the library:

```sh
.venv/bin/python -m pip install pytest
.venv/bin/python -m pytest -q lampOS/dev/tutorials/tests
```

For a lamp holder’s read-only check:

```sh
.venv/bin/python lampOS/dev/tutorials/verify_readonly.py 127.0.0.1:18765 --report new-readonly-report.json
```

Use the holder’s address if different. This runner accepts only pages 1, 2 and
7, rejects service calls, publication, moves and model requests through both the
module and connection APIs, closes connections, and refuses an existing report.
Its report has page hashes, durations, and the pages’ metadata output. It neither
saves images/audio nor clicks Mirror controls. See [verification](VERIFICATION.md)
for actual results and unverified boundaries, and [what we learned from ROS](ROS-NOTES.md)
for the teaching decisions.
