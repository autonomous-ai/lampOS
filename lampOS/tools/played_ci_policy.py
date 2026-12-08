#!/usr/bin/python3
"""No process inspection or signals: only the audited desk-kit no-match query."""
import json
from pathlib import Path
import sys
import os

QUERY = ['-f', 'user-data-dir=/tmp/played-desk-kit/desk-kit-face-chrome']
ORDER = ['pgrep', 'pkill', 'pgrep', 'pgrep', 'pkill']


def decision(tool, args, suite):
    return suite == 'desk-kit' and tool in ('pgrep', 'pkill') and args == QUERY


def check_calls(suite, text):
    rows = [json.loads(line) for line in text.splitlines()]
    wanted = [{'tool': tool, 'args': QUERY, 'exit': 1} for tool in ORDER] if suite == 'desk-kit' else []
    if rows != wanted or any(type(row['exit']) is not int for row in rows):
        raise ValueError('process-policy calls differ from audited sequence: ' + suite)


def main():
    tool, args = Path(sys.argv[0]).name, sys.argv[1:]
    if decision(tool, args, os.environ.get('PLAYED_CI_SUITE')):
        with open('/policy/process.log', 'a') as stream:
            stream.write(json.dumps({'tool': tool, 'args': args, 'exit': 1}) + '\n')
        return 1  # No matches. No native pgrep/pkill, even for accepted calls.
    with open('/policy/deny.log', 'a') as stream:
        stream.write(json.dumps({'tool': tool, 'args': args}) + '\n')
    return 97


if __name__ == '__main__':
    sys.exit(main())
