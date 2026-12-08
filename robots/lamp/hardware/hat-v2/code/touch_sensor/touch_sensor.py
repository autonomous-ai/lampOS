"""touch_sensor - HAT v2 head touch pads (2 pads) for Orange Pi 4 Pro.

Hardware (HAT v2 handoff):
  * 2 pads on gpiochip0: line 99 (Touch 1, PD3, pin 35) and line 98 (Touch 2, PD2, pin 33)
  * Active-LOW with internal pull-up: HIGH = idle, LOW = touched

No third-party packages: talks to the kernel GPIO character device (uAPI v2)
directly with ioctl, so it does not depend on python3-libgpiod.

    from touch_sensor import TouchSensor
    ts = TouchSensor(on_touch=lambda pad, n: print(pad, n))
    ts.run()            # blocking;  or ts.poll() from your own loop
"""
import fcntl
import os
import struct
import time

CHIP = "/dev/gpiochip0"
PADS = {"Touch 1": 99, "Touch 2": 98}      # name -> line on gpiochip0

# linux/gpio.h (uAPI v2)
_GET_LINE_IOCTL = 0xC250B407               # GPIO_V2_GET_LINE_IOCTL
_GET_VALUES_IOCTL = 0xC010B40E             # GPIO_V2_LINE_GET_VALUES_IOCTL
_FLAG_INPUT = 1 << 2
_FLAG_BIAS_PULL_UP = 1 << 8
_REQ_SIZE = 592                            # sizeof(struct gpio_v2_line_request)


class TouchSensor:
    def __init__(self, on_touch=None, on_release=None, chip=CHIP, pads=None,
                 debounce=0.03, consumer="touch-sensor"):
        self.pads = dict(pads or PADS)
        self.on_touch = on_touch or (lambda pad, count: None)
        self.on_release = on_release or (lambda pad, held_s: None)
        self.debounce = debounce
        self.names = list(self.pads)
        offsets = [self.pads[n] for n in self.names]

        req = bytearray(_REQ_SIZE)
        struct.pack_into(f"{len(offsets)}I", req, 0, *offsets)          # offsets[64]
        cons = consumer.encode()[:31]
        req[256:256 + len(cons)] = cons                                  # consumer[32]
        struct.pack_into("Q", req, 288, _FLAG_INPUT | _FLAG_BIAS_PULL_UP)  # config.flags
        struct.pack_into("I", req, 560, len(offsets))                    # num_lines
        chip_fd = os.open(chip, os.O_RDONLY)
        try:
            fcntl.ioctl(chip_fd, _GET_LINE_IOCTL, req)
        finally:
            os.close(chip_fd)
        self._fd = struct.unpack_from("i", req, 588)[0]                  # line fd
        self._mask = (1 << len(offsets)) - 1

        time.sleep(0.05)                                                 # let pull-up settle
        now = time.monotonic()
        self._raw = self.levels()
        self._stable = dict(self._raw)
        self._since = {n: now for n in self.names}
        self._down_at = {}
        self.count = {n: 0 for n in self.names}

    def levels(self):
        """Raw pin levels: {name: 0|1}. 0 = touched (active-LOW)."""
        buf = bytearray(struct.pack("QQ", 0, self._mask))
        fcntl.ioctl(self._fd, _GET_VALUES_IOCTL, buf)
        bits = struct.unpack_from("Q", buf, 0)[0]
        return {n: (bits >> i) & 1 for i, n in enumerate(self.names)}

    def touched(self, name):
        return self._stable[name] == 0

    def poll(self):
        """Read once, debounce, fire callbacks. Call every few ms."""
        now = time.monotonic()
        for n, v in self.levels().items():
            if v != self._raw[n]:
                self._raw[n] = v
                self._since[n] = now
            elif v != self._stable[n] and now - self._since[n] >= self.debounce:
                self._stable[n] = v
                if v == 0:
                    self.count[n] += 1
                    self._down_at[n] = now
                    self.on_touch(n, self.count[n])
                else:
                    self.on_release(n, round(now - self._down_at.pop(n, now), 2))

    def run(self, interval=0.002):
        while True:
            self.poll()
            time.sleep(interval)

    def close(self):
        os.close(self._fd)
