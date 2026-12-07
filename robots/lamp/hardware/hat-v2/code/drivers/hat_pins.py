"""
HAT v2 (PCB_Lamp_Main_v2) trên OrangePi 4 Pro (A733 / sun60iw2) — bảng chân dùng chung.

Quy ước line GPIO (libgpiod):
  gpiochip0 = PA..PK  → line = bank*32 + n   (PA=0, PB=32, PC=64, PD=96, PE=128, ... PK=320)
  gpiochip1 = PL..PM  → line = n             (PL0 = 0, PL9 = 9 ...)

Số "pin" là số chân THẬT trên header 40 chân OrangePi (symbol H2 trong schematic đánh số
đảo chẵn/lẻ vì header hàn mặt dưới HAT — đừng lấy số trên schematic).

Trạng thái này đúng với board test SAU REWORK ngày 2026-12-02:
  - ENA_PWR (PD1) hàn cứng lên 3V3  → 12V_OUT luôn bật, PD1 chỉ được ĐỌC.
  - BT_3 = PL5 (pin 16); PCB sau đi thẳng vào PL5. Board test còn dây câu từ pin 15 (PK24, 1.8V) → KHÔNG đụng PK24.
  - PL9 + PL4 là 2 đầu của 1 công tắc gạt (chân giữa xuống GND).
"""

# (chip, line)
SW_POS1 = (1, 9)     # PL9  · pin 11 · công tắc gạt vị trí 1 (LOW = đang ở vị trí này)
SW_POS2 = (1, 4)     # PL4  · pin 7  · công tắc gạt vị trí 2 (LOW = đang ở vị trí này)
BT_2 = (1, 12)       # PL12 · pin 13 · nút nhấn, pull-up 10k trên HAT, LOW = nhấn
BT_3 = (1, 5)        # PL5  · pin 16 · nút nhấn, pull-up R18 3.3V, LOW = nhấn
TOUCH1 = (0, 99)     # PD3  · pin 35 · net TOUCH1, active-LOW (LOW = đang chạm), cần pull-up nội
TOUCH2 = (0, 98)     # PD2  · pin 33 · net TOUCH3, active-LOW, cần pull-up nội
FAN_TACHO = (0, 96)  # PD0  · pin 29 · open-collector, pull-up 10k, 2 xung / vòng
ENA_PWR = (0, 97)    # PD1  · pin 31 · CHỈ ĐỌC (đã nối cứng 3V3). KHÔNG BAO GIỜ set output.
MUTE_AMP = (0, 37)   # PB5  · pin 27 · OUTPUT: 1 = ampli TPA3138 mute/shutdown, 0 = chạy

# Chân dùng bằng peripheral (overlay), không claim bằng gpiod:
LED_SPI = (3, 0)                 # /dev/spidev3.0, MOSI = PE2 · pin 19 (overlay spi3-cs0-cs1-spidev)
FAN_PWM_CTRL = "2527000.pwm"     # pwm0, kênh 5 = PD5 · pin 32 (overlay pwm5)
FAN_PWM_CH = 5
I2C_CTRL = "2510000.i2c"         # twi0, SDA PB3 pin 3 / SCL PB2 pin 5 (overlay i2c0) → SEN63C @0x6B
UART7_DEV = "/dev/ttyS7"         # TXD7 PL6 pin 8 / RXD7 PL7 pin 10 (overlay uart7)

# CẤM claim / xuất mức:
FORBIDDEN = {
    (0, 97): "ENA_PWR nối cứng 3V3 — xuất 0 sẽ chập 3V3 xuống GND",
    (0, 344): "PK24 (pin 15) là chân 1.8V đang dính net 3.3V của PL5",
}

# USB — hub CH334P trên HAT (1a86:8091), 1 cáp USB từ OPi
USB_HUB_PORTS = {
    1: "Đầu đèn: camera UVC (qua cáp Type-C 24P)",
    2: "USB mic (voice)",
    3: "CH343P 1a86:55d3 → bus servo → /dev/ttyACM0",
    4: "USB DAC TTUM5686 (chỉ bản basic)",
}
USB_IDS = {
    "1a86:8091": "CH334 hub",
    "1a86:55d3": "CH343 servo UART",
    "2886:0019": "ReSpeaker Lite (bản ReSpeaker) — ALSA card 'Lite'",
}
