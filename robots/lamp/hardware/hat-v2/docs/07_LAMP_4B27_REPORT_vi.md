# lamp-4b27, đèn HAT v2 đầu tiên: báo cáo test phần cứng (7–8/12/2026)

Bản tiếng Anh: [07_LAMP_4B27_REPORT.md](07_LAMP_4B27_REPORT.md)

## Kết luận

- **Từng linh kiện chạy riêng đều tốt:** quạt và tacho, các lệnh ghi ra vòng LED, loa và ampli, mic, CPU và tản nhiệt, bộ nhớ lưu trữ, camera ở mọi kích thước ảnh, cả năm servo khi stress, nguồn 12 V, SEN63C và hub USB.
- **Một lỗi: vòng LED sáng làm hỏng USB high-speed của hub khi camera đang stream.**
  - Khi vòng LED sáng, packet high-speed của camera đến nơi đã bị hỏng (`-71`), và số ảnh nguyên giảm từ 15 xuống còn 1 đến 14 mỗi giây ở mức trắng 20 %.
  - Sau 11 giây đến 8 phút, host tắt port của hub (`disabled by hub (EMI?)`). Hub, camera **và adapter servo** rớt khỏi USB, và hub chỉ lên lại ở 12 Mb/s.
  - Reset cả hai controller USB0 đưa cả ba lên lại đủ tốc độ trong khoảng 8 giây, 27 lần trên 27.
  - Lỗi cần có video của camera. Khi camera nghỉ hoặc đã đóng, vòng LED sáng chưa lần nào làm hub rớt (48 phút). Khi vòng LED tắt, camera stream 2.0 giờ không rớt lần nào, trong lúc SoC lên tới 95 °C, CPU tải tối đa, có cả loa và servo. Cả 28 lần hub rớt trong đêm đều bắt đầu khi vòng LED sáng và camera đang stream.
  - **Frame càng lớn, hub rớt càng sớm.** Test chạy camera với exposure cố định 20 ms, nên khi đèn văn phòng bật lên lúc khoảng 06:50, frame của camera lớn gấp đôi (khoảng 210 lên 450 kB). Từ đó hub rớt trong vòng một phút ở trắng 20 % (9 trên 12 lượt), so với khoảng một lần mỗi 5–8 phút stream khi văn phòng tối.
- **Không phải nguyên nhân:** nhiệt CPU, công suất tiêu thụ của Orange Pi, loa, servo, nguồn 12 V, đường data WS2812, và các lần reset USB0.
- **Nguyên nhân là dòng LED của vòng LED.** Mức hỏng theo tổng dòng, bất kể màu gì và bao nhiêu LED gánh dòng đó. Với cùng một mức vòng LED, số ảnh nguyên qua được thay đổi khoảng mười lần: 1.1–1.8 mỗi giây ở lần boot 7/12, 5–14 sau lần reboot lúc 05:01, và ít hơn khi đầu đèn còn ấm. Camera và vòng LED dùng chung 5 V và GND của đầu đèn qua cáp Type-C 24P; bước tiếp theo là đo chúng bằng oscilloscope.
- **Ý nghĩa với các đèn HAT v2 hiện nay:** mỗi khi lampOS bật vòng LED, ảnh bị hỏng, và chỉ trong vài phút hub rớt (trong vòng một phút khi frame lớn), kéo theo camera và bus servo.
- **Lần reboot theo kế hoạch cuối cùng mất 2 giờ** (07:46, `systemctl reboot`). Lần reboot lúc 05:01 lên lại trong vòng 2 phút; lần này đèn mất mạng đến 09:51. Log của đèn kết thúc bình thường lúc shutdown, nên đèn treo sau thời điểm đó (xem bên dưới).
- **Thêm một nguy hiểm của lampOS trên HAT v2:** lamp-controls đọc chân PD4 (không dùng, đang chập chờn) là nút reset (200 lần nhấn ảo trong 3.5 phút). Nhấn giữ 5 giây là xoá dữ liệu của người dùng. Trên 4b27, lamp-controls đang được giữ tắt.

## Đèn và bàn test

- **lamp-4b27:** HAT v2 (PCB_Lamp_Main_v2), bản ReSpeaker.
  - Board chủ: Orange Pi 4 Pro (sun60iw2), kernel 5.15.147. Image: lampOS build 17946.
  - lamp-body được giữ tắt trong mọi bài test (bằng một drop-in `ConditionPathExists`). lamp-update, unit `.path` của nó và lamp-voice đã được dừng.
- **Bàn test:** để hở, cánh tay đèn chuyển động tự do, ban đêm không có ai ở cạnh đèn. Quạt chạy tối đa, trừ khi bài test ghi khác.
- **Đo trên đèn:**
  - các thermal zone của SoC, xung nhịp CPU, và tacho quạt (line 96, 2 xung mỗi vòng);
  - 12 V của servo (thanh ghi 62 trên cả năm servo, chỉ đọc);
  - tốc độ của mọi thiết bị USB, đọc mỗi 0.25 giây;
  - log kernel;
  - bộ đếm stream của uvcvideo (debugfs) và trace FRAME của nó;
  - stream camera: số JPEG nguyên mỗi giây, cùng fps và số buffer bị bỏ của v4l2-ctl;
  - mức mic của ReSpeaker.
- **Không đo: đường 5 V.** Đèn không có cảm biến 5 V. Muốn đo 5 V ở đầu đèn cần đồng hồ đo hoặc oscilloscope.

## Linh kiện

