#!/usr/bin/env python3.12
"""The lamp developer reference: every topic and service a developer can use.

    python3.12 dev/reference/gen.py              # write topics.md, services.md, README.md
    python3.12 dev/reference/gen.py --check      # exit 1 if they are not what the sources say now
    python3.12 dev/reference/gen.py --capture    # refresh examples.json from a lamp, read-only

Everything comes from the lamp's own sources, read fresh each run:

- the declarations: every `*_topics()` catalogue in `crates/msgs`, and every
  type there with a `TOPIC` and a `declaration()` outside them, evaluated by
  compiling a small Rust program against `lamp-msgs` itself (type, kind,
  version, period, lifespan exactly as the code has them);
- the fields: the message types' Rust definitions in `crates/msgs` (and
  `lamp_bus::logging` for `Log`), with their doc comments;
- what each topic means: the tables in `docs/msgs.md`;
- who publishes and who listens: the tables in `docs/bus.md`;
- the services: `dev/bridge/src/services.rs` (names, sockets, limits);
- real example payloads: `examples.json`, captured from a lamp through the
  bridge by `--capture` (subscribe only: nothing is published, no service is
  called, the camera is never read) and redacted as it is captured.

A source whose shape changed (a table without its columns, a catalogue the
generator cannot call, a service it does not describe) stops the run with
why, never a quietly wrong page.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path

HERE = Path(__file__).resolve().parent
LAMPOS = HERE.parent.parent
MSGS = LAMPOS / "crates/msgs/src"
BUS_LOGGING = LAMPOS / "crates/bus/src/logging.rs"
MSGS_DOC = LAMPOS / "docs/msgs.md"
BUS_DOC = LAMPOS / "docs/bus.md"
SERVICES_RS = LAMPOS / "dev/bridge/src/services.rs"
EXAMPLES = HERE / "examples.json"
OUTPUTS = ("topics.md", "services.md", "README.md")


class SourceChanged(Exception):
    """A source no longer has the shape the generator reads."""


def need(condition: object, why: str) -> None:
    if not condition:
        raise SourceChanged(why)


def rel(path: Path) -> str:
    try:
        return str(path.relative_to(LAMPOS))
    except ValueError:
        return str(path)


# ---------------------------------------------------------------------------
# Rust source, read as text: comments and strings told apart from code.
# ---------------------------------------------------------------------------


def code_mask(text: str) -> list[bool]:
    """For each character, whether it is code (not in a comment or string)."""
    return scan(text)[0]


def string_literals(text: str) -> list[str]:
    """The string literals of the code: never a quoted word in a comment."""
    return scan(text)[1]


def scan(text: str) -> tuple[list[bool], list[str]]:
    literals: list[str] = []
    mask = [True] * len(text)
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            for k in range(i, j):
                mask[k] = False
            i = j
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            for k in range(i, j):
                mask[k] = False
            i = j
        elif c == "r" and re.match(r'r#*"', text[i:i + 10]) and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
            hashes = len(re.match(r"r(#*)\"", text[i:]).group(1))
            end = text.find('"' + "#" * hashes, i + 2 + hashes)
            end = n if end < 0 else end + 1 + hashes
            literals.append(text[i + 2 + hashes:end - 1 - hashes])
            for k in range(i, end):
                mask[k] = False
            i = end
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            literals.append(text[i + 1:j])
            for k in range(i, min(j + 1, n)):
                mask[k] = False
            i = j + 1
        elif c == "'" and re.match(r"'(\\.|[^\\'])'", text[i:i + 4]):
            m = re.match(r"'(\\.|[^\\'])'", text[i:i + 4])
            for k in range(i, i + len(m.group(0))):
                mask[k] = False
            i += len(m.group(0))
        else:
            i += 1
    return mask, literals


def matching_brace(text: str, mask: list[bool], open_at: int) -> int:
    """The index of the `}` that closes the `{` at `open_at`."""
    depth = 0
    for i in range(open_at, len(text)):
        if not mask[i]:
            continue
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
            if depth == 0:
                return i
    raise SourceChanged(f"an unclosed brace at byte {open_at}")


def without_tests(text: str) -> str:
    """The source with every `#[cfg(test)]` module cut out."""
    mask = code_mask(text)
    cuts = []
    for m in re.finditer(r"#\[cfg\(test\)\]\s*(?:pub\s+)?mod\s+\w+\s*\{", text):
        if not mask[m.start()]:
            continue
        brace = m.end() - 1
        cuts.append((m.start(), matching_brace(text, mask, brace) + 1))
    for start, end in reversed(cuts):
        text = text[:start] + text[end:]
    return text


@dataclass
class Field:
    name: str
    rust: str
    doc: str
    optional: bool


@dataclass
class Struct:
    name: str
    doc: str
    fields: list[Field]
    file: str
    transparent: bool = False
    tuple_of: str | None = None


@dataclass
class Enum:
    name: str
    doc: str
    values: list[tuple[str, str]]  # wire value, its doc
    file: str
    tagged: str | None = None


@dataclass
class TypeInfo:
    rust: str
    module: str
    type_name: str | None = None
    topics: list[str] = field(default_factory=list)
    has_declaration: bool = False


def snake(name: str) -> str:
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def renamed(name: str, rule: str | None) -> str:
    if rule is None:
        return name
    words = snake(name).split("_")
    return {
        "snake_case": "_".join(words),
        "lowercase": "".join(words),
        "UPPERCASE": "".join(words).upper(),
        "kebab-case": "-".join(words),
        "SCREAMING_SNAKE_CASE": "_".join(words).upper(),
        "camelCase": words[0] + "".join(w.title() for w in words[1:]),
        "PascalCase": "".join(w.title() for w in words),
    }.get(rule, name)


def field_renamed(name: str, rule: str | None) -> str:
    if rule is None:
        return name
    words = name.split("_")
    return {
        "snake_case": name,
        "lowercase": name.replace("_", ""),
        "camelCase": words[0] + "".join(w.title() for w in words[1:]),
        "kebab-case": name.replace("_", "-"),
        "PascalCase": "".join(w.title() for w in words),
        "SCREAMING_SNAKE_CASE": name.upper(),
    }.get(rule, name)


def doc_before(lines: list[str], index: int) -> tuple[str, list[str]]:
    """The doc comment and the attributes on the lines just above `index`."""
    doc: list[str] = []
    attrs: list[str] = []
    i = index - 1
    while i >= 0:
        line = lines[i].strip()
        if line.startswith("///"):
            doc.insert(0, line[3:].strip())
        elif line.startswith("#["):
            attrs.insert(0, line)
        elif line.startswith("//") or line == "":
            if line == "" and doc:
                break
        else:
            break
        i -= 1
    return " ".join(doc).strip(), attrs


def serde_attr(attrs: list[str], key: str) -> str | None:
    for attr in attrs:
        m = re.search(rf'{key}\s*=\s*"([^"]+)"', attr)
        if m and "serde" in attr:
            return m.group(1)
    return None


def split_top(text: str, sep: str = ",") -> list[str]:
    """`text` split at `sep` outside <>, (), [] and {}."""
    parts, depth, start = [], 0, 0
    for i, c in enumerate(text):
        if c in "<([{":
            depth += 1
        elif c in ">)]}":
            depth -= 1
        elif c == sep and depth == 0:
            parts.append(text[start:i])
            start = i + 1
    parts.append(text[start:])
    return [p for p in (p.strip() for p in parts) if p]


def parse_fields(body: str) -> list[tuple[str, str, str, list[str]]]:
    """Each `pub name: Type` of a struct body, with its doc and attributes."""
    out = []
    lines = body.split("\n")
    i = 0
    while i < len(lines):
        m = re.match(r"\s*pub(?:\([^)]*\))?\s+(?:r#)?(\w+)\s*:\s*(.*)$", lines[i])
        if not m:
            i += 1
            continue
        name, rust = m.group(1), m.group(2)
        j = i
        # A type over several lines: on until its brackets close.
        while sum(rust.count(c) for c in "<([") > sum(rust.count(c) for c in ">)]") and j + 1 < len(lines):
            j += 1
            rust += " " + lines[j].strip()
        rust = re.sub(r"\s*//.*$", "", rust).rstrip().rstrip(",").strip()
        doc, attrs = doc_before(lines, i)
        out.append((name, rust, doc, attrs))
        i = j + 1
    return out


class Rust:
    """The message types and catalogues of `crates/msgs`, from its source."""

    def __init__(self) -> None:
        self.structs: dict[str, Struct] = {}
        self.enums: dict[str, Enum] = {}
        self.types: dict[str, TypeInfo] = {}
        self.catalogues: list[tuple[str, str]] = []  # (path to call, function)
        self.literals: set[str] = set()
        self.reexports, self.public_mods = self._exports()
        files = sorted(MSGS.rglob("*.rs"))
        need(files, f"no Rust sources in {rel(MSGS)}")
        for path in files:
            if path.name.endswith("_tests.rs"):
                continue
            self._read(path, self._module_of(path))
        self._read(BUS_LOGGING, "lamp_bus::logging")
        need(self.catalogues, "no *_topics() catalogue found in crates/msgs")
        # The body's own words (its joints' names) are machine words too.
        for path in sorted((LAMPOS / "crates/body/src").rglob("*.rs")):
            if not path.name.endswith("_tests.rs"):
                self.literals.update(
                    v for v in string_literals(without_tests(path.read_text()))
                    if re.fullmatch(r"[a-z0-9_.:+-]{1,64}", v)
                )

    def _exports(self) -> tuple[dict[str, set[str] | None], set[str]]:
        lib = (MSGS / "lib.rs").read_text()
        reexports: dict[str, set[str] | None] = {}
        for m in re.finditer(r"^pub use (\w+)::\*;", lib, re.M):
            reexports[m.group(1)] = None
        for m in re.finditer(r"^pub use (\w+)::\{([^}]*)\};", lib, re.M):
            names = {n.strip() for n in m.group(2).split(",") if n.strip()}
            reexports.setdefault(m.group(1), set())
            if reexports[m.group(1)] is not None:
                reexports[m.group(1)] |= names
        public = set(re.findall(r"^pub mod (\w+);", lib, re.M))
        need(reexports, "lib.rs of lamp-msgs re-exports no module")
        return reexports, public

    @staticmethod
    def _module_of(path: Path) -> str:
        relative = path.relative_to(MSGS)
        if relative == Path("lib.rs"):
            return ""
        parts = list(relative.with_suffix("").parts)
        if parts[-1] == "mod":
            parts.pop()
        return "::".join(parts)

    def path_of(self, module: str, name: str) -> str | None:
        """How a program outside the crate names `name` of `module`."""
        if module == "lamp_bus::logging":
            return f"lamp_msgs::{name}" if name in ("Log", "LogLevel") else None
        if module == "":
            return f"lamp_msgs::{name}"
        top = module.split("::")[0]
        if top in self.reexports and (self.reexports[top] is None or name in self.reexports[top]):
            return f"lamp_msgs::{name}"
        if top in self.public_mods and "::" not in module:
            return f"lamp_msgs::{module}::{name}"
        return None

    def _read(self, path: Path, module: str) -> None:
        text = without_tests(path.read_text())
        mask, literals = scan(text)
        # Machine words only: lower-case tokens, names with a `/` (types,
        # topics) and short upper-case codes (`S16LE`). A capitalised word
        # (a voice's name, such as a stock voice's) could be a person's, and is not kept.
        self.literals.update(
            v for v in literals
            if re.fullmatch(r"[a-z0-9_.:+-]{1,64}", v)
            or re.fullmatch(r"[A-Za-z0-9_.:+-]{1,64}/[A-Za-z0-9_./:+-]{1,64}", v)
            or re.fullmatch(r"[A-Z0-9_]{2,16}", v)
        )
        for m in re.finditer(r"pub fn (\w+_topics)\(\)\s*->\s*Vec<\(&'static str,\s*(?:lamp_bus::)?Declaration\)>", text):
            if not mask[m.start()]:
                continue
            call = self.path_of(module, m.group(1))
            need(call, f"{rel(path)}: {m.group(1)}() is not reachable from outside lamp-msgs")
            self.catalogues.append((call, m.group(1)))
        lines_all = text.split("\n")
        starts = [0]
        for line in lines_all:
            starts.append(starts[-1] + len(line) + 1)

        def line_of(offset: int) -> int:
            lo, hi = 0, len(starts) - 1
            while lo < hi:
                mid = (lo + hi + 1) // 2
                if starts[mid] <= offset:
                    lo = mid
                else:
                    hi = mid - 1
            return lo

        for m in re.finditer(r"pub struct (\w+)(?:<[^>{]*>)?\s*(\{|\()", text):
            if not mask[m.start()]:
                continue
            name = m.group(1)
            doc, attrs = doc_before(lines_all, line_of(m.start()))
            rule = serde_attr(attrs, "rename_all")
            if m.group(2) == "(":
                end = text.find(");", m.end())
                inner = text[m.end():end]
                inner = re.sub(r"^\s*pub\s+", "", inner.strip())
                self.structs[name] = Struct(name, doc, [], rel(path), transparent=True, tuple_of=inner)
                continue
            close = matching_brace(text, mask, m.end() - 1)
            body = text[m.end():close]
            fields = []
            for fname, rust, fdoc, fattrs in parse_fields(body):
                if any("skip" in a and "serde" in a and "skip_serializing_if" not in a for a in fattrs if re.search(r"\bskip\b", a)):
                    continue
                wire = serde_attr(fattrs, "rename") or field_renamed(fname, rule)
                if any("flatten" in a for a in fattrs):
                    wire = f"(the fields of {rust})"
                optional = rust.startswith("Option<") or any("skip_serializing_if" in a or "default" in a for a in fattrs if "serde" in a)
                fields.append(Field(wire, rust, fdoc, optional))
            transparent = any("transparent" in a for a in attrs)
            self.structs[name] = Struct(name, doc, fields, rel(path), transparent=transparent)
        for m in re.finditer(r"pub enum (\w+)(?:<[^>{]*>)?\s*\{", text):
            if not mask[m.start()]:
                continue
            name = m.group(1)
            doc, attrs = doc_before(lines_all, line_of(m.start()))
            rule = serde_attr(attrs, "rename_all")
            tag = serde_attr(attrs, "tag")
            close = matching_brace(text, mask, m.end() - 1)
            body = text[m.end():close]
            body_mask = code_mask(body)
            values = []
            depth = 0
            lines = body.split("\n")
            offset = 0
            for idx, line in enumerate(lines):
                stripped = line.strip()
                if depth == 0:
                    vm = re.match(r"(\w+)\s*(?:[({,=]|$)", stripped)
                    if vm and not stripped.startswith(("#", "//")) and vm.group(1)[0].isupper():
                        vdoc, vattrs = doc_before(lines, idx)
                        wire = serde_attr(vattrs, "rename") or renamed(vm.group(1), rule)
                        if not any(re.search(r"\bskip\b", a) for a in vattrs if "serde" in a):
                            values.append((wire, vdoc))
                for k, c in enumerate(line):
                    pos = offset + k
                    if pos < len(body_mask) and body_mask[pos]:
                        if c in "{(":
                            depth += 1
                        elif c in "})":
                            depth -= 1
                offset += len(line) + 1
            self.enums[name] = Enum(name, doc, values, rel(path), tagged=tag)
            self.literals.update(v for v, _ in values)
        for m in re.finditer(r"impl (\w+)\s*\{", text):
            if not mask[m.start()]:
                continue
            close = matching_brace(text, mask, m.end() - 1)
            body = text[m.end():close]
            info = self.types.get(m.group(1)) or TypeInfo(m.group(1), module)
            tm = re.search(r'pub const TYPE: &str = "([^"]+)";', body)
            if tm:
                info.type_name = tm.group(1)
            topic = re.search(r'pub const TOPIC: &str = "([^"]+)";', body)
            if topic:
                info.topics.append(topic.group(1))
            topics = re.search(r"pub const TOPICS: \[&str; \d+\] = \[([^\]]*)\];", body)
            if topics:
                info.topics += re.findall(r'"([^"]+)"', topics.group(1))
            if re.search(r"pub fn declaration\(\)\s*->\s*(?:lamp_bus::)?Declaration", body):
                info.has_declaration = True
            if tm or topic or topics or info.has_declaration:
                self.types[m.group(1)] = info

    def struct_for(self, type_name: str) -> str | None:
        """The Rust type that a bus type name (`lamp_msgs/JointState`) is."""
        for info in self.types.values():
            if info.type_name == type_name:
                return info.rust
        last = type_name.rsplit("/", 1)[-1]
        return last if last in self.structs or last in self.enums else None


# ---------------------------------------------------------------------------
# The declarations, as lamp-msgs itself evaluates them.
# ---------------------------------------------------------------------------


def toolchain() -> list[str]:
    channel = re.search(r'channel\s*=\s*"([^"]+)"', (LAMPOS / "rust-toolchain.toml").read_text())
    need(channel, "rust-toolchain.toml names no channel")
    return ["cargo", f"+{channel.group(1)}"]


def declarations(rust: Rust) -> list[dict]:
    """Every catalogued topic, and every typed topic outside the catalogues,
    with its declaration, from a program built against lamp-msgs."""
    extra = []
    for info in sorted(rust.types.values(), key=lambda i: i.rust):
        if info.topics and info.has_declaration:
            call = rust.path_of(info.module, info.rust)
            if call:
                extra.append((call, info.topics))
    lines = ["fn main() {", "    let mut out = Vec::new();"]
    for call, function in rust.catalogues:
        lines.append(
            f'    for (topic, declaration) in {call}() {{ out.push(serde_json::json!({{"from": "{function}", '
            f'"topic": topic, "declaration": declaration}})); }}'
        )
    for call, topics in extra:
        for topic in topics:
            lines.append(
                f'    out.push(serde_json::json!({{"from": "{call.split("::")[-1]}::declaration", '
                f'"topic": "{topic}", "declaration": {call}::declaration()}}));'
            )
    lines += ['    println!("{}", serde_json::Value::Array(out));', "}"]
    work = Path(os.environ.get("LAMP_REFERENCE_BUILD", Path(tempfile.gettempdir()) / "lamp-reference-dump"))
    (work / "src").mkdir(parents=True, exist_ok=True)
    (work / "Cargo.toml").write_text(
        "[package]\nname = \"lamp-reference-dump\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n"
        f"[dependencies]\nlamp-msgs = {{ path = {json.dumps(str(LAMPOS / 'crates/msgs'))} }}\n"
        "serde_json = \"1\"\n\n[workspace]\n"
    )
    if not (work / "Cargo.lock").exists():
        shutil.copy(LAMPOS / "Cargo.lock", work / "Cargo.lock")
    main = "\n".join(lines) + "\n"
    if not (work / "src/main.rs").exists() or (work / "src/main.rs").read_text() != main:
        (work / "src/main.rs").write_text(main)
    run = subprocess.run(
        toolchain() + ["run", "--quiet", "--offline", "--manifest-path", str(work / "Cargo.toml")],
        capture_output=True,
        text=True,
        env={**os.environ, "CARGO_TARGET_DIR": str(work / "target")},
    )
    need(run.returncode == 0, "the program that reads lamp-msgs' declarations did not build or run:\n" + run.stderr[-3000:])
    found = json.loads(run.stdout)
    need(found, "lamp-msgs declares no topic")
    return found


# ---------------------------------------------------------------------------
# The docs' tables.
# ---------------------------------------------------------------------------


def tables(path: Path) -> list[tuple[list[str], list[list[str]]]]:
    """Every Markdown table in `path`: its header cells and rows."""
    out = []
    lines = path.read_text().split("\n")
    i = 0
    while i < len(lines) - 1:
        if lines[i].startswith("|") and re.match(r"\|\s*-{3}", lines[i + 1]):
            header = cells(lines[i])
            rows = []
            j = i + 2
            while j < len(lines) and lines[j].startswith("|"):
                rows.append(cells(lines[j]))
                j += 1
            out.append((header, rows))
            i = j
        else:
            i += 1
    return out


def cells(line: str) -> list[str]:
    parts, current, code = [], "", False
    for c in line.strip().strip("|"):
        if c == "`":
            code = not code
        if c == "|" and not code:
            parts.append(current.strip())
            current = ""
        else:
            current += c
    parts.append(current.strip())
    return parts


def plain(markdown: str) -> str:
    """A table cell as one plain line: links to their text."""
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", markdown)
    return re.sub(r"\s+", " ", text).strip()


def topics_in(cell: str) -> list[str]:
    return [t for t in re.findall(r"`([a-z][a-z0-9_]*(?:/[a-z][a-z0-9_]*)+)`", cell)]


def msgs_meanings() -> dict[str, str]:
    """Each topic's meaning, from docs/msgs.md's `| Type | Topic | ...` tables."""
    out: dict[str, str] = {}
    found = 0
    for header, rows in tables(MSGS_DOC):
        if len(header) >= 3 and header[0] == "Type" and header[1] == "Topic":
            found += 1
            for row in rows:
                if len(row) != len(header):
                    continue
                for topic in topics_in(row[1]):
                    out.setdefault(topic, plain(row[-1]))
    need(found >= 3, f"{rel(MSGS_DOC)} no longer has its `| Type | Topic | ...` tables")
    return out


def bus_map() -> dict[str, dict[str, list[str]]]:
    """Who publishes each topic and who reads it, from docs/bus.md's tables."""
    out: dict[str, dict[str, list[str]]] = {}
    found = 0
    for header, rows in tables(BUS_DOC):
        if not header or header[0] != "Topic":
            continue
        publisher = next((i for i, h in enumerate(header) if h == "Published by"), None)
        reader = next((i for i, h in enumerate(header) if h in ("Read by", "Intended reader", "Intended readers")), None)
        carries = next((i for i, h in enumerate(header) if h == "What it carries"), None)
        if publisher is None:
            continue
        found += 1
        for row in rows:
            if len(row) != len(header):
                continue
            for topic in topics_in(row[0]):
                entry = out.setdefault(topic, {"publishers": [], "readers": [], "carries": []})
                for key, column in (("publishers", publisher), ("readers", reader), ("carries", carries)):
                    if column is not None and plain(row[column]) and plain(row[column]) not in entry[key]:
                        entry[key].append(plain(row[column]))
    need(found >= 5, f"{rel(BUS_DOC)} no longer has its `| Topic | ... | Published by | ...` tables")
    return out


