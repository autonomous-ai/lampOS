# Learn to build with your lamp

Open Mirror, read a topic, then make one small thing happen. These nine lessons
use one Python environment and one file per lesson. Start with a terminal,
a browser and Python; the lessons walk you through the setup.

This path covers the **first release**: the developer bridge, Mirror and
`lampos-kit` 0.1.35, including topics, services, completion-aware moves and
gestures, temporary light, and think fast/slow. These lesson programs run on
your laptop. Deployment onto the lamp and the generated reference are also in
the first release; neither is a prerequisite for these lessons.
**COMING LATER:** the skills framework and simulator. These lessons require a lamp.

Install the 0.1.35 GitHub release wheel with the command in
[lesson 1](01-connect.md#2-make-one-environment-and-install-once), using the same
`.venv` for every lesson. The wheel must be published before that step can
succeed; if it is not available yet, ask the organizer when the release will
be ready. A forwarded lamp address changes `LAMP` and Mirror, not the wheel URL.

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

Use a compatible installed lamp build that supports the kit through the app's
**Connect SDK** setting: open your lamp → `</>` → **For developers → Connect SDK**,
and turn it on. An authorized organizer can enable the same setting with
`sudo lamp-setup kit on` on the lamp. Installing Python does not enable it.
Confirm that the developer bridge is ready in Mirror before starting; ask the
organizer if the installed build does not support this setup.
Page 8 needs a ready fast-model endpoint, and page 9 needs a ready slow-task
agent. A service appearing in Mirror is not enough to establish either.

Pages 1, 2 and 7 only read. The other pages can speak, move, create a topic, call
a model or create a remote task; use a lamp you can operate with clear space
around it. A drawing or `sent: true` is not proof of physical motion. Keep the
camera/microphone privacy settings as found.

The [verification record](VERIFICATION.md) separates local fixture checks from
lamp results. In one RC3 run with client 0.1.34, all nine Python programs passed
their own checks, including page 4's fresh readback and page 8's model answer.
Page 5 requested a nod after a reported presence transition, but that nod was
dropped as page 6 began; no human arrival was independently verified. The raw
delivery checks in pages 3 and 5 do not report completed motion. This run does
not qualify the documented 0.1.35 client, every browser step or physical outcome.

## Verify the pages

This optional check runs the exact Python examples against a local test bridge,
without speaking, moving a lamp or calling a real model. It needs a repository
checkout containing `lampOS/dev/tutorials` and `lampOS/dev/python`.

**Stay in the `lamp-tutorials` working folder from lesson 1**, next to your
`.venv` and lesson files. Do not change into the checkout. Replace the example
path below with the absolute path of that checkout; the quotes allow spaces:

```sh
export LAMP_SOURCE="/absolute/path/to/lampOS-checkout"
.venv/bin/python -m pip install pytest
LAMP_PYTHON_SOURCE="$LAMP_SOURCE/lampOS/dev/python" .venv/bin/python -m pytest -q "$LAMP_SOURCE/lampOS/dev/tutorials/tests"
```

The final line reports passed tests. An error locating `.venv/bin/python` means
you are outside the lesson folder; an error locating the tests means
`LAMP_SOURCE` does not point at the checkout's root.

To check the three read-only lessons against your connected lamp, stay in the
same folder and use the `LAMP` address you set in lesson 1:

```sh
.venv/bin/python "$LAMP_SOURCE/lampOS/dev/tutorials/verify_readonly.py" "$LAMP" --report new-readonly-report.json
```

This runner accepts only pages 1, 2 and 7, rejects service calls, publication,
moves and model requests, closes connections, and refuses an existing report.
It saves page hashes, durations and metadata; it does not save images/audio or
click Mirror controls. See [verification](VERIFICATION.md) for measured results
and remaining gaps.
