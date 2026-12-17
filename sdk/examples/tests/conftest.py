"""Use the kit's actual Python client and its existing Foxglove test server."""
import importlib.util
import os
from pathlib import Path
import sys

import pai
import pytest

EXAMPLES = Path(__file__).resolve().parents[1]
PYTHON_SOURCE = Path(os.environ.get("PAI_PYTHON_SOURCE", EXAMPLES.parent / "python"))
sys.path.insert(0, str(PYTHON_SOURCE / "tests"))
from fake_bridge import FakeBridge

sys.path.insert(0, str(Path(__file__).parent))
from program_lamp import fake, pytest_configure, run  # noqa: E402,F401


@pytest.fixture
def load():
    def example(name):
        spec = importlib.util.spec_from_file_location(name, EXAMPLES / f"{name}.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module
    return example


@pytest.fixture
def bridge(monkeypatch):
    server = FakeBridge()
    server.add_topic("body/gesture", kind="event")
    server.add_topic("room/presence", kept={"someone": False, "nobody_s": 30}, kind="latest")
    server.add_topic("body/joint_states", kept={"name": ["base_yaw"], "position": [0.0]}, kind="latest")
    real_connect = pai.connect
    monkeypatch.setattr(pai, "connect", lambda address=None: real_connect("127.0.0.1", server.port))
    yield server
    pai.close()
    server.close()
