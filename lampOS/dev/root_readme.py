"""The repository's front page is the guide's start page, under the lamp's video.

README.md at the repository's root is made from lampOS/dev/README.md by this file, so the two
never drift: after changing the start page, run `python3 lampOS/dev/root_readme.py`. The guide's
own links are made relative to the root; its tests check the front page is what this makes.
"""
from __future__ import annotations

import re
from pathlib import Path

DEV = Path(__file__).resolve().parent
ROOT = DEV.parents[1]
# The banner: a GIF made from the lamp's video (f-banner.mp4, all 5.9 s, 1000 px, 18 fps). GitHub
# plays a GIF by itself; a video waits for a click.
GIF = "lampOS/dev/media/banner.gif"
LINK = re.compile(r"\]\((?!https?://|#|mailto:|/)([^)]+)\)")

INTRO = """# lampOS

lampOS is an operating system for robots with a living character. Its first
robot is a desk lamp that turns toward your voice and pauses to listen when
you interrupt. Reachy Mini and Unitree Go2-W are next.

[Try the lamp SDK](#set-up-5-minutes) · [Explore the repository](#repository-layout) · [Build and test](#build-and-test)
"""

ABOUT = """
## Repository layout

| Path | What lives here |
| --- | --- |
| [`lampOS/`](lampOS/) | The Rust workspace, runtime services, skills, [developer guide](lampOS/dev/README.md) and deployment files. |
| [`robots/`](robots/) | Hardware files and instructions for each robot. |
| [`goals/`](goals/Goals.md) | Product goals and the measurements used to track them. |
| [`scripts/imager/`](scripts/imager/) | The Orange Pi image builder. See the [installation guide](lampOS/docs/install.md). |

The planned robot format requires two files per robot.

- `robots/<id>/robot.toml` lists the parts, devices and limits that programs use.
- `robots/<id>/ROBOT.md` tells the brain who the robot is and how it behaves.
  It points to `robot.toml` for hardware details.

Read the [architecture](lampOS/docs/architecture.md) to follow a signal from
sensing to action. The [brain guide](lampOS/docs/brain.md) explains how the
robot makes decisions. The [joining guide](lampOS/docs/joining.md) covers
the team’s review and release process.

## Build and test

Install Rust with rustup. For native builds on Debian or Ubuntu, install
`build-essential`, `pkg-config`, `clang`, `libclang-dev` and `libasound2-dev`.
From the repository root, enter the workspace so rustup uses its
[pinned toolchain](lampOS/rust-toolchain.toml).

```sh
cd lampOS
cargo build --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

For a smaller first check, run `cargo test --locked -p lamp-body --lib` from
`lampOS/`. macOS can run the portable tests. Linux ARM64 and real hardware
are needed to verify device behavior.
"""


def build(guide: str) -> str:
    """The front page: the banner GIF, then the start page with its links made relative to the root."""
    body = LINK.sub(lambda match: f"](lampOS/dev/{match.group(1)})", guide)
    body = re.sub(r"^# ", "## ", body, count=1)
    return f"![The lamp, moving and lighting up]({GIF})\n\n{INTRO}\n{body.rstrip()}\n{ABOUT}"


if __name__ == "__main__":
    (ROOT / "README.md").write_text(build((DEV / "README.md").read_text()))
