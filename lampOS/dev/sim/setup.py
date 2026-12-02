"""Include Mirror from the same checkout when building a distributable wheel."""

from pathlib import Path
from shutil import copytree

from setuptools import setup
from setuptools.command.build_py import build_py


class BuildWithMirror(build_py):
    def run(self):
        super().run()
        mirror = Path(__file__).resolve().parent.parent / "mirror" / "dist"
        if (mirror / "index.html").is_file():
            copytree(mirror, Path(self.build_lib) / "lamp_kit_sim" / "mirror", dirs_exist_ok=True)


setup(cmdclass={"build_py": BuildWithMirror})
