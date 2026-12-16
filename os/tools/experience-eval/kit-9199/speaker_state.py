"""Bounded speaker volume/mute reads and conditional volume changes.

This helper is synchronous. It neither owns playback nor provides recovery after
runner death. It never changes the output-muted property.
"""
import argparse
import re
import shlex
import subprocess
import sys


class Incomplete(Exception):
    pass


def volume(value):
    if type(value) is not int or not 0 <= value <= 100:
        raise Incomplete()
    return value


def script(operation, expected=None, target=None):
    if operation not in ('get', 'set'):
        raise Incomplete()
    header = '-- ee9784-speaker get'
    body = 'return showState("STATE", beforeState)'
    if operation == 'set':
        expected, target = volume(expected), volume(target)
        header = f'-- ee9784-speaker set {expected} {target}'
        body = f'''if (output muted of beforeState) or ((output volume of beforeState) is not {expected}) then
    return showState("KEPT", beforeState)
end if
set volume output volume {target}
set afterState to get volume settings
if ((output volume of afterState) is not {target}) or (output muted of afterState) then
    return "INCOMPLETE"
end if
return showState("SET", afterState)'''
    return header + '''
on showState(kind, settings)
    return kind & " " & ((output volume of settings) as text) & " " & ((output muted of settings) as text)
end showState
set beforeState to get volume settings
if class of (output volume of beforeState) is not integer then return "INCOMPLETE"
if class of (output muted of beforeState) is not boolean then return "INCOMPLETE"
''' + body + '\n'


def parse(reply):
    match = re.fullmatch(r'(STATE|SET|KEPT) ([0-9]{1,3}) (true|false)', reply.strip())
    if not match:
        raise Incomplete()
    kind, value, muted = match.groups()
    return kind, volume(int(value)), muted == 'true'


def invoke(operation, expected=None, target=None, host=None, control_path=None):
    source = script(operation, expected, target)
    command = ['osascript', '-e', source]
    if host:
        if not control_path:
            raise Incomplete()
        command = ['ssh', '-n', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5',
                   '-o', 'ServerAliveInterval=3', '-o', 'ServerAliveCountMax=2',
                   '-o', 'ControlMaster=auto', '-o', 'ControlPath=' + control_path,
                   '-o', 'ControlPersist=10m', '--', host, shlex.join(command)]
    try:
        reply = subprocess.run(command, text=True, capture_output=True, timeout=15)
    except (OSError, subprocess.TimeoutExpired):
        # A timed-out client does not establish completion on the speaker Mac.
        raise Incomplete() from None
    if reply.returncode != 0:
        raise Incomplete()
    kind, value, muted = parse(reply.stdout)
    if operation == 'get' and kind != 'STATE':
        raise Incomplete()
    if operation == 'set' and (kind not in ('SET', 'KEPT') or
                               (kind == 'SET' and (value != target or muted))):
        raise Incomplete()
    return f'{kind} {value} {str(muted).lower()}'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--host')
    parser.add_argument('--control-path')
    parser.add_argument('operation', choices=['get', 'set'])
    parser.add_argument('expected', nargs='?', type=int)
    parser.add_argument('target', nargs='?', type=int)
    args = parser.parse_args()
    try:
        print(invoke(args.operation, args.expected, args.target, args.host, args.control_path))
    except Incomplete:
        print('INCOMPLETE')
        return 9
    return 0


if __name__ == '__main__':
    sys.exit(main())
