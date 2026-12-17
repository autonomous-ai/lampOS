# Can I ship today?

**To your own lamp, yes. To the Skills Store for other people, not as an outside developer yet.**

The Store is closed to you because sending an app needs an Autonomous account, and there is no
sign-up for outside developers yet (these tools cannot make one).

| Step | Command | Today |
|---|---|---|
| Check it | `pai app check my-app` | Works: no account, no lamp, no network. |
| Pack it | `pai app pack my-app` | Works the same way: writes `my-app-1.0.0.tar`, unsigned. |
| Run it on your own lamp | `lamp app push my-app` | No account. Needs the [paired helper](../../os/crates/tasks/script-helper/README.md#install) and a [paired computer](../../os/docs/guides/connect-your-computer.md) with the `skills` grant. Still marked in development. With no lamp, [`lamp fake`](../../os/crates/tasks/script-helper/README.md#try-it-with-the-fake-lamp-no-lamp-needed) takes the push and answers `pushed, running`, but only keeps the package: it never runs your code. `pai sim` and the virtual lamp take no app push. |
| Send it to the Store | `pai app submit my-app` | Needs an Autonomous account (see above). |
| List it for everyone | `lamp app request-public ID` | After a submitted app passes review; staff decide. |

**No app runs in the simulator.** `pai sim` runs programs (`import pai`), never apps, and `pai deploy` of an app's folder with no `main.py` is refused with that said. To try an app with no robot, use the `FakeLamp` file below; to run it, use a lamp.

**Program or app? Two libraries, for now.** A **program** uses `physical-ai-sdk` (`import pai`, from PyPI).
It runs from your computer against a real lamp, `pai sim` or the full virtual lamp, and
[`pai deploy`](cli.md#deploy--put-a-program-on-the-lamp) puts it on a real lamp or `pai sim`
(the full virtual lamp hosts no deployed programs). A program cannot go to the Store.
A **Store app** uses [`lampos`](../../os/crates/tasks/script-helper/README.md#install), installed from GitHub, not PyPI (step 1 below).
It runs on a real lamp and against `FakeLamp`, never on `pai sim` or the virtual lamp, and it cannot import `pai` on the robot,
even if `pai app check` passes. To publish to the Store today, write an app with `lampos`.
An app that uses the internet (a web API) asks for it with `"net": true` in its `app.json`.

## Run your app

An app is a program packaged to run on the lamp by itself. With no robot you run it against `FakeLamp`, a
stand-in lamp that records what the app asks of it. The simulator (`pai sim`) runs programs, not apps.

**1. The second install.** `pip install physical-ai-sdk` gives `pai`, not `lampos`, which an app imports
(`pip install lampos` from PyPI fails). Install it from GitHub into the same environment; it needs `git`:

```sh
pip install "git+https://github.com/autonomous-ai/physical-ai@main#subdirectory=os/crates/tasks/script-helper"
```

No `git` on the machine? Download the repository as a ZIP from GitHub, unpack it, and run
`pip install ./physical-ai-main/os/crates/tasks/script-helper` instead.

(The SDK's [Install](../../os/crates/tasks/script-helper/README.md#install) has the clone way and Python notes.)

**2. The app's folder**: `app.json` and `src/`. This is the smallest `app.json` the check takes, in a folder
`desk-greeter` beside `src/desk_greeter.py`; `grants` is what the app may use (`speak`, `light`, `body`, ...):

```json
{"version": "1.0.0", "title": "Desk greeter", "runtime": {"name": "python3", "entry": "desk_greeter"},
 "grants": ["speak", "light"], "triggers": [], "min_build": 15672}
```

`desk-greeter/src/desk_greeter.py` (an app uses `connect_app()`, not `connect()`):

```python
import asyncio

from lampos import Lamp


async def main():
    async with await Lamp.connect_app() as lamp:
        await lamp.light("warm", level=3)
        await lamp.say("Hi, I am at my desk.")


asyncio.run(main())
```

**3. Check it**: `pai app check desk-greeter` prints `desk-greeter: ok, an app (format 2)`.

**4. Run it against FakeLamp.** Save as `try_app.py` beside `desk-greeter`; `python try_app.py`:

```python
import asyncio
import os
import sys

from lampos.testing import FakeLamp


async def main():
    async with FakeLamp(app=True, app_name="desk-greeter", app_grants=("speak", "light")) as fake:
        env = dict(os.environ, PAI_APP_SOCKET=fake.app_path)
        app = await asyncio.create_subprocess_exec(sys.executable, "desk-greeter/src/desk_greeter.py", env=env)
        if await app.wait():
            raise SystemExit("The app failed")
        print("lit:", [(r["colour"], r["level"]) for r in fake.asked("light")])
        print("said:", [r["text"] for r in fake.asked("say")])


asyncio.run(main())
```

It prints `lit: [('warm', 3)]` and `said: ['Hi, I am at my desk.']`. A grant the app does not hold is refused,
so add what it needs to both `app.json` and `app_grants`. Then `pai app pack desk-greeter` writes the `.tar`.

**`app.json` and `lamp-skill.json`.** You write `app.json`. `pack` writes `lamp-skill.json` into the
`.tar` from it, adding `format`, `kind` and the list of files; never write or edit that one. Checking
a folder, the errors name `app.json`. Checking a packed `.tar`, or in an answer from the Store or the
lamp, `lamp-skill.json` means your `app.json` as it was packed: fix `app.json` and pack again.

**What `check` does not check.** It reads the package as the Store does. A Python file it cannot
parse is a warning; it does not judge what your code does (an `os.system` call passes; on the lamp
your app runs as its own unprivileged user). Nothing is `pip install`ed for your app: put the pure
Python code it needs in `src/`.

Every field and Store command is in the SDK's [Publish your app](../../os/crates/tasks/script-helper/README.md#publish-your-app).
