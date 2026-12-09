# lamp-4b27, the first HAT v2 lamp: hardware test report (7–8 Dec 2026)

Vietnamese: [07_LAMP_4B27_REPORT_vi.md](07_LAMP_4B27_REPORT_vi.md)

## Verdict

- **Every component works on its own:** the fan and its tacho, the LED ring's writes, the speaker and amp, the mics, the CPU and its cooling, storage, the camera at every size, all five servos under stress, the 12 V supply, the SEN63C and the USB hub.
- **One fault: the lit LED ring breaks the hub's high-speed USB while the camera streams.**
  - With the ring lit, the camera's high-speed packets arrive corrupted (`-71`), and whole pictures fall from 15 a second to between 1 and 14 at white 20 %.
  - Within 11 s to 8 min, the host disables the hub's port (`disabled by hub (EMI?)`). The hub, the camera **and the servo adapter** drop off USB, and the hub comes back only at 12 Mb/s.
  - Resetting both USB0 controllers brought all three back at full speed within about 8 s, 27 times out of 27.
  - It needs the camera's video. With the camera idle or closed, the lit ring never dropped the hub (48 min). With the ring dark, the camera streamed 2.0 h without a drop, with the SoC up to 95 °C, the CPU full, the speaker and the servos. All 28 hub drops of the night began with the ring lit and the camera streaming.
  - **Bigger frames bring the drop sooner.** The test ran the camera at a fixed 20 ms exposure, so when the office lights came on at about 06:50 its frames doubled (about 210 to 450 kB). From then on the hub dropped within a minute at white 20 % (9 trials of 12), against about once every 5–8 min of streaming in the dark.
- **Not the cause:** CPU heat, the Orange Pi's power draw, the speaker, the servos, the 12 V supply, the WS2812 data line, and the USB0 resets.
- **The cause is the ring's LED current.** The damage follows the total current, whatever the colour and however many LEDs carry it. How many pictures get through varies about tenfold for the same ring: 1.1–1.8 whole a second on the 7 Dec boot, 5–14 after the 05:01 reboot, and fewer while the head is warm. The camera and the ring share the head's 5 V and GND through the 24-pin Type-C cable; a scope on them is the next step.
- **What it means for HAT v2 lamps today:** whenever lampOS lights the ring, the pictures are spoiled, and within minutes the hub drops (within a minute when the frames are big), taking the camera and the servo bus with it.
- **The last planned reboot took 2 h** (07:46, `systemctl reboot`). The 05:01 reboot had come back within 2 min; this one left the lamp off the network until 09:51. Its log ends normally at the shutdown, so it hung after that (below).
- **And a lampOS danger on HAT v2:** lamp-controls reads the unused, flickering PD4 as the reset button (200 phantom presses in 3.5 min). A 5 s press wipes the person's data. lamp-controls is held off on 4b27.

## The lamp and the bench

- **lamp-4b27:** HAT v2 (PCB_Lamp_Main_v2), ReSpeaker variant.
  - Main board: Orange Pi 4 Pro (sun60iw2), kernel 5.15.147. Image: lampOS build 17946.
  - lamp-body was held off for every test (a `ConditionPathExists` drop-in). lamp-update, its `.path` unit and lamp-voice were stopped.
- **Bench:** open air, the arm free to move, nobody at the lamp at night. The fan was at full unless a test says otherwise.
- **Measured on the lamp:**
  - SoC thermal zones, CPU clocks, and the fan tacho (line 96, 2 pulses a turn);
  - the servos' 12 V (register 62 on all five, read only);
  - every USB device's speed, read every 0.25 s;
  - the kernel log;
  - uvcvideo's stream counters (debugfs) and its FRAME trace;
  - the camera stream: whole JPEGs a second, plus v4l2-ctl's fps and dropped buffers;
  - the ReSpeaker's mic levels.
- **Not measured: the 5 V rail.** The lamp has no 5 V sensor. The head's 5 V needs a meter or a scope.

## Components

