#!/usr/bin/env python3
"""
lamp_amp_auto — tự bỏ mute ampli TPA3138 khi có âm thanh, tự mute khi im lặng.

HAT v2: MUTE_AMP = PB5 = gpiochip0 line 37
        1 → Q1 dẫn → SD#/FAULT# kéo xuống → ampli tắt (mute)
        0 → ampli chạy

Cách phát hiện: đọc trạng thái playback của card ALSA trong
/proc/asound/<card>/pcm*p/sub*/status. Khi bất kỳ substream nào ở trạng thái
PREPARED / RUNNING / DRAINING → coi là đang phát → bỏ mute ngay.
Khi tất cả đóng (closed / SETUP / XRUN…) liên tục quá --hold giây → mute.
Không phụ thuộc chương trình phát (lelamp, aplay, PulseAudio, mpv…).

Chạy:   sudo python3 lamp_amp_auto.py [--card Lite] [--hold 2.0]
Thử:    python3 lamp_amp_auto.py --dry-run   (không đụng GPIO, chỉ in log)

Lưu ý: ampli lấy nguồn từ 12V_OUT → ENA_PWR (PD1) phải đang bật thì mới có tiếng.
Service này là chủ duy nhất của line PB5 — không claim PB5 ở nơi khác
(ENA_PWR đã nối cứng 3V3 nên không cần lamp-hat-power.service; tắt service này khi chạy hat_test.py).
"""
import argparse
import glob
import logging
import os
import signal
import sys
import time

MUTE_CHIP = "gpiochip0"
MUTE_LINE = 37  # PB5
PLAYING_STATES = ("PREPARED", "RUNNING", "DRAINING")
DEFAULT_CARDS = ["Lite"]  # bản ReSpeaker; bản basic: thêm id card USB DAC (vd. lamp_dac)

log = logging.getLogger("amp-auto")


class MutePin:
    """Giữ line PB5; dry_run chỉ log."""

    def __init__(self, dry_run):
        self.dry = dry_run
        self.line = None
        self.muted = None
        if dry_run:
            return
        import gpiod  # python3-libgpiod (v1.6)
        try:
            chip = gpiod.Chip(MUTE_CHIP)
        except Exception:
            chip = gpiod.Chip("/dev/" + MUTE_CHIP)
        self.line = chip.get_line(MUTE_LINE)
        # Mặc định mute ngay khi claim (an toàn, không pop)
        self.line.request(consumer="lamp-amp-auto", type=gpiod.LINE_REQ_DIR_OUT, default_vals=[1])
        self.muted = True

    def set(self, mute):
        if mute == self.muted:
            return
        if self.line:
            self.line.set_value(1 if mute else 0)
        self.muted = mute
        log.info("ampli %s", "MUTE" if mute else "BẬT")

    def release(self):
        self.set(True)
        if self.line:
            self.line.release()


def status_files(cards):
    files = []
    for c in cards:
        # /proc/asound/<id> là symlink tới cardN
        files += glob.glob(f"/proc/asound/{c}/pcm*p/sub*/status")
    return files


def is_playing(files):
    for f in files:
        try:
            with open(f) as fh:
                head = fh.readline()
        except OSError:
            continue
        # "closed" hoặc "state: RUNNING"
        if head.startswith("state:") and head.split(":", 1)[1].strip() in PLAYING_STATES:
            return True
    return False


def _env(key, default):
    """PAI_<key>, or the old LAMP_<key> a unit installed before the rename still sets."""
    return os.environ.get("PAI_" + key) or os.environ.get("LAMP_" + key) or default


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--card", action="append",
                    help="id card ALSA cần theo dõi (lặp lại được). Mặc định: Lite. "
                         "Có thể đặt qua env PAI_AMP_CARDS=Lite,lamp_dac")
    ap.add_argument("--hold", type=float, default=float(_env("AMP_HOLD", 2.0)),
                    help="giây im lặng trước khi mute (mặc định 2.0)")
    ap.add_argument("--poll", type=float, default=0.02, help="chu kỳ kiểm tra, giây (mặc định 0.02)")
    ap.add_argument("--dry-run", action="store_true", help="không điều khiển GPIO, chỉ log")
    a = ap.parse_args()

    cards = a.card or [c for c in _env("AMP_CARDS", "").split(",") if c] or DEFAULT_CARDS
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(name)s: %(message)s", stream=sys.stdout)

    pin = MutePin(a.dry_run)
    stop = {"flag": False}

    def _stop(*_):
        stop["flag"] = True

    signal.signal(signal.SIGTERM, _stop)
    signal.signal(signal.SIGINT, _stop)

    log.info("theo dõi card %s, hold %.1fs%s", cards, a.hold, " (dry-run)" if a.dry_run else "")
    files, last_scan, last_play, warned = [], 0.0, 0.0, False
    try:
        while not stop["flag"]:
            now = time.monotonic()
            if now - last_scan > 2.0 or not files:  # card có thể cắm/rút
                files = status_files(cards)
                last_scan = now
                if not files and not warned:
                    log.warning("chưa thấy card %s — giữ mute", cards)
                    warned = True
                elif files and warned:
                    log.info("đã thấy card: %d substream", len(files))
                    warned = False
            if files and is_playing(files):
                last_play = now
                pin.set(False)
            elif pin.muted is not True and now - last_play >= a.hold:
                pin.set(True)
            time.sleep(a.poll)
    finally:
        pin.release()
        log.info("thoát — ampli đã mute")


if __name__ == "__main__":
    main()
