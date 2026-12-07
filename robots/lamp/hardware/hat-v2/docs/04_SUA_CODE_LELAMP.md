# 04 — Việc cần sửa trong repo `autonomous-lamp` (lelamp + imager)

Thứ tự ưu tiên: **P0** = không sửa thì lamp chạy sai hoặc nguy hiểm. **P1** = cần cho tính năng của v2. **P2** = làm sau.

## P0 — bắt buộc

### 1. `lelamp/service/ttp223.py`: touch
- Đổi line `[96, 97, 98, 99]` thành **`[99, 98]`** (Touch 1 = PD3, Touch 2 = PD2), chip 0.
  - Line 96 là tacho quạt, line 97 là ENA_PWR (đang nối cứng 3V3).
- Bias đổi `PULL_DOWN` → **`PULL_UP`**.
- **Đảo logic**: mức 0 = đang chạm. Cạnh xuống = bắt đầu chạm, cạnh lên = nhả.
- Sửa tương tự `lelamp/test_ttp223_probe_orangepi.py`, cùng các docstring và log còn ghi "S1–S4" hay "lines 96‑99".

```python
OPI_SUN60_TTP223_CHIP = 0
OPI_SUN60_TTP223_LINES = [99, 98]      # Touch 1 = PD3, Touch 2 = PD2 — active-LOW, PULL_UP
```

### 2. `lelamp/service/gpio_button.py`: PL9 giờ là công tắc gạt
- Code cũ coi PL9 là nút nhấn: giữ 5 s → shutdown. Công tắc gạt giữ PL9 ở LOW liên tục, nên **lamp có thể tự tắt**.
- Chuyển logic nút chính (click / 3 click reboot / giữ 5 s shutdown) sang **BT_2 = chip1 line 12**.
- Đọc công tắc gạt bằng **PL9 + PL4** (chip1 line 9 + 4) → vị trí 1/2 (bảng ở 03 mục 3.9).
- Code tham chiếu: `code/drivers/hat_inputs.py`. Có thể dùng thẳng class `HatInputs`, hoặc tổng quát hoá `GPIOButtonHandler` để nhận `(chip, line, action_map)`.
- Spawn các handler trong `lelamp/server.py` (khối lifespan, cạnh GPIO button và TTP223).

### 3. Không bao giờ đụng PD1 và PK24
- Bỏ hết code hoặc service nào claim **gpiochip0 line 97** (ENA_PWR) làm output.
- **Không** tạo `lamp-hat-power.service` (tài liệu cũ có nhắc). Chỉ dùng lại khi PCB đã sửa soft‑start.
- Không claim **gpiochip0 line 344** (PK24).

### 4. Quạt: `lamp-fan.service`
- PWM đảo: không có service thì quạt chạy tối đa và gây ồn.
- Cài `code/services/lamp_fan.py` + `install_fan.sh` vào image.
- Thêm overlay `pwm5`.

## P1 — tính năng v2

### 5. Ampli: `lamp-amp-auto.service`
- Không có service này thì PB5 thả nổi, R1 kéo mute, nên **loa không có tiếng**.
- Cài `code/services/lamp_amp_auto.py` + `install_amp_auto.sh`. Không cần sửa code lelamp.

### 6. ALSA: `imager/build-orangepi.sh` (khoảng dòng 865)
- Hiện `lamp_speaker` / `lamp_micro1` đang trỏ vào `sndi2s4` (codec onboard).
- Đổi sang `code/config/asound.conf.respeaker`, hoặc `asound.conf.basic` cho bản basic.
- Tự chọn theo phần cứng ở first boot: `lsusb -d 2886:0019` có → bản ReSpeaker, không có → bản basic.
- Rule `91-pulseaudio-lelamp-ignore.rules`: thêm `ATTR{id}=="Lite"` (và `lamp_dac`).
- Âm lượng: lelamp gọi `amixer -c Lite sset HAT N%`. Bản basic dùng control phần cứng của DAC. Xem `hat_audio.set_volume()`.
- Bản ReSpeaker có AEC phần cứng: test bật `LELAMP_BARGE_IN_ENABLED=true` và tune lại `docs/sensing-tuning.md`.

### 7. Servo
- Thêm udev `code/config/udev-90-lamp-hat.rules` để có `/dev/lamp_servo`.
- `.env` / `.env.example` / `build-orangepi.sh`: `LELAMP_SERVO_PORT=/dev/lamp_servo`.
- 12V_OUT luôn có, nên không cần chờ bật nguồn. Vẫn nên retry mở cổng servo lúc khởi động (hub và CH343 enumerate chậm).

### 8. Overlay và gói apt trong `build-orangepi.sh`
- Đặt `overlays=spi3-cs0-cs1-spidev i2c0 uart7 pwm5`.
- **Xoá** overlay cấm nếu image gốc có sẵn (`i2c1 uart8 uart2 spwm2 pwm0 pwm2 pwm3 pwm4 pwm6 pwm7 i2c2 i2c3`). Logic xoá có thể lấy từ `code/hat_test/setup_hat_test.sh`.
- Thêm vào `apt-get install`: `gpiod python3-libgpiod python3-spidev python3-serial i2c-tools`. Image gốc **không có** `gpioset`.

## P2 — làm sau

9. **SEN63C**: thêm service đọc không khí (`code/drivers/hat_sen63c.py`). Đẩy giá trị vào lelamp (cảnh báo CO₂ cao, hiển thị LED…).
10. **BT_3** (PL5): map chức năng theo product.
11. **LED**: kiểm tra `led_count` theo ring thật (board test: 32).
12. Tài liệu repo:
    - `hardware/wiring.md` → thay bằng `docs/02_PINMAP.md`.
    - `hardware/power.md`:
      - TPS5450 thay cho MP2482.
      - 12V_OUT.
      - OPi lấy 5V qua header.
      - Servo STS3215 chạy **12V** (doc cũ ghi 5V là sai).
    - `hardware/components.md`: BOM HAT v2.
    - `docs/physical-controls.md` (+ `docs/vi/`): 2 touch, công tắc gạt, BT_2, BT_3.

## Checklist sau khi sửa

1. `gpioinfo gpiochip0 | grep -E ' (37|96|97|98|99):'` và `gpioinfo gpiochip1 | grep -E ' (4|5|9|12):'`: chỉ đúng consumer mong muốn, line 97 **không** phải output.
2. Gạt công tắc 2 vị trí: lamp **không** shutdown, log đổi chế độ.
3. Nhấn BT_2: click, 3 click và giữ 5 s đúng hành vi.
4. Chạm Touch 1 và Touch 2: đúng sự kiện, không báo chạm giả khi rút cáp đầu đèn.
5. Phát nhạc: có tiếng. Im 2 s: ampli mute (`journalctl -u lamp-amp-auto`).
6. Boot xong quạt **không** rú. Tải CPU thì quạt tăng tốc (`journalctl -u lamp-fan`).
7. `ls -l /dev/lamp_servo`, ping đủ 5 servo.
