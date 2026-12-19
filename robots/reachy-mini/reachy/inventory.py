"""Read-only pre-install snapshot. Run with the system Python via stdin."""
import http.client
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess


def command(*args):
    try:
        return subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                              env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"},
                              text=True, timeout=4, check=False).stdout.strip()
    except (OSError, UnicodeError, subprocess.TimeoutExpired):
        return None


def known(value, choices):
    return value if value in choices else None


def status(component):
    client = http.client.HTTPConnection("localhost", 8000, timeout=3)
    try:
        client.request("GET", f"/api/{component}/status")
        response = client.getresponse()
        if response.status == 200:
            data = json.loads(response.read(8193))
            if isinstance(data, dict):
                return data
    except (OSError, http.client.HTTPException, ValueError, RecursionError):
        pass
    finally:
        client.close()
    return {}


def pcm(tool):
    listing = command(tool, "-l")
    if not listing:
        return None
    return bool(re.search(r"^card \d+: Audio \[.*?\], device 0:", listing, re.M))


def inventory():
    try:
        version = Path("/etc/debian_version").read_text().strip()
    except (OSError, UnicodeError):
        version = ""
    try:
        free = shutil.disk_usage("/opt").free // (1024 * 1024)
    except OSError:
        free = None
    daemon = "reachy-mini-daemon.service"
    media = status("media")
    states = ("active", "inactive", "failed", "activating", "deactivating", "reloading")
    return {
        "debian": version if re.fullmatch(r"[0-9]{1,2}(\.[0-9]{1,2}){0,2}", version) else None,
        "architecture": known(command("dpkg", "--print-architecture"), ("arm64", "armhf", "amd64")),
        "opt_free_mib": free,
        "active": {unit: known(command("systemctl", "is-active", unit), states)
                   for unit in (daemon, "pai.target", "lampos.target")},
        "daemon_startup": known(command("systemctl", "is-enabled", daemon),
                                ("enabled", "disabled", "static", "masked", "enabled-runtime")),
        "tools": {name: shutil.which(name, path="/usr/bin:/bin") is not None
                  for name in ("tar", "zstd", "flock", "arecord", "aplay")},
        "venv": importlib.util.find_spec("venv") is not None,
        "ensurepip": importlib.util.find_spec("ensurepip") is not None,
        "rpicam_vid": os.access("/usr/bin/rpicam-vid", os.X_OK),
        "video_node_present": any(Path("/dev").glob("video[0-9]*")),
        "audio_card_device_zero": {"capture": pcm("arecord"), "playback": pcm("aplay")},
        "media": {key: media[key] if type(media.get(key)) is bool else None
                  for key in ("available", "released", "no_media")},
        "motor_mode": known(status("motors").get("mode"),
                            ("enabled", "disabled", "gravity_compensation")),
    }


if __name__ == "__main__":
    print(json.dumps(inventory(), indent=2, sort_keys=True))
