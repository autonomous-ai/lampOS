#!/usr/bin/env python3
"""Tests for keyterm_replay.py against a local stand-in for the relay."""
import io
import json
import os
import socket
import struct
import sys
import tempfile
import threading
import time
import unittest
import urllib.parse
import wave
from contextlib import redirect_stderr, redirect_stdout

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import keyterm_replay as replay  # noqa: E402


def frame(opcode, payload):
    size = len(payload)
    if size < 126:
        return struct.pack("!BB", 0x80 | opcode, size) + payload
    return struct.pack("!BBH", 0x80 | opcode, 126, size) + payload


class Relay:
    """Speaks the part of the protocol the route uses. With `Hey Lamp` among
    its key terms it writes the name; without, it mishears it ("Palin"),
    as lamp-52e6 did on 15 Oct. Its frames go out one byte at a time."""

    def __init__(self):
        self.server = socket.socket()
        self.server.bind(("127.0.0.1", 0))
        self.server.listen()
        self.port = self.server.getsockname()[1]
        self.seen = []
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            try:
                conn, _ = self.server.accept()
            except OSError:
                return
            threading.Thread(target=self.one, args=(conn,), daemon=True).start()

    def one(self, conn):
        head = b""
        while b"\r\n\r\n" not in head:
            head += conn.recv(4096)
        lines = head.decode().split("\r\n")
        path = lines[0].split(" ")[1]
        headers = dict(line.split(": ", 1) for line in lines[1:] if ": " in line)
        query = urllib.parse.parse_qsl(urllib.parse.urlsplit(path).query)
        self.seen.append((urllib.parse.urlsplit(path).path, query, headers.get("Authorization")))
        conn.sendall(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n")
        rest, audio = head.split(b"\r\n\r\n", 1)[1], 0

        def read(count):
            nonlocal rest
            while len(rest) < count:
                rest += conn.recv(65536)
            out, rest = rest[:count], rest[count:]
            return out

        while True:
            one, two = read(2)
            size = two & 0x7F
            if size == 126:
                size = struct.unpack("!H", read(2))[0]
            mask = read(4)
            payload = bytes(b ^ mask[i % 4] for i, b in enumerate(read(size)))
            if one & 0x0F == 0x2:
                audio += len(payload)
            elif one & 0x0F == 0x1 and json.loads(payload).get("type") == "CloseStream":
                break
        named = ("keyterm", "Hey Lamp") in query
        words = "Hey Lamp, what time is it?" if named else "Hey Palin, what time is it?"
        out = b""
        for transcript, final in [(words, False), (words, True), ("", True)]:
            out += frame(
                0x1,
                json.dumps(
                    {
                        "type": "Results",
                        "is_final": final,
                        "channel": {"alternatives": [{"transcript": transcript}]},
                    }
                ).encode(),
            )
        out += frame(0x8, b"")
        for byte in out:
            conn.sendall(bytes([byte]))
        self.audio = audio
        conn.close()


def recording(directory, seconds=0.2):
    path = os.path.join(directory, "call.wav")
    with wave.open(path, "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(16000)
        out.writeframes(b"\x00\x00" * int(16000 * seconds))
    return path


class Replay(unittest.TestCase):
    def test_the_query_is_the_routes_with_the_phrases_after_the_name(self):
        address = replay.url("https://relay.example/ai", replay.PHRASES)
        parts = urllib.parse.urlsplit(address)
        self.assertEqual(parts.scheme, "wss")
        self.assertEqual(parts.path, "/ai/ws/audio/transcriptions")
        query = urllib.parse.parse_qsl(parts.query)
        self.assertEqual(query[:11], replay.QUERY)
        self.assertEqual(query[9:11], [("filler_words", "true"), ("keyterm", "Lamp")])
        self.assertEqual(
            [value for key, value in query if key == "keyterm"],
            ["Lamp", "Hey Lamp", "Hi Lamp", "Hello Lamp"],
        )
        # The company relay's own base gets its /v1, as `openai_base` does.
        self.assertIn(
            "/ai/v1/ws/audio/transcriptions",
            replay.url("https://campaign-api.autonomous.ai/ai", []),
        )

    def test_each_arm_is_counted_and_no_word_is_written(self):
        relay = Relay()
        with tempfile.TemporaryDirectory() as directory:
            wav = recording(directory)
            out, err = io.StringIO(), io.StringIO()
            os.environ["LAMP_TEST_RELAY_KEY"] = "test-key"
            os.environ["LAMP_TEST_RELAY_BASE"] = f"http://127.0.0.1:{relay.port}"
            with redirect_stdout(out), redirect_stderr(err):
                replay.main(["--speed", "50", "--set", "calls", wav])
        rows = [line.split("\t") for line in out.getvalue().splitlines()[1:]]
        self.assertEqual(
            rows,
            [
                ["calls", "call.wav", "name", "1", "0", "0"],
                ["calls", "call.wav", "phrases", "1", "1", "1"],
            ],
        )
        self.assertIn("newly 1, lost 0; finals with the name: 0 -> 1", err.getvalue())
        # The key is sent as the route signs it, and never written.
        self.assertEqual({seen[2] for seen in relay.seen}, {"Token test-key"})
        self.assertNotIn("test-key", out.getvalue() + err.getvalue())
        # Every sample was sent; no word reaches the output.
        self.assertEqual(relay.audio, 16000 * 2 // 5)
        for word in ("Hey", "Palin", "time"):
            self.assertNotIn(word, out.getvalue() + err.getvalue())

    def test_a_plain_base_is_refused_unless_it_is_this_machine(self):
        for base in ("http://relay.example/ai", "ws://10.0.0.5:8080"):
            with self.assertRaises(ValueError):
                replay.url(base, [])
        for base in ("http://127.0.0.1:9000", "http://localhost:9000", "https://relay.example/ai"):
            replay.url(base, [])
        # Without the base in the environment, nothing starts.
        os.environ["LAMP_TEST_RELAY_KEY"] = "test-key"
        os.environ.pop("LAMP_TEST_RELAY_BASE", None)
        with self.assertRaises(SystemExit):
            replay.main(["--set", "calls", "none.wav"])
        os.environ["LAMP_TEST_RELAY_BASE"] = "http://relay.example/ai"
        with self.assertRaises(SystemExit) as stopped:
            replay.main(["--set", "calls", "none.wav"])
        self.assertNotIn("test-key", str(stopped.exception))

    def test_a_message_split_across_reads_is_kept_whole(self):
        a, b = socket.socketpair()
        stream = replay.Socket.__new__(replay.Socket)
        stream.sock, stream.buffer, stream.parts, stream.first = a, b"", b"", None
        # A text message in two frames: the first, then nothing in hand.
        b.sendall(struct.pack("!BB", 0x01, 3) + b'{"a')
        a.settimeout(0.0)
        with self.assertRaises(BlockingIOError):
            time.sleep(0.05)
            stream.receive()
        b.sendall(struct.pack("!BB", 0x80, 5) + b'": 1}')
        time.sleep(0.05)
        self.assertEqual(stream.receive(), (0x1, b'{"a": 1}'))
        a.close()
        b.close()

    def test_a_recording_not_as_the_route_sends_is_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            path = os.path.join(directory, "stereo.wav")
            with wave.open(path, "wb") as out:
                out.setnchannels(2)
                out.setsampwidth(2)
                out.setframerate(16000)
                out.writeframes(b"\x00\x00" * 100)
            with self.assertRaises(ValueError):
                replay.pcm(path)


if __name__ == "__main__":
    unittest.main()