| Linh kiện | Test | Kết quả |
|---|---|---|
| Quạt (pwm5, đảo; tacho ở line 96) | tắt, 40 %, tối đa, mỗi mức 60 giây | ✔ 0, 1740 và 5640–5970 rpm |
| Vòng LED (WS2812 trên SPI3) | đỏ, xanh lá, xanh dương và trắng ở 70 %; trắng 70 % trong 3 phút | ✔ mọi lệnh ghi đều OK. Chưa kiểm tra màu bằng mắt: không có ai ở cạnh đèn |
| Loa và ampli (TPA3138D2, MUTE_AMP ở PB5) | Canon in D ở 70 % trong 2 phút | ✔ ampli bỏ mute khi phát, và mic thu được tiếng |
| Mic (ReSpeaker Lite) | 60 giây im lặng, rồi phát nhạc | ⚠ CHECK: +12 dB so với nền im lặng −37.5 dBFS, dưới ngưỡng đạt 20 dB. AGC của ReSpeaker nâng nền im lặng và san đều các mức (ch0 = ch1), nên test này không đánh giá được. Ở trường hợp xấu nhất đầy đủ: nghe được 18 block, 0 lần thu lỗi |
| CPU và tản nhiệt | 8 nhân + 2 worker bộ nhớ trong 10 phút, quạt tối đa | ✔ SoC cao nhất 90.7 °C, 85 °C sau 149 giây. Xung nhịp giữ ở 1794/2002 MHz: không hạ xung |
| Bộ nhớ lưu trữ (`mmcblk1`) | đọc direct 1 GB, ghi 512 MB có fsync | ✔ đọc 68.8 MB/s, ghi 54.3 MB/s |
| Camera (ZVCAI `01da:5875`, hub port 1) | mỗi kích thước MJPG trong 60 giây, rồi 3264x2448 trong 10 phút | ✔ 15 fps ở 3264x2448 (14.98 JPEG nguyên mỗi giây trong 10 phút, 0 lỗi); 20 fps ở 2592x1944; 30 fps ở 1920x1080 trở xuống |
| Servo (5× STS3215 trên CH343P) | servo-stress trong 10 phút | ✔ PASS: 47 chu kỳ, tải cao nhất 23–38 %, 41–51 °C, 0 giây quá tải, 0 lần không tới vị trí đích. 823 lần đọc hụt (82 lần mỗi phút; các đèn khác: 19–70) |
| Nguồn 12 V | thanh ghi 62 của servo, mỗi 5 giây, suốt đêm | ✔ 12.0 V khi nghỉ, 11.6 V khi stress servo, thấp nhất 11.4 V (trường hợp xấu nhất đầy đủ) |
| Cảm biến không khí SEN63C (I2C0, 0x6B) | đọc một lần | ✔ PM2.5 84.5 µg/m³, 54.4 °C, 22.8 %RH, CO₂ 771 ppm, status 0. 54.4 °C là số cảm biến tự đo bên trong đèn đang ấm, không phải nhiệt độ phòng |
| Hub USB (CH334P) và link của camera ở đầu đèn | camera với từng tải | ✘ lỗi khi vòng LED sáng (bên dưới) |
| Pad touch, công tắc gạt, BT_2, BT_3 | cần thao tác tay | ✔ test bằng tay ngày 7/12 (các mục ở trên) |

## Camera rớt

### Diễn biến

Lần nào cũng theo cùng một trình tự:

1. **Trong lúc vòng LED sáng, stream đã hỏng sẵn.**
   - Ở mức trắng 20 %, mỗi giây chỉ có 1–2 JPEG nguyên đi qua, thay vì 15 (ở lần boot ngày 7/12; 5–12 sau lần reboot lúc 05:01, bên dưới).
   - uvcvideo đếm được 27–38 lần bắt đầu frame mỗi giây: các frame bị cắt ngắn.
   - Camera bật bit lỗi trong 1–4 header payload mỗi giây, và mỗi giây có 2–4 header không hợp lệ.
   - Bus vẫn truyền khoảng 8000 packet mỗi giây.
2. **Rồi sau 20 giây đến 6 phút, hub rớt:**
   ```
   usb 5-1.1: Non-zero status (-75) in status completion handler.   babble on the camera's status endpoint
   usb usb5-port1: disabled by hub (EMI?), re-enabling...            the host disables the hub's port (within 3 ms of the -75, in either order)
   usb 5-1: USB disconnect ... 5-1.1 ... 5-1.3                       the hub, the camera, the servo adapter
   usb 5-1: device descriptor read/64, error -110                    high-speed retries time out
   ```
3. **Hub không lên lại ở high-speed, kể cả khi vòng LED đã tắt.** Mọi lần thử lại đều timeout (`-110`). Nếu để yên (L2.1), kernel bỏ cuộc sau 65 giây, và hub lên lại ở full-speed (12 Mb/s) trên OHCI companion. Ở tốc độ đó camera không stream được.
4. **Reset controller USB0 đưa tất cả lên lại.** Tắt rồi bật `ehci_enable` và `ohci_enable` thì hub, camera và adapter servo lên lại ở 480, 480 và 12 Mb/s trong khoảng 8 giây, 27 lần trên 27.
   - VBUS vẫn bật trong lúc đó: `usb0-vbus` là regulator cố định.
   - Vậy reset này xoá được một thứ mà các lần reset port của kernel không xoá được, mà không cắt nguồn của hub. Thứ đó nằm ở controller hoặc PHY của Orange Pi, hoặc ở hub, vốn không có host trong 3 giây. Test 5 bên dưới sẽ cho biết là bên nào.
   - Các lần reset port và "power cycle" của chính kernel không xoá được nó.

### Không phải nguyên nhân

| Nghi vấn | Test | Kết quả |
|---|---|---|
| Nhiệt CPU | L2.2: CPU 1 → 8 nhân + bộ nhớ, SoC lên 89.8 °C. L2.4: tắt quạt + 2 nhân, SoC lên 85 °C | sạch: 15 fps, 0 lỗi |
| Công suất tiêu thụ của Orange Pi | L2.2: 8 nhân + 2 worker bộ nhớ | sạch |
| Loa | L2.3: Canon in D ở 70 % trong 5 phút | sạch |
| Servo và bus 12 V | L2.3: stress servo trong 6 phút, 12 V xuống 11.6 V | sạch |
| Đường data WS2812 | A1: data SPI ở 100 Hz khi LED tắt | sạch |
| Nhiệt lúc rớt | L2.5 ×3: vòng LED 20 % từ lúc SoC còn mát | rớt khi SoC ở 48–54 °C |
| **Mọi thứ trừ vòng LED** | hw-root F: camera ở 3264x2448 trong 30 phút, CPU tải tối đa (tới ngưỡng bảo vệ 95 °C ở phút 14), Canon in D ở 70 %, stress servo và mic; vòng LED tắt | **sạch**: 15.0 JPEG nguyên/s, 0 bit lỗi, 0 header không hợp lệ, không rớt. 12 V xuống 11.4 V, SoC lên tới 95.4 °C, có hạ xung |

### Nguyên nhân: vòng LED sáng

| Vòng LED | JPEG nguyên/s | Bit lỗi /s | Hub rớt |
|---|---|---|---|
| tắt | 14.9–15.0 | 0 | không rớt trong 2.0 giờ |
| trắng 20 % (L2.1, L2.5 ×3) | 1.2–1.8 | 1.2–1.3 | sau 62, 287, 242 và 340 giây |
| trắng 20 %, 35 %, 50 % + CPU tải tối đa (L3.1) | 1.5, 1.0, 1.0 | 1.3, 1.9, 3.4 | không rớt trong 150 giây mỗi mức |
| trắng 70 % + CPU tải tối đa (L3.1) | 0.8 | – | sau 21 giây |
| trắng 70 % + CPU tải tối đa + loa (L3.2) | 1.0 | – | sau 65 giây |
| trường hợp xấu nhất đầy đủ ở 3264x2448, 1280x720, 640x480 (L3.3) | 1.5, 6.1, 6.3 (bình thường: 15, 30, 30) | – | sau 19, 34 và 93 giây |

### Phần nào của vòng LED gây lỗi (hw-root A1)

