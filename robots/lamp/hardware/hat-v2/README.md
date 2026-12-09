# HAT v2 (PCB_Lamp_Main_v2)

The lamp's v2 main board: one HAT on the **OrangePi 4 Pro (Allwinner A733 / sun60iw2)** 40-pin header, joined to the OPi by one USB cable. Schematic `SCH_Schematic1_2026-11-18`. This folder is the hardware team's handoff of 3 Dec 2026 (`HAT_v2_dev_handoff`): what changed, the final pin map, faults for the next PCB, test results and reference code tested on the board.

| File | What |
|---|---|
| [pinmap.md](pinmap.md) | **Final pin map**: 40-pin header, gpiochip/line, logic levels, overlays, USB ports |
| [README_vi.md](README_vi.md) | The handoff's own README (Vietnamese) |
| [docs/01_PHAN_CUNG_v1_vs_v2.md](docs/01_PHAN_CUNG_v1_vs_v2.md) | v1 → v2, the test board's rework, PCB faults (Vietnamese; summarised below) |
| [docs/02_PINMAP.md](docs/02_PINMAP.md) | Pin map (Vietnamese original of pinmap.md) |
| [docs/03_CHUC_NANG.md](docs/03_CHUC_NANG.md) | Each function: 12 V, amp, speaker/volume, mic, LED, fan, servo, touch, switch, buttons, SEN63C, camera, UART/I2C, with pins, logic, code and test commands (Vietnamese) |
| [docs/04_SUA_CODE_LELAMP.md](docs/04_SUA_CODE_LELAMP.md) | Changes the old `autonomous-lamp` (lelamp + imager) needs, P0/P1/P2 with a checklist (Vietnamese) |
| [docs/05_KET_QUA_TEST.md](docs/05_KET_QUA_TEST.md) | Test results on the board, open items, thermal stress (Vietnamese; summarised below) |
| [docs/06_WEB_APP_TEST.md](docs/06_WEB_APP_TEST.md) | The hardware test web app (Vietnamese) |
| [docs/07_LAMP_4B27_REPORT.md](docs/07_LAMP_4B27_REPORT.md) | **lamp-4b27 hardware test, 7–8 Dec 2026**: every component, and the root cause of the camera loss (Vietnamese: [07_LAMP_4B27_REPORT_vi.md](docs/07_LAMP_4B27_REPORT_vi.md)) |
| [code/](code/) | Reference drivers, services, configs and the test web app (below) |

The bring-up change log (`archive/` in the handoff) is not copied: it holds outdated information, and `docs/` has what is current.

## v1 → v2

v1 put separate modules together. v2 puts them all on one HAT.

| Block | v1 | HAT v2 | Software |
|---|---|---|---|
| 5 V | separate MP2482 buck | **TPS5450** 12 V → 5 V 5 A on the HAT, feeds the OPi through the header | none |
| 12 V for servos, amp, lamp head | direct | **12V_OUT** through P-MOSFET Q2, switched by ENA_PWR (PD1). Test board: **ENA_PWR hard-wired to 3V3**, always on | PD1 read only |
| Servos | Waveshare Bus Servo Adapter (CH343) | **CH343P on the HAT** (hub port 3), self-switching half duplex (Q4 + 74LVC1G126) | almost none (still `/dev/ttyACM0`) |
| Amp | PAM8610 | **TPA3138D2** with a mute pin, **MUTE_AMP = PB5** | **new**: PB5 must be driven |
| Audio | separate USB DAC / ES8389 onboard codec | **ReSpeaker variant**: ReSpeaker Lite (USB). **Basic variant**: TTUM5686 USB DAC on the HAT + USB mic | new `asound.conf` |
| USB | each device into the OPi | **CH334P** 4-port hub on the HAT | none |
| Touch | 4× TTP223, lines 96–99, active HIGH | **2 pads**, PD3 (99) / PD2 (98), **active LOW** | **must change** |
| Buttons | 1 button on PL9 | PL9 + PL4 = **one 2-position slide switch**; buttons BT_2 (PL12), BT_3 (PL5) | **must change** |
| EC11 encoder | none | on the schematic (PD6/PD7/PL13), **dropped, unused** | none |
| Fan | none | 4-wire 5 V fan: **PWM on PD5 (inverted)** + tacho on PD0 | **new** |
| Air sensor | none | **Sensirion SEN63C** on I2C0 @ 0x6B | **new** |
| WS2812 LED | SPI3 MOSI PE2 | same, plus a 74AHCT1G125 buffer to 5 V | none |
| Camera | USB UVC | same, through the hub and the 24-pin Type-C cable to the head | none |
| Expansion | — | UART7 (PL6/PL7), I2C0 to a connector | optional |

