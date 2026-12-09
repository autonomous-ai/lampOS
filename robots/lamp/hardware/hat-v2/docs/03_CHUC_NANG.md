# 03 — Từng chức năng: phần cứng, chân, cách điều khiển, code

Mỗi mục gồm các phần sau:
- **Phần cứng**: linh kiện dùng.
- **Chân**: pin, port, line.
- **Logic**: mức điện nào nghĩa là gì.
- **Code**: file driver trong `code/drivers/`, đoạn code dùng, lệnh chạy thử.
- **Lưu ý**.
- **Đã test**.

Tất cả driver chạy bằng root (`sudo`), Python 3 của Debian Bookworm. Gói apt cần cài:
```
sudo apt install gpiod python3-libgpiod python3-spidev python3-serial i2c-tools alsa-utils v4l-utils usbutils
```
libgpiod trên Bookworm là **v1.6**: API `gpiod.Chip(...).get_line(n).request(...)`, không phải API v2.

---

## 3.1 Nguồn 12V_OUT (ENA_PWR)

| | |
|---|---|
| Phần cứng | P‑MOSFET Q2 (AGM30P05A) do Q3 điều khiển. 12V_OUT cấp cho servo, ampli TPA3138 và VBUS lên đầu đèn |
| Chân | PD1, pin 31, gpiochip0 line **97** |
| Trạng thái board test | **ENA_PWR hàn cứng 3V3 → 12V_OUT luôn bật** |
| Logic đọc | 1 = 12V_OUT đang bật |
| Code | `hat_inputs.py` → `HatInputs.power_12v()`, sự kiện `("12V", True/False)` |

**⚠️ Cấm cấu hình PD1 làm output.** Nếu xuất mức 0, chân SoC sẽ chập 3V3 xuống GND.
Chỉ khi PCB sau đã sửa soft‑start (01 mục 3.1) mới quay lại dùng service:
`ExecStart=/usr/bin/gpioset --mode=signal gpiochip0 97=1`.

---

## 3.2 Ampli TPA3138 (MUTE_AMP), tự bật khi có âm thanh

| | |
|---|---|
| Phần cứng | TPA3138D2. Chân SD#/FAULT# bị Q1 kéo xuống khi MUTE_AMP = 1. R1 kéo MUTE_AMP lên 3V3 |
| Chân | PB5, pin 27, gpiochip0 line **37**, **output** |
| Logic | **1 = mute/shutdown**, 0 = ampli chạy. Khi line không được giữ (boot, service chết) thì ampli mute |
| Code | `code/services/lamp_amp_auto.py` + `install_amp_auto.sh` → `lamp-amp-auto.service` |

**Cách hoạt động:**
- Service đọc `/proc/asound/<card>/pcm*p/sub*/status` mỗi 20 ms.
- Có substream ở `PREPARED`, `RUNNING` hoặc `DRAINING` thì ghi PB5 = 0 (bật ampli).
- Im lặng liên tục 2 s thì ghi PB5 = 1 (mute).
- Không phụ thuộc chương trình phát, nên **không cần sửa lelamp**.

```bash
sudo bash code/services/install_amp_auto.sh        # LAMP_AMP_CARDS=Lite (bản basic: Lite,lamp_dac)
journalctl -u lamp-amp-auto -f
python3 code/services/lamp_amp_auto.py --dry-run   # chỉ log, không đụng GPIO
```

Điều khiển tay khi debug:
```python
import gpiod
ln = gpiod.Chip("gpiochip0").get_line(37)
ln.request(consumer="dbg", type=gpiod.LINE_REQ_DIR_OUT, default_vals=[1])
ln.set_value(0)   # ampli chạy
ln.set_value(1)   # mute
```

**Lưu ý:**
- Chỉ **một** tiến trình được giữ PB5. Dừng `lamp-amp-auto` trước khi chạy `hat_test.py`, vì web app có AmpAuto riêng.
- Nếu PulseAudio giữ sink mở liên tục thì card luôn ở `RUNNING`, và ampli không bao giờ mute. Cần `module-suspend-on-idle`, hoặc để lelamp dùng ALSA trực tiếp.

**Đã test:**
- ✔ Bắt đầu phát → bỏ mute sau khoảng 20 ms. Dừng phát → mute sau đúng 2 s.

---

## 3.3 Loa và âm lượng

