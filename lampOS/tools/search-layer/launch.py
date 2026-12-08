"""Start the layer on one or more addresses in one process (one cache, breaker and Serper state).

SL_HOST:SL_PORT is always bound (both required, from the environment); SL_EXTRA_BINDS adds more,
e.g. "0.0.0.0:<old model port>" so the layer can take the model server's old port while the first
address stays an alias.
"""

from __future__ import annotations

import os
import socket

import uvicorn


def bound(host: str, port: int) -> socket.socket:
    s = socket.socket(socket.AF_INET6 if ":" in host else socket.AF_INET, socket.SOCK_STREAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind((host, port))
    s.set_inheritable(True)
    return s


def main() -> None:
    host, port = os.environ.get("SL_HOST", ""), os.environ.get("SL_PORT", "")
    if not host or not port:
        raise SystemExit("SL_HOST and SL_PORT must be set (see layer.env.example)")
    binds = [(host, int(port))]
    for item in filter(None, (x.strip() for x in os.environ.get("SL_EXTRA_BINDS", "").split(","))):
        host, _, port = item.rpartition(":")
        binds.append((host.strip("[]") or "0.0.0.0", int(port)))
    sockets = [bound(h, p) for h, p in binds]
    config = uvicorn.Config("server:app", loop="uvloop", http="httptools", access_log=False, log_level="warning")
    print("search layer on " + ", ".join(f"{h}:{p}" for h, p in binds), flush=True)
    uvicorn.Server(config).run(sockets=sockets)


if __name__ == "__main__":
    main()
