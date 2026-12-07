#!/usr/bin/env python3
"""
Servo Feetech STS3215 qua CH343P onboard (hub port 3, 1a86:55d3 → /dev/ttyACM0, driver cdc_acm).

Phần cứng HAT v2: half-duplex tự đảo chiều bằng Q4 + 74LVC1G126/74HC1G125 → KHÔNG cần RTS/DTR.
Nguồn servo = 12V_OUT (luôn bật trên board test vì ENA_PWR nối cứng 3V3).
Baud mặc định 1 000 000. Khuyên dùng symlink /dev/lamp_servo (config/90-lamp-servo.rules).

Lelamp hiện dùng thư viện Feetech/LeRobot riêng → KHÔNG bắt buộc thay; file này là
tham chiếu giao thức + công cụ test/cấu hình (quét ID, đổi ID, set zero, giới hạn góc).

Bảng nhớ STS3215 (little-endian):
  3-4 model · 5 ID · 6 baud idx · 9-10 min angle · 11-12 max angle · 31-32 offset (bit11 dấu)
  33 mode · 40 torque enable (128 = lấy vị trí hiện tại làm 2048) · 41 acc · 42-43 goal pos
  46-47 goal speed · 55 khoá EEPROM (0 mở / 1 khoá) · 56-57 vị trí · 58-59 tốc độ (bit15 dấu)
  60-61 tải (bit10 dấu, 0.1 %) · 62 điện áp (0.1 V) · 63 nhiệt độ °C · 65 lỗi · 66 đang chạy
  69-70 dòng (6.5 mA/đơn vị)
Gói lệnh: FF FF id len instr params... checksum(~sum)   instr: 1 ping, 2 read, 3 write

Chạy thử:
    sudo python3 hat_servo.py scan            # quét ID 0–20
    sudo python3 hat_servo.py status 1
    sudo python3 hat_servo.py goto 1 2048
    sudo python3 hat_servo.py zero 1          # GHI EEPROM — vị trí hiện tại thành 2048
    sudo python3 hat_servo.py setid 1 5       # GHI EEPROM — đổi ID 1 → 5 (chỉ cắm 1 servo)
"""
import sys
import threading
import time

import serial

ERR_BITS = {0: "điện áp", 1: "cảm biến góc", 2: "quá nhiệt", 3: "quá dòng", 5: "quá tải"}


