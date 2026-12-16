# Prepended to every lamp/*.sh the kit sends to a lamp (and to run.py's actions), never run alone (#9784). Defines
# call NAME ARGS_JSON CALLER_JSON: one call on lamp-actions' socket (/run/lampos-actions/call.sock, {"op":"call",
# "name","args","caller"}: crates/actions/src/server.rs), its one answer line printed. Sent inline, so nothing is
# written for ordinary calls. AB staging also saves the receipt worker under its own stage.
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

# Numeric receipts for the kit's own timers; create returns the Actions reply.
# Receipt files and failure diagnostics contain no reminder text.
RECEIPT_PY=$(cat <<'EVAL_RECEIPTS_PY'
import base64
import fcntl
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import time
import uuid

ROOT = Path('/run/lampos-eval/timer-receipts')
ACTIONS = '/run/lampos-actions/call.sock'
SCHEDULE = '/run/lampos-schedule/call.sock'
STAGE = Path('/var/lib/ee9784-ab/receipts')
PUTBACK_LOCK = Path('/run/ee9784-ab-putback.lock')
LIMIT = 64
RUN_DEADLINE = None

class Incomplete(Exception):
    pass

def rpc(path, request):
    data = (json.dumps(request, separators=(',', ':')) + '\n').encode()
    if len(data) > 8192:
        raise Incomplete()
    end = min(time.monotonic() + 10, RUN_DEADLINE or float("inf"))
    if end <= time.monotonic():
        raise Incomplete()
    with socket.socket(socket.AF_UNIX) as sock:
        sock.settimeout(max(.001, end - time.monotonic()))
        sock.connect(path)
        left = end - time.monotonic()
        if left <= 0:
            raise Incomplete()
        sock.settimeout(left)
        sock.sendall(data)
        reply = b''
        while b'\n' not in reply:
            left = end - time.monotonic()
            if left <= 0 or len(reply) >= 65536:
                raise Incomplete()
            sock.settimeout(left)
            part = sock.recv(min(4096, 65536 - len(reply)))
            if not part:
                raise Incomplete()
            reply += part
    value = json.loads(reply.split(b'\n', 1)[0])
    if not isinstance(value, dict):
        raise Incomplete()
    return value

def positive(value):
    return type(value) is int and value > 0

def identity(reply):
    if (reply.get('ok') is not True or
            not isinstance(reply.get('store_id'), str) or
            not re.fullmatch('[0-9a-f]{32}', reply['store_id']) or
            type(reply.get('revision')) is not int or reply['revision'] < 0):
        raise Incomplete()
    return reply['store_id'], reply['revision']

def save(record):
    path = ROOT / (record['key'] + '.json')
    temporary = ROOT / (record['key'] + '.part')
    with temporary.open('x') as stream:
        json.dump(record, stream, separators=(',', ':'))
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, path)
    fd = os.open(ROOT, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)

def records():
    files = list(ROOT.glob('*.json'))
    if len(files) > LIMIT or list(ROOT.glob('*.part')):
        raise Incomplete()
    out = []
    for path in files:
        if path.is_symlink() or path.stat().st_size > 1024:
            raise Incomplete()
        r = json.loads(path.read_text())
        if (not isinstance(r, dict) or r.get('schema') != 1 or
                not isinstance(r.get('key'), str) or
                not re.fullmatch('[0-9a-f]{32}', r['key']) or
                path.name != r['key'] + '.json' or
                r.get('state') not in ('pending', 'owned', 'done')):
            raise Incomplete()
        if r['state'] != 'pending':
            if (not isinstance(r.get('store_id'), str) or
                    not re.fullmatch('[0-9a-f]{32}', r['store_id']) or
                    not all(positive(r.get(k)) for k in ('id', 'delivery', 'due_unix_ms'))):
                raise Incomplete()
        out.append(r)
    return out

def begin():
    if (ROOT / 'format').exists() and (ROOT / 'format').read_text() != '1\n':
        raise Incomplete()
    if not (ROOT / 'format').exists() and (ROOT.parent / 'start-max-id').exists():
        raise Incomplete()
    if any(r['state'] != 'done' for r in records()):
        raise Incomplete()
    # Retain numeric receipts. A full archive is an explicit preparation step.
    if len(records()) >= LIMIT:
        raise Incomplete()
    if not (ROOT / 'format').exists():
        with (ROOT / 'format').open('x') as stream:
            stream.write('1\n')
            stream.flush()
            os.fsync(stream.fileno())

