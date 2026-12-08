"""The Store, from the kit: check an app, pack it, and submit it for review, by the rules and in the
words of the SDK's `lamp app check|pack|submit` (lampOS/sdk/python, lampos.app and lampos.store).

    from lamp import store

    report = store.check("my-app")          # .ok, .errors, .warnings: nothing leaves this computer
    package = store.pack("my-app")          # the Store's unsigned tar: .data, .sha256, .name, .version
    store.Store.signed_in().submit(package.data, filename=f"{package.name}-{package.version}.tar")

`lm app check|pack|submit` and `lm login|logout` are these from a terminal. The sign-in is kept
where the SDK keeps it ($LAMPOS_HOME, or ~/.config/lampos/store.json, 0600), so one sign-in serves
both. Nothing here talks to a lamp.
"""

from __future__ import annotations

from .app import AppPackage, check, pack
from .client import Endpoints, Store, describe, endpoints, forget_token, save_token
from .errors import AppError, StoreError
from .skillcheck import Report

__all__ = [
    "AppError", "AppPackage", "Endpoints", "Report", "Store", "StoreError",
    "check", "describe", "endpoints", "forget_token", "pack", "save_token",
]
