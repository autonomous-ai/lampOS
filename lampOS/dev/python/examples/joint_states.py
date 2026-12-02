"""Print where the lamp's five joints are, in radians, for ten seconds.

    python joint_states.py lamp-xxxx.local
"""

import sys
import time

import lampkit


def show(joints: dict) -> None:  # lamp_msgs/JointState: name, position, velocity, effort, commanded
    print("  ".join(f"{name} {position:+.2f}" for name, position in zip(joints["name"], joints["position"])))


def main(address: str, seconds: float = 10) -> None:
    with lampkit.connect(address) as lamp:
        lamp.subscribe("body/joint_states", show)
        time.sleep(seconds)


if __name__ == "__main__":
    main(sys.argv[1])
