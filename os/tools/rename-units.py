#!/usr/bin/env python3
"""Emit unit references as JSON lines, or verify a replay against a Git base.

Run from any directory. --check reads the working tree without changing it.
Use the last pre-replay commit as --base, including hand-written compatibility
changes. Environment key aliases are checked by the settings pass.
"""
import argparse
import collections
import io
import json
from pathlib import Path
import re
import subprocess
import tarfile

ROOT = Path(__file__).resolve().parents[2]
PRODUCT = 'os/deploy/product/'
UPDATE = 'os/crates/update/src/'
EXT = ('.target', '.slice', '.socket', '.service', '.timer', '.path')
# The writer and Harness installer run the fixed updater. The other three
# are product services even though the updater generates their unit text.
GENERATED = {
    'writer_unit': 'lamp-update-writer.service',
    'harness_install': 'lamp-update-harness.service',
    'openclaw_install': 'lamp-openclaw-gateway.service',
    'hermes_gateway': 'lamp-hermes-gateway.service',
    'tap_install': 'lamp-skill-start-dir.service',
}
EDGES = set('After Before Wants Requires BindsTo Requisite PartOf Conflicts '
            'OnFailure OnSuccess Sockets Unit Service WantedBy RequiredBy '
            'Slice Also Alias Upholds Triggers'.split())
IDENTITIES = set('User Group SocketUser SocketGroup SupplementaryGroups'.split())
DIRECTORIES = set('StateDirectory RuntimeDirectory ConfigurationDirectory '
                  'LogsDirectory CacheDirectory'.split())
# Match paths whole, including specifiers and environment expansions. Keep
# condition, credential and command prefixes out of the path.
TOKEN = re.compile(r'https?://[^\s\'"]+|(?:%S|/)[\w.%@/{}$+-]+|'
                   r'(?<![\w.-])(?:lamp(?:os|OS|app)?|pai(?:app)?)(?:[-./][\w.%@/-]+)?')
PROTECTED = ('/opt/lampOS/update', '/etc/lampOS/update', '/etc/lampOS/update.env',
             '/var/lib/lampos-update', '/run/lampos-update',
             '/usr/local/lib/lampos/lamp-update-back')


def mapped(value):
    if Path(value).name.startswith('lamp-update') or value in ('lamp-4ace', 'lamp-52e6'):
        return value
    if value.startswith(('http://', 'https://')):
        return value
    if any(value == p or value.startswith(p + '/') for p in PROTECTED):
        return value
    if value.startswith('/run/lampos-update-'):
        return value
    # One component for DynamicUser and StateDirectory, including %i.
    value = re.sub(r'(^|/)lampapp-', r'\1paiapp-', value)
    value = re.sub(r'(^|/)(lampOS|lampos)(?=$|[./-])', r'\1pai', value)
    return re.sub(r'(^|/)lamp-(?!4ace/|52e6/)', r'\1pai-', value)


def sources(base):
    def git(*args):
        return subprocess.check_output(['git', *args], cwd=ROOT)
    paths = git('ls-tree', '-r', '--name-only', base).decode().splitlines()
    files = [p for p in paths if '/docs/' not in p and '/tests/' not in p
             and (p.endswith(EXT) or (p.endswith('.conf') and
                  ('/systemd/system/' in p or p.startswith(('os/deploy/robots/', PRODUCT)))
                  and '/settings/' not in p))]
    files.extend(UPDATE + stem + '.rs' for stem in GENERATED)
    with tarfile.open(fileobj=io.BytesIO(git('archive', base, '--', *files))) as archive:
        for item in archive:
            if item.isfile():
                yield item.name, archive.extractfile(item).read().decode()


def directives(path, text):
    rust = path.endswith('.rs')
    inside = not rust
    for number, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if rust:
            if line == '[Unit]' or line.startswith('pub const START_DIR_LINES:'):
                inside = True
            if line == '";':
                inside = False
            if line.startswith('pub const CONTROL_LINES:'):
                inside = True
                line = line.split('"', 1)[1]
            if not inside:
                continue
            line = line.split(r'\n', 1)[0]
        if not line or line.startswith(('#', ';', '[')):
            continue
        if path.endswith('/lampos.conf') or path.endswith('/pai.conf'):
            yield number, 'tmpfiles', line
        elif '=' in line:
            key, value = line.split('=', 1)
            if key != 'Description':
                yield number, key, value
        if rust and raw.endswith('";'):
            inside = False


