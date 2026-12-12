#!/usr/bin/env python3
"""The name as a phrase key term (#9697, the PM's c7642770184, item 1).

Sends each kept recording to the speech to text twice, as the second route
asks for it (`crates/voice/src/second_provider/net/stt.rs` `query`): once
with the lamp's name alone (`keyterm=Lamp`, the product today), once with
the phrases after it (`keyterm=Hey Lamp`, `Hi Lamp`, `Hello Lamp`, as
`LAMP_SECOND_KEY_TERMS` would send them). For each, it counts the final
results whose words carry the name.

Words never leave this process: they are matched in memory and dropped.
Only counts are written. Run it where the recordings are kept (Mac 2), with
the test relay's key, never a lamp's:

  LAMP_TEST_RELAY_BASE=https://RELAY/ai LAMP_TEST_RELAY_KEY=... \
      keyterm_replay.py --set calls a.wav b.wav ... --set talk 901.wav ...

Both come from the environment only, so neither lands in a run line, the
shell's history or `ps`. A plain `http`/`ws` base is refused unless it is
this machine. The installed skills' spoken phrases, which a lamp sends after
the name, are left out of both arms alike (a replay can't know a lamp's).

Recordings: 16 kHz mono signed 16-bit WAV, as the route sends its sound.

Output, one tab-separated row per recording and arm:
  set  file  arm  finals  finals_with_name  any_name
and, at the end, per set: recordings with the name in each arm, and how
many carry it with the phrases and not without (`newly`), and the reverse.
"""
import argparse
import base64
import json
import os
import re
import socket
import ssl
import struct
import sys
import time
import urllib.parse
import wave

# The route's own query, in its order (`stt.rs` `query`, `MODEL`).
QUERY = [
    ("model", "nova-3-general"),
    ("encoding", "linear16"),
    ("sample_rate", "16000"),
    ("channels", "1"),
    ("language", "en"),
    ("smart_format", "true"),
    ("interim_results", "true"),
    ("endpointing", "300"),
    ("vad_events", "true"),
    # The product unit sets LAMP_SECOND_UNFINISHED_WAIT=on, so the route
    # asks with fillers kept (`services.rs`, `query`'s `fillers`).
    ("filler_words", "true"),
    ("keyterm", "Lamp"),
]
# A plain socket only to this machine, as `stt.rs` `secure` allows one
# only in tests or to a loopback service: the key is never sent in clear.
LOOPBACK = {"127.0.0.1", "localhost", "::1"}
PHRASES = ["Hey Lamp", "Hi Lamp", "Hello Lamp"]
# The name in a final's words: "lamp" as a word, any case.
NAME = re.compile(r"\blamp\b", re.IGNORECASE)
FRAME_BYTES = 640  # 20 ms of 16 kHz S16 mono, the route's block


def url(base, phrases):
    """The relay's socket for the route (`stt.rs` `proxied`), with the query."""
    base = base.rstrip("/")
    parts = urllib.parse.urlsplit(base)
    if parts.scheme not in ("https", "wss") and not (
        parts.scheme in ("http", "ws") and parts.hostname in LOOPBACK
    ):
        raise ValueError("the relay base must be https (plain only to this machine)")
    if "campaign-api.autonomous.ai" in base and base.endswith("/ai"):
        base += "/v1"
    base = base.replace("https://", "wss://", 1).replace("http://", "ws://", 1)
    query = QUERY + [("keyterm", phrase) for phrase in phrases]
    return f"{base}/ws/audio/transcriptions?{urllib.parse.urlencode(query)}"


class Socket:
    """A plain websocket client: what the route's socket does, no more."""

    def __init__(self, address, key, timeout=30.0):
        parts = urllib.parse.urlsplit(address)
        secure = parts.scheme == "wss"
        port = parts.port or (443 if secure else 80)
        raw = socket.create_connection((parts.hostname, port), timeout=timeout)
        self.sock = (
            ssl.create_default_context().wrap_socket(raw, server_hostname=parts.hostname)
            if secure
            else raw
        )
        path = parts.path + ("?" + parts.query if parts.query else "")
        nonce = base64.b64encode(os.urandom(16)).decode()
        request = (
            f"GET {path} HTTP/1.1\r\nHost: {parts.hostname}\r\n"
            "Upgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {nonce}\r\nSec-WebSocket-Version: 13\r\n"
            f"Authorization: Token {key}\r\n\r\n"
        )
        self.sock.sendall(request.encode())
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise OSError("closed during the handshake")
            head += chunk
        status = head.split(b"\r\n", 1)[0]
        if b" 101 " not in status:
            # The status line only: a refusal's body may echo the request.
            raise OSError(f"refused: {status.decode(errors='replace')[:40]}")
        self.buffer = head.split(b"\r\n\r\n", 1)[1]
        # A message's parts so far, kept across a read that had no more.
        self.parts, self.first = b"", None

    def send(self, opcode, payload):
        mask = os.urandom(4)
        size = len(payload)
        if size < 126:
            header = struct.pack("!BB", 0x80 | opcode, 0x80 | size)
        elif size < 1 << 16:
            header = struct.pack("!BBH", 0x80 | opcode, 0x80 | 126, size)
        else:
            header = struct.pack("!BBQ", 0x80 | opcode, 0x80 | 127, size)
        body = bytes(byte ^ mask[i % 4] for i, byte in enumerate(payload))
        self.sock.sendall(header + mask + body)

    def _fill(self, count):
        """Bytes in hand until `count` are; a non-blocking read that has
        none raises without taking any (a frame is taken only whole)."""
        while len(self.buffer) < count:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise EOFError
            self.buffer += chunk

    def _frame(self):
        """One whole frame: (fin, opcode, payload), taken off the buffer."""
        self._fill(2)
        one, two = self.buffer[0], self.buffer[1]
        size, at = two & 0x7F, 2
        if size == 126:
            self._fill(4)
            size, at = struct.unpack("!H", self.buffer[2:4])[0], 4
        elif size == 127:
            self._fill(10)
            size, at = struct.unpack("!Q", self.buffer[2:10])[0], 10
        self._fill(at + size)
        payload = self.buffer[at : at + size]
        self.buffer = self.buffer[at + size :]
        return one & 0x80, one & 0x0F, payload

    def receive(self):
        """The next whole message: (opcode, payload). Its parts are kept on
        the socket, so a read with none more in hand loses none of them."""
        while True:
            fin, opcode, payload = self._frame()
            if opcode == 0x9:  # ping
                self.send(0xA, payload)
                continue
            if opcode >= 0x8:
                return opcode, payload
            self.first = opcode if self.first is None else self.first
            self.parts += payload
            if fin:
                message, first = self.parts, self.first
                self.parts, self.first = b"", None
                return first, message

    def close(self):
        try:
            self.send(0x8, b"")
        except OSError:
            pass
        self.sock.close()