Mỗi điều kiện giữ trong 60 giây, camera ở 3264x2448, giữa các điều kiện tắt vòng LED 15 giây. "Dòng" tính theo đơn vị LED: một LED sáng trắng tối đa là 1. Theo mức điển hình 12 mA mỗi kênh của WS2812, một đơn vị khoảng 36 mA; số này cần đo bằng đồng hồ.

| Vòng LED | Dòng (đơn vị) | JPEG nguyên/s | Frame uvc/s | Bit lỗi /s | Header không hợp lệ /s |
|---|---|---|---|---|---|
| tắt | 0 | 14.9 | 15.0 | 0 | 0 |
| chỉ data SPI ở 100 Hz, LED tắt | 0 | 14.9 | 15.0 | 0 | 0 |
| 32 LED trắng 1 % | 0.3 | 15.1 | 15.0 | 0 | 0 |
| 32 LED trắng 2 % | 0.6 | 14.6 | 15.2 | 0.03 | 0.05 |
| 1 LED trắng 70 % | 0.7 | 14.8 | 15.0 | 0 | 0 |
| 32 LED trắng 5 % | 1.6 | 6.8 | 19.1 | 0.43 | 0.71 |
| 4 LED trắng 70 % | 2.8 | 3.0 | 21.2 | 0.57 | 1.15 |
| 32 LED trắng 9 % | 2.9 | 3.4 | 21.7 | 0.68 | 1.28 |
| 32 LED trắng 10 % | 3.2 | 3.0 | 21.9 | 0.58 | 1.27 |
| 8 LED trắng 70 % | 5.6 | 1.5 | 24.9 | 0.78 | 1.73 |
| 32 LED trắng 18 % | 5.8 | 1.8 | 29.9 | 1.22 | 2.11 |
| 32 LED trắng 20 %, gửi một lần | 6.4 | 1.3 | 27.9 | 1.24 | 2.15 |
| 32 LED trắng 20 %, gửi lại ở 100 Hz | 6.4 | 1.2 | 28.1 | 1.00 | 2.26 |
| 32 LED đỏ 70 % | 7.5 | 1.0 | 27.5 | 1.89 | 2.53 |
| 32 LED xanh lá 70 % | 7.5 | 1.2 | 28.6 | 1.93 | 2.49 |
| 32 LED xanh dương 70 % | 7.5 | 1.2 | 30.1 | 2.86 | 2.97 |
| 16 LED trắng 70 % | 11.2 | 1.1 | 35.1 | 2.11 | 2.68 |
| 32 LED trắng 35 % | 11.2 | 1.0 | 34.5 | 2.54 | 3.57 |
| 32 LED trắng 70 %, gửi một lần | 22.4 | 0.7 | 36.7 | 4.24 | 3.89 |

- **Do dòng LED, không phải do đường data.** Riêng data SPI, ở 100 Hz khi LED tắt, thì sạch. Vòng LED bật sáng một lần, sau đó không gửi data nữa, vẫn làm hỏng stream. Gửi lại ở 100 Hz không thay đổi gì.
- **Do tổng dòng, không phải do số LED gánh dòng đó.** 4 LED ở 70 % giống 32 LED ở 9 % (3.0 và 3.4 JPEG nguyên/s); 8 LED ở 70 % giống 32 LED ở 18 %; 16 LED ở 70 % giống 32 LED ở 35 %. Nhiều LED đóng cắt cùng lúc hơn không làm lỗi nặng hơn.
- **Màu không quan trọng.** Chỉ riêng đỏ, xanh lá hay xanh dương ở 70 % đều tương đương trắng ở khoảng 20–35 %.
- **Lỗi bắt đầu từ dòng thấp và tăng theo dòng.** Sạch ở 1 %. Lỗi đầu tiên ở 2 %. Mất một nửa stream ở 5 %, và bốn phần năm ở 10 %. Bit lỗi tăng gần như tỉ lệ với dòng, lên tới 4.2 mỗi giây ở 70 %. Trong A1, hub không rớt lần nào trong 60 giây (lần lặp lại, A2, có bốn lần rớt, bên dưới); ở lần boot ngày 7/12, phải mất vài phút ở 20 % (L2.5), hoặc thêm tải, hub mới rớt.
- **Không phải do ánh sáng chiếu vào cảm biến ảnh.** Ảnh chụp khi vòng LED sáng cho thấy cùng cảnh tối ban đêm như khi tắt: ánh sáng của vòng LED không lọt vào khung hình của camera. Nhưng các frame lúc vòng LED sáng bị cắt thành các dải lặp lại, có vệt sọc. Dữ liệu bị mất hoặc bị hỏng trên đường đi từ camera. (Ánh sáng của căn phòng thì tác động theo cách khác: nó làm frame lớn hơn, và frame lớn làm hub rớt sớm hơn; xem hw-drift bên dưới.)

| Vòng LED tắt (02:15) | Vòng LED trắng 20 % (02:31) |
|---|---|
| ![Ảnh camera khi vòng LED tắt](img/4b27-camera-ring-dark.jpg) | ![Ảnh camera khi vòng LED ở 20 %: cùng cảnh tối, bị cắt thành các dải lặp lại](img/4b27-camera-ring-20.jpg) |

- **Chỉ cây USB của hub trên HAT bị ảnh hưởng.** ReSpeaker (480 Mb/s trên bus USB còn lại của Orange Pi) giữ 480 Mb/s suốt từng giây của đêm, qua mọi lần vòng LED sáng và mọi lần rớt.

### Hub rớt cần có stream của camera (hw-root E)

| Vòng LED, mỗi mức 5 phút | Camera | Kết quả |
|---|---|---|
| trắng 20 % | nghỉ (đã đóng) | giữ được: hub và camera ở 480 Mb/s suốt thời gian test |
| trắng 70 % | nghỉ (đã đóng) | giữ được |
| trắng 70 % | stream 640x480 | giữ được, nhưng stream hỏng: 4.1 JPEG nguyên/s trên 30, mỗi giây 0.9 bit lỗi và 12.8 header không hợp lệ |

- Khi camera đóng, camera không gửi gì, và vòng LED ở 70 % không làm hub rớt trong 5 phút. Khi camera đang stream, cùng vòng LED đó làm hub rớt trong 19–93 giây khi có tải (L3.1–L3.3).
- Vậy vòng LED không tự làm sập link của chính hub. Lỗi rớt đến qua stream của camera.
- Hub rớt càng sớm khi dòng của vòng LED, kích thước frame và tải khác càng lớn. Chỉ vòng LED 20 % ở 3264x2448: sau 62–340 giây. Mọi tải cùng lúc với vòng LED 70 %: sau 19 giây ở 3264x2448, 34 giây ở 1280x720, 93 giây ở 640x480. Chỉ vòng LED 70 % ở 640x480: không rớt trong 5 phút.

### Lỗi gì trên đường truyền (hw-root B, bật trace uvcvideo)

Mỗi điều kiện 60 giây, camera ở 3264x2448 (khoảng 8000 packet iso mỗi giây):