| Component | Test | Result |
|---|---|---|
| Fan (pwm5, inverted; tacho on line 96) | off, 40 %, full, 60 s each | ✔ 0, 1740 and 5640–5970 rpm |
| LED ring (WS2812 on SPI3) | red, green, blue and white at 70 %; white 70 % for 3 min | ✔ every write OK. Colours not seen: nobody was at the lamp |
| Speaker and amp (TPA3138D2, MUTE_AMP on PB5) | Canon in D at 70 % for 2 min | ✔ the amp unmuted while playing, and the mics heard it |
| Mics (ReSpeaker Lite) | 60 s quiet, then the music | ⚠ CHECK: +12 dB over a −37.5 dBFS quiet floor, under the 20 dB pass line. The ReSpeaker's AGC lifts the quiet floor and evens out the levels (ch0 = ch1), so this test can't judge it. Under the full worst case: 18 blocks heard, 0 failed captures |
| CPU and cooling | 8 cores + 2 memory workers for 10 min, fan full | ✔ SoC peak 90.7 °C, 85 °C after 149 s. Clocks held at 1794/2002 MHz: no throttling |
| Storage (`mmcblk1`) | 1 GB direct read, 512 MB written with fsync | ✔ 68.8 MB/s read, 54.3 MB/s write |
| Camera (ZVCAI `01da:5875`, hub port 1) | each MJPG size for 60 s, then 3264x2448 for 10 min | ✔ 15 fps at 3264x2448 (14.98 whole JPEGs a second over 10 min, 0 errors); 20 fps at 2592x1944; 30 fps at 1920x1080 and below |
| Servos (5× STS3215 on the CH343P) | servo-stress for 10 min | ✔ PASS: 47 cycles, peak load 23–38 %, 41–51 °C, 0 s over load, 0 goals missed. 823 missed reads (82 a minute; other lamps: 19–70) |
| 12 V supply | the servos' register 62, every 5 s, all night | ✔ 12.0 V idle, 11.6 V under servo stress, 11.4 V lowest (the full worst case) |
| SEN63C air sensor (I2C0, 0x6B) | one reading | ✔ PM2.5 84.5 µg/m³, 54.4 °C, 22.8 %RH, CO₂ 771 ppm, status 0. The 54.4 °C is the sensor's own reading inside the warm lamp, not the room |
| USB hub (CH334P) and the head camera's link | the camera with each load | ✘ fails with the ring lit (below) |
| Touch pads, slide switch, BT_2, BT_3 | need hands | ✔ by hand on 7 Dec (sections above) |

## The camera loss

### What happens

The same sequence each time:

1. **While the ring is lit, the stream is already broken.**
   - At white 20 %, only 1–2 whole JPEGs came through each second, instead of 15 (on the 7 Dec boot; 5–12 after the 05:01 reboot, below).
   - uvcvideo counts 27–38 frame starts a second: the frames are cut short.
   - The camera sets the error bit in 1–4 payload headers a second, and 2–4 headers a second are invalid.
   - The bus still carries about 8000 packets a second.
2. **Then, after 20 s to 6 min, the hub drops:**
   ```
   usb 5-1.1: Non-zero status (-75) in status completion handler.   babble on the camera's status endpoint
   usb usb5-port1: disabled by hub (EMI?), re-enabling...            the host disables the hub's port (within 3 ms of the -75, in either order)
   usb 5-1: USB disconnect ... 5-1.1 ... 5-1.3                       the hub, the camera, the servo adapter
   usb 5-1: device descriptor read/64, error -110                    high-speed retries time out
   ```
3. **The hub doesn't come back at high speed, even with the ring dark.** Every retry times out (`-110`). Left alone (L2.1), the kernel gives up after 65 s, and the hub comes back at full speed (12 Mb/s) on the OHCI companion. The camera can't stream at that speed.
4. **A USB0 controller reset brings it all back.** Switching `ehci_enable` and `ohci_enable` off and on brings the hub, the camera and the servo adapter back at 480, 480 and 12 Mb/s within about 8 s, 27 times out of 27.
   - VBUS stays on through this: `usb0-vbus` is a fixed regulator.
   - So the reset clears something the kernel's port resets don't, without cutting the hub's power. That is either in the Orange Pi's controller or PHY, or in the hub, which goes 3 s without a host. Test 5 below tells which.
   - The kernel's own port resets and its "power cycle" don't clear it.

### What it is not

| Suspect | Test | Result |
|---|---|---|
| CPU heat | L2.2: CPU at 1 → 8 cores + memory, SoC to 89.8 °C. L2.4: fan off + 2 cores, SoC to 85 °C | clean: 15 fps, 0 errors |
| The Orange Pi's power draw | L2.2: 8 cores + 2 memory workers | clean |
| Speaker | L2.3: Canon in D at 70 % for 5 min | clean |
| Servos and the 12 V bus | L2.3: servo stress for 6 min, 12 V down to 11.6 V | clean |
| The WS2812 data line | A1: SPI data at 100 Hz with the LEDs dark | clean |
| Heat at the drop | L2.5 ×3: ring 20 % from a cool SoC | drops at SoC 48–54 °C |
| **Everything but the ring** | hw-root F: 30 min of the camera at 3264x2448, CPU full (until the 95 °C guard at 14 min), Canon in D at 70 %, servo stress and the mics; the ring dark | **clean**: 15.0 whole JPEGs/s, 0 error bits, 0 invalid headers, no drop. 12 V down to 11.4 V, SoC up to 95.4 °C with throttling |

### What it is: the lit ring

| Ring | Whole JPEGs/s | Error bit /s | Hub drop |
|---|---|---|---|
| dark | 14.9–15.0 | 0 | none in 2.0 h |
| white 20 % (L2.1, L2.5 ×3) | 1.2–1.8 | 1.2–1.3 | after 62, 287, 242 and 340 s |
| white 20 %, 35 %, 50 % + CPU full (L3.1) | 1.5, 1.0, 1.0 | 1.3, 1.9, 3.4 | none in 150 s each |
| white 70 % + CPU full (L3.1) | 0.8 | – | after 21 s |
| white 70 % + CPU full + speaker (L3.2) | 1.0 | – | after 65 s |
| full worst case at 3264x2448, 1280x720, 640x480 (L3.3) | 1.5, 6.1, 6.3 (normal: 15, 30, 30) | – | after 19, 34 and 93 s |