def create(args, key=None):
    if (not isinstance(args, dict) or set(args) != {'text', 'seconds'} or
            not isinstance(args['text'], str) or not positive(args['seconds'])):
        raise Incomplete()
    old = records()
    if len(old) >= LIMIT or any(r['state'] == 'pending' for r in old):
        raise Incomplete()
    key = key or uuid.uuid4().hex
    if not token(key) or any(r['key'] == key for r in old):
        raise Incomplete()
    store_id, _ = identity(rpc(SCHEDULE, {'op': 'status'}))
    r = {'schema': 1, 'key': key, 'state': 'pending'}
    save(r)  # Durable intent before the mutation, including a lost reply.
    reply = rpc(ACTIONS, {'op': 'call', 'name': 'set_timer', 'args': args,
                          'caller': {'everyone': True}})
    result = reply.get('result')
    if (not isinstance(result, dict) or result.get('status') != 'committed' or
            not all(positive(result.get(k)) for k in ('id', 'delivery', 'due_unix_ms'))):
        raise Incomplete()
    r.update({k: result[k] for k in ('id', 'delivery', 'due_unix_ms')})
    r['store_id'] = store_id
    # A store replacement during creation cannot establish ownership.
    found = rpc(SCHEDULE, {'op': 'get', 'id': r['id']})
    if identity(found)[0] != store_id or not same_item(found.get('item'), r):
        raise Incomplete()
    r['state'] = 'owned'
    save(r)
    return reply

def same_item(item, r):
    return isinstance(item, dict) and all(positive(item.get(k)) and item[k] == r[k] for k in ('id', 'delivery', 'due_unix_ms'))

def cleanup():
    todo = records()
    if any(r['state'] == 'pending' for r in todo):
        raise Incomplete()
    for r in todo:
        if r['state'] == 'done':
            continue
        for attempt in range(3):
            store_id, _ = identity(rpc(SCHEDULE, {'op': 'status'}))
            if store_id != r['store_id']:
                raise Incomplete()
            found = rpc(SCHEDULE, {'op': 'get', 'id': r['id']})
            if found.get('ok') is False and found.get('error') == 'not_found':
                if identity(rpc(SCHEDULE, {'op': 'status'}))[0] != r['store_id']:
                    raise Incomplete()
                # This exact item is no longer active; no cancellation is needed.
                break
            store_id, revision = identity(found)
            if store_id != r['store_id'] or not same_item(found.get('item'), r):
                raise Incomplete()
            reply = rpc(SCHEDULE, {'op': 'cancel', 'id': r['id'], 'guard': {
                'store_id': store_id, 'revision': revision, 'request_id': uuid.uuid4().hex}})
            if reply.get('ok') is False and reply.get('error') == 'conflict':
                continue  # Re-read identity/delivery after any concurrent change.
            if (identity(reply)[0] != store_id or reply.get('cancelled') is not True or
                    reply.get('id') != r['id'] or reply.get('delivery') != r['delivery']):
                raise Incomplete()
            break
        else:
            raise Incomplete()
        r['state'] = 'done'
        save(r)
    if any(r['state'] != 'done' for r in records()):
        raise Incomplete()

def token(value):
    return isinstance(value, str) and re.fullmatch('[0-9a-f]{32}', value) is not None

def stage_generation():
    st = STAGE.lstat()
    if STAGE.is_symlink() or st.st_uid != os.geteuid() or st.st_mode & 0o077:
        raise Incomplete()
    value = (STAGE / 'generation').read_text().strip()
    if not token(value) or (STAGE / 'closed').exists():
        raise Incomplete()
    return value

def install_owner(source):
    # Called only by staging while it holds the put-back lock; no timer mutation.
    STAGE.mkdir(mode=0o700)
    with (STAGE / 'worker.py').open('x') as stream:
        stream.write(source)
        stream.flush()
        os.fsync(stream.fileno())
    (STAGE / 'worker.py').chmod(0o400)
    generation = uuid.uuid4().hex
    with (STAGE / 'generation').open('x') as stream:
        stream.write(generation + '\n')
        stream.flush()
        os.fsync(stream.fileno())
    return generation

