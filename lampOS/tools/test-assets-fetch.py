"""Fetch manifest bytes through no-follow directory handles; no device I/O."""
import hashlib
import os
from pathlib import Path
import re
import secrets
import stat
import subprocess
import sys
from urllib.parse import quote

DIRECTORY = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
FILE = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK


def directory(start, parts, create=False):
    """Return an owned handle, never following a path component symlink."""
    current = os.dup(start)
    try:
        for part in parts:
            try:
                child = os.open(part, DIRECTORY, dir_fd=current)
            except FileNotFoundError:
                if not create:
                    os.close(current)
                    return None
                try:
                    os.mkdir(part, mode=0o700, dir_fd=current)
                except FileExistsError:
                    pass
                child = os.open(part, DIRECTORY, dir_fd=current)
            os.close(current)
            current = child
        return current
    except BaseException:
        os.close(current)
        raise


def regular_leaf(parent, leaf):
    try:
        value = os.stat(leaf, dir_fd=parent, follow_symlinks=False)
    except FileNotFoundError:
        return False
    if not stat.S_ISREG(value.st_mode):
        raise ValueError(f"destination leaf must be a regular file: {leaf}")
    return True


def digest(fd):
    os.lseek(fd, 0, os.SEEK_SET)
    result = hashlib.sha256()
    while chunk := os.read(fd, 1024 * 1024):
        result.update(chunk)
    return result.hexdigest()


def manifest(text):
    entries = []
    for line in text.splitlines():
        if not line:
            continue
        match = re.fullmatch(r"([0-9a-f]{64})  (.+)", line)
        if not match:
            raise ValueError("manifest needs a lowercase SHA256 and relative path")
        expected, path = match.groups()
        parts = [part for part in path.split('/') if part not in ('', '.')]
        if path.startswith('/') or not parts or '..' in parts or '\0' in path:
            raise ValueError(f"manifest path must stay relative: {path}")
        entries.append((expected, path, parts))
    return entries


def preflight(root, entries):
    if root is None:
        return
    for _, _, parts in entries:
        parent = directory(root, parts[:-1])
        if parent is not None:
            try:
                regular_leaf(parent, parts[-1])
            finally:
                os.close(parent)


def fetch_one(root, expected, path, parts, base):
    parent = directory(root, parts[:-1], create=True)
    temporary = None
    fd = None
    try:
        leaf = parts[-1]
        if regular_leaf(parent, leaf):
            existing = os.open(leaf, FILE, dir_fd=parent)
            try:
                if not stat.S_ISREG(os.fstat(existing).st_mode):
                    raise ValueError("destination file changed type")
                if digest(existing) == expected:
                    return False
            finally:
                os.close(existing)
        for _ in range(8):
            name = '.test-assets-' + secrets.token_hex(16)
            try:
                fd = os.open(name, os.O_CREAT | os.O_EXCL | os.O_RDWR | os.O_NOFOLLOW,
                             mode=0o600, dir_fd=parent)
            except FileExistsError:
                continue
            temporary = name
            break
        if fd is None:
            raise ValueError("could not allocate a destination temporary file")
        # curl receives only our already-open file, not a traversable output
        # pathname. The directory handle also anchors the final atomic rename.
        subprocess.run(['curl', '-fsS', '-o', '-',
                        base.rstrip('/') + '/' + quote(path, safe='/')],
                       stdin=subprocess.DEVNULL, stdout=fd, check=True)
        got = digest(fd)
        if got != expected:
            raise ValueError(f"sha256 mismatch: {path} (want {expected}, got {got})")
        os.fsync(fd)
        regular_leaf(parent, leaf)
        os.rename(temporary, leaf, src_dir_fd=parent, dst_dir_fd=parent)
        temporary = None
        return True
    finally:
        if fd is not None:
            os.close(fd)
        try:
            if temporary is not None:
                os.unlink(temporary, dir_fd=parent)
        finally:
            os.close(parent)


def fetch(destination, base, text):
    entries = manifest(text)
    if '..' in Path(destination).parts:
        raise ValueError("destination must be a physical path without '..'")
    absolute = Path(os.path.abspath(destination))
    anchor = os.open('/', DIRECTORY)
    root = None
    try:
        root = directory(anchor, absolute.parts[1:])
        preflight(root, entries)
        if root is None:
            root = directory(anchor, absolute.parts[1:], create=True)
        kept = fetched = 0
        for expected, path, parts in entries:
            if fetch_one(root, expected, path, parts, base):
                fetched += 1
            else:
                kept += 1
        print(f"kept {kept}, fetched {fetched}, into {destination}")
    finally:
        if root is not None:
            os.close(root)
        os.close(anchor)


if __name__ == '__main__':
    try:
        if len(sys.argv) != 3 or not sys.argv[1]:
            raise ValueError("usage: test-assets-fetch.py DEST BASE (manifest on stdin)")
        fetch(sys.argv[1], sys.argv[2], sys.stdin.read())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"test-assets fetch: {error}")