| | ReSpeaker (board test) | Basic |
|---|---|---|
| Thiết bị phát | ReSpeaker Lite, card `Lite` | USB DAC TTUM5686 (hub port 4), card `lamp_dac` (udev) |
| Đường tín hiệu | line‑out 3.5 mm → jack AUDIO1 → TPA3138 → loa | DAC → TPA3138 → loa CN3 |
| Âm lượng | **Không có mixer** → softvol, control `HAT Volume` (amixer gọi là `HAT`) | mixer phần cứng của DAC |
| Config | [`code/config/asound.conf.respeaker`](../code/config/asound.conf.respeaker) → `/etc/asound.conf` | [`asound.conf.basic`](../code/config/asound.conf.basic) + udev |

Code: [`code/drivers/hat_audio.py`](../code/drivers/hat_audio.py)
```bash
python3 hat_audio.py cards          # liệt kê card: usb / play / capture
python3 hat_audio.py vol 70         # đặt 70 % (tự chọn mixer HW hoặc softvol "HAT")
aplay -D lamp_speaker test.wav
amixer -c Lite sset HAT 70%         # lệnh thô tương đương
```

**Lưu ý:**
- Control softvol chỉ xuất hiện **sau lần mở PCM `lamp_speaker` đầu tiên**. Lưu âm lượng qua reboot bằng `alsactl store`.
- Nên đặt softvol trong `/etc/asound.conf`. Nếu đặt ở `~/.asoundrc` thì service systemd chạy bằng root phải có `HOME=/root`, vì systemd không đặt HOME. Lỗi này đã gặp trên board.
- Ampli tự bật nhờ 3.2.

**Đã test:**
- ✔ Âm lượng softvol trên `Lite`.
- ✔ Phát loa với ReSpeaker.
- ✘ Bản basic chưa có DAC để test.

---

## 3.4 Microphone

| | ReSpeaker | Basic |
|---|---|---|
| Mic voice | `Lite` (đã có AEC + beamforming trên chip XU316) | USB mic hub port 2 → `lamp_micro2` |
| Mic cảm biến | `Lite` | mic analog CN1 → DAC → `lamp_micro1` |

```bash
python3 hat_audio.py rec 5 /tmp/r.wav     # arecord -D lamp_micro1 -f S16_LE -r 16000 -c 1 -d 5
```

**Lưu ý:**
- Mic USB Jieli `4c4a:4155` (card `Device`) **chỉ có đường thu**, không phát được.
- Với ReSpeaker: thử bật lại `LELAMP_BARGE_IN_ENABLED=true` (vì đã có AEC phần cứng) và tune lại ngưỡng sensing.

**Đã test:**
- ✔ Ghi âm trên card `Device`: im lặng khoảng −70 dBFS, nói khoảng −20 dBFS.

---

## 3.5 LED WS2812 (ring đầu đèn)

| | |
|---|---|
| Phần cứng | SPI3 MOSI → 74AHCT1G125 (lên 5V) → cáp Type‑C → ring ở đầu đèn |
| Chân | PE2, pin 19 → `/dev/spidev3.0` (overlay `spi3-cs0-cs1-spidev`) |
| Giao thức | SPI 6.4 MHz. Mỗi bit WS2812 = 1 byte SPI (bit 1 = `0xF8`, bit 0 = `0xC0`). Thứ tự màu **GRB**. Cuối khung có 250 byte 0 (reset ≥ 50 µs) |
| Code | [`code/drivers/hat_led.py`](../code/drivers/hat_led.py) → class `Ws2812` |

```python
from hat_led import Ws2812
led = Ws2812(count=32, brightness=0.3)
led.fill((255, 0, 0))
led.show([(255,0,0), (0,255,0), ...])
led.off()
```
```bash
sudo python3 hat_led.py              # cầu vồng 10 s
sudo python3 hat_led.py solid 00ff00
```

**Lưu ý:**
- **Không đổi so với bản cũ**, nên code LED của lelamp giữ nguyên được.
- Kiểm tra lại `led_count`: code lelamp mặc định 64, còn ring trên board test là 32. Trang LED của web app có chế độ "đếm LED" (LED đầu xanh lá, LED cuối trắng) để đếm.

**Đã test:**
- ✔ Màu, cầu vồng, chase, thứ tự LED, ổn định khi đang bật 12V.

---

## 3.6 Quạt (PWM đảo + tacho)

