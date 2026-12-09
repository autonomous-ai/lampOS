# HAT v2 (PCB_Lamp_Main_v2): bàn giao cho dev

Gói này gồm các thay đổi phần cứng của HAT v2 và code tham chiếu đã test trên board, để dev cập nhật repo **`autonomous-lamp`** chạy với HAT v2 trên **OrangePi 4 Pro (A733)**.

## Đọc theo thứ tự

| File | Nội dung |
|---|---|
| [docs/01_PHAN_CUNG_v1_vs_v2.md](docs/01_PHAN_CUNG_v1_vs_v2.md) | So sánh v1 → v2, rework đã làm trên board test, lỗi phần cứng cần sửa ở PCB sau |
| [docs/02_PINMAP.md](docs/02_PINMAP.md) | **Pinmap bản cuối**: header 40 chân, gpiochip/line, mức logic, overlay, cổng USB |
| [docs/03_CHUC_NANG.md](docs/03_CHUC_NANG.md) | **Từng chức năng**: nguồn 12V, ampli, loa/âm lượng, mic, LED, quạt, servo, touch, công tắc gạt, nút, SEN63C, camera, UART/I2C. Mỗi mục có chân, logic, code điều khiển, lệnh chạy thử |
| [docs/04_SUA_CODE_LELAMP.md](docs/04_SUA_CODE_LELAMP.md) | **Danh sách việc sửa trong lelamp + imager**, có ưu tiên P0/P1/P2 và checklist |
| [docs/05_KET_QUA_TEST.md](docs/05_KET_QUA_TEST.md) | Kết quả test trên board, việc còn mở |
| [docs/06_WEB_APP_TEST.md](docs/06_WEB_APP_TEST.md) | Hướng dẫn web app test phần cứng |
| [docs/07_LAMP_4B27_REPORT_vi.md](docs/07_LAMP_4B27_REPORT_vi.md) | **Test phần cứng lamp-4b27 (đèn HAT v2 đầu tiên), 7–8/12/2026**: từng linh kiện, và nguyên nhân camera rớt (bản tiếng Anh: [07_LAMP_4B27_REPORT.md](docs/07_LAMP_4B27_REPORT.md)) |

## Cấu trúc code

```
code/
├── drivers/                 Thư viện tham chiếu cho từng khối (chạy độc lập được: sudo python3 <file>)
│   ├── hat_pins.py          Pinmap dạng hằng số + danh sách chân CẤM
│   ├── hat_inputs.py        Công tắc gạt PL9/PL4, nút BT_2/BT_3, Touch 1/2, đọc 12V — debounce + sự kiện
│   ├── hat_fan.py           Quạt PWM (đảo) + tacho + nhiệt độ SoC → tốc độ
│   ├── hat_led.py           LED WS2812 qua SPI3
│   ├── hat_servo.py         Feetech STS3215: scan, goto, torque, set zero, đổi ID, giới hạn, calib
│   ├── hat_sen63c.py        Cảm biến không khí SEN63C (I2C 0x6B)
│   └── hat_audio.py         Card ALSA, âm lượng (HW / softvol), phát, ghi
├── run_board_tests.sh       sudo bash run_board_tests.sh [số bước] — test nhanh các driver trên board
├── stress90.sh              bash stress90.sh [giây] — tải 90 % CPU, log nhiệt độ/xung/RPM ra /tmp/stress90.csv
├── services/                Service systemd chạy độc lập với lelamp
│   ├── lamp_amp_auto.py + install_amp_auto.sh   Ampli tự bật khi có tiếng, mute khi im
│   └── lamp_fan.py + install_fan.sh             Quạt theo nhiệt độ (bắt buộc vì PWM đảo)
├── config/
│   ├── asound.conf.respeaker   /etc/asound.conf cho bản ReSpeaker (softvol "HAT")
│   ├── asound.conf.basic       /etc/asound.conf cho bản USB DAC (chưa test)
│   ├── udev-90-lamp-hat.rules  /dev/lamp_servo + id card audio bản basic
│   └── orangepiEnv_overlays.txt  overlay cần bật / cấm bật
└── hat_test/                Web app test toàn bộ phần cứng (port 8080)
```

## Tóm tắt nhanh: những gì PHẢI đổi

1. **Touch**:
   - Còn 2 pad: line **99, 98** trên gpiochip0.
   - **Active‑LOW**, dùng **pull‑up**.
   - Không claim line 96/97 nữa (giờ là tacho quạt và ENA_PWR).
2. **PL9 giờ là công tắc gạt** (đi cặp với PL4), không còn là nút. Code nút cũ sẽ hiểu là "giữ nút" và **có thể tự shutdown**. Chuyển nút chính sang **BT_2 (PL12)**.
3. **Đã chốt 9/12/2026 (lead phần cứng):** công tắc gạt **vị trí 2 = privacy BẬT** (tắt mic); **BT_3 là nút reset** (giữ 5 s rồi thả = factory reset), BT_2 là nút chính. Trong lúc lampOS chưa hỗ trợ v2, factory env cài cấu hình v2 cho lamp (`robots/lamp/hardware/test/tools/hatv2/`, [#9865](https://github.com/autonomous-ai/lampOS/issues/9865)); chi tiết ở [02_PINMAP.md](docs/02_PINMAP.md).
4. **ENA_PWR (PD1) đã nối cứng 3V3**: chỉ được đọc, **cấm output**. **BT_3 = PL5 (pin 16)**, PCB sau đi thẳng vào PL5. Board test còn dây câu từ PK24 (pin 15) nên cấm đụng PK24.
5. **Quạt PWM đảo** (duty 100 % = tắt). Phải có `lamp-fan.service` chạy từ lúc boot: < 40 °C tắt, 40 °C → 40 %, **≥ 50 °C → 100 %**.
6. **Ampli** cần PB5 = 0 mới có tiếng. Cài `lamp-amp-auto.service`.
7. **ALSA**: chuyển `lamp_speaker` / `lamp_micro*` từ `sndi2s4` sang card **`Lite`** (ReSpeaker), âm lượng qua softvol `HAT`.
8. **Overlay**: `spi3-cs0-cs1-spidev i2c0 uart7 pwm5`, xoá các overlay cấm. Thêm gói `gpiod python3-libgpiod`.
9. **Servo**: vẫn là `/dev/ttyACM0` (CH343 onboard), nên thêm symlink `/dev/lamp_servo`.

## Quy tắc an toàn khi test

- Không chạy `hat_test.py` cùng lúc với lelamp hay `lamp-amp-auto`. `lamp-fan` chạy cùng được (web app chỉnh quạt qua chế độ Tự động / Bằng tay).
- Ghi EEPROM servo (đổi ID, set zero, giới hạn) là thay đổi vĩnh viễn. Khi đổi ID chỉ cắm 1 servo.
- Không cấu hình PD1 (line 97) hoặc PK24 (line 344) làm output.
