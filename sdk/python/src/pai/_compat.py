"""Resolve installed names at protocol boundaries, never inside user messages."""

from ._bridge_names import TOPICS, TYPES

_LEGACY = {new: old for old, new in TOPICS.items()}
_LEGACY_TYPES = {new: old for old, new in TYPES.items()}


def current(name: str) -> str:
    return TOPICS.get(name, name)


def legacy(name: str) -> str:
    return _LEGACY.get(name, name)


def schema(name: str, *, old: bool = False) -> str:
    names = _LEGACY_TYPES if old else TYPES
    package, sep, message = name.partition("/")
    if sep and message and "/" not in message and package in names:
        return names[package] + sep + message
    return names.get(name, name) if sep else name
