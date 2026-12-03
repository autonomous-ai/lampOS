"""What can go wrong talking to a lamp. Every error is a LampError, and also Python's own kind."""


class LampError(Exception):
    """Every error this library raises."""


class NotConnected(LampError, ConnectionError):
    """The lamp's bridge could not be reached, or the connection to it ended."""


class Timeout(LampError, TimeoutError):
    """The lamp did not answer in time."""


class UnknownTopic(LampError, LookupError):
    """No topic of that name on the lamp (lamp.topics() lists them)."""


class UnknownService(LampError, LookupError):
    """No service of that name on the lamp (lamp.services() lists them)."""


class ServiceError(LampError):
    """The lamp could not carry out a call: the bridge's serviceCallFailure, or a task that failed."""


class LampWarning(UserWarning):
    """Something a program should know that isn't an error, said with warnings.warn before it
    happens: an older lamp that will say a think slow answer aloud though it wasn't asked to."""


# A traceback names them as they are used: lamp.UnknownTopic, not lamp.errors.UnknownTopic.
for _error in (LampError, NotConnected, Timeout, UnknownTopic, UnknownService, ServiceError, LampWarning):
    _error.__module__ = "lamp"
del _error
