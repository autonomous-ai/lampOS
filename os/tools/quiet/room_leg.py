"""Mac runner for #10792. See room-leg.md. Never writes device settings."""

import argparse
import ctypes as C
import hashlib
import json
import os
import re
import secrets
import select
import shlex
import signal
import subprocess
import sys
import tempfile
import threading
import time
import wave
from pathlib import Path

from room_watch import Invalid, require

HERE = Path(__file__).resolve().parent
SCENES = ("several-voices", "tv", "meeting")
FRAMES = 600 * 16000


def digest(data):
    return hashlib.sha256(data).hexdigest()


def excerpt(path):
    with wave.open(str(path), "rb") as source:
        require(source.getparams()[:3] == (1, 2, 16000), "need mono PCM16 at 16 kHz")
        pcm = source.readframes(FRAMES)
    require(len(pcm) == FRAMES * 2, "short scene")
    for i in range(0, len(pcm), 32000 * 10):
        require(any(pcm[i : i + 32000 * 10]), "silent block")
    return pcm


def prepare(args):
    rows = []
    args.folder.mkdir(mode=0o700)
    with wave.open(str(args.folder / "leg.wav"), "wb") as output:
        output.setparams((1, 2, 16000, 0, "NONE", ""))
        for scene, path in zip(SCENES, args.sources):
            data = excerpt(path)
            rows.append({"scene": scene, "seconds": 600, "pcm_sha256": digest(data)})
            output.writeframes(data)
    require(len({r["pcm_sha256"] for r in rows}) == 3, "duplicate scene")
    manifest = {
        "scenes": rows,
        "volume": args.volume,
        "reviewed_no_name": True,
        "wav_sha256": digest((args.folder / "leg.wav").read_bytes()),
    }
    raw = json.dumps(manifest, sort_keys=True, indent=2) + "\n"
    (args.folder / "manifest.json").write_text(raw)
    print(raw, "manifest sha256", digest(raw.encode()))


def verify(folder, pin):
    raw = (folder / "manifest.json").read_bytes()
    require(digest(raw) == pin, "changed manifest")
    plan = json.loads(raw)
    wav = (folder / "leg.wav").read_bytes()
    require(digest(wav) == plan["wav_sha256"], "changed audio")
    return plan, wav


def output_state(device_id):
    """CoreAudio output scope, main element only. Never infer from one channel."""
    audio = C.CDLL("/System/Library/Frameworks/CoreAudio.framework/CoreAudio")
    read = audio.AudioObjectGetPropertyData
    u32 = C.c_uint32
    read.argtypes = [u32, C.POINTER(u32), u32, C.c_void_p, C.POINTER(u32), C.c_void_p]
    read.restype = C.c_int32

    def value(selector, kind):
        address = (u32 * 3)(
            int.from_bytes(selector, "big"), int.from_bytes(b"outp", "big"), 0
        )
        result = kind()
        size = u32(C.sizeof(result))
        status = read(device_id, address, 0, None, C.byref(size), C.byref(result))
        require(status == 0 and size.value == C.sizeof(result), "speaker unavailable")
        return result.value

    return value(b"vmvc", C.c_float), value(b"mute", u32)


def speaker(volume):
    import speaker_device

    device = speaker_device.identity()
    level, mute = output_state(device["device_id"])
    require(abs(level - volume / 100) < 0.000001 and mute == 0, "speaker level or mute")
    require(speaker_device.identity() == device, "output changed")
    return device


def check_speaker(volume, device, failed, checked):
    try:
        while not failed.is_set():
            # A blocked read must never make an old sample look new.
            started = time.monotonic()
            require(speaker(volume) == device, "output changed")
            checked[0] = started
            failed.wait(2)
    except Exception:  # noqa: BLE001 - fail closed without exposing device details.
        failed.set()