| | |
|---|---|
| Phần cứng | Quạt 4 dây 5V |
| PWM | PD5, pin 32 = **pwm0 kênh 5** (overlay `pwm5`), `/sys/class/pwm/pwmchipN/pwm5` (chọn chip có `realpath device` chứa `2527000`) |
| Tacho | PD0, pin 29, gpiochip0 line **96**. Open‑collector, pull‑up 10k, **2 xung/vòng** |
| Logic | **PWM ĐẢO**: `duty_cycle = period × (100 − tốc_độ%) / 100`. Chu kỳ 40 000 ns (25 kHz) |
| Code | [`code/drivers/hat_fan.py`](../code/drivers/hat_fan.py) (`Fan`, `Tacho`, `soc_temp_c`, `speed_for_temp`) + service [`code/services/lamp_fan.py`](../code/services/lamp_fan.py) |

Bảng đo trên board:

| duty sysfs | 0 % | 30 % | 50 % | 70 % | 100 % |
|---|---|---|---|---|---|
| RPM | 4197 | 2969 | 1769 | 929 | **0** |

```python
from hat_fan import Fan, Tacho
fan = Fan(start_speed=0)   # export pwm5, period 40000, đặt TẮT
fan.set(60)                # 60 % tốc độ (đã đảo bên trong)
tach = Tacho(); time.sleep(1.2); print(tach.rpm)
```
```bash
sudo python3 hat_fan.py 60          # chạy 60 %, in RPM 5 giây
sudo bash code/services/install_fan.sh   # service theo nhiệt độ SoC
```

Sysfs thô:
```bash
C=$(for p in /sys/class/pwm/pwmchip*; do readlink -f $p/device | grep -q 2527000 && echo $p; done)
echo 5 > $C/export; echo 40000 > $C/pwm5/period
echo 16000 > $C/pwm5/duty_cycle    # 40000 × (100−60)/100 → 60 %
echo 1 > $C/pwm5/enable
```

**Lưu ý:**
- **Khi chưa cấu hình PWM, quạt chạy tối đa** (lúc boot, hoặc khi service chết).
- Vì vậy quạt phải chạy trong **service riêng, khởi động sớm** (`lamp-fan.service`), không đặt trong lelamp.
- Đường cong nhiệt độ nằm trong `CURVE` của `hat_fan.py`:

  | SoC (°C, zone nóng nhất) | < 40 | 40 | 42 | 45 | 48 | ≥ 50 |
  |---|---|---|---|---|---|---|
  | Quạt | tắt | 40 % | 52 % | 70 % | 88 % | **100 %** |

  Khi giảm tốc có trễ 3 °C. Không đọc được nhiệt độ thì quạt chạy 100 %. Đổi đường cong không cần sửa code: thêm `Environment=LAMP_FAN_CURVE=40:40,50:100` vào `lamp-fan.service`.
- Lý do chọn 50 °C → 100 %: stress 90 % CPU, quạt 100 %, SoC ổn định 82–86 °C; ngưỡng hạ xung là 90 °C nên cần quạt mạnh sớm.
- Service ghi lại PWM mỗi 2 s, nên nếu chương trình khác ghi đè, quạt tự về đúng mức trong ≤ 2 s.
- Khi service dừng, quạt để ở 100 %.
- **2 chế độ, mặc định TỰ ĐỘNG** (mỗi lần boot):
  - **Tự động**: theo đường cong trên.
  - **Bằng tay**: ghi `{"speed": N}` vào `/run/lamp-fan.manual` (vd. `echo '{"speed": 60}' | sudo tee /run/lamp-fan.manual`). Xoá file = về tự động. `lamp-fan` áp dụng trong ≤ 0,2 s. **SoC ≥ 85 °C vẫn ép 100 %** để an toàn.
  - Web app `hat-test` có nút chọn **Tự động / Bằng tay**. Kéo thanh tốc độ hoặc bấm 0/50/100 % ở chế độ tay. Lelamp muốn chỉnh quạt cũng dùng file này, không ghi PWM trực tiếp.
- `lamp-fan` giữ chân tacho PD0 nên chương trình khác không mở được. Trạng thái được ghi mỗi 2 s ra `/run/lamp-fan.json`: `{"t", "temp", "speed", "rpm", "mode"}`. Lelamp hay web app muốn biết RPM thì đọc file này.

**Đã test:**
- ✔ PWM, tacho, quạt về 0 RPM khi đặt 0 %.
- ⚠ `lamp_fan.py` và phần đếm tacho bằng edge‑event là **code mới, chưa chạy trên board**. Web app đọc tacho bằng polling và đã chạy đúng.

---

## 3.7 Servo STS3215 (CH343P)

