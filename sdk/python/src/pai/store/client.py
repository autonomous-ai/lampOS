"""The Skills Store's developer API: sign in with an emailed code, upload an
app, read its review, and ask for it to go public (#7415; Backend3's spec of
20 Nov). Every host, path and error code the SDK knows is in this file's
constants, so a change on the Store's side is a change here only.

    store = Store.signed_in()               # the token `pai login` kept
    app = store.submit(package.data, title="Gym coach")
    store.app(app["id"])["review_status"]   # pending, approved or rejected

The token is the developer's Autonomous account's, kept in
~/.config/lampos/store.json (or $PAI_HOME, or the older $LAMPOS_HOME), 0600, one per account host,
so a staging token never goes to production. `PAI_STORE_TOKEN` (or `LAMP_STORE_TOKEN`, the older name) wins over
the file. No password is ever asked or sent: the sign-in is the code the
account's email gets.
"""

from __future__ import annotations

import json
import os
import secrets
import struct
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from .errors import StoreError


@dataclass(frozen=True)
class Endpoints:
    """Where the account's sign-in and the Store's developer API answer."""

    account: str
    store: str


PRODUCTION = Endpoints(
    account="https://apiv2.autonomous.ai/api/v1/customers",
    store="https://campaign-api.autonomous.ai/api/v1/skills-store/developer",
)
STAGING = Endpoints(
    account="https://apiv2.staging.autonomousdev.xyz/api/v1/customers",
    store="https://campaign-api.staging.autonomousdev.xyz/api/v1/skills-store/developer",
)
PATHS = {
    "send_code": "/send-login-verification",
    "sign_in": "/sign-in",
    "apps": "/apps",
    "app": "/apps/{id}",
    "request_public": "/apps/{id}/request-public",
}
# The Autonomous API's locale header.
LOCATION = "en-US"
TOKEN_FILE = "store.json"
TOKEN_SETTING = "PAI_STORE_TOKEN"
ACCOUNT_SETTING = "PAI_ACCOUNT_URL"
STORE_SETTING = "PAI_STORE_URL"
OLD_NAMES = {TOKEN_SETTING: "LAMP_STORE_TOKEN", ACCOUNT_SETTING: "LAMP_ACCOUNT_URL", STORE_SETTING: "LAMP_STORE_URL"}  # still read


def env_value(name: str) -> tuple[str, str]:
    """The setting `name` is given by, and the name it came by: the new name when it is set at all (set but empty
    counts as chosen, and is empty), else the older one."""
    key = name if name in os.environ else OLD_NAMES[name]
    return os.environ.get(key, ""), key

MOST_PACKAGE_BYTES = 18 * 1024 * 1024
MOST_ART_BYTES = 2 * 1024 * 1024
ICON_SIZE = (1024, 1024)
COVER_SIZE = (1600, 900)
MOST_TITLE = 100
MOST_DESCRIPTION = 1000

# Every error code the Store's spec lists, with what the developer can do.
ERRORS: dict[str, str] = {
    "authentication_error": "not signed in, or the sign-in ran out: run `pai login` again",
    "device_key_refused": "that is a robot's key, not a developer's sign-in: run `pai login` with your Autonomous account",
    "developer_app_only": "this is a skill (format 1): a skill goes on through the robot (`pai skill push`), not the Store's app upload",
    "lampos_package_invalid": "the Store's check refused the package",
    "skill_name_exists": "that app name belongs to another account: change `name` in app.json",
    "skill_version_exists": "that version is in the Store with other bytes: raise `version` in app.json",
    "skill_name_reserved": "that name is reserved by a built-in skill: change `name` in app.json",
    "listing_invalid": "the title or description is too long, or holds markup or a control character: fix it (`--title`, `--description`)",
    "skill_media_invalid": "the icon or cover is not a PNG of the right size (icon 1024x1024, cover 1600x900, each 2 MB at most): fix it",
    "developer_upload_in_progress": "this account is already sending an upload: wait for it, then try again",
    "developer_upload_disabled": "the Store's uploads are off for now: try again later",
    "developer_upload_unavailable": "the Store's upload is unavailable for now: try again later",
    "app_not_found": "no app of yours has that id (`lamp app status` lists yours)",
    "app_not_approved": "only an approved app can ask to go public: wait for the review",
    "app_already_public": "this app is public already",
    "developer_daily_limit": "today's 10 accepted uploads for this account are used: try again tomorrow",
    "developer_attempt_limit": "today's 30 upload attempts for this account are used: try again tomorrow",
    "developer_public_limit": "today's 3 asks to go public for this account are used: try again tomorrow",
}


