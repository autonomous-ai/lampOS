#!/usr/bin/env python3
# mics.py — HAT v2: find the lamp's two microphones on every run and listen to each.
# factory-run.sh and hatv2-setup.sh call it (as root), after dac.sh on the basic variant.
#
# lampOS's names: mic 1 (device_micro1) hears the room, mic 2 (device_micro2) is the voice's. Its own
# asound.conf puts mic 1 on v1's C-Media card, which v2 does not have, so mic 1 is deaf until
# hatv2-setup.sh writes the mapping found here (lamp-17f0, 10 Dec 2026).
# - ReSpeaker variant (card Lite): mic 2 is the Lite, mic 1 the onboard codec (sndi2s4).
# - basic variant: mic 2 is the one USB sound card that records and is neither a camera (a video
#   interface on the same USB device) nor the DAC (lamp_dac), whatever its make (so far the Jieli
#   4c4a:4155, device_micro2), on the HAT's USB port 2. Mic 1 is the DAC's input (the analog mic on CN1)
#   when it has one that hears anything, else the onboard codec.
# Every lamp has both (the hardware lead, 11 Dec 2026), so no mic stands in for a missing one: without
# the USB mic the run fails, and says what the kernel saw on port 2.
#
# Each is heard for 2 s, only its level kept. A live mic's samples always move: one that gives no audio
# or a flat line (peak to peak under 4 steps of 65536, twice) is dead. lamp-voice and lamp-ears hold the mics, so
# they are stopped meanwhile and started again.
#
# Prints, for eval: MIC1_CARD, MIC1 (what it is and its level), MIC2_CARD, MIC2.
# Exit 1: a mic missing, more than one that could be mic 2, or a dead one; the reason on stderr.
import array, glob, math, os, shlex, subprocess, sys

ASOUND = os.environ.get("ASOUND", "/proc/asound")
SYSFS = os.environ.get("SYSFS", "/sys/class/sound")
SYSTEMCTL = os.environ.get("SYSTEMCTL", "systemctl")
ONBOARD, DAC, LITE = "sndi2s4", "lamp_dac", "Lite"
SECONDS, RATE, FLAT = 2, 16000, 4


def read(path):
    try:
        with open(path) as f:
            return f.read().strip()
    except OSError:
        return ""


def cards():
    """Every sound card by its id: USB id ("" onboard), name, whether it records and is a camera."""
    out = {}
    for c in sorted(glob.glob(f"{ASOUND}/card[0-9]*")):
        usb = os.path.realpath(f"{SYSFS}/{os.path.basename(c)}/device/..")
        out[read(f"{c}/id")] = {
            "usbid": read(f"{c}/usbid"), "name": read(f"{usb}/product"),
            "records": bool(glob.glob(f"{c}/pcm*c")),
            "camera": any(read(i) == "0e" for i in glob.glob(f"{usb}/*/bInterfaceClass"))}
    return out


def listen(card):
    """(level in dBFS, None), or (None, why it is dead)."""
    why = "no audio"
    for _ in range(2):
        p = subprocess.run(["arecord", "-q", "-D", f"plughw:CARD={card},DEV=0", "-f", "S16_LE", "-c", "1",
                            "-r", str(RATE), "-d", str(SECONDS), "-t", "raw"], capture_output=True, timeout=20)
        a = array.array("h", p.stdout[:len(p.stdout) // 2 * 2])[RATE // 2:]    # its first 0.5 s settles
        if len(a) < RATE:
            why = "no audio: " + (p.stderr.decode(errors="replace").strip().splitlines() or ["too short"])[-1]
        elif max(a) - min(a) < FLAT:
            why = "a flat line"
        else:
            mean = sum(a) / len(a)
            return 10 * math.log10(sum((x - mean) ** 2 for x in a) / len(a) / 32768 ** 2), None
    return None, why


def port_2(hub, log):
    """What the kernel's log says of the HAT hub's port 2, where the USB mic goes."""
    seen = [line for line in log.splitlines() if f"usb {hub}.2:" in line]
    if any("low-speed" in line for line in seen):
        # lamp-776b, 11 Dec 2026. The mic is full-speed: low-speed is its two data wires crossed.
        return "a device there connects as low-speed and fails: D+ and D- of the mic's cable are likely swapped"
    if any("error" in line or "not accepting" in line for line in seen):
        return "a device there fails to connect: check the mic's cable"
    return "nothing seen there since the lamp started" if not seen else "what was there is gone or is no mic"


def no_usb_mic():
    for d in glob.glob("/sys/bus/usb/devices/*"):
        if (read(f"{d}/idVendor"), read(f"{d}/idProduct")) == ("1a86", "8091"):    # the HAT's hub
            log = subprocess.run(["dmesg"], capture_output=True, text=True, errors="replace").stdout
            return port_2(os.path.basename(d), log)
    return "the HAT's USB hub is not there"


def pick(found, hear=listen, why_none=no_usb_mic):
    """((mic 1's card, what it is), (mic 2's card, what it is)), or SystemExit with the reason."""
    def label(card):
        c = found[card]
        return f"{c['name'] or card} {c['usbid']}".strip() if c["usbid"] else f"the onboard codec {card}"

    def heard(mic, card):
        level, why = hear(card)
        if why:
            raise SystemExit(f"{mic} ({label(card)}) is dead: {why}")
        return f"{label(card)}, card {card}, {level:.0f} dBFS"

    if LITE in found:
        two = LITE
    else:
        usb = [k for k, c in found.items() if c["usbid"] and c["records"] and not c["camera"] and k != DAC]
        if len(usb) > 1:
            raise SystemExit("more than one USB mic that could be mic 2 (voice): " + ", ".join(map(label, usb)))
        dac_in = DAC in found and found[DAC]["records"]
        if not usb:
            raise SystemExit(f"no mic 2 (voice): no USB mic on the HAT's port 2 ({why_none()})")
        two = usb[0]
    said2 = heard("mic 2 (voice)", two)
    if LITE not in found and dac_in and hear(DAC)[1] is None:
        one = DAC
    elif ONBOARD in found:
        one = ONBOARD
    else:
        raise SystemExit(f"no mic 1 (room): no card {ONBOARD}")
    return (one, heard("mic 1 (room)", one)), (two, said2)


def main():
    held = [u for u in ("lamp-voice", "lamp-ears")
            if subprocess.run([SYSTEMCTL, "is-active", "--quiet", u]).returncode == 0]
    for u in held:
        subprocess.run([SYSTEMCTL, "stop", u], check=False)
    try:
        one, two = pick(cards())
    finally:
        for u in reversed(held):
            subprocess.run([SYSTEMCTL, "start", u], check=False)
    for key, value in (("MIC1_CARD", one[0]), ("MIC1", one[1]), ("MIC2_CARD", two[0]), ("MIC2", two[1])):
        print(f"{key}={shlex.quote(value)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
