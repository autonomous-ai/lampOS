"""python -m lamp: lampctl, where the lampctl command itself is not on the PATH (Windows, often)."""

import sys

from .cli import main

sys.exit(main())
