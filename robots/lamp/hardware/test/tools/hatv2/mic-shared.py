#!/usr/bin/env python3
# mic-shared.py CARD ASOUND_CONF — HAT v2 with one mic: lampOS's mic 1 and mic 2 both on CARD.
# hatv2-setup.sh calls it. lamp-ears holds device_micro1 and lamp-voice device_micro2, and a sound
# card opens once, so both go through a dsnoop, in the sizes lampOS's capture takes (a period of
# 160 frames, a buffer of 640; lampOS/crates/audio/src/capture.rs).
import re, sys

card, path = sys.argv[1:3]
text = open(path).read()
for mic in ("device_micro1", "device_micro2"):
    new = "pcm.%s {\n    type plug\n    slave.pcm \"mic_shared\"\n    route_policy average\n}" % mic
    text, n = re.subn(r"(?ms)^pcm\.%s \{.*?^\}" % mic, new, text)
    if n != 1:
        sys.exit("%s: %d blocks of pcm.%s, not one" % (path, n, mic))
text += """pcm.mic_shared {
    type dsnoop
    ipc_key 776200
    ipc_perm 0666
    slave {
        pcm "hw:CARD=%s,DEV=0"
        format S16_LE
        rate 16000
        channels 2
        period_size 160
        buffer_size 640
    }
}
""" % card
with open(path, "w") as f:
    f.write(text)
