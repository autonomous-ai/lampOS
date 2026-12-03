# Connect and open Mirror

## Background

Mirror shows the lamp’s live topics and services.
Python connects to the same bridge through `lampos-kit`.

## Before you start

Use Python 3.10+ on macOS/Linux, a browser, and a compatible lamp with its bridge running.
In the app, open your lamp → `</>` → **For developers → Connect SDK** and enable it.
An authorized organizer can enable the same setting with `sudo lamp-setup kit on` on the lamp.
Installing the library does not enable the bridge; ask the organizer if your build lacks it.

## 1. Open Mirror

Open `http://lamp-xxxx.local:8765`, replacing the name with your lamp’s label.
For a forwarded connection, use the supplied address instead.
Check **connected** and the topic list. Leave Publish, Call and Sound **Listen** alone.
A blank camera or static drawing alone does not mean the connection failed.

## 2. Make one environment and install once

In your terminal:

```sh
mkdir -p lamp-tutorials
cd lamp-tutorials
python3 --version
python3 -m venv .venv
```

Install with the one line in [the start page](../README.md#1-set-up), replacing
`pip` with `.venv/bin/python -m pip` to use this environment. Then run:

```sh
.venv/bin/python -m pip check
export LAMP=lamp-xxxx.local
```

Expect Python 3.10+ and `No broken requirements found.` Replace `LAMP` with your
lamp’s address; use a supplied forward such as `127.0.0.1:18765` for both LAMP and Mirror.
Keep lesson files beside `.venv`; use `.venv/bin/python` throughout, without activation.
A new terminal needs the export again, not another install.

The package is `lampos-kit`, imported as `lamp`; PyPI’s `lamp` is unrelated.
If `venv` is unavailable, install your distribution’s Python venv support; do not use `sudo pip`.
For macOS Local Network errors, follow the [start page’s setup](../README.md#1-set-up):
quit and reopen the terminal/IDE after allowing access. The browser has a separate permission.

## 3. Connect from Python

Save as `01-connect.py`; run `.venv/bin/python 01-connect.py`.

```python
import lamp

with lamp.connect(timeout=5):
    print("Connected")
    print("Topics:", len(lamp.topics()))
    print("Services:", len(lamp.services()))
print("Closed")
```

## Check

```text
Connected
Topics: <topic count>
Services: <service count>
Closed
```

Counts vary by build. `Connected` confirms the bridge answered, not that every sensor works.

Next → [See and listen to topics](02-topics.md)
