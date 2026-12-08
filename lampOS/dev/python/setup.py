"""The build's one step past pyproject.toml: Mirror's built pages go into the wheel as lamp/mirror.

lm sim serves them, so `lm mirror` shows the simulated lamp in 3D with no repository clone. They come
from ../mirror/dist, built by Mirror's own tools, and are kept out of src/lamp: the lamp's bridge
builds src/lamp into every lamp, and serves Mirror on its own.
"""

import shutil
from pathlib import Path

from setuptools import setup
from setuptools.command.build_py import build_py

MIRROR = Path(__file__).resolve().parent.parent / "mirror" / "dist"


class build_py_with_mirror(build_py):
    def run(self) -> None:
        super().run()
        if not (MIRROR / "index.html").is_file():
            raise SystemExit(f"no Mirror build in {MIRROR}: build the wheel from a lampOS checkout")
        # Copied over what is there, so two builds of one checkout at once both finish; then what an
        # older Mirror build left is removed.
        target = Path(self.build_lib) / "lamp" / "mirror"
        shutil.copytree(MIRROR, target, ignore=shutil.ignore_patterns(".*"), dirs_exist_ok=True)
        kept = {path.relative_to(MIRROR) for path in MIRROR.rglob("*") if not path.name.startswith(".")}
        for path in sorted(target.rglob("*"), reverse=True):
            if path.relative_to(target) not in kept:
                path.unlink() if path.is_file() else path.rmdir()


setup(cmdclass={"build_py": build_py_with_mirror})
