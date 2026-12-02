# Connect and open Mirror

## Goal

See your lamp in Mirror and make your first Python connection.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

Mirror is the lamp’s live dashboard. Python connects to the same bridge; no ROS installation, workspace build or lamp-specific command-line tool is needed.

## Before you start

Python 3.10 or newer on macOS/Linux; a terminal; a browser; a lamp whose holder has already started its developer bridge. Developer-mode installation is still #9419 work: these tutorials do not install or enable a bridge.

## Tasks

### 1. Look at Mirror first

Before writing code, open `http://lamp-xxxx.local:8765` in your browser. Replace the name with the holder’s lamp. For the existing Mac 2 tunnel, open `http://127.0.0.1:18765` instead. Expect **connected**, a **Lamp** view, **Camera**, **Topics**, **Publish**, and **Call a service**. Watch the joint values and topic updates. Do not move the lamp by hand to test the drawing.

Leave Publish/Call and the Sound **Listen** button alone for now. A blank camera or static model is not proof that the bridge is disconnected; check the connection label and topic list. If Mirror cannot connect, ask the holder to start the developer bridge. The automatic developer-mode start is still #9419 work; no Python change can replace it. The kit’s simulated lamp (#9435) can provide the same page when that integration is available.

### 2. Make one environment and install once

In a terminal (macOS/Linux), run:

```sh
python3 --version
python3 -m venv .venv
.venv/bin/python -m pip install "https://github.com/autonomous-ai/lampOS/archive/refs/heads/first/kit-python.zip#subdirectory=lampOS/dev/python"
.venv/bin/python -m pip check
export LAMP=lamp-xxxx.local
```

The first line must report Python 3.10 or later. The check should print `No broken requirements found.` Use `.venv/bin/python` for every tutorial: there is no activation or sourcing step. Replace the `LAMP` value with your lamp’s address. For the holder’s existing tunnel, use `export LAMP=127.0.0.1:18765`. A new terminal needs that `export` again, but not another install. Keep your tutorial files next to `.venv`.

The install follows the kit’s current library branch rather than a release pin. PyPI’s `lamp` is a different project. If `venv` is unavailable, install your distribution’s Python venv support; do not use `sudo pip`. No ROS package, workspace or build is involved.

On macOS, allow the terminal/IDE under System Settings → Privacy & Security → Local Network when prompted; the browser has its own permission. If Mirror connects but Python cannot, check this permission. An already-authorized holder-managed tunnel is another route; these tutorials do not create one or alter privacy controls.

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

Continue with [topics ](02-topics.md).