### What of the ring does it (hw-root A1)

Each condition was held for 60 s, with the camera at 3264x2448 and 15 s of dark ring between conditions. "Current" is in LED units: one LED at full white is 1. By the WS2812's typical 12 mA a channel, one unit is about 36 mA; this needs a meter.

| Ring | Current (units) | Whole JPEGs/s | uvc frames/s | Error bit /s | Invalid headers /s |
|---|---|---|---|---|---|
| dark | 0 | 14.9 | 15.0 | 0 | 0 |
| SPI data alone at 100 Hz, LEDs dark | 0 | 14.9 | 15.0 | 0 | 0 |
| 32 LEDs white 1 % | 0.3 | 15.1 | 15.0 | 0 | 0 |
| 32 LEDs white 2 % | 0.6 | 14.6 | 15.2 | 0.03 | 0.05 |
| 1 LED white 70 % | 0.7 | 14.8 | 15.0 | 0 | 0 |
| 32 LEDs white 5 % | 1.6 | 6.8 | 19.1 | 0.43 | 0.71 |
| 4 LEDs white 70 % | 2.8 | 3.0 | 21.2 | 0.57 | 1.15 |
| 32 LEDs white 9 % | 2.9 | 3.4 | 21.7 | 0.68 | 1.28 |
| 32 LEDs white 10 % | 3.2 | 3.0 | 21.9 | 0.58 | 1.27 |
| 8 LEDs white 70 % | 5.6 | 1.5 | 24.9 | 0.78 | 1.73 |
| 32 LEDs white 18 % | 5.8 | 1.8 | 29.9 | 1.22 | 2.11 |
| 32 LEDs white 20 %, sent once | 6.4 | 1.3 | 27.9 | 1.24 | 2.15 |
| 32 LEDs white 20 %, resent at 100 Hz | 6.4 | 1.2 | 28.1 | 1.00 | 2.26 |
| 32 LEDs red 70 % | 7.5 | 1.0 | 27.5 | 1.89 | 2.53 |
| 32 LEDs green 70 % | 7.5 | 1.2 | 28.6 | 1.93 | 2.49 |
| 32 LEDs blue 70 % | 7.5 | 1.2 | 30.1 | 2.86 | 2.97 |
| 16 LEDs white 70 % | 11.2 | 1.1 | 35.1 | 2.11 | 2.68 |
| 32 LEDs white 35 % | 11.2 | 1.0 | 34.5 | 2.54 | 3.57 |
| 32 LEDs white 70 %, sent once | 22.4 | 0.7 | 36.7 | 4.24 | 3.89 |

- **The LEDs' current, not the data line.** The SPI data alone, at 100 Hz with the LEDs dark, is clean. A ring lit once, with no data after, spoils the stream. Resending at 100 Hz changes nothing.
- **The total current, not how many LEDs carry it.** 4 LEDs at 70 % match 32 at 9 % (3.0 and 3.4 whole JPEGs/s); 8 at 70 % match 32 at 18 %; 16 at 70 % match 32 at 35 %. More LEDs switching at once does not make it worse.
- **The colour doesn't matter.** Red, green or blue alone at 70 % equals white at about 20–35 %.
- **It starts low and grows with the current.** Clean at 1 %. The first errors at 2 %. Half the stream lost at 5 %, and four fifths at 10 %. Error bits rise about in step with the current, reaching 4.2 a second at 70 %. No hub drop within 60 s in A1 (four in its repeat, A2, below); on the 7 Dec boot the drops needed minutes at 20 % (L2.5), or extra load.
- **Not the light on the sensor.** Pictures taken with the ring lit show the same dark night scene as with it off: the ring's light doesn't reach the camera's view. But the lit frames are cut into repeated bands with streaks. The data is lost or garbled on its way from the camera. (The room's light acts another way: it makes the frames bigger, and bigger frames bring the hub drop sooner; see hw-drift below.)

| Ring dark (02:15) | Ring at white 20 % (02:31) |
|---|---|
| ![The camera's picture with the ring dark](img/4b27-camera-ring-dark.jpg) | ![The camera's picture with the ring at 20 %: the same dark scene, cut into repeated bands](img/4b27-camera-ring-20.jpg) |

- **Only the HAT hub's tree is hit.** The ReSpeaker (480 Mb/s on the Orange Pi's other USB bus) held 480 Mb/s every second of the night, through every lit ring and every drop.

### The hub drop needs the camera's stream (hw-root E)

| Ring, 5 min each | Camera | Result |
|---|---|---|
| white 20 % | idle (closed) | held: hub and camera at 480 Mb/s throughout |
| white 70 % | idle (closed) | held |
| white 70 % | streaming 640x480 | held, but the stream spoiled: 4.1 whole JPEGs/s of 30, 0.9 error bits and 12.8 invalid headers a second |

