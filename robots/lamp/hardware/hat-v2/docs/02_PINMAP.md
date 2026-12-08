# 02 — Pinmap HAT v2 (bản cuối, sau rework 2026‑12‑02)

Board: **OrangePi 4 Pro (Allwinner A733 / sun60iw2)**, OS Orange Pi 1.0.6 Bookworm, kernel 5.15.147.
Code tham chiếu: [`code/drivers/hat_pins.py`](../code/drivers/hat_pins.py).

## Quy ước số line GPIO

| gpiochip | Port | Công thức line | Ví dụ |
|---|---|---|---|
| `gpiochip0` (`2000000.pinctrl`, 352 line) | PA … PK | `bank × 32 + n` (PA=0, PB=32, PC=64, PD=96, PE=128 … PK=320) | PD3 = 96+3 = **99**, PB5 = 32+5 = **37** |
| `gpiochip1` (`7025000.pinctrl`, 64 line) | PL, PM | `n` (số chân trong port) | PL9 = **9**, PL5 = **5** |

> Số **pin** dưới đây là số chân thật trên header 40 chân của OrangePi. Symbol H2 trong schematic HAT đánh số **đảo chẵn/lẻ** (header hàn mặt dưới), nên đừng đọc số trên schematic.

## Header 40 chân: các chân HAT dùng

| Pin | Port | chip / line | Net HAT | Hướng | Mức / logic | Chức năng |
|---|---|---|---|---|---|---|
| 1, 17 | — | — | 3V3 | nguồn | | 3V3 cho HAT |
| 2, 4 | — | — | 5V | nguồn **vào OPi** | | TPS5450 trên HAT cấp 5V cho OPi qua header (không cắm thêm nguồn USB‑C của OPi) |
| 3 | PB3 | — (I2C0 SDA) | SDA | I2C | pull‑up 4.7k trên HAT | SEN63C @ 0x6B |
| 5 | PB2 | — (I2C0 SCL) | SCL | I2C | pull‑up 4.7k | SEN63C |
| 7 | PL4 | chip1 / **4** | BT_MUTE | in | LOW = công tắc ở **vị trí 2** | Công tắc gạt, đầu 2 |
| 8 | PL6 | — (UART7 TX) | TXD7 | UART | 3.3V | `/dev/ttyS7` ra connector |
| 10 | PL7 | — (UART7 RX) | RXD7 | UART | 3.3V | `/dev/ttyS7` |
| 11 | PL9 | chip1 / **9** | SW_MODE | in | LOW = công tắc ở **vị trí 1** | Công tắc gạt, đầu 1 |
| 12 | PL8 | — | PIN12 | — | | dự phòng, chưa dùng |
| 13 | PL12 | chip1 / **12** | BT_2 | in | pull‑up 10k, LOW = nhấn | Nút 2 |
| 15 | PK24 | chip0 / 344 | (BT_3 cũ) | **KHÔNG DÙNG** | chân **1.8V** | Đã hàn nối sang pin 16. **Không claim, không xuất mức** |
| 16 | PL5 | chip1 / **5** | BT_3 (câu dây) | in | pull‑up R18 3.3V, LOW = nhấn | Nút 3 |
| 19 | PE2 | spidev3.0 MOSI | LED_W2812 | out | qua 74AHCT1G125 lên 5V | LED WS2812 |
| 27 | PB5 | chip0 / **37** | MUTE_AMP | **out** | **1 = ampli mute**, 0 = chạy; R1 kéo lên nên mặc định mute | TPA3138 SD#/FAULT# qua Q1 |
| 28 | PB4 | — | SCK | — | | dự phòng, chưa dùng |
| 29 | PD0 | chip0 / **96** | FAN_TACHO | in | open‑collector, pull‑up 10k, 2 xung/vòng | Tacho quạt |
| 31 | PD1 | chip0 / **97** | ENA_PWR | **chỉ đọc** | **đã hàn cứng 3V3** → luôn 1 | 12V_OUT luôn bật. **Cấm set output** |
| 32 | PD5 | pwm0 kênh 5 | FAN_PWM | PWM | 25 kHz, **đảo** (duty 100% = tắt) | Quạt 4 dây 5V |
| 33 | PD2 | chip0 / **98** | TOUCH3 → "**Touch 2**" | in | **pull‑up nội**, LOW = đang chạm | Pad touch 2 |
| 35 | PD3 | chip0 / **99** | TOUCH1 → "**Touch 1**" | in | **pull‑up nội**, LOW = đang chạm | Pad touch 1 |
| 37 | PD4 | chip0 / 100 | TOUCH2 | — | | **bỏ, không dùng** |
| 36, 38 | PD6, PD7 | chip0 / 102, 103 | ENC OUTA/OUTB | — | | Encoder EC11: **bỏ, không dùng** |
| 40 | PL13 | chip1 / 13 | ENC SW | — | | **bỏ, không dùng** |
| 6, 9, 14, 20, 25, 30, 34, 39 | — | — | GND | | | |

## Overlay (`/boot/orangepiEnv.txt`)

```
overlays=spi3-cs0-cs1-spidev i2c0 uart7 pwm5
```
Danh sách overlay **cấm** bật (vì đè lên chân HAT) có trong [`code/config/orangepiEnv_overlays.txt`](../code/config/orangepiEnv_overlays.txt). Script [`code/hat_test/setup_hat_test.sh`](../code/hat_test/setup_hat_test.sh) tự thêm overlay cần và xoá overlay cấm.

## USB (1 cáp USB từ OPi → hub CH334P `1a86:8091` trên HAT)

| Cổng hub | Thiết bị | VID:PID | Linux |
|---|---|---|---|
| 1 | Đầu đèn qua cáp Type‑C 24P: **camera UVC** | (ZVCAI USB_Camera) | `/dev/video0` |
| 2 | USB mic (voice) | vd. Jieli `4c4a:4155` | ALSA card `Device` |
| 3 | **CH343P** → bus servo | `1a86:55d3` | `/dev/ttyACM0` (`cdc_acm`) → symlink `/dev/lamp_servo` |
| 4 | USB DAC TTUM5686 (chỉ **bản basic**) | chưa có | card `lamp_dac` (udev) |
| — | **ReSpeaker Lite** (bản ReSpeaker, cắm cổng USB của OPi) | `2886:0019` | ALSA card `Lite` |

> Hub đang chạy ở USB 2.0 high‑speed. Camera, mic, servo và DAC dùng chung băng thông 480 Mbps của 1 cổng.