## Rework on the test board

| # | Rework | Why | For software |
|---|---|---|---|
| R1 | **ENA_PWR (PD1) soldered to 3V3** | Switching 12V_OUT on from GPIO resets the OPi (fault 1 below) | 12V_OUT always on; PD1 is **read only**; no `lamp-hat-power` service |
| R2 | **Pin 15 (PK24) bridged to pin 16 (PL5)** | PK24 is a 1.8 V pin (MIPI-CSI bank) and can't take a 3.3 V pull-up | BT_3 reads on **PL5** (chip1/5). **Never claim or drive PK24** |
| R3 | PL9 + PL4 wired to the two ends of a **slide switch** | Mechanical redesign | PL9 is no longer the main button: read it as a switch position |

## What software must change

1. **Touch**: two pads, lines **99 and 98** on gpiochip0, **active LOW** with **pull-up**. Lines 96/97 are no longer touch (fan tacho and ENA_PWR).
2. **PL9 is a slide switch** (paired with PL4), not a button. Button code reads it as a held button and **can shut the lamp down**. Move the main button to **BT_2 (PL12)**.
3. **ENA_PWR (PD1) is hard-wired to 3V3**: read it, **never drive it**. **BT_3 = PL5 (pin 16)**; the next PCB routes it straight to PL5. The test board still has the bridge from PK24 (pin 15): never touch PK24.
4. **Fan PWM is inverted** (duty 100 % = off). A `lamp-fan.service` must run from boot: under 40 °C off, 40 °C → 40 %, **50 °C and over → 100 %**.
5. **Amp** plays only with PB5 = 0. Install `lamp-amp-auto.service`.
6. **ALSA**: move `lamp_speaker` / `lamp_micro*` from `sndi2s4` to card **`Lite`** (ReSpeaker), volume through the `HAT` softvol.
7. **Overlays**: `spi3-cs0-cs1-spidev i2c0 uart7 pwm5`; remove the forbidden ones. Add the packages `gpiod python3-libgpiod`.
8. **Servo**: still `/dev/ttyACM0` (CH343 on the HAT); add the `/dev/lamp_servo` symlink.

