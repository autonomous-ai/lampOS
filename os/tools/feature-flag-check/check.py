#!/usr/bin/env python3
"""Reject new PAI_* and LAMP_* behaviour switches in the proposed tree (#10584)."""
import re
import subprocess
import sys
from pathlib import PurePosixPath

def workspace(ref):
    # Base and head may straddle the workspace move.
    dirs = subprocess.check_output(["git", "ls-tree", "-d", "--name-only", ref], text=True)
    return "os" if "os" in dirs.splitlines() else "lampOS"



# The fallback is still executable, so a switch under either spelling counts.
# git grep uses extended POSIX regex, while the Python patterns capture the whole key.
GIT_KEY = r"(PAI|LAMP)_[A-Z0-9_]+"
KEY = r"(?:PAI|LAMP)_[A-Z0-9_]+"
# Injected getters often take a constant declared in another module. Count
# literal keys at their definition, independent of what the getter is called.
LITERAL = re.compile(r"""["'](""" + KEY + r""")["']""")
ASSIGN = re.compile(r"""\b(""" + KEY + r""")=["']?([\w.-]+)""")
SHELL = re.compile(r"\$\{?(" + KEY + r")\b")
BOOL = {"on", "off", "true", "false", "yes", "no", "enabled", "disabled", "1", "0"}
VALUE = re.compile(r"_(?:PORT|PATH|DIR|FILE|URL|SOCKET|SIZE|BYTES|MS|THREADS|MIND)$")


def sources(ref):
    """Read matching tracked blobs in one batch, including in shallow CI clones."""
    root = workspace(ref)
    roots = [f"{root}/{part}" for part in ("crates", "deploy/product", "deploy/units")]
    result = subprocess.run(
        ["git", "grep", "-lIzE", GIT_KEY, ref, "--", *roots], stdout=subprocess.PIPE,
    )
    if result.returncode not in (0, 1):  # 1 means an empty set
        result.check_returncode()
    paths = []
    for spec in result.stdout.split(b"\0"):
        if not spec:
            continue
        path = PurePosixPath(spec.decode().split(":", 1)[1])
        if "crates" in path.parts:
            if "src" not in path.parts or path.name == "tests.rs" or "tests" in path.parts:
                continue
            if path.suffix not in (".rs", ".sh", ".py"):
                continue
        elif path.suffix == ".md":
            continue
        if b"\n" in spec:
            raise ValueError("newline in product filename")
        paths.append((spec, path))
    data = subprocess.check_output(["git", "cat-file", "--batch"],
                                   input=b"".join(spec + b"\n" for spec, _ in paths))
    offset = 0
    for _, path in paths:
        end = data.index(b"\n", offset)
        _, kind, size = data[offset:end].split()
        if kind != b"blob":
            raise ValueError(f"expected a blob at {path}")
        offset = end + 1 + int(size)
        yield path, data[end + 1:offset].decode()
        offset += 1


def product_lines(source):
    """Skip standalone comments and conventional inline Rust test modules."""
    previous = ""
    test_indent = None
    for number, text in enumerate(source.splitlines(), 1):
        stripped = text.lstrip()
        if test_indent is not None:
            if text.rstrip() == test_indent + "}":
                test_indent = None
            continue
        if previous == "#[cfg(test)]" and re.fullmatch(r"mod \w+ \{", stripped):
            test_indent = text[:len(text) - len(stripped)]
        previous = stripped
        if ("PAI_" in text or "LAMP_" in text) and not stripped.startswith(("//", "/*", "*", "#", ";")):
            yield number, re.split(r"\s+(?://|#)\s*", text)[0]


def inventory(ref):
    """A key can be a setting in the base and a switch in the proposed tree."""
    values = set(settings(ref))
    flags = {}
    for path, source in sources(ref):
        for line, text in product_lines(source):
            for name in LITERAL.findall(text):
                if not (VALUE.search(name) or name in values) or boolean_use(source, line, name):
                    flags[name] = (path, line)
            for match in SHELL.finditer(text):
                name = match[1]
                if (not (VALUE.search(name) or name in values)
                        or re.match(r"""[-}'"]*\s*(?:[!=]=?|:-)\s*["']?(?:on|off|true|false|yes|no|1|0)\b""", text[match.end():])):
                    flags[name] = (path, line)
            for name, value in ASSIGN.findall(text):
                value = value.lower()
                if value in BOOL and not (value in ("0", "1") and VALUE.search(name)):
                    flags[name] = (path, line)
    return flags


def settings(ref):
    page = subprocess.check_output(["git", "show", f"{ref}:{workspace(ref)}/docs/switches.md"], text=True)
    for row in page.splitlines():
        cells = [s.strip().strip("`") for s in row.strip().strip("|").split("|")]
        if len(cells) == 9 and cells[-1] == "setting":
            yield cells[0]


HELPER = re.compile(r'\b(?:on|enabled|flag|switch)\s*\(\s*(?:\w+::)*"?$')


def boolean_use(source, line, name):
    """Check both sides of an argument, literal or stored in a constant."""
    offset = len(source) - len(source.split("\n", line - 1)[-1])
    start = source.index(name, offset)
    declaration = re.search(r"\bconst\s+(\w+)\s*:[^=]+=\s*\"$", source[source.rfind(";", 0, start) + 1:start])
    if declaration:
        ident = re.escape(declaration[1])
        return any(argument_is_bool(source, m.start(), m.end())
                   for m in re.finditer(rf"\b{ident}\b", source))
    return argument_is_bool(source, start, start + len(name))


def argument_is_bool(source, start, end):
    if HELPER.search(source, source.rfind(";", 0, start) + 1, start):
        return True
    # A simulator can set dozens of keys in one vector literal.
    expr = LITERAL.split(source[end:].split(";", 1)[0], maxsplit=1)[0]
    if re.search(r'\.(?:is_ok|is_err|is_some|is_none)\s*\(|parse\s*::\s*<bool>|'
                 r'"(?:on|off|yes|no|true|false|enabled|disabled)"', expr, re.I):
        return True
    # A numeric default passed to parse::<u16>() is a port value. Explicit
    # comparisons and patterns against "0" or "1" are still switch reads.
    return bool(re.search(r'"[01]"', expr) and
                (re.search(r'==|!=|(?:Some|Ok)\s*\(', expr) or
                 not re.search(r'parse\s*::\s*<\s*(?:[iu](?:8|16|32|64|128|size)|f32|f64)\s*>', expr)))


def check(base, head):
    before = inventory(base)
    after = inventory(head)
    # Match the installed rename in one direction only. The updater keeps
    # its namespace. The cloud's UPDATE_NOW and voice's UPDATE_AUTO_SAY
    # are product settings despite sharing that prefix.
    migrated = {"PAI_" + name[len("LAMP_"):] for name in before
                if name.startswith("LAMP_") and
                (not name.startswith("LAMP_UPDATE_") or name in {"LAMP_UPDATE_NOW", "LAMP_UPDATE_AUTO_SAY"})}
    added = sorted(after.keys() - before.keys() - migrated)
    for name in added:
        path, line = after[name]
        print(f"{path}:{line}: new switch {name}. Remove the flag. "
              "Document a genuine value in docs/switches.md as a setting.")
    print(f"New PAI_* or LAMP_* switches: {len(added)}")
    return int(bool(added))


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("usage: check.py BASE HEAD")
    sys.exit(check(*sys.argv[1:]))
