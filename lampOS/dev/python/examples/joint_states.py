"""Print where the lamp's five joints are, in radians, for ten seconds.

    python joint_states.py lamp-xxxx.local      (or set LAMP=lamp-xxxx.local)
"""

import sys
import time

import lamp


def show(joints: dict) -> None:  # lamp_msgs/JointState: name, position, velocity, effort, commanded
    print("  ".join(f"{name} {position:+.2f}" for name, position in zip(joints["name"], joints["position"])), flush=True)


def main(address: str | None = None, seconds: float = 10) -> None:
    with lamp.connect(address):
        lamp.subscribe("body/joint_states", show)
        time.sleep(seconds)


if __name__ == "__main__":
    lamp.run(lambda: main(sys.argv[1] if len(sys.argv) > 1 else None))  # Ctrl-C ends it quietly
