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

**Program or app?** A Python program uses `import pai`. Try [`pai deploy`](cli.md#deploy--put-a-program-on-the-lamp)
on your robot or on `pai sim`. The full virtual lamp bundle runs Physical Skills but does
not host deployed programs.
A Store app runs in a separate environment. It uses [`lampos`](../../os/crates/tasks/script-helper/README.md#install) and needs the app socket.

## Your app's folder

An app is a program packaged to run on the lamp by itself: a folder with `app.json` and `src/`. This
is the smallest `app.json` the check takes, in a folder `my-app` beside `src/my_app.py`:

```json
{"version": "1.0.0", "title": "My app", "runtime": {"name": "python3", "entry": "my_app"},
 "grants": ["body"], "triggers": [], "min_build": 15672}
```

`src/my_app.py` (an app uses `connect_app()`, not `connect()`):

```python
import asyncio

from lampos import Lamp


async def main():
    async with await Lamp.connect_app() as lamp:
        await lamp.gesture("greeting")
        print("greeted")


asyncio.run(main())
```

No lamp? Save as `try_app.py` beside `my-app`; `python try_app.py` (`lamp fake` runs no apps):

```python
import asyncio
import os
import sys

from lampos.testing import FakeLamp


async def main():
    async with FakeLamp(app=True, app_name="my-app", app_grants=("body",)) as fake:
        env = dict(os.environ, PAI_APP_SOCKET=fake.app_path)
        app = await asyncio.create_subprocess_exec(sys.executable, "my-app/src/my_app.py", env=env)
        if await app.wait():
            raise SystemExit("The app failed")
        print(fake.asked("gesture"))


asyncio.run(main())
```

It prints `greeted`, then `[{'name': 'greeting'}]`.

**`app.json` and `lamp-skill.json`.** You write `app.json`. `pack` writes `lamp-skill.json` into the
`.tar` from it, adding `format`, `kind` and the list of files; never write or edit that one. Checking
a folder, the errors name `app.json`. Checking a packed `.tar`, or in an answer from the Store or the
lamp, `lamp-skill.json` means your `app.json` as it was packed: fix `app.json` and pack again.

**What `check` does not check.** It reads the package as the Store does. A Python file it cannot
parse is a warning; it does not judge what your code does (an `os.system` call passes; on the lamp
your app runs as its own unprivileged user). Nothing is `pip install`ed for your app: put the pure
Python code it needs in `src/`.

Every field and Store command is in the SDK's [Publish your app](../../os/crates/tasks/script-helper/README.md#publish-your-app).
