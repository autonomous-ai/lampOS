# Can I ship today?

**To your own lamp, yes. To the Skills Store for other people, not as an outside developer yet.**

The Store is closed to you because sending an app needs an Autonomous account, and there is no
sign-up for outside developers yet (these tools cannot make one).

| Step | Command | Today |
|---|---|---|
| Check it | `lm app check my-app` | Works: no account, no lamp, no network. |
| Pack it | `lm app pack my-app` | Works the same way: writes `my-app-1.0.0.tar`, unsigned. |
| Run it on your own lamp | `lamp app push my-app` | No account. Needs the [SDK](../sdk/python/README.md#install) (its command is `lamp`), developer access turned on in the phone app and a pairing with `skills`. Still marked in development. With no lamp, [`lamp fake`](../sdk/python/README.md#try-it-with-the-fake-lamp-no-lamp-needed) takes the push and answers `pushed, running`, but only keeps the package: it never runs your code. `lm sim` and the virtual lamp take no app push. |
| Send it to the Store | `lm app submit my-app` | Needs an Autonomous account (see above). |
| List it for everyone | `lamp app request-public ID` | After a submitted app passes review; staff decide. |

**A program or an app?** Both are Python, with different libraries:

- A **program** uses this guide's kit (`import lamp`). With no lamp, run it against `lm sim`; `lm deploy`
  puts it on a lamp.
- An **app** (below) uses the [SDK](../sdk/python/README.md#install) (`from lampos import Lamp`). On a lamp
  it has its own `src/`, the SDK and Python's standard library, so `import lamp` fails there, and
  `lm app check` does not say so. `lm sim` runs no app: try yours [on the SDK's fake lamp](#try-it-with-no-lamp).

Not sure why some commands start with `lm` and others with `lamp`? See [which tool when](README.md#which-tool-when).

## Your app's folder

An app is a program packaged to run on the lamp by itself: a folder with `app.json` and `src/`. This
is the smallest `app.json` the check takes, in a folder `my-app` beside `src/my_app.py`:

```json
{"version": "1.0.0", "title": "My app", "runtime": {"name": "python3", "entry": "my_app"},
 "grants": ["body"], "triggers": [], "min_build": 15672}
```

An app connects with `Lamp.connect_app()`, not `Lamp.connect()`: it has no pairing. This
`src/my_app.py` greets once:

```python
import asyncio

from lampos import Lamp


async def main():
    async with await Lamp.connect_app() as lamp:
        await lamp.gesture("greeting")
        print("greeted")


asyncio.run(main())
```

<a id="try-it-with-no-lamp"></a>

**Try it with no lamp.** `lamp fake` serves paired programs, not apps, so start the fake from Python.
Save this as `try_app.py` beside `my-app`, and run `python try_app.py` where the SDK is installed:

```python
import asyncio
import os
import sys

from lampos.testing import FakeLamp


async def main():
    async with FakeLamp(app=True, app_name="my-app", app_grants=("body",)) as fake:
        env = dict(os.environ, LAMP_APP_SOCKET=fake.app_path)
        app = await asyncio.create_subprocess_exec(sys.executable, "my-app/src/my_app.py", env=env)
        await app.wait()
        print("the lamp was asked for:", fake.asked("gesture"))


asyncio.run(main())
```

It prints `greeted`, then `the lamp was asked for: [{'name': 'greeting'}]`.

**`app.json` and `lamp-skill.json`.** You write `app.json`. `pack` writes `lamp-skill.json` into the
`.tar` from it, adding `format`, `kind` and the list of files; never write or edit that one. Checking
a folder, the errors name `app.json`. Checking a packed `.tar`, or in an answer from the Store or the
lamp, `lamp-skill.json` means your `app.json` as it was packed: fix `app.json` and pack again.

**What `check` does not check.** It reads the package as the Store does. A Python file it cannot
parse is a warning; it does not judge what your code does (an `os.system` call passes; on the lamp
your app runs as its own unprivileged user). Nothing is `pip install`ed for your app: put the pure
Python code it needs in `src/`.

Every field and Store command is in the SDK's [Publish your app](../sdk/python/README.md#publish-your-app).
