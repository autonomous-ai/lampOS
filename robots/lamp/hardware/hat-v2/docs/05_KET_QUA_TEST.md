# 05 — Kết quả test trên board thật (2026‑11‑30 → 2026‑12‑02)

Board: OrangePi 4 Pro + HAT v2 (đã rework R1–R3), bản ReSpeaker.
Công cụ test: web app `code/hat_test/hat_test.py`.

| Hạng mục | Kết quả | Ghi chú |
|---|---|---|
| OS / DT | Orange Pi 1.0.6 Bookworm, 5.15.147‑sun60iw2, `sun60i-a733-orangepi-4-pro.dtb` | |
| GPIO chip | ✔ gpiochip0 = PA..PK (352), gpiochip1 = PL/PM (64) | số line trong tài liệu đúng |
| Overlay `spi3 i2c0 uart7 pwm5` | ✔ `/dev/spidev3.0`, `/dev/i2c-0`, `/dev/ttyS7`, `pwmchip0` | |
| Hub CH334 | ✔ `1a86:8091`, high‑speed | |
| CH343 servo | ✔ `/dev/ttyACM0` (cdc_acm) | |
| Servo STS3215 | ✘ chưa ping được | chưa gắn servo, hoặc servo không trả lời; cần test với đủ servo |
| 12V_OUT | ✔ luôn bật (ENA_PWR nối cứng), PD1 đọc = 1 | trước rework, bật bằng GPIO làm OPi reset |
| Ampli auto‑mute | ✔ bỏ mute sau ~20 ms khi phát, mute sau 2 s im lặng | |
| Loa (ReSpeaker Lite) | ✔ có tiếng, ⚠ **ù/xì** | nghi vòng đất (01 mục 3.4) |
| Âm lượng softvol | ✔ `amixer -c Lite sset HAT N%` | |
| Mic USB ở hub port 2 / đầu đèn | ✔ Jieli `4c4a:4155`, im lặng −70 dBFS, nói −20 dBFS | |
| LED WS2812 | ✔ màu, hiệu ứng, ổn định | ring 32 LED |
| Quạt PWM | ✔ (đảo) 0 % → 0 RPM … 100 % → 4197 RPM | |
| Quạt khi chưa cấu hình | ⚠ chạy ~3000–4200 RPM | đã xử lý bằng phần mềm (`lamp-fan`) |
| Tacho | ✔ đọc RPM | |
| SEN63C | ✔ serial 55460EF17892DF1B, status 0, đủ PM/RH/T/CO₂ | |
| Touch 1 / Touch 2 | ✔ active‑LOW với pull‑up | |
| Công tắc gạt PL9/PL4 | ✔ 2 vị trí | |
| BT_2 (PL12) | ✔ | |
| BT_3 | ✘ trên PK24 → ✔ sau khi câu sang PL5 | |
| Camera | ✘ `-71` ở high‑speed, CH343 rớt khi cắm camera | lỗi phần cứng, đang điều tra (01 mục 3.3) |
| UART7 loopback | chưa nối tắt TX–RX | |

## Việc còn mở

1. **Camera**: test với 5V ngoài và cáp USB‑C khác để biết lỗi do nguồn hay do tín hiệu.
   - Ngày 8/12/2026, lamp-4b27 tìm ra điều kiện gây lỗi: **vòng LED ở đầu đèn sáng trong lúc camera đang stream** làm hỏng USB high‑speed của hub (ảnh bị hỏng, rồi host tắt port của hub: hub, camera và adapter servo cùng rớt). Mức hỏng theo tổng dòng LED, không theo màu hay số LED. Nhiệt SoC, tải CPU, loa, servo và đường data WS2812 không gây lỗi. Reset cả hai controller USB0 cùng lúc (không bao giờ chỉ EHCI) đưa hub về 480 Mb/s. Frame càng lớn thì hub rớt càng sớm (trong vòng một phút ở 3264x2448 khi phòng sáng). Xem [07_LAMP_4B27_REPORT_vi.md](07_LAMP_4B27_REPORT_vi.md).
