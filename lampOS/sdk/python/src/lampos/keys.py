"""A computer's pairing with its lamps: its Ed25519 key and, per lamp, the
client id, grants and the pin of its certificate (its full SHA-256).

Kept in ~/.config/lampos/ (or $LAMPOS_HOME): `key` (the private key, 0600)
and `lamps.json`. Nothing else of the pairing is kept, and the code itself
never is.
"""

from __future__ import annotations

import base64
import hashlib
import hmac
import json
import os
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import TYPE_CHECKING

# `cryptography` is imported where a key is made, read or signed with, not here: `import lampos` no longer needs
# it, and only pairing and keys use it. A skill's script on the lamp (`Lamp.local`) never pairs and holds no key,
# so it needs `websockets` alone (#6507).
if TYPE_CHECKING:
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey


def home() -> Path:
    return Path(os.environ.get("LAMPOS_HOME") or Path.home() / ".config" / "lampos")


def b64(data: bytes) -> str:
    return base64.b64encode(data).decode("ascii")


def unb64(text: str, length: int | None = None) -> bytes:
    """Strict base64; with `length`, exactly that many bytes."""
    data = base64.b64decode(text.encode("ascii"), validate=True)
    if length is not None and len(data) != length:
        raise ValueError(f"{len(data)} bytes, not {length}")
    return data


# Each proof names what it is for, so one made for pairing can never stand
# as a hello's (docs/control.md).
PAIR = b"lampos/v1/pair\0"
HELLO = b"lampos/v1/hello\0"


def proof(code: str, pin: bytes, key: bytes, nonce: bytes) -> bytes:
    """Pairing's proof: HMAC-SHA256 keyed with the code's ASCII digits, over
    PAIR, the pin's 32 bytes, the 32 key bytes, then the welcome's 32 nonce
    bytes (docs/control.md). With the pin inside, a proof relayed through a
    host in the middle fails at the real lamp."""
    return hmac.new(code.encode("ascii"), PAIR + pin + key + nonce, hashlib.sha256).digest()


def pin_of(certificate_der: bytes) -> str:
    """The certificate's pin: its full SHA-256, 64 lowercase hex, as the
    owner's app shows it with the pairing code."""
    return hashlib.sha256(certificate_der).hexdigest()


def is_pin(text: str) -> bool:
    return len(text) == 64 and all(c in "0123456789abcdef" for c in text)


@dataclass
class Pairing:
    """One lamp this computer is paired with."""

    lamp: str
    client: str
    grants: list[str]
    fp: str  # the certificate's pin: its full SHA-256, 64 hex
    host: str
    port: int
    name: str = ""
    extra: dict = field(default_factory=dict)


def is_loopback(host: str) -> bool:
    """A name or address of this computer itself: where one host and port is one lamp (the container or a relay's near end)."""
    host = host.strip("[]").lower()
    return host == "localhost" or host == "::1" or host.startswith("127.")


def old_pairing_is_forgotten(code: str, host: str) -> bool:
    """Whether an older pairing's refusal (`code`) at `host` lets `lamp pair` remove it. `unpaired`: the lamp itself says this computer
    is no longer paired with it, anywhere. `wrong_lamp`: another certificate answers at the address: only at a loopback host, where the
    address is one lamp (a virtual lamp that restarted). On a LAN the old lamp may simply have moved (DHCP gave its address to another):
    its pairing is kept."""
    return code == "unpaired" or (code == "wrong_lamp" and is_loopback(host))


class Keyring:
    """This computer's key and pairings, in `folder`."""

    def __init__(self, folder: Path | None = None):
        self.folder = Path(folder) if folder else home()

    def _own_folder(self) -> None:
        """The folder, this user's alone (0700) whatever the umask: anyone
        who could write in it could swap a lamp's host and pin, or the key
        (harness-reviewer's P2 on #3760)."""
        self.folder.mkdir(mode=0o700, parents=True, exist_ok=True)
        os.chmod(self.folder, 0o700)

    def key(self) -> Ed25519PrivateKey:
        """The computer's key, made on first use."""
        from cryptography.hazmat.primitives import serialization
        from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

        path = self.folder / "key"
        if path.exists():
            loaded = serialization.load_pem_private_key(path.read_bytes(), password=None)
            assert isinstance(loaded, Ed25519PrivateKey)
            return loaded
        key = Ed25519PrivateKey.generate()
        self._own_folder()
        pem = key.private_bytes(
            serialization.Encoding.PEM,
            serialization.PrivateFormat.PKCS8,
            serialization.NoEncryption(),
        )
        descriptor = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(descriptor, "wb") as file:
            file.write(pem)
        return key

    def public(self) -> bytes:
        from cryptography.hazmat.primitives import serialization

        return self.key().public_key().public_bytes(
            serialization.Encoding.Raw, serialization.PublicFormat.Raw
        )

    def hello(self, nonce: bytes) -> bytes:
        """Hello's signature: over HELLO, then the welcome's nonce."""
        return self.key().sign(HELLO + nonce)

    def _path(self) -> Path:
        return self.folder / "lamps.json"

    def pairings(self) -> dict[str, Pairing]:
        path = self._path()
        if not path.exists():
            return {}
        return {lamp: Pairing(**fields) for lamp, fields in json.loads(path.read_text("utf-8")).items()}

    def remember(self, pairing: Pairing) -> None:
        pairings = self.pairings()
        pairings[pairing.lamp] = pairing
        self._own_folder()
        path = self._path()
        written = path.with_suffix(".new")
        written.unlink(missing_ok=True)
        descriptor = os.open(written, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(descriptor, "w", encoding="utf-8") as file:
            file.write(json.dumps({lamp: asdict(p) for lamp, p in pairings.items()}, indent=2))
        written.replace(path)

    def forget(self, lamp: str) -> Pairing | None:
        """Drop this computer's pairing with `lamp` (None when there is none). The lamp still lists this computer
        until its owner removes it in the app. The computer's key goes with the last pairing; with others left it stays."""
        pairings = self.pairings()
        gone = pairings.pop(lamp, None)
        if gone is None:
            return None
        path = self._path()
        if pairings:
            written = path.with_suffix(".new")
            written.unlink(missing_ok=True)
            descriptor = os.open(written, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
            with os.fdopen(descriptor, "w", encoding="utf-8") as file:
                file.write(json.dumps({name: asdict(p) for name, p in pairings.items()}, indent=2))
            written.replace(path)
        else:
            path.unlink(missing_ok=True)
            (self.folder / "key").unlink(missing_ok=True)
        return gone

    def pairing(self, lamp: str | None = None) -> Pairing | None:
        """The pairing with `lamp`, or the only one there is."""
        pairings = self.pairings()
        if lamp is not None:
            return pairings.get(lamp)
        return next(iter(pairings.values())) if len(pairings) == 1 else None
