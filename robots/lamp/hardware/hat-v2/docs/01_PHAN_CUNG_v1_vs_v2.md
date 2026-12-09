# 01 — Thay đổi phần cứng: bản cũ (v1) → HAT v2

Schematic: `PCB_Lamp_Main_v2` (SCH_Schematic1_2026‑11‑18). Board chủ: OrangePi 4 Pro (A733).

## 1. Tổng quan

Bản cũ ghép nhiều module rời. HAT v2 gom tất cả lên một bo cắm vào header 40 chân và nối với OPi bằng **1 cáp USB**.

| Khối | Bản cũ (v1) | HAT v2 | Ảnh hưởng tới code |
|---|---|---|---|
| Nguồn 5V | Buck MP2482 rời | **TPS5450** 12V→5V 5A trên HAT, cấp 5V cho OPi qua header | không |
| Nguồn 12V cho servo/ampli/đầu đèn | trực tiếp | **12V_OUT** qua P‑MOSFET Q2 điều khiển bằng ENA_PWR (PD1). Board test: **ENA_PWR hàn cứng 3V3** → luôn bật | PD1 chỉ đọc |
| Servo | Waveshare Bus Servo Adapter (CH343) | **CH343P onboard** (hub port 3), half‑duplex tự đảo chiều (Q4 + 74LVC1G126) | gần như không (vẫn `/dev/ttyACM0`) |
| Ampli | PAM8610 | **TPA3138D2**, có chân mute **MUTE_AMP = PB5** | **mới**: phải điều khiển PB5 |
| Audio | USB DAC rời / codec onboard ES8389 | **Bản ReSpeaker**: ReSpeaker Lite (USB). **Bản basic**: USB DAC TTUM5686 onboard + USB mic | đổi `asound.conf` |
| USB | cắm từng thiết bị vào OPi | **Hub CH334P** 4 cổng trên HAT | không |
| Touch | 4× TTP223, line 96–99, active‑HIGH | **2 pad**, PD3 (99) / PD2 (98), **active‑LOW** | **phải sửa** |
| Nút | 1 nút PL9 | PL9 + PL4 = **1 công tắc gạt 2 vị trí**; nút BT_2 (PL12), BT_3 (PL5) | **phải sửa** |
| Encoder EC11 | không | có trên schematic (PD6/PD7/PL13), **đã bỏ, không dùng** | không |
| Quạt | không | quạt 4 dây 5V: **PWM PD5 (đảo)** + tacho PD0 | **mới** |
| Cảm biến không khí | không | **Sensirion SEN63C** trên I2C0 @0x6B | **mới** |
| LED WS2812 | SPI3 MOSI PE2 | như cũ, thêm buffer 74AHCT1G125 lên 5V | không |
| Camera | USB UVC | như cũ, đi qua hub + cáp Type‑C 24P lên đầu đèn | không |
| Mở rộng | — | UART7 (PL6/PL7), I2C0 ra connector | tuỳ chọn |

## 2. Rework đã làm trên board test (bản PCB hiện tại)

| # | Rework | Lý do | Hệ quả cho code |
|---|---|---|---|
| R1 | **ENA_PWR (PD1) hàn thẳng lên 3V3** | Bật 12V_OUT bằng GPIO làm OPi reset (xem mục 3) | 12V_OUT luôn bật. PD1 **chỉ được đọc**. Không cần service `lamp-hat-power` |
| R2 | **Pin 15 (PK24) hàn nối sang pin 16 (PL5)** | PK24 là chân 1.8V (bank MIPI‑CSI), không dùng được cho nút kéo lên 3.3V | BT_3 đọc trên **PL5** (chip1/5). **Cấm** claim hoặc xuất mức PK24 |
| R3 | PL9 + PL4 nối 2 đầu một **công tắc gạt** | Thiết kế lại cơ khí | PL9 không còn là "nút chính". Phải đọc thành vị trí công tắc |

## 3. Lỗi phần cứng đã tìm ra → cần sửa ở bản PCB sau

### 3.1 Bật 12V_OUT làm OPi reset (lý do của R1)

- Q3 (AO3400A) kéo thẳng gate Q2 (AGM30P05A) xuống GND, không có R nối tiếp hay tụ Miller, nên Q2 mở trong vài µs.
- Khi Q2 mở, ~166 µF phía 12V chia điện tích với ~267 µF phía 12V_OUT. Điện áp tụt tức thời còn khoảng 12 × 166 / 433 ≈ **4.6 V**, thấp hơn mức TPS5450 cần → 5V sụt → OPi reset hoặc treo.
- Lỗi xảy ra **kể cả khi chưa gắn servo/camera**. Phần mềm không sửa được.

