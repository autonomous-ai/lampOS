#!/usr/bin/env python3.12
"""The lamp developer reference: every topic and service a developer can use.

    python3.12 sdk/reference/gen.py              # write topics.md, services.md, README.md and the test
    python3.12 sdk/reference/gen.py --check      # exit 1 if they are not what the sources say now
    python3.12 sdk/reference/gen.py --capture    # refresh examples.json from a lamp, read-only

Everything comes from the lamp's own sources, read fresh each run:

- the declarations: every `*_topics()` catalogue in `crates/msgs`, and every
  type there with a `TOPIC` and a `declaration()` outside them, evaluated by
  compiling a small Rust program against `pai-msgs` itself (type, kind,
  version, period, lifespan exactly as the code has them);
- the fields: the message types' Rust definitions in `crates/msgs` (and
  `pai_bus::logging` for `Log`), with their doc comments;
- what each topic means: the tables in `docs/msgs.md`;
- who publishes and who listens: the tables in `docs/bus.md`;
- the services: `sdk/bridge/src/services.rs` (names, sockets, limits);
- real example payloads: `examples.json`, captured from a lamp through the
  bridge by `--capture` (subscribe only: nothing is published, no service is
  called, the camera is never read) and redacted as it is captured.

Every example shown, real or made up, is read back as its Rust type by a
program built against `pai-msgs`: one that is not stops the run. The same
checks, but those of what stays on the lamp, are written to
`sdk/bridge/tests/reference_examples.rs`, which CI runs, so a type the
examples no longer fit fails CI. CI doesn't run `gen.py --check`: a page left
behind its sources doesn't fail it, so run that after changing a source.

A source whose shape changed (a table without its columns, a catalogue the
generator cannot call, a service it does not describe) stops the run with
why, never a quietly wrong page.
"""

from __future__ import annotations

import argparse
import atexit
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

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lesson_topics  # noqa: E402  (the CLI lesson's short list, made from topics.md)

HERE = Path(__file__).resolve().parent
LAMPOS = HERE.parent.parent / "os"
MSGS = LAMPOS / "crates/msgs/src"
BUS_LOGGING = LAMPOS / "crates/bus/src/logging.rs"
MSGS_DOC = LAMPOS / "docs/msgs.md"
BUS_DOC = LAMPOS / "docs/bus.md"
SERVICES_RS = HERE.parent / "bridge/src/services.rs"
EXAMPLES = HERE / "examples.json"
# The test that reads every example back as its Rust type in CI, made with
# the pages (a path from this folder).
TEST = "../bridge/tests/reference_examples.rs"
# The same names for programs: what the library knows of each (`pai.catalog`),
# and `pai.api`'s one entry a name. What stays on the lamp is in neither: the
# library is built into every lamp's bridge, and no client is told of those.
CATALOG = "../python/src/pai/catalog.json"
API = "../python/src/pai/api.py"
# The same for JavaScript (sdk/js): the catalog as it is, `api.js`'s entries and
# `api.d.ts`, each topic's message typed from the Rust model the pages read.
JS_CATALOG = "../js/src/catalog.json"
JS_API = "../js/src/api.js"
JS_TYPES = "../js/src/api.d.ts"
OUTPUTS = ("topics.md", "services.md", "README.md", TEST, CATALOG, API, JS_CATALOG, JS_API, JS_TYPES)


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
    module: str = ""
    # Whether it derives serde's Deserialize, so an example can be read back.
    deserialize: bool = False


@dataclass
class Enum:
    name: str
    doc: str
    values: list[tuple[str, str]]  # wire value, its doc
    file: str
    tagged: str | None = None
    module: str = ""
    deserialize: bool = False
    # A variant with fields: its wire value and its fields.
    variants: dict[str, list[Field]] = field(default_factory=dict)
    # Explicit u8 discriminants for enums serialized as bytes, such as ServiceResult.
    codes: dict[str, int] = field(default_factory=dict)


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


def parse_fields(body: str, public: bool = True) -> list[tuple[str, str, str, list[str]]]:
    """Each `pub name: Type` of a struct body (each `name: Type` of an enum
    variant's, with `public` false), with its doc and attributes."""
    out = []
    lines = body.split("\n")
    i = 0
    while i < len(lines):
        m = re.match(r"\s*pub(?:\([^)]*\))?\s+(?:r#)?(\w+)\s*:\s*(.*)$", lines[i]) if public else \
            re.match(r"\s*(?:r#)?([a-z_]\w*)\s*:\s*(.*)$", lines[i])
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
        # Every type by `module::Name`, and each name's types: two modules may
        # each have a type of one name (`doctor::Proof`, `required_face::Proof`).
        self.qualified: dict[str, Struct | Enum] = {}
        self.by_name: dict[str, list[str]] = {}
        # A topic's own doc comment, on a `*_TOPIC` constant of its type.
        self.topic_docs: dict[str, str] = {}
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
        self._read(BUS_LOGGING, "pai_bus::logging")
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
        need(reexports, "lib.rs of pai-msgs re-exports no module")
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
        if module == "pai_bus::logging":
            return f"pai_msgs::{name}" if name in ("Log", "LogLevel") else None
        if module == "":
            return f"pai_msgs::{name}"
        top = module.split("::")[0]
        if top in self.reexports and (self.reexports[top] is None or name in self.reexports[top]):
            return f"pai_msgs::{name}"
        if top in self.public_mods and "::" not in module:
            return f"pai_msgs::{module}::{name}"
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
        for m in re.finditer(r"pub fn (\w+_topics)\(\)\s*->\s*Vec<\(&'static str,\s*(?:pai_bus::)?Declaration\)>", text):
            if not mask[m.start()]:
                continue
            call = self.path_of(module, m.group(1))
            need(call, f"{rel(path)}: {m.group(1)}() is not reachable from outside pai-msgs")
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

        def keep(obj: Struct | Enum, table: dict) -> None:
            table[obj.name] = obj
            key = f"{module}::{obj.name}" if module else obj.name
            self.qualified[key] = obj
            names = self.by_name.setdefault(obj.name, [])
            if key not in names:
                names.append(key)

        def deserializes(attrs: list[str]) -> bool:
            return any(a.startswith("#[derive") and "Deserialize" in a for a in attrs)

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
                keep(Struct(name, doc, [], rel(path), transparent=True, tuple_of=inner,
                            module=module, deserialize=deserializes(attrs)), self.structs)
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
            keep(Struct(name, doc, fields, rel(path), transparent=transparent, module=module,
                        deserialize=deserializes(attrs)), self.structs)
        for m in re.finditer(r"pub enum (\w+)(?:<[^>{]*>)?\s*\{", text):
            if not mask[m.start()]:
                continue
            name = m.group(1)
            doc, attrs = doc_before(lines_all, line_of(m.start()))
            rule = serde_attr(attrs, "rename_all")
            tag = serde_attr(attrs, "tag")
            as_byte = serde_attr(attrs, "into") == "u8" and "#[repr(u8)]" in attrs
            codes = {}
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
                            if as_byte:
                                code = re.match(r"\w+\s*=\s*(\d+)\s*(?:,|$)", stripped)
                                need(code, f"{name}::{wire} needs an explicit byte code")
                                codes[wire] = int(code.group(1))
                            values.append((wire, vdoc))
                for k, c in enumerate(line):
                    pos = offset + k
                    if pos < len(body_mask) and body_mask[pos]:
                        if c in "{(":
                            depth += 1
                        elif c in "})":
                            depth -= 1
                offset += len(line) + 1
            variants: dict[str, list[Field]] = {}
            depth_at, level = [], 0
            for k, c in enumerate(body):
                depth_at.append(level)
                if body_mask[k] and c in "{(":
                    level += 1
                elif body_mask[k] and c in "})":
                    level -= 1
            for vm in re.finditer(r"(?m)^([ \t]*)([A-Z]\w*)\s*\{", body):
                at = vm.end() - 1
                # A variant only at the enum's own depth: its doc and
                # attributes are on the lines just above it.
                if not body_mask[at] or depth_at[vm.start()] != 0:
                    continue
                close_at = matching_brace(body, body_mask, at)
                vdoc, vattrs = doc_before(lines, body[:vm.start()].count("\n"))
                wire = serde_attr(vattrs, "rename") or renamed(vm.group(2), rule)
                vfields = []
                inner = body[at + 1:close_at]
                # `Face { publisher_boot: String, id: String }` on one line:
                # one field to a line, as the multi-line form has them.
                if "\n" not in inner.strip():
                    inner = "\n".join(split_top(inner))
                for fname, rust, fdoc, fattrs in parse_fields(inner, public=False):
                    optional = rust.startswith("Option<") or any(
                        "skip_serializing_if" in a or "default" in a for a in fattrs if "serde" in a)
                    vfields.append(Field(serde_attr(fattrs, "rename") or fname, rust, fdoc, optional))
                variants[wire] = vfields
            keep(Enum(name, doc, values, rel(path), tagged=tag, module=module,
                      deserialize=deserializes(attrs), variants=variants, codes=codes), self.enums)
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
            body_lines = body.split("\n")
            for index, line in enumerate(body_lines):
                own = re.match(r'\s*pub const (\w+_)?TOPIC: &str = "([^"]+)";', line)
                if own:
                    topic_doc, _ = doc_before(body_lines, index)
                    if topic_doc:
                        self.topic_docs.setdefault(own.group(2), topic_doc)
            if re.search(r"pub fn declaration\(\)\s*->\s*(?:pai_bus::)?Declaration", body):
                info.has_declaration = True
            if tm or topic or topics or info.has_declaration:
                self.types[m.group(1)] = info

    def struct_for(self, type_name: str) -> str | None:
        """The Rust type that a bus type name (`pai_msgs/JointState`) is."""
        found = self.type_for(type_name)
        return found.name if found else None

    def type_for(self, type_name: str) -> Struct | Enum | None:
        """The Rust type that a bus type name (`pai_msgs/JointState`) is."""
        for info in self.types.values():
            if info.type_name == type_name:
                return self.find(info.rust, info.module)
        last = type_name.rsplit("/", 1)[-1]
        return self.find(last)

    def find(self, name: str, module: str | None = None) -> Struct | Enum | None:
        """The type `name` as code in `module` means it: its own module's
        first, else the one of that name, else the one pai-msgs exports."""
        if module and f"{module}::{name}" in self.qualified:
            return self.qualified[f"{module}::{name}"]
        keys = self.by_name.get(name, [])
        for key in keys:
            if self.path_of(self.qualified[key].module, name) == f"pai_msgs::{name}" or len(keys) == 1:
                return self.qualified[key]
        return self.qualified[keys[0]] if keys else None

    def key_of(self, obj: Struct | Enum) -> str:
        """The name a page gives `obj`: its own, or with its module when two
        types share it."""
        return obj.name if len(self.by_name.get(obj.name, [])) <= 1 else f"{obj.module}::{obj.name}"

    def rust_path(self, obj: Struct | Enum) -> str | None:
        """How code outside pai-msgs names `obj`, when it can."""
        return self.path_of(obj.module, obj.name)


# ---------------------------------------------------------------------------
# The declarations, as pai-msgs itself evaluates them.
# ---------------------------------------------------------------------------


def toolchain() -> list[str]:
    channel = re.search(r'channel\s*=\s*"([^"]+)"', (LAMPOS / "rust-toolchain.toml").read_text())
    need(channel, "rust-toolchain.toml names no channel")
    return ["cargo", f"+{channel.group(1)}"]


BUILD: list[Path] = []