def home() -> Path:
    """The SDK's folder (lampos.keys.home), so `pai login` and the SDK's `lamp login` keep one sign-in."""
    chosen = "PAI_HOME" if "PAI_HOME" in os.environ else "LAMPOS_HOME"  # a new name that is set at all is chosen
    return Path(os.environ.get(chosen) or Path.home() / ".config" / "lampos")


NOT_SIGNED_IN_TEXT = "not signed in to the Store: run `pai login` (or set PAI_STORE_TOKEN)"


LOOPBACK = ("localhost", "127.0.0.1", "::1")


def checked_url(url: str, what: str) -> str:
    """`url` without a trailing slash, when it is https://, or http:// on
    this computer (for tests); a StoreError before anything is sent
    otherwise, since the account's token goes there."""
    parts = urllib.parse.urlsplit(url)
    if parts.scheme == "https" and parts.hostname:
        return url.rstrip("/")
    if parts.scheme == "http" and parts.hostname in LOOPBACK:
        return url.rstrip("/")
    raise StoreError(f"{what} {url!r}: the Store and the account take https:// only (http:// only for localhost)", code="bad_url")


def endpoints(*, staging: bool = False, store: str | None = None, account: str | None = None) -> Endpoints:
    """Production by default; `staging`, then the URLs given or in
    PAI_STORE_URL and PAI_ACCOUNT_URL (or their older LAMP_ names), change it. Each must be https://
    (http:// only for localhost)."""
    base = STAGING if staging else PRODUCTION
    (account_env, account_key), (store_env, store_key) = env_value(ACCOUNT_SETTING), env_value(STORE_SETTING)
    return Endpoints(
        account=checked_url(account or account_env or base.account, account_key),
        store=checked_url(store or store_env or base.store, store_key),
    )


class _NoRedirect(urllib.request.HTTPRedirectHandler):
    """The Store answers JSON and never redirects: a 3xx is refused, so the
    bearer header never goes to another host."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


_OPENER = urllib.request.build_opener(_NoRedirect)


def _token_path() -> Path:
    return home() / TOKEN_FILE


def _tokens() -> dict[str, Any]:
    try:
        kept = json.loads(_token_path().read_text("utf-8"))
    except (OSError, ValueError):
        return {}
    return kept if isinstance(kept, dict) else {}


def _write(kept: dict[str, Any]) -> Path:
    """The kept tokens, written whole to a 0600 file in a 0700 folder."""
    path = _token_path()
    path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    temporary = path.with_suffix(".tmp")
    descriptor = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(descriptor, "w", encoding="utf-8") as out:
        json.dump(kept, out, indent=2)
    os.chmod(temporary, 0o600)
    os.replace(temporary, path)
    return path


def save_token(token: str, where: Endpoints, email: str | None = None) -> Path:
    """Keep `token` for `where`'s account host."""
    kept = _tokens()
    kept[where.account] = {"token": token, "email": email, "store": where.store}
    return _write(kept)


def forget_token(where: Endpoints) -> bool:
    """Drop the token kept for `where`; whether there was one."""
    kept = _tokens()
    if kept.pop(where.account, None) is None:
        return False
    if kept:
        _write(kept)
    else:
        _token_path().unlink(missing_ok=True)
    return True


def kept_token(where: Endpoints) -> tuple[str | None, str | None]:
    """The token for `where` and the email it is for: PAI_STORE_TOKEN, or
    the one `pai login` kept for that account host."""
    token, _ = env_value(TOKEN_SETTING)
    if token:
        return token, None
    entry = _tokens().get(where.account)
    if isinstance(entry, dict) and isinstance(entry.get("token"), str):
        return entry["token"], entry.get("email")
    return None, None