| Điều kiện | Packet iso bị mất | Frame bị cắt ngắn (không có dấu kết thúc) | Bit lỗi của camera | Payload bị bỏ do mất đồng bộ |
|---|---|---|---|---|
| vòng LED tắt | 1 | 0 | 0 | 7494 (các packet rỗng mà camera luôn gửi) |
| vòng LED trắng 20 % | **2407** (40 mỗi giây) | 358 | 67 | 32323 |
| vòng LED trắng 70 % | **4039** (67 mỗi giây) | 582 | 313 | 40333 |
| CPU tải tối đa, vòng LED tắt | 1 | 0 | 0 | 7502 |

- **Mọi packet bị mất đều là transaction error** (`-71`: lỗi CRC, lỗi bit-stuffing hoặc không có trả lời). Không packet nào là host overrun hay lỡ slot: Orange Pi không bị trễ, và tải CPU không làm thay đổi gì. Packet high-speed của camera đến nơi đã bị hỏng.
- Mỗi packet mất làm hỏng frame chứa nó: frame bị cắt ngắn hoặc bị đánh dấu lỗi, và uvcvideo bỏ các payload cho tới khi frame sau bắt đầu. Vì vậy mỗi giây chỉ có 1–2 JPEG nguyên đi qua.
- Camera cũng tự bật bit lỗi của nó, 1–5 lần mỗi giây. Lỗi này có thể do nhiễu bên trong camera, hoặc do camera lỡ các lần poll của host trên cùng đường dây. Các bài test bằng oscilloscope bên dưới sẽ phân biệt hai khả năng này.

### Ảnh nhỏ hơn cũng không cứu được (hw-root C)

Mỗi kích thước 60 giây, lúc vòng LED tắt rồi lúc vòng LED trắng 35 %:

| Kích thước | JPEG nguyên/s, tắt | JPEG nguyên/s, trắng 35 % | Bit lỗi /s | Header không hợp lệ /s | Hub |
|---|---|---|---|---|---|
| 3264x2448 (15 fps) | 15.1 | 1.0 (6 %) | 2.29 | 3.2 | giữ được |
| 1920x1080 (30 fps) | 28.7 | 4.7 (16 %) | – | – | **rớt sau 50 giây** |
| 1280x720 (30 fps) | 30.1 | 5.4 (18 %) | 0.9 | 7.3 | giữ được |
| 640x480 (30 fps) | 29.8 | 5.5 (18 %) | 0.63 | 9.6 | giữ được |

Frame nhỏ cần ít packet hơn, nên có thêm vài frame đi qua nguyên vẹn. Nhưng kể cả ở 640x480, cứ năm frame thì mất bốn.

### Khi tải nặng (hw-root D)

CPU tải tối đa, vòng LED trắng 70 % (gửi lại mỗi 5 giây) và Canon in D ở 70 %, tối đa 8 phút:

| Camera | Kết quả |
|---|---|
| nghỉ (đã đóng) | **giữ được 8 phút**, SoC lên tới 92.6 °C |
| 640x480 | rớt sau 354 giây. Ngưỡng bảo vệ 95 °C đã dừng tải CPU 79 giây trước đó, nên lúc rớt SoC ở 58 °C |
| 3264x2448, bật trace | rớt sau 156 giây. Mất 9413 packet (`-71`), khoảng 60 mỗi giây |

- **Camera nghỉ thì chưa lần nào rớt:** tính cả E, 18 phút vòng LED sáng mà không rớt. Khi stream thì rớt ở cả hai kích thước.
- **Những giây cuối trước khi rớt:** buffer của kernel còn giữ 3 giây trước lần rớt ở 3264x2448. Packet mất đều đặn 36–108 mỗi giây, không tăng dần. Rồi trong vòng 3 ms, transfer status của camera lỗi babble (`-75`) và host tắt port của hub. Thứ tự không cố định (D: `-75` trước 0.16 ms; A2 lúc 05:06: port trước 2 ms), và một lần rớt trong A2 (16 LED ở 70 %) hoàn toàn không có `-75`. Vậy `-75` là một phần của cùng sự kiện, không phải nguyên nhân.
- Vậy mỗi lúc vòng LED sáng đều có khả năng mất hub, và khả năng đó tăng theo dòng của vòng LED.

### Sau khi rớt: cách lên lại (hw-root G)

- **Đối chứng, PWM của quạt:** một tải đóng cắt trên chính 5 V của HAT (quạt 40 % trong 2 phút, vòng LED tắt). Sạch: 15.0 JPEG nguyên/s, 0 lỗi. Tải đóng cắt ở phía HAT không gây hại; chỉ vòng LED ở đầu đèn mới gây hại.
- **G #1:** CPU tải tối đa, vòng LED 70 % và Canon in D: hub rớt sau 129 giây. Vòng LED tắt ngay, rồi không làm gì trong 120 giây.
  - Các lần thử lại của chính kernel ở high-speed đều lỗi trong 65 giây. Sau đó kernel chuyển port sang controller OHCI companion, và hub cùng camera lên lại ở full-speed (12 Mb/s), quá chậm cho video của camera.
  - Tiếp theo, chỉ tắt rồi bật EHCI, để OHCI vẫn bật. Driver EHCI của vendor không khởi động lại được (`can't setup: -110`, rồi `usb_add_hcd failed`). Từ đó host không còn controller high-speed, và hai lần reset USB0 đầy đủ vẫn để mọi thứ ở 12 Mb/s.
  - Đây là giới hạn của driver trong kernel BSP (5.15.147-sun60iw2), không phải lỗi hub. Lần chạy này reboot đèn, theo kế hoạch cho trường hợp camera không lên lại, và bỏ qua G #2. Sau reboot (05:01, lên lại sau 67 giây), EHCI khởi động mới đưa hub và camera lên lại ở 480 Mb/s.
- **Vậy link không tự lành,** kể cả khi vòng LED đã tắt. Cần reset cả hai controller USB0 cùng lúc; cách này đưa link lên lại cả 18 lần nó được thử trước tiên (9 lần trong hw-night, 9 lần trong hw-root).
- Mỗi lần reset controller cũng in ra một cảnh báo kernel (`_regulator_put`, từ `sunxi_rmmod_ohci` và `sunxi_rmmod_ehci`). Cảnh báo này cũng in ra ở các lần reset thành công, nên nó vô hại.

### Lặp lại sau reboot (hw-root A2)

A2 chạy lại danh sách của A1 lúc 05:02–05:28, ngay sau reboot. Số JPEG nguyên mỗi giây (trên 15); với lượt thử làm hub rớt, tính tới lúc rớt:

| Vòng LED | Đơn vị LED | A1 (02:51) | A2 (sau reboot) | Hub ở A2 |
|---|---|---|---|---|
| tắt | 0 | 14.9 | 15.0 | giữ được |
| chỉ data SPI, 100 Hz | 0 | 14.9 | 15.1 | giữ được |
| trắng 1 % | 0.3 | 15.1 | 14.9 | giữ được |
| trắng 2 % | 0.6 | 14.6 | 14.6 | giữ được |
| 1 LED 70 % | 0.7 | 14.8 | 14.8 | giữ được |
| trắng 5 % | 1.6 | 6.8 | 14.1 | giữ được |
| 4 LED 70 % | 2.8 | 3.0 | 13.0 | giữ được |
| 32 LED 9 % | 2.9 | 3.4 | 12.0 | giữ được |
| trắng 10 % | 3.2 | 3.0 | 11.6 | giữ được |
| 8 LED 70 % | 5.6 | 1.5 | 7.8 | **rớt sau 21 giây** |
| 32 LED 18 % | 5.8 | 1.8 | 7.9 | giữ được |
| trắng 20 %, gửi một lần | 6.4 | 1.3 | 8.4 | **rớt sau 39 giây** |
| trắng 20 %, 100 Hz | 6.4 | 1.2 | 8.7 | giữ được |
| đỏ 70 % | 7.5 | 1.0 | 6.6 | giữ được |
| xanh lá 70 % | 7.5 | 1.2 | 5.4 | giữ được |
| xanh dương 70 % | 7.5 | 1.2 | 4.9 | giữ được |
| 16 LED 70 % | 11.2 | 1.1 | 2.7 | **rớt sau 22 giây** |
| 32 LED 35 % | 11.2 | 1.0 | 2.5 | **rớt sau 46 giây** |
| trắng 70 %, gửi một lần | 22.4 | 0.7 | 0.9 | giữ được |

- **Tổng dòng vẫn quyết định.** 4 LED ở 70 % giống 32 LED ở 9 % (13.0 và 12.0); 8 LED ở 70 % giống 32 LED ở 18 % (7.8 và 7.9); 16 LED ở 70 % giống 32 LED ở 35 % (2.7 và 2.5).
- **Cả hai lần, xanh dương đều là màu tệ nhất** (bit lỗi 2.86 so với khoảng 1.9 mỗi giây ở A1; 1.10 so với khoảng 0.6 ở A2). LED xanh dương cần điện áp cao nhất, nên driver của chúng sẽ chịu ảnh hưởng đầu tiên nếu 5 V ở đầu đèn bị sụt. Đây là gợi ý cho lúc đo oscilloscope, chưa phải bằng chứng.
- **Nhưng sau reboot, cần dòng lớn khoảng bốn lần mới gây cùng mức hỏng.** Lỗi đầu tiên dời từ 0.6 đơn vị LED (trắng 2 %) lên khoảng 2.8. Từ 1.6 đến 6.4 đơn vị, stream giữ được 8–14 JPEG nguyên mỗi giây thay vì 1–7. Từ 11 đơn vị trở lên, cả hai lần chạy đều hỏng.
- **Và hub rớt dễ hơn:** 4 trong 19 lượt thử của A2 làm hub rớt trong 60 giây, ở giây 21–46, ở mức 5.6–11.2 đơn vị. Không lượt nào trong 19 lượt của A1 làm hub rớt. Vậy mất packet và hub rớt không phải cùng một sự kiện: mất ít packet hơn, nhưng rớt lại sớm hơn.
- **Những thứ không đổi:**
  - Code của lượt thử giống nhau.
  - SPI của vòng LED vẫn ở 6.4 MHz (đọc lại từ thiết bị).
  - Ampli vẫn mute: pull-up trên board của MUTE_AMP giữ chân này ở mức cao.
  - Các lượt thử lúc vòng LED tắt đều sạch ở cả hai lần chạy.
  - lampOS chạy lên cùng lần reboot. Hai service của nó có đụng tới phần điều khiển vòng LED hoặc GPIO của HAT là lamp-expression và lamp-controls; cả hai đã được dừng chậm nhất lúc 05:06, và các lượt thử sau đó vẫn cho thấy cùng mức dịch chuyển.
- **Thứ đã đổi: lần boot.** A1 chạy 8 giờ sau lần boot ngày 7/12, sau 9 lần reset USB0, mỗi lần là một lần probe mới driver EHCI và OHCI của vendor. A2 chạy 1–27 phút sau lần reboot lúc 05:01. Hai bài test tiếp theo tìm xem yếu tố nào quan trọng.

### Không có video thì hub giữ được (hw-root H)

| Camera | Vòng LED và tải | Kết quả |
|---|---|---|
| mở sẵn, không stream (đang thức; uvcvideo poll endpoint status của nó) | trắng 70 %, CPU tải tối đa, Canon in D, 10 phút | **giữ được**; SoC lên tới 94 °C |
| đã đóng (USB suspend) | như trên, 20 phút | **giữ được**; ngưỡng bảo vệ dừng tải CPU ở 95.2 °C |
| stream 3264x2448 | chỉ trắng 20 %, tối đa 8 phút | rớt sau 482 giây (trước đó 6.9 JPEG nguyên/s) |
| stream 3264x2448 | như trên, chạy lại | rớt sau 112 giây (trước đó 5.7 JPEG nguyên/s) |

- **48 phút vòng LED sáng mà camera không stream, không rớt lần nào** (E, lượt thử camera nghỉ của D, và H). Khi stream ở trắng 20 %, đêm nay hub rớt bảy lần, sau 39 giây đến 8 phút.
- Vậy lỗi rớt cần video của camera: các packet isochronous lớn của nó. Một camera có nguồn, đang thức, trên link rảnh thì chịu được dòng của vòng LED.

### Reset USB0 không làm link yếu đi (hw-extra X)

Ngay sau hw-root: trắng 20 % ở 100 Hz trong 60 giây, như ở A1 và A2, chạy hai lần sau mỗi đợt reset USB0 (camera đóng trong lúc reset):

| Số lần reset USB0 từ lần boot lúc 05:01 | JPEG nguyên/s | Bit lỗi /s | Header không hợp lệ /s |
|---|---|---|---|
| vòng LED tắt | 15.0 | 0 | 0 |
| 6 (sau các lần rớt của A2 và H) | 6.5, 5.2 | 0.65, 0.88 | 0.86, 0.73 |
| 11 (thêm 5) | 5.9, 5.7 | 0.53, 0.82 | 0.75, 0.52 |
| 21 (thêm 10) | 6.9, 5.8 | 0.37, 0.71 | 0.33, 0.60 |
| vòng LED tắt, lúc cuối | 15.0 | 0 | 0 |

