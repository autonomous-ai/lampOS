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
#   4c4a:4155, device_micro2). Without one it is the DAC's own input. Mic 1 is the DAC's input (the
#   analog mic on CN1) when it has one that hears anything and mic 2 is not on it, else the onboard codec.
# - basic variant with an analog mic on the onboard codec and no USB mic (lamp-776b, 10 Dec 2026): both
#   mics are the codec, set to its analog input at PGA 10, and hatv2-setup.sh shares it between them.
#   Only where /home/orangepi/ANALOG_MIC_OK says the lamp is built so: a USB mic that is loose or dead
#   looks just the same, and the lamp would pass with its voice on the room's mic. Without that file the
#   run fails and says what the codec hears. A codec input with nothing plugged in hisses too (776b:
#   -79 dBFS, and -55 in a quiet room once its mic was in), so it must hear ANALOG_FLOOR or more.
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
ANALOG_OK = os.environ.get("ANALOG_OK", "/home/orangepi/ANALOG_MIC_OK")
ANALOG_FLOOR = -70    # dBFS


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


def analog_input():
    """The onboard codec on its analog input at PGA 10, as lamp-776b's mic was heard (10 Dec 2026)."""
    for control, value in (("ADC MUX", "AMIC"), ("ADCL PGA", "10"), ("ADCR PGA", "10")):
        subprocess.run(["amixer", "-q", "-c", ONBOARD, "sset", control, value], check=False, capture_output=True)


def pick(found, hear=listen, analog_ok=False, analog=analog_input, dac_lost=False):
    """((mic 1's card, what it is), (mic 2's card, what it is)), or SystemExit with the reason.
    analog_ok: the lamp is built with no USB mic. dac_lost: the DAC had an input before it dropped off USB."""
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
        if not usb and not dac_in:
            none = "no mic 2 (voice): no USB mic, and the DAC " + (
                "lost its input when it dropped off USB" if dac_lost else "has no input")
            if ONBOARD not in found:
                raise SystemExit(none)
            analog()
            level, why = hear(ONBOARD)
            what = "the onboard codec's analog input: " + (why or f"{level:.0f} dBFS")
            if why or level < ANALOG_FLOOR:
                raise SystemExit(f"{none}; nothing heard on {what}")
            if not analog_ok:
                raise SystemExit(f"{none}; a mic is heard on {what}. Built with no USB mic? touch {ANALOG_OK} and run again")
            said = f"analog on the onboard codec, no USB mic, card {ONBOARD}, {level:.0f} dBFS"
            return (ONBOARD, said), (ONBOARD, said)
        two = usb[0] if usb else DAC
    said2 = heard("mic 2 (voice)", two)
    if LITE not in found and two != DAC and dac_in and hear(DAC)[1] is None:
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
    levels = ["alsactl", "-f", "/run/mics-codec.state"]     # a failed run leaves the codec as it was
    subprocess.run(levels + ["store", ONBOARD], check=False, capture_output=True)
    try:
        one, two = pick(cards(), analog_ok=os.path.exists(ANALOG_OK), dac_lost=os.environ.get("DAC_LOST") == "yes")
    except SystemExit:
        subprocess.run(levels + ["restore", ONBOARD], check=False, capture_output=True)
        raise
    finally:
        for u in reversed(held):
            subprocess.run([SYSTEMCTL, "start", u], check=False)
    for key, value in (("MIC1_CARD", one[0]), ("MIC1", one[1]), ("MIC2_CARD", two[0]), ("MIC2", two[1])):
        print(f"{key}={shlex.quote(value)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