| | |
|---|---|
| Phần cứng | CH343P (hub port 3, `1a86:55d3`) → half‑duplex tự đảo chiều (Q4 + 74LVC1G126/74HC1G125) → bus servo. Nguồn servo = 12V_OUT |
| Linux | `/dev/ttyACM0` (`cdc_acm`) → nên dùng symlink `/dev/lamp_servo` ([`udev-90-lamp-hat.rules`](../code/config/udev-90-lamp-hat.rules)) |
| Baud | 1 000 000. Không cần RTS/DTR |
| Code | [`code/drivers/hat_servo.py`](../code/drivers/hat_servo.py) → class `StsBus` |

| Chức năng | Hàm | Thanh ghi |
|---|---|---|
| Quét ID | `scan(lo, hi)` | ping (instr 1) |
| Thông tin | `info(id)` | đọc 0..33: fw, model, baud, min/max angle, offset, mode |
| Trạng thái | `status(id)` | đọc 56..70: vị trí, tốc độ, tải %, điện áp, nhiệt, lỗi, dòng mA |
| Bật/tắt lực | `torque(id, on)` | 40 = 1/0 |
| Chạy tới góc | `goto(id, pos 0–4095, speed, acc)` | 41..47 |
| **Set zero** | `set_zero(id)` | 40 = 128 → vị trí hiện tại thành 2048 (**ghi EEPROM**) |
| **Đổi ID** | `set_id(id, new)` | 55 = 0 (mở khoá) → 5 = new → 55 = 1 (**EEPROM**) |
| **Giới hạn góc** | `set_limits(id, min, max)` | 9..12 (**EEPROM**) |
| Calib hành trình | `calibrate_range(ids, s)` | nhả lực, xoay tay, ghi min/max |

```bash
sudo python3 hat_servo.py scan
sudo python3 hat_servo.py goto 1 2048
sudo python3 hat_servo.py setid 1 5      # chỉ cắm 1 servo khi đổi ID
```

**Lưu ý:**
- Lelamp đang dùng thư viện Feetech/LeRobot riêng và **không bắt buộc thay**. Chỉ cần đổi port sang `/dev/lamp_servo` (hoặc giữ `/dev/ttyACM0`).
- Nếu image có driver vendor `ch343ser` thì port sẽ là `/dev/ttyCH343USB0`: gỡ driver đó, hoặc dùng symlink.
- CH343 chạy USB full‑speed 12 Mbps, đủ cho 1 Mbps UART.

**Đã test:**
- ✔ CH343 lên `/dev/ttyACM0`.
- ✘ **Chưa ping được servo nào**: chưa gắn servo, hoặc servo không trả lời. Cần test lại khi lắp đủ 5 servo.

---

## 3.8 Touch (2 pad ở đầu đèn)

| | Touch 1 | Touch 2 |
|---|---|---|
| Net | TOUCH1 | TOUCH3 |
| Chân | PD3, pin 35, chip0 / **99** | PD2, pin 33, chip0 / **98** |
| Logic | **HIGH = chưa chạm, LOW = đang chạm** | như Touch 1 |
| Bias | **pull‑up nội** (`LINE_REQ_FLAG_BIAS_PULL_UP`) | như Touch 1 |

Code: [`code/drivers/hat_inputs.py`](../code/drivers/hat_inputs.py) → sự kiện `("TOUCH1", "touch"|"release", held_s)`.

**Khác bản cũ:**
- Bản cũ claim 4 line `[96, 97, 98, 99]` với PULL_DOWN và active‑HIGH. Trên v2, **96 = FAN_TACHO và 97 = ENA_PWR**, nên giữ code cũ là **sai và nguy hiểm**.
- Net TOUCH2 (PD4, line 100) không dùng.

---

## 3.9 Công tắc gạt 2 vị trí (PL9 + PL4)

| | |
|---|---|
| Phần cứng | 1 công tắc gạt: 2 đầu nối PL9 và PL4, chân giữa nối GND. Pull‑up 10k trên HAT |
| Chân | PL9 (pin 11, chip1/9) và PL4 (pin 7, chip1/4) |

| PL9 | PL4 | Ý nghĩa |
|---|---|---|
| 0 | 1 | **vị trí 1**: privacy tắt (mic bật) |
| 1 | 0 | **vị trí 2**: **privacy BẬT** (tắt mic) |
| 1 | 1 | đang gạt giữa 2 vị trí (giữ vị trí cũ) |
| 0 | 0 | lỗi (chập) |

Code: `hat_inputs.py` → `HatInputs.switch_position` (1/2), sự kiện `("switch", pos)`.

