"""The build's one step past pyproject.toml: Mirror's built pages go into the wheel as pai/mirror.

pai sim serves them, so `pai mirror` shows the simulated lamp in 3D with no repository clone. They come
from ../apps/mirror/dist, built by Mirror's own tools, and are kept out of src/pai: the lamp's bridge
builds src/pai into every lamp, and serves Mirror on its own.
"""

import shutil
from pathlib import Path

from setuptools import setup
from setuptools.command.build_py import build_py
from setuptools.command.sdist import sdist

HERE = Path(__file__).resolve().parent
SCENES = HERE / "scenes" if (HERE / "scenes").is_dir() else HERE.parent / "scenes"
MIRROR = HERE / "mirror-dist"
if not MIRROR.is_dir():
    MIRROR = HERE.parent / "apps" / "mirror" / "dist"


class sdist_with_mirror(sdist):
    """Make the published source self-contained, just like the checkout."""

    def make_release_tree(self, base_dir, files):
        super().make_release_tree(base_dir, files)
        shutil.copytree(SCENES, Path(base_dir) / "scenes")
        shutil.copytree(MIRROR, Path(base_dir) / "mirror-dist", ignore=shutil.ignore_patterns(".*"))


class build_py_with_mirror(build_py):
    def run(self) -> None:
        super().run()
        if not (MIRROR / "index.html").is_file():
            raise SystemExit(f"no Mirror build in {MIRROR}: build the wheel from a PhysicalAI checkout")
        # Copied over what is there, so two builds of one checkout at once both finish; then what an
        # older Mirror build left is removed.
        scenes = Path(self.build_lib) / "pai" / "scenes"
        scenes.mkdir(parents=True, exist_ok=True)
        for path in SCENES.glob("*.json"):
            shutil.copy2(path, scenes)
        for path in scenes.glob("*.json"):
            if not (SCENES / path.name).exists():
                path.unlink(missing_ok=True)
        target = Path(self.build_lib) / "pai" / "mirror"
        shutil.copytree(MIRROR, target, ignore=shutil.ignore_patterns(".*"), dirs_exist_ok=True)
        kept = {path.relative_to(MIRROR) for path in MIRROR.rglob("*") if not path.name.startswith(".")}
        for path in sorted(target.rglob("*"), reverse=True):
            if path.relative_to(target) not in kept:
                path.unlink() if path.is_file() else path.rmdir()


setup(cmdclass={"build_py": build_py_with_mirror, "sdist": sdist_with_mirror})