def pcm(path):
    with wave.open(path, "rb") as recording:
        if (
            recording.getframerate() != 16000
            or recording.getnchannels() != 1
            or recording.getsampwidth() != 2
        ):
            raise ValueError(f"{os.path.basename(path)}: not 16 kHz mono S16")
        return recording.readframes(recording.getnframes())


def heard(address, key, sound, speed):
    """Finals, and finals carrying the name, for one recording."""
    stream = Socket(address, key)
    finals = named = 0

    def take(payload):
        nonlocal finals, named
        message = json.loads(payload)
        if message.get("type") != "Results" or not message.get("is_final"):
            return
        alternatives = message.get("channel", {}).get("alternatives") or [{}]
        words = alternatives[0].get("transcript", "")
        if words.strip():
            finals += 1
            named += bool(NAME.search(words))

    def drain():
        """Every whole message in hand, without waiting."""
        stream.sock.settimeout(0.0)
        try:
            while True:
                opcode, payload = stream.receive()
                if opcode == 0x8:
                    return
                if opcode == 0x1:
                    take(payload)
        except (BlockingIOError, ssl.SSLWantReadError):
            return

    began = time.monotonic()
    for at in range(0, len(sound), FRAME_BYTES):
        stream.sock.settimeout(30.0)
        stream.send(0x2, sound[at : at + FRAME_BYTES])
        pause = began + (at + FRAME_BYTES) / 32000 / speed - time.monotonic()
        if pause > 0:
            time.sleep(pause)
        drain()
    stream.sock.settimeout(30.0)
    stream.send(0x1, json.dumps({"type": "CloseStream"}).encode())
    try:
        while True:
            opcode, payload = stream.receive()
            if opcode == 0x8:
                break
            if opcode == 0x1:
                take(payload)
    except (EOFError, socket.timeout):
        pass
    stream.close()
    return finals, named


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--speed", type=float, default=1.0, help="x real time (1 = as the lamp)")
    parser.add_argument("--set", nargs="+", action="append", required=True, metavar=("NAME", "WAV"))
    args = parser.parse_args(argv)
    key = os.environ.get("LAMP_TEST_RELAY_KEY", "")
    base = os.environ.get("LAMP_TEST_RELAY_BASE", "")
    if not key or not base:
        sys.exit(
            "LAMP_TEST_RELAY_BASE and LAMP_TEST_RELAY_KEY must be set (the test relay's, never a lamp's)"
        )
    try:
        url(base, [])
    except ValueError as refused:
        sys.exit(str(refused))
    arms = [("name", []), ("phrases", PHRASES)]
    out = sys.stdout
    out.write("set\tfile\tarm\tfinals\tfinals_with_name\tany_name\n")
    summary = {}
    for name, *files in args.set:
        for path in files:
            sound = pcm(path)
            seen, counted = {}, {}
            for arm, phrases in arms:
                finals, named = heard(url(base, phrases), key, sound, args.speed)
                seen[arm] = named > 0
                counted[arm] = named
                out.write(
                    f"{name}\t{os.path.basename(path)}\t{arm}\t{finals}\t{named}\t{int(named > 0)}\n"
                )
                out.flush()
            tally = summary.setdefault(
                name,
                {"n": 0, "name": 0, "phrases": 0, "newly": 0, "lost": 0, "fn": 0, "fp": 0},
            )
            tally["n"] += 1
            tally["name"] += seen["name"]
            tally["phrases"] += seen["phrases"]
            tally["newly"] += seen["phrases"] and not seen["name"]
            tally["lost"] += seen["name"] and not seen["phrases"]
            tally["fn"] += counted["name"]
            tally["fp"] += counted["phrases"]
    for name, tally in summary.items():
        sys.stderr.write(
            f"{name}: {tally['n']} recordings; with the name: {tally['name']} (Lamp alone), "
            f"{tally['phrases']} (with the phrases); newly {tally['newly']}, lost {tally['lost']}; "
            f"finals with the name: {tally['fn']} -> {tally['fp']}\n"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
