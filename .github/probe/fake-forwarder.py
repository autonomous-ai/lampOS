#!/usr/bin/env python3
# sim-1 test stand-in for lamp-forwarder: a local fake model on 127.0.0.1:7741. Nothing leaves the computer.
import json, os, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
state = sys.argv[sys.argv.index("--state") + 1]
os.makedirs(state, mode=0o700, exist_ok=True)
with open(os.path.join(state, "hermes-token"), "w") as f:
    f.write("0123456789abcdef" * 4)

class Model(BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
        names = [t["function"]["name"] for t in body.get("tools", [])]
        messages = body["messages"]
        after_tool = messages and messages[-1]["role"] == "tool"
        print("request: tools", names, "| last", messages[-1]["role"], str(messages[-1].get("content"))[:120], file=sys.stderr, flush=True)
        if "lamp__lamp_light" in names and not after_tool:
            delta = {"role": "assistant", "tool_calls": [{"index": 0, "id": "call_1", "type": "function",
                     "function": {"name": "lamp__lamp_light", "arguments": json.dumps({"colour": "green", "level": 3, "for_ms": 2000})}}]}
            reason = "tool_calls"
        else:
            delta, reason = {"role": "assistant", "content": "FAKE-MODEL: the light is green."}, "stop"
        base = {"id": "x", "object": "chat.completion.chunk", "created": 0, "model": body.get("model", "m")}
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        for choice in ({"index": 0, "delta": delta, "finish_reason": None}, {"index": 0, "delta": {}, "finish_reason": reason}):
            self.wfile.write(f"data: {json.dumps({**base, 'choices': [choice]})}\n\n".encode())
        self.wfile.write(b"data: [DONE]\n\n")

    def log_message(self, *args):
        pass

ThreadingHTTPServer(("127.0.0.1", 7741), Model).serve_forever()
