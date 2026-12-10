"""gpiod: the part of python3-libgpiod 1.6's API that the HAT v2 services use, for an image
without python3-libgpiod (lamp-1baa, 10 Dec 2026). hatv2-setup.sh puts it on the services'
PYTHONPATH only when `import gpiod` fails; with the real module installed it is not used.

Chip(name).get_line(offset); Line.request(consumer, type, flags, default_vals); get_value();
set_value(v); release(). It runs on the kernel's GPIO character device (uAPI v2), as the kit's
input-check.py and factory-run.sh do. No edge events: lamp-fan's tacho stays off without them, as
it does without libgpiod (it only watches the fan's speed).
"""
import fcntl
import os
import struct

LINE_REQ_DIR_AS_IS = 1
LINE_REQ_DIR_IN = 2
LINE_REQ_DIR_OUT = 3
LINE_REQ_FLAG_OPEN_DRAIN = 1
LINE_REQ_FLAG_OPEN_SOURCE = 2
LINE_REQ_FLAG_ACTIVE_LOW = 4
LINE_REQ_FLAG_BIAS_DISABLE = 8
LINE_REQ_FLAG_BIAS_PULL_DOWN = 16
LINE_REQ_FLAG_BIAS_PULL_UP = 32

# struct gpio_v2_line_request (592 bytes) and its flags, from linux/gpio.h
_ACTIVE_LOW, _INPUT, _OUTPUT = 1 << 1, 1 << 2, 1 << 3
_OPEN_DRAIN, _OPEN_SOURCE = 1 << 6, 1 << 7
_PULL_UP, _PULL_DOWN, _BIAS_DISABLED = 1 << 8, 1 << 9, 1 << 10
_FLAGS = ((LINE_REQ_FLAG_OPEN_DRAIN, _OPEN_DRAIN), (LINE_REQ_FLAG_OPEN_SOURCE, _OPEN_SOURCE),
          (LINE_REQ_FLAG_ACTIVE_LOW, _ACTIVE_LOW), (LINE_REQ_FLAG_BIAS_DISABLE, _BIAS_DISABLED),
          (LINE_REQ_FLAG_BIAS_PULL_DOWN, _PULL_DOWN), (LINE_REQ_FLAG_BIAS_PULL_UP, _PULL_UP))


def _iowr(nr, size):
    return (3 << 30) | (size << 16) | (0xB4 << 8) | nr


class Chip:
    def __init__(self, name):
        name = str(name)
        if name.isdigit():
            name = "gpiochip" + name
        self.path = name if name.startswith("/") else "/dev/" + name
        if not os.path.exists(self.path):
            raise OSError(2, "No such GPIO chip", self.path)

    def get_line(self, offset):
        return Line(self, offset)

    def close(self):
        pass


class Line:
    def __init__(self, chip, offset):
        self.chip, self.offset, self.fd = chip, int(offset), None

    def request(self, consumer="", type=LINE_REQ_DIR_IN, flags=0, default_vals=None):
        if self.fd is not None:
            raise OSError(16, "line already requested")
        req = bytearray(592)
        struct.pack_into("<I", req, 0, self.offset)
        req[256:256 + 31] = consumer.encode()[:31].ljust(31, b"\0")
        f = _OUTPUT if type == LINE_REQ_DIR_OUT else (_INPUT if type == LINE_REQ_DIR_IN else 0)
        if type not in (LINE_REQ_DIR_AS_IS, LINE_REQ_DIR_IN, LINE_REQ_DIR_OUT):
            raise ValueError("this gpiod stand-in has no edge events")
        for theirs, ours in _FLAGS:
            if flags & theirs:
                f |= ours
        struct.pack_into("<Q", req, 288, f)
        if type == LINE_REQ_DIR_OUT:
            struct.pack_into("<I", req, 296, 1)            # one attribute
            struct.pack_into("<I", req, 320, 2)            # OUTPUT_VALUES
            struct.pack_into("<Q", req, 328, 1 if default_vals and default_vals[0] else 0)
            struct.pack_into("<Q", req, 336, 1)            # for line 0 of the request
        struct.pack_into("<I", req, 560, 1)                # num_lines
        fd = os.open(self.chip.path, os.O_RDWR)
        try:
            fcntl.ioctl(fd, _iowr(0x07, 592), req)
        finally:
            os.close(fd)
        self.fd = struct.unpack_from("<i", req, 588)[0]

    def get_value(self):
        vals = bytearray(struct.pack("<QQ", 0, 1))
        fcntl.ioctl(self.fd, _iowr(0x0E, 16), vals)
        return struct.unpack_from("<Q", vals, 0)[0] & 1

    def set_value(self, value):
        fcntl.ioctl(self.fd, _iowr(0x0F, 16), bytearray(struct.pack("<QQ", 1 if value else 0, 1)))

    def release(self):
        if self.fd is not None:
            os.close(self.fd)
            self.fd = None
