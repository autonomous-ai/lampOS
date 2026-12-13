"""Host-side retained keys and numeric replies for the staged Schedule fixture."""
import json
import os
from pathlib import Path
import shlex
import uuid

SOURCE = 'b253b431b53145ef865be2141a5f6c2ba698c3dc'
BINARY_SHA = 'fc3e2024ad43d055f382fb85e9fb17b2cb7aee641b86642207876b5b52b523b0'
WRAPPER_SHA = '67bda2f6e2d5365bf0278f9889f2ab6060a9ea0af838700119aa78986efa83fb'
DISPATCH_SHA = '3cbe15357c2faa0d7a7c7f4a30b2f510873a71cc070804306c333e3a5810a140'
STAGE = '/var/lib/ee9784-ab/recovery-assets'
FIELDS = {'code', 'delivery', 'due_unix_ms', 'id', 'revision', 'state', 'version'}


def token(value):
    return isinstance(value, str) and len(value) == 32 and all(c in '0123456789abcdef' for c in value)


def metadata():
    return dict(kind='direct_schedule', source=SOURCE, binary_sha256=BINARY_SHA,
                wrapper_sha256=WRAPPER_SHA, dispatcher_sha256=DISPATCH_SHA)


def durable_new(path, value):
    # A retained key is written before SSH. Exclusive creation never replaces
    # another invocation's intent or interprets an old reply as a new one.
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'w') as stream:
        json.dump(value, stream, sort_keys=True, separators=(',', ':'), allow_nan=False)
        stream.write('\n')
        stream.flush()
        os.fsync(stream.fileno())
    directory = os.open(path.parent, os.O_RDONLY)
    try:
        os.fsync(directory)
    finally:
        os.close(directory)


def owned_receipt(stdout):
    def unique_fields(pairs):
        value = {}
        for field, number in pairs:
            if field in value:
                raise ValueError()
            value[field] = number
        return value

    try:
        if not isinstance(stdout, str) or len(stdout) > 180:
            raise ValueError()
        value = json.loads(stdout, object_pairs_hook=unique_fields)
        if not isinstance(value, dict) or set(value) != FIELDS:
            raise ValueError()
        if any(type(n) is not int for n in value.values()):
            raise ValueError()
        if (value['code'], value['delivery'], value['state'], value['version']) != (0, 1, 1, 1):
            raise ValueError()
        if any(not 0 < value[field] <= 2**64-1 for field in ('id', 'revision', 'due_unix_ms')):
            raise ValueError()
        return value
    except (ValueError, TypeError, KeyError):
        raise RuntimeError('timer creation receipt incomplete') from None


def dispatch(generation, log_path, transport):
    """transport returns (exit, stdout, stderr); it never retries the request."""
    if not token(generation) or not log_path:
        raise RuntimeError('timer creation generation or output incomplete')
    key = uuid.uuid4().hex
    prefix = Path(str(log_path) + '.timer-' + key)
    intent = dict(metadata(), generation=generation, key=key, state='requested')
    try:
        durable_new(Path(str(prefix) + '.intent.json'), intent)
    except (OSError, ValueError):
        raise RuntimeError('timer creation intent incomplete') from None
    command = shlex.join(['sudo', '-n', '/usr/bin/timeout', '--signal=KILL', '75s',
                          '/bin/sh', STAGE + '/timer-dispatch.sh',
                          STAGE + '/timer-generation.sh', WRAPPER_SHA,
                          STAGE + '/recovery-timer', BINARY_SHA, generation, key])
    try:
        status, stdout, stderr = transport(command, 80)
    except (OSError, TimeoutError, UnicodeError):
        raise RuntimeError('timer creation transport incomplete') from None
    if status != 0 or stderr:
        raise RuntimeError('timer creation transport incomplete')
    if not isinstance(stdout, str) or len(stdout) > 264:
        raise RuntimeError('timer creation correlation incomplete')
    reply = stdout.splitlines()
    if len(reply) != 2 or reply[0] != 'TIMER-CREATED ' + generation + ' ' + key:
        raise RuntimeError('timer creation correlation incomplete')
    receipt = owned_receipt(reply[1])
    try:
        durable_new(Path(str(prefix) + '.receipt.json'), dict(intent, state='owned', receipt=receipt))
    except (OSError, ValueError):
        raise RuntimeError('timer creation receipt persistence incomplete') from None
    # Preserve the scorer's existing numeric Actions-shaped envelope. No label
    # or service output is added to the host evidence.
    return json.dumps({'result': dict(status='committed', **{
        field: receipt[field] for field in ('id', 'delivery', 'due_unix_ms')})})
