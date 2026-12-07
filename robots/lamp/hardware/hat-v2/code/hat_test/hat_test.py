#!/usr/bin/env python3
"""
HAT v2 (PCB_Lamp_Main_v2) hardware test web app — OrangePi 4 Pro (A733 / sun60iw2).

Chạy:   sudo python3 hat_test.py [--port 8080]
Mở:     http://<ip-board>:8080

Chỉ dùng thư viện chuẩn Python + gói apt: python3-libgpiod, python3-spidev,
python3-serial, i2c-tools, alsa-utils, v4l-utils (xem setup_hat_test.sh).
Không dùng song song với lelamp (tranh chấp GPIO / SPI / servo).
"""
import argparse
import glob
import json
import math
import os
import re
import struct
import subprocess
import threading
import time
import wave
from collections import deque
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

try:
    import gpiod  # python3-libgpiod (v1.6 trên Debian Bookworm)
except ImportError:
    gpiod = None

# ───────────────────────────── Pin map HAT v2 ─────────────────────────────
# name, chip, line, bias, active_low, mô tả
INPUTS = [
    # PL9 + PL4 = 2 đầu của 1 công tắc gạt (chân giữa xuống GND): gạt bên nào, chân bên đó xuống LOW
    ("SW_MODE", 1, 9, "as-is", True, "Công tắc gạt · vị trí 1 · PL9 · pin 11"),
    ("BT_MUTE", 1, 4, "as-is", True, "Công tắc gạt · vị trí 2 · PL4 · pin 7"),
    ("BT_2", 1, 12, "as-is", True, "Nút · PL12 · pin 13"),
    # BT_3 = PL5 (pin 16). PCB sau đi thẳng vào PL5; board test hiện có dây câu từ pin 15 (PK24).
    # PK24 KHÔNG được claim / xuất mức (đang dính chung net 3.3V với PL5 + R18).
    ("BT_3", 1, 5, "as-is", True, "Nút · PL5 · pin 16"),
    # Touch ở đầu đèn: active-LOW (HIGH = chưa chạm, LOW = đang chạm) → pull-up để hở dây = "chưa chạm"
    ("TOUCH1", 0, 99, "up", True, "Touch 1 · net TOUCH1 · PD3 · pin 35 · LOW = chạm"),
    ("TOUCH2", 0, 98, "up", True, "Touch 2 · net TOUCH3 · PD2 · pin 33 · LOW = chạm"),
    ("FAN_TACHO", 0, 96, "as-is", False, "Quạt tacho · PD0 · pin 29"),
    # ENA_PWR đã hàn cứng lên 3V3 → 12V_OUT luôn bật. CHỈ ĐỌC, tuyệt đối không xuất mức
    # (xuất 0 sẽ chập 3V3 xuống GND qua chân SoC).
    ("ENA_PWR", 0, 97, "as-is", False, "12V_OUT · ENA_PWR nối cứng 3V3 · PD1 (chỉ đọc)"),
]
# Đã bỏ khỏi test: encoder EC11 (PD6/PD7/PL13), net TOUCH2 (PD4).
# name, chip, line, giá trị mặc định (an toàn), mô tả
OUTPUTS = [
    ("MUTE_AMP", 0, 37, 1, "1 = ampli MUTE, 0 = ampli chạy · PB5"),
]
FAN_GPIO = (0, 101)  # PD5 khi không dùng overlay pwm5

USB_EXPECT = {
    "1a86:8091": "CH334 USB hub (HAT)",
    "1a86:55d3": "CH343 servo UART (HAT)",
    "2886:0019": "ReSpeaker Lite – audio + mic (bản ReSpeaker; bản basic dùng USB DAC + USB mic)",
}
AUDIO_PREFER = ("Lite",)  # card chọn sẵn trong UI nếu có

QDEC = {(0, 1): 1, (1, 3): 1, (3, 2): 1, (2, 0): 1,
        (1, 0): -1, (3, 1): -1, (2, 3): -1, (0, 2): -1}


def now_s():
    return time.strftime("%H:%M:%S")


def run(cmd, timeout=10):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return p.returncode, (p.stdout + p.stderr).strip()
    except FileNotFoundError:
        return 127, f"không có lệnh {cmd[0]}"
    except subprocess.TimeoutExpired:
        return 124, "timeout"


def read(path, default=""):
    try:
        with open(path) as f:
            return f.read().strip()
    except OSError:
        return default


def write(path, val):
    with open(path, "w") as f:
        f.write(str(val))


# ───────────────────────────── GPIO ─────────────────────────────
class Gpio:
    def __init__(self):
        self.errors = {}
        self.chips = {}
        self.in_lines = {}
        self.out_lines = {}
        self.out_vals = {}
        self.raw = {}
        self.active = {}
        self.counts = {n[0]: 0 for n in INPUTS}
        self.last_ts = {}
        self.enc_pos = 0
        self.enc_state = None
        self.tacho_edges = 0
        self.rpm = 0
        self.log = deque(maxlen=60)
        self.fan_line = None
        self.lock = threading.Lock()
        if gpiod is None:
            self.errors["gpiod"] = "Chưa cài python3-libgpiod (chạy setup_hat_test.sh)"
            return
        self._bias = {
            "as-is": 0,
            "down": getattr(gpiod, "LINE_REQ_FLAG_BIAS_PULL_DOWN", 0),
            "up": getattr(gpiod, "LINE_REQ_FLAG_BIAS_PULL_UP", 0),
        }
        for name, chip, line, val, _ in OUTPUTS:
            try:
                ln = self._chip(chip).get_line(line)
                ln.request(consumer="hat-test", type=gpiod.LINE_REQ_DIR_OUT, default_vals=[val])
                self.out_lines[name] = ln
                self.out_vals[name] = val
            except Exception as e:
                self.errors[name] = str(e)
        for name, chip, line, bias, al, _ in INPUTS:
            try:
                ln = self._chip(chip).get_line(line)
                ln.request(consumer="hat-test", type=gpiod.LINE_REQ_DIR_IN, flags=self._bias[bias])
                self.in_lines[name] = (ln, al)
            except Exception as e:
                self.errors[name] = str(e)
        threading.Thread(target=self._loop, daemon=True).start()

    def _chip(self, n):
        if n not in self.chips:
            try:
                self.chips[n] = gpiod.Chip(f"gpiochip{n}")
            except Exception:
                self.chips[n] = gpiod.Chip(f"/dev/gpiochip{n}")
        return self.chips[n]

    def set_out(self, name, val):
        ln = self.out_lines.get(name)
        if not ln:
            raise RuntimeError(f"{name} chưa claim được: {self.errors.get(name)}")
        ln.set_value(1 if val else 0)
        self.out_vals[name] = 1 if val else 0
        self.log.append(f"{now_s()} {name} = {self.out_vals[name]}")

    def fan_gpio(self, on):
        if self.fan_line is None:
            ln = self._chip(FAN_GPIO[0]).get_line(FAN_GPIO[1])
            ln.request(consumer="hat-test", type=gpiod.LINE_REQ_DIR_OUT, default_vals=[0])
            self.fan_line = ln
        self.fan_line.set_value(1 if on else 0)

    def _loop(self):
        t0 = time.time()
        while True:
            for name, (ln, al) in self.in_lines.items():
                try:
                    v = ln.get_value()
                except Exception:
                    continue
                prev_raw = self.raw.get(name)
                self.raw[name] = v
                act = (v == 0) if al else (v == 1)
                prev = self.active.get(name)
                self.active[name] = act
                if name == "FAN_TACHO":
                    if prev_raw == 0 and v == 1:
                        self.tacho_edges += 1
                    continue
                if prev is not None and act and not prev:
                    self.counts[name] += 1
                    self.last_ts[name] = now_s()
                    if name not in ("ENC_A", "ENC_B"):
                        self.log.append(f"{now_s()} {name} kích hoạt (#{self.counts[name]})")
            if "ENC_A" in self.raw and "ENC_B" in self.raw:
                s = (self.raw["ENC_A"] << 1) | self.raw["ENC_B"]
                if self.enc_state is not None and s != self.enc_state:
                    self.enc_pos += QDEC.get((self.enc_state, s), 0)
                self.enc_state = s
            t = time.time()
            if t - t0 >= 1.0:
                self.rpm = int(self.tacho_edges * 30 / (t - t0))  # 2 xung / vòng
                self.tacho_edges = 0
                t0 = t
            time.sleep(0.0005)

    def snapshot(self):
        return {
            "inputs": [
                {"name": n, "desc": d, "raw": self.raw.get(n), "active": self.active.get(n),
                 "count": self.counts.get(n, 0), "last": self.last_ts.get(n), "err": self.errors.get(n)}
                for n, _, _, _, _, d in INPUTS
            ],
            "outputs": [
                {"name": n, "desc": d, "val": self.out_vals.get(n), "err": self.errors.get(n)}
                for n, _, _, _, d in OUTPUTS
            ],
            "enc_pos": self.enc_pos,
            "enc_detent": round(self.enc_pos / 4, 2),
            "rpm": self.rpm,
            "log": list(self.log)[-25:][::-1],
            "gpiod_err": self.errors.get("gpiod"),
        }


