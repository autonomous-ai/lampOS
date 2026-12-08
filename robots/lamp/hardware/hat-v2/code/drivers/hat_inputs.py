#!/usr/bin/env python3
"""
Đầu vào HAT v2: công tắc gạt 2 vị trí, nút BT_2 / BT_3, 2 pad touch, đọc 12V (ENA_PWR).

Thư viện: python3-libgpiod 1.6 (Debian Bookworm, `apt install python3-libgpiod`).
Chạy thử:  sudo python3 hat_inputs.py      → in sự kiện khi gạt công tắc / nhấn nút / chạm.

Logic điện (đã đo trên board):
  * Công tắc gạt: PL9 và PL4 là 2 đầu, chân giữa xuống GND. Gạt bên nào → chân bên đó LOW.
      PL9 LOW, PL4 HIGH → vị trí 1
      PL4 LOW, PL9 HIGH → vị trí 2
      cả hai HIGH       → đang chuyển giữa 2 vị trí (bỏ qua, giữ vị trí cũ)
      cả hai LOW        → lỗi phần cứng (chập)
  * BT_2 (PL12), BT_3 (PL5): pull-up trên HAT, nhấn = LOW.
  * Touch 1 (PD3), Touch 2 (PD2): HIGH = chưa chạm, LOW = đang chạm → bật pull-up nội
    để hở dây vẫn đọc "chưa chạm".
  * ENA_PWR (PD1): chỉ đọc; 1 = 12V_OUT đang bật.

Dùng trong lelamp:
    from hat_inputs import HatInputs
    hi = HatInputs(on_event=lambda name, value: print(name, value))
    hi.start()          # thread nền, debounce sẵn
    hi.switch_position  # 1 / 2 / None
"""
import threading
import time

import gpiod

from hat_pins import BT_2, BT_3, ENA_PWR, SW_POS1, SW_POS2, TOUCH1, TOUCH2

PULL_UP = getattr(gpiod, "LINE_REQ_FLAG_BIAS_PULL_UP", 0)

# name: ((chip, line), bias_flags)
LINES = {
    "SW_POS1": (SW_POS1, 0),       # pull-up 10k có sẵn trên HAT
    "SW_POS2": (SW_POS2, 0),
    "BT_2": (BT_2, 0),
    "BT_3": (BT_3, 0),
    "TOUCH1": (TOUCH1, PULL_UP),
    "TOUCH2": (TOUCH2, PULL_UP),
    "ENA_PWR": (ENA_PWR, 0),       # input, KHÔNG output
}


class HatInputs:
    """Đọc polling 5 ms + debounce. Gọi on_event(name, value):

    ("switch", 1|2)            công tắc gạt sang vị trí mới
    ("switch_fault", True)     cả 2 chân công tắc cùng LOW
    ("BT_2"|"BT_3", "down"|"up", held_s)   nút; held_s = thời gian giữ khi nhả
    ("TOUCH1"|"TOUCH2", "touch"|"release", held_s)
    ("12V", True|False)        12V_OUT lên / mất
    """

    POLL = 0.005
    DEBOUNCE = 0.03  # giây; tăng lên 0.05–0.2 nếu nút dội nhiều

    def __init__(self, on_event=None, consumer="lelamp-hat"):
        self.on_event = on_event or (lambda *a: None)
        self._chips = {}
        self._lines = {}
        for name, ((chip, line), flags) in LINES.items():
            ln = self._chip(chip).get_line(line)
            ln.request(consumer=consumer, type=gpiod.LINE_REQ_DIR_IN, flags=flags)
            self._lines[name] = ln
        self.raw = {n: ln.get_value() for n, ln in self._lines.items()}
        self._stable = dict(self.raw)
        self._changed_at = {n: 0.0 for n in self._lines}
        self._down_at = {}
        self.switch_position = self._switch_pos(self._stable)
        self._run = False

    def _chip(self, n):
        if n not in self._chips:
            self._chips[n] = gpiod.Chip(f"gpiochip{n}")
        return self._chips[n]

    @staticmethod
    def _switch_pos(v):
        a, b = v["SW_POS1"], v["SW_POS2"]
        if a == 0 and b == 1:
            return 1
        if b == 0 and a == 1:
            return 2
        return None

    # ── trạng thái hiện tại ──
    def pressed(self, name):        # BT_2 / BT_3
        return self._stable[name] == 0

    def touched(self, name):        # TOUCH1 / TOUCH2
        return self._stable[name] == 0

    def power_12v(self):
        return self._stable["ENA_PWR"] == 1

    # ── vòng đọc ──
    def start(self):
        self._run = True
        threading.Thread(target=self._loop, daemon=True, name="hat-inputs").start()
        return self

    def stop(self):
        self._run = False
        time.sleep(self.POLL * 2)
        for ln in self._lines.values():
            ln.release()

    def _loop(self):
        while self._run:
            now = time.monotonic()
            changed = []
            for n, ln in self._lines.items():
                v = ln.get_value()
                if v != self.raw[n]:
                    self.raw[n] = v
                    self._changed_at[n] = now
                elif v != self._stable[n] and now - self._changed_at[n] >= self.DEBOUNCE:
                    self._stable[n] = v
                    changed.append(n)
            for n in changed:
                self._emit(n, self._stable[n], now)
            time.sleep(self.POLL)

    def _emit(self, n, v, now):
        if n in ("SW_POS1", "SW_POS2"):
            if self._stable["SW_POS1"] == 0 and self._stable["SW_POS2"] == 0:
                self.on_event("switch_fault", True)
                return
            pos = self._switch_pos(self._stable)
            if pos and pos != self.switch_position:
                self.switch_position = pos
                self.on_event("switch", pos)
        elif n in ("BT_2", "BT_3", "TOUCH1", "TOUCH2"):
            down = v == 0
            words = ("down", "up") if n.startswith("BT") else ("touch", "release")
            if down:
                self._down_at[n] = now
                self.on_event(n, words[0], 0.0)
            else:
                self.on_event(n, words[1], round(now - self._down_at.pop(n, now), 2))
        elif n == "ENA_PWR":
            self.on_event("12V", v == 1)


if __name__ == "__main__":
    hi = HatInputs(on_event=lambda *a: print(time.strftime("%H:%M:%S"), *a, flush=True))
    print("Công tắc vị trí:", hi.switch_position, "| 12V_OUT:", "BẬT" if hi.power_12v() else "TẮT")
    print("Gạt công tắc / nhấn nút / chạm pad ... (Ctrl+C để thoát)")
    hi.start()
    try:
        while True:
            time.sleep(2)
            # in mức thô định kỳ để thấy chân có đổi mức hay không (kể cả khi chưa thành sự kiện)
            print("  mức:", " ".join(f"{n}={v}" for n, v in hi.raw.items()), flush=True)
    except KeyboardInterrupt:
        hi.stop()