def png_size(data: bytes) -> tuple[int, int] | None:
    """A PNG's width and height from its IHDR, or None for a file that is
    not a PNG."""
    if len(data) < 24 or data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
        return None
    return struct.unpack(">II", data[16:24])


def art_error(what: str, data: bytes, size: tuple[int, int]) -> str | None:
    if png_size(data) is None:
        return f"{what}: not a PNG"
    if png_size(data) != size:
        width, height = png_size(data)  # type: ignore[misc]
        return f"{what}: {width}x{height}; the Store takes exactly {size[0]}x{size[1]}"
    if len(data) > MOST_ART_BYTES:
        return f"{what}: {len(data)} bytes; the Store takes 2 MB at most"
    return None


def _multipart(fields: dict[str, str], files: dict[str, tuple[str, str, bytes]]) -> tuple[bytes, str]:
    boundary = "lampos-" + secrets.token_hex(16)
    parts: list[bytes] = []
    for name, value in fields.items():
        parts.append(f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"\r\n\r\n'.encode() + value.encode() + b"\r\n")
    for name, (filename, kind, data) in files.items():
        parts.append(
            f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"; filename="{filename}"\r\nContent-Type: {kind}\r\n\r\n'.encode()
            + data
            + b"\r\n"
        )
    parts.append(f"--{boundary}--\r\n".encode())
    return b"".join(parts), f"multipart/form-data; boundary={boundary}"


class Store:
    """One developer's calls to the Store. `token` is the account's bearer
    token; without one, only `send_code` and `sign_in` answer."""

    def __init__(self, token: str | None = None, *, where: Endpoints | None = None, timeout: float = 120.0):
        self.token = token
        where = where or endpoints()
        self.where = Endpoints(account=checked_url(where.account, "the account URL"), store=checked_url(where.store, "the Store URL"))
        self.timeout = timeout

    @classmethod
    def signed_in(cls, *, where: Endpoints | None = None, timeout: float = 120.0) -> Store:
        """With the token kept for `where` (PAI_STORE_TOKEN first); a
        StoreError when there is none, before anything is sent."""
        where = where or endpoints()
        token, _ = kept_token(where)
        if not token:
            raise StoreError(NOT_SIGNED_IN_TEXT, code="authentication_error")
        return cls(token, where=where, timeout=timeout)

    def _call(self, method: str, url: str, *, body: bytes | None = None, kind: str | None = None, auth: bool = True) -> Any:
        headers = {"Accept": "application/json", "Location": LOCATION, "User-Agent": "physical-ai-sdk"}
        if kind:
            headers["Content-Type"] = kind
        if auth:
            if not self.token:
                raise StoreError(NOT_SIGNED_IN_TEXT, code="authentication_error")
            headers["Authorization"] = f"Bearer {self.token}"
        request = urllib.request.Request(url, data=body, method=method, headers=headers)
        try:
            with _OPENER.open(request, timeout=self.timeout) as answer:
                status, text = answer.status, answer.read()
        except urllib.error.HTTPError as error:
            if 300 <= error.code < 400:
                error.close()
                raise StoreError(f"the Store answered HTTP {error.code}", code="store", status=error.code) from None
            status, text = error.code, error.read()
        except (urllib.error.URLError, OSError) as error:
            reason = getattr(error, "reason", error)
            raise StoreError(f"no answer from {urllib.parse.urlsplit(url).netloc} ({reason})", code="unreachable") from None
        try:
            answer_json = json.loads(text or b"{}")
        except ValueError:
            raise StoreError(f"the Store answered HTTP {status} with no JSON", code="store", status=status) from None
        if isinstance(answer_json, dict) and answer_json.get("status") == 1:
            return answer_json.get("data")
        raise self._refusal(answer_json, status)

    @staticmethod
    def _refusal(answer: Any, status: int) -> StoreError:
        answer = answer if isinstance(answer, dict) else {}
        code = answer.get("error_code") or ("authentication_error" if status == 401 else "store")
        said = answer.get("error_message") or answer.get("message") or f"HTTP {status}"
        known = ERRORS.get(code)
        if code == "lampos_package_invalid":
            # The Store's reason is the reader's own words; they lead.
            return StoreError(f"{said} ({known})", code=code, status=status)
        return StoreError(f"{known} (the Store: {said})" if known else str(said), code=code, status=status)

    # Sign-in: the account's emailed code, never a password.
    def send_code(self, email: str) -> None:
        body = json.dumps({"email": email}).encode()
        self._call("POST", self.where.account + PATHS["send_code"], body=body, kind="application/json", auth=False)

    def sign_in(self, email: str, code: str) -> str:
        """The account's token for the emailed code; also kept as `self.token`."""
        body = json.dumps({"grant_type": "otp", "email": email, "otp": code}).encode()
        data = self._call("POST", self.where.account + PATHS["sign_in"], body=body, kind="application/json", auth=False)
        token = data.get("access_token") if isinstance(data, dict) else None
        if not isinstance(token, str) or not token:
            raise StoreError("the sign-in answered no access_token", code="authentication_error")
        self.token = token
        return token

    # The developer's apps.
    def submit(
        self,
        package: bytes,
        *,
        filename: str = "app.tar",
        icon: bytes | None = None,
        cover: bytes | None = None,
        title: str | None = None,
        description: str | None = None,
        category: str | None = None,
    ) -> dict[str, Any]:
        """Upload an unsigned format-2 tar; the Store's app, `review_status`
        "pending" and `unlisted`. The same bytes again answer the same app. The
        art and listing's limits are checked here first, so a wrong one costs
        no attempt of the day's 30."""
        if len(package) > MOST_PACKAGE_BYTES:
            raise StoreError(f"the package is {len(package)} bytes; the Store takes 18 MiB at most", code="bad_request")
        for what, art, size in (("icon", icon, ICON_SIZE), ("cover", cover, COVER_SIZE)):
            if art is not None and (why := art_error(what, art, size)):
                raise StoreError(why, code="bad_request")
        if title is not None and not 0 < len(title) <= MOST_TITLE:
            raise StoreError(f"title: 1 to {MOST_TITLE} characters", code="bad_request")
        if description is not None and len(description) > MOST_DESCRIPTION:
            raise StoreError(f"description: at most {MOST_DESCRIPTION} characters of plain text", code="bad_request")
        fields = {k: v for k, v in (("title", title), ("description", description), ("category", category)) if v is not None}
        files = {"file": (filename, "application/x-tar", package)}
        if icon is not None:
            files["icon"] = ("icon.png", "image/png", icon)
        if cover is not None:
            files["cover"] = ("cover.png", "image/png", cover)
        body, kind = _multipart(fields, files)
        return self._call("POST", self.where.store + PATHS["apps"], body=body, kind=kind)

    def apps(self, *, page: int = 1, limit: int = 50) -> tuple[list[dict[str, Any]], int]:
        """This account's apps and how many there are."""
        query = urllib.parse.urlencode({"page": page, "limit": limit})
        data = self._call("GET", f"{self.where.store}{PATHS['apps']}?{query}") or {}
        return list(data.get("data") or []), int(data.get("total") or 0)

    def app(self, app_id: str | int) -> dict[str, Any]:
        return self._call("GET", self.where.store + PATHS["app"].format(id=urllib.parse.quote(str(app_id), safe="")))

    def request_public(self, app_id: str | int) -> dict[str, Any] | None:
        """Ask staff to make an approved app public; asking again
        changes nothing."""
        return self._call("POST", self.where.store + PATHS["request_public"].format(id=urllib.parse.quote(str(app_id), safe="")))


def describe(app: dict[str, Any]) -> str:
    """One app's line: id, name, version, review, visibility, the note."""
    review = app.get("review_status") or "?"
    shown = app.get("visibility") or "unlisted"
    asked = ", public asked" if app.get("public_requested") else ""
    note = f"\n  reviewer: {app['review_note']}" if app.get("review_note") else ""
    return f"{app.get('id')}\t{app.get('name')} {app.get('version')}\t{review}\t{shown}{asked}{note}"
