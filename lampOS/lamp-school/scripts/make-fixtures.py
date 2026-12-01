"""What lampOS's own checks answer, written down for this project's tests to hold its port to (tests/fixtures/hal.json).

Runs hal/drivers/motors/recording_stability.py and recording_timing.py themselves, loaded as files so that nothing
else of HAL is started:  python3 scripts/make-fixtures.py [path/to/lampOS]
"""
import csv
import importlib.util
import json
import os
import random
import sys
import types
from pathlib import Path

root = Path(__file__).resolve().parent.parent
lampos = Path(sys.argv[1] if len(sys.argv) > 1 else root.parent / "lampOS").resolve()
motors = lampos / "hal" / "drivers" / "motors"


def load(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


# (the packages above the two files, empty: their own __init__ would start the servo drivers)
for package in ("hal", "hal.drivers", "hal.drivers.motors"):
    sys.modules.setdefault(package, types.ModuleType(package))
stability = load("hal.drivers.motors.recording_stability", motors / "recording_stability.py")
os.environ["HAL_SERVO_MAX_DPS"] = "120"      # SAFETY.md motion.max_speed, which HAL's policy caps the servo's 250 to
timing = load("hal.drivers.motors.recording_timing", motors / "recording_timing.py")

geometry = stability.parse_urdf((lampos / "robots" / "lamp" / "urdf" / "lamp.urdf").read_text())
JOINTS = ["base_yaw", "base_pitch", "elbow_pitch", "wrist_pitch", "wrist_roll"]
LIMITS = {"base_yaw": (-105, 105), "base_pitch": (-2, 67), "elbow_pitch": (-11, 77), "wrist_pitch": (-89, 57), "wrist_roll": (-60, 60)}


def frame(pose):
    return {f"{joint}.pos": value for joint, value in zip(JOINTS, pose)}


random.seed(7)
poses = [[0, 0, 0, 0, 0], [-2.4, 29.8, 27.1, -26.3, 8.2], [0, 25, 43, 30, 10], [88.36, 2.62, 35.5, 52.07, 10.06], [0, 67, -11, 57, 60], [-105, -2, 77, -89, -60]]
poses += [[round(random.uniform(*LIMITS[joint]), 2) for joint in JOINTS] for _ in range(60)]
cog = [dict(pose=pose, xy=list(stability.cog_xy_mm(frame(pose), geometry)), mm=stability.cog_offset_mm(frame(pose), geometry)) for pose in poses]

recordings = {}
for path in sorted((lampos / "hal" / "recordings").glob("*.csv")):
    with path.open() as f:
        rows = list(csv.DictReader(f))
    times = [float(row["timestamp"]) for row in rows]
    frames = [{key: float(value) for key, value in row.items() if key != "timestamp"} for row in rows]
    index, worst, _ = stability.worst_frame(frames, geometry)
    played = timing.resample_recording(times, frames, path.stem, 30.0)
    recordings[path.stem] = dict(worst=worst, worst_index=index, played=len(played),
                                 stretched=timing.stretch_timeline(times, frames)[-1] - times[0],
                                 first=[played[0][f"{joint}.pos"] for joint in JOINTS],
                                 middle=[played[len(played) // 2][f"{joint}.pos"] for joint in JOINTS],
                                 last=[played[-1][f"{joint}.pos"] for joint in JOINTS])

out = root / "tests" / "fixtures" / "hal.json"
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps(dict(max_dps=timing.effective_max_dps(None), cog=cog, recordings=recordings), indent=1))
print(f"{len(cog)} poses, {len(recordings)} recordings -> {out}")
print("leans furthest:", max(recordings.items(), key=lambda item: item[1]["worst"])[0], round(max(r["worst"] for r in recordings.values()), 2), "mm")