# ---------------------------------------------------------------------------
# The bridge's services, as the bridge has them.
# ---------------------------------------------------------------------------


def bridge() -> dict:
    text = SERVICES_RS.read_text()
    names = re.findall(r'Self::(\w+) => "([a-z_]+/[a-z_]+)"', text)
    need(names, f"{rel(SERVICES_RS)} names no service")
    consts = dict(re.findall(r"const (\w+): \w+ = ([^;]+);", text))
    strings = dict(re.findall(r'pub const (\w+): &str = "([^"]+)";', text))
    sockets = dict(re.findall(r'(\w+): run\.join\("([^"]+)"\)', text))
    need(sockets, f"{rel(SERVICES_RS)}: Sockets::under names no socket")

    def duration(name: str) -> str:
        value = consts.get(name)
        need(value, f"{rel(SERVICES_RS)} has no {name}")
        m = re.fullmatch(r"Duration::from_(secs|millis)\((\d+)\)", value.strip())
        if m:
            return f"{m.group(2)} {'s' if m.group(1) == 'secs' else 'ms'}"
        return value.replace("_", ",")

    def number(name: str) -> int:
        value = consts.get(name)
        need(value, f"{rel(SERVICES_RS)} has no {name}")
        return eval(value.replace("_", ""), {"__builtins__": {}})  # integer arithmetic only

    return {
        "names": [n for _, n in names],
        "sockets": sockets,
        "say_expires_ms": number("SAY_EXPIRES_MS"),
        "connect": duration("CONNECT_WITHIN"),
        "datagram": duration("DATAGRAM_WITHIN"),
        "line": duration("LINE_WITHIN"),
        "think_fast": duration("THINK_FAST_WITHIN"),
        "socket_default_ms": number("SOCKET_WITHIN_MS"),
        "socket_longest_ms": number("SOCKET_LONGEST_MS"),
        "most_lines": number("MOST_LINES"),
        "most_reply": number("MOST_REPLY_BYTES"),
        "no_such_socket": strings.get("NO_SUCH_SOCKET"),
        "memory_closed": strings.get("MEMORY_CLOSED"),
    }