- With the camera closed, it sends nothing, and the ring at 70 % left the hub alone for 5 min. With the camera streaming, the same ring dropped the hub within 19–93 s under load (L3.1–L3.3).
- So the ring doesn't knock the hub's own link down. The drop comes through the camera's stream.
- How soon it comes grows with the ring's current, the frame size and the other load. Ring 20 % alone at 3264x2448: after 62–340 s. Every load at once with the ring at 70 %: after 19 s at 3264x2448, 34 s at 1280x720, 93 s at 640x480. Ring 70 % alone at 640x480: not within 5 min.

### What goes wrong on the wire (hw-root B, uvcvideo trace on)

60 s each, camera at 3264x2448 (about 8000 iso packets a second):

| Condition | Iso packets lost | Frames cut short (no end mark) | Camera error bit | Payloads dropped out of sync |
|---|---|---|---|---|
| ring dark | 1 | 0 | 0 | 7494 (the empty packets the camera always sends) |
| ring white 20 % | **2407** (40 a second) | 358 | 67 | 32323 |
| ring white 70 % | **4039** (67 a second) | 582 | 313 | 40333 |
| CPU full, ring dark | 1 | 0 | 0 | 7502 |

- **Every lost packet failed as a transaction error** (`-71`: a CRC error, a bit-stuffing error or no answer). None were host overruns or missed slots: the Orange Pi is not late, and the CPU load changes nothing. The camera's high-speed packets arrive corrupted.
- Each lost packet breaks its frame: the frame is cut short or marked bad, and uvcvideo drops the payloads until the next frame starts. That is why 1–2 whole JPEGs a second come through.
- The camera also sets its own error bit, 1–5 times a second. That can come from a disturbance inside the camera, or from host polls it missed on the same wires. The scope tests below tell them apart.

### A smaller picture doesn't save it (hw-root C)

Each size for 60 s, dark and then with the ring at white 35 %:

| Size | Whole JPEGs/s, dark | Whole JPEGs/s, white 35 % | Error bit /s | Invalid headers /s | Hub |
|---|---|---|---|---|---|
| 3264x2448 (15 fps) | 15.1 | 1.0 (6 %) | 2.29 | 3.2 | held |
| 1920x1080 (30 fps) | 28.7 | 4.7 (16 %) | – | – | **dropped after 50 s** |
| 1280x720 (30 fps) | 30.1 | 5.4 (18 %) | 0.9 | 7.3 | held |
| 640x480 (30 fps) | 29.8 | 5.5 (18 %) | 0.63 | 9.6 | held |

A small frame needs fewer packets, so a few more of them get through whole. But even at 640x480, four in five frames are lost.

### Under the heavy load (hw-root D)

CPU full, the ring at white 70 % (resent every 5 s) and Canon in D at 70 %, for 8 min at most:

| Camera | Result |
|---|---|
| idle (closed) | **held 8 min**, the SoC up to 92.6 °C |
| 640x480 | dropped after 354 s. The 95 °C guard had stopped the CPU 79 s before, so the SoC was at 58 °C at the drop |
| 3264x2448, trace on | dropped after 156 s. 9413 packets lost (`-71`), about 60 a second |

- **The camera idle never dropped:** with E, 18 min with the ring lit and no drop. Streaming, it dropped at both sizes.
- **The last seconds before a drop:** the kernel buffer kept the 3 s before the 3264x2448 drop. Packets were lost at a steady 36–108 a second, with no build-up. Then, within 3 ms, the camera's status transfer failed with babble (`-75`) and the host disabled the hub's port. The order varies (D: the `-75` 0.16 ms first; A2 at 05:06: the port 2 ms first), and one A2 drop (16 LEDs at 70 %) had no `-75` at all. So the `-75` is part of the same event, not its cause.
- So every moment with the ring lit carries a chance of losing the hub, and that chance grows with the ring's current.

### After a drop: how it comes back (hw-root G)

- **Control, the fan's PWM:** a switching load on the HAT's own 5 V (the fan at 40 % for 2 min, ring dark). Clean: 15.0 whole JPEGs/s, 0 errors. A switching load at the HAT end does no harm; only the ring at the head does.
- **G #1:** CPU full, ring 70 % and Canon in D: the hub dropped after 129 s. The ring went dark at once, and then nothing was done for 120 s.
  - The kernel's own retries failed at high speed for 65 s. Then the kernel handed the port to the companion OHCI controller, and the hub and camera came back at full speed (12 Mb/s), too slow for the camera's video.
  - Next, the EHCI alone was switched off and on, with the OHCI left on. The vendor EHCI driver failed to start again (`can't setup: -110`, then `usb_add_hcd failed`). From then on the host had no high-speed controller, and two full USB0 resets left everything at 12 Mb/s.
  - This is a limit of the BSP kernel's driver (5.15.147-sun60iw2), not a hub fault. The run rebooted the lamp, as planned for a camera that doesn't come back, and skipped G #2. After the reboot (05:01, back in 67 s), a fresh EHCI brought the hub and camera back at 480 Mb/s.
