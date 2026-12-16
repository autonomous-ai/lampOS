"""A package's tar entries byte for byte as lamp-skills writes them, from the SDK's lampos.push
(`MANIFEST`, `_entry`), so one folder packs to one SHA-256 with pai, the SDK and lamp-skills."""

from __future__ import annotations

from .errors import AppError

MANIFEST = "lamp-skill.json"


def _octal(value: int, width: int) -> bytes:
    # The tar crate's `octal_into`: zero-padded digits, then a NUL.
    return f"{value:o}".rjust(width - 1, "0").encode() + b"\0"


def _entry(path: str, data: bytes) -> bytes:
    """One ustar header and its data, padded to 512 bytes, byte for byte as
    lamp-skills' `tar::Header::new_ustar` writes them (package.rs `append`):
    mode 0644, mtime 0, owner 0, no user or group names, the checksum as
    seven octal digits and a NUL. So one folder packs to one SHA-256 here,
    in JS and in `lamp-skills pack` (harness-reviewer's P3 on #4029)."""
    name, prefix = path.encode(), b""
    if len(name) > 100:
        # The prefix is up to the last `/` within 155 bytes, as the tar
        # crate's ustar `set_path` peels it. Where that leaves a name over
        # 100, or there is no such `/`, the crate writes a GNU long-name
        # entry instead: refused here, so the bytes stay the crate's (paths
        # are ASCII by `path_ok`, so bytes are characters).
        cut = path.rfind("/", 0, 156)
        if cut < 0 or len(path) - cut - 1 > 100:
            raise AppError(f"{path}: longer than a tar header holds; shorten its folders", code="bad_request")
        prefix, name = path[:cut].encode(), path[cut + 1 :].encode()
    header = bytearray(512)
    header[0 : len(name)] = name
    header[100:108] = _octal(0o644, 8)
    header[108:116] = _octal(0, 8)
    header[116:124] = _octal(0, 8)
    header[124:136] = _octal(len(data), 12)
    header[136:148] = _octal(0, 12)
    header[148:156] = b" " * 8
    header[156:157] = b"0"
    header[257:265] = b"ustar\x0000"
    header[345 : 345 + len(prefix)] = prefix
    header[148:156] = _octal(sum(header), 8)
    return bytes(header) + data + bytes(-len(data) % 512)