# ---------------------------------------------------------------------------
# Capture: a lamp's own messages, read through its bridge, redacted.
# ---------------------------------------------------------------------------

GUID = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
# Never read: a picture of the room may hold a person.
NEVER_READ = {"camera/jpeg"}
# Strings under these keys are words, or say where or who: never kept.
WORD_KEYS = {
    "text", "words", "heard", "said", "line", "lines", "prompt", "reply", "answer", "note",
    "title", "transcript", "summary", "untrusted", "query", "message", "email", "ssid",
    "address", "ip", "host", "hostname", "url", "path", "account", "user", "unit",
}
# Strings under these keys may name a person: kept only when the lamp's own
# code has the very word (a joint's name, a part's).
NAME_KEYS = {"name", "names", "person", "person_id", "people", "who", "speaker", "voice_id", "face_id"}
REDACTED = "<redacted>"
# Real captures are kept only for these machine topics: what the lamp's own
# parts measure of themselves. Every other topic's example is made up from
# its type, and a topic about people or presence never has a real one: a
# capture says whether a person was at the desk, and this goes in a public
# repository. `generate()` refuses an examples.json that breaks this.
MACHINE_TOPICS = ("body/joint_states", "body/limits", "light/", "air/state", "board/")
PEOPLE_TOPICS = (
    "room/", "humans/", "people/", "faces/", "voice/heard", "voice/said", "attention/", "eyes/",
)


def real_kept(topic: str) -> bool:
    """Whether a real capture of `topic` may be kept."""
    machine = any(topic == p or (p.endswith("/") and topic.startswith(p)) for p in MACHINE_TOPICS)
    people = any(topic == p or (p.endswith("/") and topic.startswith(p)) for p in PEOPLE_TOPICS)
    return machine and not people
MOST_ITEMS = 8


class WebSocket:
    """A WebSocket client with the standard library alone, enough for the
    bridge: text and binary frames, ping, close."""

    def __init__(self, url: str, timeout: float = 10) -> None:
        m = re.fullmatch(r"ws://([^/:]+):(\d+)/?", url)
        need(m, f"{url}: a ws://HOST:PORT url, please")
        host, port = m.group(1), int(m.group(2))
        self.sock = socket.create_connection((host, port), timeout=timeout)
        key = base64.b64encode(os.urandom(16))
        self.sock.sendall(
            b"GET / HTTP/1.1\r\nHost: %s:%d\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            b"Sec-WebSocket-Key: %s\r\nSec-WebSocket-Version: 13\r\n"
            b"Sec-WebSocket-Protocol: foxglove.websocket.v1\r\n\r\n" % (host.encode(), port, key)
        )
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = self.sock.recv(4096)
            need(chunk, "the bridge closed the connection during the handshake")
            head += chunk
        head, self.buffer = head.split(b"\r\n\r\n", 1)
        need(head.startswith(b"HTTP/1.1 101"), f"the bridge refused the WebSocket: {head[:80]!r}")
        accept = base64.b64encode(hashlib.sha1(key + GUID).digest())
        need(accept in head, "the bridge's handshake answer does not match")

    def send(self, text: str) -> None:
        payload = text.encode()
        mask = os.urandom(4)
        head = bytes([0x81])
        n = len(payload)
        if n < 126:
            head += bytes([0x80 | n])
        elif n < 65536:
            head += bytes([0x80 | 126]) + struct.pack(">H", n)
        else:
            head += bytes([0x80 | 127]) + struct.pack(">Q", n)
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        self.sock.sendall(head + mask + masked)

    def _read(self, n: int) -> bytes:
        while len(self.buffer) < n:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise ConnectionError("the bridge closed the connection")
            self.buffer += chunk
        out, self.buffer = self.buffer[:n], self.buffer[n:]
        return out

    def recv(self, until: float) -> tuple[int, bytes] | None:
        """The next whole message before `until` (a time.monotonic()), or None."""
        message, opcode = b"", None
        while True:
            left = until - time.monotonic()
            if left <= 0 and not self.buffer:
                return None
            self.sock.settimeout(max(left, 0.001))
            try:
                b0, b1 = self._read(2)
            except (socket.timeout, TimeoutError):
                return None
            self.sock.settimeout(30)
            n = b1 & 0x7F
            if n == 126:
                n = struct.unpack(">H", self._read(2))[0]
            elif n == 127:
                n = struct.unpack(">Q", self._read(8))[0]
            mask = self._read(4) if b1 & 0x80 else None
            payload = self._read(n)
            if mask:
                payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
            op = b0 & 0x0F
            if op == 0x9:  # ping: answered at once
                self.sock.sendall(bytes([0x8A, 0x80 | len(payload)]) + b"\0\0\0\0" + payload)
                continue
            if op == 0xA:
                continue
            if op == 0x8:
                raise ConnectionError("the bridge closed the connection")
            if op in (0x1, 0x2):
                opcode, message = op, payload
            else:
                message += payload
            if b0 & 0x80:
                return opcode, message

    def close(self) -> None:
        try:
            self.sock.sendall(bytes([0x88, 0x80]) + b"\0\0\0\0")
        finally:
            self.sock.close()