def references(path, text):
    name = Path(path).name
    if path.endswith('.rs'):
        name = GENERATED[Path(path).stem]
        names = re.findall(r'pub const (?:START_)?UNIT: &str = "([^"]+)";', text)
        if len(names) != 1:
            raise ValueError(f'{path}: expected one generated unit name')
        name = names[0]
        if Path(path).stem in ('hermes_gateway', 'openclaw_install', 'tap_install'):
            field = 'START_WANTS' if Path(path).stem == 'tap_install' else 'WANTS'
            for match in re.finditer(rf'^pub const {field}: &str =\s*"([^"]+)";', text, re.M):
                yield text.count('\n', 0, match.start()) + 1, field, match[1]
    if name.endswith(EXT):
        yield 0, 'unit', name
    for line, key, value in directives(path, text):
        if key in EDGES | IDENTITIES | DIRECTORIES:
            for word in value.split():
                yield line, key, word
        else:
            for token in TOKEN.findall(value):
                if token.startswith(('lamp', 'pai', '/', '%S', 'http')) and (
                        'lamp' in token or 'pai' in token or token.endswith('.sock')
                        or key.startswith('Exec') or key == 'ListenStream'):
                    yield line, key, token


def inventory(path, text):
    fixed = Path(path).name.startswith('lamp-update') or Path(path).stem in (
        'harness_install', 'writer_unit')
    for line, kind, old in references(path, text):
        if path == PRODUCT + 'lampos.conf' and kind == 'tmpfiles' and old == '/run/lampos-bus':
            # Keep the directory and refer back to it from the new root link.
            for reason in ('updater directory', 'alias target'):
                yield dict(file=path, line=line, kind=kind, old=old, new=old,
                           action='keep', reason=reason)
        if path == PRODUCT + 'lampos.conf' and kind == 'tmpfiles' and old == '/run/lampos-agent':
            for socket in (old + '/agent.sock', mapped(old) + '/agent.sock'):
                yield dict(file=path, line=line, kind=kind, old=old, new=socket,
                           action='alias', reason='previous local agent socket')
        new = old if fixed else mapped(old)
        reason = 'updater' if fixed or old.startswith(PROTECTED) else (
            'product' if new != old else 'unchanged')
        yield dict(file=path, line=line, kind=kind, old=old, new=new,
                   action='keep' if old == new else 'change', reason=reason)


def check(path, text, rows):
    target = ROOT / mapped(path)
    if target.is_symlink() or not target.is_file():
        return [f'{target}: expected a regular file']
    errors = []
    original = ROOT / path
    if original.name in ('lampos-parts.slice', 'lampos.slice') or original.name.startswith('lamp-update'):
        if original.is_symlink() or not original.is_file() or original.read_bytes() != text.encode():
            errors.append(f'{path}: missing, linked or changed protected original')
    elif target != original and (original.exists() or original.is_symlink()):
        errors.append(f'{path}: duplicate old file')
    current = target.read_text()
    if Path(path).stem in ('writer_unit', 'harness_install'):
        if (
                [(k, v) for _, k, v in directives(path, current)] !=
                [(k, v) for _, k, v in directives(path, text)]):
            errors.append(f'{path}: protected generated directives changed')
    expected = collections.Counter((r['kind'], r['new']) for r in rows)
    if path == PRODUCT + 'lampos.conf':
        bus = [line.split() for line in current.splitlines()
               if line.split()[1:2] in (['/run/pai-bus'], ['/run/lampos-bus'])]
        if bus != [['d', '/run/lampos-bus', '2770', 'root', 'pai', '-'],
                   ['L', '/run/pai-bus', '-', '-', '-', '-', '/run/lampos-bus']]:
            errors.append(f'{target}: fixed updater and product must share one bus root')
        if ('tmpfiles', '/run/lampos-agent/agent.sock') in expected:
            alias = [line.split() for line in current.splitlines()
                     if line.split()[1:2] == ['/run/lampos-agent/agent.sock']]
            if alias != [['L+', '/run/lampos-agent/agent.sock', '-', '-', '-', '-', '/run/pai-agent/agent.sock']]:
                errors.append(f'{target}: previous agent socket must link to the current socket')
    actual = collections.Counter((k, v) for _, k, v in references(str(target), current))
    if target.stem in ('hermes_gateway', 'openclaw_install', 'tap_install'):
        units = [v for k, v in actual if k == 'unit']
        targets = [v for k, v in actual if k == 'WantedBy']
        links = [v for k, v in actual.elements() if k in ('WANTS', 'START_WANTS')]
        if (len(units) != 1 or len(targets) != 1
                or links != [f'/etc/systemd/system/{targets[0]}.wants/{units[0]}']):
            errors.append(f'{path}: generated enable link must match WantedBy and unit name')
    for label, diff in [('missing', expected - actual), ('unexpected', actual - expected)]:
        for (key, value), count in diff.items():
            errors.append(f'{target}: {label} {key} {value} x{count}')
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--base', default='64f4a6417b')
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    errors = []
    for path, text in sources(args.base):
        rows = list(inventory(path, text))
        if args.check:
            errors.extend(check(path, text, rows))
        else:
            for row in rows:
                print(json.dumps(row))
    if errors:
        raise SystemExit('\n'.join(errors))


if __name__ == '__main__':
    main()