2. **Loa ù**: sửa vòng đất (LINN/RINN về sleeve).
3. **Servo**: gắn đủ servo, quét và gán ID.
4. **Bản basic**: chưa có board DAC để test `asound.conf.basic`.
5. **Bản driver/service mới tách ra**: đã chạy trên board ngày 2026‑12‑02 bằng `code/run_board_tests.sh`. Chạy riêng 1 bước: `sudo bash run_board_tests.sh 5`.

## Kết quả test driver/service mới (`code/`, 2026‑12‑02)

| File | Kết quả |
|---|---|
| `hat_sen63c.py` | ✔ tên, serial, status 0, đo mỗi 1 s (PM2.5 ~100 µg/m³, CO₂ ~1570 ppm, 29.4 °C, 35 %RH) |
| `hat_led.py` | ✔ chạy không lỗi (cầu vồng → đỏ → tắt) |
| `hat_fan.py` | ✔ 100 % → 4640 RPM · 60 % → 2760 · 0 % → 0. Tacho đếm bằng edge‑event, cao hơn cách polling của web app khoảng 10 % (polling ra 4197 RPM ở 100 %) |
| `services/lamp_fan.py` | ✔ 36 °C → quạt 0 %; khi dừng service → quạt 60 % (bản cũ; bản mới để 100 %). Quạt từ đứng yên cần khoảng 3 s mới lên tốc |
| `services/lamp_amp_auto.py` | ✔ phát → bật ampli sau 0.86 s; im lặng → mute sau đúng 2 s |
| `hat_audio.py` | ✔ liệt kê card, đọc âm lượng softvol `HAT` (đặt âm lượng đã test qua web app), ghi 3 s trên `Lite`, phát tone, `is_playing` đúng |
| `hat_servo.py` | ✔ quét không lỗi; ✘ chưa có servo để test goto/set zero/đổi ID |
| `hat_inputs.py` | ⚠ claim line và đọc trạng thái ban đầu OK (công tắc vị trí 1, 12V bật). **Sự kiện bấm/gạt/chạm chưa xác nhận** vì lần chạy không có thao tác. Phần cứng các đầu vào đã OK trên web app (`hat_test.py`), dùng cùng chân và logic. Dev chạy `sudo python3 hat_inputs.py` (in mức thô mỗi 2 s) để xác nhận |

## Stress test nhiệt (2026‑12‑03)

`stress90.sh`: 8 nhân, tải 90 % (bận 90 ms / nghỉ 10 ms) trong 5 phút, quạt 100 % (~5600 RPM), board để hở, nhiệt độ phòng.

| | Nghỉ | Phút 1 | Phút 2 | Phút 3–5 | Cao nhất |
|---|---|---|---|---|---|
| CPU nhân nhỏ | 47,9 °C | ~77 | ~81 | 82–85 | **85,9 °C** |
| CPU nhân lớn | 47,2 °C | ~75 | ~80 | 80–83 | 83,6 °C |
| GPU | 45,8 °C | ~70 | ~73 | 73–76 | 76,3 °C |
| DDR | 46,5 °C | ~67 | ~69 | 70–74 | 74,8 °C |
| Vỏ (skin) | 34,0 °C | 39,5 | 40,1 | 40–41 | 41,4 °C |

- Xung nhịp giữ 1794 / 2002 MHz suốt bài test, không hạ xung. Ngưỡng SoC: 70 °C (passive), **90 °C** (hạ xung), 110 °C (critical).
- Biên độ an toàn chỉ còn khoảng 4–6 °C. Trong vỏ đèn hoặc khi chạy thêm NPU/GPU có thể chạm 90 °C.
- Dừng tải 1 phút → về 52 °C.
- Từ kết quả này, đường cong `lamp-fan` đổi thành 50 °C → 100 %.