The handoff was written for the old `autonomous-lamp` repo (lelamp); [docs/04](docs/04_SUA_CODE_LELAMP.md) lists the file-level changes there. The pins and rules are the same for lampOS: see [lampOS on a v2 board](#lampos-on-a-v2-board-lamp-4b27-7-dec-2026) below.

## Safety rules

- **Never configure PD1 (gpiochip0 line 97) as an output.** It is hard-wired to 3V3: driving it low shorts 3V3 to GND. Only after the next PCB's soft-start fix may a service drive it (`gpioset --mode=signal gpiochip0 97=1`).
- **Never claim or drive PK24 (gpiochip0 line 344, pin 15).** It is a 1.8 V pin tied to BT_3's 3.3 V net.
- Don't run `hat_test.py` together with lampOS/lelamp or `lamp-amp-auto`: they fight over GPIO, SPI and the servo port. `lamp-fan` may run alongside.
- Only one process may hold PB5 (MUTE_AMP).
- Servo EEPROM writes (ID, zero, limits) are permanent. Change an ID with only that servo plugged in.

## Faults to fix in the next PCB

1. **Switching on 12V_OUT resets the OPi** (the reason for R1). Q3 (AO3400A) pulls Q2's (AGM30P05A) gate straight to GND with no series resistor or Miller capacitor, so Q2 opens in a few µs. About 166 µF on the 12 V side then shares charge with about 267 µF on 12V_OUT: the rail drops to about 12 × 166 / 433 ≈ **4.6 V**, below what the TPS5450 needs, so 5 V sags and the OPi resets or hangs, even with no servo or camera. Software can't fix it. Fix: **10 kΩ in series** from Q3's drain to Q2's gate and **100 nF between Q2's gate and drain** (about 2 ms soft start), or a slew-rate-controlled load switch / hot-swap part; bulk input capacitance ≥ 470 µF.
2. **BT_3 on PK24** (the reason for R2). PK20–PK25 are MIPI-CSI2 pins powered by `bldo1` at **1.8 V**, which also feeds PCIe 1.8 V and `twi@2519000`, so it can't be raised to 3.3 V. Route BT_3 to **PL5 (pin 16)**; don't use PK20–PK25 (pins 15, 18) for 3.3 V signals.
3. **Camera fails at USB high speed** (open; on 8 Dec, lamp-4b27 traced it to the lit LED ring's current: [report](docs/07_LAMP_4B27_REPORT.md)). The ZVCAI camera on hub port 1 (through the Type-C cable to the head) logs `device descriptor read/64, error -71`, and the HAT's CH343 drops and reconnects when the camera is plugged in. A full-speed USB mic in the same place works. Suspects: the camera's 5 V at the head sagging at camera start-up, and/or 480 Mbps signal integrity (D+/D− impedance, the 24-pin connector, stubs). To test: external 5 V for the camera, a USB-C cable with twisted pairs, scope the head's 5 V while plugging the camera. Fix: 90 Ω differential D+/D− with no stubs; bulk capacitance and a separate LDO/load switch for the camera at the head.
4. **Speaker hum / hiss.** Suspected ground loop: the ReSpeaker's line out goes single-ended into the TPA3138, but LINN/RINN are not tied to the jack's sleeve. Fix: tie LINN/RINN to the sleeve (the source's GND) through a capacitor, or go truly differential; check the GND path between amp, buck and jack.
5. **Fan runs full speed with no software.** The PWM is inverted (duty 100 % = off), so at boot or unconfigured the fan runs at maximum. Handled by `lamp-fan.service`; for a fan that is off by default, change the PWM line's pull or remove the inverting stage.
6. Other: the TOUCH2 net (PD4) and the encoder (PD6/PD7/PL13) are unused and can go or stay as spares. Left floating, PD4 drops low about 9 times a second (lamp-4b27, 8 Dec), and lampOS 17946 reads it as the reset button: give it a pull-up or remove the net. The head touch is **active LOW**: check the TTP223s run at **3.3 V**, since at 5 V their output level damages the OPi's GPIO.

## Test results (test board, 30 Nov – 2 Dec 2026, ReSpeaker variant)

| Item | Result | Note |
|---|---|---|
| OS / DT | Orange Pi 1.0.6 Bookworm, 5.15.147-sun60iw2, `sun60i-a733-orangepi-4-pro.dtb` | |
| GPIO chips | ✔ gpiochip0 = PA..PK (352), gpiochip1 = PL/PM (64) | line numbers as documented |
| Overlays `spi3 i2c0 uart7 pwm5` | ✔ `/dev/spidev3.0`, `/dev/i2c-0`, `/dev/ttyS7`, `pwmchip0` | |
| CH334 hub | ✔ `1a86:8091`, high speed | |
| CH343 servo port | ✔ `/dev/ttyACM0` (cdc_acm) | |
| STS3215 servos | ✘ no servo answered on the test board | none fitted then; all five answer on lamp-4b27 (below) |
| 12V_OUT | ✔ always on (ENA_PWR hard-wired), PD1 reads 1 | before the rework, switching it from GPIO reset the OPi |
| Amp auto-mute | ✔ unmutes about 20 ms after playback starts, mutes after 2 s of silence | |
| Speaker (ReSpeaker Lite) | ✔ plays, ⚠ **hum/hiss** | suspected ground loop (fault 4) |
| Softvol volume | ✔ `amixer -c Lite sset HAT N%` | |
| USB mic on hub port 2 / head | ✔ Jieli `4c4a:4155`, silence −70 dBFS, speech −20 dBFS | |
| WS2812 LED | ✔ colours, effects, stable | 32-LED ring |
| Fan PWM | ✔ (inverted) 0 % → 0 RPM … 100 % → 4197 RPM | |
| Fan unconfigured | ⚠ runs about 3000–4200 RPM | handled by `lamp-fan` |
| Tacho | ✔ reads RPM | |
| SEN63C | ✔ status 0, full PM/RH/T/CO₂ | |
| Touch 1 / Touch 2 | ✔ active LOW with pull-up | |
| Slide switch PL9/PL4 | ✔ 2 positions | |
| BT_2 (PL12) | ✔ | |
| BT_3 | ✘ on PK24 → ✔ after the bridge to PL5 | |
| Camera | ✘ `-71` at high speed, CH343 drops when the camera is plugged in | hardware fault under investigation (fault 3) |
| UART7 loopback | not run (TX–RX not shorted) | |

Thermal stress (`stress90.sh`, 3 Dec): 8 cores at 90 % for 5 min, fan 100 % (about 5600 RPM), open board, room temperature. Peak: little cores **85.9 °C**, big cores 83.6 °C, GPU 76.3 °C, DDR 74.8 °C, skin 41.4 °C. Clocks held at 1794 / 2002 MHz with no throttling (SoC trip points: 70 °C passive, **90 °C** throttle, 110 °C critical). Only about 4–6 °C of margin: inside the lamp's shell, or with the NPU/GPU busy too, it can reach 90 °C. One minute after the load stopped: 52 °C. Hence the `lamp-fan` curve's 50 °C → 100 %.

## lampOS on a v2 board (lamp-4b27, 7 Dec 2026)

lamp-4b27 is a HAT v2 lamp, ReSpeaker variant (ReSpeaker Lite `2886:0019`, mic and speaker on the ReSpeaker board), with lampOS build 17946. Read without claiming or driving any line. lampOS still uses the v1 layout (`/etc/lampOS/controls/controls-pins.json`), so on v2:

| Pin (v2) | v2 function | lampOS 17946 | Result on v2 |
|---|---|---|---|
| chip0 / 99 (PD3) | Touch 1, active LOW | **primary button** (active low, pull-up), with `LAMP_SHUTDOWN=on` | Touch 1 acts as the main button: holding it 5–15 s asks to turn the lamp off |
| chip0 / 98 (PD2) | Touch 2, active LOW | head pad 4, active **high**, pull-down | inverted: reads touched at rest |
| chip0 / 37 (PB5) | MUTE_AMP, **output** | head pad 1, input, pull-down | lampOS holds the line as an input, so nothing can unmute the HAT's amp; reads touched at rest (R1 pulls it up) |
| chip0 / 96 (PD0) | fan tacho | head pad 2 | the fan's pulses read as touches (lamp-controls had taken 24,889 GPIO events 28 min after boot) |
| chip0 / 97 (PD1) | ENA_PWR, 3V3 | head pad 3, input | reads touched at rest; an input, so no short |
| chip1 / 9 (PL9) | slide switch position 1 | privacy switch, LOW = muted | **backwards**: privacy ON is position 2 (the hardware lead, 9 Dec; [pinmap.md](pinmap.md), slide switch), which lampOS reads as open |
| chip1 / 4, 12, 5 | switch position 2, BT_2, BT_3 | not read | BT_2 and BT_3 do nothing in lampOS. BT_3 is the reset (the hardware lead, 9 Dec; [pinmap.md](pinmap.md)): factory env's `lamp-hatv2-reset` does it until lampOS reads `gpiochip1` |
| chip0 / 100 (PD4) | unused TOUCH2 net | reset button: held 5 s and let go, `lamp-setup-reset` wipes the person's data and starts setup again | the floating net drops low about 9 times a second, and lampOS logs a reset press for each (200 in 3.5 min on 8 Dec, about 5 ms each). **If it ever rests low for 5 s, the lamp wipes itself:** keep lamp-controls off on v2 until it has a v2 pin map |
| PD5 (pwm5) | fan PWM | overlay not enabled (only `spi3-cs0-cs1-spidev i2c0`) | fan runs at full speed |
| UART7 | expansion | overlay not enabled | no `/dev/ttyS7` |
| ReSpeaker Lite, card `Lite` | speaker + mic | lamp-voice opens card `device_cmedia` (the v1 C-Media speaker) | lamp-voice fails at start; no voice, the mic stays closed, the ring (owned by lamp-voice) is dark |
| SEN63C, I2C0 0x6B | air | lamp-air | ✔ reads |
| Servos, CH343 `/dev/ttyACM0` | servo bus | lamp-body | ✔ all five STS3215 answer (12.0–12.1 V); not calibrated, so lamp-body doesn't start |
| Camera, hub port 1 | UVC | lamp-eyes | ✔ enumerated, no `-71` or drop in 28 min |

Inputs by hand on 4b27: the slide switch (PL9/PL4, clean both ways), BT_2 (PL12) and BT_3 (PL5) work on the lampOS image. **The head touch pads work only on the hardware team's test image.** On the lampOS image, touching them changed neither Touch 1 (line 99) nor Touch 2 (line 98) in four runs, even with every lampOS unit stopped and the handoff's own `hat_inputs.py`. The same board booted from the test SD card (Orange Pi OS with `hat-test` and `lamp-fan`, overlays `spi3-cs0-cs1-spidev i2c0 uart7 pwm5`) counted both pads, using the same lines, pull-ups and code. Then the handoff's own steps were run on the lampOS card itself (`setup_hat_test.sh`: `python3-libgpiod` and the overlays `spi3-cs0-cs1-spidev i2c0 uart7 pwm5`, a reboot, every lampOS unit stopped, `hat_test.py` unchanged), on the same kernel (5.15.147-sun60iw2) and Orange Pi OS 1.0.6 as the test card: still no touch on either line. Stopping the fan (PD5 held low, tacho 0) and leaving PD4 with no pull, as the test image does, changed nothing either, so the fan and PD4 are not the cause. The test card then broke, so it could not be booted again. On the lampOS card, a clean boot with every lampOS unit held off, a full power cycle, the LED ring off and each fan state still gave no touch. Lines 98 and 99 are driven high by the head boards, even against the SoC's pull-down, and never go low when a pad is touched. **Verdict: physical**, in the head Type-C cable or the touch boards (they are powered over that cable), not software. Next: check the head cable and the TTP223 boards' supply and outputs with a meter.

## lamp-4b27 on a new test SD (7 Dec 2026, 18:03)

The same board as above (lamp-4b27, ReSpeaker variant), booted from a new test SD from the hardware team (Orange Pi OS 1.0.6, 5.15.147-sun60iw2). `setup_hat_test.sh` was run, then a reboot, then `hat_test.py --port 8080`:

| Item | Result |
|---|---|
| Touch 1 (line 99) / Touch 2 (line 98) | ✔ 32 and 74 touches counted |
| Slide switch PL9 / PL4 | ✔ both positions |
| BT_2 (PL12) | ✔ 9 presses |
| BT_3 (PL5) | not pressed |
| ENA_PWR (PD1) | reads 1 (hard-wired to 3V3) |
| SEN63C | ✔ PM, RH, T and CO₂ |
| Camera, hub port 1 | ✔ high speed (480M), no `-71` error |
| ReSpeaker Lite, CH343 servo port | ✔ enumerated |
| Fan | not checked (tacho read 0 RPM, `lamp-fan` not running) |
| Servos | not checked |

The head pads and the head cable work on this board, so the "physical" verdict above is withdrawn. The record does not say whether the head cable was reseated in between. Next: boot the lampOS card again on this board and read lines 98/99 there.

## lamp-4b27 overnight test (7–8 Dec 2026)

The first HAT v2 lamp, every component tested alone and then together, and the camera loss traced to its cause. Full report: [docs/07_LAMP_4B27_REPORT.md](docs/07_LAMP_4B27_REPORT.md).

- **Every component works on its own:** the fan and tacho, the LED ring, the speaker and amp, the mics, the CPU and cooling, storage, the camera at every size, all five servos under stress, the 12 V supply and the SEN63C.
- **One fault: the lit LED ring breaks the hub's high-speed USB while the camera streams.** The camera's packets arrive corrupted, so pictures are spoiled, and sooner or later the host disables the hub's port: the hub, the camera and the servo adapter all drop off USB. They come back at high speed only after a reset of both USB0 controllers together (27 times of 27; never the EHCI alone).
- **Not the cause:** CPU heat, the Orange Pi's power draw, the speaker, the servos, the 12 V supply and the WS2812 data line. With every load but the ring, the camera ran 30 min clean; with the camera idle, the lit ring never dropped the hub.
- **The cause is the ring's LED current**, however it is spread over the LEDs and whatever the colour. How many pictures survive varies about tenfold with the head's warmth and with the boot. How soon the hub drops follows the frame size: within a minute at 3264x2448 in a lit room. The next step is a scope on the head's 5 V and GND, which the camera shares with the ring through the head cable.
- **A planned reboot at 07:46 took 2 h:** the lamp came back at 09:51; the log doesn't show why.
- **lampOS on v2:** lamp-controls reads the floating PD4 as the reset button, and a 5 s press wipes the lamp (table above). Factory env now gives every v2 lamp a v2 pin map without that line, the privacy slide the right way and BT_3 as the reset, until lampOS has its own (`robots/lamp/hardware/test/tools/hatv2/`, [#9865](https://github.com/autonomous-ai/lampOS/issues/9865)).

## Code

```
code/
├── drivers/                 Reference library per block (each runs alone: sudo python3 <file>)
│   ├── hat_pins.py          Pin map as constants + the FORBIDDEN lines
│   ├── hat_inputs.py        Slide switch PL9/PL4, BT_2/BT_3, Touch 1/2, 12 V read: debounce + events
│   ├── hat_fan.py           Inverted PWM fan + tacho + SoC temperature → speed
│   ├── hat_led.py           WS2812 over SPI3
│   ├── hat_servo.py         Feetech STS3215: scan, goto, torque, set zero, change ID, limits, calibration
│   ├── hat_sen63c.py        SEN63C air sensor (I2C 0x6B)
│   ├── hat_audio.py         ALSA card, volume (hardware / softvol), play, record
│   └── touch_test.py        Head pads only, quiet: prints each touch (python3-libgpiod)
├── touch_sensor/            Head pads with no python3-libgpiod: the kernel GPIO uAPI v2 through ioctl
│   ├── touch_sensor.py      TouchSensor class: debounce, on_touch / on_release callbacks, counts
│   └── run_touch_test.py    sudo python3 run_touch_test.py: prints each touch
├── run_board_tests.sh       sudo bash run_board_tests.sh [step]: quick driver test on the board
├── stress90.sh              bash stress90.sh [seconds]: 90 % CPU, logs temperature/clock/RPM to /tmp/stress90.csv
├── services/                systemd services independent of lelamp/lampOS
│   ├── lamp_amp_auto.py + install_amp_auto.sh   amp on while sound plays, muted after 2 s quiet
│   └── lamp_fan.py + install_fan.sh             fan by temperature (required: the PWM is inverted)
├── config/
│   ├── asound.conf.respeaker   /etc/asound.conf for the ReSpeaker variant (softvol "HAT")
│   ├── asound.conf.basic       /etc/asound.conf for the USB DAC variant (untested)
│   ├── udev-90-lamp-hat.rules  /dev/lamp_servo + the basic variant's audio card ids
│   └── orangepiEnv_overlays.txt  overlays to enable / never enable
└── hat_test/                Web app that tests all HAT hardware (port 8080)
```

The code comments and the test web app's pages are in Vietnamese, as handed over.

`touch_test.py` and `touch_sensor/` were written on the test SD on 7 Dec. Their logged runs started before `setup_hat_test.sh` and the reboot and counted no touch; the touches above were counted by `hat_test.py`. Stop `hat_test.py` before running them, because only one process can hold lines 98/99.
