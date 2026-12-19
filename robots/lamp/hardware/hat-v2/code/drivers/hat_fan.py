#!/usr/bin/env python3
"""
Quạt 4 dây 5V trên HAT v2: FAN_PWM = PD5 (pin 32) = pwm0 kênh 5, FAN_TACHO = PD0 (pin 29).

Yêu cầu: overlay `pwm5` trong /boot/orangepiEnv.txt (xem config/orangepiEnv_overlays.txt).

!!! PWM ĐẢO (đã đo trên board):
    duty_cycle sysfs = 0%   → quạt chạy TỐI ĐA (~4200 RPM)
    duty_cycle sysfs = 100% → quạt DỪNG (0 RPM)
    ⇒ duty_cycle = period × (100 − tốc_độ%) / 100
    ⇒ Khi chưa có phần mềm cấu hình PWM (lúc boot, service chết) quạt chạy tối đa.
       Phải có service chạy sớm lúc boot (services/lamp_fan.py).

Bảng đo:  duty sysfs 0% → 4197 RPM · 30% → 2969 · 50% → 1769 · 70% → 929 · 100% → 0

Chạy thử:
    sudo python3 hat_fan.py 60        # đặt quạt 60 %, in RPM 5 giây
    sudo python3 hat_fan.py 0         # tắt quạt
"""
import glob
import os
import sys
import threading
import time

PWM_CTRL = "2527000"   # địa chỉ khối pwm0 trong device tree
CH = 5                 # PD5 = pwm0_5
PERIOD_NS = 40000      # 25 kHz (chuẩn quạt 4 dây)


def _w(path, val):
    with open(path, "w") as f:
        f.write(str(val))


def _r(path):
    try:
        with open(path) as f:
            return f.read().strip()
    except OSError:
        return ""


class Fan:
    def __init__(self, start_speed=0):
        self.chip = None
        for p in sorted(glob.glob("/sys/class/pwm/pwmchip*")):
            if PWM_CTRL in os.path.realpath(p + "/device"):
                self.chip = p
        if not self.chip:
            raise RuntimeError("Không thấy pwmchip của pwm0 (2527000) — bật overlay pwm5 rồi reboot")
        self.pwm = f"{self.chip}/pwm{CH}"
        self.speed = None
        self.set(start_speed)  # đặt trạng thái rõ ràng ngay (mặc định TẮT)

    def set(self, speed):
        """speed: 0–100 % (0 = tắt). Đã xử lý PWM đảo bên trong."""
        speed = max(0, min(100, int(speed)))
        if not os.path.isdir(self.pwm):
            _w(f"{self.chip}/export", CH)
            time.sleep(0.2)
        if _r(self.pwm + "/period") != str(PERIOD_NS):
            try:
                _w(self.pwm + "/enable", 0)
            except OSError:
                pass
            _w(self.pwm + "/period", PERIOD_NS)
        _w(self.pwm + "/duty_cycle", int(PERIOD_NS * (100 - speed) / 100))
        _w(self.pwm + "/enable", 1)
        self.speed = speed
        return speed


class Tacho:
    """Đếm xung FAN_TACHO (PD0 = gpiochip0 line 96) bằng sự kiện cạnh lên của libgpiod.
    Quạt chuẩn: 2 xung / vòng → RPM = xung/giây × 30."""

    def __init__(self, chip=0, line=96):
        import gpiod
        self.ln = gpiod.Chip(f"gpiochip{chip}").get_line(line)
        self.ln.request(consumer="lamp-fan", type=gpiod.LINE_REQ_EV_RISING_EDGE)
        self.rpm = 0
        threading.Thread(target=self._loop, daemon=True, name="fan-tacho").start()

    def _loop(self):
        n, t0 = 0, time.monotonic()
        while True:
            if self.ln.event_wait(sec=0, nsec=200_000_000):
                n += len(self.ln.event_read_multiple())
            t = time.monotonic()
            if t - t0 >= 1.0:
                self.rpm = int(n * 30 / (t - t0))
                n, t0 = 0, t


def soc_temp_c():
    """Nhiệt độ cao nhất trong các thermal zone (°C)."""
    vals = []
    for z in glob.glob("/sys/class/thermal/thermal_zone*/temp"):
        v = _r(z)
        if v.lstrip("-").isdigit():
            vals.append(int(v) / 1000)
    return max(vals) if vals else None


# Đường cong nhiệt độ → tốc độ (chỉnh theo thực tế đo được)
# (°C, tốc độ %). Dưới điểm đầu → 0 % (tắt); giữa các điểm nội suy tuyến tính; từ điểm cuối → 100 %.
# Hiện tại: < 40 °C tắt · 40 °C → 40 % · 45 °C → 70 % · ≥ 50 °C → 100 %.
# (Stress 90 % CPU với quạt 100 %: SoC ổn định 82–86 °C, ngưỡng hạ xung 90 °C → cần quạt mạnh sớm.)
# Ghi đè không cần sửa code: biến môi trường PAI_FAN_CURVE="40:40,50:100" (tên cũ LAMP_FAN_CURVE vẫn được đọc).
CURVE = [(40, 40), (50, 100)]
_curve = os.environ.get("PAI_FAN_CURVE") or os.environ.get("LAMP_FAN_CURVE")
if _curve:
    CURVE = [tuple(float(x) for x in p.split(":")) for p in _curve.split(",")]


def speed_for_temp(t):
    if t is None:
        return 100  # không đọc được nhiệt → chạy tối đa cho an toàn
    if t < CURVE[0][0]:
        return 0
    for (t0, s0), (t1, s1) in zip(CURVE, CURVE[1:]):
        if t < t1:
            return int(s0 + (s1 - s0) * (t - t0) / (t1 - t0))
    return 100


if __name__ == "__main__":
    sp = int(sys.argv[1]) if len(sys.argv) > 1 else 50
    fan = Fan(start_speed=sp)
    tach = Tacho()
    print(f"Quạt = {sp}% · SoC {soc_temp_c()} °C")
    for _ in range(5):
        time.sleep(1)
        print("RPM:", tach.rpm)