**Sửa:**
- Thêm **R 10 kΩ nối tiếp** từ drain Q3 vào gate Q2, và **C 100 nF giữa gate và drain Q2** để tạo soft‑start khoảng 2 ms.
- Hoặc dùng load switch / hot‑swap có kiểm soát slew rate.
- Tăng tụ bulk đầu vào 12V lên ≥ 470 µF.

Sau khi sửa mới được dùng lại ENA_PWR làm output (service giữ `gpioset gpiochip0 97=1`).

### 3.2 BT_3 trên PK24 (lý do của R2)

- PK20–PK25 là chân MIPI‑CSI2, I/O cấp từ `bldo1` **1.8V**.
- `bldo1` còn cấp cho PCIe 1.8V và `twi@2519000`, nên **không được nâng lên 3.3V**.
- HAT kéo PK24 lên 3.3V qua R18 là sai thông số của chân.
- **Sửa:** đi BT_3 thẳng vào **PL5 (pin 16)**. Không dùng PK20–PK25 (pin 15, 18) cho tín hiệu 3.3V.

### 3.3 Camera không nhận ở USB high‑speed (chưa xong)

- Camera ZVCAI ở hub port 1 (qua cáp Type‑C lên đầu đèn) báo `device descriptor read/64, error -71`.
- Khi cắm camera, CH343 trên HAT bị rớt và kết nối lại.
- Mic USB full‑speed (12 Mbps) cắm cùng vị trí thì chạy tốt.
- Nghi một hoặc cả hai nguyên nhân:
  - **Nguồn 5V của camera ở đầu đèn** sụt khi camera khởi động.
  - **Chất lượng tín hiệu 480 Mbps** (trở kháng cặp D+/D−, connector 24P, stub).
- **Cập nhật 8/12/2026 (lamp-4b27):** lỗi chỉ xuất hiện khi vòng LED ở đầu đèn sáng trong lúc camera đang stream, và nặng dần theo tổng dòng LED. Nhiệt SoC, tải CPU, loa và servo không gây lỗi. Frame càng lớn thì hub rớt càng sớm. Xem [07_LAMP_4B27_REPORT_vi.md](07_LAMP_4B27_REPORT_vi.md).
- **Test cần làm:**
  - Cấp 5V ngoài cho camera.
  - Đổi cáp USB‑C có cặp xoắn.
  - Đo 5V ở đầu đèn bằng oscilloscope lúc cắm camera.
  - Đo dòng của vòng LED ở 5 %, 20 % và 70 % trắng.
  - Đo 5V và GND của camera ở đầu đèn (so với GND của HAT) khi vòng LED tắt, 20 % và 70 %.
  - Cấp nguồn riêng cho vòng LED (5V ngoài, GND riêng), chạy vòng LED 70 % với camera 3264x2448.
- **Sửa ở PCB sau:**
  - Đi dây D+/D− 90 Ω vi sai, không để stub.
  - Thêm tụ bulk và LDO/load switch riêng cho camera ở đầu đèn.

### 3.4 Loa bị ù / xì

- Nghi **vòng đất**: tín hiệu line‑out của ReSpeaker vào TPA3138 single‑ended, nhưng LINN/RINN không nối về sleeve của jack.
- **Sửa:** nối LINN/RINN về sleeve (GND của nguồn tín hiệu) qua tụ, hoặc đi vi sai thật.
- Kiểm tra thêm đường GND giữa ampli, buck và jack.

### 3.5 Quạt chạy hết tốc khi chưa có phần mềm

- PWM bị đảo (duty 100% = tắt), nên lúc boot hoặc khi chưa cấu hình quạt chạy tối đa.
- Phần mềm đã xử lý bằng `lamp-fan.service`.
- Nếu muốn quạt mặc định tắt, ở PCB sau **đổi pull** trên đường PWM hoặc bỏ tầng đảo.

### 3.6 Khác

- Net TOUCH2 (PD4) và encoder (PD6/PD7/PL13) không dùng nữa. Có thể bỏ ở PCB sau, hoặc để làm chân dự phòng.
- Để thả nổi, PD4 xuống mức thấp khoảng 9 lần mỗi giây (lamp-4b27, 8/12/2026), và lampOS 17946 đọc nó là nút reset. Ở PCB sau, thêm điện trở kéo lên cho PD4 hoặc bỏ net này.
- Touch ở đầu đèn **active‑LOW**. Kiểm tra TTP223 cấp **3.3V**: nếu cấp 5V thì mức logic sẽ làm hỏng GPIO của OPi.
