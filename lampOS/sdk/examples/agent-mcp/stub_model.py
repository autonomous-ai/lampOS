"""A stand-in for the model endpoint, to check the wiring without a key.

    python stub_model.py 8099 &
    LAMP_AGENT_KEY=anything python agent.py --home ~/.lampos-try --url http://127.0.0.1:8099 --model stub

It answers the first request with a light, a look and a say, and the next
with a plain sentence. It chooses nothing: a real model's choices are not
checked by it.
"""

import json
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer

CALLS = [
    ("lamp_light", {"colour": "warm", "for_ms": 3000}),
    ("lamp_look", {"yaw": -25.0, "pitch": 0.0}),
    ("lamp_say", {"text": "Hello from the stub model."}),
]


class Stub(BaseHTTPRequestHandler):
    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if any(m.get("role") == "tool" for m in asked["messages"]):
            message = {"role": "assistant", "content": "Done: warm light, a look to the left, and hello."}
        else:
            message = {
                "role": "assistant",
                "content": None,
                "tool_calls": [
                    {"id": f"c{i}", "type": "function", "function": {"name": n, "arguments": json.dumps(a)}}
                    for i, (n, a) in enumerate(CALLS)
                ],
            }
        body = json.dumps({"choices": [{"message": message}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


HTTPServer(("127.0.0.1", int(sys.argv[1]) if len(sys.argv) > 1 else 8099), Stub).serve_forever()
