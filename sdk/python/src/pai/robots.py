"""Local robot selection. Discovery never changes the user's default."""

from __future__ import annotations

import ipaddress
import os
from pathlib import Path
import re
import socket
import tempfile
from typing import Any
from urllib.parse import urlsplit

from . import client
from .errors import NotConnected

_LABEL = re.compile(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?", re.I | re.ASCII)


def environment() -> str:
    return os.environ.get("ROBOT", "").strip()


def local_simulators(found: list[dict]) -> list[str]:
    """Distinct loopback addresses, newest registration first."""
    addresses = []
    for each in reversed(found):
        address = each["robot"]
        match = re.fullmatch(r"127\.0\.0\.1:([0-9]{1,5})", address)
        if match and 0 < int(match[1]) <= 65535 and address not in addresses:
            addresses.append(address)
    return addresses


def simulator() -> str:
    return _simulator_choice()[0]


def _simulator_choice() -> tuple[str, str]:
    from . import sim_background

    try:
        addresses = local_simulators(sim_background.running())
    except (sim_background.SimFailed, OSError):
        return "", ""
    if not addresses:
        return "", ""
    return addresses[0], "newest" if len(addresses) > 1 else "simulator"


def default() -> tuple[str, str]:
    """Select by environment, saved choice, then newest local simulator."""
    for value, source in ((environment, "environment"), (selected, "saved")):
        target = value()
        if target:
            return target, source
    return _simulator_choice()


def _file() -> Path:
    home = os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config"
    return Path(home) / "pai" / "robot"


def selected() -> str:
    try:
        target = _file().read_text(encoding="utf-8").strip()
    except FileNotFoundError:
        return ""
    except OSError as error:
        raise ValueError(f"cannot read the selected robot: {error}") from error
    if not target:
        raise ValueError("empty robot selection; run pai use --clear")
    return target


def save(target: str | None) -> None:
    path = _file()
    try:
        if target is None:
            path.unlink(missing_ok=True)
            return
        path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False, mode="w", encoding="utf-8") as out:
            temporary = Path(out.name)
            try:
                out.write(target + "\n")
                out.close()
                temporary.replace(path)
            finally:
                temporary.unlink(missing_ok=True)
    except OSError as error:
        raise ValueError(f"cannot save robot selection: {error}") from error


def local(target: str) -> str:
    """A bare local device label is shorthand for its mDNS name. Keep URLs and IPs intact."""
    host, sep, port = target.strip().partition(":")
    if _LABEL.fullmatch(host) and host.lower() != "localhost" and not host.isdecimal() and (not sep or port.isdecimal()):
        return host + ".local" + sep + port
    return target.strip()


def kind(info: dict[str, Any]) -> str:
    metadata = info.get("metadata")
    value = metadata.get("robot_kind") if isinstance(metadata, dict) else None
    if isinstance(value, str) and re.fullmatch(r"[a-zA-Z0-9_-]{1,64}", value):
        return value
    return "unknown"


def identify(target: str) -> str:
    with client.connect(target, timeout=3) as connection:
        info = connection.server_info
        if info.get("name") not in ("lamp-bridge", client.SIMULATED_BRIDGE):
            raise NotConnected(f"{target} did not identify itself as a robot bridge")
        return kind(info)


def choose(name: str) -> tuple[str, str]:
    target = local(name)
    if not target or any(c.isspace() or c in "/?#@" for c in target):
        raise ValueError("use a robot name or address with an optional port")
    parts = urlsplit(client._url(target, client.DEFAULT_PORT))
    host = parts.hostname or ""
    try:
        ipaddress.ip_address(host)
    except ValueError:
        if not all(_LABEL.fullmatch(part) for part in host.split(".")):
            raise ValueError("invalid robot name") from None
        try:
            entries = socket.getaddrinfo(host, parts.port, type=socket.SOCK_STREAM)
        except OSError as error:
            raise NotConnected(f"cannot resolve {host}: {error}") from error
        if len({entry[4][0] for entry in entries}) > 1:
            raise ValueError(f"{host} has multiple addresses; select one explicitly")
    profile = identify(target)
    save(target)
    return target, profile
