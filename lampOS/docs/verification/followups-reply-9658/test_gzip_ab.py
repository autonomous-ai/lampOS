import gzip
import http.server
import json
import sys
import threading
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gzip_ab  # noqa: E402


class Relay(http.server.BaseHTTPRequestHandler):
    seen = []

    def do_POST(self):
        raw = self.rfile.read(int(self.headers["content-length"]))
        if self.headers.get("content-encoding") == "gzip":
            raw = gzip.decompress(raw)
        Relay.seen.append((self.headers.get("content-encoding"), self.path, json.loads(raw)))
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        for text in ("", "Lumen"):
            event = {"choices": [{"delta": {"content": text}}]}
            self.wfile.write(b"data: " + json.dumps(event).encode() + b"\n\n")
        self.wfile.write(b"data: [DONE]\n\n")

    def log_message(self, *_):
        pass


class GzipAb(unittest.TestCase):
    def test_both_arms_send_the_same_json_and_are_timed(self):
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Relay)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        url = f"http://127.0.0.1:{server.server_address[1]}/v1/deepseek"
        Relay.seen.clear()
        out = gzip_ab.run(url, "k", 3, 8)
        server.shutdown()
        self.assertEqual([s[0] for s in Relay.seen], [None, "gzip", "gzip", None, None, "gzip"])
        self.assertTrue(all(s[1] == "/v1/deepseek/chat/completions" for s in Relay.seen))
        self.assertTrue(all(s[2] == Relay.seen[0][2] for s in Relay.seen))
        self.assertEqual((out["plain"]["n"], out["gzip"]["n"]), (3, 3))
        self.assertLess(out["gzip"]["sent_bytes"], out["plain"]["sent_bytes"] / 5)
        self.assertEqual(out["gzip_minus_plain_first"]["pairs"], 3)
        self.assertIsNotNone(out["plain"]["first_p50"])

    def test_a_refusal_is_counted_not_timed(self):
        def call(url, key, raw, compressed):
            return (415, 5.0, None, 10) if compressed else (200, 5.0, 9.0, 100)
        out = gzip_ab.run("http://x", "k", 2, 1, call=call)
        self.assertEqual((out["gzip"]["n"], out["gzip"]["not_200"]), (0, 2))
        self.assertEqual(out["plain"]["n"], 2)


if __name__ == "__main__":
    unittest.main()
