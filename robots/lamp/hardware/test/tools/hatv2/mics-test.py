#!/usr/bin/env python3
# Host test for mics.py's choice of the two mics, on stand-in cards: no lamp.
#   python3 mics-test.py
import importlib.util, os, sys

spec = importlib.util.spec_from_file_location("mics", os.path.join(os.path.dirname(os.path.abspath(__file__)), "mics.py"))
m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)


def card(usbid="", name="", records=True, camera=False):
    return {"usbid": usbid, "name": name, "records": records, "camera": camera}


HDMI, CODEC = {"allwinnerhdmi": card()}, {"sndi2s4": card()}
CAM, JIELI = {"USBCamera": card("01da:5875", "USB_Camera", camera=True)}, {"device_micro2": card("4c4a:4155", "USB Composite Device")}
OTHER, DAC, DAC_IN = {"Device": card("1234:5678", "Any Mic")}, {"lamp_dac": card("001f:0b23", "AB17X", records=False)}, {"lamp_dac": card("001f:0b23", "AB17X")}
LITE = {"Lite": card("2886:0019", "ReSpeaker Lite")}


def got(found, dead=()):
    try:
        one, two = m.pick(found, lambda c: (None, "a flat line") if c in dead else (-40.0, None), lambda: "why")
        return one[0], two[0]
    except SystemExit as e:
        return str(e)


ok = True
for name, have, want in (
        ("17f0: onboard and the USB mic", got({**HDMI, **CODEC, **DAC, **CAM, **JIELI}), ("sndi2s4", "device_micro2")),
        ("a USB mic of any make", got({**CODEC, **DAC, **OTHER}), ("sndi2s4", "Device")),
        ("a mic on the DAC's input", got({**CODEC, **DAC_IN, **JIELI}), ("lamp_dac", "device_micro2")),
        ("nothing on the DAC's input", got({**CODEC, **DAC_IN, **JIELI}, {"lamp_dac"}), ("sndi2s4", "device_micro2")),
        ("no USB mic, though the DAC has an input", got({**CODEC, **DAC_IN, **CAM}), "no mic 2 (voice): no USB mic on the HAT's port 2 (why)"),
        ("ReSpeaker", got({**CODEC, **LITE, **CAM}), ("sndi2s4", "Lite")),
        ("ReSpeaker beside a USB mic", got({**CODEC, **LITE, **JIELI}), ("sndi2s4", "Lite")),
        ("no voice mic", got({**CODEC, **DAC, **CAM}), "no mic 2 (voice): no USB mic on the HAT's port 2 (why)"),
        ("port 2: 776b's crossed data wires", m.port_2("1-1", "[1] usb 1-1.2: new low-speed USB device number 5 using xhci-hcd\n"
                                                              "[1] usb 1-1.2: device descriptor read/64, error -32"), "a device there connects as low-speed"),
        ("port 2: a bad cable", m.port_2("5-1", "usb 5-1.2: new full-speed USB device number 5\nusb 5-1.2: device descriptor read/64, error -71"), "a device there fails"),
        ("port 2: nothing", m.port_2("1-1", "usb 1-1.1: new high-speed USB device number 3\nusb 3-1.2: device descriptor read/64, error -71"), "nothing seen there"),
        ("port 2: unplugged since", m.port_2("1-1", "usb 1-1.2: new full-speed USB device number 5\nusb 1-1.2: USB disconnect, device number 5"), "what was there is gone"),
        ("two USB mics", got({**CODEC, **DAC, **JIELI, **OTHER}), "more than one"),
        ("no room mic", got({**DAC, **JIELI}), "no mic 1"),
        ("a dead voice mic", got({**CODEC, **DAC, **JIELI}, {"device_micro2"}), "mic 2 (voice) (USB Composite Device 4c4a:4155) is dead"),
        ("a dead room mic", got({**CODEC, **DAC, **JIELI}, {"sndi2s4"}), "mic 1 (room) (the onboard codec sndi2s4) is dead")):
    good = have == want if isinstance(want, tuple) else str(have).startswith(want)
    ok &= good
    print(f"{'ok  ' if good else 'FAIL'} {name}{'' if good else f': {have}'}")
print("PASS" if ok else "FAILED")
sys.exit(0 if ok else 1)