**Khác bản cũ:**
- `gpio_button.py` coi PL9 là nút nhấn: click, 3 click để reboot, giữ 5 s để shutdown.
- Với công tắc gạt, PL9 **giữ LOW liên tục**, nên code cũ sẽ hiểu là "đang giữ nút" và có thể **tự shutdown**. **Bắt buộc sửa.**
- Đã chốt (lead phần cứng, 9/12/2026): **vị trí 2 = privacy BẬT** (tắt mic), vị trí 1 = privacy tắt. Pins file của lampOS: `"privacy": {"chip":"/dev/gpiochip1","line":9,"active_low":false,"pull":"up"}` (PL9 HIGH = tắt mic; xem [02_PINMAP.md](02_PINMAP.md)). Cấu hình v1 (`"active_low": true`) đọc ngược trên v2.

---

## 3.10 Nút BT_2, BT_3

| | BT_2 | BT_3 |
|---|---|---|
| Chân | PL12, pin 13, chip1 / **12** | **PL5, pin 16, chip1 / 5** |
| Logic | pull‑up trên HAT, **LOW = nhấn** | như BT_2 |

Code: `hat_inputs.py` → sự kiện `("BT_2", "down"|"up", held_s)`. Với `held_s`, lelamp tự xử lý click, double‑click và giữ lâu.

**Gợi ý:**
- BT_2 thay vai trò "nút chính" cũ: click = stop, 3 click = reboot, giữ 5 s = `release_servos()` rồi shutdown.
- Đã chốt (lead phần cứng, 9/12/2026): **BT_3 là nút reset**. Giữ 5 s rồi thả trên lamp đã setup = factory reset, giống v1; nhấn ngắn hơn thì không làm gì. Trong lúc lampOS chưa đọc được `gpiochip1`, factory env cài `lamp-hatv2-reset` để làm việc này (xem [02_PINMAP.md](02_PINMAP.md)).

**⚠️ Cấm** claim hoặc xuất mức **PK24** (pin 15). Chân này 1.8V và đang dính net 3.3V.

---

## 3.11 Cảm biến không khí SEN63C

| | |
|---|---|
| Phần cứng | Sensirion SEN63C: PM1/2.5/4/10, độ ẩm, nhiệt độ, CO₂ |
| Bus | I2C0 (twi0 @ 2510000, overlay `i2c0`, thường `/dev/i2c-0`). SDA PB3 pin 3, SCL PB2 pin 5. Pull‑up 4.7k trên HAT |
| Địa chỉ | **0x6B** |
| Giao thức | lệnh 16 bit. Mỗi word trả về có CRC‑8 (poly 0x31, init 0xFF) |
| Code | [`code/drivers/hat_sen63c.py`](../code/drivers/hat_sen63c.py) → class `Sen63c` (chỉ dùng thư viện chuẩn) |

| Lệnh | Mã | Chờ |
|---|---|---|
| start đo liên tục | 0x0021 | 50 ms |
| stop | 0x0104 | 1.4 s |
| data ready | 0x0202 | 20 ms |
| đọc giá trị (7 word) | 0x0471 | 20 ms |
| tên / serial | 0xD014 / 0xD033 | 20 ms |
| status | 0xD206 | 20 ms |
| reset | 0xD304 | 1.2 s |

Quy đổi giá trị:
- PM = u16 / 10 (µg/m³).
- RH = s16 / 100 (%).
- T = s16 / 200 (°C).
- CO₂ = s16 (ppm).
- `0xFFFF` / `0x7FFF` = chưa có giá trị.

```bash
sudo python3 hat_sen63c.py
```

**Đã test:**
- ✔ Tên SEN63C, serial 55460EF17892DF1B, status 0, đọc đủ PM, RH, T, CO₂.

---

## 3.12 Camera

- USB UVC `/dev/video0`, hub port 1, đi qua cáp Type‑C 24P lên đầu đèn. Code **không đổi**.
- **Đang lỗi phần cứng**: `-71` ở high‑speed (xem 01 mục 3.3).
- Web app có trang chẩn đoán: chụp ảnh, đo FPS, đọc `dmesg`.

## 3.13 UART7 và I2C mở rộng

- UART7: `/dev/ttyS7` (PL6 TX pin 8, PL7 RX pin 10), overlay `uart7`. Test loopback: nối tắt TX–RX rồi dùng nút "Loopback" trên web app.
- I2C0 dùng chung bus với SEN63C. Quét bus bằng `i2cdetect -y 0`.
