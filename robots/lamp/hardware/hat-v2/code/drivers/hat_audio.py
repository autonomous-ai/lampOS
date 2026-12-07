#!/usr/bin/env python3
"""
Audio HAT v2: phát loa, chỉnh âm lượng, ghi mic, điều khiển ampli TPA3138 (MUTE_AMP).

Đường âm thanh:
  Bản ReSpeaker : ReSpeaker Lite (USB 2886:0019, ALSA card 'Lite', phát + thu)
                  → line-out 3.5 mm → jack AUDIO1 trên HAT → TPA3138 → loa
  Bản basic     : USB DAC TTUM5686 (hub port 4) → TPA3138 → loa; mic analog CN1 vào DAC;
                  USB mic (hub port 2) cho voice
Ampli: MUTE_AMP = PB5 (gpiochip0 line 37). 1 = mute/shutdown, 0 = chạy. R1 kéo lên → mặc định MUTE.
       Dùng services/lamp_amp_auto.py để tự bỏ mute khi có âm thanh (không cần sửa lelamp).

Âm lượng:
  * ReSpeaker Lite KHÔNG có mixer ALSA → dùng softvol (config/asound.conf.respeaker tạo control
    "HAT Volume"; amixer gọi là simple control "HAT"). Control chỉ xuất hiện sau lần phát đầu tiên.
  * Card có mixer phần cứng (USB DAC, AB17X 'Headset') → amixer thẳng control đó.
  * Service chạy bằng systemd không có HOME → nếu đặt softvol trong ~/.asoundrc phải set HOME=/root.
    Khuyên đặt trong /etc/asound.conf để khỏi phụ thuộc HOME.

Chạy thử:
    python3 hat_audio.py cards
    python3 hat_audio.py vol 70              # đặt âm lượng lamp_speaker 70 %
    python3 hat_audio.py play test.wav
    python3 hat_audio.py rec 5 /tmp/r.wav    # ghi 5 s từ lamp_micro1
"""
import glob
import os
import re
import subprocess
import sys

SPEAKER = "lamp_speaker"   # PCM trong /etc/asound.conf
MIC = "lamp_micro1"
SPEAKER_CARD = "Lite"      # bản basic: 'lamp_dac'
SOFTVOL = "HAT"            # simple control của softvol


def run(cmd):
    p = subprocess.run(cmd, capture_output=True, text=True)
    return p.returncode, p.stdout + p.stderr


def cards():
    """[(index, id, is_usb, can_play, can_capture)]"""
    out = []
    for c in sorted(glob.glob("/proc/asound/card[0-9]*")):
        idx = int(c.rsplit("card", 1)[1])
        cid = open(c + "/id").read().strip()
        out.append((idx, cid, os.path.exists(c + "/usbid"),
                    bool(glob.glob(c + "/pcm*p")), bool(glob.glob(c + "/pcm*c"))))
    return out


def hw_volume_control(card):
    """Tên control âm lượng phần cứng, None nếu card không có (vd. ReSpeaker Lite)."""
    rc, out = run(["amixer", "-c", card, "scontents"])
    if rc != 0:
        return None
    for block in out.split("Simple mixer control ")[1:]:
        name = block.split("\n", 1)[0].rsplit(",", 1)[0].strip("'")
        if name != SOFTVOL and "pvolume" in block:
            return name
    return None


def set_volume(pct, card=SPEAKER_CARD):
    ctl = hw_volume_control(card) or SOFTVOL
    rc, out = run(["amixer", "-c", card, "sset", ctl, f"{int(pct)}%"])
    if rc != 0 and ctl == SOFTVOL:
        raise RuntimeError("Chưa có control softvol — phát 1 lần qua lamp_speaker rồi thử lại")
    run(["alsactl", "store"])  # lưu qua reboot (cần root)
    return ctl


def get_volume(card=SPEAKER_CARD):
    ctl = hw_volume_control(card) or SOFTVOL
    rc, out = run(["amixer", "-c", card, "sget", ctl])
    m = re.search(r"\[(\d+)%\]", out)
    return int(m.group(1)) if m else None


def play(path, device=SPEAKER):
    return run(["aplay", "-q", "-D", device, path])


def record(path, secs=5, device=MIC, rate=16000, channels=1):
    return run(["arecord", "-q", "-D", device, "-f", "S16_LE", "-r", str(rate),
                "-c", str(channels), "-d", str(int(secs)), path])


def is_playing(card):
    """Card đang phát? (cùng cách lamp_amp_auto dùng để bỏ mute ampli)"""
    for f in glob.glob(f"/proc/asound/{card}/pcm*p/sub*/status"):
        try:
            head = open(f).readline()
        except OSError:
            continue
        if head.startswith("state:") and head.split(":", 1)[1].strip() in ("PREPARED", "RUNNING", "DRAINING"):
            return True
    return False


if __name__ == "__main__":
    a = sys.argv[1:] or ["cards"]
    if a[0] == "cards":
        for c in cards():
            print("card%d %-14s usb=%s play=%s capture=%s" % c)
    elif a[0] == "vol":
        if len(a) > 1:
            print("control:", set_volume(int(a[1])))
        print("volume:", get_volume(), "%")
    elif a[0] == "play":
        print(play(a[1]))
    elif a[0] == "rec":
        print(record(a[2] if len(a) > 2 else "/tmp/rec.wav", int(a[1]) if len(a) > 1 else 5))