- **So the link doesn't heal by itself,** even with the ring dark. It needs a reset of both USB0 controllers together, which brought it back all 18 times it was tried first (9 in hw-night, 9 in hw-root).
- Each controller reset also prints a kernel warning (`_regulator_put`, from `sunxi_rmmod_ohci` and `sunxi_rmmod_ehci`). It was printed on the resets that worked too, so it does no harm.

### The repeat after the reboot (hw-root A2)

A2 ran A1's list again at 05:02–05:28, right after the reboot. Whole JPEGs a second (of 15); for a trial that dropped the hub, until the drop:

| Ring | LED units | A1 (02:51) | A2 (after the reboot) | A2 hub |
|---|---|---|---|---|
| dark | 0 | 14.9 | 15.0 | held |
| SPI data alone, 100 Hz | 0 | 14.9 | 15.1 | held |
| white 1 % | 0.3 | 15.1 | 14.9 | held |
| white 2 % | 0.6 | 14.6 | 14.6 | held |
| 1 LED 70 % | 0.7 | 14.8 | 14.8 | held |
| white 5 % | 1.6 | 6.8 | 14.1 | held |
| 4 LEDs 70 % | 2.8 | 3.0 | 13.0 | held |
| 32 LEDs 9 % | 2.9 | 3.4 | 12.0 | held |
| white 10 % | 3.2 | 3.0 | 11.6 | held |
| 8 LEDs 70 % | 5.6 | 1.5 | 7.8 | **dropped after 21 s** |
| 32 LEDs 18 % | 5.8 | 1.8 | 7.9 | held |
| white 20 %, sent once | 6.4 | 1.3 | 8.4 | **dropped after 39 s** |
| white 20 %, 100 Hz | 6.4 | 1.2 | 8.7 | held |
| red 70 % | 7.5 | 1.0 | 6.6 | held |
| green 70 % | 7.5 | 1.2 | 5.4 | held |
| blue 70 % | 7.5 | 1.2 | 4.9 | held |
| 16 LEDs 70 % | 11.2 | 1.1 | 2.7 | **dropped after 22 s** |
| 32 LEDs 35 % | 11.2 | 1.0 | 2.5 | **dropped after 46 s** |
| white 70 %, sent once | 22.4 | 0.7 | 0.9 | held |

- **The total current still decides.** 4 LEDs at 70 % match 32 at 9 % (13.0 and 12.0); 8 at 70 % match 32 at 18 % (7.8 and 7.9); 16 at 70 % match 32 at 35 % (2.7 and 2.5).
- **Blue was the worst colour both times** (error bits 2.86 against about 1.9 a second in A1; 1.10 against about 0.6 in A2). Blue LEDs need the most voltage, so their drivers would be the first to suffer if the head's 5 V sags. A hint for the scope, not a proof.
- **But after the reboot it took about four times the current to do the same damage.** The first errors moved from 0.6 LED units (white 2 %) to about 2.8. From 1.6 to 6.4 units, the stream kept 8–14 whole JPEGs a second instead of 1–7. At 11 units and more, both runs were spoiled.
- **And the hub dropped more readily:** 4 of A2's 19 trials dropped it within 60 s, 21–46 s in, at 5.6–11.2 units. None of A1's 19 did. So the lost packets and the hub drop are not the same event: fewer packets were lost, yet the drop came sooner.
- **Not what changed:**
  - The trial code was the same.
  - The ring's SPI was at its 6.4 MHz (read back from the device).
  - The amp stayed muted: MUTE_AMP's board pull-up holds it high.
  - The dark trials were clean in both runs.
  - lampOS came up with the reboot. Its two services that touch the ring's control or the HAT's GPIOs, lamp-expression and lamp-controls, were stopped by 05:06, and the trials after that showed the same shift.
- **What did change: the boot.** A1 ran 8 h after the 7 Dec boot, after 9 USB0 resets, each a fresh probe of the vendor's EHCI and OHCI drivers. A2 ran 1–27 min after the 05:01 reboot. The next two tests ask which of these matters.

### Without video, the hub holds (hw-root H)

| Camera | Ring and load | Result |
|---|---|---|
| held open, not streaming (awake; uvcvideo polls its status endpoint) | white 70 %, CPU full, Canon in D, 10 min | **held**; SoC up to 94 °C |
| closed (USB-suspended) | the same, 20 min | **held**; the guard stopped the CPU at 95.2 °C |
| streaming 3264x2448 | white 20 % alone, 8 min at most | dropped after 482 s (6.9 whole JPEGs/s before) |
| streaming 3264x2448 | the same, again | dropped after 112 s (5.7 whole JPEGs/s before) |