class StsBus:
    def __init__(self, port="/dev/ttyACM0", baud=1_000_000):
        self.ser = serial.Serial(port, baud, timeout=0.005)
        self.lock = threading.Lock()

    # ── tầng gói ──
    def _tx(self, sid, instr, params, wait=0.03):
        body = [sid, len(params) + 2, instr] + params
        pkt = bytes([0xFF, 0xFF] + body + [(~sum(body)) & 0xFF])
        with self.lock:
            self.ser.reset_input_buffer()
            self.ser.write(pkt)
            self.ser.flush()
            if sid == 0xFE:  # broadcast: không có trả lời
                return None
            buf, end = b"", time.time() + wait
            while time.time() < end:
                buf += self.ser.read(64)
                r = self._parse(buf, sid, pkt)
                if r is not None:
                    return r
        return None

    @staticmethod
    def _parse(buf, sid, pkt):
        if buf.startswith(pkt):  # bỏ echo (nếu đường half-duplex dội lại)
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

    def ping(self, sid):
        return self._tx(sid, 0x01, []) is not None

    def read(self, sid, addr, n):
        r = self._tx(sid, 0x02, [addr, n])
        return r["params"] if r and len(r["params"]) == n else None

    def write(self, sid, addr, data):
        return self._tx(sid, 0x03, [addr] + list(data))

    @staticmethod
    def _u16(b, i):
        return b[i] | b[i + 1] << 8

    @staticmethod
    def _sm(v, bit):  # sign-magnitude
        return -(v & ((1 << bit) - 1)) if v & (1 << bit) else v

    # ── chức năng ──
    def scan(self, lo=0, hi=20):
        return [i for i in range(lo, hi + 1) if self.ping(i)]

    def info(self, sid):
        e = self.read(sid, 0, 34)
        if not e:
            return None
        return {"id": sid, "fw": f"{e[0]}.{e[1]}", "model": self._u16(e, 3), "baud_idx": e[6],
                "min": self._u16(e, 9), "max": self._u16(e, 11),
                "offset": self._sm(self._u16(e, 31), 11), "mode": e[33]}

    def status(self, sid):
        b = self.read(sid, 56, 15)
        if not b:
            return None
        err = b[9]
        return {"pos": self._u16(b, 0), "speed": self._sm(self._u16(b, 2), 15),
                "load_pct": round(self._sm(self._u16(b, 4), 10) / 10, 1), "volt": b[6] / 10,
                "temp": b[7], "err": [t for k, t in ERR_BITS.items() if err >> k & 1],
                "moving": bool(b[10]), "current_mA": round(self._u16(b, 13) * 6.5)}

    def torque(self, sid, on):
        self.write(sid, 40, [1 if on else 0])

    def goto(self, sid, pos, speed=800, acc=30):
        """pos 0–4095 (2048 = giữa), speed bước/giây, acc 0–254."""
        pos = max(0, min(4095, int(pos)))
        speed = max(50, min(3400, int(speed)))
        acc = max(0, min(254, int(acc)))
        self.write(sid, 40, [1])
        # ghi liền từ addr 41: acc, goal pos (2), goal time (2), goal speed (2)
        self.write(sid, 41, [acc, pos & 0xFF, pos >> 8, 0, 0, speed & 0xFF, speed >> 8])

    # ── ghi EEPROM (cẩn thận: ghi vĩnh viễn vào servo) ──
    def set_zero(self, sid):
        """Vị trí hiện tại → 2048 (ghi offset vào EEPROM)."""
        self.write(sid, 40, [128])
        time.sleep(0.1)

    def set_id(self, sid, new):
        if not 0 <= new <= 252:
            raise ValueError("ID 0–252")
        if new != sid and self.ping(new):
            raise RuntimeError(f"ID {new} đã có servo khác")
        self.write(sid, 55, [0])   # mở khoá EEPROM
        self.write(sid, 5, [new])
        time.sleep(0.05)
        self.write(new, 55, [1])   # khoá lại
        if not self.ping(new):
            raise RuntimeError("Không thấy servo ở ID mới")

    def set_limits(self, sid, mn, mx):
        if not 0 <= mn < mx <= 4095:
            raise ValueError("0 ≤ min < max ≤ 4095")
        self.write(sid, 55, [0])
        self.write(sid, 9, [mn & 0xFF, mn >> 8, mx & 0xFF, mx >> 8])
        self.write(sid, 55, [1])

    def calibrate_range(self, ids, seconds=15):
        """Nhả lực, người xoay tay từng khớp hết hành trình → trả {id: [min, max]}."""
        for i in ids:
            self.torque(i, False)
        rng = {}
        end = time.time() + seconds
        while time.time() < end:
            for i in ids:
                st = self.status(i)
                if st:
                    mn, mx = rng.get(i, [st["pos"], st["pos"]])
                    rng[i] = [min(mn, st["pos"]), max(mx, st["pos"])]
            time.sleep(0.05)
        return rng


if __name__ == "__main__":
    port = "/dev/lamp_servo" if __import__("os").path.exists("/dev/lamp_servo") else "/dev/ttyACM0"
    bus = StsBus(port)
    cmd, args = (sys.argv[1] if len(sys.argv) > 1 else "scan"), [int(x) for x in sys.argv[2:]]
    if cmd == "scan":
        for i in bus.scan(*(args or [0, 20])):
            print(bus.info(i), bus.status(i))
    elif cmd == "status":
        print(bus.info(args[0]), bus.status(args[0]))
    elif cmd == "goto":
        bus.goto(*args)
    elif cmd == "torque":
        bus.torque(args[0], bool(args[1]))
    elif cmd == "zero":
        bus.set_zero(args[0]); print(bus.info(args[0]))
    elif cmd == "setid":
        bus.set_id(args[0], args[1]); print("OK, ID mới:", args[1])
    elif cmd == "limits":
        bus.set_limits(*args); print(bus.info(args[0]))
    else:
        print(__doc__)
