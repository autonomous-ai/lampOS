"""What `lamp.api`'s entries are: a topic or a service by its name, over the library's own
calls, and what the reference says of it (`lamp.catalog()`)."""

from __future__ import annotations

from typing import Any

from ._catalog import catalog


class Topic:
    def __init__(self, name: str) -> None:
        self.name = name

    def __repr__(self) -> str:
        return f"Topic({self.name!r})"

    @property
    def info(self) -> dict[str, Any]:
        return catalog()["topics"][self.name]

    def latest(self, *args: Any, **kwargs: Any) -> Any:
        from . import latest

        return latest(self.name, *args, **kwargs)

    def listen(self, *args: Any, **kwargs: Any) -> Any:
        from . import listen

        return listen(self.name, *args, **kwargs)

    def publish(self, *args: Any, **kwargs: Any) -> Any:
        from . import publish

        return publish(self.name, *args, **kwargs)


class Service:
    def __init__(self, name: str) -> None:
        self.name = name

    def __repr__(self) -> str:
        return f"Service({self.name!r})"

    @property
    def info(self) -> dict[str, Any]:
        return catalog()["services"][self.name]

    def call(self, *args: Any, **kwargs: Any) -> Any:
        from . import call

        return call(self.name, *args, **kwargs)