def redact(value: object, safe: set[str], key: str | None = None) -> object:
    """A payload as it may be shown: a string only when the lamp's own source
    has it (an enum's value, a name in the code) and it is under no key that
    holds words; long lists cut; sound left out. A name is kept only when the
    lamp's code has that very word (a joint's, a part's)."""
    if isinstance(value, dict):
        out = {}
        for k, v in value.items():
            if k == "pcm_b64" and isinstance(v, str):
                out[k] = f"<{len(base64.b64decode(v))} bytes of samples, not kept>"
            elif k == "data_b64" and isinstance(v, str):
                out[k] = f"<{len(base64.b64decode(v))} bytes, not kept>"
            else:
                out[k] = redact(v, safe, k)
        return out
    if isinstance(value, list):
        items = [redact(v, safe, key) for v in value[:MOST_ITEMS]]
        if len(value) > MOST_ITEMS:
            items.append(f"<{len(value) - MOST_ITEMS} more>")
        return items
    if isinstance(value, str):
        lowered = (key or "").lower()
        if lowered in WORD_KEYS or lowered.endswith(("_text", "_words", "_path")):
            return REDACTED
        return value if value in safe else REDACTED
    return value


def capture(url: str, seconds: float, batch: int) -> None:
    """Every topic's kept value and a few seconds of what it says, read-only
    through the bridge: `subscribe` and `unsubscribe` only. Nothing is
    published and no service is called."""
    rust = Rust()
    safe = set(rust.literals)
    ws = WebSocket(url)
    channels: dict[int, dict] = {}
    started = time.monotonic()
    while time.monotonic() - started < 3:
        got = ws.recv(time.monotonic() + 0.5)
        if got and got[0] == 1:
            message = json.loads(got[1])
            if message.get("op") == "advertise":
                for channel in message["channels"]:
                    channels[channel["id"]] = channel
    need(channels, "the bridge advertised no channel")
    safe |= {c["topic"] for c in channels.values()} | {c["schemaName"] for c in channels.values()}
    wanted = sorted((c for c in channels.values() if c["topic"] not in NEVER_READ), key=lambda c: c["topic"])
    captured: dict[str, dict] = {}
    subscription = 0
    for start in range(0, len(wanted), batch):
        group = wanted[start:start + batch]
        ids = {}
        for channel in group:
            subscription += 1
            ids[subscription] = channel
        ws.send(json.dumps({"op": "subscribe", "subscriptions": [{"id": i, "channelId": c["id"]} for i, c in ids.items()]}))
        heard: dict[int, list] = {i: [] for i in ids}
        refused = []
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            got = ws.recv(until)
            if not got:
                break
            opcode, data = got
            if opcode == 2 and data[0] == 1:
                sub, at_ns = struct.unpack("<IQ", data[1:13])
                if sub in heard and len(heard[sub]) < 400:
                    try:
                        heard[sub].append((at_ns, json.loads(data[13:])))
                    except ValueError:
                        heard[sub].append((at_ns, "<not JSON>"))
            elif opcode == 1:
                message = json.loads(data)
                if message.get("op") == "status" and message.get("level", 0) >= 2:
                    refused.append(message.get("message", ""))
        ws.send(json.dumps({"op": "unsubscribe", "subscriptionIds": list(ids)}))
        time.sleep(0.5)
        for sub, channel in ids.items():
            got = heard[sub]
            kind = channel.get("lamp_kind")
            entry: dict = {"type": channel["schemaName"], "count": len(got), "seconds": seconds}
            if kind:
                entry["lamp_kind"] = kind
            # Only a machine topic keeps what it said (MACHINE_TOPICS).
            if got and real_kept(channel["topic"]):
                entry["example"] = redact(got[0][1], safe)
                if len(got) > 1:
                    entry["later"] = redact(got[-1][1], safe)
            captured[channel["topic"]] = entry
        if refused:
            print(f"gen.py: the bridge refused some subscriptions: {refused[:3]}", file=sys.stderr)
    ws.close()
    EXAMPLES.write_text(json.dumps({
        "captured": time.strftime("%Y-%m-%d"),
        "how": f"subscribed for {seconds:g} s, {batch} topics at a time, through the bridge; nothing published, no service called, no picture read",
        "topics": captured,
    }, indent=1, sort_keys=True) + "\n")
    print(f"gen.py: {len(captured)} topics captured into {rel(EXAMPLES)}")


# ---------------------------------------------------------------------------
# What the pages say.
# ---------------------------------------------------------------------------

GROUPS = [
    ("Body", "The arm and head: where the joints are, what moves them, how the lamp holds itself.",
     ("body/", "expression/", "mood/", "character/")),
    ("Senses", "What the lamp hears, sees and feels: microphones, sounds, its name, touch, buttons and the air.",
     ("mic1/", "mic2/", "ears/", "name/", "stop/", "eyes/", "camera/", "controls/", "air/", "attention/")),
    ("People and the room", "Who is at the desk, what they are doing, and how the room is.",
     ("humans/", "room/")),
    ("Voice", "The conversation: the voice's state and turns, what it heard and said, and the speaker.",
     ("voice/", "speaker/", "speaker1/", "selftest/speaker")),
    ("Light", "The ring: the light asked for, the light shown, and who outranks whom.",
     ("light/", "output/", "ring/")),
    ("Brain", "Deciding, remembering and working: the policy, the world, tasks, skills, apps, the schedule and memory.",
     ("policy/", "world/", "tasks/", "skills/", "apps/", "addon/", "schedule/", "memory/", "goals/", "chat/",
      "messages/", "actions/", "think/", "onboarding/", "attachments/", "devices/", "reports/")),
    ("Privacy", "The slide and the privacy the parts keep.",
     ("privacy/",)),
    ("System", "Health, heat, power, updates and the lamp's own state.",
     ("lamp/", "board/", "diagnostics", "logs", "update/", "account/", "selftest/")),
]
OTHER = ("Other", "Topics no group above takes.", ())


def group_of(topic: str) -> str:
    for name, _, prefixes in GROUPS:
        if any(topic == p.rstrip("/") or topic.startswith(p) for p in prefixes):
            return name
    return OTHER[0]


def anchor(topic: str) -> str:
    return "topic-" + re.sub(r"[^a-z0-9_]+", "-", topic).strip("-")


def first_sentence(text: str) -> str:
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text or "").strip()
    # A rustdoc link, [`Type::NAME`], as the code it names.
    text = re.sub(r"\[(`[^`]+`)\](?!\()", r"\1", text)
    text = text.replace("|", "\\|")
    if not text:
        return ""
    m = re.match(r"(.+?[.!?])(\s|$)", text)
    out = m.group(1) if m else text
    return out if len(out) <= 200 else out[:197].rstrip() + "…"


SUFFIX_UNITS = [
    ("_unix_ms", "ms since 1970"), ("_unix_s", "s since 1970"), ("_us", "µs"), ("_ms", "ms"),
    ("_s", "s"), ("_c", "°C"), ("_db", "dB"), ("_ppm", "ppm"), ("_hz", "Hz"), ("_mm", "mm"), ("_m", "m"),
]
DOC_UNITS = [
    (r"\bfrom 0 to 1\b|\b0 to 1\b|\b0\.0 to 1\.0\b", "0 to 1"), (r"\bfrom -1 to \+?1\b|-1 to \+?1", "-1 to 1"),
    (r"radians a second", "rad/s"), (r"\bradians?\b", "rad"), (r"degrees Celsius|°C", "°C"),
    (r"milliseconds since 1970", "ms since 1970"), (r"seconds since 1970", "s since 1970"),
    (r"\bmicroseconds\b", "µs"), (r"\bmilliseconds\b", "ms"), (r"\bin seconds\b", "s"),
    (r"\bhertz\b|\bHz\b", "Hz"), (r"\bdBFS\b", "dBFS"), (r"\bdecibels?\b|\bdB\b", "dB"),
    (r"\bppm\b", "ppm"), (r"µg/m³|micrograms", "µg/m³"), (r"\bper ?cent\b", "%"),
    (r"\bmillimetres?\b", "mm"), (r"\bmetres?\b", "m"), (r"\bpixels?\b", "px"),
    (r"servo's own counts|\bcounts\b", "counts"), (r"\bbytes\b", "bytes"),
    (r"fractions? of", "0 to 1"),
]


def unit_of(name: str, doc: str) -> str:
    for suffix, unit in SUFFIX_UNITS:
        if name.endswith(suffix):
            return unit
    # What the first sentence says first: a later one may name another
    # field's unit, or ROS's (`newton metres`).
    for text in (first_sentence(doc), doc or ""):
        for pattern, unit in DOC_UNITS:
            if re.search(pattern, text):
                return unit
    return ""


