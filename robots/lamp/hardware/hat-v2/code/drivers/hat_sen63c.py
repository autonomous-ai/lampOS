#!/usr/bin/env python3
"""
Cảm biến Sensirion SEN63C (PM1/2.5/4/10, RH, T, CO2) trên I2C0 của HAT: SDA PB3 (pin 3), SCL PB2 (pin 5),
địa chỉ 0x6B, pull-up 4.7k trên HAT. Overlay `i2c0` (bus = twi0 @ 2510000, thường /dev/i2c-0).

Chỉ dùng thư viện chuẩn (ioctl I2C_SLAVE + read/write). Lệnh theo driver chính thức
Sensirion embedded-i2c-sen63c. Mỗi word 16 bit kèm CRC-8 (poly 0x31, init 0xFF).

Đã chạy trên board: tên SEN63C, serial 55460EF17892DF1B, status 0x00000000.

Chạy thử:  sudo python3 hat_sen63c.py
"""
import fcntl
import glob
import os
import time

ADDR = 0x6B
I2C_SLAVE = 0x0703
CMD_START, CMD_STOP, CMD_READY, CMD_READ = 0x0021, 0x0104, 0x0202, 0x0471
CMD_NAME, CMD_SERIAL, CMD_STATUS, CMD_RESET = 0xD014, 0xD033, 0xD206, 0xD304


def crc8(b):
    c = 0xFF
    for x in b:
        c ^= x
        for _ in range(8):
            c = ((c << 1) ^ 0x31) & 0xFF if c & 0x80 else (c << 1) & 0xFF
    return c


def find_bus():
    for d in glob.glob("/sys/bus/i2c/devices/i2c-*"):
        if "2510000" in os.path.realpath(d):
            return int(d.rsplit("-", 1)[1])
    raise RuntimeError("Không thấy twi0 — bật overlay i2c0 rồi reboot")


class Sen63c:
    def __init__(self, bus=None):
        self.bus = find_bus() if bus is None else bus
        self.fd = os.open(f"/dev/i2c-{self.bus}", os.O_RDWR)
        fcntl.ioctl(self.fd, I2C_SLAVE, ADDR)

    def _cmd(self, cmd, delay, nwords=0):
        os.write(self.fd, bytes([cmd >> 8, cmd & 0xFF]))
        time.sleep(delay)
        if not nwords:
            return []
        raw = os.read(self.fd, nwords * 3)
        out = []
        for i in range(nwords):
            w = raw[i * 3:i * 3 + 2]
            if crc8(w) != raw[i * 3 + 2]:
                raise IOError(f"CRC sai (cmd 0x{cmd:04X}, word {i})")
            out.append(w)
        return out

    def _string(self, cmd):
        return b"".join(self._cmd(cmd, 0.02, 16)).split(b"\0")[0].decode(errors="replace")

    def name(self):
        return self._string(CMD_NAME)

    def serial(self):
        return self._string(CMD_SERIAL)

    def status(self):
        w = self._cmd(CMD_STATUS, 0.02, 2)
        return int.from_bytes(w[0] + w[1], "big")  # 0 = không lỗi (bit xem datasheet SEN6x)

    def start(self):
        self._cmd(CMD_START, 0.05)   # đo liên tục, kết quả mới mỗi ~1 s

    def stop(self):
        self._cmd(CMD_STOP, 1.4)

    def reset(self):
        self._cmd(CMD_RESET, 1.2)

    def read(self):
        """Trả dict hoặc None nếu chưa có mẫu mới. Giá trị None = cảm biến chưa sẵn (đang khởi động)."""
        if not self._cmd(CMD_READY, 0.02, 1)[0][1]:
            return None
        w = self._cmd(CMD_READ, 0.02, 7)
        u = [int.from_bytes(x, "big") for x in w]
        s = [int.from_bytes(x, "big", signed=True) for x in w]
        pm = lambda v: None if v == 0xFFFF else round(v / 10, 1)        # µg/m³
        sv = lambda v, k: None if v == 0x7FFF else round(v / k, 2)
        return {"pm1": pm(u[0]), "pm2_5": pm(u[1]), "pm4": pm(u[2]), "pm10": pm(u[3]),
                "rh": sv(s[4], 100), "temp_c": sv(s[5], 200),
                "co2_ppm": None if s[6] == 0x7FFF else s[6]}   # CO2 cần ~5–10 s sau start

    def close(self):
        os.close(self.fd)


if __name__ == "__main__":
    s = Sen63c()
    print(f"/dev/i2c-{s.bus} · {s.name()} · serial {s.serial()} · status 0x{s.status():08X}")
    s.start()
    try:
        while True:
            d = s.read()
            if d:
                print(d)
            time.sleep(1)
    except KeyboardInterrupt:
        s.stop()
