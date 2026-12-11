#!/usr/bin/env python3
# sen63c-check.py — the SEN63C air sensor answers and reads sane values; every
# lamp, every round (kyle-aus, 3 Dec: "check sen63c everytime").
#
#   sen63c-check.py [BUS]    exit 0 pass, 1 fail; prints RECORD SEN63C=...
#
# lampOS's lamp-air service owns the sensor while it runs: its air/state (every
# 5 s on /run/lampos-bus) is read, never the I2C bus beside it (a second reader
# broke lamp-2871's readings for a minute). A reading counts when it is under
# 15 s old with CO2 in it (CO2 comes 22-24 s after a measurement starts); 45 s
# allowed. With lamp-air stopped the sensor is read on I2C bus BUS (default 0)
# at 0x6B the way hal/drivers/environment/sen63c.py does: clock limited to
# 100 kHz, product type 00085700, measurement started, values and device status
# read once CO2 is valid, measurement stopped again. Pass: PM, temperature,
# humidity and CO2 all read and in range, no error bit in the device status
# (bit 21, the fan speed warning, is recorded only).
import json, os, re, subprocess, sys, time
from pathlib import Path

BUS = int(sys.argv[1]) if len(sys.argv) > 1 else 0
FIELDS = ("pm1_0_ug_m3", "pm2_5_ug_m3", "pm4_0_ug_m3", "pm10_ug_m3",
          "humidity_pct", "temperature_c", "co2_ppm")
RANGES = {"pm2_5_ug_m3": (0, 1000), "temperature_c": (0, 60),
          "humidity_pct": (5, 95), "co2_ppm": (300, 10000)}
SPEED_WARNING = 1 << 21


def done(ok, text):
    print(f"RECORD SEN63C={'PASS' if ok else 'FAIL'} {text}", flush=True)
    sys.exit(0 if ok else 1)


def judge(values, status, source):
    bad = [k for k in ("pm2_5_ug_m3", "temperature_c", "humidity_pct", "co2_ppm") if values.get(k) is None]
    if bad:
        done(False, f"no {', '.join(bad)} ({source})")
    out = [k for k, (lo, hi) in RANGES.items() if not lo <= values[k] <= hi]
    text = (f"pm2.5 {values['pm2_5_ug_m3']} ug/m3, {values['temperature_c']} C, "
            f"{values['humidity_pct']} %RH, CO2 {values['co2_ppm']:g} ppm")
    if status is not None:
        text += f", status 0x{status:06x}"
    text += f" ({source})"
    if out:
        done(False, f"out of range: {', '.join(out)}; {text}")
    if status is not None and status & ~SPEED_WARNING:
        done(False, f"device status error bits; {text}")
    done(True, text)


# lamp-air first: a running lamp-air owns the sensor
LATEST = "/run/lampos-bus/air/state/latest"
if subprocess.run(["systemctl", "is-active", "-q", "lamp-air"]).returncode == 0:
    end = time.time() + 45; last = None
    while time.time() < end:
        try:
            head, body = open(LATEST).read().splitlines()[:2]
            age = time.time() - json.loads(head)["at_unix_ms"] / 1000; last = json.loads(body)
            if age < 15 and last.get("co2_ppm") is not None:
                judge({"pm2_5_ug_m3": last.get("pm2_5"), "temperature_c": last.get("temperature"),
                       "humidity_pct": last.get("humidity"), "co2_ppm": last.get("co2_ppm")}, None, "lamp-air")
        except (OSError, ValueError, KeyError):
            pass
        time.sleep(2)
    why = subprocess.run(["journalctl", "-u", "lamp-air", "-n", "1", "-o", "cat", "--no-pager"],
                         capture_output=True, text=True).stdout.strip()
    done(False, f"lamp-air has no fresh reading with CO2 in 45 s (last {last}); lamp-air: {why[:160]}")


def crc8(data):
    crc = 0xFF
    for byte in data:
        crc ^= byte
        for _ in range(8):
            crc = ((crc << 1) ^ (0x31 if crc & 0x80 else 0)) & 0xFF
    return crc


def limit_clock():
    a = Path(f"/sys/class/i2c-adapter/i2c-{BUS}")
    try:
        if not (a / "name").read_text().startswith("SUNXI TWI"):
            return
        m = re.search(r"^twi->freqency\s*=\s*(\d+)", (a / "device/info").read_text(), re.M)
        if m and int(m[1]) > 100_000:
            (a / "device/freq").write_text("100000\n")
    except OSError:
        pass


limit_clock()
try:
    import fcntl
    fd = os.open(f"/dev/i2c-{BUS}", os.O_RDWR)
    fcntl.ioctl(fd, 0x0703, 0x6B)
except OSError as e:
    done(False, f"cannot open I2C bus {BUS}: {e}")


def cmd(command, count=0, delay=0.02):
    os.write(fd, command.to_bytes(2, "big")); time.sleep(delay)
    if not count:
        return []
    d = os.read(fd, count * 3); words = []
    for i in range(0, count * 3, 3):
        if crc8(d[i:i + 2]) != d[i + 2]:
            raise OSError("CRC mismatch")
        words.append(d[i] << 8 | d[i + 1])
    return words


try:
    cmd(0x0104, delay=1.4)  # stop: a measurement left running answers no product name
    product = b"".join(w.to_bytes(2, "big") for w in cmd(0xD002, 16)).split(b"\0", 1)[0]
except OSError as e:
    done(False, f"no answer at 0x6B on I2C bus {BUS}: {e}")
if product != b"00085700":
    done(False, f"product type {product!r}, not 00085700 (SEN63C)")
try:
    cmd(0x0021, delay=0.05)
    end = time.time() + 45; values = {}
    while time.time() < end:
        time.sleep(1)
        if not cmd(0x0202, 1)[0] & 0xFF:
            continue
        words = cmd(0x0471, 7)
        values = {}
        for i, (k, w, scale) in enumerate(zip(FIELDS, words, (10, 10, 10, 10, 100, 200, 1))):
            if w == (0xFFFF if i < 4 else 0x7FFF):
                values[k] = None
            else:
                values[k] = (w - 65536 if i >= 4 and w & 0x8000 else w) / scale
        if values.get("co2_ppm") is not None:
            break
    st = cmd(0xD206, 2); status = st[0] << 16 | st[1]
except OSError as e:
    done(False, f"read failed: {e}")
finally:
    try:
        cmd(0x0104, delay=1.4)
    except OSError:
        pass
if not values:
    done(False, "no data ready in 45 s")
judge(values, status, f"I2C bus {BUS}")