class Page:
    """The two pages and the shared types they point to."""

    def __init__(self, rust: Rust) -> None:
        self.rust = rust
        self.shared: dict[str, None] = {}

    def type_text(self, rust_type: str) -> str:
        t = rust_type.replace(" ", "")
        m = re.fullmatch(r"Option<(.+)>", t)
        if m:
            return self.type_text(m.group(1))
        m = re.fullmatch(r"(?:Box|Arc|Rc|Cow<'static,)<(.+)>", t) or re.fullmatch(r"Cow<'\w+,(.+)>", t)
        if m:
            return self.type_text(m.group(1))
        m = re.fullmatch(r"(?:Vec|VecDeque|BTreeSet|HashSet)<(.+)>", t) or re.fullmatch(r"\[(.+);\w+\]", t)
        if m:
            return "list of " + self.type_text(m.group(1))
        m = re.fullmatch(r"(?:BTreeMap|HashMap)<([^,]+),(.+)>", t)
        if m:
            return "object of " + self.type_text(m.group(2))
        if t.startswith("(") and t.endswith(")"):
            return "list [" + ", ".join(self.type_text(p) for p in split_top(t[1:-1])) + "]"
        base = t.split("::")[-1]
        if base in ("String", "str", "&str", "&'staticstr", "PathBuf", "Uuid"):
            return "string"
        if base == "bool":
            return "boolean"
        if base in ("f32", "f64"):
            return "number"
        if re.fullmatch(r"[iu](8|16|32|64|128|size)", base):
            return "integer"
        if base in ("Value", "Map<String,Value>"):
            return "any JSON"
        if base in self.rust.enums:
            enum = self.rust.enums[base]
            values = [v for v, _ in enum.values]
            if enum.tagged:
                self.shared[base] = None
                return f"object, see [`{base}`](#type-{base.lower()})"
            if 0 < len(values) <= 8 and all(re.fullmatch(r"[A-Za-z0-9_-]+", v) for v in values):
                return "one of " + ", ".join(f"`{v}`" for v in values)
            self.shared[base] = None
            return f"string, see [`{base}`](#type-{base.lower()})"
        if base in self.rust.structs:
            struct = self.rust.structs[base]
            if struct.tuple_of is not None:
                return self.type_text(struct.tuple_of)
            self.shared[base] = None
            return f"object, see [`{base}`](#type-{base.lower()})"
        return f"`{base}`"

    def example(self, rust_type: str, depth: int = 0) -> object:
        """Made-up values of `rust_type`'s shape: plainly not a capture."""
        t = rust_type.replace(" ", "")
        if depth > 5:
            return {}
        for wrapper in (r"Option<(.+)>", r"(?:Box|Arc|Rc)<(.+)>", r"Cow<'\w+,(.+)>"):
            m = re.fullmatch(wrapper, t)
            if m:
                return self.example(m.group(1), depth)
        m = re.fullmatch(r"(?:Vec|VecDeque|BTreeSet|HashSet)<(.+)>", t) or re.fullmatch(r"\[(.+);\w+\]", t)
        if m:
            return [self.example(m.group(1), depth + 1)]
        m = re.fullmatch(r"(?:BTreeMap|HashMap)<([^,]+),(.+)>", t)
        if m:
            return {"example": self.example(m.group(2), depth + 1)}
        if t.startswith("(") and t.endswith(")"):
            return [self.example(p, depth + 1) for p in split_top(t[1:-1])]
        base = t.split("::")[-1]
        if base in ("String", "str", "&str", "&'staticstr", "PathBuf", "Uuid"):
            return "example"
        if base == "bool":
            return True
        if base in ("f32", "f64"):
            return 0.5
        if re.fullmatch(r"[iu](8|16|32|64|128|size)", base):
            return 1
        if base in ("Value", "Map<String,Value>"):
            return {}
        if base in self.rust.enums:
            enum = self.rust.enums[base]
            if not enum.values:
                return "example"
            return {enum.tagged: enum.values[0][0]} if enum.tagged else enum.values[0][0]
        if base in self.rust.structs:
            struct = self.rust.structs[base]
            if struct.tuple_of is not None:
                return self.example(struct.tuple_of, depth + 1)
            return {f.name: self.example(f.rust, depth + 1) for f in struct.fields if not f.name.startswith("(")}
        return "example"

    def fields_table(self, struct: Struct) -> list[str]:
        if struct.tuple_of is not None:
            return [f"The value itself: {self.type_text(struct.tuple_of)}."]
        if not struct.fields:
            return ["No fields: the message is `{}`."]
        rows = ["| Field | Type | Unit | Meaning |", "|---|---|---|---|"]
        for f in struct.fields:
            kind = self.type_text(f.rust)
            if f.optional:
                kind += " (may be absent)"
            rows.append(f"| `{f.name}` | {kind} | {unit_of(f.name, f.doc) or '—'} | {first_sentence(f.doc) or '—'} |")
        return rows


def rate_text(declaration: dict | None) -> str:
    if not declaration:
        return "—"
    parts = []
    if declaration.get("period_ms"):
        period = declaration["period_ms"]
        parts.append(f"at least every {period / 1000:g} s" if period >= 1000 else f"at least every {period} ms")
    if declaration.get("lifespan_ms"):
        life = declaration["lifespan_ms"]
        parts.append(f"each good for {life / 1000:g} s" if life >= 1000 else f"each good for {life} ms")
    return "; ".join(parts) or "as it happens"


def measured_text(seen: dict | None) -> str:
    if not seen:
        return "not seen on the lamp read"
    if not seen.get("count"):
        return f"none in {seen['seconds']:g} s"
    per = seen["count"] / seen["seconds"]
    return f"{per:.2g} a second" if per >= 0.95 else f"{seen['count']} in {seen['seconds']:g} s"


def render(rust: Rust, found: list[dict], meanings: dict[str, str], who: dict, services: dict, examples: dict) -> dict[str, str]:
    declared: dict[str, dict] = {}
    sources: dict[str, list[str]] = {}
    for entry in found:
        declared.setdefault(entry["topic"], entry["declaration"])
        sources.setdefault(entry["topic"], []).append(entry["from"])
    seen = examples.get("topics", {})
    made = {
        "camera/jpeg": {"type": "foxglove.CompressedImage", "kind": "event", "rate": "about 5 a second while the eyes' camera is open",
                        "meaning": "The eyes' newest frame as a JPEG, made by the bridge from the eyes' frame file (never put on the bus). `{timestamp:{sec,nsec}, frame_id:\"camera\", data:<base64 JPEG>, format:\"jpeg\"}`.",
                        "who": ("the bridge, from `lamp-eyes`' newest frame", "Mirror, Foxglove's Image panel, any client")},
        "think/slow/events": {"type": "json", "kind": "event", "rate": "as a job goes",
                              "meaning": "Events of a job handed to the lamp's agent with `think/slow`, made by the bridge (`dev/bridge/src/slow.rs`).",
                              "who": ("the bridge's `think/slow`", "any client that asked")},
    }
    topics = sorted(set(declared) | set(seen) | set(made))
    page = Page(rust)
    grouped: dict[str, list[str]] = {}
    for topic in topics:
        grouped.setdefault(group_of(topic), []).append(topic)
    order = [g for g, _, _ in GROUPS] + [OTHER[0]]
    blurbs = {g: b for g, b, _ in GROUPS} | {OTHER[0]: OTHER[1]}
    captured = examples.get("captured", "never")

    lines = [
        "# The lamp's topics",
        "",
        "Every topic a developer can read and write through the bridge (`ws://<lamp>:8765`, "
        "[services.md](services.md) for what to call). Generated by `gen.py` from the lamp's own sources; "
        f"example payloads were read from a lamp on {captured}, redacted (see [README.md](README.md)). "
        "Do not edit by hand: run `python3.12 dev/reference/gen.py`.",
        "",
        "From a laptop, with the kit's Python library (`import lamp`):",
        "",
        "```python",
        "import lamp",
        "",
        'with lamp.connect("lamp-xxxx.local"):                    # your lamp\'s name or address',
        '    print(lamp.latest("room/presence"))                  # a latest topic\'s kept value, or None',
        '    for state in lamp.listen("voice/state", seconds=3):  # its kept value, then each new one, for 3 s',
        "        print(state)",
        '    lamp.publish("my/topic", {"x": 1})                   # any topic',
        "```",
        "",
        "**Kind.** A `latest` topic keeps its newest value: a new listener gets it at once, then each new one. "
        "An `event` topic keeps nothing: a listener gets what happens from then on. The bridge says it in each "
        "channel's `lamp_kind` (`unknown` for an undeclared topic). **Rate** is what the publisher promises "
        "(`period`) and how long a value means anything (`lifespan`); **seen** is what one lamp sent while it was read.",
        "",
        "**Made by the bridge**, not on the bus: `camera/jpeg` (the eyes' newest frame), `think/slow/events`, "
        "and for each deployed program `apps/<name>/log` (`{stream, line, ts}`, see [services.md](services.md#"
        + anchor("apps/deploy") + ")).",
        "",
        "## Index",
        "",
    ]
    for group in order:
        if group not in grouped:
            continue
        lines.append(f"- **[{group}](#{group.lower().replace(' ', '-')})**: " + ", ".join(
            f"[`{t}`](#{anchor(t)})" for t in grouped[group]))
    for group in order:
        if group not in grouped:
            continue
        lines += ["", f"## {group}", "", blurbs[group], "",
                  "| Topic | Type | Kind | Rate | Seen | What it is |", "|---|---|---|---|---|---|"]
        for topic in grouped[group]:
            d = declared.get(topic)
            m = made.get(topic)
            kind = (d or {}).get("kind") or (m or {}).get("kind") or (seen.get(topic) or {}).get("lamp_kind") or "unknown"
            kind_type = (d or {}).get("type") or (m or {}).get("type") or (seen.get(topic) or {}).get("type") or "json"
            what = first_sentence(meanings.get(topic) or (m or {}).get("meaning") or "; ".join((who.get(topic) or {}).get("carries", [])) or "")
            lines.append(f"| [`{topic}`](#{anchor(topic)}) | `{kind_type}` | {kind} | "
                         f"{(m or {}).get('rate') or rate_text(d)} | {measured_text(seen.get(topic))} | {what or '—'} |")
        for topic in grouped[group]:
            d = declared.get(topic)
            m = made.get(topic)
            s = seen.get(topic)
            kind = (d or {}).get("kind") or (m or {}).get("kind") or (s or {}).get("lamp_kind") or "unknown"
            type_name = (d or {}).get("type") or (m or {}).get("type") or (s or {}).get("type") or "json"
            lines += ["", f'<a id="{anchor(topic)}"></a>', "", f"### `{topic}`", ""]
            facts = [f"**Type** `{type_name}`" + (f" v{d['version']}" if d and d.get("version") else ""),
                     f"**Kind** {kind}",
                     f"**Rate** {(m or {}).get('rate') or rate_text(d)}",
                     f"**Seen** {measured_text(s)}"]
            if d is None and m is None:
                facts.append("**Declared** by its publisher outside `lamp-msgs`' catalogues" if type_name not in ("json", "") else "**Declared** nowhere: the bus names no type")
            lines.append(" · ".join(facts))
            meaning = meanings.get(topic) or (m or {}).get("meaning") or "; ".join((who.get(topic) or {}).get("carries", []))
            rust_name = rust.struct_for(type_name) if type_name.startswith("lamp_") else None
            struct = rust.structs.get(rust_name) if rust_name else None
            if not meaning and struct:
                meaning = first_sentence(struct.doc)
            lines += ["", meaning or "—"]
            w = who.get(topic) or {}
            publishers = "; ".join(w.get("publishers", [])) or (m or {}).get("who", ("", ""))[0]
            readers = "; ".join(w.get("readers", [])) or ((m or {}).get("who", ("", ""))[1] if m else "")
            if publishers or readers:
                lines += ["", f"- **Published by:** {publishers or 'not said in docs/bus.md'}",
                          f"- **Listened to by:** {readers or 'not said in docs/bus.md'}"]
            if struct:
                lines += ["", f"Fields of `{rust_name}` (`{struct.file}`):", ""] + page.fields_table(struct)
            elif rust_name and rust_name in rust.enums:
                enum = rust.enums[rust_name]
                lines += ["", f"The value is a string, one of: " + ", ".join(f"`{v}`" for v, _ in enum.values) + "."]
            elif topic == "camera/jpeg":
                lines += ["", "| Field | Type | Unit | Meaning |", "|---|---|---|---|",
                          "| `timestamp` | object `{sec, nsec}` | s, ns since 1970 | When the frame was taken |",
                          "| `frame_id` | string | — | Always `camera` |",
                          "| `data` | string | base64 | The JPEG, about 320 by 240 |",
                          "| `format` | string | — | Always `jpeg` |"]
            if s and s.get("example") is not None and real_kept(topic):
                lines += ["", "Example, as a lamp sent it (redacted):", "", "```json",
                          json.dumps(s["example"], indent=2, ensure_ascii=False), "```"]
            elif topic == "camera/jpeg":
                lines += ["", "No example is kept: a picture of the room may hold a person."]
            elif rust_name:
                made_up = page.example(rust_name)
                if made_up is not None:
                    lines += ["", "Example values (made up from the type, not from a lamp):", "", "```json",
                              json.dumps(made_up, indent=2, ensure_ascii=False), "```"]
    if page.shared:
        lines += ["", "## Shared types", "", "Types the fields above point to, with their own fields."]
        done: set[str] = set()
        while True:
            pending = [name for name in page.shared if name not in done]
            if not pending:
                break
            for name in sorted(pending):
                done.add(name)
                lines += ["", f'<a id="type-{name.lower()}"></a>', "", f"### `{name}`", ""]
                if name in rust.structs:
                    struct = rust.structs[name]
                    if struct.doc:
                        lines += [first_sentence(struct.doc), ""]
                    lines += page.fields_table(struct)
                else:
                    enum = rust.enums[name]
                    if enum.doc:
                        lines += [first_sentence(enum.doc), ""]
                    if enum.tagged:
                        lines += [f"An object whose `{enum.tagged}` says which: " + ", ".join(f"`{v}`" for v, _ in enum.values) + "."]
                    else:
                        lines += ["| Value | Meaning |", "|---|---|"] + [f"| `{v}` | {first_sentence(doc) or '—'} |" for v, doc in enum.values]
    topics_md = "\n".join(lines) + "\n"
    return {"topics.md": topics_md, "services.md": render_services(services), "README.md": render_readme(examples, len(topics), services)}