- **Reset không thay đổi gì.** Ở 21 lần reset kể từ lần boot, nhiều hơn 9 lần trước A1, vòng LED 20 % vẫn để 6 JPEG nguyên mỗi giây đi qua, so với 1.2 của A1. Không lượt thử nào làm hub rớt.
- Cả 15 lần reset đều đưa camera, hub và adapter servo lên lại ở 480, 480 và 12 Mb/s trong khoảng 7 giây.
- **Nhưng cũng không về được mức 8.5 của A2.** Trắng 20 % cho 8.4–8.7 lúc năm phút sau boot, rồi 5.2–6.9 ở mọi lượt thử từ 06:03, sau 30 phút vòng LED 70 % và CPU tải tối đa của H.
- Vậy giữa A1 và A2 có thứ khác đã thay đổi, không phải các lần reset. Bài test cuối cùng (bên dưới) cho thấy độ ấm của đầu đèn có ảnh hưởng; còn vì sao lần boot 7/12 thấp như vậy thì vẫn chưa rõ.

### Độ ấm làm đổi mức hỏng ảnh, ánh sáng phòng làm đổi lúc hub rớt (hw-drift)

Test cuối chạy lượt thử của hw-root, không đổi gì: trắng 20 % ở 100 Hz trong 60 giây, camera ở 3264x2448 với exposure cố định 20 ms, như mọi lần stream trong đêm. Hai lượt thử mỗi 10 phút, giữa các cặp thì camera đóng và vòng LED tắt (D1):