# ───────────────────────────── WS2812 qua SPI3 ─────────────────────────────
class Led:
    LUT = [[0xF8 if b & (1 << (7 - i)) else 0xC0 for i in range(8)] for b in range(256)]

    def __init__(self):
        self.spi = None
        self.err = None
        self.count = 32
        self.bright = 0.2
        self.mode = "off"
        self.color = (255, 0, 0)
        self.index = 0
        self.dirty = True
        try:
            import spidev
            s = spidev.SpiDev()
            s.open(3, 0)
            s.max_speed_hz = 6_400_000
            s.mode = 0
            self.spi = s
        except Exception as e:
            self.err = f"Không mở được /dev/spidev3.0: {e} (bật overlay spi3-cs0-cs1-spidev + reboot)"
        threading.Thread(target=self._loop, daemon=True).start()

    def _show(self, px):
        if not self.spi:
            return
        buf = [0] * 10
        lut = self.LUT
        br = self.bright
        for r, g, b in px:
            buf += lut[int(g * br)] + lut[int(r * br)] + lut[int(b * br)]
        buf += [0] * 250
        self.spi.writebytes2(buf)

    def set(self, mode=None, color=None, count=None, bright=None, index=None):
        if index is not None:
            self.index = int(index)
        if mode:
            self.mode = mode
        if color:
            self.color = tuple(int(color[i:i + 2], 16) for i in (1, 3, 5))
        if count:
            self.count = max(1, min(300, int(count)))
        if bright is not None:
            self.bright = max(0.0, min(1.0, float(bright)))
        self.dirty = True

    def _loop(self):
        step = 0
        while True:
            try:
                n = self.count
                if self.mode == "rainbow":
                    px = []
                    for i in range(n):
                        h = ((i / n) + step / 120) % 1.0
                        px.append(_hsv(h))
                    self._show(px)
                elif self.mode == "chase":
                    px = [(0, 0, 0)] * n
                    px[step % n] = self.color
                    self._show(px)
                elif self.mode == "rgbw":
                    c = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)][(step // 30) % 4]
                    self._show([c] * n)
                elif self.mode == "index" and self.dirty:
                    # chỉ 1 LED sáng → kiểm tra vị trí LED số 0 và chiều đánh số
                    px = [(0, 0, 0)] * n
                    px[self.index % n] = self.color
                    self._show(px)
                elif self.mode == "count" and self.dirty:
                    # LED đầu xanh lá, LED cuối trắng, giữa xanh dương mờ → đếm đủ số LED
                    px = [(0, 0, 40)] * n
                    px[0] = (0, 255, 0)
                    px[-1] = (255, 255, 255)
                    self._show(px)
                elif self.mode == "gradient" and self.dirty:
                    self._show([(int(255 * i / max(1, n - 1)),) * 3 for i in range(n)])
                elif self.dirty:
                    self._show([self.color if self.mode == "solid" else (0, 0, 0)] * n)
                self.dirty = False
            except Exception as e:
                self.err = f"SPI write lỗi: {e}"
            step += 1
            time.sleep(1 / 30)


def _hsv(h):
    i = int(h * 6)
    f = h * 6 - i
    q, t = int(255 * (1 - f)), int(255 * f)
    return [(255, t, 0), (q, 255, 0), (0, 255, t), (0, q, 255), (t, 0, 255), (255, 0, q)][i % 6]


# ───────────────────────────── Servo Feetech STS ─────────────────────────────
class Servo:
    """Feetech STS3215 qua CH343 (half-duplex tự đảo chiều trên HAT).

    Bảng nhớ (little-endian): 3-4 model, 5 ID, 6 baud, 9-10 min angle, 11-12 max angle,
    31-32 offset (bit11 dấu), 33 mode, 40 torque (128 = set vị trí hiện tại thành 2048),
    41 acc, 42-43 goal pos, 46-47 goal speed, 55 khoá EEPROM, 56-57 vị trí, 58-59 tốc độ (bit15 dấu),
    60-61 tải (bit10 dấu, 0.1 %), 62 điện áp (0.1 V), 63 nhiệt độ, 65 trạng thái lỗi, 66 đang chạy,
    69-70 dòng (6.5 mA/đơn vị).
    """
    ERR_BITS = {0: "điện áp", 1: "cảm biến góc", 2: "quá nhiệt", 3: "quá dòng", 5: "quá tải"}

    def __init__(self):
        self.ser = None
        self.lock = threading.Lock()
        self.port = None
        self.baud = 1000000
        self.ids = []
        self.info_cache = {}
        self.live = {}
        self.calib = None  # {id: [min, max]}
        threading.Thread(target=self._live_loop, daemon=True).start()

    # ── giao thức ──
    def open(self, port, baud):
        import serial
        if self.ser and self.ser.port == port and self.ser.baudrate == baud and self.ser.is_open:
            return
        if self.ser:
            self.ser.close()
        self.ser = serial.Serial(port, baud, timeout=0.005)
        self.port, self.baud = port, baud

    def _tx(self, sid, instr, params, wait=0.03):
        body = [sid, len(params) + 2, instr] + params
        pkt = bytes([0xFF, 0xFF] + body + [(~sum(body)) & 0xFF])
        self.ser.reset_input_buffer()
        self.ser.write(pkt)
        self.ser.flush()
        if sid == 0xFE:
            return None
        buf = b""
        end = time.time() + wait
        while time.time() < end:
            buf += self.ser.read(64)
            r = self._parse(buf, sid, pkt)
            if r is not None:
                return r
        return None

    @staticmethod
    def _parse(buf, sid, pkt):
        if buf.startswith(pkt):
            buf = buf[len(pkt):]
        i = buf.find(b"\xff\xff")
        while i >= 0 and len(buf) >= i + 6:
            ln = buf[i + 3]
            if len(buf) < i + 4 + ln:
                return None
            fr = buf[i + 2:i + 4 + ln]
            if fr[0] == sid and ((~sum(fr[:-1])) & 0xFF) == fr[-1]:
                return {"err": fr[2], "params": list(fr[3:-1])}
            i = buf.find(b"\xff\xff", i + 1)
        return None

    def read(self, sid, addr, n):
        r = self._tx(sid, 0x02, [addr, n])
        return r["params"] if r and len(r["params"]) == n else None

    def write(self, sid, addr, data):
        return self._tx(sid, 0x03, [addr] + data)

    def ping(self, sid):
        return self._tx(sid, 0x01, []) is not None

    @staticmethod
    def _u16(b, i):
        return b[i] | b[i + 1] << 8

    @staticmethod
    def _sm(v, bit):
        return -(v & ((1 << bit) - 1)) if v & (1 << bit) else v

    def _need(self):
        if not self.port:
            raise RuntimeError("Chưa quét servo")
        self.open(self.port, self.baud)

    # ── đọc ──
    def _detail(self, sid):
        e = self.read(sid, 0, 34)
        if not e:
            return {"id": sid}
        return {"id": sid, "fw": f"{e[0]}.{e[1]}", "model": self._u16(e, 3), "baud_idx": e[6],
                "min": self._u16(e, 9), "max": self._u16(e, 11), "offset": self._sm(self._u16(e, 31), 11),
                "mode": e[33]}

    def _status(self, sid):
        b = self.read(sid, 56, 15)
        if not b:
            return None
        err = b[9]
        return {"pos": self._u16(b, 0), "speed": self._sm(self._u16(b, 2), 15),
                "load": round(self._sm(self._u16(b, 4), 10) / 10, 1), "volt": b[6] / 10, "temp": b[7],
                "err": err, "err_txt": [t for k, t in self.ERR_BITS.items() if err >> k & 1],
                "moving": bool(b[10]), "current": round(self._u16(b, 13) * 6.5)}

    def _live_loop(self):
        while True:
            if self.ids and self.port:
                with self.lock:
                    try:
                        self.open(self.port, self.baud)
                        torque = {}
                        for sid in list(self.ids):
                            st = self._status(sid)
                            t = self.read(sid, 40, 1)
                            if st:
                                st["torque"] = bool(t and t[0])
                                st["t"] = time.time()
                                self.live[sid] = st
                                if self.calib is not None and sid in self.calib:
                                    mn, mx = self.calib[sid]
                                    self.calib[sid] = [min(mn, st["pos"]), max(mx, st["pos"])]
                            elif sid in self.live:
                                self.live[sid]["stale"] = True
                    except Exception:
                        pass
            time.sleep(0.12)

    # ── lệnh ──
    def scan(self, port, baud, lo, hi):
        with self.lock:
            self.open(port, baud)
            found = [i for i in range(max(0, lo), min(253, hi) + 1) if self.ping(i)]
            self.ids = found
            self.live = {}
            self.info_cache = {i: self._detail(i) for i in found}
            return list(self.info_cache.values())

    def goto(self, sid, pos, speed=800, acc=30):
        pos, speed, acc = max(0, min(4095, int(pos))), max(50, min(3400, int(speed))), max(0, min(254, int(acc)))
        with self.lock:
            self._need()
            self.write(sid, 40, [1])
            self.write(sid, 41, [acc, pos & 0xFF, pos >> 8, 0, 0, speed & 0xFF, speed >> 8])
        return {"id": sid, "goal": pos}

    def torque(self, sid, on):
        with self.lock:
            self._need()
            for i in (self.ids if sid == "all" else [int(sid)]):
                self.write(i, 40, [1 if on else 0])
        return {"ok": True}

    def set_zero(self, sid):
        """Ghi offset để vị trí hiện tại thành 2048 (giữa). Lưu trong EEPROM servo."""
        with self.lock:
            self._need()
            self.write(sid, 40, [128])
            time.sleep(0.1)
            self.info_cache[sid] = self._detail(sid)
        return self.info_cache[sid]

    def set_id(self, sid, new):
        new = int(new)
        if not 0 <= new <= 252:
            raise ValueError("ID phải trong 0–252")
        with self.lock:
            self._need()
            if new != sid and self.ping(new):
                raise RuntimeError(f"ID {new} đã có servo khác dùng")
            self.write(sid, 55, [0])          # mở khoá EEPROM
            self.write(sid, 5, [new])
            time.sleep(0.05)
            self.write(new, 55, [1])          # khoá lại (đã mang ID mới)
            if not self.ping(new):
                raise RuntimeError("Không thấy servo ở ID mới — kiểm tra lại")
            self.ids = sorted(set(i for i in self.ids if i != sid) | {new})
            self.live.pop(sid, None)
            self.info_cache.pop(sid, None)
            self.info_cache[new] = self._detail(new)
        return {"old": sid, "new": new}

    def calib_start(self):
        with self.lock:
            self._need()
            self.calib = {}
            for i in self.ids:
                self.write(i, 40, [0])
                st = self._status(i)
                if st:
                    self.calib[i] = [st["pos"], st["pos"]]
        return {"ids": list(self.calib)}

    def calib_stop(self):
        r, self.calib = self.calib or {}, None
        return {str(k): v for k, v in r.items()}

    def set_limits(self, sid, mn, mx):
        mn, mx = max(0, min(4095, int(mn))), max(0, min(4095, int(mx)))
        if mn >= mx:
            raise ValueError("min phải nhỏ hơn max")
        with self.lock:
            self._need()
            self.write(sid, 55, [0])
            self.write(sid, 9, [mn & 0xFF, mn >> 8, mx & 0xFF, mx >> 8])
            self.write(sid, 55, [1])
            time.sleep(0.05)
            self.info_cache[sid] = self._detail(sid)
        return self.info_cache[sid]

    def snapshot(self):
        return {"port": self.port, "baud": self.baud, "ids": self.ids,
                "info": {str(k): v for k, v in self.info_cache.items()},
                "live": {str(k): v for k, v in self.live.items()},
                "calib": {str(k): v for k, v in self.calib.items()} if self.calib is not None else None}


# ───────────────────────────── Ampli tự động ─────────────────────────────
class AmpAuto:
    """Bỏ mute TPA3138 khi card USB audio đang phát, mute sau HOLD giây im lặng."""
    HOLD = 2.0
    STATES = ("PREPARED", "RUNNING", "DRAINING")

    def __init__(self, gpio):
        self.g = gpio
        self.on = True
        self.playing = False
        threading.Thread(target=self._loop, daemon=True).start()

    @staticmethod
    def _files():
        out = []
        for c in glob.glob("/proc/asound/card*"):
            if os.path.exists(c + "/usbid"):  # chỉ card USB (ReSpeaker Lite / USB DAC)
                out += glob.glob(c + "/pcm*p/sub*/status")
        return out

    def _is_playing(self, files):
        for f in files:
            try:
                with open(f) as fh:
                    h = fh.readline()
            except OSError:
                continue
            if h.startswith("state:") and h.split(":", 1)[1].strip() in self.STATES:
                return True
        return False

    def _loop(self):
        last, files, scan = 0.0, [], 0.0
        while True:
            now = time.monotonic()
            if now - scan > 2:
                files, scan = self._files(), now
            p = self._is_playing(files)
            self.playing = p
            if self.on and "MUTE_AMP" in self.g.out_lines:
                if p:
                    last = now
                    if self.g.out_vals.get("MUTE_AMP") != 0:
                        self.g.set_out("MUTE_AMP", 0)
                elif now - last >= self.HOLD and self.g.out_vals.get("MUTE_AMP") != 1:
                    self.g.set_out("MUTE_AMP", 1)
            time.sleep(0.02)


# ───────────────────────────── Sensirion SEN63C (I2C 0x6B) ─────────────────────────────
class Sen63c:
    """PM1/2.5/4/10 + RH + T + CO2. Lệnh theo driver chính thức Sensirion embedded-i2c-sen63c."""
    ADDR = 0x6B
    I2C_SLAVE = 0x0703
    CMD_START, CMD_STOP, CMD_READY, CMD_READ = 0x0021, 0x0104, 0x0202, 0x0471
    CMD_NAME, CMD_SERIAL, CMD_STATUS, CMD_RESET = 0xD014, 0xD033, 0xD206, 0xD304

    def __init__(self):
        self.fd = None
        self.bus = None
        self.err = None
        self.info = {}
        self.data = None
        self.ts = None
        self.running = False
        self.hist = deque(maxlen=300)
        self.lock = threading.Lock()
        threading.Thread(target=self._loop, daemon=True).start()

    @staticmethod
    def _crc(b):
        c = 0xFF
        for x in b:
            c ^= x
            for _ in range(8):
                c = ((c << 1) ^ 0x31) & 0xFF if c & 0x80 else (c << 1) & 0xFF
        return c

    def _open(self):
        if self.fd is not None:
            return
        import fcntl
        bus = None
        for d in glob.glob("/sys/bus/i2c/devices/i2c-*"):
            if "2510000" in os.path.realpath(d):  # twi0 = PB2/PB3 trên HAT
                bus = int(d.rsplit("-", 1)[1])
        if bus is None:
            raise RuntimeError("Không thấy bus I2C twi0 (bật overlay i2c0 + reboot)")
        fd = os.open(f"/dev/i2c-{bus}", os.O_RDWR)
        fcntl.ioctl(fd, self.I2C_SLAVE, self.ADDR)
        self.fd, self.bus = fd, bus

    def _cmd(self, cmd, delay, nwords=0, args=()):
        buf = bytes([cmd >> 8, cmd & 0xFF])
        for a in args:
            w = bytes([a >> 8, a & 0xFF])
            buf += w + bytes([self._crc(w)])
        os.write(self.fd, buf)
        time.sleep(delay)
        if not nwords:
            return []
        raw = os.read(self.fd, nwords * 3)
        out = []
        for i in range(nwords):
            w = raw[i * 3:i * 3 + 2]
            if self._crc(w) != raw[i * 3 + 2]:
                raise RuntimeError(f"CRC sai ở word {i} (cmd 0x{cmd:04X})")
            out.append(w)
        return out

    def _string(self, cmd):
        words = self._cmd(cmd, 0.02, 16)
        return b"".join(words).split(b"\0")[0].decode(errors="replace")

    def _identify(self):
        self.info = {"bus": f"/dev/i2c-{self.bus}", "addr": "0x6B",
                     "name": self._string(self.CMD_NAME), "serial": self._string(self.CMD_SERIAL)}

    def status(self):
        w = self._cmd(self.CMD_STATUS, 0.02, 2)
        v = int.from_bytes(w[0] + w[1], "big")
        # Ý nghĩa từng bit: xem datasheet SEN6x (fan / RH&T / gas / CO2 / PM error, fan speed warning)
        return {"raw": f"0x{v:08X}", "ok": v == 0}

    def start(self):
        with self.lock:
            self._open()
            self._cmd(self.CMD_START, 0.05)
            self.running = True

    def stop(self):
        with self.lock:
            self._open()
            self._cmd(self.CMD_STOP, 1.4)
            self.running = False

    def reset(self):
        with self.lock:
            self._open()
            self._cmd(self.CMD_RESET, 1.2)
            self.running = False
            self.data = None

    def _read(self):
        r = self._cmd(self.CMD_READY, 0.02, 1)
        if not r[0][1]:
            return None
        w = self._cmd(self.CMD_READ, 0.02, 7)
        u = [int.from_bytes(x, "big") for x in w]
        s = [int.from_bytes(x, "big", signed=True) for x in w]
        pm = lambda v: None if v == 0xFFFF else round(v / 10, 1)
        sv = lambda v, k: None if v == 0x7FFF else round(v / k, 2)
        return {"pm1": pm(u[0]), "pm2_5": pm(u[1]), "pm4": pm(u[2]), "pm10": pm(u[3]),
                "rh": sv(s[4], 100), "t": sv(s[5], 200), "co2": None if s[6] == 0x7FFF else s[6]}

    def _loop(self):
        while True:
            try:
                with self.lock:
                    self._open()
                    if not self.info:
                        self._identify()
                        self._cmd(self.CMD_START, 0.05)  # tự bắt đầu đo khi app khởi động
                        self.running = True
                    d = self._read() if self.running else None
                if d:
                    self.data, self.ts = d, time.time()
                    self.hist.append({"t": int(self.ts), "co2": d["co2"], "pm2_5": d["pm2_5"], "temp": d["t"], "rh": d["rh"]})
                self.err = None
            except Exception as e:
                self.err = str(e)
                if self.fd is not None:
                    try:
                        os.close(self.fd)
                    except OSError:
                        pass
                self.fd, self.info = None, {}
                time.sleep(2)
            time.sleep(1.0)

    def snapshot(self, with_hist=False):
        s = {"err": self.err, "info": self.info, "running": self.running, "data": self.data,
             "age": round(time.time() - self.ts, 1) if self.ts else None}
        if with_hist:
            s["hist"] = list(self.hist)
        return s


# ───────────────────────────── Thông tin hệ thống ─────────────────────────────
HUB_PORTS = {1: "Đầu đèn (camera)", 2: "USB mic", 3: "Servo (CH343)", 4: "USB DAC (bản basic)"}


def _usb_dev(d):
    vid, pid = read(d + "/idVendor"), read(d + "/idProduct")
    classes = set()
    for itf in glob.glob(d + "/*:*"):
        c = read(itf + "/bInterfaceClass")
        classes.add({"01": "Audio", "02": "CDC", "03": "HID", "08": "Storage", "09": "Hub", "0a": "CDC-Data",
                     "0e": "Video", "ff": "Vendor"}.get(c, c))
    sp = read(d + "/speed")
    return {"bus": os.path.basename(d), "id": f"{vid}:{pid}",
            "name": " ".join(x for x in (read(d + "/manufacturer"), read(d + "/product")) if x) or "(không tên)",
            "speed": {"1.5": "Low 1.5M", "12": "Full 12M", "480": "High 480M", "5000": "Super 5G"}.get(sp, sp),
            "cls": ", ".join(sorted(x for x in classes if x))}


def usb_info():
    rc, out = run(["lsusb"])
    found = {k: (k in out) for k in USB_EXPECT}
    devs = {}
    for d in glob.glob("/sys/bus/usb/devices/*"):
        n = os.path.basename(d)
        if ":" in n or n.startswith("usb") or not os.path.exists(d + "/idVendor"):
            continue
        devs[n] = _usb_dev(d)
    # hub HAT = thiết bị 1a86:8091
    hub = next((k for k, v in devs.items() if v["id"] == "1a86:8091"), None)
    ports = []
    for i, label in HUB_PORTS.items():
        dv = devs.pop(f"{hub}.{i}", None) if hub else None
        ports.append({"port": i, "label": label, "dev": dv})
    others = [v for k, v in sorted(devs.items()) if v["id"] not in ("1a86:8091",) and not v["cls"] == "Hub"]
    return {"lsusb": out, "hub": hub, "ports": ports, "others": others,
            "expect": [{"id": k, "name": v, "ok": found[k]} for k, v in USB_EXPECT.items()]}


def audio_cards():
    cards = []
    for line in read("/proc/asound/cards").splitlines():
        m = re.match(r"\s*(\d+) \[(\S+)\s*\]: (.*)", line)
        if m:
            n = m.group(1)
            cards.append({
                "num": n, "id": m.group(2), "name": m.group(3),
                "play": bool(glob.glob(f"/proc/asound/card{n}/pcm*p")),
                "cap": bool(glob.glob(f"/proc/asound/card{n}/pcm*c")),
                "auto": m.group(2) in AUDIO_PREFER or os.path.exists(f"/proc/asound/card{n}/usbid"),
            })
    return cards


def video_devs():
    out = []
    for d in sorted(glob.glob("/dev/video*")):
        n = os.path.basename(d)
        out.append({"dev": d, "name": read(f"/sys/class/video4linux/{n}/name")})
    return out


def serial_ports():
    ports = []
    for t in sorted(glob.glob("/sys/class/tty/*/device")):
        name = t.split("/")[4]
        real = os.path.realpath(t)
        tag = ""
        if "7080000" in real:
            tag = "UART7 (PL6/PL7)"
        elif "usb" in real:
            tag = "USB"
        else:
            continue
        ports.append({"dev": f"/dev/{name}", "tag": tag})
    return ports


def i2c_buses():
    out = []
    for d in sorted(glob.glob("/dev/i2c-*"), key=lambda x: int(x.split("-")[-1])):
        n = d.split("-")[-1]
        real = os.path.realpath(f"/sys/bus/i2c/devices/i2c-{n}")
        tag = "HAT I2C (twi0 · PB2/PB3)" if "2510000" in real else ""
        out.append({"bus": n, "tag": tag, "path": real})
    return out


def pwm_chips():
    out = []
    for p in sorted(glob.glob("/sys/class/pwm/pwmchip*")):
        real = os.path.realpath(p + "/device")
        out.append({"chip": os.path.basename(p), "npwm": read(p + "/npwm"), "dev": real,
                    "auto": "2527000" in real})
    return out


def sysinfo():
    temps = []
    for z in sorted(glob.glob("/sys/class/thermal/thermal_zone*")):
        t = read(z + "/temp")
        if t.lstrip("-").isdigit():
            temps.append({"zone": read(z + "/type"), "c": int(t) / 1000})
    ov = ""
    for line in read("/boot/orangepiEnv.txt").splitlines():
        if line.startswith("overlays="):
            ov = line[9:]
    return {"temps": temps, "overlays": ov or "(chưa có)",
            "model": read("/proc/device-tree/model").rstrip("\x00"),
            "spidev": glob.glob("/dev/spidev*")}


DEV_RE = re.compile(r"^/dev/[A-Za-z0-9_\-]+$")


def check_dev(d):
    if not d or not DEV_RE.match(d) or not os.path.exists(d):
        raise ValueError(f"Thiết bị không hợp lệ: {d}")
    return d


def check_card(c):
    if not re.match(r"^[A-Za-z0-9_\-]+$", c or ""):
        raise ValueError("card không hợp lệ")
    return c


REC_PATH = "/tmp/hat_test_rec.wav"
CAM_PATH = "/tmp/hat_test_cam.jpg"
cam_lock = threading.Lock()


# ── Âm lượng loa ──
# Card có control âm lượng phần cứng (vd. AB17X 'Headset') → dùng amixer.
# Card không có (ReSpeaker Lite) → phát qua plugin ALSA softvol "hatvol_<card>"
# (định nghĩa trong /root/.asoundrc, chỉ ảnh hưởng tiến trình root); control tên "HAT Volume".
SOFTVOL_CTL = "HAT Volume"   # tên control ALSA khi tạo
SOFTVOL_SIMPLE = "HAT"        # amixer bỏ hậu tố " Volume" → simple control tên "HAT"
VOLUME = {}  # card → %


def _hw_vol_ctl(card):
    rc, out = run(["amixer", "-c", card, "scontents"])
    if rc != 0:
        return None
    ctl = None
    for block in out.split("Simple mixer control ")[1:]:
        name = block.split("\n", 1)[0].rsplit(",", 1)[0].strip("'")
        if name in (SOFTVOL_CTL, SOFTVOL_SIMPLE):
            continue
        if "pvolume" in block.split("\n", 2)[1]:
            ctl = ctl or name
            if name.lower() in ("pcm", "speaker", "master", "headphone", "headset"):
                return name
    return ctl


def _ensure_softvol(card):
    path = "/root/.asoundrc"
    try:
        cur = open(path).read()
    except OSError:
        cur = ""
    tag = f"pcm.hatvol_{card} "
    if tag in cur:
        return
    cur += (f"\n{tag}{{\n  type softvol\n  slave.pcm \"plughw:CARD={card}\"\n"
            f"  control {{ name \"{SOFTVOL_CTL}\" card {card} }}\n  min_dB -45.0\n  max_dB 0.0\n  resolution 101\n}}\n")
    with open(path, "w") as f:
        f.write(cur)


def play_device(card):
    if _hw_vol_ctl(card):
        return f"plughw:CARD={card}"
    _ensure_softvol(card)
    return f"hatvol_{card}"


def volume_apply(card):
    pct = VOLUME.get(card)
    if pct is None:
        return None
    ctl = _hw_vol_ctl(card)
    if ctl:
        rc, out = run(["amixer", "-c", card, "sset", ctl, f"{pct}%"])
        return {"mode": "hw", "ctl": ctl, "ok": rc == 0}
    # softvol: control chỉ xuất hiện sau lần mở PCM đầu tiên
    rc, out = run(["amixer", "-c", card, "sset", SOFTVOL_SIMPLE, f"{pct}%"])
    return {"mode": "soft", "ctl": SOFTVOL_CTL, "ok": rc == 0, "note": None if rc == 0 else "sẽ áp dụng ở lần phát tới"}


def volume_set(card, pct):
    VOLUME[card] = max(0, min(100, int(pct)))
    r = volume_apply(card) or {}
    r["pct"] = VOLUME[card]
    return r


def volume_get(card):
    if card in VOLUME:
        return VOLUME[card]
    ctl = _hw_vol_ctl(card) or SOFTVOL_SIMPLE
    rc, out = run(["amixer", "-c", card, "sget", ctl])
    m = re.search(r"\[(\d+)%\]", out) if rc == 0 else None
    return int(m.group(1)) if m else 100


def audio_play(card, kind):
    dev = play_device(card)
    if kind == "sine":
        cmd = ["speaker-test", "-D", dev, "-c", "2", "-t", "sine", "-f", "440", "-l", "1"]
    else:
        cmd = ["speaker-test", "-D", dev, "-c", "2", "-t", "wav", "-l", "1"]
    pr = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    time.sleep(0.6)
    if pr.poll() is not None and pr.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)} lỗi:\n" + pr.stdout.read()[-600:])
    threading.Thread(target=lambda: (pr.communicate(timeout=25)), daemon=True).start()
    # softvol: control được tạo khi PCM mở → áp lại âm lượng sau khi bắt đầu phát
    threading.Timer(0.4, volume_apply, args=(card,)).start()
    return " ".join(cmd)


# ───────────────────── Audio engine: thư viện test, phát file, VU mic, loopback ─────────────────────
import array
import random

AUD_DIR = "/tmp/hat_audio"
TRACKS = {
    "melody": ("Giai điệu test", "Hợp âm C–G–Am–F, 16 s, stereo — nghe tổng thể, méo, rè", 16),
    "lr": ("Trái → Phải", "Tiếng 'bíp' kênh trái rồi kênh phải — kiểm tra đấu dây loa", 6),
    "sweep": ("Quét tần số 60 Hz → 16 kHz", "Tìm tiếng rè / cộng hưởng thân đèn theo tần số", 12),
    "bass": ("Quét bass 40 → 200 Hz", "Kiểm tra loa rung, vỏ kêu ở tần số thấp", 8),
    "pink": ("Nhiễu hồng", "Đáp tuyến tổng thể, so sánh 2 loa", 6),
    "tone1k": ("Tone 1 kHz −12 dBFS", "Mức chuẩn để đo điện áp / so sánh", 5),
}
SR = 44100