# The services, as the bridge serves them: each request and answer, with an
# example. The names are checked against dev/bridge/src/services.rs.
SERVICES = {
    "voice/say": {
        "socket": "say",
        "does": "Say something. `text` is said exactly as written, straight to speech with no model, once nobody is talking with the lamp; the call answers when it is over.",
        "request": [
            ("text", "string", "The words, at most 900 bytes."),
            ("exact", "boolean", "`true` unless given: the words as written. `false` gives them to the voice's model, which says them in its own voice after a quiet (15 s after the last turn at normal priority)."),
            ("priority", "integer 0 to 9", "5 unless given; from 8 up a say needs only 1 s of quiet."),
            ("expires_in_ms", "integer", "How long the say may wait to begin: {say_expires_ms} unless given, at most 3,600,000."),
            ("quiet", "boolean", "With exact words: wait for the quiet a model's say waits for."),
            ("skill", "string", "Who asks: `bridge` unless given."),
            ("cue", "string", "In place of words: `hum`, the lamp's short hum."),
        ],
        "response": "The voice's outcome: `{\"outcome\":\"spoken\"}` once played whole; `dropped` (with `why`) when begun and not finished; `expired`; `refused` (with `why`) when it cannot be said now (paused, muted); `unsaid` (with `why`).",
        "example": ({"text": "Hello"}, {"outcome": "spoken"}),
        "also": ({"text": "Hello", "priority": 9}, {"outcome": "refused", "why": "the lamp is muted"}),
    },
    "body/mood": {
        "socket": "mood",
        "does": "Ask the body for a gesture, a mood or a move, as one datagram. The body plays it, or drops it and says why, on `body/gesture`.",
        "request": [
            ("gesture", "string", "A gesture by name, such as `nod`."),
            ("mood", "string", "A mood by name, with `level`."),
            ("level", "number", "How strongly, with `mood`."),
            ("move", "object", "A recorded move, played as the body checks it."),
        ],
        "response": "`{\"sent\":true}` once the datagram is taken: what became of it is on `body/gesture`.",
        "example": ({"gesture": "nod"}, {"sent": True}),
    },
    "body/gaze": {
        "socket": "gaze",
        "does": "Tell the body where a face is, as the eyes do: the body looks there while it may.",
        "request": [
            ("face", "object or null", "`{x, y, size, turned}`: the face's place as fractions of the picture, its size and whether it is turned to the lamp; `null` for none."),
        ],
        "response": "`{\"sent\":true}` once the datagram is taken.",
        "example": ({"face": {"x": 0.5, "y": 0.4, "size": 0.2, "turned": True}}, {"sent": True}),
    },
    "actions/call": {
        "socket": "actions",
        "does": "Call one of the executive's functions (the light, the volume, timers…): the same calls the voice's model makes. `actions/tools` lists them.",
        "request": [("name", "string", "The function's name."), ("args", "object", "Its arguments, as its `parameters` say; `{}` unless given.")],
        "response": "`{\"ok\":true,\"result\":…}` or `{\"ok\":false,\"error\":\"…\"}`, the executive's own answer.",
        "example": ({"name": "light_colour", "args": {"colour": "blue"}}, {"ok": True, "result": {"light": "blue"}}),
    },
    "actions/tools": {
        "socket": "actions",
        "does": "The executive's functions now, from its `tools.json`.",
        "request": [],
        "response": "`{\"tools\":[{\"name\",\"description\",\"parameters\"}…]}`.",
        "example": ({}, {"tools": [{"name": "light_on", "description": "…", "parameters": {"type": "object", "properties": {}}}]}),
    },
    "skills/call": {
        "socket": "skills",
        "does": "Call an installed skill's tool, as the voice does. `skills/tools` lists them.",
        "request": [("name", "string", "The tool's name."), ("args", "object", "Its arguments; `{}` unless given.")],
        "response": "`{\"ok\":true,\"result\":…}` or `{\"ok\":false,\"error\":\"…\"}`, the skill's own answer.",
        "example": ({"name": "dance", "args": {"style": "calm"}}, {"ok": True, "result": {"next": "…"}}),
    },
    "skills/tools": {
        "socket": "skills",
        "does": "The installed skills' tools now, from their `tools.json`.",
        "request": [],
        "response": "`{\"tools\":[…]}` as `actions/tools`.",
        "example": ({}, {"tools": [{"name": "dance", "description": "…", "parameters": {"type": "object"}}]}),
    },
    "schedule/call": {
        "socket": "schedule",
        "does": "Ask the schedule (timers and reminders), one line and its answer. Reads need no guard: `status`, `get`, `list`, `list_set`. A change (`set`, `cancel`, `snooze`, `ack`) needs the store's guard from `status`.",
        "request": [("op", "string", "`status`, `get`, `list`, `list_set`, `set`, `cancel`, `snooze`, `ack` or `noticed`."), ("…", "", "The op's own fields (docs/schedule.md).")],
        "response": "The schedule's answer as it gives it.",
        "example": ({"op": "status"}, {"ok": True, "store_id": "…", "revision": 7, "pending": 0}),
    },
    "memory/call": {
        "socket": "memory",
        "does": "Not open to the kit yet: memory's socket is its own user's alone. The call fails, saying so.",
        "request": [],
        "response": "Always a failed call: `{memory_closed}`.",
        "example": ({"op": "status"}, None),
    },
    "eyes/who": {
        "socket": "who",
        "does": "Ask the eyes about faces they know: remember the face at the lamp under a name, or forget one.",
        "request": [("remember", "string", "Take the face at the lamp as this name (it takes a few seconds)."), ("forget", "string", "Forget everything kept of this name.")],
        "response": "The eyes' answer: `{\"remembered\":NAME,\"replaced\":[]}`, `no_face`, `too_far`, `two_faces`, or `{\"forgot\":true}`.",
        "example": ({"forget": "<a name>"}, {"forgot": True}),
    },
    "tasks/call": {
        "socket": "tasks",
        "does": "Ask the tasks part (work handed to an agent) on its public socket, one line and its answer: `status`, `targets`, `list`, `get_task`, `get_progress`, `tasks_now`, and `prepare`, `cancel`, `observe` with a guard.",
        "request": [("op", "string", "The operation."), ("…", "", "Its fields (docs/tasks.md, \"Wire interface\").")],
        "response": "The tasks part's answer as it gives it.",
        "example": ({"op": "targets"}, {"ok": True, "targets": [{"alias": "lamp", "engine": "hermes"}]}),
    },
    "think/fast": {
        "socket": "think_fast",
        "does": "Ask the voice's own chat model one question, with the lamp's credential added on the lamp: about a second. A thin call to lamp-tasks' think socket.",
        "request": [("prompt", "string", "What to ask."), ("system", "string", "Optional: how to answer.")],
        "response": "`{\"text\":…}`, or `{\"error\":…}` from the lamp side.",
        "example": ({"prompt": "A warm one-line hello"}, {"text": "Hello! Lovely to see you."}),
    },
    "think/slow": {
        "socket": None,
        "does": "Hand a job to the lamp's agent (OpenClaw or Hermes): answered at once with its number; its progress is `tasks/step` and `tasks/status`, and the bridge's own `think/slow/events`. Not written yet: the call fails `not yet`.",
        "request": [("task", "string", "The job, in words.")],
        "response": "`{\"task_id\":N}`, the number `tasks/status` and `tasks/step` give it.",
        "example": ({"task": "Check tomorrow's weather"}, {"task_id": 42}),
    },
    "apps/deploy": {
        "socket": None,
        "does": "Put a program on the lamp and run it: its files are written into a folder of its own, which takes the place of an earlier version whole, and it is started, supervised (started again after it ends, 1 s then doubling to 30 s). Its output comes on the bridge's `apps/<name>/log` channel.",
        "request": [
            ("name", "string", "1 to 32 of `a-z`, `0-9` and `-`."),
            ("entry", "string", "The file to run, `main.py` unless given; one of `files`."),
            ("files", "object", "Each file's relative path (plain parts, never `..`) to its bytes in base64, at most 5 MiB in all."),
        ],
        "response": "The app as `apps/list` gives it, once it has a process: `{name, state, pid, started, restarts, last_exit}`. It runs as `python3` in its folder, with `LAMP` set, so `lamp.connect()` needs no address; the lamp library and its `websockets` are on its path.",
        "example": ({"name": "hello", "entry": "main.py", "files": {"main.py": "aW1wb3J0IGxhbXAKbGFtcC5jb25uZWN0KCkK"}},
                    {"name": "hello", "state": "running", "pid": 4242, "started": 1796227200.5, "restarts": 0, "last_exit": None}),
    },
    "apps/start": {
        "socket": None,
        "does": "Start a deployed program that was stopped.",
        "request": [("name", "string", "The program's name.")],
        "response": "The app as `apps/list` gives it.",
        "example": ({"name": "hello"}, {"name": "hello", "state": "running", "pid": 4250, "started": 1796227300.1, "restarts": 0, "last_exit": None}),
    },
    "apps/stop": {
        "socket": None,
        "does": "Stop a program: SIGTERM, SIGKILL 2 s later. It stays deployed, and stays stopped when the lamp starts again.",
        "request": [("name", "string", "The program's name.")],
        "response": "The app as `apps/list` gives it, `stopped`.",
        "example": ({"name": "hello"}, {"name": "hello", "state": "stopped", "pid": None, "started": 1796227300.1, "restarts": 0, "last_exit": {"code": None, "signal": 15, "at": 1796227400.2}}),
    },
    "apps/remove": {
        "socket": None,
        "does": "Stop a program and remove it, files and all; its log channel goes too.",
        "request": [("name", "string", "The program's name.")],
        "response": "`{\"name\": NAME, \"removed\": true}`.",
        "example": ({"name": "hello"}, {"name": "hello", "removed": True}),
    },
    "apps/list": {
        "socket": None,
        "does": "The programs on the lamp and how each is.",
        "request": [],
        "response": "A list (not an object) of `{name, state, pid, started, restarts, last_exit}`: `state` is `starting`, `running`, `stopping`, `restarting` or `stopped`, `stopped` only once nothing of the app runs; `started` seconds since 1970; `last_exit` `{code, signal, at}`.",
        "example": ({}, [{"name": "hello", "state": "running", "pid": 4242, "started": 1796227200.5, "restarts": 0, "last_exit": None}]),
    },
    "apps/logs": {
        "socket": None,
        "does": "A program's last 200 lines, kept by the bridge; `apps/<name>/log` gives them as they come.",
        "request": [("name", "string", "The program's name.")],
        "response": "`{\"lines\": [{\"stream\", \"line\", \"ts\"}…]}`, oldest first: `stream` is `stdout`, `stderr` or `bridge` (its own notes: started, exited, restarting), `ts` seconds since 1970.",
        "example": ({"name": "hello"}, {"lines": [{"stream": "bridge", "line": "started, pid 4242", "ts": 1796227200.5}, {"stream": "stdout", "line": "hello", "ts": 1796227200.9}]}),
    },
    "skills/check": {
        "socket": None,
        "does": "Check a skill folder, installing nothing. The bridge writes it into its own state folder and runs the lamp's `lamp-skills check` on it: every check a push from the developer kit meets, a name of the lamp's own skills refused. One check or push at a time.",
        "request": [
            ("name", "string", "The skill's name, its folder's: 1 to 64 of `a-z`, `0-9` and `-`."),
            ("files", "object", "Each file's relative path (plain, visible parts) to its bytes in base64, `skill.toml` and `SKILL.md` among them: at most 512 files, 1 MiB in all."),
        ],
        "response": "`{\"ok\":true,\"said\":LINE}`: ready to push, what it may use and how it starts; or `{\"ok\":false,\"error\":LINE}`: why not.",
        "example": ({"name": "pep-talk", "files": {"SKILL.md": "…", "skill.toml": "…"}},
                    {"ok": True, "said": "pep-talk 1.0.0: ready to push. It may use: speak, light, body. The voice's model may call it in a conversation, as its function pep_talk."}),
    },
    "skills/push": {
        "socket": None,
        "does": "Put a skill folder on the lamp, as a skill pushed from the developer kit. Checked as `skills/check` checks it, packed, and installed by the lamp's skills manage helper into the developer folder (`/var/lib/lampOS/skills-dev`), only while developer mode is on; a running lamp-skills loads it within 2 s. It replaces only the kit's own earlier push of that name, never a core, Store or made-here skill nor a paired computer's push, and it stays when developer mode goes off.",
        "request": [
            ("name", "string", "The skill's name, its folder's: 1 to 64 of `a-z`, `0-9` and `-`."),
            ("files", "object", "Each file's relative path (plain, visible parts) to its bytes in base64, `skill.toml` and `SKILL.md` among them: at most 512 files, 1 MiB in all."),
        ],
        "response": "`{\"ok\":true,\"skill\":{name, version, sha256, on, held, asks, shown}}`: `asks` the grants it asks, `shown` their words as the app shows them, `held` why it waits, or `null`; or `{\"ok\":false,\"error\":…}`: why not.",
        "example": ({"name": "pep-talk", "files": {"SKILL.md": "…", "skill.toml": "…"}},
                    {"ok": True, "skill": {"name": "pep-talk", "version": "1.0.0", "sha256": "…", "on": True, "held": None,
                                           "asks": ["body", "light", "speak"],
                                           "shown": ["moves the lamp's body", "changes the light", "speaks and plays sounds"]}}),
    },
    "skills/list": {
        "socket": None,
        "does": "The skills the developer kit pushed to this lamp, as the skills manage helper lists them.",
        "request": [],
        "response": "`{\"ok\":true,\"skills\":[{name, version, tool, sha256, on, loads, pushed_at, pushed_at_unix_ms}…]}`: `loads` why it doesn't load, or `null`; `pushed_at` in UTC; or `{\"ok\":false,\"error\":…}`.",
        "example": ({}, {"ok": True, "skills": [{"name": "pep-talk", "version": "1.0.0", "tool": "pep_talk", "sha256": "…", "on": True, "loads": None,
                                                 "pushed_at": "2026-12-03T09:41:07Z", "pushed_at_unix_ms": 1796290867000}]}),
    },
    "skills/remove": {
        "socket": None,
        "does": "Take a skill the developer kit pushed off the lamp. Never another's: a core, Store or made-here skill, or a paired computer's push, is refused.",
        "request": [("name", "string", "The skill's name.")],
        "response": "`{\"ok\":true,\"said\":\"removed NAME: a running lamp-skills lets it go within 2 s\"}`, or `{\"ok\":false,\"error\":…}`.",
        "example": ({"name": "pep-talk"}, {"ok": True, "said": "removed pep-talk: a running lamp-skills lets it go within 2 s"}),
    },
    "lamp/socket": {
        "socket": None,
        "does": "Fully open: one line to any stream socket on the lamp, and every line it answers.",
        "request": [
            ("path", "string", "The socket's absolute path."),
            ("line", "JSON or string", "What to send: JSON as JSON, a string as it is; a line end is added."),
            ("timeout_ms", "integer", "How long to wait for lines: {socket_default_ms} unless given, at most {socket_longest_ms}."),
            ("lines", "integer", "The most lines to read, at most {most_lines}."),
        ],
        "response": "`{\"lines\":[…]}`, each line as JSON or else a string, until the socket closes; with `\"timed_out\":true` when the wait ended after some. A wait that ends with no line fails the call.",
        "example": ({"path": "/run/lampos-schedule/call.sock", "line": {"op": "status"}}, {"lines": [{"ok": True, "revision": 7}]}),
    },
}