def play(link, path, volume, device):
    player = None
    failed = threading.Event()
    started = last = time.monotonic()
    monitoring = False
    checked = [0]
    pending = b""
    sent = False
    try:
        while time.monotonic() - started < 2860:
            readable = select.select([link.stdout], [], [], 0.05)[0]
            now = time.monotonic()
            require(not failed.is_set(), "speaker changed")
            require(now - last < (1 if player else 25), "watch timeout")
            if not monitoring and now - started >= 890:
                threading.Thread(
                    target=check_speaker,
                    args=(volume, device, failed, checked),
                    daemon=True,
                ).start()
                monitoring = True
            if player:
                require(now - checked[0] < 5, "speaker probe stalled")
            if readable:
                packet = os.read(link.stdout.fileno(), 4096)
                require(packet, "watch disconnected")
                *lines, pending = (pending + packet).split(b"\n")
                require(len(pending) < 4096, "watch overflow")
                if not lines:
                    continue
                require(all(v == b"watch" for v in lines[:-1]), "watch backlog")
                line = lines[-1]
                require(line, "empty watch line")
                last = now
                if line == b"ready" and player is None:
                    require(
                        monitoring and now - checked[0] < 5, "no fresh speaker check"
                    )
                    begin = time.monotonic()
                    player = subprocess.Popen(
                        ["afplay", str(path)], stderr=subprocess.DEVNULL
                    )
                    print("Playing 30 minutes", flush=True)
                elif sent and line.startswith(b"{"):
                    result = json.loads(line)
                    require(
                        link.wait(timeout=5) == 0 and not failed.is_set(),
                        "watch failed",
                    )
                    require(speaker(volume) == device, "speaker changed")
                    return result
                elif line != b"watch":
                    raise Invalid(
                        line.decode()
                        if re.fullmatch(rb"[a-z-]+", line)
                        else "watch failed"
                    )
            if player and not sent:
                elapsed = now - begin
                require(elapsed < 1813, "playback overrun")
                if player.poll() is None:
                    require(elapsed < 1804, "player stalled")
                else:
                    require(
                        player.returncode == 0 and elapsed >= 1799.75, "short playback"
                    )
                    if elapsed >= 1800:
                        link.stdin.write(b"done\n")
                        sent = True
        raise Invalid("run timeout")
    finally:
        if player and player.poll() is None:
            player.kill()
            player.wait()
        failed.set()


def locked(args, booked):
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(130))
    require(0 <= time.time() - booked < 60, "slot expired")
    plan, wav = verify(args.folder, args.pin)
    sys.path.insert(0, str(HERE.parent / "experience-eval/kit-9199"))
    import speaker_state

    volume = plan["volume"]
    require(
        speaker_state.parse(speaker_state.invoke("get")) == ("STATE", volume, False),
        "speaker level or mute",
    )
    device = speaker(volume)
    ssh = shlex.split(
        os.getenv("PAI_SSH") or os.getenv("LAMP_SSH", "ssh -o BatchMode=yes -o ConnectTimeout=15")
    )
    ssh += shlex.split(os.getenv("PAI_SSH_OPTS") or os.getenv("LAMP_SSH_OPTS", ""))
    ssh.append((os.getenv("PAI_USER") or os.getenv("LAMP_USER", "orangepi")) + "@" + args.lamp + ".local")
    ssh.append(
        shlex.join(
            [
                "sudo",
                "-n",
                "python3",
                "-u",
                "-c",
                (HERE / "room_watch.py").read_text(),
                args.lamp,
                args.build,
            ]
        )
    )
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "leg.wav"
        path.write_bytes(wav)
        with subprocess.Popen(
            ssh,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            bufsize=0,
        ) as link:
            try:
                result = play(link, path, plan["volume"], device)
            finally:
                if link.poll() is None:
                    link.kill()
    print(
        json.dumps(dict(build=args.build, manifest=args.pin, **result), sort_keys=True)
    )
    return 0 if result["passed"] else 1


def main(booked=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(required=True, dest="mode")
    prep = sub.add_parser("prepare")
    prep.add_argument("folder", type=Path)
    prep.add_argument("sources", nargs=3, type=Path, help="several voices, TV, meeting")
    prep.add_argument("--volume", required=True, type=int)
    prep.add_argument("--reviewed-no-name", required=True, action="store_true")
    run = sub.add_parser("run")
    run.add_argument("folder", type=Path)
    run.add_argument("pin")
    run.add_argument("lamp")
    run.add_argument("build")
    run.add_argument("--booked", required=True, action="store_true")
    args = parser.parse_args()
    if args.mode == "prepare":
        require(1 <= args.volume <= 100, "invalid volume")
        return prepare(args)
    require(
        re.fullmatch("lamp-[0-9a-f]{4}", args.lamp) and args.build.isdecimal(),
        "bad target",
    )
    if booked is not None:
        return locked(args, booked)
    verify(args.folder, args.pin)
    child = f"import sys; sys.path.insert(0, {str(HERE)!r}); import room_leg; room_leg.entry({time.time()})"
    lock = str(HERE.parent / "lamp-lock.sh")
    os.execv(
        lock,
        [
            lock,
            args.lamp,
            "run",
            "quiet",
            secrets.token_hex(8),
            "10792 room talk",
            "--",
            sys.executable,
            "-I",
            "-B",
            "-c",
            child,
            *sys.argv[1:],
        ],
    )


def entry(booked=None):
    try:
        sys.exit(main(booked))
    except Invalid as error:
        print("VOID " + str(error), file=sys.stderr)
        sys.exit(2)
    except Exception:  # noqa: BLE001 - fail closed without exposing device details.
        print("VOID unavailable input, speaker or monitor", file=sys.stderr)
        sys.exit(2)


if __name__ == "__main__":
    entry()
