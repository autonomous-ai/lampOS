"""Transient faults for a marked, offline disposable guest. No product hooks."""
import contextlib
import errno
import os
from pathlib import Path
import stat
import time
import subprocess
import tempfile

import guest_migration as entry
from guest_migration import require


def command(*args):
    return subprocess.run(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL, check=True, timeout=30).stdout


@contextlib.contextmanager
def full():
    # Only allocate on the isolated guest root volume. No persistent filler,
    # unbounded allocation loop, remount or modification of reserved blocks.
    root = entry.RECORDS
    require(root.resolve(strict=True) == root and root.stat().st_dev == Path("/").stat().st_dev,
            "unexpected volume")
    fs = os.statvfs(root)
    limit = fs.f_bfree * fs.f_frsize
    require(0 < limit <= 16 * 1024**3, "outside disposable volume budget")
    with tempfile.TemporaryFile(dir=root) as out:
        offset = 0
        for size in (64 * 1024**2, 1024**2, fs.f_frsize):
            while offset + size <= limit:
                try:
                    os.posix_fallocate(out.fileno(), offset, size)
                except OSError as error:
                    if error.errno != errno.ENOSPC:
                        raise
                    break
                offset += size
        try:
            os.posix_fallocate(out.fileno(), offset, fs.f_frsize)
        except OSError as error:
            require(error.errno == errno.ENOSPC, "no ENOSPC")
        else:
            raise ValueError("disk did not fill")
        require(offset > 0, "already full")
        yield lambda: None


@contextlib.contextmanager
def inodes():
    # Only on the small-inode disposable fixture. Stop on block pressure
    # instead of crediting it as inode exhaustion.
    root = entry.RECORDS
    require(root.resolve(strict=True) == root and root.stat().st_dev == Path("/").stat().st_dev,
            "unexpected inode volume")
    fs = os.statvfs(root)
    require(0 < fs.f_ffree <= 65536 and fs.f_bavail * fs.f_frsize >= 128 * 1024**2,
            "outside inode fixture budget")
    deadline = time.monotonic() + 120
    with tempfile.TemporaryDirectory(dir=root) as work:
        for index in range(65537):
            require(time.monotonic() < deadline, "inode fixture timed out")
            try:
                with open(os.path.join(work, str(index)), "xb"):
                    pass
            except OSError as error:
                fs = os.statvfs(root)
                require(error.errno == errno.ENOSPC and fs.f_ffree == 0
                        and fs.f_bavail > 0 and index > 0, "not inode exhaustion")
                yield lambda: None
                return
        raise ValueError("inode budget exceeded")


@contextlib.contextmanager
def damaged(step, sequence):
    # Show a corrupt file at the real store path without writing to either
    # copy. Prefer the candidate once published or in its numbered slot.
    old = Path("/var/lib/lampos-memory/memory-days.sqlite3")
    new = Path("/var/lib/pai-memory/memory-days.sqlite3")
    path = old
    if new.exists():
        path = new
    elif step == "publishing":
        journal = entry.read(entry.RECORDS / "rename-data.json")
        slots = [i for i, item in enumerate(journal["items"])
                 if item["old"] == "var/lib/lampos-memory"]
        require(len(slots) == 1, "missing memory copy")
        path = Path(f"/var/lib/.pai-rename-{sequence}/{slots[0]}") / old.name
    require(path.resolve(strict=True) == path and stat.S_ISREG(path.lstat().st_mode),
            "unexpected memory file")
    with tempfile.TemporaryDirectory(dir="/run") as work:
        overlay = Path(work) / "invalid"
        overlay.write_bytes(b"invalid synthetic sqlite store")
        overlay.chmod(0o444)
        command("mount", "--bind", overlay, path)
        try:
            command("mount", "-o", "remount,bind,ro", path)
            require(path.samefile(overlay) and os.statvfs(path).f_flag & os.ST_RDONLY,
                    "damage fixture not active")
            yield lambda: require(path.samefile(overlay), "damage fixture lost")
        finally:
            command("umount", path)


@contextlib.contextmanager
def failed_start(reverse):
    unit = ("lamp" if reverse else "pai") + "-memory.service"
    folder = Path("/run/systemd/system") / (unit + ".d")
    folder.mkdir(mode=0o755)
    conf = folder / "99-guest-cut.conf"
    try:
        with conf.open("x") as file:
            file.write("[Service]\nRestart=no\nExecStartPre=/usr/bin/false\n")
        command("systemctl", "daemon-reload")

        def verify():
            result = command("systemctl", "show", "--property=Result,ExecStartPre", unit)
            require(b"Result=exit-code" in result and b"/usr/bin/false" in result
                    and b"status=1" in result, "no observed failed start")

        yield verify
    finally:
        conf.unlink(missing_ok=True)
        folder.rmdir()
        command("systemctl", "daemon-reload")


def inject(fault, route, step, sequence):
    require(entry.synthetic() == "lamp-f3a7", "wrong VM")
    if fault == "full":
        return full()
    if fault == "damaged":
        return damaged(step, sequence)
    require(fault == "start", "unknown fault")
    return failed_start(route != "forward")