def render_services(services: dict) -> str:
    names = services["names"]
    need(set(names) == set(SERVICES), "the bridge's services are not the ones gen.py describes: "
         f"only in the bridge {sorted(set(names) - set(SERVICES))}, only in gen.py {sorted(set(SERVICES) - set(names))}")
    socket_paths = {
        "say": services["sockets"].get("say"), "mood": services["sockets"].get("mood"),
        "gaze": services["sockets"].get("gaze"), "actions": services["sockets"].get("actions"),
        "skills": services["sockets"].get("skills"), "schedule": services["sockets"].get("schedule"),
        "memory": services["sockets"].get("memory"), "who": services["sockets"].get("who"),
        "tasks": services["sockets"].get("tasks"), "think_fast": services["sockets"].get("think_fast"),
    }
    for key, path in socket_paths.items():
        need(path, f"{rel(SERVICES_RS)}: Sockets::under has no `{key}`")
    fill = {
        "say_expires_ms": f"{services['say_expires_ms']:,}",
        "socket_default_ms": f"{services['socket_default_ms']:,}",
        "socket_longest_ms": f"{services['socket_longest_ms']:,}",
        "most_lines": f"{services['most_lines']:,}",
        "memory_closed": services["memory_closed"],
    }
    def fmt(text: str) -> str:
        for key, value in fill.items():
            text = text.replace("{" + key + "}", value)
        return text

    lines = [
        "# The lamp's services",
        "",
        "What a developer can call through the bridge (`ws://<lamp>:8765`, Foxglove's `advertiseServices`). "
        "A request is a JSON object; a response is the JSON the program or the bridge answers, an object for every "
        "service but `apps/list`, which answers a list. The services, their order and their sockets are read from "
        "`dev/bridge/src/services.rs`, and `gen.py` stops when they are not the ones it describes; what each takes "
        "and answers, and its example, are written by hand in `gen.py`'s `SERVICES` table from the bridge's code and "
        "the programs behind it, not read from a schema. Generated by `gen.py`; do not edit by hand.",
        "",
        "```python",
        "import lamp",
        "",
        'with lamp.connect("lamp-xxxx.local"):                    # your lamp\'s name or address',
        '    print(lamp.call("voice/say", {"text": "Hello"}))     # {\'outcome\': \'spoken\'}',
        "```",
        "",
        "**Two kinds of no.** What the lamp's program answers is the response, its own `error` or refusal included "
        "(a say the voice refused, a tool that could not run). When the bridge itself cannot carry the call, the call "
        "fails (Foxglove's `serviceCallFailure`, an exception in the Python library) with why: "
        f"`{services['no_such_socket']}` when the program is not running, `permission denied: PATH`, "
        f"`nobody answers on PATH`, no reply in time (a connection within {services['connect']}, an answer within "
        f"{services['line']} for one-line calls), a reply over {services['most_reply']:,} bytes, a body socket whose "
        f"queue stays full for {services['datagram']}, or a request that is not a JSON object. A client may have 16 calls "
        "under way at once.",
        "",
        "| Service | What it does | Socket |",
        "|---|---|---|",
    ]
    for name in names:
        spec = SERVICES[name]
        where = socket_paths.get(spec["socket"]) if spec["socket"] else None
        where_text = f"`/run/{where}`" if where else ("any" if name == "lamp/socket" else "the bridge")
        lines.append(f"| [`{name}`](#{anchor(name)}) | {first_sentence(fmt(spec['does']))} | {where_text} |")
    for name in names:
        spec = SERVICES[name]
        where = socket_paths.get(spec["socket"]) if spec["socket"] else None
        lines += ["", f'<a id="{anchor(name)}"></a>', "", f"## `{name}`", "", fmt(spec["does"])]
        if where:
            lines += ["", f"Socket: `/run/{where}`" + (" (with `call.sock` and `tools.json` in it)" if spec["socket"] in ("actions", "skills") else "")]
        if spec["request"]:
            lines += ["", "| Request field | Type | Meaning |", "|---|---|---|"]
            lines += [f"| `{f}` | {t or '—'} | {fmt(m)} |" for f, t, m in spec["request"]]
        else:
            lines += ["", "Request: `{}` (nothing)."]
        lines += ["", "Response: " + fmt(spec["response"])]
        request, response = spec["example"]
        lines += ["", "```python", f"lamp.call({json.dumps(name)}, {python_literal(request)})"]
        lines.append(f"# -> {python_literal(response)}" if response is not None else f"# raises: {fill['memory_closed']}" if name == "memory/call" else "# raises: not yet")
        if "also" in spec:
            again, answer = spec["also"]
            lines += [f"lamp.call({json.dumps(name)}, {python_literal(again)})", f"# -> {python_literal(answer)}"]
        lines.append("```")
    return "\n".join(lines) + "\n"