def _write_wav(path, frames_l, frames_r):
    a = array.array("h")
    for l, r in zip(frames_l, frames_r):
        a.append(max(-32767, min(32767, int(l * 32767))))
        a.append(max(-32767, min(32767, int(r * 32767))))
    with wave.open(path, "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(a.tobytes())


def _env(i, n, a=0.01, r=0.05):
    t, d = i / SR, n / SR
    return min(1.0, t / a, (d - t) / r) if d > 0 else 0


def _gen(name):
    os.makedirs(AUD_DIR, exist_ok=True)
    path = f"{AUD_DIR}/{name}_v2.wav"
    if os.path.exists(path):
        return path
    L, R = [], []
    two_pi = 2 * math.pi
    if name == "melody":
        chords = [(261.63, 329.63, 392.0), (196.0, 246.94, 293.66), (220.0, 261.63, 329.63), (174.61, 220.0, 261.63)]
        beat = int(SR * 0.25)
        for rep_ in range(1):
            for ci, ch in enumerate(chords):
                bass = ch[0] / 2
                for k in range(16):  # 16 nốt 1/16 mỗi hợp âm = 4 s/vòng
                    f = ch[k % 3] * (2 if k % 8 >= 4 else 1)
                    pan = 0.5 + 0.35 * math.sin(k / 3)
                    for i in range(beat):
                        e = _env(i, beat, 0.005, 0.12) * math.exp(-i / (SR * 0.35))
                        t = i / SR
                        v = 0.30 * e * (math.sin(two_pi * f * t) + 0.35 * math.sin(two_pi * 2 * f * t) + 0.12 * math.sin(two_pi * 3 * f * t))
                        b = 0.22 * math.sin(two_pi * bass * (t + k * beat / SR)) * (0.6 + 0.4 * math.exp(-i / (SR * 0.2)))
                        L.append(v * (1 - pan) * 1.4 + b)
                        R.append(v * pan * 1.4 + b)
    elif name == "lr":
        for ch, f in ((0, 660), (1, 880)):
            for blip in range(3):
                n = int(SR * 0.25)
                for i in range(n):
                    v = 0.5 * _env(i, n) * math.sin(two_pi * f * i / SR)
                    L.append(v if ch == 0 else 0)
                    R.append(v if ch == 1 else 0)
                for i in range(int(SR * 0.15)):
                    L.append(0); R.append(0)
            for i in range(int(SR * 1.2)):
                L.append(0); R.append(0)
    elif name in ("sweep", "bass"):
        f0, f1, d = (60, 16000, 12) if name == "sweep" else (40, 200, 8)
        n = SR * d
        k = math.log(f1 / f0)
        ph = 0.0
        for i in range(n):
            f = f0 * math.exp(k * i / n)
            ph += two_pi * f / SR
            v = 0.5 * _env(i, n, 0.05, 0.1) * math.sin(ph)
            L.append(v); R.append(v)
    elif name == "pink":
        rnd = random.Random(1)
        b = [0.0] * 7
        for i in range(SR * 6):
            w = rnd.uniform(-1, 1)
            b[0] = 0.99886 * b[0] + w * 0.0555179; b[1] = 0.99332 * b[1] + w * 0.0750759
            b[2] = 0.96900 * b[2] + w * 0.1538520; b[3] = 0.86650 * b[3] + w * 0.3104856
            b[4] = 0.55000 * b[4] + w * 0.5329522; b[5] = -0.7616 * b[5] - w * 0.0168980
            v = (sum(b[:6]) + b[6] + w * 0.5362) * 0.06
            b[6] = w * 0.115926
            v *= _env(i, SR * 6, 0.05, 0.1)
            L.append(v); R.append(v)
    elif name == "tone1k":
        n = SR * 5
        a = 10 ** (-12 / 20)
        for i in range(n):
            v = a * _env(i, n) * math.sin(two_pi * 1000 * i / SR)
            L.append(v); R.append(v)
    else:
        raise ValueError("track không tồn tại")
    tmp = path + ".tmp"
    _write_wav(tmp, L, R)
    os.replace(tmp, path)
    return path


def _db(v):
    return round(20 * math.log10(max(v, 1) / 32768), 1)


class AudioEngine:
    def __init__(self):
        self.player = None
        self.now = None          # {"name","dur","t0","card"}
        self.loop = None         # (arecord, aplay)
        self.loop_until = 0
        self.mon = None          # arecord Popen
        self.mon_card = None
        self.level = {"peak": -90, "rms": -90, "hold": -90, "clip": 0, "hist": []}
        self.lock = threading.Lock()
        threading.Thread(target=self._watch, daemon=True).start()
        threading.Thread(target=lambda: [_gen(k) for k in TRACKS], daemon=True).start()  # tạo sẵn file test

    # ── phát ──
    def _kill(self, pr):
        if not pr:
            return
        for x in (pr if isinstance(pr, tuple) else (pr,)):
            try:
                x.terminate()
                x.wait(timeout=1)
            except Exception:
                try:
                    x.kill()
                except Exception:
                    pass

    def stop(self):
        with self.lock:
            self._kill(self.player)
            self.player, self.now = None, None
            self._kill(self.loop)
            self.loop = None
        return {"ok": True}

    def play_path(self, card, path, name, dur=None):
        if dur is None:
            with wave.open(path) as w:
                dur = w.getnframes() / w.getframerate()
        if not glob.glob(f"/proc/asound/{card}/pcm*p"):
            raise RuntimeError(f"Card '{card}' không có đường phát (chỉ thu) — chọn card loa khác")
        self.stop()
        with self.lock:
            dev = play_device(card)
            pr = subprocess.Popen(["aplay", "-q", "-D", dev, path], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
            self.player = pr
            self.now = {"name": name, "dur": round(dur, 1), "t0": time.time(), "card": card}
        threading.Timer(0.4, volume_apply, args=(card,)).start()
        time.sleep(0.3)
        if pr.poll() not in (None, 0):
            err = pr.stderr.read().decode(errors="replace")[-400:]
            self.now = None
            raise RuntimeError("aplay lỗi: " + err)
        return {"playing": name, "dur": round(dur, 1)}

    def play_track(self, card, key):
        if key not in TRACKS:
            raise ValueError("track không tồn tại")
        return self.play_path(card, _gen(key), TRACKS[key][0])

    # ── loopback mic → loa ──
    def loop_start(self, mic, spk, secs):
        if not glob.glob(f"/proc/asound/{spk}/pcm*p"):
            raise RuntimeError(f"Card '{spk}' không có đường phát — chọn card loa")
        self.stop()
        self.mon_stop()
        secs = max(3, min(120, int(secs)))
        with self.lock:
            rec = subprocess.Popen(["arecord", "-q", "-D", f"plughw:CARD={mic}", "-f", "S16_LE", "-r", "48000", "-c", "1", "-t", "raw",
                                    "--buffer-time=40000"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
            ply = subprocess.Popen(["aplay", "-q", "-D", play_device(spk), "-f", "S16_LE", "-r", "48000", "-c", "1", "-t", "raw",
                                    "--buffer-time=60000"], stdin=rec.stdout, stderr=subprocess.DEVNULL)
            rec.stdout.close()
            self.loop = (rec, ply)
            self.loop_until = time.time() + secs
            self.now = {"name": f"Nghe trực tiếp mic {mic} → loa", "dur": secs, "t0": time.time(), "card": spk}
        threading.Timer(0.5, volume_apply, args=(spk,)).start()
        return {"ok": True, "secs": secs}

    # ── VU meter mic ──
    def mon_start(self, card):
        self.mon_stop()
        if self.loop:
            raise RuntimeError("Đang nghe trực tiếp — dừng trước")
        pr = subprocess.Popen(["arecord", "-q", "-D", f"plughw:CARD={card}", "-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "raw"],
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.mon, self.mon_card = pr, card
        self.level = {"peak": -90, "rms": -90, "hold": -90, "clip": 0, "hist": []}

        def rd():
            hold_t = 0
            while self.mon is pr:
                buf = pr.stdout.read(1600)  # 50 ms
                if not buf:
                    break
                smp = array.array("h", buf[: len(buf) // 2 * 2])
                pk = max((abs(x) for x in smp), default=0)
                rms = math.sqrt(sum(x * x for x in smp) / max(1, len(smp)))
                lv = self.level
                lv["peak"], lv["rms"] = _db(pk), _db(rms)
                if lv["peak"] >= lv["hold"] or time.time() > hold_t:
                    lv["hold"], hold_t = lv["peak"], time.time() + 1.5
                if pk >= 32000:
                    lv["clip"] += 1
                lv["hist"] = (lv["hist"] + [lv["rms"]])[-120:]
        threading.Thread(target=rd, daemon=True).start()
        return {"ok": True}

    def mon_stop(self):
        pr, self.mon = self.mon, None
        self._kill(pr)
        return {"ok": True}

    def _watch(self):
        while True:
            if self.player and self.player.poll() is not None:
                self.player, self.now = None, None
            if self.loop and (time.time() > self.loop_until or any(x.poll() is not None for x in self.loop)):
                self._kill(self.loop)
                self.loop, self.now = None, None
            time.sleep(0.2)

    def state(self):
        n = self.now
        return {"now": dict(n, pos=round(min(n["dur"], time.time() - n["t0"]), 1)) if n else None,
                "loop": bool(self.loop), "mon": self.mon_card if self.mon else None, "level": self.level,
                "tracks": [{"key": k, "name": v[0], "desc": v[1], "dur": v[2]} for k, v in TRACKS.items()],
                "has_rec": os.path.exists(REC_PATH), "has_up": os.path.exists(f"{AUD_DIR}/upload.wav")}


def audio_record(card, secs):
    secs = max(1, min(10, int(secs)))
    rc, out = run(["arecord", "-D", f"plughw:CARD={card}", "-f", "S16_LE", "-r", "48000",
                   "-c", "1", "-d", str(secs), REC_PATH], timeout=secs + 5)
    if rc != 0:
        raise RuntimeError(out)
    with wave.open(REC_PATH) as w:
        data = w.readframes(w.getnframes())
    s = struct.unpack(f"<{len(data) // 2}h", data)
    if not s:
        raise RuntimeError("không có mẫu nào")
    peak = max(abs(x) for x in s)
    rms = math.sqrt(sum(x * x for x in s) / len(s))
    db = lambda v: round(20 * math.log10(max(v, 1) / 32768), 1)
    return {"peak_dbfs": db(peak), "rms_dbfs": db(rms), "samples": len(s)}


def cam_snap(dev, w, h):
    with cam_lock:
        if os.path.exists(CAM_PATH):
            os.remove(CAM_PATH)
        rc, out = run(["v4l2-ctl", "-d", dev, f"--set-fmt-video=width={w},height={h},pixelformat=MJPG",
                       "--stream-mmap=3", "--stream-skip=2", "--stream-count=1",
                       f"--stream-to={CAM_PATH}"], timeout=10)
        if rc != 0 or not os.path.exists(CAM_PATH) or os.path.getsize(CAM_PATH) < 100:
            raise RuntimeError(out or "không chụp được")
        with open(CAM_PATH, "rb") as f:
            return f.read()


class Fan:
    """Quạt trên PD5 = pwm0 kênh 5 (overlay pwm5), 25 kHz.

    Đo thực tế trên board: duty_cycle sysfs 100% → quạt DỪNG, 0% → chạy tối đa
    (polarity mặc định của driver là 'inversed' + logic quạt) → speed% = 100 - duty%.
    """
    PERIOD = 40000
    CH = 5

    def __init__(self):
        self.speed = None
        self.last_on = 60
        self.err = None
        self.chip = None
        for p in sorted(glob.glob("/sys/class/pwm/pwmchip*")):
            if "2527000" in os.path.realpath(p + "/device"):
                self.chip = p
        if not self.chip:
            self.err = "Không thấy pwmchip của pwm0 (2527000) — bật overlay pwm5 + reboot"
        elif not self.managed():
            # PWM đảo: chân chưa cấu hình = quạt chạy tối đa → đặt rõ trạng thái TẮT khi khởi động
            try:
                self.set(0)
            except Exception as e:
                self.err = f"Không đặt được PWM quạt: {e}"

    MANUAL_FILE = "/run/lamp-fan.manual"   # có file = lamp-fan chạy BẰNG TAY theo {"speed": N}

    @staticmethod
    def managed():
        """True khi service lamp-fan đang chạy → web app điều khiển QUA lamp-fan, không ghi PWM trực tiếp."""
        return subprocess.run(["systemctl", "is-active", "--quiet", "lamp-fan"]).returncode == 0

    def mode(self):
        """'auto' (theo nhiệt độ) | 'manual' (bằng tay qua lamp-fan) | 'direct' (không có lamp-fan, web app ghi PWM)."""
        if not self.managed():
            return "direct"
        return "manual" if os.path.exists(self.MANUAL_FILE) else "auto"

    def set_mode(self, mode):
        if not self.managed():
            raise RuntimeError("Service lamp-fan không chạy → chỉ chỉnh tay được. Bật lại: sudo systemctl start lamp-fan")
        if mode == "auto":
            try:
                os.remove(self.MANUAL_FILE)
            except FileNotFoundError:
                pass
        else:  # sang tay: giữ nguyên tốc độ đang chạy để không bị giật
            self._write_manual(self.actual() if self.actual() is not None else self.last_on)
        return {"mode": self.mode()}

    def _write_manual(self, speed):
        tmp = self.MANUAL_FILE + ".tmp"
        with open(tmp, "w") as f:
            json.dump({"speed": int(speed)}, f)
        os.replace(tmp, self.MANUAL_FILE)

    def actual(self):
        """Tốc độ % đang đặt, đọc thẳng từ sysfs (đúng cả khi lamp-fan điều khiển)."""
        try:
            p = f"{self.chip}/pwm{self.CH}"
            if read(p + "/enable") != "1":
                return None
            return round(100 - int(read(p + "/duty_cycle")) * 100 / int(read(p + "/period")))
        except Exception:
            return self.speed

    def set(self, speed):
        if not self.chip:
            raise RuntimeError(self.err)
        speed = max(0, min(100, int(speed)))
        if self.managed():
            # có lamp-fan: chỉnh tốc độ = chuyển sang BẰNG TAY với tốc độ đó (lamp-fan áp dụng trong ≤ 0.2 s)
            self._write_manual(speed)
            self.speed = speed
            if speed > 0:
                self.last_on = speed
            return {"speed": speed, "mode": "manual"}
        p = f"{self.chip}/pwm{self.CH}"
        if not os.path.isdir(p):
            write(f"{self.chip}/export", self.CH)
            time.sleep(0.2)
        if read(p + "/period") != str(self.PERIOD):
            try:
                write(p + "/enable", 0)
            except OSError:
                pass
            write(p + "/period", self.PERIOD)
        write(p + "/duty_cycle", int(self.PERIOD * (100 - speed) / 100))
        write(p + "/enable", 1)
        self.speed = speed
        if speed > 0:
            self.last_on = speed
        return {"speed": speed}

    def on(self, on):
        return self.set(self.last_on if on else 0)


def cam_diag(dev):
    out = {"video": video_devs()}
    rc, log = run(["journalctl", "-k", "-b", "--no-pager", "-o", "short-precise"], timeout=10)
    lines = [l for l in log.splitlines() if re.search(r"usb 1-1\.1[:\s]|uvcvideo|UVC", l)]
    out["usb_log"] = "\n".join(lines[-20:]) or "(không có log cho hub port 1 — camera chưa cắm / chưa có nguồn)"
    out["errors"] = sum(1 for l in lines if re.search(r"error|not responding|not accepting|unable", l, re.I))
    if dev and DEV_RE.match(dev) and os.path.exists(dev):
        rc, f = run(["v4l2-ctl", "-d", dev, "--list-formats-ext"])
        out["formats"] = f
    return out


def cam_fps(dev, w, h, frames=60):
    with cam_lock:
        t0 = time.time()
        rc, out = run(["v4l2-ctl", "-d", dev, f"--set-fmt-video=width={w},height={h},pixelformat=MJPG",
                       "--stream-mmap=4", f"--stream-count={frames}", "--stream-to=/dev/null"], timeout=30)
        dt = time.time() - t0
    if rc != 0:
        raise RuntimeError(out or "stream lỗi")
    return {"frames": frames, "seconds": round(dt, 2), "fps": round(frames / dt, 1), "res": f"{w}x{h}"}


def i2c_scan(bus):
    rc, out = run(["i2cdetect", "-y", "-r", str(int(bus))])
    if rc != 0:
        raise RuntimeError(out)
    found = []
    for line in out.splitlines()[1:]:
        parts = line.split()
        if not parts:
            continue
        row = int(parts[0].rstrip(":"), 16)
        for i, tok in enumerate(parts[1:]):
            if tok not in ("--", "UU") and re.match(r"^[0-9a-f]{2}$", tok):
                found.append(hex(row + i))
            elif tok == "UU":
                found.append(hex(row + i) + "(UU)")
    return {"found": found, "raw": out}


def uart_loop(dev, baud):
    import serial
    msg = f"HAT-TEST-{int(time.time() * 1000) % 100000}".encode()
    with serial.Serial(dev, int(baud), timeout=0.5) as s:
        s.reset_input_buffer()
        s.write(msg)
        got = s.read(len(msg))
    return {"sent": msg.decode(), "got": got.decode(errors="replace"), "ok": got == msg}


# ───────────────────────────── HTTP ─────────────────────────────
GPIO = None
LED = None
FAN = None
SEN = None
AMP = None
AUD = None
SERVO = Servo()


class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def _send(self, code, body, ctype="application/json"):
        if isinstance(body, (dict, list)):
            body = json.dumps(body, ensure_ascii=False).encode()
        elif isinstance(body, str):
            body = body.encode()
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        u = urlparse(self.path)
        q = {k: v[0] for k, v in parse_qs(u.query).items()}
        try:
            if u.path == "/":
                return self._send(200, PAGE, "text/html; charset=utf-8")
            if u.path == "/api/state":
                s = GPIO.snapshot()
                s["led"] = {"err": LED.err, "mode": LED.mode, "count": LED.count, "bright": LED.bright, "index": LED.index}
                mode = FAN.mode() if FAN.chip else "direct"
                temp = None
                if mode != "direct":
                    # lamp-fan giữ chân tacho PD0 → lấy RPM từ file trạng thái của nó
                    try:
                        with open("/run/lamp-fan.json") as f:
                            lf = json.load(f)
                        if time.time() - lf["t"] < 10:
                            temp = lf.get("temp")
                            if lf.get("rpm") is not None:
                                s["rpm"] = lf["rpm"]
                            for i in s["inputs"]:
                                if i["name"] == "FAN_TACHO" and i["err"]:
                                    i["err"], i["desc"] = None, i["desc"] + " (đọc qua lamp-fan)"
                    except (OSError, ValueError, KeyError):
                        pass
                s["fan"] = {"speed": FAN.actual() if FAN.chip else None, "err": FAN.err, "mode": mode, "temp": temp}
                s["sen"] = SEN.snapshot()
                s["amp"] = {"auto": AMP.on, "playing": AMP.playing}
                return self._send(200, s)
            if u.path == "/api/info":
                return self._send(200, {"sys": sysinfo(), "usb": usb_info(), "audio": audio_cards(),
                                        "video": video_devs(), "serial": serial_ports(),
                                        "i2c": i2c_buses(), "pwm": pwm_chips()})
            if u.path == "/api/cam/diag":
                return self._send(200, cam_diag(q.get("dev")))
            if u.path == "/api/volume":
                c = check_card(q.get("card"))
                return self._send(200, {"card": c, "pct": volume_get(c), "hw": _hw_vol_ctl(c)})
            if u.path == "/api/gpio/diag":
                pin = q.get("pin", "PK24")
                if not re.match(r"^P[A-M]\d{1,2}$", pin):
                    raise ValueError("pin không hợp lệ")
                out = {}
                for f in glob.glob("/sys/kernel/debug/pinctrl/*/pinmux-pins") + glob.glob("/sys/kernel/debug/pinctrl/*/pins"):
                    try:
                        lines = [l for l in open(f).read().splitlines() if re.search(rf"{pin}", l)]
                    except OSError as e:
                        lines = [str(e)]
                    if lines:
                        out[f] = lines
                if not os.path.isdir("/sys/kernel/debug/pinctrl"):
                    run(["mount", "-t", "debugfs", "none", "/sys/kernel/debug"])
                out["pinctrl_dirs"] = os.listdir("/sys/kernel/debug/pinctrl") if os.path.isdir("/sys/kernel/debug/pinctrl") else ["(không có debugfs)"]
                for f in glob.glob("/sys/kernel/debug/pinctrl/*/pinmux-pins") + glob.glob("/sys/kernel/debug/pinctrl/*/pins") + glob.glob("/sys/kernel/debug/pinctrl/*/pinconf-pins") + glob.glob("/sys/kernel/debug/pinctrl/*/pinconf-groups"):
                    try:
                        lines = [l for l in open(f).read().splitlines() if re.search(rf"{pin}|pin 344 |PK2[0-5]", l)]
                    except OSError as e:
                        lines = [str(e)]
                    if lines:
                        out[f] = lines
                rc, gi = run(["gpioinfo", "gpiochip0"])
                out["gpioinfo"] = [l.strip() for l in gi.splitlines() if re.search(r"line\s+(344|98|99|9|4|12):", l)]
                rc, gi1 = run(["gpioinfo", "gpiochip1"])
                out["gpioinfo1"] = [l.strip() for l in gi1.splitlines() if re.search(r"line\s+(4|9|12):", l)]
                return self._send(200, out)
            if u.path == "/api/servo":
                return self._send(200, SERVO.snapshot())
            if u.path == "/api/audio/state":
                return self._send(200, AUD.state())
            if u.path == "/api/sen":
                return self._send(200, SEN.snapshot(with_hist=True))
            if u.path == "/api/cam.jpg":
                img = cam_snap(check_dev(q.get("dev")), int(q.get("w", 1280)), int(q.get("h", 720)))
                return self._send(200, img, "image/jpeg")
            if u.path == "/rec.wav":
                with open(REC_PATH, "rb") as f:
                    return self._send(200, f.read(), "audio/wav")
            return self._send(404, {"error": "not found"})
        except Exception as e:
            return self._send(500, {"error": str(e)})

    def do_POST(self):
        try:
            n = int(self.headers.get("Content-Length", 0))
            if self.path.startswith("/api/audio/upload"):
                if n > 30 * 1024 * 1024:
                    raise ValueError("File quá lớn (tối đa 30 MB)")
                data = self.rfile.read(n)
                if data[:4] != b"RIFF" or data[8:12] != b"WAVE":
                    raise ValueError("Chỉ hỗ trợ file WAV (PCM)")
                os.makedirs(AUD_DIR, exist_ok=True)
                with open(f"{AUD_DIR}/upload.wav", "wb") as f:
                    f.write(data)
                q = {k: v[0] for k, v in parse_qs(urlparse(self.path).query).items()}
                card = check_card(q.get("card", "Lite"))
                return self._send(200, AUD.play_path(card, f"{AUD_DIR}/upload.wav", q.get("name", "File tải lên")))
            b = json.loads(self.rfile.read(n) or b"{}")
            p = self.path
            if p == "/api/out":
                if b["name"] == "MUTE_AMP":
                    AMP.on = False  # điều khiển tay → tắt chế độ tự động
                GPIO.set_out(b["name"], int(b["val"]))
                return self._send(200, {"ok": True})
            if p == "/api/counts/reset":
                for k in GPIO.counts:
                    GPIO.counts[k] = 0
                GPIO.enc_pos = 0
                return self._send(200, {"ok": True})
            if p == "/api/led":
                LED.set(b.get("mode"), b.get("color"), b.get("count"), b.get("bright"), b.get("index"))
                return self._send(200, {"ok": True, "err": LED.err})
            if p == "/api/usb/rescan":
                # Bỏ authorize rồi authorize lại hub HAT → kernel enumerate lại hub + mọi cổng
                hub = usb_info()["hub"]
                if not hub:
                    raise RuntimeError("không thấy hub HAT")
                a = f"/sys/bus/usb/devices/{hub}/authorized"
                write(a, 0)
                time.sleep(1.0)
                write(a, 1)
                time.sleep(3.0)
                return self._send(200, usb_info())
            if p == "/api/volume":
                return self._send(200, volume_set(check_card(b["card"]), b["pct"]))
            if p == "/api/audio/track":
                return self._send(200, AUD.play_track(check_card(b["card"]), b["key"]))
            if p == "/api/audio/stop":
                return self._send(200, AUD.stop())
            if p == "/api/audio/replay":
                src = REC_PATH if b.get("src") == "rec" else f"{AUD_DIR}/upload.wav"
                if not os.path.exists(src):
                    raise RuntimeError("Chưa có bản ghi")
                return self._send(200, AUD.play_path(check_card(b["card"]), src, "Bản ghi mic" if b.get("src") == "rec" else "File tải lên"))
            if p == "/api/audio/loop":
                if b.get("on"):
                    return self._send(200, AUD.loop_start(check_card(b["mic"]), check_card(b["spk"]), b.get("secs", 20)))
                return self._send(200, AUD.stop())
            if p == "/api/audio/mon":
                return self._send(200, AUD.mon_start(check_card(b["card"])) if b.get("on") else AUD.mon_stop())
            if p == "/api/audio/play":
                return self._send(200, {"cmd": audio_play(check_card(b["card"]), b.get("kind", "wav"))})
            if p == "/api/audio/record":
                AUD.mon_stop()
                return self._send(200, audio_record(check_card(b["card"]), b.get("secs", 3)))
            if p == "/api/gpio/probe":
                # Dò chân: đọc PK24 (đang claim) + các chân header trống lân cận trong N giây, đếm số lần đổi mức
                cands = [(0, 345, "PK25 · pin 18"), (0, 119, "PD23 · pin 22")]
                secs = max(3, min(30, int(b.get("secs", 15))))
                lines, res = [], {}
                for chip, ln, name in cands:
                    try:
                        l = GPIO._chip(chip).get_line(ln)
                        l.request(consumer="hat-probe", type=gpiod.LINE_REQ_DIR_IN)
                        lines.append((name, l))
                    except Exception as e:
                        res[name] = {"err": str(e)}
                watch = [("PL5 (BT_3) · pin 16", lambda: GPIO.raw.get("BT_3"))] + [(n, l.get_value) for n, l in lines]
                last, chg, lows = {}, {}, {}
                t_end = time.time() + secs
                while time.time() < t_end:
                    for n, fn in watch:
                        try:
                            v = fn()
                        except Exception:
                            continue
                        if n in last and v != last[n]:
                            chg[n] = chg.get(n, 0) + 1
                        if v == 0:
                            lows[n] = lows.get(n, 0) + 1
                        last[n] = v
                    time.sleep(0.005)
                for n, l in lines:
                    l.release()
                for n, _ in watch:
                    res.setdefault(n, {}).update({"changes": chg.get(n, 0), "last": last.get(n), "low_samples": lows.get(n, 0)})
                return self._send(200, res)
            if p == "/api/servo":
                a = b.get("action")
                sid = b.get("id")
                if a == "scan":
                    r = SERVO.scan(check_dev(b["port"]), int(b.get("baud", 1000000)), int(b.get("lo", 1)), int(b.get("hi", 10)))
                elif a == "goto":
                    r = SERVO.goto(int(sid), b["pos"], b.get("speed", 800), b.get("acc", 30))
                elif a == "torque":
                    r = SERVO.torque(sid if sid == "all" else int(sid), bool(b["on"]))
                elif a == "zero":
                    r = SERVO.set_zero(int(sid))
                elif a == "set_id":
                    r = SERVO.set_id(int(sid), b["new"])
                elif a == "calib_start":
                    r = SERVO.calib_start()
                elif a == "calib_stop":
                    r = SERVO.calib_stop()
                elif a == "limits":
                    r = SERVO.set_limits(int(sid), b["min"], b["max"])
                else:
                    raise ValueError("action không hợp lệ")
                return self._send(200, r)
            if p == "/api/restart":
                # Nạp lại code mới từ đĩa (chỉ từ máy trong LAN). Các fd GPIO/SPI/socket là O_CLOEXEC → được nhả khi exec.
                import sys as _sys
                rc, out = run([_sys.executable, "-m", "py_compile", os.path.abspath(__file__)])
                if rc != 0:
                    return self._send(500, {"error": "code mới lỗi cú pháp, không restart: " + out})
                self._send(200, {"ok": True})
                threading.Timer(0.3, lambda: os.execv(_sys.executable, [_sys.executable] + _sys.argv)).start()
                return
            if p == "/api/cam/fps":
                return self._send(200, cam_fps(check_dev(b["dev"]), int(b.get("w", 1280)), int(b.get("h", 720))))
            if p == "/api/sen":
                act = b.get("action")
                if act == "status":
                    with SEN.lock:
                        SEN._open()
                        return self._send(200, SEN.status())
                {"start": SEN.start, "stop": SEN.stop, "reset": SEN.reset}[act]()
                return self._send(200, {"ok": True})
            if p == "/api/amp_auto":
                AMP.on = bool(b["on"])
                return self._send(200, {"ok": True})
            if p == "/api/fan":
                if "mode" in b:
                    return self._send(200, FAN.set_mode("auto" if b["mode"] == "auto" else "manual"))
                if "on" in b:
                    return self._send(200, FAN.on(bool(b["on"])))
                return self._send(200, FAN.set(b["speed"]))
            if p == "/api/i2c/scan":
                return self._send(200, i2c_scan(b["bus"]))
            if p == "/api/uart/loop":
                return self._send(200, uart_loop(check_dev(b["port"]), b.get("baud", 115200)))
            return self._send(404, {"error": "not found"})
        except Exception as e:
            return self._send(500, {"error": str(e)})


PAGE = r"""<!doctype html>
<html lang="vi"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>HAT v2 Bring-up</title>
<script>(function(){var t="auto";try{t=localStorage.getItem("hatTheme")||"auto"}catch(e){}var d=document.documentElement;if(t!="auto")d.setAttribute("data-theme",t);var dk=t=="dark"||(t=="auto"&&matchMedia("(prefers-color-scheme: dark)").matches);d.classList.toggle("dk",dk)})()</script>
<style>
:root{
 --bg:#f4f6fa;--panel:#ffffff;--panel2:#f8fafc;--fg:#0f172a;--fg2:#334155;--mut:#64748b;--bd:#e2e8f0;--bd2:#cbd5e1;
 --acc:#4f46e5;--acc-h:#4338ca;--acc-s:#eef2ff;--acc-t:#3730a3;
 --ok:#059669;--ok-s:#ecfdf5;--ok-b:#a7f3d0;--bad:#dc2626;--bad-s:#fef2f2;--bad-b:#fecaca;--warn:#d97706;--warn-s:#fffbeb;--warn-b:#fde68a;
 --side:#ffffff;--side-fg:#475569;--side-h:#f1f5f9;
 --shadow:0 1px 2px rgba(15,23,42,.04),0 1px 3px rgba(15,23,42,.06);--shadow-h:0 4px 14px rgba(15,23,42,.08);
 --r:16px;--r-s:10px;
 --font:"Inter","Segoe UI Variable","Segoe UI",system-ui,-apple-system,Roboto,"Helvetica Neue",Arial,sans-serif;
 --mono:ui-monospace,"Cascadia Mono",Consolas,"SF Mono",monospace;
}

*{box-sizing:border-box}html,body{margin:0;height:100%}
html{font-size:16px}
body{background:var(--bg);color:var(--fg);font:15.5px/1.55 var(--font);display:flex;-webkit-font-smoothing:antialiased}
::selection{background:var(--acc-s)}

/* ── sidebar ── */
aside{width:264px;flex:none;background:var(--side);border-right:1px solid var(--bd);display:flex;flex-direction:column;position:sticky;top:0;height:100vh}
.brand{display:flex;align-items:center;gap:12px;padding:22px 20px 18px}
.brand .logo{width:40px;height:40px;border-radius:12px;background:linear-gradient(135deg,var(--acc),#06b6d4);display:grid;place-items:center;color:#fff;flex:none}
.brand b{display:block;font-size:17px;color:var(--fg);letter-spacing:-.01em}.brand span{display:block;font-size:12.5px;color:var(--mut)}
nav{padding:6px 12px;flex:1;overflow:auto}
nav .sec{font-size:11.5px;font-weight:600;letter-spacing:.06em;text-transform:uppercase;color:var(--mut);padding:14px 10px 6px}
nav a{display:flex;align-items:center;gap:11px;padding:10px 12px;margin:2px 0;border-radius:10px;color:var(--side-fg);text-decoration:none;cursor:pointer;font-size:15px;font-weight:500;transition:background .12s,color .12s}
nav a svg{width:19px;height:19px;flex:none;opacity:.85}
nav a:hover{background:var(--side-h);color:var(--fg)}
nav a.on{background:var(--acc-s);color:var(--acc-t)}nav a.on svg{opacity:1}
nav a .nm{flex:1}
.bdg{font-size:11.5px;font-weight:600;padding:2px 8px;border-radius:999px;background:var(--panel2);color:var(--mut);border:1px solid var(--bd);font-variant-numeric:tabular-nums}
.bdg:empty{display:none}.bdg.ok{background:var(--ok-s);color:var(--ok);border-color:var(--ok-b)}.bdg.bad{background:var(--bad-s);color:var(--bad);border-color:var(--bad-b)}
.conn{padding:14px 16px;border-top:1px solid var(--bd)}
.conn .chip{width:100%;justify-content:flex-start;background:var(--panel2)}

/* ── top bar ── */
main{flex:1;min-width:0;display:flex;flex-direction:column}
.top{display:flex;flex-wrap:wrap;gap:10px;align-items:center;padding:18px 32px;background:color-mix(in srgb,var(--bg) 85%,transparent);backdrop-filter:blur(10px);border-bottom:1px solid var(--bd);position:sticky;top:0;z-index:3}
.top .ttl{margin-right:auto;min-width:0}
.top h1{font-size:23px;margin:0;letter-spacing:-.02em;line-height:1.2}
.top .sub{color:var(--mut);font-size:14px;margin-top:2px}
.chip{display:inline-flex;align-items:center;gap:8px;padding:6px 12px;border-radius:999px;background:var(--panel);border:1px solid var(--bd);font-size:13.5px;color:var(--fg2);white-space:nowrap;box-shadow:var(--shadow)}
.chip b{color:var(--fg);font-weight:600}
.led{width:9px;height:9px;border-radius:50%;background:var(--bd2);flex:none;display:inline-block}
.led.ok{background:var(--ok);box-shadow:0 0 0 3px color-mix(in srgb,var(--ok) 22%,transparent)}
.led.bad{background:var(--bad);box-shadow:0 0 0 3px color-mix(in srgb,var(--bad) 22%,transparent)}
.led.warn{background:var(--warn);box-shadow:0 0 0 3px color-mix(in srgb,var(--warn) 22%,transparent)}

/* ── layout ── */
.content{padding:28px 32px 90px;max-width:1680px;width:100%}
.page{display:none;animation:fade .18s ease}.page.on{display:block}
@keyframes fade{from{opacity:0;transform:translateY(4px)}to{opacity:1;transform:none}}
.ph{display:flex;align-items:flex-end;justify-content:space-between;gap:14px;flex-wrap:wrap;margin-bottom:18px}.ph h2{margin:0;font-size:21px}.ph p{margin:4px 0 0;color:var(--mut)}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(380px,1fr));gap:20px;align-items:start}
.cols2{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr);gap:20px;align-items:start}
.cols-main{display:grid;grid-template-columns:minmax(0,1.6fr) minmax(340px,1fr);gap:20px;align-items:start}
@media(max-width:1100px){.cols2,.cols-main{grid-template-columns:1fr}}
.stack{display:grid;gap:20px}
.cols3{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:20px;align-items:start}
@media(max-width:1100px){.cols3{grid-template-columns:1fr}}
.span2{grid-column:span 2}@media(max-width:900px){.span2{grid-column:auto}}

/* ── card ── */
.card{background:var(--panel);border:1px solid var(--bd);border-radius:var(--r);padding:22px;min-width:0;box-shadow:var(--shadow)}
.card h3{margin:0 0 4px;font-size:17.5px;font-weight:650;letter-spacing:-.01em;display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap}
.card .d{color:var(--mut);font-size:14.5px;margin:0 0 16px;line-height:1.6}
.kv{display:grid;grid-template-columns:auto 1fr;gap:8px 18px;font-size:14.5px}.kv span:nth-child(odd){color:var(--mut)}.kv span:nth-child(even){font-weight:500;word-break:break-word}

/* ── controls ── */
.ctl{display:flex;align-items:center;justify-content:space-between;gap:16px;padding:15px 0;border-top:1px solid var(--bd)}
.ctl:first-of-type{border-top:0;padding-top:4px}
.ctl .t{min-width:0}.ctl .t input[type=range]{display:block;width:100%;margin-left:0;margin-right:0}.ctl .t b{display:block;font-size:15.5px;font-weight:600}.ctl .t small{color:var(--mut);font-size:13.5px}
.sw{position:relative;width:52px;height:30px;flex:none}.sw input{opacity:0;width:0;height:0}
.sw span{position:absolute;inset:0;background:var(--bd2);border-radius:30px;cursor:pointer;transition:.18s}
.sw span:before{content:"";position:absolute;width:24px;height:24px;left:3px;top:3px;background:#fff;border-radius:50%;transition:.18s;box-shadow:0 1px 3px rgba(0,0,0,.25)}
.sw input:checked+span{background:var(--ok)}.sw input:checked+span:before{transform:translateX(22px)}
.sw input:focus-visible+span{outline:2px solid var(--acc);outline-offset:2px}.sw input:disabled+span{opacity:.45;cursor:not-allowed}
button{font:500 14.5px var(--font);border-radius:10px;padding:9px 15px;border:1px solid var(--bd2);background:var(--panel);color:var(--fg);cursor:pointer;transition:background .12s,border-color .12s,box-shadow .12s;display:inline-flex;align-items:center;gap:6px}
button:hover{border-color:var(--acc);box-shadow:var(--shadow)}button:active{transform:translateY(1px)}
button.p{background:var(--acc);border-color:var(--acc);color:#fff}button.p:hover{background:var(--acc-h);border-color:var(--acc-h)}
button.danger{background:var(--bad);border-color:var(--bad);color:#fff}button.danger:hover{filter:brightness(1.07)}
button:disabled{opacity:.55;cursor:wait}
.btns{display:flex;flex-wrap:wrap;gap:8px;align-items:center}
select,input[type=number],input[type=text]{font:15px var(--font);background:var(--panel2);color:var(--fg);border:1px solid var(--bd2);border-radius:10px;padding:8px 11px;max-width:100%;transition:border-color .12s,box-shadow .12s}
select:focus,input:focus{outline:none;border-color:var(--acc);box-shadow:0 0 0 3px var(--acc-s)}
input[type=range]{width:100%;accent-color:var(--acc);height:6px}
input[type=color]{width:44px;height:38px;border:1px solid var(--bd2);border-radius:10px;background:var(--panel2);padding:3px;cursor:pointer}
.row{display:flex;flex-wrap:wrap;gap:10px;align-items:center;margin:12px 0}.row label{color:var(--mut);font-size:14px;font-weight:500}
.big{font-size:34px;font-weight:700;letter-spacing:-.02em;font-variant-numeric:tabular-nums;line-height:1.15}.unit{color:var(--mut);font-size:14px;margin-left:5px}
.errt{color:var(--bad);font-size:14px}.okt{color:var(--ok)}.mut{color:var(--mut)}
.warnbox{background:var(--warn-s);border:1px solid var(--warn-b);border-radius:12px;padding:12px 16px;font-size:14.5px;margin:0 0 16px}

/* ── stats ── */
.sum{display:grid;grid-template-columns:repeat(auto-fit,minmax(170px,1fr));gap:16px;margin-bottom:20px}
.sum .card{padding:18px 20px}.sum .mut{font-size:13.5px;font-weight:500;text-transform:uppercase;letter-spacing:.04em}

/* ── overview ── */
.ov{display:grid;grid-template-columns:repeat(auto-fill,minmax(290px,1fr));gap:12px}
.ovi{display:flex;gap:14px;align-items:flex-start;padding:16px;border:1px solid var(--bd);border-radius:14px;background:var(--panel2);cursor:pointer;transition:.12s}
.ovi:hover{border-color:var(--acc);box-shadow:var(--shadow-h);transform:translateY(-1px)}
.ovi .led{margin-top:8px}.ovi b{display:block;font-size:15.5px;font-weight:650}.ovi .v{font-size:15px;color:var(--fg2)}.ovi small{display:block;color:var(--mut);font-size:13px;margin-top:3px}

/* ── tiles (nút / touch / cảm biến) ── */
.tiles{display:grid;grid-template-columns:repeat(auto-fill,minmax(160px,1fr));gap:12px}
.tile{border:1px solid var(--bd);border-radius:14px;padding:14px 16px;background:var(--panel2)}
.tile small{display:block;color:var(--mut);font-size:13px}.tile .n{display:flex;align-items:center;gap:8px;font-weight:600}
.tile.act{background:var(--ok-s);border-color:var(--ok-b)}.tile.err{border-color:var(--bad)}
.bigtiles{display:grid;grid-template-columns:repeat(auto-fill,minmax(200px,1fr));gap:14px}
.btile{border:1.5px solid var(--bd);border-radius:18px;padding:18px;background:var(--panel2);text-align:center;transition:.1s}
.btile .bn{font-weight:650;font-size:17px}
.btile .st{display:inline-block;margin:8px 0 4px;padding:4px 12px;border-radius:999px;font-size:13px;font-weight:650;letter-spacing:.02em;background:var(--bd);color:var(--mut)}
.btile .bc{font-size:44px;font-weight:750;font-variant-numeric:tabular-nums;color:var(--mut);line-height:1.1;margin:6px 0}
.btile .meta{display:grid;grid-template-columns:auto auto;justify-content:center;gap:3px 12px;font-size:13px;color:var(--mut);margin-top:6px}.btile .meta b{color:var(--fg);font-weight:600}
.btile small{display:block;color:var(--mut);font-size:12.5px}
.btile.act{background:var(--ok-s);border-color:var(--ok);box-shadow:0 0 0 4px color-mix(in srgb,var(--ok) 14%,transparent)}.btile.act .bc{color:var(--ok)}.btile.act .st{background:var(--ok);color:#fff}
.btile.err{border-color:var(--bad);background:var(--bad-s)}.btile.err .st{background:var(--bad);color:#fff}
.swv{display:flex;align-items:center;justify-content:center;gap:18px;margin:12px 0}
.swv>div:not(.knob){padding:12px 18px;border-radius:14px;border:1.5px solid var(--bd);min-width:120px;background:var(--panel)}
.swv>div.on{border-color:var(--ok);background:var(--ok-s)}.swv b{font-size:28px;display:block}.swv small{display:block;color:var(--mut);font-size:12.5px}
.knob{width:96px;height:38px;border-radius:20px;background:var(--bd);position:relative}.knob i{position:absolute;top:4px;left:34px;width:28px;height:30px;border-radius:14px;background:var(--mut);transition:.18s}
.knob.l i{left:4px;background:var(--ok)}.knob.r i{left:64px;background:var(--ok)}

/* ── logs / code ── */
.log{font:13.5px/1.65 var(--mono);background:var(--panel2);border:1px solid var(--bd);border-radius:12px;padding:12px 14px;height:240px;overflow:auto;white-space:pre-wrap;margin:0;color:var(--fg2)}
pre.raw{font:13px/1.55 var(--mono);background:var(--panel2);border:1px solid var(--bd);border-radius:12px;padding:12px 14px;overflow:auto;max-height:280px;margin:10px 0 0;white-space:pre;color:var(--fg2)}
table{width:100%;border-collapse:collapse}th,td{text-align:left;padding:11px 8px;border-bottom:1px solid var(--bd);font-size:14.5px;vertical-align:top}
th{color:var(--mut);font-weight:600;font-size:12.5px;text-transform:uppercase;letter-spacing:.04em}tr:last-child td{border-bottom:0}
.meter{height:12px;background:var(--panel2);border:1px solid var(--bd);border-radius:8px;overflow:hidden}.meter i{display:block;height:100%;background:linear-gradient(90deg,var(--ok),var(--warn),var(--bad));width:0;transition:width .3s}
img.cam{width:100%;border-radius:14px;background:#0b1020;aspect-ratio:16/9;object-fit:contain;display:block;border:1px solid var(--bd);max-height:62vh}
.camwrap{position:relative}.camwrap .ph0{position:absolute;inset:0;display:grid;place-items:center;color:#94a3b8;font-size:15px;pointer-events:none;text-align:center;padding:20px}
.ledprev{display:flex;flex-wrap:wrap;gap:7px;padding:16px;background:#0b1020;border-radius:14px;margin:4px 0 14px;min-height:62px;align-content:flex-start}
.ledprev i{width:20px;height:20px;border-radius:50%;background:#1e293b;box-shadow:inset 0 0 0 1px rgba(255,255,255,.06);position:relative}
.ledprev i.on{box-shadow:0 0 10px var(--c),inset 0 0 0 1px rgba(255,255,255,.25)}
.ledprev i b{position:absolute;top:22px;left:50%;transform:translateX(-50%);font-size:9.5px;color:#64748b;font-weight:500}
.step{display:flex;align-items:center;gap:8px}.step input{width:76px;text-align:center}.step button{width:42px;justify-content:center}
.hint{font-size:13.5px;color:var(--mut);margin-top:6px}
.np{border:1px solid var(--bd);border-radius:14px;padding:14px 16px;background:var(--panel2);margin:2px 0 8px}
.np.on{border-color:var(--acc);box-shadow:0 0 0 3px var(--acc-s)}
.npi{display:flex;align-items:center;gap:12px}.npi b{display:block;font-size:15.5px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.npd{width:12px;height:12px;border-radius:50%;background:var(--bd2);flex:none}.np.on .npd{background:var(--ok);animation:pulse 1.2s infinite}
@keyframes pulse{0%{box-shadow:0 0 0 0 color-mix(in srgb,var(--ok) 60%,transparent)}100%{box-shadow:0 0 0 10px transparent}}
.npbar{height:5px;background:var(--bd);border-radius:4px;overflow:hidden;margin-top:12px}.npbar i{display:block;height:100%;width:0;background:linear-gradient(90deg,var(--acc),#38bdf8);transition:width .4s linear}
.tracks{display:grid;gap:8px;margin-top:12px}
.trk{display:flex;align-items:center;gap:12px;padding:10px 12px;border:1px solid var(--bd);border-radius:12px;background:var(--panel2);transition:.12s}
.trk:hover{border-color:var(--acc)}.trk.on{border-color:var(--ok);background:var(--ok-s)}
.trk b{display:block;font-size:14.5px}.trk small{display:block;color:var(--mut);font-size:12.5px}.trk>div{flex:1;min-width:0}
.trk .pb{width:38px;height:38px;border-radius:50%;padding:0;justify-content:center;flex:none;background:var(--acc);border-color:var(--acc);color:#fff}
.filebtn{display:inline-flex;align-items:center;gap:6px;padding:9px 15px;border-radius:10px;border:1px dashed var(--acc);color:var(--acc);cursor:pointer;font-weight:500;font-size:14.5px;white-space:nowrap}
.filebtn input{display:none}.filebtn:hover{background:var(--acc-s)}
.vu{border:1px solid var(--bd);border-radius:14px;padding:16px;background:var(--panel2);margin-bottom:6px}
.vut{display:flex;justify-content:space-between;align-items:baseline;margin-bottom:10px}.vut span{color:var(--mut);font-weight:500}.vut b{font-size:22px;font-variant-numeric:tabular-nums}
.vubar{position:relative;height:18px;border-radius:9px;background:linear-gradient(90deg,#10b981 0%,#34d399 55%,#fbbf24 80%,#f43f5e 100%);overflow:hidden}
.vubar i{position:absolute;right:0;top:0;bottom:0;width:100%;background:var(--bd);transition:width .08s}
.vubar span{position:absolute;top:0;bottom:0;width:3px;background:var(--fg);display:none;transition:left .1s}
.vusc{display:flex;justify-content:space-between;color:var(--mut);font-size:11.5px;margin:4px 0 8px}
#vuHist{width:100%;height:60px;display:block;border-radius:8px;background:color-mix(in srgb,var(--bd) 40%,transparent)}

/* ── checklist ── */
.chk{border-top:1px dashed var(--bd2);margin-top:18px;padding-top:12px}
.ci{display:flex;align-items:center;gap:10px;padding:7px 0;flex-wrap:wrap}.ci .l{flex:1;min-width:180px;font-size:14.5px}
.seg{display:inline-flex;border:1px solid var(--bd2);border-radius:10px;overflow:hidden;background:var(--panel)}
.seg button{border:0;border-radius:0;padding:6px 13px;font-size:13.5px;background:transparent;box-shadow:none}.seg button+button{border-left:1px solid var(--bd2)}
.seg .md.on{background:var(--acc);color:#fff}.seg button:disabled{opacity:.45;cursor:not-allowed}
.seg .pass.on{background:var(--ok);color:#fff}.seg .fail.on{background:var(--bad);color:#fff}.seg .na.on{background:var(--mut);color:#fff}
.ci input{flex:1;min-width:150px;font-size:13.5px;padding:6px 10px}

/* ── servo ── */
.svgrid{display:grid;grid-template-columns:repeat(auto-fill,minmax(350px,1fr));gap:18px;margin-top:20px}
.sv{background:var(--panel);border:1px solid var(--bd);border-radius:var(--r);padding:18px 20px;box-shadow:var(--shadow)}
.sv.stale{opacity:.5}.sv .hd{display:flex;align-items:center;gap:10px;margin-bottom:6px}.sv .hd b{font-size:19px}
.sv .ang{font-size:40px;font-weight:750;letter-spacing:-.02em;font-variant-numeric:tabular-nums}.sv .raw{color:var(--mut);font-size:13px}
.track{position:relative;height:32px;margin:12px 0 4px}.track input{position:absolute;inset:0;width:100%;margin:0}
.track .lim{position:absolute;top:4px;bottom:4px;background:var(--acc-s);border-radius:8px;pointer-events:none}
.track .cur{position:absolute;top:-3px;width:3px;height:38px;background:var(--warn);border-radius:2px;pointer-events:none;transform:translateX(-1px)}
.track .cal{position:absolute;top:11px;height:10px;background:var(--warn);opacity:.4;border-radius:5px;pointer-events:none}
.scale{display:flex;justify-content:space-between;color:var(--mut);font-size:11.5px}
.mets{display:grid;grid-template-columns:repeat(4,1fr);gap:8px;margin:14px 0 10px}.mets div{background:var(--panel2);border:1px solid var(--bd);border-radius:10px;padding:8px 6px;text-align:center}
.mets b{display:block;font-size:15.5px;font-variant-numeric:tabular-nums}.mets small{color:var(--mut);font-size:12px}
.bar{height:5px;background:var(--bd);border-radius:4px;overflow:hidden;margin-top:4px}.bar i{display:block;height:100%;background:var(--acc)}
.sv .acts{display:flex;flex-wrap:wrap;gap:6px}.sv .acts button{font-size:13.5px;padding:7px 10px}
.calbar{background:var(--warn-s);border:1px solid var(--warn-b);border-radius:12px;padding:12px 16px;margin-top:14px;display:none;font-size:14.5px}

/* ── misc ── */
#toast{position:fixed;right:22px;bottom:22px;background:#0f172a;color:#fff;padding:12px 18px;border-radius:12px;display:none;max-width:440px;box-shadow:0 12px 30px rgba(0,0,0,.25);z-index:9;font-size:15px}
dialog{border:1px solid var(--bd);border-radius:16px;background:var(--panel);color:var(--fg);max-width:460px;padding:22px}dialog::backdrop{background:rgba(15,23,42,.55)}
audio{border-radius:10px}
@media(max-width:900px){body{flex-direction:column}aside{width:100%;height:auto;position:static;border-right:0;border-bottom:1px solid var(--bd)}
 nav{display:flex;overflow-x:auto;padding:4px 8px 10px}nav .sec{display:none}nav a{white-space:nowrap}.conn,.brand span{display:none}
 .content,.top{padding-left:16px;padding-right:16px}.grid{grid-template-columns:1fr}.mets{grid-template-columns:repeat(2,1fr)}}

/* ═════════ DARK THEME (bản tinh chỉnh) ═════════ */
:root[data-theme=dark]{color-scheme:dark}
:root[data-theme=light]{color-scheme:light}
@media (prefers-color-scheme:dark){:root:not([data-theme=light]){color-scheme:dark}}
@media (prefers-color-scheme:dark){:root:not([data-theme=light]){
 --bg:#090d16;--panel:#111725;--panel2:#0c111d;--fg:#e8ecf4;--fg2:#c3cad8;--mut:#8a94a8;--bd:#1c2436;--bd2:#2a3550;
 --acc:#8b7cff;--acc-h:#a598ff;--acc-s:rgba(139,124,255,.14);--acc-t:#cfc8ff;
 --ok:#34d399;--ok-s:rgba(52,211,153,.10);--ok-b:rgba(52,211,153,.35);--bad:#fb7185;--bad-s:rgba(251,113,133,.10);--bad-b:rgba(251,113,133,.35);--warn:#fbbf24;--warn-s:rgba(251,191,36,.09);--warn-b:rgba(251,191,36,.32);
 --side:#070a12;--side-fg:#9aa4b8;--side-h:#121a2b;--shadow:0 1px 0 rgba(255,255,255,.03) inset,0 8px 24px rgba(0,0,0,.35);--shadow-h:0 0 0 1px rgba(139,124,255,.35),0 10px 30px rgba(0,0,0,.45)}}
:root[data-theme=dark]{
 --bg:#090d16;--panel:#111725;--panel2:#0c111d;--fg:#e8ecf4;--fg2:#c3cad8;--mut:#8a94a8;--bd:#1c2436;--bd2:#2a3550;
 --acc:#8b7cff;--acc-h:#a598ff;--acc-s:rgba(139,124,255,.14);--acc-t:#cfc8ff;
 --ok:#34d399;--ok-s:rgba(52,211,153,.10);--ok-b:rgba(52,211,153,.35);--bad:#fb7185;--bad-s:rgba(251,113,133,.10);--bad-b:rgba(251,113,133,.35);--warn:#fbbf24;--warn-s:rgba(251,191,36,.09);--warn-b:rgba(251,191,36,.32);
 --side:#070a12;--side-fg:#9aa4b8;--side-h:#121a2b;--shadow:0 1px 0 rgba(255,255,255,.03) inset,0 8px 24px rgba(0,0,0,.35);--shadow-h:0 0 0 1px rgba(139,124,255,.35),0 10px 30px rgba(0,0,0,.45)}
:root[data-theme=light]{
 --bg:#f4f6fa;--panel:#ffffff;--panel2:#f8fafc;--fg:#0f172a;--fg2:#334155;--mut:#64748b;--bd:#e2e8f0;--bd2:#cbd5e1;
 --acc:#4f46e5;--acc-h:#4338ca;--acc-s:#eef2ff;--acc-t:#3730a3;
 --ok:#059669;--ok-s:#ecfdf5;--ok-b:#a7f3d0;--bad:#dc2626;--bad-s:#fef2f2;--bad-b:#fecaca;--warn:#d97706;--warn-s:#fffbeb;--warn-b:#fde68a;
 --side:#ffffff;--side-fg:#475569;--side-h:#f1f5f9;--shadow:0 1px 2px rgba(15,23,42,.04),0 1px 3px rgba(15,23,42,.06);--shadow-h:0 4px 14px rgba(15,23,42,.08)}

/* Các chi tiết chỉ áp cho dark (cả auto-dark lẫn ép dark) — dùng class .dk trên <html> do JS đặt */
html.dk body{background:radial-gradient(1200px 600px at 85% -10%,rgba(139,124,255,.10),transparent 60%),radial-gradient(900px 500px at -10% 110%,rgba(56,189,248,.06),transparent 60%),var(--bg);background-attachment:fixed}
html.dk aside{background:linear-gradient(180deg,#0a0e18,#070a12);border-right-color:#141b2b}
html.dk .brand .logo{background:linear-gradient(135deg,#8b7cff,#38bdf8);box-shadow:0 0 18px rgba(139,124,255,.45)}
html.dk nav a.on{background:linear-gradient(90deg,rgba(139,124,255,.22),rgba(139,124,255,.06));color:#e9e6ff;box-shadow:inset 3px 0 0 #8b7cff}
html.dk nav a.on svg{color:#b3a9ff}
html.dk .top{background:rgba(9,13,22,.72);border-bottom-color:#141b2b}
html.dk .chip{background:rgba(255,255,255,.03);border-color:#202a3f;box-shadow:none}
html.dk .card,html.dk .sv{background:linear-gradient(180deg,#131a2a,#0f1522);border-color:#1c2539}
html.dk .card h3{color:#f1f4fa}
html.dk .ovi,html.dk .btile,html.dk .tile,html.dk .mets div{background:rgba(255,255,255,.025);border-color:#1f2940}
html.dk .ovi:hover{background:rgba(139,124,255,.06)}
html.dk .btile.act{background:rgba(52,211,153,.10);border-color:#34d399;box-shadow:0 0 0 1px rgba(52,211,153,.4),0 0 24px rgba(52,211,153,.18)}
html.dk .btile .st{background:#1f2940;color:#9aa4b8}
html.dk .swv>div:not(.knob){background:#0c111d;border-color:#243049}
html.dk .knob{background:#1f2940}
html.dk button{background:#151d2e;border-color:#27324a;color:#e3e8f2}
html.dk button:hover{border-color:#8b7cff;background:#1a2338;box-shadow:0 0 0 3px rgba(139,124,255,.12)}
html.dk button.p{background:linear-gradient(180deg,#9184ff,#7a6bf5);border-color:#8b7cff;color:#fff;box-shadow:0 4px 14px rgba(139,124,255,.28)}
html.dk button.p:hover{background:linear-gradient(180deg,#a196ff,#8577ff)}
html.dk button.danger{background:linear-gradient(180deg,#fb7185,#e11d48);border-color:#fb7185;box-shadow:0 4px 14px rgba(251,113,133,.25)}
html.dk select,html.dk input[type=number],html.dk input[type=text],html.dk input[type=color]{background:#0b101b;border-color:#26314a;color:#e8ecf4}
html.dk .sw span{background:#2a3550}
html.dk .sw input:checked+span{background:linear-gradient(90deg,#10b981,#34d399);box-shadow:0 0 12px rgba(52,211,153,.35)}
html.dk .seg{background:#0c111d;border-color:#26314a}html.dk .seg button{background:transparent;border-color:#26314a;box-shadow:none}
html.dk .log,html.dk pre.raw{background:#070a12;border-color:#1a2235;color:#b9c3d6}
html.dk .meter{background:#0b101b;border-color:#1f2940}
html.dk .bdg{background:#121a2b;border-color:#222c43;color:#8a94a8}
html.dk .led{background:#2a3550}
html.dk .warnbox,html.dk .calbar{color:#f6e7c1}
html.dk #toast{background:#1a2236;border:1px solid #2c3854;color:#eef1f8}
html.dk dialog::backdrop{background:rgba(3,6,12,.7)}
html.dk .big{color:#f3f5fa}html.dk .okt.big{color:var(--ok)}
html.dk ::-webkit-scrollbar{width:10px;height:10px}html.dk ::-webkit-scrollbar-thumb{background:#1f2940;border-radius:8px;border:2px solid #090d16}html.dk ::-webkit-scrollbar-track{background:transparent}
html.dk .track .lim{background:rgba(139,124,255,.16)}
/* nút chuyển giao diện */
.themebtn{padding:6px 12px;border-radius:999px;font-size:13.5px}
</style></head><body>
<aside>
 <div class="brand"><div class="logo"><svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18h6M10 22h4M12 2a7 7 0 0 0-4 12.7c.6.5 1 1.3 1 2.1V18h6v-1.2c0-.8.4-1.6 1-2.1A7 7 0 0 0 12 2z"/></svg></div><div><b>Lamp HAT v2</b><span>Bring-up &amp; hardware test</span></div></div>
 <nav id="nav"></nav>
 <div class="conn"><span class="chip" style="background:transparent;border-color:#1e293b;color:#94a3b8"><i class="led" id="connled"></i><span id="conntxt">Đang kết nối…</span></span></div>
</aside>
<main>
 <div class="top"><div class="ttl"><h1 id="ptitle">Tổng quan</h1><div class="sub" id="psub"></div></div>
  <span class="chip"><i class="led" id="c12"></i>12V_OUT <b id="t12">–</b></span>
  <span class="chip"><i class="led" id="camp"></i>Ampli <b id="tamp">–</b></span>
  <span class="chip"><i class="led" id="cusb"></i>USB <b id="tusb">–</b></span>
  <span class="chip">SoC <b id="ttemp">–</b></span>
  <button class="themebtn" id="themeB" onclick="themeCycle()" title="Đổi giao diện">◐ Tự động</button>
 </div>
 <div class="content">

 <section class="page" id="p-overview">
  <div class="sum">
   <div class="card"><div class="mut">Đạt</div><div class="big okt" id="sPass">0</div></div>
   <div class="card"><div class="mut">Lỗi</div><div class="big" style="color:var(--bad)" id="sFail">0</div></div>
   <div class="card"><div class="mut">Chưa test</div><div class="big" id="sTodo">0</div></div>
   <div class="card"><div class="mut">Quạt</div><div><span class="big" id="oRpm">0</span><span class="unit">RPM</span></div></div>
  </div>
  <div class="stack">
   <div class="card"><h3>Tình trạng phần cứng</h3><p class="d">Cập nhật liên tục. Bấm vào một ô để mở trang test tương ứng.</p><div class="ov" id="ovStatus"></div></div>
   <div class="cols3">
   <div class="card"><h3>Hệ thống</h3><div class="kv" id="sysKv"></div></div>
   <div class="card"><h3>Thiết bị USB</h3><div id="usbList"></div></div>
   <div class="card"><h3>Lỗi khởi tạo</h3><div id="initErr" class="mut">Không có</div></div>
   </div>
  </div>
 </section>

 <section class="page" id="p-power">
  <div class="grid">
   <div class="card"><h3>Nguồn & ampli</h3><p class="d">12V_OUT luôn bật (ENA_PWR đã nối cứng 3V3).</p>
    <div class="ctl"><div class="t"><b>Nguồn 12V_OUT</b><small>Đọc chân ENA_PWR (PD1) — chỉ hiển thị</small></div><span class="chip"><i class="led" id="pwrLed"></i><b id="pwrTxt">–</b></span></div>
    <div class="ctl"><div class="t"><b>Ampli tự động</b><small id="ampAutoS">Có âm thanh → bật, im lặng 2 s → mute (chống ù/xì khi rảnh)</small></div><label class="sw"><input type="checkbox" id="swAmpAuto"><span></span></label></div>
    <div class="ctl"><div class="t"><b>Ampli TPA3138 (tay)</b><small>MUTE_AMP · PB5 — bật = bỏ mute. Gạt tay sẽ tắt chế độ tự động</small></div><label class="sw"><input type="checkbox" id="swAmp"><span></span></label></div>
    <div class="chk" data-items="pwr_12v,amp"></div></div>
   <div class="card"><h3>Quạt <span class="mut" style="font-weight:400" id="fanState">–</span></h3><p class="d">PWM 25 kHz trên PD5. Đã đảo chiều: 100% = chạy tối đa.</p>
    <div class="ctl"><div class="t"><b>Chế độ</b><small id="fanModeD">Tự động: &lt; 40 °C tắt · 40 °C → 40% · ≥ 50 °C → 100%</small></div><div class="seg"><button class="md" id="fmAuto" onclick="fanMode('auto')">Tự động</button><button class="md" id="fmMan" onclick="fanMode('manual')">Bằng tay</button></div></div>
    <div class="ctl"><div class="t"><b>Bật quạt</b><small>Tắt = tốc độ 0%</small></div><label class="sw"><input type="checkbox" id="swFan"><span></span></label></div>
    <div class="row"><label style="width:60px">Tốc độ</label><input type="range" id="fanSpd" min="0" max="100" step="5" value="60" style="flex:1"><b id="fanSpdV" style="width:44px;text-align:right">60%</b></div>
    <div class="row" style="justify-content:space-between"><span><span class="big" id="fRpm">0</span><span class="unit">RPM (tacho PD0)</span></span><div class="btns" id="fanBtns"><button onclick="fanSet(0)">0%</button><button onclick="fanSet(50)">50%</button><button onclick="fanSet(100)">100%</button></div></div>
    <div class="errt" id="fanErr"></div><div class="chk" data-items="fan_ctl,fan_tacho"></div></div>
  </div>
 </section>

 <section class="page" id="p-inputs">
  <div class="cols-main">
   <div class="card"><h3>Công tắc & nút bấm <button onclick="api('/api/counts/reset',{})">Reset bộ đếm</button></h3><p class="d">Gạt công tắc qua lại (PL9 ↔ PL4) và nhấn từng nút — ô chuyển xanh, bộ đếm tăng.</p><div class="bigtiles" id="tilesBtn"></div>
    <div class="chk" data-items="btn_main,btn_mute,btn_2,btn_3"></div></div>
   <div class="card"><h3>Touch</h3><p class="d">Chạm từng pad ở đầu đèn.</p><div class="bigtiles" id="tilesTouch"></div>
    <div class="chk" data-items="touch1,touch2"></div></div>
   <div class="card" style="grid-column:1/-1"><h3>Nhật ký sự kiện</h3><p class="d">Mọi lần gạt công tắc, nhấn nút, chạm touch — mới nhất ở trên.</p><pre class="log" id="log"></pre></div>
  </div>
 </section>

 <section class="page" id="p-led">
  <div class="cols2">
   <div class="card"><h3>Điều khiển LED <span class="mut" style="font-weight:500;font-size:14px" id="ledMode">–</span></h3><p class="d">Dải WS2812 ở đầu đèn, dữ liệu qua SPI3 (PE2) + buffer 74AHCT1G125. Giữ độ sáng thấp khi test.</p>
    <div class="ledprev" id="ledPrev"></div>
    <div class="ctl"><div class="t"><b>Bật LED</b><small>Tắt = gửi toàn bộ màu đen</small></div><label class="sw"><input type="checkbox" id="swLed"><span></span></label></div>
    <div class="ctl"><div class="t"><b>Số LED &amp; màu</b><small>Số LED trên dải, màu cho chế độ Màu đơn / Chạy từng LED</small></div><div class="btns"><input type="number" id="ledN" value="32" min="1" max="300" style="width:86px"><input type="color" id="ledC" value="#ff6a00"></div></div>
    <div class="ctl"><div class="t" style="flex:1"><b>Độ sáng <span id="ledBV" class="mut" style="font-weight:500">20%</span></b><input type="range" id="ledB" min="1" max="100" value="20" style="margin-top:10px"></div></div>
    <div class="ctl" style="display:block"><div class="t"><b>Hiệu ứng</b></div><div class="btns" style="margin-top:10px"><button onclick="led('solid')">Màu đơn</button><button onclick="led('rgbw')">R → G → B → W</button><button onclick="led('rainbow')">Cầu vồng</button><button onclick="led('chase')">Chạy từng LED</button><button onclick="led('gradient')">Thang xám</button></div></div>
    <div class="errt" id="ledErr"></div></div>
   <div class="card"><h3>Kiểm tra dải LED</h3><p class="d">Xác nhận đủ số LED, đúng thứ tự và đúng màu.</p>
    <div class="ctl"><div class="t"><b>Kiểm tra số lượng</b><small>LED đầu xanh lá · LED cuối trắng · còn lại xanh dương mờ</small></div><button class="p" onclick="led('count')">Chạy</button></div>
    <div class="ctl"><div class="t"><b>Từng LED một</b><small>Chỉ 1 LED sáng — tìm LED số 0 và chiều đánh số</small></div><div class="step"><button onclick="ledIdx(-1)">◀</button><input type="number" id="ledI" value="0" min="0" onchange="ledIdx(0)"><button onclick="ledIdx(1)">▶</button></div></div>
    <div class="ctl"><div class="t"><b>Kiểm tra màu</b><small>Lần lượt đỏ → xanh lá → xanh dương → trắng, mỗi màu ~1 s</small></div><button onclick="led('rgbw')">Chạy</button></div>
    <div class="chk" data-items="led_color,led_count,led_order"></div></div>
  </div>
 </section>

 <section class="page" id="p-audio">
  <div class="cols2">
   <div class="card"><h3>Loa <span class="btns"><select id="playCard"></select></span></h3><p class="d">ReSpeaker Lite / USB DAC → jack AUDIO1 → TPA3138 → 2 loa. Ampli tự bật khi có âm thanh.</p>
    <div class="np" id="np"><div class="npi"><span class="npd"></span><div style="flex:1;min-width:0"><b id="npName">Không phát</b><div class="mut" id="npTime" style="font-size:13px">—</div></div><button class="danger" id="npStop" onclick="aStop()" disabled>■ Dừng</button></div><div class="npbar"><i id="npBar"></i></div></div>
    <div class="ctl"><div class="t" style="flex:1"><b>Âm lượng <span id="volV" class="mut" style="font-weight:500">70%</span></b><input type="range" id="vol" min="0" max="100" step="1" value="70" style="margin-top:10px"><small id="volMode"></small></div></div>
    <div class="ctl" style="display:block"><div class="t"><b>Thư viện âm thanh test</b><small>Phát trên loa của lamp — tạo sẵn trên board, không cần mạng</small></div>
     <div class="tracks" id="tracks"></div></div>
    <div class="ctl"><div class="t"><b>Phát file của bạn</b><small>Chọn file nhạc .WAV trên máy tính → phát ra loa lamp</small></div><label class="filebtn"><input type="file" id="upF" accept=".wav,audio/wav" onchange="aUpload(this)">⤒ Chọn file WAV</label></div>
    <div class="ctl"><div class="t"><b>Test nhanh speaker-test</b><small>Giọng đọc "Front Left / Right" hoặc sine 440 Hz của ALSA</small></div><div class="btns"><button onclick="play('wav')">Trái / phải</button><button onclick="play('sine')">Sine 440</button></div></div>
    <div class="chk" data-items="spk_l,spk_r,spk_music"></div></div>

   <div class="card"><h3>Microphone <span class="btns"><select id="recCard"></select></span></h3><p class="d">Đo mức tín hiệu thời gian thực, ghi âm, phát lại ra loa lamp.</p>
    <div class="vu"><div class="vut"><span>Mức mic</span><b id="vuNum">— dBFS</b></div>
     <div class="vubar"><i id="vuRms"></i><span id="vuHold"></span></div>
     <div class="vusc"><span>-60</span><span>-48</span><span>-36</span><span>-24</span><span>-12</span><span>0 dB</span></div>
     <canvas id="vuHist" height="60"></canvas>
     <div class="row" style="justify-content:space-between;margin-bottom:0"><span class="mut" id="vuInfo">Đang tắt</span><button id="vuB" onclick="aMon()">▶ Bật đo mức</button></div></div>
    <div class="ctl"><div class="t"><b>Ghi âm</b><small>Ghi rồi nghe lại trên trình duyệt hoặc trên loa lamp</small></div><div class="btns"><select id="recS"><option value="3">3 s</option><option value="5" selected>5 s</option><option value="10">10 s</option></select><button class="p" id="recBtn" onclick="rec()">● Ghi</button></div></div>
    <div id="recBox" style="display:none"><div class="row" style="gap:12px"><div style="flex:1"><div class="meter"><i id="recM"></i></div></div><span id="recV" class="mut">– dBFS</span></div>
     <audio id="recA" controls style="width:100%;margin-top:4px"></audio>
     <div class="btns" style="margin-top:10px"><button class="p" onclick="aReplay('rec')">🔊 Phát lại ra loa lamp</button></div></div>
    <div class="ctl"><div class="t"><b>Nghe trực tiếp mic → loa lamp</b><small>Nói vào mic, nghe ngay trên loa (tự dừng sau thời gian chọn). Giảm âm lượng để tránh hú.</small></div><div class="btns"><select id="loopS"><option value="10">10 s</option><option value="20" selected>20 s</option><option value="60">60 s</option></select><button id="loopB" onclick="aLoop()">▶ Bắt đầu</button></div></div>
    <div class="chk" data-items="mic,mic_loop"></div></div>
  </div>
 </section>

 <section class="page" id="p-camera">
  <div class="cols-main">
   <div class="card"><h3>Hình ảnh <span class="btns"><select id="vid"></select><select id="res"><option>640x480</option><option selected>1280x720</option><option>1920x1080</option></select></span></h3>
    <div class="camwrap"><img class="cam" id="cam" alt=""><div class="ph0" id="camPh">Chưa có ảnh — bấm Chụp hoặc Live</div></div>
    <div class="row btns" style="margin-top:14px"><button class="p" onclick="snap()">Chụp</button><button id="liveB" onclick="live()">Live</button><button onclick="info()">Làm mới thiết bị</button></div>
    <div class="errt" id="camErr"></div></div>
   <div class="stack">
    <div class="card"><h3>Đo hiệu năng</h3><p class="d">Đo số khung hình/giây thực tế ở độ phân giải đang chọn (MJPG).</p>
     <button onclick="camFps()">Đo FPS (60 khung)</button><div id="camFpsR" class="hint"></div></div>
    <div class="card"><h3>Chẩn đoán USB</h3><p class="d">Log kernel của cổng hub nối đầu đèn (cổng 1) và định dạng camera hỗ trợ.</p>
     <button onclick="camDiag()">Chạy chẩn đoán</button><div id="camDiag"></div></div>
    <div class="card"><div class="chk" style="border:0;margin:0;padding:0" data-items="cam,cam_fps"></div></div>
   </div>
  </div>
 </section>

 <section class="page" id="p-servo">
  <div class="card"><h3>Bus servo STS3215 <span class="mut" style="font-weight:400" id="sInfo">chưa quét</span></h3>
   <div class="row"><label>Cổng</label><select id="sPort"></select><label>Baud</label><select id="sBaud"><option>1000000</option><option>500000</option><option>115200</option></select>
    <label>ID</label><input type="number" id="sLo" value="1" min="0" max="252" style="width:60px"><span class="mut">→</span><input type="number" id="sHi" value="10" min="0" max="252" style="width:60px">
    <button class="p" id="scanB" onclick="sscan()">Quét</button></div>
   <div class="row"><label style="width:62px">Tốc độ</label><input type="range" id="sSpd" min="100" max="3000" step="50" value="800" style="flex:1"><b id="sSpdV" style="width:70px">800</b>
    <label style="width:52px">Gia tốc</label><input type="range" id="sAcc" min="0" max="254" step="1" value="30" style="flex:1"><b id="sAccV" style="width:40px">30</b></div>
   <div class="row btns"><button class="danger" onclick="storq('all',0)">⏻ Thả torque tất cả</button><button onclick="storq('all',1)">Giữ torque tất cả</button><button onclick="sCenterAll()">Về giữa tất cả (2048)</button>
    <button id="calB" onclick="sCalib()">Bắt đầu calib tầm quay</button></div>
   <div class="calbar" id="calBar"><b>Đang calib:</b> đã thả torque tất cả servo. Xoay tay từng khớp tới hết 2 đầu — vạch cam trên thanh trượt là tầm đã quét được. Xong bấm <b>Kết thúc calib</b>, rồi <b>Lưu giới hạn</b> cho từng servo (hoặc tất cả).
    <div class="btns" style="margin-top:8px"><button class="p" onclick="sCalibSaveAll()">Lưu giới hạn tất cả</button></div></div>
   <p class="d" style="margin-top:10px">Kéo thanh trượt để đặt vị trí (servo tự bật torque). Giữ đèn chắc khi test. <b>Set zero</b> và <b>Đổi ID</b> ghi vĩnh viễn vào EEPROM servo.</p>
   </div>
  <div class="svgrid" id="svGrid"></div>
  <div class="card" style="margin-top:14px"><div class="chk" style="border:0;margin:0;padding:0" data-items="servo_ids,servo_move,servo_zero,servo_id,servo_calib"></div></div>
 </section>

 <section class="page" id="p-bus">
  <div class="grid">
   <div class="card"><h3>I2C</h3><p class="d">Bus twi0 (PB2/PB3) của HAT.</p><div class="row"><select id="i2cBus"></select><button class="p" onclick="i2c()">Quét</button></div><div id="i2cRes"></div><pre class="raw" id="i2cRaw" style="display:none"></pre><div class="chk" data-items="i2c"></div></div>
   <div class="card"><h3>UART7 loopback</h3><p class="d">Nối tắt TXD7 ↔ RXD7 trên connector trước khi test.</p><div class="row"><select id="uPort"></select><select id="uBaud"><option>115200</option><option>9600</option><option>1000000</option></select><button class="p" onclick="uart()">Test</button></div><div id="uRes"></div><div class="chk" data-items="uart"></div></div>
   <div class="card span2"><h3>USB <span class="btns"><button onclick="usbRescan()">Quét lại hub HAT</button><button onclick="info()">Làm mới</button></span></h3><div id="usbList2"></div><pre class="raw" id="lsusb"></pre><div class="chk" data-items="usb"></div></div>
  </div>
 </section>

 <section class="page" id="p-sensor">
  <div class="cols-main">
   <div class="card"><h3>Sensirion SEN63C <span class="mut" style="font-weight:400" id="senAge">–</span></h3><p class="d">PM, độ ẩm, nhiệt độ, CO₂ qua I2C twi0 (PB2/PB3), địa chỉ 0x6B. Cập nhật mỗi giây. CO₂ cần ~25 s sau khi bắt đầu đo.</p>
    <div class="tiles" id="senTiles"></div>
    <div class="row btns" style="margin-top:12px"><button class="p" onclick="sen('start')">Bắt đầu đo</button><button onclick="sen('stop')">Dừng</button><button onclick="sen('reset')">Reset cảm biến</button><button onclick="sen('status')">Đọc trạng thái</button><span id="senSt" class="mut"></span></div>
    <div class="errt" id="senErr"></div></div>
   <div class="card"><h3>Thông tin</h3><div class="kv" id="senKv"><span>Trạng thái</span><span>–</span></div><div class="chk" data-items="sen63c,sen63c_co2"></div></div>
   <div class="card" style="grid-column:1/-1"><h3>5 phút gần nhất</h3><p class="d"><span style="color:#2563eb">■</span> CO₂ (ppm) &nbsp; <span style="color:#d97706">■</span> PM2.5 (µg/m³)</p><canvas id="senChart" height="180" style="width:100%"></canvas></div>
  </div>
 </section>

 <section class="page" id="p-report">
  <div class="ph"><div><h2>Báo cáo test</h2><p>Kết quả lưu trên trình duyệt này.</p></div><div class="btns"><input type="text" id="serial" placeholder="Số serial board"><button onclick="copyReport()">Copy Markdown</button><button class="p" onclick="dlReport()">Tải báo cáo</button><button onclick="resetReport()">Xoá kết quả</button></div></div>
  <div class="card"><div class="chk" style="border:0;margin:0;padding:0" data-items="*"></div></div>
 </section>
 </div>
</main>
<div id="toast"></div>
<script>
const $=id=>document.getElementById(id);
const PAGES=[["overview","Tổng quan"],["power","Nguồn & quạt"],["inputs","Nút & touch"],["led","LED WS2812"],["audio","Loa & mic"],["camera","Camera"],["servo","Servo"],["bus","I2C · UART · USB"],["sensor","Cảm biến SEN63C"],["report","Báo cáo"]];
const ITEMS=[["pwr_12v","12V_OUT có điện, board chạy ổn định"],["amp","Ampli mute / unmute đúng"],["fan_ctl","Quạt điều tốc 0–100% đúng chiều"],["fan_tacho","Đọc RPM tacho"],
["btn_main","Công tắc gạt · vị trí 1 (PL9 = LOW)"],["btn_mute","Công tắc gạt · vị trí 2 (PL4 = LOW)"],["btn_2","Nút BT_2 (PL12)"],["btn_3","Nút BT_3 (PL5)"],["touch1","Touch 1"],["touch2","Touch 2"],
["led_color","LED đúng màu R/G/B/W"],["led_count","LED đủ số lượng"],["led_order","LED số 0 đúng vị trí, đánh số đúng chiều"],["spk_l","Loa trái"],["spk_r","Loa phải"],["spk_music","Phát nhạc test rõ, không rè / méo"],["mic","Mic thu tiếng rõ"],["mic_loop","Mic thu → phát lại ra loa lamp rõ"],
["cam","Camera ra hình"],["cam_fps","Camera đủ FPS (≥ 25 fps @ 1280x720)"],["servo_ids","Servo đủ ID phản hồi"],["servo_move","Servo chuyển động theo thanh trượt"],["servo_zero","Set zero (vị trí giữa 2048)"],["servo_id","Đổi ID servo"],["servo_calib","Calib tầm quay + lưu giới hạn"],["i2c","I2C thấy thiết bị"],["uart","UART7 loopback"],["usb","USB hub + CH343 nhận"],["sen63c","SEN63C đọc được PM / RH / T"],["sen63c_co2","SEN63C CO₂ hợp lý (400–1500 ppm trong phòng)"]];
let R={};try{R=JSON.parse(localStorage.getItem('hatR')||'{}')}catch(e){}
function saveR(){try{localStorage.setItem('hatR',JSON.stringify(R))}catch(e){}renderChk();}
function esc(s){return String(s??'').replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]))}
function toast(m,bad){const t=$('toast');t.textContent=m;t.style.background=bad?'#b91c1c':'#111827';t.style.display='block';clearTimeout(t._h);t._h=setTimeout(()=>t.style.display='none',4000)}
async function api(u,b){const r=await fetch(u,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(b)});const j=await r.json().catch(()=>({}));if(!r.ok){toast(j.error||r.statusText,1);throw new Error(j.error)}return j}
function opts(sel,items,val,lab){const s=$(sel),cur=s.value;s.innerHTML=items.length?'':'<option value="">(không có)</option>';items.forEach(i=>{const o=document.createElement('option');o.value=val(i);o.textContent=lab(i);s.appendChild(o)});if([...s.options].some(o=>o.value==cur&&cur))s.value=cur;else{const a=items.findIndex(i=>i.auto||i.tag);if(a>=0)s.selectedIndex=a}}
// nav
const ICON={"overview": "<rect x=\"3\" y=\"3\" width=\"7\" height=\"9\" rx=\"1.5\"/><rect x=\"14\" y=\"3\" width=\"7\" height=\"5\" rx=\"1.5\"/><rect x=\"14\" y=\"12\" width=\"7\" height=\"9\" rx=\"1.5\"/><rect x=\"3\" y=\"16\" width=\"7\" height=\"5\" rx=\"1.5\"/>", "power": "<path d=\"M13 2 4 14h7l-1 8 9-12h-7z\"/>", "inputs": "<circle cx=\"12\" cy=\"12\" r=\"3\"/><path d=\"M12 2v3M12 19v3M2 12h3M19 12h3\"/>", "led": "<path d=\"M9 18h6M10 22h4M12 2a7 7 0 0 0-4 12.7c.6.5 1 1.3 1 2.1V18h6v-1.2c0-.8.4-1.6 1-2.1A7 7 0 0 0 12 2z\"/>", "audio": "<path d=\"M11 5 6 9H2v6h4l5 4z\"/><path d=\"M15.5 8.5a5 5 0 0 1 0 7M19 5a10 10 0 0 1 0 14\"/>", "camera": "<path d=\"M23 7l-7 5 7 5z\"/><rect x=\"1\" y=\"5\" width=\"15\" height=\"14\" rx=\"2\"/>", "servo": "<circle cx=\"12\" cy=\"12\" r=\"3\"/><path d=\"M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z\"/>", "bus": "<path d=\"M12 2v14M8 6l4-4 4 4\"/><circle cx=\"12\" cy=\"19\" r=\"3\"/><path d=\"M5 10v3a2 2 0 0 0 2 2h3M19 8v5a2 2 0 0 1-2 2h-3\"/>", "sensor": "<path d=\"M4 15a4 4 0 0 0 4 4h9a5 5 0 1 0-1-9.9A6 6 0 0 0 4.3 12\"/>", "report": "<path d=\"M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z\"/><path d=\"M14 2v6h6M9 13h6M9 17h6\"/>"};
const PSUB={overview:'Tình trạng toàn bộ phần cứng HAT v2 theo thời gian thực',power:'12V_OUT, ampli TPA3138 và quạt PWM',inputs:'Công tắc gạt, nút bấm và pad touch ở đầu đèn',led:'Dải WS2812 qua SPI3 — màu, số lượng, thứ tự',audio:'Phát loa, chỉnh âm lượng và ghi âm micro',camera:'Camera USB ở đầu đèn — chụp, live, FPS, chẩn đoán',servo:'Bus STS3215 qua CH343 — vị trí, zero, ID, calib',bus:'I2C, UART7 và các cổng hub USB trên HAT',sensor:'Sensirion SEN63C — bụi mịn, nhiệt độ, độ ẩm, CO₂',report:'Đánh dấu Đạt / Lỗi và xuất báo cáo test'};
const NAVG={overview:'',power:'Phần cứng',servo:'Chuyển động',bus:'Giao tiếp',report:'Kết quả'};
const svg=k=>`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">${ICON[k]||''}</svg>`;
$('nav').innerHTML=PAGES.map(([k,t])=>(NAVG[k]?`<div class="sec">${NAVG[k]}</div>`:'')+`<a data-p="${k}">${svg(k)}<span class="nm">${t}</span><span class="bdg" id="b-${k}"></span></a>`).join('');
function go(k){document.querySelectorAll('.page').forEach(p=>p.classList.toggle('on',p.id=='p-'+k));document.querySelectorAll('nav a').forEach(a=>a.classList.toggle('on',a.dataset.p==k));$('ptitle').textContent=PAGES.find(p=>p[0]==k)[1];$('psub').textContent=PSUB[k]||'';try{localStorage.setItem('hatP',k)}catch(e){}}
document.querySelectorAll('nav a').forEach(a=>a.onclick=()=>go(a.dataset.p));
let startP='overview';try{startP=localStorage.getItem('hatP')||startP}catch(e){}go(PAGES.some(p=>p[0]==startP)?startP:'overview');
// checklist
function renderChk(){document.querySelectorAll('.chk').forEach(el=>{const ids=el.dataset.items=='*'?ITEMS.map(i=>i[0]):el.dataset.items.split(',');
 el.innerHTML=(el.dataset.items=='*'?'':'<div class="mut" style="font-size:12px;margin-bottom:4px">Kết quả</div>')+ids.map(id=>{const it=ITEMS.find(i=>i[0]==id),r=R[id]||{};return `<div class="ci"><span class="l">${it[1]}</span><span class="seg"><button class="pass ${r.s=='pass'?'on':''}" onclick="mark('${id}','pass')">Đạt</button><button class="fail ${r.s=='fail'?'on':''}" onclick="mark('${id}','fail')">Lỗi</button><button class="na ${r.s=='na'?'on':''}" onclick="mark('${id}','na')">N/A</button></span><input type="text" placeholder="ghi chú" value="${esc(r.n||'')}" onchange="note('${id}',this.value)"></div>`}).join('')});
 const v=ITEMS.map(i=>(R[i[0]]||{}).s);$('sPass').textContent=v.filter(x=>x=='pass').length;$('sFail').textContent=v.filter(x=>x=='fail').length;$('sTodo').textContent=v.filter(x=>!x).length;
 PAGES.forEach(([k])=>{const el=document.querySelector('#p-'+k+' .chk');const b=$('b-'+k);if(!b)return;if(k=='report'||k=='overview'){b.textContent='';return}
  const ids=[...document.querySelectorAll('#p-'+k+' .chk')].flatMap(e=>e.dataset.items.split(','));const s=ids.map(i=>(R[i]||{}).s);
  b.className='bdg'+(s.includes('fail')?' bad':s.every(x=>x)?' ok':'');b.textContent=s.includes('fail')?'lỗi':`${s.filter(x=>x).length}/${ids.length}`})}
function mark(id,s){R[id]=Object.assign(R[id]||{},{s:(R[id]||{}).s==s?undefined:s,t:new Date().toISOString()});saveR()}
function note(id,n){R[id]=Object.assign(R[id]||{},{n});saveR()}
function reportMd(){const sn=$('serial').value||'(chưa nhập)';let m=`# Báo cáo test HAT v2\n\n- Board: ${sn}\n- Thời gian: ${new Date().toLocaleString('vi-VN')}\n- Hệ thống: ${$('sysKv').innerText.replace(/\n/g,' ')}\n\n| Hạng mục | Kết quả | Ghi chú |\n|---|---|---|\n`;
 ITEMS.forEach(([id,l])=>{const r=R[id]||{};m+=`| ${l} | ${{pass:'✅ Đạt',fail:'❌ Lỗi',na:'N/A'}[r.s]||'—'} | ${(r.n||'').replace(/\|/g,'/')} |\n`});return m}
function copyReport(){navigator.clipboard.writeText(reportMd()).then(()=>toast('Đã copy báo cáo'),()=>toast('Không copy được',1))}
function dlReport(){const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([reportMd()],{type:'text/markdown'}));a.download=`hat-v2-test-${$('serial').value||'board'}.md`;a.click()}
function resetReport(){if(confirm('Xoá toàn bộ kết quả test?')){R={};saveR()}}
// state
let busy={};function lock(el,ms){busy[el]=Date.now()+(ms||1200)}
function setSw(id,v,dis){const e=$(id);if((busy[id]||0)>Date.now())return;e.checked=!!v;e.disabled=!!dis}
function chipSet(l,t,cls,txt){$(l).className='led '+cls;$(t).textContent=txt}
let fails=0;
let LS=null,LI=null,LSV=null;
async function state(){try{const s=await (await fetch('/api/state',{cache:'no-store'})).json();LS=s;ovRender();fails=0;$('connled').className='led ok';$('conntxt').textContent='Đã kết nối board';
 const o=Object.fromEntries(s.outputs.map(x=>[x.name,x]));
 setSw('swAmp',o.MUTE_AMP.val==0,!!o.MUTE_AMP.err);
 const en=s.inputs.find(x=>x.name=='ENA_PWR')||{};const on12=en.raw==1;
 chipSet('c12','t12',on12?'ok':'bad','');$('t12').textContent=en.raw==null?'?':on12?'BẬT':'TẮT';
 $('pwrLed').className='led '+(on12?'ok':'bad');$('pwrTxt').textContent=en.raw==null?'không đọc được':on12?'Đang bật':'TẮT — kiểm tra dây nối 3V3';
 if(s.amp){setSw('swAmpAuto',s.amp.auto);$('ampAutoS').textContent=s.amp.auto?(s.amp.playing?'Tự động · đang phát âm thanh':'Tự động · im lặng'):'Đang tắt — điều khiển tay';}
 chipSet('camp','tamp',o.MUTE_AMP.val==0?'ok':'','');$('tamp').textContent=o.MUTE_AMP.val==0?'BẬT':'MUTE';
 const f=s.fan;setSw('swFan',f.speed>0,!!f.err);fanUI(f);$('fanErr').textContent=f.err||'';
 $('fRpm').textContent=s.rpm;$('oRpm').textContent=s.rpm;
 const tile=i=>`<div class="btile ${i.active?'act':''} ${i.err?'err':''}"><div class="bn">${esc(i.label||i.name)}</div><span class="st">${i.err?'LỖI':i.raw==null?'—':i.active?(i.name.startsWith('TOUCH')?'ĐANG CHẠM':'ĐANG NHẤN'):'Thả'}</span><div class="bc">${i.count}</div><div class="meta"><span>Số lần</span><b>${i.count}</b><span>Mức logic</span><b>${i.raw==null?'–':i.raw?'1 (HIGH)':'0 (LOW)'}</b><span>Lần cuối</span><b>${i.last||'chưa'}</b></div><small style="margin-top:8px">${esc(i.desc)}</small>${i.err?`<small class="errt">${esc(i.err)}</small>`:''}</div>`;
 const BTN={BT_2:'Nút 2',BT_3:'Nút 3'};
 const p1=s.inputs.find(x=>x.name=='SW_MODE')||{},p2=s.inputs.find(x=>x.name=='BT_MUTE')||{};
 const pos=p1.active&&!p2.active?1:p2.active&&!p1.active?2:p1.active&&p2.active?'both':0;
 const swTile=`<div class="btile sw2 ${pos==1||pos==2?'act':''} ${pos=='both'?'err':''}" style="grid-column:span 2"><div class="bn">Công tắc gạt</div>
  <span class="st">${pos==1?'VỊ TRÍ 1':pos==2?'VỊ TRÍ 2':pos=='both'?'LỖI: cả 2 chân LOW':'Ở giữa / chưa gạt'}</span>
  <div class="swv"><div class="${pos==1?'on':''}"><b>1</b><small>PL9 · pin 11</small><small>${p1.raw?'HIGH':'LOW'}</small></div><div class="knob ${pos==2?'r':pos==1?'l':''}"><i></i></div><div class="${pos==2?'on':''}"><b>2</b><small>PL4 · pin 7</small><small>${p2.raw?'HIGH':'LOW'}</small></div></div>
  <div class="meta"><span>Gạt sang 1</span><b>${p1.count||0} lần</b><span>Gạt sang 2</span><b>${p2.count||0} lần</b><span>Lần cuối</span><b>${[p1.last,p2.last].filter(Boolean).sort().pop()||'chưa'}</b></div></div>`;
 $('tilesBtn').innerHTML=swTile+s.inputs.filter(i=>BTN[i.name]).map(i=>tile(Object.assign({label:BTN[i.name]},i))).join('');
 $('tilesTouch').innerHTML=s.inputs.filter(i=>i.name.startsWith('TOUCH')).map(i=>tile(Object.assign({label:i.name.replace('TOUCH','Touch ')},i))).join('');
 $('log').textContent=s.log.join('\n')||'Chưa có sự kiện — nhấn nút hoặc chạm touch.';
 senUpd(s.sen);
 ledPrev(s.led);
 $('ledMode').textContent=s.led.mode=='off'?'Đang tắt':'Chế độ: '+s.led.mode;setSw('swLed',s.led.mode!='off',!!s.led.err);$('ledErr').textContent=s.led.err||'';
 const errs=[s.gpiod_err,s.led.err,s.fan.err,...s.inputs.concat(s.outputs).filter(x=>x.err).map(x=>x.name+': '+x.err)].filter(Boolean);
 $('initErr').innerHTML=errs.length?errs.map(e=>`<div class="errt">${esc(e)}</div>`).join(''):'<span class="okt">Mọi GPIO / SPI / PWM khởi tạo OK</span>';
}catch(e){if(++fails>3){$('connled').className='led bad';$('conntxt').textContent='Mất kết nối board'}}setTimeout(state,200)}
async function info(){try{LSV=await (await fetch('/api/servo',{cache:'no-store'})).json()}catch(e){}try{const j=await (await fetch('/api/info',{cache:'no-store'})).json();LI=j;const y=j.sys;const cpu=y.temps.find(t=>/cpu/.test(t.zone))||y.temps[0];
 $('ttemp').textContent=cpu?cpu.c.toFixed(1)+'°C':'–';
 $('sysKv').innerHTML=`<span>Model</span><span>${esc(y.model)}</span><span>Overlays</span><span>${esc(y.overlays)}</span><span>SPI</span><span>${esc(y.spidev.join(', ')||'không có')}</span>`+y.temps.slice(0,4).map(t=>`<span>${esc(t.zone)}</span><span>${t.c.toFixed(1)} °C</span>`).join('');
 const ok=j.usb.expect.filter(e=>e.ok).length;chipSet('cusb','tusb',ok>=2?'ok':'bad','');$('tusb').textContent=`${ok}/${j.usb.expect.length}`;
 const ul=j.usb.expect.map(e=>`<div class="ci"><i class="led ${e.ok?'ok':'bad'}"></i><span class="l">${esc(e.name)}<div class="mut" style="font-size:12px">${e.id}</div></span></div>`).join('');$('usbList').innerHTML=ul;
 const row=(c,d)=>`<tr><td>${c}</td><td>${d?`<i class="led ok"></i> <b>${esc(d.name)}</b><div class="mut" style="font-size:12px">${d.id} · ${esc(d.cls)}</div>`:'<span class="mut">— trống —</span>'}</td><td>${d?d.speed:''}</td></tr>`;
 $('usbList2').innerHTML=`<div class="mut" style="margin:4px 0 6px">Hub HAT (CH334) ${j.usb.hub?'· '+j.usb.hub:'<span class="errt">không thấy</span>'}</div><table><thead><tr><th>Cổng</th><th>Thiết bị</th><th>Tốc độ</th></tr></thead><tbody>`+
  j.usb.ports.map(p=>row(`${p.port} · ${esc(p.label)}`,p.dev)).join('')+`</tbody></table><div class="mut" style="margin:12px 0 6px">Cắm thẳng vào OPi</div><table><tbody>`+
  (j.usb.others.length?j.usb.others.map(d=>row(esc(d.bus),d)).join(''):'<tr><td class="mut">không có</td></tr>')+'</tbody></table>';$('lsusb').textContent=j.usb.lsusb;
 opts('playCard',j.audio.filter(c=>c.play),c=>c.id,c=>`${c.id} — ${c.name}`);opts('recCard',j.audio.filter(c=>c.cap),c=>c.id,c=>`${c.id} — ${c.name}`);
 opts('vid',j.video,v=>v.dev,v=>`${v.dev} ${v.name}`);opts('sPort',j.serial.filter(p=>p.tag=='USB'),p=>p.dev,p=>p.dev);
 opts('uPort',j.serial,p=>p.dev,p=>`${p.dev} ${p.tag}`);opts('i2cBus',j.i2c,b=>b.bus,b=>`i2c-${b.bus} ${b.tag}`);}catch(e){}}
// controls
$('swAmp').onchange=async e=>{lock('swAmp');try{await api('/api/out',{name:'MUTE_AMP',val:e.target.checked?0:1})}catch(x){e.target.checked=!e.target.checked}};
$('swAmpAuto').onchange=async e=>{lock('swAmpAuto');try{await api('/api/amp_auto',{on:e.target.checked})}catch(x){e.target.checked=!e.target.checked}};
$('swFan').onchange=async e=>{lock('swFan');try{await api('/api/fan',{on:e.target.checked})}catch(x){e.target.checked=!e.target.checked}};
$('fanSpd').oninput=()=>$('fanSpdV').textContent=$('fanSpd').value+'%';$('fanSpd').onchange=()=>fanSet($('fanSpd').value);
function fanSet(v){$('fanSpd').value=v;$('fanSpdV').textContent=v+'%';lock('swFan');api('/api/fan',{speed:+v})}
// Chế độ quạt: auto (lamp-fan theo nhiệt độ, mặc định) · manual (lamp-fan chạy theo tốc độ web đặt) · direct (không có lamp-fan)
function fanUI(f){const m=f.mode||'direct',st=f.speed==null?'chưa điều khiển':f.speed+'%';
 $('fmAuto').classList.toggle('on',m==='auto');$('fmMan').classList.toggle('on',m!=='auto');$('fmAuto').disabled=m==='direct';
 const t=f.temp!=null?` · SoC ${(+f.temp).toFixed(1)} °C`:'';
 $('fanState').textContent=st+(m==='auto'?' · tự động':m==='manual'?' · bằng tay':'')+t;
 $('fanModeD').textContent=m==='auto'?'Tự động: < 40 °C tắt · 40 °C → 40% · ≥ 50 °C → 100%':m==='manual'?'Bằng tay: SoC ≥ 85 °C vẫn ép 100% để an toàn':'Service lamp-fan không chạy: web app ghi PWM trực tiếp';
 ['swFan','fanSpd'].forEach(i=>$(i).disabled=m==='auto'||!!f.err);
 document.querySelectorAll('#fanBtns button').forEach(b=>b.disabled=m==='auto');
 if(m==='auto'&&f.speed!=null&&(busy.fanSpd||0)<Date.now()){$('fanSpd').value=f.speed;$('fanSpdV').textContent=f.speed+'%'}}
async function fanMode(m){busy.fanSpd=Date.now()+1500;try{await api('/api/fan',{mode:m})}catch(x){}}
$('swLed').onchange=e=>{lock('swLed');led(e.target.checked?'solid':'off')};
$('ledB').oninput=()=>{$('ledBV').textContent=$('ledB').value+'%'};$('ledC').oninput=()=>LS&&ledPrev(LS.led);$('ledB').onchange=()=>api('/api/led',{bright:$('ledB').value/100});
function led(m,extra){lock('swLed');return api('/api/led',Object.assign({mode:m,color:$('ledC').value,count:+$('ledN').value,bright:$('ledB').value/100},extra||{}))}
let lpStep=0;setInterval(()=>{lpStep++;if(LS&&LS.led&&['rainbow','chase','rgbw'].includes(LS.led.mode))ledPrev(LS.led)},120);
function ledPrev(L){const el=$('ledPrev');if(!el||!L)return;const n=Math.min(L.count||32,120),c=$('ledC').value,br=L.bright||0.2;let px=[];
 const hsv=h=>`hsl(${Math.round(h*360)},100%,55%)`;
 for(let i=0;i<n;i++){let col=null;switch(L.mode){case'solid':col=c;break;case'rainbow':col=hsv(((i/n)+lpStep/40)%1);break;case'chase':col=i==lpStep%n?c:null;break;
  case'rgbw':col=['#ff2a2a','#22e06b','#3b6bff','#ffffff'][Math.floor(lpStep/8)%4];break;case'count':col=i==0?'#22e06b':i==n-1?'#ffffff':'#1d3a8a';break;
  case'index':col=i==((L.index||0)%n)?c:null;break;case'gradient':{const v=Math.round(255*i/Math.max(1,n-1));col=`rgb(${v},${v},${v})`;break}}
  px.push(col?`<i class="on" style="background:${col};--c:${col};opacity:${0.45+0.55*Math.min(1,br*2.5)}">${i%8==0?`<b>${i}</b>`:''}</i>`:`<i>${i%8==0?`<b>${i}</b>`:''}</i>`)}
 el.innerHTML=px.join('')}
function ledIdx(d){const n=+$('ledN').value||1;let i=((+$('ledI').value||0)+d)%n;if(i<0)i+=n;$('ledI').value=i;led('index',{index:i})}
async function volLoad(){const c=$('playCard').value;if(!c)return;try{const j=await (await fetch('/api/volume?card='+encodeURIComponent(c))).json();$('vol').value=j.pct;$('volV').textContent=j.pct+'%';$('volMode').textContent=j.hw?`Âm lượng phần cứng: control "${j.hw}"`:'Card không có âm lượng phần cứng → dùng softvol "HAT Volume" (áp dụng khi phát)'}catch(e){}}
$('vol').oninput=()=>$('volV').textContent=$('vol').value+'%';
$('vol').onchange=async()=>{const j=await api('/api/volume',{card:$('playCard').value,pct:+$('vol').value});if(j.note)toast('Âm lượng '+j.pct+'% — '+j.note)};
$('playCard').addEventListener('change',volLoad);setTimeout(volLoad,1500);
async function play(k){const j=await api('/api/audio/play',{card:$('playCard').value,kind:k});$('playRes').textContent='Đang phát: '+j.cmd}
let AS=null;
async function aPoll(){if($('p-audio').classList.contains('on')||(AS&&(AS.now||AS.mon))){try{const j=await (await fetch('/api/audio/state',{cache:'no-store'})).json();AS=j;aRender(j)}catch(e){}}setTimeout(aPoll,AS&&AS.mon?120:500)}
function fmtT(x){x=Math.max(0,x|0);return `${(x/60)|0}:${String(x%60).padStart(2,'0')}`}
function aRender(j){const n=j.now;$('np').classList.toggle('on',!!n);$('npName').textContent=n?n.name:'Không phát';$('npTime').textContent=n?`${fmtT(n.pos)} / ${fmtT(n.dur)} · ${n.card}`:'Chọn một âm thanh để phát';
 $('npBar').style.width=n?Math.min(100,n.pos/n.dur*100)+'%':'0';$('npStop').disabled=!n;
 if(!$('tracks').dataset.built&&j.tracks){$('tracks').innerHTML=j.tracks.map(t=>`<div class="trk" id="trk-${t.key}"><button class="pb" onclick="aTrack('${t.key}')">▶</button><div><b>${esc(t.name)}</b><small>${esc(t.desc)}</small></div><span class="mut">${t.dur}s</span></div>`).join('');$('tracks').dataset.built=1}
 document.querySelectorAll('.trk').forEach(e=>e.classList.toggle('on',!!n&&e.querySelector('b').textContent==n.name));
 $('loopB').textContent=j.loop?'■ Dừng':'▶ Bắt đầu';$('loopB').className=j.loop?'danger':'';
 const L=j.level,on=!!j.mon;$('vuB').textContent=on?'■ Tắt đo mức':'▶ Bật đo mức';$('vuB').className=on?'danger':'';
 const pct=v=>Math.max(0,Math.min(100,(v+60)/60*100));
 $('vuRms').style.width=on?(100-pct(L.peak))+'%':'100%';$('vuHold').style.left=on?pct(L.hold)+'%':'0';$('vuHold').style.display=on?'block':'none';
 $('vuNum').textContent=on?`${L.peak} dBFS`:'— dBFS';$('vuInfo').innerHTML=on?`Peak <b>${L.peak}</b> · RMS <b>${L.rms}</b> dBFS${L.clip?` · <span class="errt">CLIP ×${L.clip}</span>`:''}`:'Đang tắt';
 const c=$('vuHist'),g=c.getContext('2d'),W=c.width=c.clientWidth*devicePixelRatio,H=c.height=60*devicePixelRatio;g.clearRect(0,0,W,H);const h=on?L.hist:[];
 if(h.length>1){g.beginPath();h.forEach((v,i)=>{const x=i/(119)*W,y=H-pct(v)/100*H;i?g.lineTo(x,y):g.moveTo(x,y)});g.lineTo((h.length-1)/119*W,H);g.lineTo(0,H);g.closePath();
  const gr=g.createLinearGradient(0,0,0,H);gr.addColorStop(0,'rgba(139,124,255,.55)');gr.addColorStop(1,'rgba(139,124,255,.05)');g.fillStyle=gr;g.fill()}}
async function aTrack(k){try{await api('/api/audio/track',{card:$('playCard').value,key:k})}catch(e){}}
async function aStop(){await api('/api/audio/stop',{})}
async function aReplay(src){try{await api('/api/audio/replay',{card:$('playCard').value,src});toast('Đang phát lại trên loa lamp')}catch(e){}}
async function aLoop(){const on=!(AS&&AS.loop);try{await api('/api/audio/loop',{on,mic:$('recCard').value,spk:$('playCard').value,secs:+$('loopS').value});if(on)toast('Đang nghe trực tiếp — nói vào mic')}catch(e){}}
async function aMon(){const on=!(AS&&AS.mon);try{await api('/api/audio/mon',{on,card:$('recCard').value})}catch(e){}}
async function aUpload(inp){const f=inp.files[0];if(!f)return;toast(`Đang tải ${f.name} (${(f.size/1048576).toFixed(1)} MB)…`);
 try{const r=await fetch(`/api/audio/upload?card=${encodeURIComponent($('playCard').value)}&name=${encodeURIComponent(f.name)}`,{method:'POST',body:f});const j=await r.json();if(!r.ok)throw new Error(j.error);toast('Đang phát '+f.name)}catch(e){toast(e.message||'Lỗi tải file',1)}inp.value=''}
aPoll();
async function rec(){const b=$('recBtn');b.disabled=true;b.textContent='Đang ghi…';try{const j=await api('/api/audio/record',{card:$('recCard').value,secs:+$('recS').value});
 $('recBox').style.display='block';$('recV').innerHTML=`peak <b>${j.peak_dbfs}</b> · rms <b>${j.rms_dbfs}</b> dBFS`;$('recM').style.width=Math.max(0,Math.min(100,(j.peak_dbfs+60)/60*100))+'%';const a=$('recA');a.src='/rec.wav?t='+Date.now()}catch(e){}b.disabled=false;b.textContent='● Ghi'}
let liveOn=false;function camUrl(){const [w,h]=$('res').value.split('x');return `/api/cam.jpg?dev=${encodeURIComponent($('vid').value)}&w=${w}&h=${h}&t=${Date.now()}`}
function snap(){return new Promise(r=>{const i=$('cam');i.onload=()=>{$('camErr').textContent='';$('camPh').style.display='none';r()};i.onerror=async()=>{const t=await fetch(camUrl()).then(x=>x.json()).catch(()=>({}));$('camErr').textContent=t.error||'Không chụp được';liveOn=false;$('liveB').textContent='Live';r()};i.src=camUrl()})}
async function live(){liveOn=!liveOn;$('liveB').textContent=liveOn?'Dừng':'Live';while(liveOn){await snap()}}
async function camFps(){const [w,h]=$('res').value.split('x');$('camFpsR').textContent='Đang đo…';try{const j=await api('/api/cam/fps',{dev:$('vid').value,w,h});$('camFpsR').innerHTML=`<b>${j.fps} fps</b> · ${j.res} · ${j.frames} khung / ${j.seconds}s`}catch(e){$('camFpsR').textContent=''}}
async function camDiag(){const j=await (await fetch('/api/cam/diag?dev='+encodeURIComponent($('vid').value||''))).json();
 const hint=j.errors?'<div class="warnbox" style="margin-top:10px"><b>Camera đã cắm nhưng enumerate lỗi</b> (error -71 / not responding). Thường do tín hiệu USB 480 Mbps qua cáp Type-C + board đầu đèn không đạt, hoặc 5V camera ở đầu đèn bị sụt. Thử: cắm camera thẳng vào cổng USB của OPi để loại trừ camera hỏng; đo 5V tại camera lúc cắm; kiểm tra cáp (cặp D+/D− xoắn).</div>':'';
 $('camDiag').innerHTML=hint+`<div class="mut" style="margin-top:8px">Thiết bị video: ${j.video.length?j.video.map(v=>esc(v.dev+' '+v.name)).join(', '):'không có'}</div><pre class="raw">${esc(j.usb_log)}</pre>`+(j.formats?`<pre class="raw">${esc(j.formats)}</pre>`:'')}
async function usbRescan(){toast('Đang quét lại hub…');try{await api('/api/usb/rescan',{});await info();toast('Đã quét lại hub HAT')}catch(e){}}
function sp(){return {port:$('sPort').value,baud:+$('sBaud').value}}
async function scmd(a,extra){return api('/api/servo',Object.assign({action:a},extra||{}))}
$('sSpd').oninput=()=>$('sSpdV').textContent=$('sSpd').value;$('sAcc').oninput=()=>$('sAccV').textContent=$('sAcc').value;
let SV={info:{},live:{},calib:null,ids:[]},svDrag={};
const deg=p=>((p-2048)*360/4096).toFixed(1);
async function sscan(){const b=$('scanB');b.disabled=true;b.textContent='Đang quét…';try{const l=await scmd('scan',Object.assign(sp(),{lo:+$('sLo').value,hi:+$('sHi').value}));
 toast(l.length?`Tìm thấy ${l.length} servo: ID ${l.map(x=>x.id).join(', ')}`:'Không có servo nào phản hồi',!l.length);svBuild(l.map(x=>x.id))}catch(e){}b.disabled=false;b.textContent='Quét'}
function svBuild(ids){$('svGrid').innerHTML=ids.map(id=>`<div class="sv" id="sv${id}">
 <div class="hd"><b>ID ${id}</b><span class="mut" id="svm${id}"></span><span style="margin-left:auto" class="chip"><i class="led" id="svt${id}"></i><span id="svtt${id}">torque</span></span></div>
 <div style="display:flex;align-items:baseline;gap:10px"><span class="ang" id="sva${id}">–</span><span class="raw" id="svr${id}"></span></div>
 <div class="track"><div class="lim" id="svl${id}"></div><div class="cal" id="svc${id}" style="display:none"></div><div class="cur" id="svp${id}"></div>
  <input type="range" min="0" max="4095" value="2048" id="svs${id}" oninput="svDrag[${id}]=Date.now()+1500;$('svr${id}').textContent='→ '+this.value" onchange="sgoto(${id},+this.value)"></div>
 <div class="scale"><span>0</span><span>−90°</span><span>0° (2048)</span><span>+90°</span><span>4095</span></div>
 <div class="mets"><div><b id="svV${id}">–</b><small>Điện áp</small></div><div><b id="svT${id}">–</b><small>Nhiệt độ</small></div><div><b id="svL${id}">–</b><small>Tải</small><div class="bar"><i id="svLb${id}"></i></div></div><div><b id="svI${id}">–</b><small>Dòng</small></div></div>
 <div class="mut" style="font-size:12px;margin-bottom:8px" id="svx${id}"></div>
 <div class="acts"><button onclick="storq(${id},2)" id="svtb${id}">Bật/thả torque</button><button onclick="sgoto(${id},2048)">Về giữa</button><button onclick="snudge(${id},-100)">−9°</button><button onclick="snudge(${id},100)">+9°</button>
  <button onclick="szero(${id})">Set zero tại đây</button><button onclick="ssetid(${id})">Đổi ID</button><button onclick="slimits(${id})">Giới hạn…</button><button id="svcs${id}" style="display:none" class="p" onclick="sCalibSave(${id})">Lưu giới hạn</button></div></div>`).join('')||'<div class="card mut">Chưa có servo — bấm Quét.</div>'}
async function svPoll(){if($('p-servo').classList.contains('on')){try{const j=await (await fetch('/api/servo',{cache:'no-store'})).json();SV=j;
 $('sInfo').textContent=j.port?`${j.port} · ${j.baud} baud · ${j.ids.length} servo`:'chưa quét';
 if(j.ids.length&&!$('sv'+j.ids[0]))svBuild(j.ids);
 $('calBar').style.display=j.calib?'block':'none';$('calB').textContent=j.calib?'Kết thúc calib':'Bắt đầu calib tầm quay';
 j.ids.forEach(id=>{const L=j.live[id],I=j.info[id]||{},c=j.calib&&j.calib[id];if(!$('sv'+id))return;
  $('svm'+id).textContent=I.model?`model ${I.model} · fw ${I.fw}${I.mode?` · mode ${I.mode}`:''}`:'';
  const lim=$('svl'+id);const mn=I.min??0,mx=I.max??4095;lim.style.left=(mn/4095*100)+'%';lim.style.width=((mx-mn)/4095*100)+'%';
  $('svx'+id).textContent=`Giới hạn ${mn}–${mx} · offset ${I.offset??'–'}`+(L&&L.err_txt&&L.err_txt.length?` · ⚠ lỗi: ${L.err_txt.join(', ')}`:'');
  const cb=$('svc'+id);if(c){cb.style.display='block';cb.style.left=(c[0]/4095*100)+'%';cb.style.width=((c[1]-c[0])/4095*100)+'%';$('svcs'+id).style.display='';$('svcs'+id).textContent=`Lưu giới hạn ${c[0]}–${c[1]}`}else{cb.style.display='none';$('svcs'+id).style.display='none'}
  if(!L)return;$('sv'+id).classList.toggle('stale',!!L.stale);
  $('sva'+id).textContent=deg(L.pos)+'°';if(!((svDrag[id]||0)>Date.now())){$('svr'+id).textContent=`vị trí ${L.pos}${L.moving?' · đang chạy':''}`;$('svs'+id).value=L.pos}
  $('svp'+id).style.left=(L.pos/4095*100)+'%';
  $('svV'+id).textContent=L.volt+' V';$('svT'+id).textContent=L.temp+' °C';$('svL'+id).textContent=L.load+' %';$('svLb'+id).style.width=Math.min(100,Math.abs(L.load))+'%';$('svI'+id).textContent=L.current+' mA';
  $('svt'+id).className='led '+(L.torque?'ok':'');$('svtt'+id).textContent=L.torque?'giữ':'thả';$('svtb'+id).textContent=L.torque?'Thả torque':'Giữ torque';
 })}catch(e){}}setTimeout(svPoll,200)}
async function sgoto(id,pos){svDrag[id]=Date.now()+800;try{await scmd('goto',{id,pos,speed:+$('sSpd').value,acc:+$('sAcc').value})}catch(e){}}
function snudge(id,d){const L=SV.live[id];if(L)sgoto(id,Math.max(0,Math.min(4095,L.pos+d)))}
async function storq(id,on){if(on===2){const L=SV.live[id];on=!(L&&L.torque)}await scmd('torque',{id,on:!!on});toast(id=='all'?(on?'Giữ torque tất cả':'Đã thả torque tất cả'):`ID ${id}: ${on?'giữ':'thả'} torque`)}
async function sCenterAll(){if(!confirm('Đưa tất cả servo về vị trí giữa 2048? Giữ đèn chắc tay.'))return;for(const id of SV.ids)await sgoto(id,2048)}
async function szero(id){if(!confirm(`Set zero servo ID ${id}: vị trí hiện tại sẽ thành 2048 (ghi EEPROM). Tiếp tục?`))return;const j=await scmd('zero',{id});toast(`ID ${id}: offset mới ${j.offset}`)}
async function ssetid(id){const n=prompt(`Đổi ID servo ${id} thành (0–252)?\\nNên chỉ nối 1 servo khi đổi ID.`,'');if(n===null||n==='')return;const j=await scmd('set_id',{id,new:+n});toast(`Đã đổi ID ${j.old} → ${j.new}`);svBuild(SV.ids.filter(x=>x!=j.old).concat([j.new]).sort((a,b)=>a-b))}
async function slimits(id){const I=SV.info[id]||{};const v=prompt(`Giới hạn góc ID ${id} (min,max trong 0–4095):`,`${I.min??0},${I.max??4095}`);if(!v)return;const [a,b]=v.split(',').map(Number);await scmd('limits',{id,min:a,max:b});toast(`ID ${id}: giới hạn ${a}–${b}`)}
async function sCalib(){if(SV.calib){await scmd('calib_stop');toast('Đã kết thúc calib — giới hạn chưa lưu');return}
 if(!confirm('Bắt đầu calib: sẽ THẢ TORQUE tất cả servo (đèn có thể đổ xuống). Giữ đèn rồi bấm OK.'))return;await scmd('calib_start');toast('Xoay tay từng khớp tới hết 2 đầu')}
async function sCalibSave(id){const c=SV.calib&&SV.calib[id];if(!c)return;if(c[1]-c[0]<20){toast('Tầm quay quá nhỏ',1);return}await scmd('limits',{id,min:c[0],max:c[1]});toast(`ID ${id}: đã lưu giới hạn ${c[0]}–${c[1]}`)}
async function sCalibSaveAll(){if(!SV.calib)return;if(!confirm('Ghi giới hạn đã calib vào EEPROM của tất cả servo?'))return;for(const id of Object.keys(SV.calib))await sCalibSave(+id);await scmd('calib_stop')}
svPoll();
async function i2c(){const j=await api('/api/i2c/scan',{bus:$('i2cBus').value});$('i2cRes').innerHTML=j.found.length?'Tìm thấy: '+j.found.map(a=>`<span class="chip">${a}</span>`).join(' '):'<span class="errt">Không thấy thiết bị</span>';$('i2cRaw').textContent=j.raw;$('i2cRaw').style.display='block'}
async function uart(){const j=await api('/api/uart/loop',{port:$('uPort').value,baud:$('uBaud').value});$('uRes').innerHTML=`<b class="${j.ok?'okt':'errt'}">${j.ok?'PASS':'FAIL'}</b> <span class="mut">gửi "${esc(j.sent)}" · nhận "${esc(j.got)||'(trống)'}"</span>`}
const SENF=[["pm1","PM1.0","µg/m³"],["pm2_5","PM2.5","µg/m³"],["pm4","PM4.0","µg/m³"],["pm10","PM10","µg/m³"],["t","Nhiệt độ","°C"],["rh","Độ ẩm","%RH"],["co2","CO₂","ppm"]];
function senUpd(x){if(!x)return;const d=x.data||{};
 $('senTiles').innerHTML=SENF.map(([k,l,u])=>`<div class="tile"><small>${l}</small><div><span class="big">${d[k]==null?'–':d[k]}</span><span class="unit">${u}</span></div></div>`).join('');
 $('senAge').textContent=x.err?'lỗi':x.running?(x.age==null?'đang chờ dữ liệu…':`cập nhật ${x.age}s trước`):'đã dừng';
 $('senErr').textContent=x.err||'';const i=x.info||{};
 $('senKv').innerHTML=`<span>Trạng thái</span><span class="${x.err?'errt':'okt'}">${x.err?'Không đọc được':x.running?'Đang đo':'Đã dừng'}</span><span>Sản phẩm</span><span>${esc(i.name||'–')}</span><span>Serial</span><span>${esc(i.serial||'–')}</span><span>Bus</span><span>${esc((i.bus||'–')+' · '+(i.addr||''))}</span>`}
async function sen(a){try{const j=await api('/api/sen',{action:a});$('senSt').textContent=a=='status'?`Device status ${j.raw} ${j.ok?'(OK)':'(có lỗi — xem datasheet SEN6x)'}`:'OK';if(a=='status')$('senSt').className=j.ok?'okt':'errt'}catch(e){}}
async function senChart(){if(!$('p-sensor').classList.contains('on'))return;try{const j=await (await fetch('/api/sen',{cache:'no-store'})).json();const h=j.hist||[];const c=$('senChart'),W=c.width=c.clientWidth*devicePixelRatio,H=c.height=180*devicePixelRatio,g=c.getContext('2d');
 g.clearRect(0,0,W,H);if(h.length<2)return;const line=(k,col)=>{const v=h.map(p=>p[k]).filter(x=>x!=null);if(!v.length)return;let mn=Math.min(...v),mx=Math.max(...v);if(mx-mn<1){mx+=1;mn-=1}
 g.strokeStyle=col;g.lineWidth=2*devicePixelRatio;g.beginPath();let st=false;h.forEach((p,i)=>{if(p[k]==null)return;const x=i/(h.length-1)*W,y=H-8-(p[k]-mn)/(mx-mn)*(H-24);st?g.lineTo(x,y):g.moveTo(x,y);st=true});g.stroke();
 g.fillStyle=col;g.font=`${11*devicePixelRatio}px system-ui`;g.fillText(`${k=='co2'?'CO₂':'PM2.5'} ${mn.toFixed(0)}–${mx.toFixed(0)}`,6,k=='co2'?14*devicePixelRatio:28*devicePixelRatio)};
 line('co2','#2563eb');line('pm2_5','#d97706')}catch(e){}}
setInterval(senChart,3000);
function ovRender(){const s=LS;if(!s)return;const it=[];const add=(page,cls,t,v,sub)=>it.push(`<div class="ovi" onclick="go('${page}')"><i class="led ${cls}"></i><div><b>${t}</b><span class="v">${v}</span><small>${sub||''}</small></div></div>`);
 const inp=n=>s.inputs.find(x=>x.name==n)||{};const en=inp('ENA_PWR');
 add('power',en.raw==1?'ok':'bad','Nguồn 12V_OUT',en.raw==1?'Đang có điện':en.raw==null?'Không đọc được':'MẤT ĐIỆN','ENA_PWR (PD1) nối cứng 3V3');
 const mu=(s.outputs.find(o=>o.name=='MUTE_AMP')||{}).val;add('power',mu==0?'ok':'','Ampli TPA3138',mu==0?'Đang phát':'Mute',s.amp?(s.amp.auto?'Chế độ tự động':'Điều khiển tay'):'');
 add('power',s.rpm>300?'ok':'warn','Quạt',`${s.rpm} RPM`,s.fan&&s.fan.speed!=null?`Đặt ${s.fan.speed}%`:'Chưa điều khiển (mặc định chạy)');
 const btn=['SW_MODE','BT_MUTE','BT_2','BT_3'].map(inp);const swp=btn[0].active&&!btn[1].active?'1':btn[1].active&&!btn[0].active?'2':btn[0].active?'lỗi':'giữa';add('inputs',btn.some(b=>b.err)||swp=='lỗi'?'bad':'ok','Công tắc & nút',`Công tắc: vị trí ${swp} · Nút 2: ${btn[2].count||0} · Nút 3: ${btn[3].count||0}`,btn.some(b=>b.active)?'Đang có nút được nhấn':'Số lần nhấn từng nút');
 const tc=['TOUCH1','TOUCH2'].map(inp);add('inputs',tc.some(b=>b.active)?'ok':'','Touch',tc.map((b,k)=>`T${k+1}: ${b.active?'chạm':'—'} (${b.count||0})`).join(' · '),'Pad ở đầu đèn');
 add('led',s.led.err?'bad':s.led.mode!='off'?'ok':'','LED WS2812',s.led.err?'Lỗi SPI':s.led.mode=='off'?'Tắt':`Chế độ ${s.led.mode}`,`${s.led.count} LED · độ sáng ${Math.round(s.led.bright*100)}%`);
 const se=s.sen||{},d=se.data||{};add('sensor',se.err?'bad':d.co2!=null?'ok':'warn','SEN63C',se.err?'Không đọc được':`CO₂ ${d.co2??'–'} ppm · ${d.t??'–'} °C · ${d.rh??'–'} %RH`,se.err?esc(se.err):`PM2.5 ${d.pm2_5??'–'} µg/m³`);
 if(LSV){const n=LSV.ids.length;add('servo',n?'ok':'warn','Servo STS3215',n?`${n} servo: ID ${LSV.ids.join(', ')}`:'Chưa quét / không thấy',LSV.port?`${LSV.port} · ${LSV.baud} baud`:'Vào trang Servo để quét')}
 if(LI){const u=LI.usb;const pt=u.ports||[];add('bus',u.hub?'ok':'bad','Hub USB HAT',u.hub?pt.map(x=>`${x.port}:${x.dev?'✔':'—'}`).join(' '):'Không thấy hub',pt.filter(x=>x.dev).map(x=>`${x.port} ${esc(x.dev.name)}`).join(' · ')||'Không có thiết bị');
  const cams=LI.video||[];add('camera',cams.length?'ok':'bad','Camera',cams.length?esc(cams[0].dev+' '+cams[0].name):'Không có /dev/video','Cổng 1 hub = đầu đèn');
  const ac=LI.audio.filter(c=>c.play&&!/hdmi|sndi2s4/i.test(c.id));add('audio',ac.length?'ok':'warn','Audio USB',ac.length?ac.map(c=>esc(c.id)).join(', '):'Không có card USB','Loa / mic')}
 $('ovStatus').innerHTML=it.join('')}
const THEMES=['auto','light','dark'],TLBL={auto:'◐ Tự động',light:'☀ Sáng',dark:'☾ Tối'};
function themeApply(t){const d=document.documentElement;if(t=='auto')d.removeAttribute('data-theme');else d.setAttribute('data-theme',t);
 d.classList.toggle('dk',t=='dark'||(t=='auto'&&matchMedia('(prefers-color-scheme: dark)').matches));$('themeB').textContent=TLBL[t];try{localStorage.setItem('hatTheme',t)}catch(e){}if(typeof senChart=='function')senChart()}
function themeCycle(){let t='auto';try{t=localStorage.getItem('hatTheme')||'auto'}catch(e){}themeApply(THEMES[(THEMES.indexOf(t)+1)%3])}
matchMedia('(prefers-color-scheme: dark)').addEventListener('change',()=>{let t='auto';try{t=localStorage.getItem('hatTheme')||'auto'}catch(e){}themeApply(t)});
(()=>{let t='auto';try{t=localStorage.getItem('hatTheme')||'auto'}catch(e){}themeApply(t)})();
renderChk();info();state();setInterval(info,8000);
</script></body></html>
"""


def main():
    global GPIO, LED, FAN, SEN, AMP, AUD
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=8080)
    a = ap.parse_args()
    # systemd không đặt HOME cho service root → alsa-lib không đọc /root/.asoundrc (softvol)
    os.environ.setdefault("HOME", os.path.expanduser("~") if os.path.expanduser("~") != "~" else "/root")
    if getattr(os, "geteuid", lambda: 0)() == 0 and not os.environ.get("HOME", "").startswith("/root"):
        os.environ["HOME"] = "/root"
    if getattr(os, "geteuid", lambda: 0)() != 0:
        print("CẢNH BÁO: không chạy bằng root → GPIO/SPI/PWM sẽ lỗi quyền. Dùng: sudo python3 hat_test.py")
    GPIO = Gpio()
    LED = Led()
    FAN = Fan()
    SEN = Sen63c()
    AMP = AmpAuto(GPIO)
    AUD = AudioEngine()
    srv = ThreadingHTTPServer(("0.0.0.0", a.port), H)
    print(f"HAT test: http://0.0.0.0:{a.port}  (Ctrl+C để thoát — các line GPIO được nhả, ENA_PWR tự về 0)")
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
