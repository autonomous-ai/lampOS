# HAT v2 pin map

Final pin map of the HAT v2 (`PCB_Lamp_Main_v2`) after the rework of 2 Dec 2026, on the **OrangePi 4 Pro (Allwinner A733 / sun60iw2)**, Orange Pi OS 1.0.6 Bookworm, kernel 5.15.147. The constants are in [`code/drivers/hat_pins.py`](code/drivers/hat_pins.py). Vietnamese original: [`docs/02_PINMAP.md`](docs/02_PINMAP.md).

## GPIO line numbers

| gpiochip | Ports | Line | Example |
|---|---|---|---|
| `gpiochip0` (`2000000.pinctrl`, 352 lines) | PA … PK | `bank × 32 + n` (PA=0, PB=32, PC=64, PD=96, PE=128 … PK=320) | PD3 = 96+3 = **99**, PB5 = 32+5 = **37** |
| `gpiochip1` (`7025000.pinctrl`, 64 lines) | PL, PM | `n`, the pin's number in its port | PL9 = **9**, PL5 = **5** |

In the kernel's global numbering (`/sys/kernel/debug/gpio`) gpiochip1 starts at 352, so PL9 shows as `gpio-361`.

> The **pin** numbers below are the real pins of the OrangePi 40-pin header. The HAT schematic's H2 symbol numbers odd and even the other way round (the header is soldered on the HAT's underside): don't read pin numbers off the schematic.

## 40-pin header: the pins the HAT uses

| Pin | Port | chip / line | HAT net | Direction | Level / logic | Function |
|---|---|---|---|---|---|---|
| 1, 17 | — | — | 3V3 | power | | 3V3 for the HAT |
| 2, 4 | — | — | 5V | power **into the OPi** | | The HAT's TPS5450 feeds the OPi 5 V through the header (don't also plug in the OPi's USB-C supply) |
| 3 | PB3 | — (I2C0 SDA) | SDA | I2C | 4.7k pull-up on the HAT | SEN63C @ 0x6B |
| 5 | PB2 | — (I2C0 SCL) | SCL | I2C | 4.7k pull-up | SEN63C |
| 7 | PL4 | chip1 / **4** | BT_MUTE | in | LOW = switch in **position 2** | Slide switch, end 2: **privacy ON** |
| 8 | PL6 | — (UART7 TX) | TXD7 | UART | 3.3 V | `/dev/ttyS7` to a connector |
| 10 | PL7 | — (UART7 RX) | RXD7 | UART | 3.3 V | `/dev/ttyS7` |
| 11 | PL9 | chip1 / **9** | SW_MODE | in | LOW = switch in **position 1** | Slide switch, end 1: privacy off |
| 12 | PL8 | — | PIN12 | — | | spare, unused |
| 13 | PL12 | chip1 / **12** | BT_2 | in | 10k pull-up, LOW = pressed | Button 2: the main button |
| 15 | PK24 | chip0 / 344 | (old BT_3) | **DO NOT USE** | **1.8 V** pin | Bridged to pin 16 on the test board. **Never claim it or drive it** |
| 16 | PL5 | chip1 / **5** | BT_3 (wire bridge) | in | R18 3.3 V pull-up, LOW = pressed | Button 3: **reset** (held 5 s and let go: factory reset) |
| 19 | PE2 | spidev3.0 MOSI | LED_W2812 | out | through a 74AHCT1G125 to 5 V | WS2812 LED ring |
| 27 | PB5 | chip0 / **37** | MUTE_AMP | **out** | **1 = amp muted**, 0 = playing; R1 pulls it up, so the amp is muted by default | TPA3138 SD#/FAULT# through Q1 |
| 28 | PB4 | — | SCK | — | | spare, unused |
| 29 | PD0 | chip0 / **96** | FAN_TACHO | in | open collector, 10k pull-up, 2 pulses per turn | Fan tachometer |
| 31 | PD1 | chip0 / **97** | ENA_PWR | **read only** | **hard-wired to 3V3**, always 1 | 12V_OUT always on. **Never set it as an output** |
| 32 | PD5 | pwm0 channel 5 | FAN_PWM | PWM | 25 kHz, **inverted** (duty 100 % = off) | 4-wire 5 V fan |
| 33 | PD2 | chip0 / **98** | TOUCH3 → "**Touch 2**" | in | **internal pull-up**, LOW = touched | Touch pad 2 |
| 35 | PD3 | chip0 / **99** | TOUCH1 → "**Touch 1**" | in | **internal pull-up**, LOW = touched | Touch pad 1 |
| 37 | PD4 | chip0 / 100 | TOUCH2 | — | | **dropped, unused** |
| 36, 38 | PD6, PD7 | chip0 / 102, 103 | ENC OUTA/OUTB | — | | EC11 encoder: **dropped, unused** |
| 40 | PL13 | chip1 / 13 | ENC SW | — | | **dropped, unused** |
| 6, 9, 14, 20, 25, 30, 34, 39 | — | — | GND | | | |