def python_literal(value: object) -> str:
    """`value` as Python writes it: True, False and None, never inside a string."""
    if value is None or isinstance(value, bool):
        return repr(value)
    if isinstance(value, dict):
        return "{" + ", ".join(f"{json.dumps(k)}: {python_literal(v)}" for k, v in value.items()) + "}"
    if isinstance(value, list):
        return "[" + ", ".join(python_literal(v) for v in value) + "]"
    return json.dumps(value, ensure_ascii=False)


def render_readme(examples: dict, count: int, services: dict) -> str:
    return "\n".join([
        "# The lamp developer reference",
        "",
        f"- [topics.md](topics.md): every topic ({count}), grouped by body, senses, people and the room, voice, light, "
        "brain, privacy and system, each with its type, kind, rate, fields (type, unit, meaning), who publishes and "
        "who listens, and an example: what a lamp really sent for its machine topics, a made-up one that says so "
        "for every other (below).",
        f"- [services.md](services.md): every service of the bridge ({len(services['names'])}), its request and "
        "response, with an example each.",
        "",
        "Both pages are made by `gen.py` from the lamp's own sources, read fresh each run: the declarations in "
        "`crates/msgs` (evaluated by a small Rust program built against `lamp-msgs`), the message types and their doc "
        "comments, `docs/msgs.md`, the publisher and reader tables in `docs/bus.md`, and the bridge's "
        "`dev/bridge/src/services.rs`. A source that changed shape stops the run with why. Each service's request, "
        "response and example are curated by hand in `gen.py`'s `SERVICES` table, and checked against the bridge's "
        "list of services, not read from a schema. The Python on both pages is the kit's library (`import lamp`); "
        "the first program on each page was run as written against library 0.1.0 (first/kit-python `836d95399a`) "
        "and its fake bridge.",
        "",
        "```sh",
        "python3.12 dev/reference/gen.py            # write the pages",
        "python3.12 dev/reference/gen.py --check    # exit 1 if a page is not what the sources say now",
        "python3.12 dev/reference/gen.py --capture --url ws://<lamp>:8765   # read new examples from a lamp",
        "```",
        "",
        f"**The examples.** Only the lamp's machine topics ({', '.join(f'`{p}`' for p in MACHINE_TOPICS)}) show what "
        f"a lamp really sent, read on {examples.get('captured', 'never')} into `examples.json`. Every other topic's "
        "example is made up from its type and says so; a topic about people or presence "
        f"({', '.join(f'`{p}`' for p in PEOPLE_TOPICS)}) never has a real one, and `gen.py` refuses an "
        "`examples.json` that holds one. The capture is read-only, through the bridge: subscribe and unsubscribe "
        "only, never a publish or a service call, and the camera is never read; for the other topics it keeps only "
        "how many messages came. A kept string is one the lamp's own code has (an enum's value, a joint's name) "
        "under no key that holds words; anything else is `<redacted>`; lists are cut to 8 items.",
        "",
    ])


def generate() -> dict[str, str]:
    rust = Rust()
    found = declarations(rust)
    examples = json.loads(EXAMPLES.read_text()) if EXAMPLES.exists() else {}
    kept = sorted(
        topic for topic, seen in examples.get("topics", {}).items()
        if not real_kept(topic) and ("example" in seen or "later" in seen)
    )
    need(not kept, f"{rel(EXAMPLES)} holds real values of topics that may only have made-up ones: "
         f"{', '.join(kept)}; capture again with this gen.py")
    return render(rust, found, msgs_meanings(), bus_map(), bridge(), examples)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--check", action="store_true", help="exit 1 if a page differs from what the sources say")
    parser.add_argument("--capture", action="store_true", help="read new examples from a lamp first, read-only")
    parser.add_argument("--url", default="ws://127.0.0.1:18765", help="the lamp's bridge, for --capture")
    parser.add_argument("--seconds", type=float, default=4.0, help="how long to listen to each topic")
    parser.add_argument("--batch", type=int, default=30, help="topics subscribed at once")
    arguments = parser.parse_args()
    try:
        if arguments.capture:
            capture(arguments.url, arguments.seconds, arguments.batch)
        pages = generate()
    except SourceChanged as why:
        print(f"gen.py: a source changed shape: {why}", file=sys.stderr)
        return 1
    if arguments.check:
        stale = [name for name, text in pages.items() if not (HERE / name).exists() or (HERE / name).read_text() != text]
        if stale:
            print(f"gen.py: not current: {', '.join(stale)}; run python3.12 dev/reference/gen.py", file=sys.stderr)
            return 1
        print("gen.py: every page is current")
        return 0
    for name, text in pages.items():
        (HERE / name).write_text(text)
    print(f"gen.py: wrote {', '.join(pages)} in {rel(HERE)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
