#!/usr/bin/env python3
"""
lamp-fan — điều khiển quạt HAT v2 theo nhiệt độ SoC (service độc lập, chạy sớm lúc boot).

Đường cong (hat_fan.CURVE): < 40 °C tắt · 40 °C → 40 % · tăng tuyến tính · ≥ 50 °C → 100 %, trễ 3 °C khi giảm.

2 chế độ (mặc định TỰ ĐỘNG mỗi lần boot):
  * TỰ ĐỘNG  : theo đường cong nhiệt độ.
  * BẰNG TAY : echo '{"speed": 60}' > /run/lamp-fan.manual   (rm file đó = về tự động).
               SoC ≥ 85 °C vẫn ép quạt 100 % để an toàn.
Trạng thái: /run/lamp-fan.json  {"t","temp","speed","rpm","mode"}.

Vì PWM quạt bị ĐẢO (chưa cấu hình = quạt chạy tối đa) nên service này phải chạy càng sớm
càng tốt và luôn sống — không đặt trong lelamp. Khi dừng, quạt được để ở mức 100 % (an toàn,
không tắt hẳn khi không còn ai giám sát nhiệt).

Cài: sudo bash install_fan.sh      Log: journalctl -u lamp-fan -f
Thử: sudo python3 lamp_fan.py --once
"""
import argparse
import json
import logging
import os
import signal
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "drivers"))
sys.path.insert(0, "/usr/local/lib/lamp-hat")  # vị trí sau khi cài
from hat_fan import CURVE, Fan, Tacho, soc_temp_c, speed_for_temp  # noqa: E402

log = logging.getLogger("lamp-fan")

# Trạng thái cho chương trình khác đọc (service giữ chân tacho PD0, nơi khác không mở được):
#   {"t": epoch, "temp": °C, "speed": %, "rpm": RPM, "mode": "auto"|"manual"}
STATE_FILE = "/run/lamp-fan.json"

# Chế độ BẰNG TAY: chương trình khác (web app, lelamp) ghi {"speed": 0..100} vào file này.
# Xoá file = về TỰ ĐỘNG. Nằm trong /run (tmpfs) → mỗi lần boot luôn bắt đầu ở TỰ ĐỘNG.
MANUAL_FILE = "/run/lamp-fan.manual"
# An toàn: kể cả ở chế độ tay, SoC ≥ ngưỡng này thì quạt vẫn bị ép 100 %.
MANUAL_FORCE_C = 85.0


def manual_speed():
    """Tốc độ % trong MANUAL_FILE, hoặc None nếu đang tự động / file hỏng."""
    try:
        with open(MANUAL_FILE) as f:
            return max(0, min(100, int(json.load(f)["speed"])))
    except (OSError, ValueError, KeyError, TypeError):
        return None


def _mtime(p):
    try:
        return os.stat(p).st_mtime_ns
    except OSError:
        return None


def _publish(temp, speed, rpm, mode):
    try:
        tmp = STATE_FILE + ".tmp"
        with open(tmp, "w") as f:
            json.dump({"t": time.time(), "temp": temp, "speed": speed, "rpm": rpm, "mode": mode}, f)
        os.replace(tmp, STATE_FILE)
    except OSError:
        pass


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--interval", type=float, default=2.0)
    ap.add_argument("--hyst", type=float, default=3.0, help="°C trễ khi giảm tốc")
    ap.add_argument("--once", action="store_true")
    a = ap.parse_args()
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(name)s: %(message)s", stream=sys.stdout)

    t0 = soc_temp_c()
    fan = Fan(start_speed=speed_for_temp(t0))
    log.info("khởi động: SoC %s °C, đường cong %s", t0, " → ".join(f"{c:g}°C:{s:g}%" for c, s in CURVE))
    try:
        tach = Tacho()
    except Exception as e:  # tacho chỉ để giám sát, không bắt buộc
        log.warning("không mở được tacho: %s", e)
        tach = None

    stop = {"f": False}
    signal.signal(signal.SIGTERM, lambda *_: stop.update(f=True))
    signal.signal(signal.SIGINT, lambda *_: stop.update(f=True))

    cur, stall, mode = None, 0, None
    try:
        while not stop["f"]:
            t = soc_temp_c()
            man = manual_speed()
            new_mode = "auto" if man is None else "manual"
            if new_mode != mode:
                log.info("chế độ: %s", "TỰ ĐỘNG theo nhiệt độ" if man is None else "BẰNG TAY")
                mode = new_mode
            if man is not None:
                want = man
                if t is not None and t >= MANUAL_FORCE_C:
                    want = 100  # an toàn: quá nóng thì bỏ qua chế độ tay
            else:
                want = speed_for_temp(t)
                # trễ khi giảm: lúc nguội dần, tốc độ tính theo (nhiệt + hyst) → giảm chậm, không dao động
                if cur is not None and want < cur and t is not None:
                    want = min(cur, speed_for_temp(t + a.hyst))
            # ghi lại mỗi vòng (không chỉ khi đổi): nếu chương trình khác ghi đè PWM,
            # quạt sẽ về đúng mức trong ≤ interval giây
            fan.set(want)
            if want != cur:
                log.info("SoC %.1f °C → quạt %d %% (%s)", t if t is not None else -1, want, mode)
                cur = want
            if tach and cur >= 30:
                stall = stall + 1 if tach.rpm == 0 else 0
                if stall == 5:
                    log.error("quạt đặt %d %% nhưng tacho = 0 RPM — kẹt hoặc đứt dây?", cur)
            _publish(t, cur, tach.rpm if tach else None, mode)
            if a.once:
                print({"temp": t, "speed": cur, "rpm": tach.rpm if tach else None, "mode": mode})
                break
            # chờ interval, nhưng phản ứng ngay (≤ 0.2 s) khi file chế độ tay đổi
            m0, end = _mtime(MANUAL_FILE), time.monotonic() + a.interval
            while time.monotonic() < end and not stop["f"] and _mtime(MANUAL_FILE) == m0:
                time.sleep(0.2)
    finally:
        if not a.once:
            fan.set(100)
            log.info("thoát — để quạt 100 %")


if __name__ == "__main__":
    main()
