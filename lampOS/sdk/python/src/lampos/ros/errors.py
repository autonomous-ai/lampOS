"""What can go wrong talking to a lamp. Every error is a LampError (ours: `lampos.errors.LampError`, so one `except`
catches the door's refusals and the kit-style ones), and also Python's own kind where the kit said so."""

from ..errors import LampError


class _Plain:
    """The kit's errors say their words as they are; the door's say `code: why`."""

    def __str__(self) -> str:
        return self.why  # type: ignore[attr-defined]


class NotConnected(_Plain, LampError, ConnectionError):
    """The lamp's door could not be reached, or the connection to it ended."""

    code = "not_connected"


class Timeout(_Plain, LampError, TimeoutError):
    """The lamp did not answer in time."""

    code = "timeout"


class UnknownTopic(_Plain, LampError, LookupError):
    """No topic of that name on the lamp (lamp.topics() lists them)."""

    code = "unknown_topic"


class UnknownService(_Plain, LampError, LookupError):
    """No service of that name on the lamp (lamp.services() lists them)."""

    code = "unknown_service"


class ServiceError(_Plain, LampError):
    """The lamp could not carry out a call: the door's serviceCallFailure, or a task that failed."""

    code = "service_error"


# A traceback names them as they are used: lamp.UnknownTopic, not lamp.errors.UnknownTopic.
for _error in (NotConnected, Timeout, UnknownTopic, UnknownService, ServiceError):
    _error.__module__ = "lampos.ros"
del _error
