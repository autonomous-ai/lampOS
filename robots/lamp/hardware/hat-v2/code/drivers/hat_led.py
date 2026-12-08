#!/usr/bin/env python3
"""
LED WS2812 (ring ở đầu đèn) qua SPI3 MOSI = PE2 (pin 19) → buffer 74AHCT1G125 lên 5V.

Yêu cầu: overlay `spi3-cs0-cs1-spidev` → /dev/spidev3.0; `apt install python3-spidev`.
Không đổi so với bản cũ — giữ nguyên code LED của lelamp được, chỉ kiểm tra số LED.

Cách mã hoá: SPI 6.4 MHz, mỗi bit WS2812 = 1 byte SPI (8 × 156 ns = 1.25 µs):
    bit 1 → 0xF8 (cao ~780 ns)   bit 0 → 0xC0 (cao ~310 ns)
Thứ tự màu WS2812 = G, R, B. Kết thúc khung bằng ≥ 50 µs mức thấp (250 byte 0x00).

Chạy thử:
    sudo python3 hat_led.py              # cầu vồng 10 giây
    sudo python3 hat_led.py solid ff0000 # đỏ toàn bộ
    sudo python3 hat_led.py off
"""
import sys
import time

import spidev

LUT = [bytes(0xF8 if b & (1 << (7 - i)) else 0xC0 for i in range(8)) for b in range(256)]


class Ws2812:
    def __init__(self, count=32, bus=3, dev=0, brightness=0.3):
        self.count = count          # ring đầu đèn trên board test: 32 LED (kiểm tra lại theo ring thực tế)
        self.brightness = brightness
        self.spi = spidev.SpiDev()
        self.spi.open(bus, dev)
        self.spi.max_speed_hz = 6_400_000
        self.spi.mode = 0

    def show(self, pixels):
        """pixels: list[(r, g, b)] 0–255, độ dài ≤ count."""
        br = self.brightness
        buf = bytearray(10)  # vài byte 0 đầu khung cho MOSI ổn định
        for r, g, b in pixels:
            buf += LUT[int(g * br)] + LUT[int(r * br)] + LUT[int(b * br)]
        buf += bytes(250)    # reset ≥ 50 µs
        self.spi.writebytes2(buf)

    def fill(self, rgb):
        self.show([rgb] * self.count)

    def off(self):
        self.fill((0, 0, 0))

    def close(self):
        self.off()
        self.spi.close()


def hsv(h):
    i = int(h * 6)
    f = h * 6 - i
    q, t = int(255 * (1 - f)), int(255 * f)
    return [(255, t, 0), (q, 255, 0), (0, 255, t), (0, q, 255), (t, 0, 255), (255, 0, q)][i % 6]


if __name__ == "__main__":
    led = Ws2812()
    mode = sys.argv[1] if len(sys.argv) > 1 else "rainbow"
    if mode == "off":
        led.off()
    elif mode == "solid":
        c = sys.argv[2] if len(sys.argv) > 2 else "ffffff"
        led.fill(tuple(int(c[i:i + 2], 16) for i in (0, 2, 4)))
    else:
        t0 = time.time()
        step = 0
        while time.time() - t0 < 10:
            led.show([hsv((i / led.count + step / 120) % 1.0) for i in range(led.count)])
            step += 1
            time.sleep(1 / 30)
        led.off()
