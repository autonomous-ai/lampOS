"""Require the runner tools used by image tests without changing its packages."""

import shutil
import sys


REQUIRED_TOOLS = ("jq", "openssl", "mkfs.ext4", "debugfs", "e2fsck", "resize2fs")


def main():
    # The ext4 integration test skips on other platforms. CI must exercise it.
    if sys.platform != "linux":
        print("Image CI requires Linux for the ext4 integration test.", file=sys.stderr)
        return 1

    missing = []
    for tool in REQUIRED_TOOLS:
        path = shutil.which(tool)
        if path is None:
            missing.append(tool)
        else:
            print(f"Image test tool: {tool} -> {path}")
    if missing:
        print(
            "Image CI runner is missing required tools: " + ", ".join(missing)
            + ". Provision jq, openssl and e2fsprogs in the runner image; "
            "the tests must not skip or upgrade system packages during the job.",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
