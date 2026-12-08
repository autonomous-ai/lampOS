# Can I ship today?

**To your own lamp, yes. To the Skills Store for other people, not as an outside developer yet.**

The Store is closed to you because sending an app needs an Autonomous account, and there is no
sign-up for outside developers yet (these tools cannot make one).

| Step | Command | Today |
|---|---|---|
| Check it | `lm app check my-app` | Works: no account, no lamp, no network. |
| Pack it | `lm app pack my-app` | Works the same way: writes `my-app-1.0.0.tar`, unsigned. |
| Run it with no lamp | `lamp app run my-app` | No account. Runs your app here against the fake lamp with its grants, printing what it asks; no sandbox. Linux and macOS, with the [SDK](../sdk/python/README.md#install). |
| Run it on your own lamp | `lamp app push my-app` | No account. Needs the [SDK](../sdk/python/README.md#install) (its command is `lamp`), developer access turned on in the phone app and a pairing with `skills`. Still marked in development. With no lamp, [`lamp fake`](../sdk/python/README.md#try-it-with-the-fake-lamp-no-lamp-needed) takes the push and says `kept, not run (fake lamp)`: it keeps the package and never runs your code. `lm sim` and the virtual lamp take no app push. |
| Send it to the Store | `lm app submit my-app` | Needs an Autonomous account (see above). |
| List it for everyone | `lamp app request-public ID` | After a submitted app passes review; staff decide. |

To try your program with no lamp, run it against `lm sim` as an ordinary program.

Not sure why some commands start with `lm` and others with `lamp`? See [which tool when](README.md#which-tool-when).

## Your app's folder

An app is a program packaged to run on the lamp by itself: a folder with `app.json` and `src/`. Here
is a whole one, in a folder `my-app`: `app.json`,

```json
{"version": "1.0.0", "title": "My app", "runtime": {"name": "python3", "entry": "my_app"},
 "grants": ["bus", "look", "body"], "triggers": [], "min_build": 15672}
```

and `src/my_app.py`, which greets whoever comes to the desk:

```python
import lampos.ros as lamp


def main():
    lamp.connect_app()
    there = False
    with lamp.listen("room/presence") as messages:
        for presence in messages:
            if presence["someone"] and not there:
                lamp.gesture("greeting", source="skill:my-app", priority="skill")
                print("hello", flush=True)
            there = presence["someone"]


if __name__ == "__main__":
    lamp.run(main)
```

`lamp app run my-app` starts it here; type `room/presence {"someone": true}` to come to the desk.
`min_build` is the oldest lamp build the app runs on (the number before the `+` in the lamp's build):
an older lamp refuses to install it. `check` cannot know your lamp's number; it only warns about one
below 10000, which holds no lamp back. With no lamp to read it from, keep the sample's 15672 (a stable
build of 23 Nov).

**`app.json` and `lamp-skill.json`.** You write `app.json`. `pack` writes `lamp-skill.json` into the
`.tar` from it, adding `format`, `kind` and the list of files; never write or edit that one. Checking
a folder, the errors name `app.json`. Checking a packed `.tar`, or in an answer from the Store or the
lamp, `lamp-skill.json` means your `app.json` as it was packed: fix `app.json` and pack again.

**Programs and apps.** A program runs on your computer and uses the kit (`import lamp`). An app
runs on the lamp, which has `lampos` and not the kit: write `import lampos.ros as lamp`, then
`lamp.connect_app()`, and name `bus` in `grants`. `check` warns about an import the lamp does not
have, a call whose grant you did not name, and a topic or service the lamp gives no app: an app
hears less than a program does (no `ears/level`, for one).

**What `check` does not check.** It reads the package as the Store does. A Python file it cannot
parse is a warning; it does not judge what your code does (an `os.system` call passes; on the lamp
your app runs as its own unprivileged user). Nothing is `pip install`ed for your app: put the pure
Python code it needs in `src/`.

Every field and Store command is in the SDK's [Publish your app](../sdk/python/README.md#publish-your-app).