- **48 min with the ring lit and the camera not streaming, and no drop** (E, D's idle trial and H). Streaming at white 20 %, the hub dropped seven times tonight, after 39 s to 8 min.
- So the drop needs the camera's video: its large isochronous packets. A powered, awake camera on an idle link survives the ring's current.

### USB0 resets don't weaken the link (hw-extra X)

Straight after hw-root: white 20 % at 100 Hz for 60 s, as in A1 and A2, twice after each batch of USB0 resets (the camera closed for the resets):

| USB0 resets since the 05:01 boot | Whole JPEGs/s | Error bit /s | Invalid headers /s |
|---|---|---|---|
| ring dark | 15.0 | 0 | 0 |
| 6 (after A2's and H's drops) | 6.5, 5.2 | 0.65, 0.88 | 0.86, 0.73 |
| 11 (5 more) | 5.9, 5.7 | 0.53, 0.82 | 0.75, 0.52 |
| 21 (10 more) | 6.9, 5.8 | 0.37, 0.71 | 0.33, 0.60 |
| ring dark, at the end | 15.0 | 0 | 0 |

- **The resets change nothing.** At 21 resets since the boot, more than the 9 before A1, the 20 % ring still let 6 whole JPEGs a second through, against A1's 1.2. No trial dropped the hub.
- All 15 resets brought the camera, hub and servo adapter back at 480, 480 and 12 Mb/s within about 7 s.
- **But not A2's 8.5 either.** White 20 % gave 8.4–8.7 five minutes after the boot, then 5.2–6.9 in every trial from 06:03, after H's 30 min of ring 70 % and CPU full.
- So something other than the resets changed between A1 and A2. The last test (below) shows the head's warmth at work; what held the 7 Dec boot so low stays open.

### Warmth moves the picture damage, the room light moves the drop (hw-drift)

The last test ran hw-root's trial unchanged: white 20 % at 100 Hz for 60 s, with the camera at 3264x2448 and its exposure fixed at 20 ms, as in every stream of the night. Two trials every 10 min, with the camera closed and the ring dark in between (D1):

| Start | Uptime | Whole JPEGs/s, #1 and #2 | Camera error bit /s | Hub |
|---|---|---|---|---|
| 06:31 | 90 min | ring dark: 15.0 | 0 | held |
| 06:33 | 91 min | 8.3, 7.2 | 0.58, 0.68 | held |
| 06:43 | 101 min | 12.0, 9.2 | 0.30, 0.67 | held |
| 06:53 | 111 min | 11.3, 10.4 | –, 0.41 | **dropped 35 s in** (#1) |
| 07:03 | 121 min | 11.8, 11.3 | – | **dropped 61 s in** (#1) and **14 s in** (#2) |
| 07:13 | 131 min | 12.8, 10.3 | 0.05, – | **dropped 16 s in** (#2) |
| 07:23 | 141 min | 13.8, 13.2 | – | **dropped 14 s in** (#1) and **43 s in** (#2) |
| 07:33 | 151 min | 12.4, 12.1 | – | **dropped 21 s in** (#1) and **47 s in** (#2) |
| 07:43 | 161 min | 12.7, 12.0 | –, 0.07 | **dropped 30 s in** (#1) |

A dash: no figure, because the camera was gone at the end of the trial.

- **The pictures got better as the head cooled.** H had left the head warm: after its 30 min of the ring at 70 % (with the CPU at full), white 20 % let only 5–7 whole JPEGs a second through. With the ring dark between the pairs, the first trial climbed from 8.3 at 06:33 to 12–14 from 06:43 on, while the SoC stayed at 52–62 °C. In all 7 complete pairs, the second trial, which follows the first's 60 s of lit ring, was the worse.
- **The office lights came on between 06:45 and 06:53.** With the ring at 20 %, the camera's frames grew from about 208 kB to 445 kB: at a fixed exposure, a lit room gives brighter, busier pictures, which compress less. From 06:53 the trials had the best pictures of the night, yet the hub dropped in 9 of 12, 14–61 s in. In D1's 4 trials before, it never dropped.
- **R and the reboot.** At about 07:46, R set the camera's saturation one step off its default, reset USB0, and rebooted the lamp with `systemctl reboot`, the same way as the 05:01 reboot, which had come back within 2 min. The USB0 reset brought the saturation back to its default, so the reset restarts the camera, as a power-up does. The reboot then took 2 h: the lamp's log ends normally at 07:46:13, and the lamp came back at 09:51 (by its uptime). Whether it hung on the way down or on the way up, and whether someone power-cycled it, isn't recorded.
- D2 didn't run, since the lamp came back after the 08:45 hard stop. It would have run the pair after the reboot; white 20 % at 640x480, and at 3264x2448 with a 5 ms exposure, in the same light; the head warmed by the ring and the pairs as it cooled; and the camera streaming with the ring dark in the lit office.

### The hub drop doesn't follow the spoiled pictures

Every trial of the night with the ring at white 20 % alone and the camera at 3264x2448:

| When | Trials | Minutes lit | Hub drops | One drop per | Whole JPEGs/s, range (median) |
|---|---|---|---|---|---|
| 7 Dec boot, office dark | 7 | 18.8 | 4 | 4.7 min | 1.1–1.8 (1.3) |
| After the 05:01 reboot, office dark | 14 | 22.7 | 3 | 7.6 min | 5.2–12.0 (6.9) |
| Office lights on, from 06:53 | 12 | 8.0 | 9 | 53 s | 10.3–13.8 (12.1) |

- In the dark office, the hub dropped about once every 5–8 min of streaming on both boots, though the pictures were five times better after the reboot.
- With the office lights on, it dropped within a minute, while the pictures were at their best of the night.
- So the ring does two things. Its current corrupts the camera's packets, which spoils pictures; how many depends on the head's warmth, and on something about the 7 Dec boot. And it brings down the hub's port, far sooner when the frames are big.
- The camera sends one packet every microframe (8000 a second, 132 of them empty, in every trial of the night). So at the same frame rate, bigger frames mean longer packets on the wire: about 860 bytes each instead of 400.
- The night's earlier trials point the same way, one trial each: in the full worst case (L3.3) the camera lasted 19 s at 3264x2448, 34 s at 1280x720 and 93 s at 640x480; under hw-root D's heavy load, 156 s at 3264x2448 and 354 s at 640x480.
- What links the frame size to the drop is open. A lit room at 3264x2448 brings the drop within a minute, which makes a quick setup for the scope tests.

## Thermal

- **CPU full (8 cores + 2 memory workers), fan full, 10 min:** from 57.7 °C to 80 °C in 64 s, 85 °C in 149 s and 90 °C in 320 s. Peak 90.7 °C. The clocks held at 1794/2002 MHz: no throttling.
- **Fan off, 2 cores:** from 57 °C to 85 °C in about 4 min (the test stopped there). 416 MHz on the little cores with 1–2 cores loaded is the governor idling the unused cores, not throttling.
- **Everything at once:** with every load but the ring (hw-root F), the SoC sat at 84–91 °C, and the little cores dipped to 1612 MHz now and then. At 14 min it touched 95.4 °C and the guard stopped the CPU load. Run 3 (7 Dec, 40 min of every load) reached 95.1 °C, with the little cores throttled to 1508 MHz.
- **Fan:** 0 rpm off, 1740 rpm at 40 %, 5640–6000 rpm at full.
- **Heat has no effect on the camera.** The SoC at 89.8 °C left the stream clean (L2.2), and drops came at 48 °C from a cool start (L2.5).
- For the enclosure: with the CPU alone at full, the SoC passes 90 °C in about 5 min even with the fan at full.

## Next: hands-on measurements

In this order:

1. **Meter the ring's current** at white 5 %, 20 % and 70 %, in series with its 5 V. This turns the LED units above into amps.
2. **Scope the head.** Measure the camera's 5 V and its GND, each against the HAT's GND, with the ring dark, then at white 20 % and 70 %. Look for a DC shift and for ripple at the LEDs' PWM rate. If a differential probe is at hand, also D+/D− at the camera.
3. **Split the ring's supply.** Feed the ring from a bench 5 V with its own GND return, not through the head cable. Then run the ring at 70 % with the camera at 3264x2448. If the stream stays at 15 whole JPEGs a second, the shared path is confirmed.
4. **The HAT team's own list** (`01_PHAN_CUNG` §3.3): an external 5 V for the camera; a twisted-pair Type-C cable.
5. **Which side latches.** After a drop, with the hub back at 12 Mb/s, unplug and replug the USB cable between the Orange Pi and the HAT, with no host reset. If the hub comes back at 480 Mb/s, the hub or the link holds the fault, and a switch on the hub's power could clear it. If not, the Orange Pi's USB PHY holds it, and only a host reset clears it.
6. **What sets the margin.** The same trial, white 20 % for 60 s, gave 1.1 to 14 whole pictures a second over the night (below). With a thermocouple on the camera's board and one on the ring's, warm the head and cool it (hot air at a low setting, then freeze spray), and reboot a few times. Whatever moves the number adds to the ring's noise, and the scope readings should be taken in both states.
7. **What brings the hub drop.** At 3264x2448 in the lit office, white 20 % drops the hub within a minute; in the dark office, about once in 5–8 min. In the lit office, run it again at 640x480, at 3264x2448 with a 5 ms exposure, and with the lens covered (the trials hw-drift didn't get to). If the small frames hold, it is the frame size, not the room. This setup also gives the scope a drop within a minute.
8. **Why the 07:46 reboot took 2 h.** The lamp came back at 09:51; ask whoever was on site whether it was power-cycled. Its SoC read 58.9 °C 42 s after the boot, about as warm as when it runs, a hint (not proof) that it stayed powered while it hung. Watch the next reboots on the serial console.

## For the next PCB (to confirm with the measurements)

- Keep the ring's 5 V and GND apart from the camera's in the head cable, on their own pins and wires. Or feed the ring from 12 V with a small buck at the head.
- At the head: bulk and ceramic capacitance at the ring, and the camera's 5 V through its own load switch or LDO (the HAT team's plan).
- D+/D− as a 90 Ω pair through the cable and both boards, with a common-mode choke at the hub's port 1.

## For lampOS (the software team)

- **Urgent: on HAT v2, lamp-controls can wipe the lamp by itself.**
  - lampOS 17946 still uses the v1 pin map on HAT v2. After the 05:01 reboot, `lamp-controls` claimed lines 96–100 and 37.
  - In the v1 map, line 100 is the reset button. On HAT v2 it is PD4 (`TOUCH2`, dropped, unused), and it flickers about 9 times a second. In 3.5 min lamp-controls logged 200 `hand: reset pressed` / `reset released`.
  - `lamp-setup-reset` wipes the person's data and starts setup again when the reset button is held for 5 s and let go. If line 100 ever rests on the pressed level for 5 s, a HAT v2 lamp running lampOS wipes itself.
  - lamp-controls also holds line 96 (the fan tacho) and line 37 (the amp's MUTE) as v1 head pads.
  - On 4b27 it was stopped at 05:05 and held off for the rest of the tests. lamp-controls needs a HAT v2 pin map, or must stay off on HAT v2, before a HAT v2 lamp runs lampOS.
- Until the hardware is fixed, a HAT v2 lamp can't use the camera with the ring lit above about 1 %. Within minutes (within a minute when the frames are big) it also loses its servo bus, which sits on the same hub.
- **Recovery a watchdog can use:** switch both USB0 controllers off and on: `ohci_enable=0`, `ehci_enable=0`, wait 3 s, `ehci_enable=1`, wait 1 s, `ohci_enable=1`. The camera, hub and servo adapter are back at full speed within about 8 s of the first step.
  - **Never the EHCI alone:** on this kernel the EHCI then fails to start again, and only a reboot brings it back.
  - **Waiting doesn't work:** after about 65 s the kernel brings the hub back, but only at 12 Mb/s.
  - The reset also takes the servo adapter off USB for those seconds, so lamp-body has to reopen its port.
  - With the ring lit, the drop comes back within minutes (within a minute with big frames), so this only buys time. It doesn't fix the fault.

## How it was run

### Worst-case runs 1–3 (7 Dec)

Every load at once for 40 min:

| Run | Loads | Result |
|---|---|---|
| 1 (21:54) | Servo stress, CPU full (8 cores + 2 memory workers), Canon in D at 70 %, ring white 70 %, fan full | **No crash.** Servos PASS, elbow peak 56 °C. 12 V lowest 11.4–11.5 V. SoC median 78 °C, peak 84 °C, no throttling. **The camera dropped off USB** 3 s after it was opened; it came back within 1 s of the loads stopping. |
| 2 (22:45) | As run 1, plus the camera taking 2 pictures a second, and the mics | **The whole hub dropped 11 s in**, taking the camera and the servo adapter with it. It came back 65 s later, but only at full speed (12 Mb/s). The camera stayed gone. |
| 3 (23:35) | As run 2, with the servos still (12 V read only) | **The hub dropped again 4 min in, so the servos are not needed for the drop.** Before the drop the stream was already bad: about 0.8 whole JPEGs a second. SoC peak 95.1 °C, little cores down to 1508 MHz. 12 V 11.8–11.9 V. |

These left two questions: heat or power, and which load. The overnight runs answer them.

### Overnight (8 Dec)

Four scripts ran on the lamp as systemd units, so they survive a reboot (two reboots: one needed at 05:01, and one planned at 07:46 that took 2 h):

- **hw-night** (00:34–02:50), the components one by one and then together. L0 idle; L1 each component alone; L2 the camera plus one load at a time; L3 combinations, up to the full worst case.
  - The camera streamed at its largest size (3264x2448, 15 fps) through every step unless a step says otherwise.
  - After each drop: the load cut at once, 30 s for the camera to come back by itself, then a USB0 reset.
  - Restarted twice between steps with better measurements: at 01:39 (55 °C cool-downs and uvcvideo counters) and at 02:15 (USB speeds read without the device lock).
  - The run's own figure for L2.1's drop, 127 s, was late. The kernel log shows the drop at 62 s: a USB read stalled on the device lock while the hub retried. This was fixed at 02:15.
- **hw-root** (02:51–06:14), the root-cause tests on the ring, 60 s to 30 min each, with the uvcvideo counters and trace.
  - In order: A1 (the ring list), E (the camera idle), F (every load but the ring, 30 min), B (the trace), C (frame sizes), D (the heavy load to the drop), G (the fan's PWM and the recovery), A2 (A1 again) and H (without video).
  - At 05:01 it rebooted the lamp, as planned for a camera that doesn't come back (after G's EHCI-alone test), and went on at A2.
  - lampOS came up with the reboot. lamp-controls and lamp-expression had been off before; they were stopped again at 05:05 and 05:06, then held off with a `ConditionPathExists` drop-in.
- **hw-extra** (06:14–06:27): does each USB0 reset leave the link weaker? hw-root's own trial code, with its folder switched; no reboot allowed.
- **hw-drift** (06:31–07:46): does the margin slide with uptime, or with the head's warmth, and does a reboot change it? White 20 % twice every 10 min, with the camera closed and the ring dark between (D1). Then a camera control set a step off its default as a marker, a USB0 reset and a planned reboot (R). The lamp came back from the reboot only at 09:51, after the 08:45 hard stop, so D2 didn't run. lamp-body, lamp-controls and lamp-expression stayed held off. At 09:53 a cleanup removed the test units and freed lamp-expression; lamp-body and lamp-controls stay held off.

Guards: SoC ≥ 95 °C stops the CPU load; the fan-off step stops at 85 °C; servo-stress keeps its own 60 °C stop; ring at 70 % at most; volume 70 %; no software installed.