def build_folder() -> Path:
    """Where the small programs that read pai-msgs are built:
    `PAI_REFERENCE_BUILD` (or the older `LAMP_REFERENCE_BUILD`), else a folder of this run's own, removed when the
    run ends, never a fixed one in the shared temporary folder."""
    if not BUILD:
        given = os.environ.get("PAI_REFERENCE_BUILD") or os.environ.get("LAMP_REFERENCE_BUILD")
        if given:
            BUILD.append(Path(given))
        else:
            BUILD.append(Path(tempfile.mkdtemp(prefix="lamp-reference-")))
            atexit.register(shutil.rmtree, BUILD[0], ignore_errors=True)
    return BUILD[0]


def rust_program(name: str, body: list[str]) -> str:
    """What a small program built against pai-msgs, `body` its `main.rs`,
    prints. What it builds is kept in this checkout's own `target/`, so the
    next run builds pai-msgs only once it changed."""
    work = build_folder()
    (work / "src/bin").mkdir(parents=True, exist_ok=True)
    manifest = (
        "[package]\nname = \"lamp-reference-dump\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n"
        f"[dependencies]\npai-msgs = {{ path = {json.dumps(str(LAMPOS / 'crates/msgs'))} }}\n"
        "serde = \"1\"\nserde_json = \"1\"\n\n[workspace]\n"
    )
    if not (work / "Cargo.toml").exists() or (work / "Cargo.toml").read_text() != manifest:
        (work / "Cargo.toml").write_text(manifest)
    if not (work / "Cargo.lock").exists():
        shutil.copy(LAMPOS / "Cargo.lock", work / "Cargo.lock")
    (work / "src/main.rs").unlink(missing_ok=True)
    main = "\n".join(body) + "\n"
    source = work / "src/bin" / f"{name}.rs"
    if not source.exists() or source.read_text() != main:
        source.write_text(main)
    run = subprocess.run(
        toolchain() + ["run", "--quiet", "--offline", "--bin", name, "--manifest-path", str(work / "Cargo.toml")],
        capture_output=True,
        text=True,
        env={**os.environ, "CARGO_TARGET_DIR": str(LAMPOS / "target" / "lamp-reference")},
    )
    need(run.returncode == 0, f"the program that reads pai-msgs ({name}) did not build or run:\n" + run.stderr[-3000:])
    return run.stdout


def rust_string(text: str) -> str:
    """`text` as a Rust string literal: raw, with as few hashes as it needs."""
    if '"' not in text and "\\" not in text:
        return json.dumps(text)
    hashes = "#"
    while '"' + hashes in text:
        hashes += "#"
    return f'r{hashes}"{text}"{hashes}'


def check_calls(checks: list[tuple[str, str, object]], indent: str) -> list[str]:
    return [
        f"{indent}check::<{path}>(&mut failed, {json.dumps(where)}, {rust_string(json.dumps(value, ensure_ascii=False))});"
        for where, path, value in checks
    ]


CHECK_FN = [
    "fn check<T: serde::de::DeserializeOwned>(failed: &mut Vec<String>, what: &str, json: &str) {",
    "    if let Err(error) = serde_json::from_str::<T>(json) {",
    '        failed.push(format!("{what}: {error}"));',
    "    }",
    "}",
]


def check_examples(checks: list[tuple[str, str, object]]) -> None:
    """Every example read back as its Rust type, by a program built against
    pai-msgs: one that isn't stops the run, saying which and why."""
    out = rust_program("check", CHECK_FN + ["", "fn main() {", "    let mut failed: Vec<String> = Vec::new();"]
                       + check_calls(checks, "    ") + ['    for line in &failed {', '        println!("{line}");', "    }", "}"])
    failed = [line for line in out.split("\n") if line.strip()]
    need(not failed, "examples that are not their type (an EXAMPLES_OF_TYPES entry, or the generator, is wrong):\n"
         + "\n".join(failed))


# What stays on the lamp: what the lamp did (#7757), a person's body
# sounds (#7685), how a face seems (`humans/seems`, #1671: a mood is read
# on the lamp and never sent out) and what the person at the desk is doing
# as the eyes read it (`humans/doing_now`, #10529); `humans/seems` has no
# guard test of its own yet: the bridge never lists it and pai-skills
# never gives it to a skill. Only the
# crates their guards name
# (`crates/msgs/tests/lamp_did_stays_home.rs`,
# `crates/ears/tests/body_sounds_stay_home.rs`,
# `crates/msgs/tests/doing_now_stays_home.rs`) may name a topic, type or
# field of theirs, and the bridge is not one, so the bridge's test leaves
# their examples out; these are the guards' own names. gen.py still reads
# each one back as its type before it writes the pages (`check_examples`).
STAYS_HOME = (
    "lamp/did", "robot/did", "LampDid", "did_history", "DidHistory",
    "ears/body", "BodySound", "BodyClass", "BodyScores", "throat_clear",
    "humans/seems", "HumanSeems", "SeemsKind", "SeemsReader", "SeemsMood",
    "humans/doing_now", "HumanDoingNow", "DoingNow",
)


def reference_test(checks: list[tuple[str, str, object]]) -> str:
    """The test that reads every example back as its type in CI, but those
    that would name what stays on the lamp ([`STAYS_HOME`])."""
    checks = [
        (where, path, value)
        for where, path, value in checks
        if not any(name in f"{where} {path} {json.dumps(value)}" for name in STAYS_HOME)
    ]
    return "\n".join(
        [
            "//! Every example the developer reference shows (`sdk/reference/`), read",
            "//! back as the lamp's own type, so a page and the code can't drift apart",
            "//! unseen. Made by `sdk/reference/gen.py` with the pages; do not edit by hand.",
            "",
        ]
        + CHECK_FN
        + [
            "",
            "#[rustfmt::skip]",
            "#[test]",
            "fn every_example_in_the_reference_is_the_lamps_own_type() {",
            "    let mut failed: Vec<String> = Vec::new();",
        ]
        + check_calls(checks, "    ")
        + ['    assert!(failed.is_empty(), "{}", failed.join("\\n"));', "}", ""]
    )


def declarations(rust: Rust) -> list[dict]:
    """Every catalogued topic, and every typed topic outside the catalogues,
    with its declaration, from a program built against pai-msgs."""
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
    found = json.loads(rust_program("declarations", lines))
    need(found, "pai-msgs declares no topic")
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
        # An integer (`30_000`), or a product of them (`1024 * 1024`).
        shaped = re.fullmatch(r"\s*\d[\d_]*(?:\s*\*\s*\d[\d_]*)*\s*", value)
        need(shaped, f"{rel(SERVICES_RS)}: {name} is `{value}`, not an integer or a product of integers")
        product = 1
        for factor in re.findall(r"\d[\d_]*", value):
            product *= int(factor.replace("_", ""))
        return product

    tasks_file = re.search(r'sockets\.tasks\.join\("([^"]+)"\)', text)
    need(tasks_file, f"{rel(SERVICES_RS)} no longer joins a socket to Tasks' folder")
    return {
        "names": [n for _, n in names],
        "sockets": sockets,
        "tasks_file": tasks_file.group(1),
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
     ("lamp/", "robot/", "board/", "diagnostics", "logs", "update/", "account/", "selftest/")),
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
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", plainly(text or "")).strip()
    # A rustdoc link, [`Type::NAME`], as the code it names.
    text = re.sub(r"\[(`[^`]+`)\](?!\()", r"\1", text)
    text = text.replace("|", "\\|")
    if not text:
        return ""
    m = re.match(r"(.+?[.!?])(\s|$)", text)
    out = m.group(1) if m else text
    if len(out) <= 200:
        return out
    cut = out[:197].rstrip()
    return cut + ("`…" if cut.count("`") % 2 else "…")  # a cut inside code closes it


