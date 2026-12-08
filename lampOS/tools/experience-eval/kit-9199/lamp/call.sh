# Prepended to every lamp/*.sh the kit sends to a lamp (and to run.py's actions), never run alone (#9784). Defines
# call NAME ARGS_JSON CALLER_JSON: one call on lamp-actions' socket (/run/lampos-actions/call.sock, {"op":"call",
# "name","args","caller"}: crates/actions/src/server.rs), its one answer line printed. Sent inline, so nothing is
# written on the lamp (the first builder's /var/tmp/actions-call-1128.py lived only on lamp-dbda).
CALL_PY='import json, socket, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(10); s.connect("/run/lampos-actions/call.sock")
s.sendall((json.dumps({"op": "call", "name": sys.argv[1], "args": json.loads(sys.argv[2]),
                       "caller": json.loads(sys.argv[3])}) + "\n").encode())
b = b""
while not b.endswith(b"\n"):
    c = s.recv(65536)
    if not c:
        break
    b += c
print(b.decode().strip())'
call() { sudo -n -u lampos python3 -c "$CALL_PY" "$@" 2>&1; }
