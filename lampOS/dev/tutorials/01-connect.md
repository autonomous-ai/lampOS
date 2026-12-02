# Connect and open Mirror

## Goal

See your lamp in Mirror and make your first Python connection.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

Mirror is the lamp’s live dashboard. Python connects to the same bridge through `lampos-kit` 0.1.33. These are the first-release tools; no ROS installation, workspace build or lamp-specific command-line tool is needed for the lessons.

## Before you start

Python 3.10 or newer on macOS/Linux; a terminal; a browser; a lamp with its developer bridge already running. Installing the Python library does not start the bridge.

Use a compatible installed lamp build that supports the kit through **Connect SDK**. In the Autonomous app, open your lamp, tap `</>` (Advanced, or Developer on some versions), then **For developers → Connect SDK**, and turn it on. An authorized organizer can also enable the same setting with `sudo lamp-setup kit on` on the lamp; this is not a command to run on your laptop. Confirm that the bridge is ready in Mirror before continuing. For a shared lamp, get its ready-to-use address from the organizer; if the installed build does not support this setup, ask the organizer for a compatible build. The simulator is **COMING LATER**; these lessons require a lamp.

## Tasks

### 1. Look at Mirror first

Before writing code, open `http://lamp-xxxx.local:8765` in your browser. Replace the name with your lamp’s address. If you were given a local forwarded address, open that address instead. Expect **connected**, a **Lamp** view, **Camera**, **Topics**, **Publish**, and **Call a service**. Watch the joint values and topic updates. Do not move the lamp by hand to test the drawing.

Leave Publish/Call and the Sound **Listen** button alone for now. A blank camera or static model is not proof that the bridge is disconnected; check the connection label and topic list. If Mirror cannot connect, check the address and ask the organizer to confirm that the kit and bridge are running.

### 2. Make one environment and install once

Replace `lamp-xxxx.local` below with the name on your lamp’s label. In a terminal (macOS/Linux), make one working folder and run:

```sh
mkdir -p lamp-tutorials
cd lamp-tutorials
python3 --version
python3 -m venv .venv
.venv/bin/python -m pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.33/lampos_kit-0.1.33-py3-none-any.whl
.venv/bin/python -m pip check
export LAMP=lamp-xxxx.local
```

The version command must report Python 3.10 or later. The check should print `No broken requirements found.` Use `.venv/bin/python` for every tutorial: there is no activation or sourcing step. Replace the `LAMP` value with your lamp’s address. For a local forwarded address such as `127.0.0.1:18765`, use that same value for `LAMP`. A new terminal needs that `export` again, but not another install. Keep your tutorial files next to `.venv`.

Install the published 0.1.33 release wheel from GitHub using the command above. Its name to pip is `lampos-kit`; Python still uses `import lamp`, and the command is still `lm`. PyPI’s `lamp` is a different project. `.venv/bin/lm --version` shows your installed version. If the release wheel is not yet available, ask the organizer when the release will be ready.

For a forwarded address such as `127.0.0.1:18765`, use that address for Mirror and `LAMP`. The GitHub wheel URL stays the same. If `venv` is unavailable, install your distribution’s Python venv support; do not use `sudo pip`. No ROS package, workspace or build is involved.

On macOS, allow the terminal/IDE under System Settings → Privacy & Security → Local Network when prompted; the browser has its own permission. If Mirror connects but Python cannot, check this permission. If you were given a forwarded address, use it in both Mirror and `LAMP`. These pages do not create a tunnel or change privacy settings.

### 3. Run your first program

Save this as `01-connect.py` in your working folder, then run `.venv/bin/python 01-connect.py` with the same Python environment. Copy the whole block, without the Markdown fence lines.

```python
import lamp

with lamp.connect(timeout=5):
    print("Connected")
    print("Topics:", len(lamp.topics()))
    print("Services:", len(lamp.services()))
print("Closed")
```

### 4. Check the result

Expected output (device-dependent fields are shown in angle brackets):

```text
Connected
Topics: <topic count>
Services: <service count>
Closed
```

Topic and service counts vary with the running build. `Connected` means the bridge answered; it does not prove every sensor or service is working.

## Summary

You can open a connection, inspect its inventory and close it.

## Next steps

Continue with [topics](02-topics.md).
