#!/usr/bin/env python3
# lamp-dev-privacy.py (HAT v2 internal dev lamp): the privacy slide for lamp-controls' --privacy-from file.
# HAT v2: privacy ON is the slide's position 2, PL9 high and PL4 low (the hardware lead, 9 Dec 2026).
# lampOS (18439 to 18890 at least) takes only v1's slide (chip 1 line 9, LOW muted), which reads v2 backwards, so lamp-controls
# reads this file instead: "closed" (muted) while PL9 is high (position 2, or between positions), "open"
# while PL9 is low and PL4 high (position 1), "short" with both ends low (unreadable: microphones closed).
# A change counts after 30 ms, the hardware team's slide filter. Remove once lampOS has its v2 map (#9865).
import fcntl, os, struct, time
OUT = "/run/lamp-dev/privacy"
INPUT, PULL_UP = 1 << 2, 1 << 8
def iowr(nr, size): return (3 << 30) | (size << 16) | (0xB4 << 8) | nr
req = bytearray(592)                                   # struct gpio_v2_line_request
struct.pack_into("<II", req, 0, 9, 4)                  # offsets: PL9, PL4
req[256:256 + 17] = b"lamp-dev-privacy\0"
struct.pack_into("<Q", req, 288, INPUT | PULL_UP)
struct.pack_into("<I", req, 560, 2)
while True:
    try:
        chip = os.open("/dev/gpiochip1", os.O_RDWR)
        try:
            fcntl.ioctl(chip, iowr(0x07, 592), req)
        finally:
            os.close(chip)
        break
    except OSError as e:
        print(f"chip 1 lines 9 and 4 not free yet ({e}); again in 1 s", flush=True)
        time.sleep(1)
fd = struct.unpack_from("<i", req, 588)[0]
def state():
    vals = bytearray(struct.pack("<QQ", 0, 3))
    fcntl.ioctl(fd, iowr(0x0E, 16), vals)
    bits = struct.unpack_from("<Q", vals, 0)[0]
    pl9, pl4 = bits & 1, (bits >> 1) & 1
    return "closed" if pl9 else ("open" if pl4 else "short")
def write(s):
    tmp = OUT + ".new"
    with open(tmp, "w") as f:
        f.write(s + "\n")
    os.chmod(tmp, 0o644)
    os.replace(tmp, OUT)
    print(f"privacy slide: {s} ({'position 2, privacy ON' if s == 'closed' else 'position 1, privacy off' if s == 'open' else 'both ends low: a short'})", flush=True)
cur = state(); write(cur)
cand, since = cur, time.monotonic()
while True:
    s, now = state(), time.monotonic()
    if s != cand:
        cand, since = s, now
    elif s != cur and now - since >= 0.03:
        cur = s
        write(cur)
    time.sleep(0.005)