Slide switch (PL9 + PL4, middle pin to GND, 10k pull-ups on the HAT):

| PL9 | PL4 | Meaning |
|---|---|---|
| 0 | 1 | **position 1**: privacy off (microphones on) |
| 1 | 0 | **position 2**: **privacy ON** (microphones off) |
| 1 | 1 | between positions (keep the last one) |
| 0 | 0 | fault (short) |

**Privacy** (the hardware lead's decision, 9 Dec 2026, read on a v2 lamp): position 2 is privacy ON. In lampOS's pins file that is `"privacy": {"chip":"/dev/gpiochip1","line":9,"active_low":false,"pull":"up"}`, PL9 HIGH = muted, so a lost contact or a slide between positions reads muted too. v1's section (`"active_low": true`, PL9 LOW = muted) reads this switch backwards: muted at position 1.

**Reset** (the hardware lead's decision, 9 Dec 2026): BT_3 is the reset button. Held 5 s and let go on a set-up lamp, it asks a factory reset, as v1's reset does under lampOS; shorter presses do nothing. lampOS can't read a button on `gpiochip1` yet ([#9865](https://github.com/autonomous-ai/lampOS/issues/9865)), so until it does, factory env installs `lamp-hatv2-reset` on every v2 lamp (`robots/lamp/hardware/test/tools/hatv2/` on `hw-first/kit-hat-v2`). It reads BT_3 and runs lampOS's own reset (`lamp-setup reset-now`), and a button read pressed through its first second resets nothing until it starts again. BT_2 is the main button.

## Overlays (`/boot/orangepiEnv.txt`)

```
overlays=spi3-cs0-cs1-spidev i2c0 uart7 pwm5
```

| Overlay | Gives | For |
|---|---|---|
| `spi3-cs0-cs1-spidev` | `/dev/spidev3.0` | WS2812 ring (MOSI PE2, pin 19) |
| `i2c0` | twi0 on PB2/PB3 | SEN63C @ 0x6B (pins 3/5) |
| `uart7` | `/dev/ttyS7` | PL6/PL7 (pins 8/10) to a connector |
| `pwm5` | pwm0 channel 5 | FAN_PWM PD5 (pin 32) |

**Never enable** (they take HAT pins): `i2c1` (PB5 = MUTE_AMP), `uart8` (PL9 = switch), `uart2` (PB0–PB3 = I2C0), `spwm2` (PL4 = switch), `pwm0` (PD0 = fan tacho), `pwm2/3/4` (PD2–PD4 = touch), `pwm6/7` (PD6/PD7, old encoder), `i2c2/i2c3` (PE1–PE4 = SPI3 LED). The list is in [`code/config/orangepiEnv_overlays.txt`](code/config/orangepiEnv_overlays.txt); [`code/hat_test/setup_hat_test.sh`](code/hat_test/setup_hat_test.sh) adds the needed overlays and removes the forbidden ones.

## USB (one cable from the OPi to the HAT's CH334P hub, `1a86:8091`)

| Hub port | Device | VID:PID | Linux |
|---|---|---|---|
| 1 | Lamp head over the 24-pin Type-C cable: **UVC camera** | ZVCAI USB_Camera (`01da:5875`) | `/dev/video0` |
| 2 | USB mic (voice) | e.g. Jieli `4c4a:4155` | ALSA card `Device` |
| 3 | **CH343P** → servo bus | `1a86:55d3` | `/dev/ttyACM0` (`cdc_acm`), symlink `/dev/lamp_servo` |
| 4 | USB DAC TTUM5686 (**basic** variant only) | not known yet | card `lamp_dac` (udev) |
| — | **ReSpeaker Lite** (ReSpeaker variant, on an OPi USB port) | `2886:0019` | ALSA card `Lite` |

The hub runs at USB 2.0 high speed: the camera, mic, servo and DAC share one port's 480 Mbps.