SUFFIX_UNITS = [
    ("_unix_ms", "ms since 1970"), ("_unix_s", "s since 1970"), ("_us", "µs"), ("_ms", "ms"),
    ("_s", "s"), ("_c", "°C"), ("_db", "dB"), ("_ppm", "ppm"), ("_hz", "Hz"), ("_mm", "mm"), ("_m", "m"),
]
DOC_UNITS = [
    (r"\bstrip spans per second\b", "strip spans/s"), (r"\bstrip spans\b", "strip spans"),
    (r"\bswaps per second\b", "swaps/s"), (r"\bNumber of swaps\b", "swaps"),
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
    # A level relative to digital full scale is more specific than the _db suffix.
    if name.endswith("_db") and "dBFS" in first_sentence(doc):
        return "dBFS"
    for suffix, unit in SUFFIX_UNITS:
        if name.endswith(suffix):
            return unit
    # What the first sentence says first: a later one may name another
    # field's unit, or one it is not (`not … newton metres`).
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
        # Every example shown, to be read back as its Rust type: where it is
        # shown, the type's path from outside pai-msgs, and the value.
        self.checks: list[tuple[str, str, object]] = []

    def anchor_of(self, obj: Struct | Enum) -> str:
        return "type-" + self.rust.key_of(obj).lower().replace("::", "-")

    def link(self, obj: Struct | Enum) -> str:
        key = self.rust.key_of(obj)
        self.shared[key] = None
        return f"[`{key}`](#{self.anchor_of(obj)})"

    def type_text(self, rust_type: str, module: str = "") -> str:
        t = rust_type.replace(" ", "")
        m = re.fullmatch(r"Option<(.+)>", t)
        if m:
            return self.type_text(m.group(1), module)
        m = re.fullmatch(r"(?:Box|Arc|Rc|Cow<'static,)<(.+)>", t) or re.fullmatch(r"Cow<'\w+,(.+)>", t)
        if m:
            return self.type_text(m.group(1), module)
        m = re.fullmatch(r"(?:Vec|VecDeque|BTreeSet|HashSet)<(.+)>", t)
        if m:
            return "list of " + self.type_text(m.group(1), module)
        m = re.fullmatch(r"\[(.+);(\w+)\]", t)
        if m:
            return f"list of {m.group(2)} " + self.type_text(m.group(1), module)
        m = re.fullmatch(r"(?:BTreeMap|HashMap)<([^,]+),(.+)>", t)
        if m:
            return "object of " + self.type_text(m.group(2), module)
        if t.startswith("(") and t.endswith(")"):
            return "list [" + ", ".join(self.type_text(p, module) for p in split_top(t[1:-1])) + "]"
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
        found = self.rust.find(base, module)
        if isinstance(found, Enum):
            if found.codes:
                return "integer, " + ", ".join(f"`{code}` ({v})" for v, code in found.codes.items())
            values = [v for v, _ in found.values]
            if found.tagged:
                return "object, see " + self.link(found)
            if 0 < len(values) <= 8 and all(re.fullmatch(r"[A-Za-z0-9_-]+", v) for v in values) and not found.variants:
                return "one of " + ", ".join(f"`{v}`" for v in values)
            return "string, see " + self.link(found)
        if isinstance(found, Struct):
            if found.tuple_of is not None:
                return self.type_text(found.tuple_of, found.module)
            return "object, see " + self.link(found)
        return f"`{base}`"

    def example(self, rust_type: str, depth: int = 0, module: str = "") -> object:
        """Made-up values of `rust_type`'s shape: plainly not a capture."""
        t = rust_type.replace(" ", "")
        if depth > 5:
            return {}
        for wrapper in (r"Option<(.+)>", r"(?:Box|Arc|Rc)<(.+)>", r"Cow<'\w+,(.+)>"):
            m = re.fullmatch(wrapper, t)
            if m:
                return self.example(m.group(1), depth, module)
        m = re.fullmatch(r"(?:Vec|VecDeque|BTreeSet|HashSet)<(.+)>", t)
        if m:
            return [self.example(m.group(1), depth + 1, module)]
        m = re.fullmatch(r"\[(.+);(\d+)\]", t)
        if m:
            return [self.example(m.group(1), depth + 1, module) for _ in range(int(m.group(2)))]
        m = re.fullmatch(r"(?:BTreeMap|HashMap)<([^,]+),(.+)>", t)
        if m:
            return {"example": self.example(m.group(2), depth + 1, module)}
        if t.startswith("(") and t.endswith(")"):
            return [self.example(p, depth + 1, module) for p in split_top(t[1:-1])]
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
        found = self.rust.find(base, module)
        override = EXAMPLES_OF_TYPES.get(self.rust.key_of(found)) if found else None
        if override is not None:
            return json.loads(json.dumps(override))
        if isinstance(found, Enum):
            if found.codes:
                return next(iter(found.codes.values()))
            if not found.values:
                return "example"
            # The first value that needs nothing more, else the first.
            plain = [v for v, _ in found.values if not any(not f.optional for f in found.variants.get(v, []))]
            wire = plain[0] if plain else found.values[0][0]
            fields = found.variants.get(wire)
            if found.tagged:
                return {found.tagged: wire, **self.fields_example(fields or [], depth, found.module)}
            return wire if fields is None else {wire: self.fields_example(fields, depth, found.module)}
        if isinstance(found, Struct):
            if found.tuple_of is not None:
                return self.example(found.tuple_of, depth + 1, found.module)
            return self.fields_example(found.fields, depth, found.module)
        return "example"

    def fields_example(self, fields: list[Field], depth: int, module: str) -> dict:
        """An object of `fields`, a flattened field's own fields in it."""
        out: dict = {}
        for f in fields:
            value = self.example(f.rust, depth + 1, module)
            if f.name.startswith("("):
                if isinstance(value, dict):
                    out.update(value)
            else:
                out[f.name] = value
        return out

    def fields_table(self, struct: Struct) -> list[str]:
        if struct.tuple_of is not None:
            return [f"The value itself: {self.type_text(struct.tuple_of, struct.module)}."]
        if not struct.fields:
            return ["No fields: the message is `{}`."]
        rows = ["| Field | Type | Unit | Meaning |", "|---|---|---|---|"]
        for f in struct.fields:
            kind = self.type_text(f.rust, struct.module)
            if f.optional:
                kind += " (may be absent)"
            rows.append(f"| `{f.name}` | {kind} | {unit_of(f.name, f.doc) or '—'} | {first_sentence(f.doc) or '—'} |")
        return rows

    def flat_rows(self, struct: Struct) -> list[str]:
        """`fields_table`'s rows with a flattened field's own fields in its place: the names a
        message really has, for the catalog."""
        if struct.tuple_of is not None or not struct.fields:
            return []
        rows: list[str] = []
        for f, row in zip(struct.fields, self.fields_table(struct)[2:]):
            inner = self.rust.find(f.rust, struct.module) if f.name.startswith("(") else None
            if isinstance(inner, Struct):
                rows += self.flat_rows(inner)
            elif isinstance(inner, Enum) and inner.tagged:
                rows += self.tagged_rows(inner)
            else:
                rows.append(row)
        return rows

    def tagged_rows(self, enum: Enum) -> list[str]:
        """A flattened tagged enum's fields: its tag, then each variant's own, saying which."""
        tags = [wire for wire, _ in enum.values]
        rows = [f"| `{enum.tagged}` | one of {', '.join(f'`{t}`' for t in tags)} | — | — |"]
        own: dict[str, tuple[Field, list[str]]] = {}
        for tag in tags:
            for f in enum.variants.get(tag, []):
                own.setdefault(f.name, (f, []))[1].append(tag)
        for name, (f, said) in own.items():
            when = f"With `{enum.tagged}` {', '.join(f'`{t}`' for t in said)}."
            rows.append(f"| `{name}` | {self.type_text(f.rust, enum.module)} (may be absent) | "
                        f"{unit_of(name, f.doc) or '—'} | {when} |")
        return rows

    def tagged_text(self, enum: Enum) -> str:
        """A tagged enum in words: its tag, and each variant's own fields."""
        parts = []
        for wire, _ in enum.values:
            needed = [f"`{f.name}`" for f in enum.variants.get(wire, []) if not f.optional and not f.name.startswith("(")]
            parts.append(f"`{wire}`" + (" with " + ", ".join(needed) if needed else ""))
        return f"An object tagged by `{enum.tagged}`: " + "; ".join(parts) + "."

    def check(self, where: str, obj: Struct | Enum | None, value: object) -> None:
        """Keep `value`, shown at `where`, to be read back as `obj`."""
        path = self.rust.rust_path(obj) if obj else None
        if obj is not None and obj.deserialize and path:
            self.checks.append((where, path, value))


# Made-up examples for the types whose fields alone can't make a valid one:
# values their own code checks (a light's level, a colour's name). Each is
# read back as its type with the rest, so one gone wrong stops the run.
EXAMPLES_OF_TYPES: dict[str, object] = {
    # A colour by its name and a level the ring has (arbitration.rs).
    "LightRequest": {
        "claim": {"source": "example", "priority": "idle", "clock_id": "example", "until_us": 1},
        "light": {"on": True, "colour": "blue", "level": 2},
    },
    # A read that names a mood is the expression read's (#1671): FER+ never
    # says one.
    "HumanSeems": {"kind": "negative", "confidence": 0.7, "from": "expression", "mood": "sad"},
    # A yes from the app, a kept no, and no file read as the default's yes: never a yes that is also a kept no
    # (consent_state.rs, `Consent::check`).
    "ConsentState": {
        "face_expressions": {"allowed": True, "by": "app", "at_unix_s": 1765880000},
        "room_sounds": {"allowed": False, "no": True, "by": "voice", "at_unix_s": 1765880000},
        "seen_activity": {"allowed": True, "by": "default", "gone": True},
    },
}

# What a source says that the code no longer does: per topic, the words in
# its docs/msgs.md meaning, and what the code does in their place. Each is
# checked to be there still, so a fixed doc stops the run until this goes.
MEANING_FIXES: dict[str, tuple[str, str]] = {}


# A page says what a topic or a field is in plain words of its own, never by
# another robot framework's (the owner's rule, 3 Dec: no page a developer
# reads compares the kit to one). Where a source's words do, they are put
# plainly here, before a table's cell is cut and on every page made, each
# checked to be needed still; and no page is made that still names one.
PLAIN_WORDS: list[tuple[str, str]] = [
    ("ROS's `sensor_msgs/JointState`: `name`, `position` (rad), `velocity` (rad/s), and `effort`, which here is "
     "the share of its full strength each servo reports (0 to 1) and not ROS's newton metres.",
     "Each joint's `name`, `position` (rad), `velocity` (rad/s), and `effort`, which here is the share of its full "
     "strength each servo reports (0 to 1), not newton metres."),
    ("And `commanded` (rad), which ROS's has not", "And `commanded` (rad), what each joint was last asked to be."),
    ("or a ROS encoding such as `rgb8`", "or an uncompressed format such as `rgb8`"),
    ("a box in fractions of the picture as in ROS4HRI,", "a box in fractions of the picture,"),
    ("A passing id, as in ROS4HRI: the same", "A passing id: the same"),
    ("with (0, 0) the top left corner: ROS4HRI's `hri_msgs/NormalizedRegionOfInterest2D`.",
     "with (0, 0) the top left corner."),
    ("counter-clockwise seen from above as ROS has yaw.", "counter-clockwise seen from above."),
    ("0 level, positive tipped down, as ROS has pitch;", "0 level, positive tipped down;"),
    ("positive tipped down as ROS has it;", "positive tipped down;"),
    ("One part's health (`diagnostics`): ROS's `diagnostic_msgs/DiagnosticStatus` without `hardware_id`, of which "
     "one lamp has one.",
     "One part's health (`diagnostics`): its level, the part, what is the matter for a person, and a few facts "
     "that explain the level."),
    ("One fact beside a part's health, both sides text as in ROS's `diagnostic_msgs/KeyValue`.",
     "One fact beside a part's health: a `key` and its `value`, both text."),
]
# A page that names one anyway.
FRAMEWORK = re.compile(r"[^\n]*\bROS[^\n]*")
ROS_WORD = re.compile(r"\bROS")
PLAIN_USED: set[str] = set()


def plainly(text: str) -> str:
    """`text` with each of PLAIN_WORDS put plainly."""
    for said, plain in PLAIN_WORDS:
        if said in text:
            PLAIN_USED.add(said)
            text = text.replace(said, plain)
    return text


# Topics a product lamp doesn't publish, so a developer reads "off", never
# "missing": the unit whose switch turns it on, the switch, and how it comes
# on. Each switch is checked to be off in that product unit still (outside
# its comments), so one turned on stops the run until it goes from here.
OFF_ON_PRODUCT: dict[str, tuple[str, str | None, str]] = {
    "ears/body": ("pai-ears.service", None, "reserved without a body sound publisher"),
    "stop/heard": ("pai-name.service", None, "reserved without a stop model publisher"),
    "mic2/sleep_audio": ("pai-voice.service", None,
                         "reserved for compatibility, with no sleep capture publisher"),
}

# How often a topic really comes, where a lamp was measured below what its
# declaration promises (the rc1 developer run, 3 Dec: 1.67 frames a second), or what a topic's rate is where it was raised since.
RATE_NOTES: dict[str, str] = {
    "camera/image": "up to about 15 a second, the camera's own rate bounding it (declared: at least every 500 ms)",
}

# What a developer needs to know of a topic that its sources don't say, as
# programs on a lamp found it (the Mac 3 laptop run, 3 Dec): put before the
# topic's own meaning, in its row and on its page.
# The one statement every unplug topic carries (the Reviewer-lead's check of #10010, 10 Dec; the product
# gap, that the bridge accepts these publishes, is with the first builder, #9075).
_UNPLUG_WARNING = ("Not a program's to publish: the bridge accepts it, but any message here can stop the unplug "
                   "skill, re-fold or hold the body, and stop Expression's body motion until the lamp restarts.")
# The first sentence is all a catalog, a docstring, the MCP list and the tables show, so the warning
# leads, and what it covers follows in the second.
_UNPLUG_WARNING_MORE = ("That is a request, a cancel or a first declaration of the topic; do not publish on it "
                        "from a program.")

TOPIC_NOTES: dict[str, str] = {
    "light/state": "The ring's base setting, the light as it was set (by voice, the app, `actions/call`); a "
                   "program's `pai.light()` doesn't show here, only in `light/drawn`.",
    "light/drawn": "What the ring shows now: its base setting (`light/state`) with what is drawn over it, a "
                   "program's `pai.light()` included, which shows here only.",
    "ears/body": "The bridge excludes this reserved topic (#7685).",
    "robot/did": "Never through the bridge: what the lamp did, and why, stays on the lamp (#7757), so no client "
                "is told of this topic. It is for the lamp's own parts.",
    "humans/seems": "How the near face seems, never through the bridge: a mood is read on the lamp and never "
                    "leaves it (#1671), so no client is told of this topic. It is for the lamp's own parts (Mood).",
    "humans/doing_now": "What the person at the desk is doing now as the lamp's own eyes read it, never through the "
                        "bridge: it stays on the lamp (#10529), so no client is told of this topic. Nothing on the "
                        "lamp reads it yet.",
    **{t: _UNPLUG_WARNING + " " + _UNPLUG_WARNING_MORE + " On in the product, but a part makes this topic's folder "
          "only when it first publishes, so " + when + " until the lamp restarts" + off + ", and nothing holds it before."
       for t, when, off in (("body/unplug_request", "a lamp lists it from the first unplug run", ""),
                            ("body/unplug_cancel", "a lamp lists it from the first \"never mind\"", ""),
                            ("expression/unplug_state", "a lamp lists it from the first fold the body confirmed ready",
                             " (a confirmed fold turns the product lamp off)"),
                            ("ring/unplug_state", "a lamp lists it from the first fold the body confirmed ready",
                             " (a confirmed fold turns the product lamp off)"))},
}

# The unplug skill's topics (docs/unplug.md): on in the product, but a part makes a topic's folder only
# at its first publish, so a lamp lists each from the first time its publisher ran, until it restarts
# (a confirmed fold turns the product lamp off, which clears the bus); on a lamp at build 18890, 9 Dec,
# only `body/unplug_state` was listed. Declared by their parts, in `crates/body/src/unplug.rs`,
# `crates/expression/src/unplug.rs`, `crates/voice/src/ring_unplug.rs` and `crates/skills/src/unplug.rs`,
# not in `pai-msgs`' catalogues, so written here; each entry is read from those files. None is a
# program's to publish (`_UNPLUG_WARNING`): the bridge lets a client publish or declare them, and the
# readers take a message of any source (the body's `startup`, Expression, the skill's `begin`, the
# ring), so a client's message is not harmless.
UNPLUG_TOPICS: dict[str, dict] = {
    "body/unplug_request": {
        "type": "pai_body/UnplugRequest", "kind": "latest",
        "rate": "once, when the person says they are unplugging the lamp; kept until cancelled",
        "meaning": "The person is unplugging the lamp: fold and hold still. `{request}`, an id of up to 128 "
                   "letters, digits, `_` and `-`.",
        "who": ("the unplug skill, `prepare-unplug`, in Skills (a core skill; `docs/unplug.md`)",
                "the body (it folds only on one whose source is `skills`, but reads one of any source at its "
                "start); Expression and the ring's writer; the unplug skill itself")},
    "body/unplug_cancel": {
        "type": "pai_body/UnplugCancel", "kind": "latest",
        "rate": "once, when the person says never mind",
        "meaning": "The person is not unplugging after all (\"never mind\"): `{request}` of the request to "
                   "undo. The body takes it only from the unplug skill, for the request it holds.",
        "who": ("the unplug skill, `prepare-unplug`, in Skills (a core skill; `docs/unplug.md`)",
                "the body; Expression; the unplug skill itself")},
    "expression/unplug_state": {
        "type": "json", "kind": "latest",
        "rate": "while the body holds a ready fold: each value lasts 500 ms",
        "meaning": "Expression's receipt that it shows the asleep face for the body's fold: `{request, asleep: true}`.",
        "who": ("Expression", "the ring's unplug picture (`ring/unplug_state`) and the unplug skill")},
    "ring/unplug_state": {
        "type": "json", "kind": "latest",
        "rate": "while the ring shows it: each value lasts 500 ms",
        "meaning": "The ring's receipt that it drew the unplug picture, after its writer accepted the frame: "
                   "`{request, asleep: true}`.",
        "who": ("the voice's ring writer", "the unplug skill")},
}

# About how many topics a lamp lists (`pai ls`): 131 on the rc1 run, 3 Dec. It
# changes with what runs on the lamp (a program's own topics, a part that is
# off), so it is said as "about".
ROBOT_LISTS_ABOUT = 130


def off_on_product_checked() -> None:
    """Each topic said off on a product lamp still is: its switch is not set
    in its product unit."""
    for topic, (unit, switch, _) in OFF_ON_PRODUCT.items():
        folder = LAMPOS / "deploy/product"
        path = folder / INSTALLED["unit"].get(unit, unit)
        if not path.is_file():
            path = folder / next((old for old, new in INSTALLED["unit"].items() if new == unit), unit)
        need(path.is_file(), f"{rel(path)}, which turns {topic} on, is not there")
        lines = [line for line in path.read_text().splitlines() if not line.lstrip().startswith("#")]
        if switch is None:  # Reserved topic without a product switch.
            continue
        need(not any(switch in line for line in lines),
             f"{rel(path)} sets {switch}: {topic} is on in the product now; take it out of OFF_ON_PRODUCT")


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
    # Join pre-rename recordings, documentation and live declarations by one
    # key. The frozen recordings keep their original keys on disk.
    def recorded(rows):
        return {PUBLIC_NAMES.get(name, name): value for name, value in rows.items()}

    meanings, who = recorded(meanings), recorded(who)
    for entry in found:
        key = PUBLIC_NAMES.get(entry["topic"], entry["topic"])
        declared.setdefault(key, entry["declaration"])
        sources.setdefault(key, []).append(entry["from"])
    seen = recorded(examples.get("topics", {}))
    made = {
        "camera/jpeg": {"type": "foxglove.CompressedImage", "kind": "event", "rate": "up to 5 a second on a lamp: each new camera/image frame, at most 5 a second, as the camera made it (1280 by 960 on the product), while the camera is open, the kit is on, the lamp is not private and the ring shows the camera's mark (1.67 a second from the eyes' sight file before #10152)",
                        "meaning": "The eyes' newest frame as a JPEG, made by the bridge from the eyes' frame file (never put on the bus). `{timestamp:{sec,nsec}, frame_id:\"camera\", data:<base64 JPEG>, format:\"jpeg\"}`.",
                        "who": ("the bridge, from `pai-eyes`' newest frame", "Mirror, Foxglove's Image panel, any client")},
        "think/slow/events": {"type": "json", "kind": "event", "rate": "as a job goes",
                              "meaning": "Events of a job handed to the lamp's agent with `think/slow`, made by the bridge (`sdk/bridge/src/slow.rs`).",
                              "who": ("the bridge's `think/slow`", "any client that asked")},
    }
    made = made | UNPLUG_TOPICS
    topics = sorted(set(declared) | set(seen) | set(made))
    for noted in [*OFF_ON_PRODUCT, *RATE_NOTES, *TOPIC_NOTES]:
        need(noted in topics, f"{noted}, noted in gen.py, is no topic of the lamp's now")
    page = Page(rust)
    types = TsTypes(rust)
    catalog: dict[str, dict] = {"topics": {}, "services": {}}
    grouped: dict[str, list[str]] = {}
    for topic in topics:
        grouped.setdefault(group_of(topic), []).append(topic)
    order = [g for g, _, _ in GROUPS] + [OTHER[0]]
    blurbs = {g: b for g, b, _ in GROUPS} | {OTHER[0]: OTHER[1]}
    captured = examples.get("captured", "never")

    lines = [
        "# The lamp's topics",
        "",
        "Every topic a developer can read through the bridge (`ws://<lamp>:8765`, "
        "[services.md](services.md) for what to call). A program publishes its own topics, or the command topics "
        "documented here; `camera/image`, the eyes' own, is refused, and the bridge's own channels "
        "(`camera/jpeg`, `think/slow/events`, `apps/<name>/log`) are for reading, not commands. "
        "Generated by `gen.py` from the lamp's own sources; "
        f"example payloads were read from a lamp on {captured}, redacted (see [README.md](README.md)). "
        "Do not edit by hand: run `python3.12 sdk/reference/gen.py`.",
        "",
        "From a laptop, with the kit's Python library (`import pai`):",
        "",
        "```python",
        "import pai",
        "",
        'with pai.connect("lamp-xxxx.local"):                    # your lamp\'s name or address',
        '    print(pai.latest("room/presence"))                  # a latest topic\'s kept value, or None',
        '    for state in pai.listen("voice/state", seconds=3):  # its kept value, then each new one, for 3 s',
        "        print(state)",
        '    pai.publish("my/topic", {"x": 1})                   # a topic of your own',
        "```",
        "",
        "**Kind.** A `latest` topic keeps its newest value: a new listener gets it at once, then each new one. "
        "An `event` topic keeps nothing: a listener gets what happens from then on. The bridge says it in each "
        "channel's `lamp_kind` (`unknown` for an undeclared topic). **Rate** is what the publisher promises "
        "(`period`) and how long a value means anything (`lifespan`); **seen** is what one lamp sent while it was read, "
        "or `off on a product lamp` for a topic whose part doesn't run there, with how it comes on.",
        "",
        "**Type** names the message on the lamp's own bus: through the bridge you get JSON of that shape"
        ", not a message package to install.",
        "",
        "**Made by the bridge**, not on the bus: `camera/jpeg` (the eyes' newest frame), `think/slow/events`, "
        "and for each deployed program `apps/<name>/log` (`{stream, line, ts}`, see [services.md](services.md#"
        + anchor("apps/deploy") + ")).",
        "",
        "**Made by programs**, not by the lamp: `pai ls` on a lamp can also list topics a program made, such as "
        "the kit's tutorials and examples (`tutorial/hello/run_…`, `demo/…`) or a showcase app's (`focus/state`). "
        "They belong to that program and are not in this reference.",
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
            what = first_sentence(TOPIC_NOTES.get(topic) or meanings.get(topic) or (m or {}).get("meaning") or "; ".join((who.get(topic) or {}).get("carries", [])) or "")
            rate = RATE_NOTES.get(topic) or (m or {}).get('rate') or rate_text(d)
            seen_text = "off on a product lamp" if topic in OFF_ON_PRODUCT else measured_text(seen.get(topic))
            lines.append(f"| [`{topic}`](#{anchor(topic)}) | `{public_type(kind_type)}` | {kind} | "
                         f"{rate} | {seen_text} | {what or '—'} |")
        for topic in grouped[group]:
            d = declared.get(topic)
            m = made.get(topic)
            s = seen.get(topic)
            kind = (d or {}).get("kind") or (m or {}).get("kind") or (s or {}).get("lamp_kind") or "unknown"
            type_name = (d or {}).get("type") or (m or {}).get("type") or (s or {}).get("type") or "json"
            lines += ["", f'<a id="{anchor(topic)}"></a>', "", f"### `{topic}`", ""]
            off = OFF_ON_PRODUCT.get(topic)
            facts = [f"**Type** `{public_type(type_name)}`" + (f" v{d['version']}" if d and d.get("version") else ""),
                     f"**Kind** {kind}",
                     f"**Rate** {RATE_NOTES.get(topic) or (m or {}).get('rate') or rate_text(d)}",
                     f"**Seen** off on a product lamp: {off[2]}" if off else f"**Seen** {measured_text(s)}"]
            if d is None and m is None:
                facts.append("**Declared** by its publisher outside `pai-msgs`' catalogues" if type_name not in ("json", "") else "**Declared** nowhere: the bus names no type")
            lines.append(" · ".join(facts))
            meaning = meanings.get(topic) or (m or {}).get("meaning") or "; ".join((who.get(topic) or {}).get("carries", []))
            if topic in MEANING_FIXES:
                said, done = MEANING_FIXES[topic]
                need(meaning and said in meaning, f"{rel(MSGS_DOC)} no longer says, of {topic}: {said}")
                meaning = meaning.replace(said, done)
            obj = rust.type_for(type_name) if type_name.startswith(("lamp_", "pai_")) else None
            rust_name = obj.name if obj else None
            struct = obj if isinstance(obj, Struct) else None
            if not meaning and topic in rust.topic_docs:
                meaning = first_sentence(rust.topic_docs[topic])
            if not meaning and obj:
                meaning = first_sentence(obj.doc)
            if topic in TOPIC_NOTES:
                lines += ["", TOPIC_NOTES[topic]]
            lines += ["", meaning or "—"]
            w = who.get(topic) or {}
            publishers = "; ".join(w.get("publishers", [])) or (m or {}).get("who", ("", ""))[0]
            readers = "; ".join(w.get("readers", [])) or ((m or {}).get("who", ("", ""))[1] if m else "")
            if publishers or readers:
                lines += ["", f"- **Published by:** {publishers or 'not said in docs/bus.md'}",
                          f"- **Listened to by:** {readers or 'not said in docs/bus.md'}"]
            fields: list[dict] = []
            if struct:
                table = page.fields_table(struct)
                lines += ["", f"Fields of `{rust_name}` (`{struct.file}`):", ""] + table
                fields = [dict(zip(("name", "type", "unit", "meaning"), (plain(cell) for cell in cells(row))))
                          for row in page.flat_rows(struct)]
                for field in fields:
                    field["name"] = field["name"].strip("`")
            elif isinstance(obj, Enum) and obj.tagged:
                lines += ["", page.tagged_text(obj)]
            elif isinstance(obj, Enum) and obj.codes:
                lines += ["", "The value is an integer, " + ", ".join(
                    f"`{code}` ({v})" for v, code in obj.codes.items()) + "."]
            elif isinstance(obj, Enum):
                lines += ["", f"The value is a string, one of: " + ", ".join(f"`{v}`" for v, _ in obj.values) + "."]
            elif topic == "camera/jpeg":
                lines += ["", "| Field | Type | Unit | Meaning |", "|---|---|---|---|",
                          "| `timestamp` | object `{sec, nsec}` | s, ns since 1970 | When the frame was taken |",
                          "| `frame_id` | string | — | Always `camera` |",
                          "| `data` | string | base64 | The JPEG, the camera's own frame (1280 by 960 on the product) |",
                          "| `format` | string | — | Always `jpeg` |"]
            # Sound comes from the bridge as its header under `audio` and its
            # samples in base64 (`sdk/bridge/src/channels.rs`), never bare.
            sound = obj is not None and rust.key_of(obj) == "Audio" and obj.module == ""
            if s and s.get("example") is not None and real_kept(topic):
                lines += ["", "Example, as a lamp sent it (redacted):", "", "```json",
                          json.dumps(s["example"], indent=2, ensure_ascii=False), "```"]
                page.check(f"topics.md {topic} (as a lamp sent it)", obj, s["example"])
            elif topic == "camera/jpeg":
                lines += ["", "No example is kept: a picture of the room may hold a person."]
            elif obj:
                made_up = page.example(obj.name, module=obj.module)
                page.check(f"topics.md {topic}", obj, made_up)
                if sound:
                    lines += ["", "Through the bridge these header fields are under `audio`, and `pcm_b64` "
                              "holds the samples' bytes in base64."]
                    made_up = {"audio": made_up, "pcm_b64": "AAA="}
                lines += ["", "Example values (made up from the type, not from a lamp):", "", "```json",
                          json.dumps(made_up, indent=2, ensure_ascii=False), "```"]
            if topic not in STAYS_HOME:
                example = None
                if s and s.get("example") is not None and real_kept(topic):
                    example = s["example"]
                elif topic != "camera/jpeg" and obj:
                    example = page.example(obj.name, module=obj.module)
                    if sound:
                        example = {"audio": example, "pcm_b64": "AAA="}
                catalog["topics"][topic] = {
                    "group": group, "type": type_name, "kind": kind,
                    "summary": plain(first_sentence(TOPIC_NOTES.get(topic) or meaning or "")),
                    "fields": fields, "example": example,
                }
                types.topics[topic] = types.of_topic(topic, obj, sound)
    if page.shared:
        lines += ["", "## Shared types", "", "Types the fields above point to, with their own fields."]
        done: set[str] = set()
        while True:
            pending = [name for name in page.shared if name not in done]
            if not pending:
                break
            for name in sorted(pending):
                done.add(name)
                shared = rust.qualified[name] if name in rust.qualified else rust.find(name)
                lines += ["", f'<a id="{page.anchor_of(shared)}"></a>', "", f"### `{name}`", ""]
                if isinstance(shared, Struct):
                    if shared.doc:
                        lines += [first_sentence(shared.doc), ""]
                    lines += page.fields_table(shared)
                else:
                    if shared.doc:
                        lines += [first_sentence(shared.doc), ""]
                    if shared.tagged:
                        lines += [page.tagged_text(shared)]
                    else:
                        lines += ["| Value | Meaning |", "|---|---|"] + [f"| `{v}` | {first_sentence(doc) or '—'} |" for v, doc in shared.values]
    topics_md = "\n".join(lines) + "\n"
    check_examples(page.checks)
    services_md = render_services(services, catalog["services"])  # fills the catalog's services
    for entry in catalog["topics"].values():
        entry["type"] = public_type(entry["type"])
    catalog_json = json.dumps(
        {**catalog, "stays_on_the_robot": len([t for t in topics if t in STAYS_HOME])},
        ensure_ascii=False, separators=(",", ":"), sort_keys=True,
    ) + "\n"
    return {
        "topics.md": topics_md,
        "services.md": services_md,
        "README.md": render_readme(examples, len(topics), services),
        TEST: reference_test(page.checks),
        CATALOG: catalog_json,
        API: render_api(catalog),
        JS_CATALOG: catalog_json,
        JS_API: render_api_js(catalog),
        JS_TYPES: types.render(catalog),
    }


# The services, as the bridge serves them: each request and answer, with an
# example. The names are checked against sdk/bridge/src/services.rs.
SERVICES = {
    "voice/say": {
        "socket": "say",
        "does": "Say something. `text` is said exactly as written, straight to speech with no model, once nobody is talking with the lamp; the call answers when it is over. Common request forms are below; [the voice's say parser](../../os/crates/voice/src/say.rs) defines the other forms and their restrictions. The bridge waits for an outcome for the requested expiry (capped at one hour) plus five minutes, rather than the ordinary 30 s reply limit.",
        "request": [
            ("text", "string", "The words: nonblank, at most 900 UTF-8 bytes, with no control characters."),
            ("exact", "boolean", "`true` unless given: the words as written. `false` gives them to the voice's model, which says them in its own voice after a quiet (15 s after the last turn at normal priority)."),
            ("priority", "integer 0 to 9", "5 unless given; from 8 up a say needs only 1 s of quiet."),
            ("expires_in_ms", "integer", "How long the say may wait to begin: {say_expires_ms} unless given, from 1 to 3,600,000."),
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
        "does": "Ask the body for a gesture, a mood or a move, as one datagram. Choose one request form. Gesture and move outcomes come on `body/gesture`; setting a mood has no completion receipt there. [The body contract](../../os/docs/body.md) gives the move format, bounds and caller restrictions.",
        "request": [
            ("gesture", "string", "A gesture by name, such as `nod`."),
            ("mood", "string", "`resting`, `listening`, `thinking`, `speaking` or `reading`, with `level`."),
            ("level", "integer 0 to 255", "Required with `mood`: how strongly."),
            ("move", "object", "A recorded move: `{name, step_ms, frames}`, each frame five integer joint offsets; subject to the body's bounds."),
        ],
        "response": "`{\"sent\":true}` once the socket accepts the datagram, not proof the body accepted or finished it. For a gesture or move, watch `body/gesture`.",
        "example": ({"gesture": "nod"}, {"sent": True}),
    },
    "body/gaze": {
        "socket": "gaze",
        "does": "Tell the body where a face is, as the eyes do: the body looks there while it may.",
        "request": [
            ("face", "object or null", "`{x, y, size, turned}`, as the eyes send it (crates/body/src/gaze.rs): `x` and `y` the face's centre from the middle, −1 left or top to +1 right or bottom; `size` its height as a share of the picture's; `turned` how far its nose is from between its eyes, a number; `null` for none."),
        ],
        "response": "`{\"sent\":true}` once the datagram is taken, whatever the body does with it. A gaze moves the head "
                    "only while the lamp stands and no hand holds it: a folded or held lamp takes it and does nothing. "
                    "Whether this lamp stands at all: `body/limits`' `stands`; asleep, folded for the night: "
                    "`expression/state`'s `asleep`; a hand on it: `body/hand`.",
        "example": ({"face": {"x": 0.0, "y": -0.2, "size": 0.2, "turned": 0.0}}, {"sent": True}),
    },
    "actions/call": {
        "socket": "actions",
        "does": "Call one of the executive's functions (the light, the volume, timers…): the same calls the voice's model makes. `actions/tools` lists them.",
        "request": [("name", "string", "The function's name."), ("args", "object", "Its arguments, as its `parameters` say; `{}` unless given.")],
        "response": "The executive's own answer, commonly `{\"ok\":true,\"result\":{\"result\":…}}` or `{\"ok\":false,\"error\":\"…\"}`. Some functions have their own fields, such as `{\"ok\":true,\"level\":…}` for volume. With `PAI_SHORT_DONE=on`, a short-done tool result also has `next` and `say`.",
        "example": ({"name": "light_colour", "args": {"colour": "blue"}}, {"ok": True, "result": {"result": "My light is blue now."}}),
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
        "response": "`{\"tools\":[…]}` as `actions/tools`, with optional catalogue metadata such as `body`, `core`, `searches`, `when` and `asks`. The bridge returns the whole file unchanged.",
        "example": ({}, {"tools": [{"name": "dance", "description": "…", "parameters": {"type": "object"}}]}),
        "excerpt": True,
    },
    "schedule/call": {
        "socket": "schedule",
        "does": "Ask the schedule (timers and reminders), one line and its answer. Reads need no guard: `status`, `get`, `list`, `list_set`. `set`, `cancel`, `snooze`, `forget` and `ack` need the store's guard from `status`; `noticed` does not.",
        "request": [("op", "string", "`status`, `get`, `list`, `list_set`, `set`, `cancel`, `snooze`, `forget`, `ack` or `noticed`."), ("…", "", "The op's own fields ([schedule contract](../../os/docs/schedule.md)).")],
        "response": "The schedule's answer as it gives it.",
        "example": ({"op": "status"}, {"ok": True, "store_id": "…", "revision": 7, "pending": 0}),
        "excerpt": True,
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
        "does": "Ask the eyes about faces they know. Common requests are below, one operation per call; [Who is there](../../os/docs/eyes.md#who-is-there) describes the full contract, consent and guarded enrollment. The eyes take these four from the kit only while Connect SDK is on, and answer any other request from it `{\"error\":\"authority\"}` ([who may ask](../../os/docs/eyes.md#who-is-there)). The eyes may refuse a request because of privacy or enrollment settings, including `speaker_required` for an unguarded remember.",
        "request": [("remember", "string", "Take the face at the lamp as this name (it takes a few seconds)."), ("forget", "string", "Forget everything kept of this name; inspect the reply for incomplete deletion."), ("list", "boolean", "`true`: list remembered names."), ("who", "boolean", "`true`: ask who is at the lamp now.")],
        "response": "The eyes' answer. Success includes `{\"remembered\":NAME,\"replaced\":[]}` or `{\"forgot\":true,\"name_id_free\":true}`. `forgot` and `name_id_free` can be false; `unsearched` counts files that still prevent a complete forget. Other operations and settings add fields; errors include `{\"error\":\"no_face\"}`, `{\"error\":\"too_far\"}` and `{\"error\":\"two_faces\"}`.",
        "example": ({"forget": "<a name>"}, {"forgot": True, "name_id_free": True}),
        "excerpt": True,
    },
    "tasks/call": {
        "socket": "tasks",
        "does": "Ask the tasks part (work handed to an agent) on its public socket, one line and its answer: `status`, `targets`, `list`, `get_task`, `get_observation`, `get_progress`, `tasks_now`, `work`, `work_list`, and `prepare`, `cancel`, `observe` with a guard. This socket cannot `confirm` prepared work; use `think/slow` to submit a developer job.",
        "request": [("op", "string", "The operation."), ("…", "", "Its fields ([Tasks wire interface](../../os/docs/tasks.md#wire-interface)).")],
        "response": "The tasks part's answer as it gives it.",
        "example": ({"op": "targets"}, {"ok": True, "targets": [{"alias": "lamp", "engine": "hermes"}]}),
        "excerpt": True,
        # The socket in Tasks' folder the bridge calls, as services.rs joins it.
        "file": "{tasks_file}",
    },
    "think/fast": {
        "socket": "think_fast",
        "does": "Ask the voice's chat model one question, with the lamp's credential added on the lamp. By default the model answers as the lamp, using its shared character text and owner-set name, without live-turn function, camera, hand-over or care instructions; it can answer in words but cannot act here. System messages are ordered: lamp persona, caller's `system`, then the user's `prompt`. DeepSeek routes disable thinking. The cloud forwarder shares the agent's limit (4 concurrent calls, 60 per minute), so fast can return `backend_error` while slow runs. Latency depends on the model and load; the model call has an 8 s deadline. This service returns text; the library's `say=True` option is a separate speech request, not a field here.",
        "request": [("prompt", "string", "Required, nonblank, at most 8,192 UTF-8 bytes."), ("system", "string or null", "Optional caller instruction, at most 4,096 UTF-8 bytes."), ("persona", "boolean", "Optional, `true` by default. `false` omits the lamp persona, leaving only the caller's system (if any) and prompt. Unknown request fields are refused.")],
        "response": "`{\"text\":…}`, or `{\"error\":…}` from the lamp side.",
        "example": ({"prompt": "A warm one-line hello"}, {"text": "Hello! Lovely to see you."}),
        "also": ({"prompt": "Return one colour name", "system": "Answer with one word.", "persona": False}, {"text": "Blue"}),
    },
    "think/slow": {
        "socket": None,
        "does": "Hand a job to the lamp's agent (OpenClaw or Hermes), through pai-tasks (`sdk/bridge/src/slow.rs`). The call is its admission, not its completion: it answers once pai-tasks has taken the job, and the job's progress and its answer come on the bridge's own `think/slow/events`, each naming the job's `task_id` and `store`. Subscribe to `think/slow/events` before calling, and match both fields. At most 16 jobs are watched at once, for up to 30 minutes; disconnecting does not cancel an admitted task.\n\n**Speech contract (requires [#9461](https://github.com/autonomous-ai/physical-ai/pull/9461)).** With that bridge and Tasks build, jobs are text only by default. `say: true` opts into normal task news, which waits for presence and quiet; admission or an answer event is not proof of playback. An older bridge rejects the `say` field and may speak task news when it is omitted: omission is not a silence guarantee on that build. A new bridge with older Tasks refuses a silent job if Tasks cannot store `no_news`; only an explicit `say: true` permits the one legacy retry. Use matching builds when silence matters.",
        "request": [("task", "string", "Required, nonblank, at most 3,000 UTF-8 bytes; no control characters except newline, carriage return and tab."), ("say", "boolean", "Optional with #9461, `false` by default: text only. `true` permits task news through the lamp's usual speech path. An older bridge refuses this field.")],
        "response": "`{\"task_id\":\"42\",\"store\":\"<32 lowercase hex characters>\"}`, the job's number and its store.",
        "example": ({"task": "Check tomorrow's weather"}, {"task_id": "42", "store": "0123456789abcdef0123456789abcdef"}),
    },
    "apps/deploy": {
        "socket": None,
        "does": "Put a program on the lamp and run it: its files replace an earlier version whole. After a failure (nonzero exit or signal), it starts again after 1 s, doubling to 30 s; a run lasting at least 30 s resets the delay. Exit 0 leaves it `finished` until `apps/start` or a redeploy, unless `restart` is `always`. Its output comes on `apps/<name>/log`. Across all clients, at most eight changing app calls (`deploy`, `start`, `stop`, `remove`) are admitted at once; changes are serialized and continue if their caller disconnects. `apps/list` and `apps/logs` do not take these places.",
        "request": [
            ("name", "string", "1 to 32 of `a-z`, `0-9` and `-`."),
            ("entry", "string", "The file to run, `main.py` unless given; a key in `files`, with the same path restrictions."),
            ("files", "object", "Relative paths to standard base64 strings, at most 5 MiB decoded in all. Paths are nonempty, at most 512 UTF-8 bytes, with plain components, never `..`, NUL or backslash; `.lamp-app.json` is reserved."),
            ("restart", "string", "`on-failure` unless given: started again only after a failure, an exit 0 being the program done. `always`: after any exit, for a program that should keep running."),
        ],
        "response": "The app as `apps/list` gives it, after waiting up to five seconds for it to start or fail: `{name, state, pid, started, restarts, last_exit}`; look at its `state`, `pid` and `last_exit`. It runs as `python3` in its folder, with `ROBOT` set, so `pai.connect()` needs no address, and `PAI_APP`, its name; the lamp library and its `websockets` are on its path.",
        "example": ({"name": "hello", "entry": "main.py", "files": {"main.py": "aW1wb3J0IGxhbXAKbGFtcC5jb25uZWN0KCkK"}},
                    {"name": "hello", "state": "running", "pid": 4242, "started": 1796227200.5, "restarts": 0, "last_exit": None}),
    },
    "apps/start": {
        "socket": None,
        "does": "Start a deployed program that was stopped or finished; an already running one keeps running. Uses the shared changing-app admission limit described under `apps/deploy`.",
        "request": [("name", "string", "The program's name: 1 to 32 of `a-z`, `0-9` and `-`.")],
        "response": "The app as `apps/list` gives it, after waiting up to five seconds for the start to settle; inspect its state, which need not be `running`. Previous `restarts` and `last_exit` history is retained.",
        "example": ({"name": "hello"}, {"name": "hello", "state": "running", "pid": 4250, "started": 1796227300.1, "restarts": 0, "last_exit": None}),
    },
    "apps/stop": {
        "socket": None,
        "does": "Stop a program's process group: SIGTERM, then SIGKILL if it remains after 2 s. It stays deployed, and stays stopped when the lamp starts again. Uses the shared changing-app admission limit described under `apps/deploy`.",
        "request": [("name", "string", "The program's name: 1 to 32 of `a-z`, `0-9` and `-`.")],
        "response": "The app as `apps/list` gives it, `stopped`. The stop phase waits up to five seconds; if it cannot stop, the call fails and its state stays `stopping` while cleanup continues. Waiting for another app change can add time before this phase.",
        "example": ({"name": "hello"}, {"name": "hello", "state": "stopped", "pid": None, "started": 1796227300.1, "restarts": 0, "last_exit": {"code": None, "signal": 15, "at": 1796227400.2}}),
    },
    "apps/remove": {
        "socket": None,
        "does": "Stop a program and remove it, files and all; its log channel goes too. Uses the shared changing-app admission limit described under `apps/deploy`; failure to stop prevents removal.",
        "request": [("name", "string", "The program's name: 1 to 32 of `a-z`, `0-9` and `-`.")],
        "response": "`{\"name\": NAME, \"removed\": true}`.",
        "example": ({"name": "hello"}, {"name": "hello", "removed": True}),
    },
    "apps/list": {
        "socket": None,
        "does": "The programs on the lamp and how each is.",
        "request": [],
        "response": "A list (not an object) of `{name, state, pid, started, restarts, last_exit}`. `state` is `starting`, `running`, `stopping`, `restarting`, `finished` (exited 0, waiting for `apps/start` or redeploy) or `stopped`; `finished` and `stopped` mean nothing of the app runs. `pid` is a process ID or null; `started` is the last successful start in seconds since 1970, or null. `last_exit` is null before any exit or launch failure, `{code, signal, at}` after an exit (code and signal may be null), or `{error, at}` when starting failed; `at` is seconds since 1970.",
        "example": ({}, [{"name": "hello", "state": "running", "pid": 4242, "started": 1796227200.5, "restarts": 0, "last_exit": None}]),
    },
    "apps/logs": {
        "socket": None,
        "does": "Up to a program's last 200 log records, including bridge notes; `apps/<name>/log` gives them as they come. stdout and stderr are read in chunks of at most 16 KiB: a longer line becomes several records, trailing CR/LF is removed, and invalid UTF-8 is replaced.",
        "request": [("name", "string", "The program's name: 1 to 32 of `a-z`, `0-9` and `-`.")],
        "response": "`{\"lines\": [{\"stream\", \"line\", \"ts\"}…]}`, oldest first: `stream` is `stdout`, `stderr` or `bridge` (its own notes: started, exited, restarting), `ts` seconds since 1970.",
        "example": ({"name": "hello"}, {"lines": [{"stream": "bridge", "line": "started, pid 4242", "ts": 1796227200.5}, {"stream": "stdout", "line": "hello", "ts": 1796227200.9}]}),
    },
    "skills/check": {
        "socket": None,
        "does": "Check a skill folder, installing nothing. The bridge writes it into its own state folder and runs the lamp's `pai-skills check` on it, with exactly what the product's `pai-skills.service` sets: every check a push from the developer kit meets, its package's size as the helper measures it, and a name or a function a skill on the lamp has refused. One check or push at a time.",
        "request": [
            ("name", "string", "The skill's name, its folder's: 1 to 64 of `a-z`, `0-9` and `-`."),
            ("files", "object", "Relative paths to base64 strings, including `skill.toml` and `SKILL.md`: at most 512 files and 1 MiB of decoded contents. The packed tar, including headers and padding, must also fit in 1 MiB. Paths have at most four visible components, each 1 to 100 ASCII letters, digits, `-`, `_` or `.`, with no leading dot; no NUL or backslash, at most 512 bytes in all."),
        ],
        "response": "`{\"ok\":true,\"said\":TEXT}`: ready to push, what it may use and how it starts; or `{\"ok\":false,\"error\":TEXT}`: why not. Checker text can span lines; captured output is capped at 16 KiB before staging paths are rewritten. Setup, subprocess or timeout failures fail the service call instead. Check and push serialize; each product-environment, checker or packer subprocess has its own 30 s timeout, not a whole-call deadline.",
        "example": ({"name": "pep-talk", "files": {"SKILL.md": "…", "skill.toml": "…"}},
                    {"ok": True, "said": "pep-talk 1.0.0: ready to push. It may use: speak, light, body. The voice's model may call it in a conversation, as its function pep_talk."}),
    },
    "skills/push": {
        "socket": None,
        "does": "Put a skill folder on the lamp, as a skill pushed from the developer kit. Checked as `skills/check` checks it, packed, and installed by the lamp's skills manage helper into the developer folder (`/var/lib/pai/skills-dev`), while SDK access is available (the default after setup). A running pai-skills loads it within 2 s. It replaces only the kit's own earlier push of that name, never a core, Store or made-here skill nor a paired computer's push, and it stays when the kit goes off.",
        "request": [
            ("name", "string", "The skill's name, its folder's: 1 to 64 of `a-z`, `0-9` and `-`."),
            ("files", "object", "The same paths, required files and decoded/packed size bounds as `skills/check`."),
        ],
        "response": "`{\"ok\":true,\"skill\":{name, version, sha256, on, held, asks, shown}}`: `asks` the grants it asks, `shown` their words as the app shows them, `held` why it waits, or `null`; or `{\"ok\":false,\"error\":…}`: why not. Setup, subprocess, timeout or malformed helper replies fail the service call. The manage-helper exchange allows 60 s after the check/pack stages described under `skills/check`.",
        "example": ({"name": "pep-talk", "files": {"SKILL.md": "…", "skill.toml": "…"}},
                    {"ok": True, "skill": {"name": "pep-talk", "version": "1.0.0", "sha256": "…", "on": True, "held": None,
                                           "asks": ["body", "light", "speak"],
                                           "shown": ["moves the lamp's body", "changes the light", "speaks and plays sounds"]}}),
    },
    "skills/list": {
        "socket": None,
        "does": "The skills the developer kit pushed to this lamp, each as the running pai-skills loads it with every other skill: one whose function another took first is not on, and says why. SDK access is on by default after setup. The manage-helper exchange allows 60 s.",
        "request": [],
        "response": "`{\"ok\":true,\"skills\":[{name, version, tool, sha256, on, loads, pushed_at, pushed_at_unix_ms}…]}`: `version` and `tool` may be null; `loads` is a loading error or null. `on` requires a loaded, enabled skill that has not been turned off, so `on:false` need not mean a load error. `pushed_at` is UTC and `pushed_at_unix_ms` milliseconds since 1970; or `{\"ok\":false,\"error\":…}`.",
        "example": ({}, {"ok": True, "skills": [{"name": "pep-talk", "version": "1.0.0", "tool": "pep_talk", "sha256": "…", "on": True, "loads": None,
                                                 "pushed_at": "2026-12-03T09:41:07Z", "pushed_at_unix_ms": 1796290867000}]}),
    },
    "skills/remove": {
        "socket": None,
        "does": "Take a skill the developer kit pushed off the lamp. Never another's: a core, Store or made-here skill, or a paired computer's push, is refused. SDK access is on by default after setup. The manage-helper exchange allows 60 s.",
        "request": [("name", "string", "The kit-pushed skill's name: 1 to 64 of `a-z`, `0-9` and `-`.")],
        "response": "`{\"ok\":true,\"said\":\"removed NAME: a running pai-skills lets it go within 2 s\"}`, or `{\"ok\":false,\"error\":…}`.",
        "example": ({"name": "pep-talk"}, {"ok": True, "said": "removed pep-talk: a running pai-skills lets it go within 2 s"}),
    },
    "robot/socket": {
        "socket": None,
        "does": "One line to one of the kit's own stream sockets, and every line it answers. Those are the sockets the other services call (`voice/say`, `actions/call`, `skills/call`, `schedule/call`, `eyes/who`, `tasks/call`, `think/fast`), named exactly; any other path is refused before anything connects.",
        "request": [
            ("path", "string", "The socket's absolute path: one of the kit's, exactly."),
            ("line", "JSON or string", "What to send: JSON as JSON, a string as it is; a line end is added."),
            ("timeout_ms", "unsigned integer", "Whole exchange deadline, including connect and write: {socket_default_ms} unless given, clamped to 1 through {socket_longest_ms}."),
            ("lines", "unsigned integer", "The most lines to read: {most_lines} unless given, clamped to 1 through {most_lines}."),
        ],
        "response": "`{\"lines\":[…]}`, each line as JSON or else a string, until the socket closes or the line limit is reached; with `\"timed_out\":true` when the deadline expires after some. A timeout with no line fails the call; a clean close with no line returns `{\"lines\":[]}`.",
        "example": ({"path": "/run/pai-schedule/call.sock", "line": {"op": "status"}}, {"lines": [{"ok": True, "revision": 7}]}),
    },
}


def render_services(services: dict, catalog: dict) -> str:
    names = [PUBLIC_NAMES.get(name, name) for name in services["names"]]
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
        if path and path.startswith("lampos-"):
            socket_paths[key] = "pai-" + path.removeprefix("lampos-")
        need(path, f"{rel(SERVICES_RS)}: Sockets::under has no `{key}`")
    fill = {
        "say_expires_ms": f"{services['say_expires_ms']:,}",
        "socket_default_ms": f"{services['socket_default_ms']:,}",
        "socket_longest_ms": f"{services['socket_longest_ms']:,}",
        "most_lines": f"{services['most_lines']:,}",
        "memory_closed": services["memory_closed"],
        "tasks_file": services["tasks_file"],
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
        "`sdk/bridge/src/services.rs`, and `gen.py` stops when they are not the ones it describes; what each takes "
        "and answers, and its example, are written by hand in `gen.py`'s `SERVICES` table from the bridge's code and "
        "the programs behind it, not read from a schema. Generated by `gen.py`; do not edit by hand.",
        "",
        "```python",
        "import pai",
        "",
        'with pai.connect("lamp-xxxx.local"):                    # your lamp\'s name or address',
        '    print(pai.call("voice/say", {"text": "Hello"}))     # {\'outcome\': \'spoken\'}',
        "```",
        "",
        "**Two kinds of no.** What the lamp's program answers is the response, its own `error` or refusal included "
        "(a say the voice refused, a tool that could not run). When the bridge itself cannot carry the call, the call "
        "fails (Foxglove's `serviceCallFailure`, an exception in the Python library) with why: "
        f"`{services['no_such_socket']}` when the program is not running, `permission denied: PATH`, "
        f"`nobody answers on PATH`, no reply in time (a connection within {services['connect']}, an answer within "
        f"{services['line']} for ordinary one-line calls), a reply over {services['most_reply']:,} bytes, a body socket whose "
        f"queue stays full for {services['datagram']}, or a request that is not a JSON object. A client may have 16 calls "
        "under way at once. `voice/say`, `robot/socket` and skills management have the waits described below; "
        "app changes and slow jobs also have their own shared limits. A call that has reached the lamp may "
        "continue after its caller disconnects.",
        "",
        "| Service | What it does | Socket |",
        "|---|---|---|",
    ]
    def socket_of(spec: dict) -> str | None:
        where = socket_paths.get(spec["socket"]) if spec["socket"] else None
        return f"{where}/{fmt(spec['file'])}" if where and spec.get("file") else where

    for name in names:
        spec = SERVICES[name]
        where = socket_of(spec)
        where_text = f"`/run/{where}`" if where else ("the kit's" if name == "robot/socket" else "the bridge")
        lines.append(f"| [`{name}`](#{anchor(name)}) | {first_sentence(fmt(spec['does']))} | {where_text} |")
    for name in names:
        spec = SERVICES[name]
        where = socket_of(spec)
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
        lines += ["", "```python", f"pai.call({json.dumps(name)}, {python_literal(request)})"]
        shown = "# Response excerpt (additional fields omitted): " if spec.get("excerpt") else "# -> "
        lines.append(f"{shown}{python_literal(response)}" if response is not None else f"# raises: {fill['memory_closed']}" if name == "memory/call" else "# raises: not yet")
        if "also" in spec:
            again, answer = spec["also"]
            lines += [f"pai.call({json.dumps(name)}, {python_literal(again)})", f"# -> {python_literal(answer)}"]
        lines.append("```")
        catalog[name] = {
            "summary": plain(first_sentence(fmt(spec["does"]))),
            "request": [{"name": f, "type": t, "meaning": plain(fmt(m))} for f, t, m in spec["request"]],
            "response": plain(fmt(spec["response"])),
            "example": {"request": request, "response": response},
        }
        if name == "memory/call":
            catalog[name]["refused"] = fill["memory_closed"]
    return "\n".join(lines) + "\n"


INSTALLED = json.loads((LAMPOS / "tools/rename-installed.json").read_text())
PUBLIC_NAMES = INSTALLED["topic"]
OLD_NAMES = {new: old for old, new in PUBLIC_NAMES.items()}


def public_type(name: str) -> str:
    package, sep, message = name.partition("/")
    types = INSTALLED["type"]
    return types.get(name, types.get(package, package) + sep + message)


def api_name(name: str) -> str:
    return re.sub(r"[^a-z0-9]+", "_", name.lower()).strip("_")


def render_api(catalog: dict) -> str:
    lines = [
        '"""Every topic and service by name, for an editor to complete: `pai.api`.',
        "",
        "    import pai, pai.api",
        '    with pai.connect("lamp-xxxx.local"):',
        "        print(pai.api.topics.room_presence.latest())",
        '        print(pai.api.services.voice_say.call({"text": "Hello"}))',
        "",
        "Made by `sdk/reference/gen.py` from the same sources as the reference; do not edit by hand.",
        '"""',
        "",
        "from ._names import Service, Topic",
    ]
    for kind, made in (("topics", "Topic"), ("services", "Service")):
        names = sorted(catalog[kind])
        need(len({api_name(n) for n in names}) == len(names), f"two {kind} have one name in pai.api")
        lines += ["", "", f"class {kind}:"]
        for name in names:
            said = catalog[kind][name]["summary"].replace("\\", "").replace('"', "'") or name
            lines += [f"    {api_name(name)} = {made}({json.dumps(name)})", f'    """{said}"""']
            if name in OLD_NAMES:
                lines.append(f"    {api_name(OLD_NAMES[name])} = {api_name(name)}")
    return "\n".join(lines) + "\n"


def js_doc(text: str, indent: str = "  ") -> str:
    """`text` as a JSDoc comment on one line."""
    return f"{indent}/** {text.replace('*/', '* /')} */"


def render_api_js(catalog: dict) -> str:
    lines = [
        "// Every topic and service by name, for an editor to complete: `api` from @autonomous-ai/physical-ai.",
        "//",
        '//   import * as pai from "@autonomous-ai/physical-ai";',
        '//   await pai.connect("lamp-xxxx.local");',
        "//   console.log(await pai.api.topics.room_presence.latest());",
        '//   console.log(await pai.api.services.voice_say.call({ text: "Hello" }));',
        "//",
        "// Made by sdk/reference/gen.py from the same sources as the reference; do not edit by hand.",
        "",
        'import { Service, Topic } from "./names.js";',
    ]
    for kind, made in (("topics", "Topic"), ("services", "Service")):
        names = sorted(catalog[kind])
        need(len({api_name(n) for n in names}) == len(names), f"two {kind} have one name in api.js")
        lines += ["", f"export const {kind} = Object.freeze({{"]
        for name in names:
            lines += [js_doc(catalog[kind][name]["summary"] or name), f"  {api_name(name)}: new {made}({json.dumps(name)}),"]
        for name in names:
            if name in OLD_NAMES:
                lines.append(f"  get {api_name(OLD_NAMES[name])}() {{ return this.{api_name(name)}; }},")
        lines.append("});")
    return "\n".join(lines) + "\n"


# A services request field's type, as services.md says it, in TypeScript. A type
# not here is `unknown`: never guessed.
PROSE_TS = {
    "string": "string", "boolean": "boolean", "integer": "number", "number": "number",
    "object": "Record<string, unknown>", "string or null": "string | null", "array": "unknown[]",
}


class TsTypes:
    """`api.d.ts`: each topic's message in TypeScript, from the Rust model topics.md's tables come
    from (never their words), its shared types declared once; each service's request from its
    fields and its answer loosely from its example, which may be an excerpt."""

    def __init__(self, rust: Rust) -> None:
        self.rust = rust
        self.named: dict[str, tuple[str, str] | None] = {}  # name -> (doc, declaration)
        self.topics: dict[str, str] = {}

    def ident(self, obj: Struct | Enum) -> str:
        return re.sub(r"\W+", "_", self.rust.key_of(obj))

    @staticmethod
    def key(name: str) -> str:
        return name if re.fullmatch(r"[A-Za-z_$][\w$]*", name) else json.dumps(name)

    def ts(self, rust_type: str, module: str = "") -> str:
        t = rust_type.replace(" ", "")
        m = re.fullmatch(r"Option<(.+)>", t)
        if m:
            return f"{self.ts(m.group(1), module)} | null"
        m = re.fullmatch(r"(?:Box|Arc|Rc|Cow<'static,)<(.+)>", t) or re.fullmatch(r"Cow<'\w+,(.+)>", t)
        if m:
            return self.ts(m.group(1), module)
        m = re.fullmatch(r"(?:Vec|VecDeque|BTreeSet|HashSet)<(.+)>", t) or re.fullmatch(r"\[(.+);\w+\]", t)
        if m:
            return f"Array<{self.ts(m.group(1), module)}>"
        m = re.fullmatch(r"(?:BTreeMap|HashMap)<([^,]+),(.+)>", t)
        if m:
            return f"Record<string, {self.ts(m.group(2), module)}>"
        if t.startswith("(") and t.endswith(")"):
            return "[" + ", ".join(self.ts(p, module) for p in split_top(t[1:-1])) + "]"
        base = t.split("::")[-1]
        if base in ("String", "str", "&str", "&'staticstr", "PathBuf", "Uuid"):
            return "string"
        if base == "bool":
            return "boolean"
        if base in ("f32", "f64") or re.fullmatch(r"[iu](8|16|32|64|128|size)", base):
            return "number"
        if base == "Value":
            return "unknown"
        if base == "Map<String,Value>":
            return "Record<string, unknown>"
        found = self.rust.find(base, module)
        return self.declare(found) if found is not None else "unknown"

    def object(self, fields: list[Field], module: str) -> str:
        """An object type of `fields`; a flattened field's own type joined to it."""
        own = [f"{self.key(f.name)}{'?' if f.optional else ''}: {self.ts(f.rust, module)}"
               for f in fields if not f.name.startswith("(")]
        flat = [self.ts(f.rust, module) for f in fields if f.name.startswith("(")]
        return " & ".join([("{ " + "; ".join(own) + " }") if own else "{}"] + flat)

    def declare(self, obj: Struct | Enum) -> str:
        name = self.ident(obj)
        if name in self.named:
            return name
        self.named[name] = None  # a type that holds itself names itself
        if isinstance(obj, Struct):
            body = self.ts(obj.tuple_of, obj.module) if obj.tuple_of is not None else self.object(obj.fields, obj.module)
        elif obj.codes:
            body = " | ".join(map(str, obj.codes.values()))
        elif obj.tagged:
            body = " | ".join(
                f"{{ {self.key(obj.tagged)}: {json.dumps(v)} }}"
                + ("" if not obj.variants.get(v) else f" & {self.object(obj.variants[v], obj.module)}")
                for v, _ in obj.values) or "Record<string, unknown>"
        else:
            body = " | ".join(
                json.dumps(v) if v not in obj.variants else f"{{ {self.key(v)}: {self.object(obj.variants[v], obj.module)} }}"
                for v, _ in obj.values) or "string"
        doc = first_sentence(obj.doc)
        # A doc that names another robot framework is left out (PLAIN_WORDS puts the pages' own
        # words plainly; these comments are only here), never the type.
        self.named[name] = ("" if FRAMEWORK.search(doc) else doc, f"export type {name} = {body};")
        return name

    def of_topic(self, topic: str, obj: Struct | Enum | None, sound: bool) -> str:
        if topic == "camera/jpeg":
            return "{ timestamp: { sec: number; nsec: number }; frame_id: string; data: string; format: string }"
        if obj is None:
            return "unknown"
        return f"{{ audio: {self.declare(obj)}; pcm_b64: string }}" if sound else self.declare(obj)

    @staticmethod
    def loose(value: object) -> str:
        """An answer's type from its example: its keys, each optional, and any other key."""
        if isinstance(value, dict):
            kinds = {bool: "boolean", int: "number", float: "number", str: "string", list: "unknown[]", dict: "Record<string, unknown>"}
            own = [f"{TsTypes.key(k)}?: {kinds.get(type(v), 'unknown')}" for k, v in value.items()]
            return "{ " + "; ".join(own + ["[key: string]: unknown"]) + " }"
        return "unknown"

    def render(self, catalog: dict) -> str:
        lines = [
            "// Types for `api` from @autonomous-ai/physical-ai: each topic's message as the Rust types have it, each",
            "// service's request and (loosely: an example may be an excerpt) its answer.",
            "// Made by sdk/reference/gen.py from the same sources as the reference; do not edit by hand.",
            "",
            'import type { Service, Topic } from "./names.js";',
            "",
            "export declare const topics: {",
        ]
        for name in sorted(catalog["topics"]):
            lines += [js_doc(catalog["topics"][name]["summary"] or name),
                      f"  readonly {api_name(name)}: Topic<{json.dumps(name)}, {self.topics.get(name, 'unknown')}>;"]
            if name in OLD_NAMES:
                lines.append(lines[-1].replace(api_name(name), api_name(OLD_NAMES[name]), 1))
        lines += ["};", "", "export declare const services: {"]
        for name in sorted(catalog["services"]):
            spec = catalog["services"][name]
            fields = [f for f in spec["request"] if f["name"] != "…"]
            request = "{ " + "; ".join(
                [f"{self.key(f['name'])}?: {PROSE_TS.get(f['type'], 'unknown')}" for f in fields]
                + (["[key: string]: unknown"] if len(fields) < len(spec["request"]) else [])) + " }"
            if request == "{  }":
                request = "Record<string, never>"
            lines += [js_doc(spec["summary"] or name),
                      f"  readonly {api_name(name)}: Service<{json.dumps(name)}, {request}, {self.loose(spec['example']['response'])}>;"]
            if name in OLD_NAMES:
                lines.append(lines[-1].replace(api_name(name), api_name(OLD_NAMES[name]), 1))
        lines.append("};")
        for name in sorted(self.named):
            declared = self.named[name]
            need(declared is not None, f"api.d.ts: {name} was named and never declared")
            doc, text = declared
            lines += [""] + ([js_doc(doc, "")] if doc else []) + [text]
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
        f"- [topics.md](topics.md): every topic the lamp's sources name ({count}; a lamp lists about "
        f"{ROBOT_LISTS_ABOUT}, `pai ls`, as what runs on it adds its own and some are off on a product lamp), grouped "
        "by body, senses, people and the room, voice, light, "
        "brain, privacy and system, each with its type, kind, rate, fields (type, unit, meaning), who publishes and "
        "who listens, and an example: what a lamp really sent for its machine topics, a made-up one that says so "
        "for every other (below).",
        f"- [services.md](services.md): every service of the bridge ({len(services['names'])}), its request and "
        "response, with an example each.",
        "",
        "**Most programs need only these:**",
        "",
        "| Topic or service | Use it to |",
        "|---|---|",
        "| [`body/joint_states`](topics.md#topic-body-joint_states) | Read where the joints are. |",
        "| [`body/limits`](topics.md#topic-body-limits) | Check this lamp's movement bounds. |",
        "| [`room/presence`](topics.md#topic-room-presence) | Know whether someone is nearby. |",
        "| [`voice/heard`](topics.md#topic-voice-heard) | Read what the lamp heard. |",
        "| [`voice/said`](topics.md#topic-voice-said) | Read what the lamp said. |",
        "| [`camera/jpeg`](topics.md#topic-camera-jpeg) | Get a camera frame. |",
        "| [`voice/say`](services.md#topic-voice-say) | Say a line and wait for its outcome. |",
        "| [`body/mood`](services.md#topic-body-mood) | Ask for a gesture; watch [`body/gesture`](topics.md#topic-body-gesture) for its outcome. |",
        "| [`actions/call`](services.md#topic-actions-call) | Change the light or volume, or call another built-in tool. |",
        "| [`think/fast`](services.md#topic-think-fast) | Get a short model answer, with the lamp's persona by default. |",
        "| [`think/slow`](services.md#topic-think-slow) | Hand a longer job to the agent and follow its events. |",
        "| [`apps/deploy`](services.md#topic-apps-deploy) | Put a Python program on the lamp and run it. |",
        "",
        "## How these pages are made",
        "",
        "Both pages are made by `gen.py` from the lamp's own sources, read fresh each run: the declarations in "
        "`os/crates/msgs` (evaluated by a small Rust program built against `pai-msgs`), the message types and their doc "
        "comments, `os/docs/msgs.md`, the publisher and reader tables in `os/docs/bus.md`, and the bridge's "
        "`sdk/bridge/src/services.rs`. A source that changed shape stops the run with why. Each service's request, "
        "response and example are curated by hand in `gen.py`'s `SERVICES` table, and checked against the bridge's "
        "list of services, not read from a schema. The Python on both pages is the kit's library (`import pai`); "
        "the first program on each page was run as written against library 0.1.0 (first/kit-python `836d95399a`) "
        "and its fake bridge. **What is checked where.** `gen.py` reads every example on the topics page, real or "
        "made up, back as its own Rust type each time it makes the pages, and `gen.py --check` says whether a page "
        "is still what the sources say; CI doesn't run `gen.py`. CI runs `sdk/bridge/tests/reference_examples.rs`, "
        "made with the pages, with `cargo test -p lamp-bridge` from `os/`: the same read-back for every example but those of "
        "what stays on the lamp (`STAYS_HOME`: `robot/did` and its history, #7757, a person's body sounds, #7685, "
        "how a face seems, `humans/seems`, #1671, and what the person at the desk is doing as the eyes read it, "
        "`humans/doing_now`, #10529, "
        "which only `gen.py` checks), so a "
        "type the examples no longer fit fails CI, and a page left behind its sources does not. A few made-up "
        "values the types' own code checks "
        "(a colour's name, a light's level) are written in `gen.py` (`EXAMPLES_OF_TYPES`), and a doc's words the "
        "code no longer bears out are mended there (`MEANING_FIXES`), each checked to be needed still.",
        "",
        "From the repository root, generate the reference pages.",
        "",
        "```sh",
        "python3.12 sdk/reference/gen.py",
        "```",
        "",
        "Check them (exit 1 if a page is not what the sources say now):",
        "",
        "```sh",
        "python3.12 sdk/reference/gen.py --check",
        "```",
        "",
        "Read new examples from a lamp, with its name in place of `lamp-xxxx`:",
        "",
        "```sh",
        "python3.12 sdk/reference/gen.py --capture --url ws://lamp-xxxx.local:8765",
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
    off_on_product_checked()
    PLAIN_USED.clear()
    pages = render(rust, found, msgs_meanings(), bus_map(), bridge(), examples)
    pages = {name: plainly(text) for name, text in pages.items()}
    unused = [said for said, _ in PLAIN_WORDS if said not in PLAIN_USED]
    need(not unused, f"no source says any more: {unused[0] if unused else ''}; take it out of gen.py's PLAIN_WORDS")
    for name, text in pages.items():
        # Line by line: FRAMEWORK, unanchored, is quadratic in a long line that has no match.
        named = next((line for line in text.split("\n") if ROS_WORD.search(line)), None)
        need(named is None, f"{name} would compare the kit to another framework: "
             f"{named[:160] if named else ''}; put it plainly in gen.py's PLAIN_WORDS")
    return pages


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
        if "topics.md" in pages and lesson_topics.lesson(lesson_topics.LESSON.read_text(), pages["topics.md"]) != lesson_topics.LESSON.read_text():
            stale.append(rel(lesson_topics.LESSON))
        if stale:
            print(f"gen.py: not current: {', '.join(stale)}; run python3.12 sdk/reference/gen.py", file=sys.stderr)
            return 1
        print("gen.py: every page is current")
        return 0
    for name, text in pages.items():
        (HERE / name).write_text(text)
    lesson_topics.LESSON.write_text(lesson_topics.lesson(lesson_topics.LESSON.read_text(), (HERE / "topics.md").read_text()))
    print(f"gen.py: wrote {', '.join(pages)} in {rel(HERE)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