def dispatch(generation, args):
    if not token(generation) or generation != stage_generation():
        raise Incomplete()
    encoded = base64.b64encode(json.dumps(args, separators=(',', ':')).encode()).decode()
    if len(encoded) > 12000:
        raise Incomplete()
    key = uuid.uuid4().hex
    # A service, without --scope/--pipe/--pty, belongs to the manager, not SSH.
    command = ['systemd-run', '--quiet', '--wait', '--collect',
               '--unit=ee9784-timer-' + generation + '-' + key,
               '--description=Evaluation timer receipt', '--property=Type=exec',
               '--property=RuntimeMaxSec=60s', '--property=TimeoutStopSec=5s',
               '--property=KillMode=control-group', '--property=Restart=no',
               '--property=StandardInput=null', '--property=StandardOutput=null',
               '--property=StandardError=null', '/usr/bin/python3',
               str(STAGE / 'worker.py'), 'owned-create', generation, key, encoded]
    try:
        result = subprocess.run(command, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL, timeout=70)
    except subprocess.TimeoutExpired:
        # Killing the waiting CLI does not cancel or repeat the manager-owned work.
        raise Incomplete() from None
    if result.returncode != 0 or generation != stage_generation():
        raise Incomplete()
    with (ROOT / 'lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        matches = [r for r in records() if r['key'] == key and r['state'] == 'owned']
        if len(matches) != 1:
            raise Incomplete()
        r = matches[0]
        return {'result': dict(status='committed', **{k: r[k] for k in ('id', 'delivery', 'due_unix_ms')})}

def owned_create(generation, key, encoded):
    if not token(generation) or not token(key) or len(encoded) > 12000:
        raise Incomplete()
    args = json.loads(base64.b64decode(encoded, validate=True))
    # Same ordering as put-back: global lock, then receipt lock. A queued service
    # checks its generation only after acquiring the lock and cannot reopen it.
    with PUTBACK_LOCK.open('a') as outer:
        while True:
            try:
                fcntl.flock(outer, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                if time.monotonic() >= RUN_DEADLINE:
                    raise Incomplete()
                time.sleep(.05)
        if generation != stage_generation():
            raise Incomplete()
        with (ROOT / 'lock').open('a') as inner:
            fcntl.flock(inner, fcntl.LOCK_EX | fcntl.LOCK_NB)
            create(args, key=key)


def main():
    global RUN_DEADLINE
    RUN_DEADLINE = time.monotonic() + 60
    os.umask(0o077)
    if sys.argv[1:] == ['begin']:
        ROOT.mkdir(parents=True, exist_ok=True, mode=0o700)
    st = ROOT.lstat()
    if ROOT.is_symlink() or st.st_uid != os.geteuid() or st.st_mode & 0o077:
        raise Incomplete()
    if sys.argv[1:] != ['begin'] and (ROOT / 'format').read_text() != '1\n':
        raise Incomplete()
    if len(sys.argv) == 3 and sys.argv[1] == 'stage':
        print('RECEIPT-GENERATION ' + install_owner(sys.argv[2]))
        return
    if len(sys.argv) == 4 and sys.argv[1] == 'dispatch':
        print(json.dumps(dispatch(sys.argv[2], json.loads(sys.argv[3]))))
        return
    if len(sys.argv) == 5 and sys.argv[1] == 'owned-create':
        owned_create(*sys.argv[2:])
        return
    with (ROOT / 'lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if sys.argv[1:] != ['begin'] and (ROOT / 'format').read_text() != '1\n':
            raise Incomplete()
        if sys.argv[1:] == ['begin']:
            begin()
            print('TIMER-RECEIPTS-READY')
        elif len(sys.argv) == 3 and sys.argv[1] == 'create':
            print(json.dumps(create(json.loads(sys.argv[2]))))
        elif sys.argv[1:] == ['restore']:
            cleanup()
            print('TEST-MADE-LEFT 0 (receipt-owned timers)')
        else:
            raise Incomplete()

if __name__ == '__main__':
    try:
        main()
    except (Incomplete, OSError, ValueError, KeyError, TypeError):
        print('TIMER-RECEIPTS-INCOMPLETE', file=sys.stderr)
        sys.exit(9)
EVAL_RECEIPTS_PY
)
receipt() { sudo -n python3 -c "$RECEIPT_PY" "$@"; }