| Bắt đầu | Uptime | JPEG nguyên/s, #1 và #2 | Bit lỗi của camera /s | Hub |
|---|---|---|---|---|
| 06:31 | 90 phút | vòng LED tắt: 15.0 | 0 | giữ được |
| 06:33 | 91 phút | 8.3, 7.2 | 0.58, 0.68 | giữ được |
| 06:43 | 101 phút | 12.0, 9.2 | 0.30, 0.67 | giữ được |
| 06:53 | 111 phút | 11.3, 10.4 | –, 0.41 | **rớt sau 35 giây** (#1) |
| 07:03 | 121 phút | 11.8, 11.3 | – | **rớt sau 61 giây** (#1) và **sau 14 giây** (#2) |
| 07:13 | 131 phút | 12.8, 10.3 | 0.05, – | **rớt sau 16 giây** (#2) |
| 07:23 | 141 phút | 13.8, 13.2 | – | **rớt sau 14 giây** (#1) và **sau 43 giây** (#2) |
| 07:33 | 151 phút | 12.4, 12.1 | – | **rớt sau 21 giây** (#1) và **sau 47 giây** (#2) |
| 07:43 | 161 phút | 12.7, 12.0 | –, 0.07 | **rớt sau 30 giây** (#1) |

Dấu gạch: không có số liệu, vì camera đã mất khi lượt thử kết thúc.

- **Ảnh tốt dần khi đầu đèn nguội.** H để lại đầu đèn còn ấm: sau 30 phút vòng LED ở 70 % (với CPU tải tối đa), trắng 20 % chỉ cho 5–7 JPEG nguyên mỗi giây. Khi vòng LED tắt giữa các cặp, lượt đầu của mỗi cặp tăng từ 8.3 lúc 06:33 lên 12–14 từ 06:43 trở đi, trong khi SoC vẫn ở 52–62 °C. Ở cả 7 cặp đủ hai lượt, lượt thứ hai, chạy ngay sau 60 giây vòng LED sáng của lượt đầu, đều kém hơn.
- **Đèn văn phòng bật lên trong khoảng 06:45 đến 06:53.** Với vòng LED ở 20 %, frame của camera tăng từ khoảng 208 kB lên 445 kB: với exposure cố định, phòng sáng cho ảnh sáng hơn và nhiều chi tiết hơn, nên nén kém hơn. Từ 06:53, các lượt thử có ảnh tốt nhất trong đêm, nhưng hub rớt ở 9 trên 12 lượt, sau 14–61 giây. Ở 4 lượt thử trước đó của D1, hub không rớt lần nào.
- **R và lần reboot.** Khoảng 07:46, R đặt saturation của camera lệch một bước khỏi mặc định, reset USB0, rồi reboot đèn bằng `systemctl reboot`, giống lần reboot lúc 05:01 (lần đó đèn lên lại trong vòng 2 phút). Reset USB0 đưa saturation về lại mặc định, tức là reset này khởi động lại camera, như khi vừa cấp nguồn. Sau đó lần reboot mất 2 giờ: log của đèn kết thúc bình thường lúc 07:46:13, và đèn lên lại lúc 09:51 (theo uptime). Không có ghi nhận nào cho biết đèn treo lúc tắt hay lúc khởi động, và có ai tắt bật nguồn hay không.
- D2 không chạy, vì đèn lên lại sau giờ dừng cứng 08:45. Nếu chạy, D2 sẽ gồm: cặp lượt thử sau reboot; trắng 20 % ở 640x480, và ở 3264x2448 với exposure 5 ms, trong cùng ánh sáng; làm ấm đầu đèn bằng vòng LED rồi chạy các cặp lượt thử khi nguội; và camera stream với vòng LED tắt trong văn phòng đã bật đèn.

### Hub rớt không đi theo mức hỏng ảnh

Mọi lượt thử trong đêm chỉ có vòng LED trắng 20 % và camera ở 3264x2448:

| Lúc | Số lượt | Số phút vòng LED sáng | Số lần hub rớt | Một lần rớt mỗi | JPEG nguyên/s, khoảng (trung vị) |
|---|---|---|---|---|---|
| Lần boot 7/12, văn phòng tối | 7 | 18.8 | 4 | 4.7 phút | 1.1–1.8 (1.3) |
| Sau lần reboot 05:01, văn phòng tối | 14 | 22.7 | 3 | 7.6 phút | 5.2–12.0 (6.9) |
| Đèn văn phòng bật, từ 06:53 | 12 | 8.0 | 9 | 53 giây | 10.3–13.8 (12.1) |

- Khi văn phòng tối, hub rớt khoảng một lần mỗi 5–8 phút stream, ở cả hai lần boot, dù ảnh sau reboot tốt hơn năm lần.
- Khi đèn văn phòng bật, hub rớt trong vòng một phút, đúng lúc ảnh tốt nhất trong đêm.
- Vậy vòng LED gây ra hai việc. Dòng của nó làm hỏng packet của camera, khiến ảnh bị hỏng; hỏng bao nhiêu là tùy độ ấm của đầu đèn, và tùy một yếu tố nào đó của lần boot 7/12. Và nó làm sập port của hub, sớm hơn nhiều khi frame lớn.
- Camera gửi một packet mỗi microframe (8000 packet mỗi giây, 132 trong số đó rỗng, ở mọi lượt thử trong đêm). Nên cùng frame rate, frame lớn hơn nghĩa là packet dài hơn trên đường truyền: khoảng 860 byte mỗi packet thay vì 400.
- Các lượt thử trước đó trong đêm cũng cho thấy như vậy, mỗi trường hợp một lượt: ở worst case đầy đủ (L3.3), camera trụ được 19 giây ở 3264x2448, 34 giây ở 1280x720 và 93 giây ở 640x480; dưới tải nặng của hw-root D, 156 giây ở 3264x2448 và 354 giây ở 640x480.
- Cái gì nối kích thước frame với lúc hub rớt thì chưa rõ. Phòng sáng với camera ở 3264x2448 làm hub rớt trong vòng một phút, nên đây là setup nhanh cho các test oscilloscope.

## Nhiệt

- **CPU tải tối đa (8 nhân + 2 worker bộ nhớ), quạt tối đa, 10 phút:** từ 57.7 °C lên 80 °C sau 64 giây, 85 °C sau 149 giây và 90 °C sau 320 giây. Cao nhất 90.7 °C. Xung nhịp giữ ở 1794/2002 MHz: không hạ xung.
- **Tắt quạt, 2 nhân:** từ 57 °C lên 85 °C trong khoảng 4 phút (bài test dừng ở đó). Nhân nhỏ ở 416 MHz khi tải 1–2 nhân là do governor cho các nhân không dùng nghỉ, không phải hạ xung.
- **Mọi tải cùng lúc:** với mọi tải trừ vòng LED (hw-root F), SoC giữ ở 84–91 °C, và thỉnh thoảng nhân nhỏ tụt xuống 1612 MHz. Ở phút 14, SoC chạm 95.4 °C và ngưỡng bảo vệ dừng tải CPU. Lần chạy 3 (7/12, 40 phút với mọi tải) lên tới 95.1 °C, nhân nhỏ bị hạ xung xuống 1508 MHz.
- **Quạt:** 0 rpm khi tắt, 1740 rpm ở 40 %, 5640–6000 rpm khi tối đa.
- **Nhiệt không ảnh hưởng tới camera.** SoC ở 89.8 °C mà stream vẫn sạch (L2.2), và các lần rớt xảy ra ở 48 °C khi bắt đầu từ lúc còn mát (L2.5).
- Với vỏ đèn: chỉ riêng CPU tải tối đa, SoC đã vượt 90 °C sau khoảng 5 phút, kể cả khi quạt chạy tối đa.

## Tiếp theo: các phép đo trực tiếp

Theo thứ tự sau:

1. **Đo dòng của vòng LED bằng đồng hồ** ở trắng 5 %, 20 % và 70 %, mắc nối tiếp với đường 5 V của vòng LED. Phép đo này đổi các đơn vị LED ở trên ra ampe.
2. **Đo đầu đèn bằng oscilloscope.** Đo 5 V và GND của camera, mỗi đường so với GND của HAT, khi vòng LED tắt, rồi ở trắng 20 % và 70 %. Tìm độ lệch DC và ripple ở tần số PWM của LED. Nếu có sẵn probe vi sai, đo thêm D+/D− ở camera.
3. **Tách nguồn của vòng LED.** Cấp cho vòng LED 5 V từ nguồn lab, có đường GND về riêng, không đi qua cáp đầu đèn. Rồi chạy vòng LED ở 70 % với camera ở 3264x2448. Nếu stream giữ được 15 JPEG nguyên mỗi giây, thì xác nhận lỗi do đường dùng chung.
4. **Danh sách của chính nhóm HAT** (`01_PHAN_CUNG` §3.3): cấp 5 V ngoài cho camera; cáp Type-C có cặp xoắn.
5. **Bên nào giữ lỗi.** Sau một lần rớt, khi hub đã lên lại ở 12 Mb/s, rút ra cắm lại cáp USB giữa Orange Pi và HAT, không reset host. Nếu hub lên lại ở 480 Mb/s, lỗi nằm ở hub hoặc link, và một switch trên nguồn của hub có thể xoá được lỗi. Nếu không, lỗi nằm ở USB PHY của Orange Pi, và chỉ reset host mới xoá được.
6. **Yếu tố nào quyết định biên độ an toàn.** Cùng một lượt thử, trắng 20 % trong 60 giây, cho 1.1 đến 14 ảnh nguyên mỗi giây trong suốt đêm (bên dưới). Gắn một thermocouple lên board camera và một lên board vòng LED, làm nóng rồi làm mát đầu đèn (máy khò ở mức thấp, rồi bình xịt lạnh), và reboot vài lần. Yếu tố nào làm con số này thay đổi thì đang cộng thêm vào nhiễu của vòng LED, và nên đo oscilloscope ở cả hai trạng thái.
7. **Cái gì làm hub rớt.** Ở 3264x2448 khi văn phòng bật đèn, trắng 20 % làm hub rớt trong vòng một phút; khi văn phòng tối, khoảng một lần mỗi 5–8 phút. Khi văn phòng bật đèn, chạy lại ở 640x480, ở 3264x2448 với exposure 5 ms, và khi che ống kính (các lượt thử hw-drift chưa kịp chạy). Nếu frame nhỏ giữ được, thì nguyên nhân là kích thước frame, không phải căn phòng. Setup này cũng cho oscilloscope một lần rớt trong vòng một phút.
8. **Vì sao lần reboot lúc 07:46 mất 2 giờ.** Đèn lên lại lúc 09:51; hỏi người có mặt tại chỗ xem có ai tắt bật nguồn không. SoC đọc 58.9 °C lúc 42 giây sau boot, ấm gần bằng lúc đèn đang chạy: đây là gợi ý (chưa phải bằng chứng) rằng đèn vẫn có nguồn trong lúc treo. Theo dõi các lần reboot sau qua serial console.

## Cho PCB sau (cần xác nhận bằng các phép đo)

- Tách 5 V và GND của vòng LED khỏi các đường tương ứng của camera trong cáp đầu đèn, cho đi trên chân và dây riêng. Hoặc cấp cho vòng LED từ 12 V qua một buck nhỏ ở đầu đèn.
- Ở đầu đèn: tụ bulk và tụ ceramic ở vòng LED, và 5 V của camera đi qua load switch hoặc LDO riêng (kế hoạch của nhóm HAT).
- D+/D− đi thành cặp 90 Ω qua cáp và cả hai board, có common-mode choke ở port 1 của hub.

## Cho lampOS (nhóm phần mềm)

- **Khẩn: trên HAT v2, lamp-controls có thể tự xoá đèn.**
  - lampOS 17946 vẫn dùng pinmap v1 trên HAT v2. Sau lần reboot lúc 05:01, `lamp-controls` claim các line 96–100 và 37.
  - Trong pinmap v1, line 100 là nút reset. Trên HAT v2, line này là PD4 (`TOUCH2`, đã bỏ, không dùng), và nó chập chờn khoảng 9 lần mỗi giây. Trong 3.5 phút, lamp-controls ghi log 200 lần `hand: reset pressed` / `reset released`.
  - `lamp-setup-reset` xoá dữ liệu của người dùng và bắt đầu setup lại khi nút reset được giữ 5 giây rồi thả ra. Nếu line 100 có lúc nằm ở mức nhấn trong 5 giây, đèn HAT v2 chạy lampOS sẽ tự xoá.
  - lamp-controls còn giữ line 96 (tacho quạt) và line 37 (MUTE của ampli) như các pad đầu đèn của v1.
  - Trên 4b27, service này đã được dừng lúc 05:05 và giữ tắt trong các bài test còn lại. lamp-controls cần pinmap HAT v2, hoặc phải tắt trên HAT v2, trước khi đèn HAT v2 chạy lampOS.
- Tới khi phần cứng được sửa, đèn HAT v2 không dùng được camera khi vòng LED sáng trên khoảng 1 %. Trong vài phút (trong vòng một phút khi frame lớn), đèn còn mất bus servo, vì bus này nằm trên cùng hub.
- **Cách phục hồi watchdog có thể dùng:** tắt rồi bật cả hai controller USB0: `ohci_enable=0`, `ehci_enable=0`, chờ 3 giây, `ehci_enable=1`, chờ 1 giây, `ohci_enable=1`. Camera, hub và adapter servo lên lại đủ tốc độ trong khoảng 8 giây tính từ bước đầu tiên.
  - **Không bao giờ chỉ reset riêng EHCI:** trên kernel này, EHCI sau đó không khởi động lại được, và chỉ reboot mới đưa nó lên lại.
  - **Chờ không có tác dụng:** sau khoảng 65 giây kernel đưa hub lên lại, nhưng chỉ ở 12 Mb/s.
  - Reset cũng làm adapter servo rời USB trong mấy giây đó, nên lamp-body phải mở lại port của nó.
  - Khi vòng LED sáng, lỗi rớt quay lại trong vài phút (trong vòng một phút khi frame lớn), nên cách này chỉ để câu giờ. Nó không sửa được lỗi.

## Cách chạy test

### Các lần chạy trường hợp xấu nhất 1–3 (7/12)

Mọi tải cùng lúc trong 40 phút:

| Lần chạy | Tải | Kết quả |
|---|---|---|
| 1 (21:54) | Stress servo, CPU tải tối đa (8 nhân + 2 worker bộ nhớ), Canon in D ở 70 %, vòng LED trắng 70 %, quạt tối đa | **Không crash.** Servo PASS, servo khuỷu cao nhất 56 °C. 12 V thấp nhất 11.4–11.5 V. SoC trung vị 78 °C, cao nhất 84 °C, không hạ xung. **Camera rớt khỏi USB** 3 giây sau khi được mở; camera lên lại trong vòng 1 giây sau khi dừng tải. |
| 2 (22:45) | Như lần chạy 1, thêm camera chụp 2 ảnh mỗi giây, và mic | **Cả hub rớt sau 11 giây**, kéo theo camera và adapter servo. Hub lên lại 65 giây sau, nhưng chỉ ở full-speed (12 Mb/s). Camera vẫn mất. |
| 3 (23:35) | Như lần chạy 2, servo đứng yên (chỉ đọc 12 V) | **Hub lại rớt sau 4 phút, vậy lỗi rớt không cần đến servo.** Trước khi rớt, stream đã hỏng: khoảng 0.8 JPEG nguyên mỗi giây. SoC cao nhất 95.1 °C, nhân nhỏ xuống 1508 MHz. 12 V ở 11.8–11.9 V. |

Các lần chạy này để lại hai câu hỏi: do nhiệt hay do nguồn, và do tải nào. Các lần chạy qua đêm trả lời hai câu hỏi đó.

### Qua đêm (8/12)

Bốn script chạy trên đèn dưới dạng unit systemd, nên chạy tiếp được sau reboot (hai lần reboot: một lần bắt buộc lúc 05:01, và một lần theo kế hoạch lúc 07:46 mất 2 giờ):

- **hw-night** (00:34–02:50), từng linh kiện một, rồi cùng lúc. L0 nghỉ; L1 từng linh kiện riêng; L2 camera cộng mỗi lần một tải; L3 các tổ hợp, tới trường hợp xấu nhất đầy đủ.
  - Camera stream ở kích thước lớn nhất (3264x2448, 15 fps) qua mọi bước, trừ khi bước đó ghi khác.
  - Sau mỗi lần rớt: cắt tải ngay, chờ 30 giây để camera tự lên lại, rồi reset USB0.
  - Hai lần khởi động lại giữa các bước để đo tốt hơn: lúc 01:39 (làm mát về 55 °C và bộ đếm uvcvideo) và lúc 02:15 (đọc tốc độ USB không qua device lock).
  - Con số do chính lần chạy ghi cho lần rớt ở L2.1, 127 giây, bị trễ. Log kernel cho thấy rớt ở giây 62: một lần đọc USB bị kẹt ở device lock trong lúc hub thử lại. Lỗi này được sửa lúc 02:15.
- **hw-root** (02:51–06:14), các bài test tìm nguyên nhân gốc trên vòng LED, mỗi bài 60 giây đến 30 phút, có bộ đếm và trace của uvcvideo.
  - Theo thứ tự: A1 (danh sách vòng LED), E (camera nghỉ), F (mọi tải trừ vòng LED, 30 phút), B (trace), C (kích thước frame), D (tải nặng tới khi rớt), G (PWM quạt và phục hồi), A2 (lặp lại A1) và H (không có video).
  - Lúc 05:01, script reboot đèn, theo kế hoạch cho trường hợp camera không lên lại (sau bài test chỉ reset EHCI của G), rồi chạy tiếp từ A2.
  - lampOS chạy lên cùng lần reboot. lamp-controls và lamp-expression trước đó đã tắt; chúng lại được dừng lúc 05:05 và 05:06, rồi giữ tắt bằng một drop-in `ConditionPathExists`.
- **hw-extra** (06:14–06:27): mỗi lần reset USB0 có làm link yếu đi không? Dùng chính code lượt thử của hw-root, đổi thư mục; không cho phép reboot.
- **hw-drift** (06:31–07:46): biên độ an toàn có trôi theo uptime, hay theo độ ấm của đầu đèn không, và reboot có làm nó thay đổi không? Trắng 20 % hai lần mỗi 10 phút, giữa các lần thì camera đóng và vòng LED tắt (D1). Rồi đặt một control của camera lệch một bước khỏi mặc định để làm dấu, reset USB0 và reboot theo kế hoạch (R). Đèn chỉ lên lại sau lần reboot lúc 09:51, sau giờ dừng cứng 08:45, nên D2 không chạy. lamp-body, lamp-controls và lamp-expression vẫn giữ tắt. Lúc 09:53, một script dọn dẹp đã gỡ các unit test và thả lamp-expression; lamp-body và lamp-controls vẫn giữ tắt.

Ngưỡng bảo vệ: SoC ≥ 95 °C thì dừng tải CPU; bước tắt quạt dừng ở 85 °C; servo-stress giữ ngưỡng dừng 60 °C riêng của nó; vòng LED tối đa 70 %; âm lượng 70 %; không cài thêm phần mềm.
