"""The Store, from the kit: check an app, pack it, and submit it for review, by the rules and in the
words of the SDK's `lamp app check|pack|submit` (os/sdk/python, lampos.app and lampos.store).

    from pai import store

    report = store.check("my-app")          # .ok, .errors, .warnings: nothing leaves this computer
    package = store.pack("my-app")          # the Store's unsigned tar: .data, .sha256, .name, .version
    store.Store.signed_in().submit(package.data, filename=f"{package.name}-{package.version}.tar")

`pai app check|pack|submit` and `pai login|logout` are these from a terminal. The sign-in is kept
where the SDK keeps it ($PAI_HOME, the older $LAMPOS_HOME, or ~/.config/lampos/store.json, 0600), so one sign-in serves
both. Nothing here talks to a robot.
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
