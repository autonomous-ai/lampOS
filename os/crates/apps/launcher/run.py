# The apps' fixed launcher (#7415, piece 2): root's, shipped beside the helper,
# never in a package. `python3 -I` ignores the working folder and PYTHONPATH,
# so an app's own `src/` is not importable under it; this puts it on the path
# and runs the entry named in `entry.env` (the unit's EnvironmentFile).
#
# It refuses what the helper would have refused (a bad name or entry, or a
# module that is not there) with exit 78 (EX_CONFIG), which the unit lists in
# RestartPreventExitStatus= so a refused entry does not loop. A crash inside
# the app's own code is not a refusal: its exit is the app's.
#
# PAI_APPS_ROOT is for tests. The unit never sets it.
import importlib.util
import os
import re
import runpy
import sys

REFUSED = 78
NAME = re.compile(r"[a-z][a-z0-9-]{0,23}\Z")
PART = r"[a-z_][a-z0-9_]*"
ENTRY = re.compile(PART + r"(\." + PART + r"){0,7}\Z")


def refuse(why):
    print("pai-apps launcher: " + why, file=sys.stderr)
    sys.exit(REFUSED)


def setting(key, default):
    # Keep old callers for one release. An explicit empty value wins.
    return os.environ.get("PAI_" + key, os.environ.get("LAMP_" + key, default))


name = sys.argv[1] if len(sys.argv) > 1 else setting("APP_NAME", "")
entry = os.environ.get("ENTRY", "")
if not NAME.match(name):
    refuse("not an app name")
# The older names beside the PAI_ ones are a backup for apps built before the rename.
os.environ["PAI_APP_NAME"] = os.environ["LAMP_APP_NAME"] = name
os.environ["PAI_APP_SOCKET"] = os.environ["LAMP_APP_SOCKET"] = "/run/pai-apps/apps.sock"
if len(entry) > 128 or not ENTRY.match(entry):
    refuse("not an entry")

root = setting("APPS_ROOT", "/opt/pai/apps")
sys.path.insert(0, os.path.join(root, name, "current", "src"))
# The lamp's one copy of the SDK (lamp-update's, root's, read-only), after the
# app's own src; `python3 -I` ignores PYTHONPATH.
sdk = "/usr/local/lib/pai/sdk-python"
sys.path.append(sdk if os.path.isdir(sdk) else "/usr/local/lib/lampos/sdk-python")
sys.dont_write_bytecode = True

try:
    found = importlib.util.find_spec(entry)
except (ImportError, ValueError):
    found = None
if found is None:
    refuse("the entry is not in the app's src")

runpy.run_module(entry, run_name="__main__", alter_sys=True)
