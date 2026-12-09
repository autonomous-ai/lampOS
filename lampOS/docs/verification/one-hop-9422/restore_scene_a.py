"""Render the original twenty synthetic scene-A WAVs on the holder's Mac."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import wave

HERE = Path(__file__).resolve().parent
ORIGINAL = "a45483430bf145971137a74f0d9c723a4d0255a8e26a81e2758c79efec145607"
RENDERER = "164a723f1f1d9ffb22678bcab9f464235786dbb96e188e0cd26939b4ed5f0235"
SCENES = "b9620e0cdd49a3208193b2b08290a99afa2922c9a420c9828609000c7129ad32"


def checked(path, digest):
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("unexpected source digest")
    return raw


def restore(source, destination):
    plan = json.loads(checked(HERE / "direct-abba.json", ORIGINAL))
    scenes = {r["id"]: r for r in json.loads(checked(source / "scenes.json", SCENES))}
    checked(source / "fixtures.py", RENDERER)
    render = runpy.run_path(str(source / "fixtures.py"))["render"]
    clips = {}
    for row in plan[:20]:
        name = row["fixture"]
        scene = scenes[name]
        text, = scene["parts"]
        pcm = render(scene["voice"], text)
        if len(pcm) != 2 * row["samples"] or hashlib.sha256(pcm).hexdigest() != row["pcm_sha256"]:
            raise ValueError(f"render differs for {name}")
        clips[name] = pcm
    destination.mkdir(mode=0o700)
    for name, pcm in clips.items():
        with wave.open(str(destination / (name + ".wav")), "wb") as wav:
            wav.setparams((1, 2, 16000, 0, "NONE", ""))
            wav.writeframes(pcm)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixture_source", type=Path)
    parser.add_argument("new_output", type=Path)
    args = parser.parse_args()
    restore(args.fixture_source, args.new_output)
    print("20")
