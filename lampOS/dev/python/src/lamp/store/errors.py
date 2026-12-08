"""The Store's errors, as the SDK's (lampos.errors.LampError and lampos.store.StoreError) say them:
`code: why`, so `lm app` fails in the SDK's words."""

from __future__ import annotations

from ..errors import LampError


class AppError(LampError):
    """An app the check or the pack refused, or the Store refused: `code` is the reason's short
    name (bad_request, or the Store's `error_code`), `why` its words with what to do."""

    code = "error"

    def __init__(self, why: str, *, code: str | None = None, status: int | None = None):
        super().__init__(why)
        if code is not None:
            self.code = code
        self.why = why
        self.status = status

    def __str__(self) -> str:
        return f"{self.code}: {self.why}"


class StoreError(AppError):
    """The Store or the sign-in refused: `code` is its `error_code`, `why` its words with what to
    do, `status` its HTTP status when it answered."""

    code = "store"


for _error in (AppError, StoreError):
    _error.__module__ = "lamp.store"
del _error
