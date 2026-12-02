"""lampkit: develop for your lamp from your laptop, like ROS.

    import lampkit

    with lampkit.connect("lamp-xxxx.local") as lamp:      # the lamp's bridge, ws://<lamp>:8765
        lamp.topics()                                 # [{"topic": ..., "type": ...}, ...]
        lamp.services()                               # ["voice/say", ...]
        for presence in lamp.listen("room/presence"): # a blocking iterator of payload dicts
            ...
        lamp.subscribe("body/joint_states", print)    # or a function called with each message
        lamp.latest("air/state")                      # the kept value, or None
        lamp.publish("my/topic", {"x": 1})
        lamp.call("voice/say", {"text": "Hello"})     # {"outcome": "spoken"}
        lamp.think_fast("A warm one-line hello")      # the voice's chat model, about 1 s
        lamp.think_slow("Check tomorrow's weather", on_step=print)  # the lamp's agent

The bridge speaks Foxglove's WebSocket protocol v1 with JSON payloads.
"""

from .client import DEFAULT_PORT, Lamp, Listener, Subscription, connect
from .errors import LampError, NotConnected, ServiceError, Timeout, UnknownService, UnknownTopic

__version__ = "0.1.0"

__all__ = [
    "DEFAULT_PORT",
    "Lamp",
    "LampError",
    "Listener",
    "NotConnected",
    "ServiceError",
    "Subscription",
    "Timeout",
    "UnknownService",
    "UnknownTopic",
    "connect",
]
